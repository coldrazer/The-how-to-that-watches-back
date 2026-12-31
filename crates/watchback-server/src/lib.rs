#![forbid(unsafe_code)]

pub mod blob;
pub mod gemini;
pub mod routes;

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use axum::routing::{get, post};
use axum::Router;
use base64::Engine as _;
use watchback_db::quota::Limits;
use watchback_db::WatchbackDb;

use crate::blob::BlobStore;
use crate::gemini::verify::DecisionsClient;

#[derive(Clone, Debug, Default)]
pub struct FeatureFlags {
    pub live: bool,
    pub duplex: bool,
    pub teach: bool,
}

impl FeatureFlags {
    pub fn from_env() -> Self {
        Self {
            live: std::env::var("LIVE_ENABLED").ok().as_deref() == Some("true"),
            duplex: std::env::var("DUPLEX_ENABLED").ok().as_deref() == Some("true"),
            teach: std::env::var("TEACH_ENABLED").ok().as_deref() == Some("true"),
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<WatchbackDb>,
    pub flags: FeatureFlags,
    pub limits: Limits,
    pub ip_hash_salt: String,
    pub decisions: Arc<dyn DecisionsClient>,
    pub blob: Arc<dyn BlobStore>,
    pub http: reqwest::Client,
    reference_cache: Arc<RwLock<HashMap<String, String>>>,
}

impl AppState {
    pub fn new(
        db: Arc<WatchbackDb>,
        flags: FeatureFlags,
        limits: Limits,
        ip_hash_salt: String,
        decisions: Arc<dyn DecisionsClient>,
        blob: Arc<dyn BlobStore>,
    ) -> Self {
        Self {
            db,
            flags,
            limits,
            ip_hash_salt,
            decisions,
            blob,
            http: reqwest::Client::new(),
            reference_cache: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn for_tests(
        db: Arc<WatchbackDb>,
        flags: FeatureFlags,
        limits: Limits,
        decisions: Arc<dyn DecisionsClient>,
        blob: Arc<dyn BlobStore>,
    ) -> Self {
        Self::new(
            db,
            flags,
            limits,
            "test-salt".to_string(),
            decisions,
            blob,
        )
    }

    pub async fn load_reference_b64(&self, url: &str) -> Result<String, String> {
        if let Ok(cache) = self.reference_cache.read() {
            if let Some(hit) = cache.get(url) {
                return Ok(hit.clone());
            }
        }
        let res = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !res.status().is_success() {
            return Err(format!("reference frame fetch returned {}", res.status()));
        }
        let bytes = res.bytes().await.map_err(|e| e.to_string())?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        if let Ok(mut cache) = self.reference_cache.write() {
            if cache.len() > 256 {
                cache.clear();
            }
            cache.insert(url.to_string(), b64.clone());
        }
        Ok(b64)
    }
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(routes::health::health))
        .route("/api/sessions", post(routes::sessions::create_session))
        .route("/api/sessions/{id}", get(routes::sessions::get_session_record))
        .route("/api/sessions/{id}/verify", post(routes::sessions::verify))
        .route(
            "/api/sessions/{id}/evidence",
            post(routes::sessions::upload_evidence),
        )
        .route(
            "/api/sessions/{id}/events",
            post(routes::sessions::post_events),
        )
        .route(
            "/api/sessions/{id}/finish",
            post(routes::sessions::finish_session),
        )
        .with_state(state)
}
