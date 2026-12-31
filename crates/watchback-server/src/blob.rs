use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use async_trait::async_trait;
use serde::Deserialize;
use thiserror::Error;

const DEFAULT_VERCEL_BLOB_API_URL: &str = "https://vercel.com/api/blob";
const VERCEL_BLOB_API_VERSION: &str = "13";

#[derive(Debug, Error)]
pub enum BlobError {
    #[error("blob io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("blob http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("blob service error ({status}): {body}")]
    Remote { status: u16, body: String },
    #[error("invalid blob pathname: {0}")]
    InvalidPath(String),
}

#[async_trait]
pub trait BlobStore: Send + Sync {
    async fn put(
        &self,
        pathname: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<String, BlobError>;

    async fn put_image(&self, pathname: &str, bytes: Vec<u8>) -> Result<String, BlobError> {
        self.put(pathname, "image/jpeg", bytes).await
    }

    async fn put_audio(&self, pathname: &str, bytes: Vec<u8>) -> Result<String, BlobError> {
        self.put(pathname, "audio/wav", bytes).await
    }
}

/// Uploads directly to Vercel Blob REST API v13 (`BLOB_READ_WRITE_TOKEN`).
pub struct VercelBlobStore {
    token: String,
    api_url: String,
    http: reqwest::Client,
}

#[derive(Debug, Deserialize)]
struct VercelPutResponse {
    url: String,
}

impl VercelBlobStore {
    pub fn new(token: String) -> Self {
        let api_url = std::env::var("VERCEL_BLOB_API_URL")
            .unwrap_or_else(|_| DEFAULT_VERCEL_BLOB_API_URL.to_string());
        Self {
            token,
            api_url,
            http: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl BlobStore for VercelBlobStore {
    async fn put(
        &self,
        pathname: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<String, BlobError> {
        let clean = sanitize_pathname(pathname)?;
        let base = self.api_url.trim_end_matches('/');
        let res = self
            .http
            .put(format!("{base}/"))
            .query(&[("pathname", clean)])
            .header("authorization", format!("Bearer {}", self.token))
            .header("x-api-version", VERCEL_BLOB_API_VERSION)
            .header("x-vercel-blob-access", "public")
            .header("x-add-random-suffix", "0")
            .header("x-allow-overwrite", "1")
            .header("x-content-type", content_type)
            .header("x-content-length", bytes.len().to_string())
            .body(bytes)
            .send()
            .await?;

        let status = res.status();
        if !status.is_success() {
            let body = res.text().await.unwrap_or_default();
            return Err(BlobError::Remote {
                status: status.as_u16(),
                body,
            });
        }
        let parsed: VercelPutResponse = res.json().await?;
        Ok(parsed.url)
    }
}

/// Local filesystem blob store for offline development when `BLOB_READ_WRITE_TOKEN` is unset.
pub struct LocalBlobStore {
    root: PathBuf,
    public_prefix: String,
}

impl LocalBlobStore {
    pub fn new(root: PathBuf, public_prefix: impl Into<String>) -> Self {
        Self {
            root,
            public_prefix: public_prefix.into(),
        }
    }
}

#[async_trait]
impl BlobStore for LocalBlobStore {
    async fn put(
        &self,
        pathname: &str,
        _content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<String, BlobError> {
        let clean = sanitize_pathname(pathname)?;
        let full = self.root.join(&clean);
        if let Some(parent) = full.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(&full, bytes).await?;
        let prefix = self.public_prefix.trim_end_matches('/');
        Ok(format!("{prefix}/{clean}"))
    }
}

/// In-memory blob store for unit and HTTP route tests.
#[derive(Default)]
pub struct MemoryBlobStore {
    pub stored: Mutex<BTreeMap<String, (String, Vec<u8>)>>,
}

impl MemoryBlobStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl BlobStore for MemoryBlobStore {
    async fn put(
        &self,
        pathname: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<String, BlobError> {
        let clean = sanitize_pathname(pathname)?;
        self.stored
            .lock()
            .expect("memory blob lock")
            .insert(clean.clone(), (content_type.to_string(), bytes));
        Ok(format!("https://blob.test/{clean}"))
    }
}

fn sanitize_pathname(pathname: &str) -> Result<String, BlobError> {
    let trimmed = pathname.trim().trim_start_matches('/');
    if trimmed.is_empty() || trimmed.contains("..") || trimmed.contains('\\') {
        return Err(BlobError::InvalidPath(pathname.to_string()));
    }
    Ok(trimmed.to_string())
}
