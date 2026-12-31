use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::gemini::capture::{
    parse_interaction_record, FilesClient, GeminiFileInfo, InteractionRecord, InteractionsClient,
};
use crate::gemini::verify::{DecisionRequest, DecisionResponse, DecisionsClient};
use crate::gemini::{
    env_or_dotenv, is_safety_code, GeminiApiError, GEMINI_API_BASE_V1BETA,
    GEMINI_UPLOAD_BASE_V1BETA, INTERACTIONS_API_REVISION,
};

#[derive(Clone)]
pub struct GeminiHttpClient {
    api_key: Option<String>,
    base_url: String,
    upload_base_url: String,
    http: reqwest::Client,
}

#[derive(Debug, Deserialize)]
struct ErrorEnvelope {
    error: Option<ErrorDetail>,
}

#[derive(Debug, Deserialize)]
struct ErrorDetail {
    code: Option<Value>,
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FileEnvelope {
    file: Option<RawFile>,
    name: Option<String>,
    uri: Option<String>,
    #[serde(rename = "mimeType")]
    mime_type: Option<String>,
    state: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawFile {
    name: String,
    uri: Option<String>,
    #[serde(rename = "mimeType")]
    mime_type: Option<String>,
    state: Option<String>,
}

impl FileEnvelope {
    fn into_info(self) -> Result<GeminiFileInfo, GeminiApiError> {
        if let Some(f) = self.file {
            return Ok(GeminiFileInfo {
                name: f.name,
                uri: f.uri.unwrap_or_default(),
                mime_type: f.mime_type.unwrap_or_default(),
                state: f.state.unwrap_or_else(|| "PROCESSING".to_string()),
            });
        }
        let name = self
            .name
            .ok_or_else(|| GeminiApiError::Parse("missing file name in Files API response".into()))?;
        Ok(GeminiFileInfo {
            name,
            uri: self.uri.unwrap_or_default(),
            mime_type: self.mime_type.unwrap_or_default(),
            state: self.state.unwrap_or_else(|| "PROCESSING".to_string()),
        })
    }
}

impl GeminiHttpClient {
    pub fn from_env() -> Self {
        Self::new(env_or_dotenv("GEMINI_API_KEY"))
    }

    pub fn new(api_key: Option<String>) -> Self {
        Self {
            api_key,
            base_url: GEMINI_API_BASE_V1BETA.to_string(),
            upload_base_url: GEMINI_UPLOAD_BASE_V1BETA.to_string(),
            http: reqwest::Client::new(),
        }
    }

    pub fn api_key(&self) -> Result<&str, GeminiApiError> {
        self.api_key
            .as_deref()
            .ok_or(GeminiApiError::MissingApiKey)
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub(crate) fn parse_error(status: u16, body: &str) -> GeminiApiError {
        if let Ok(env) = serde_json::from_str::<ErrorEnvelope>(body) {
            if let Some(err) = env.error {
                let code_str = err.code.and_then(|v| match v {
                    Value::String(s) => Some(s),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                });
                let message = err.message.unwrap_or_else(|| body.to_string());
                if status == 400 {
                    if let Some(ref code) = code_str {
                        if is_safety_code(code) {
                            return GeminiApiError::SafetyBlocked {
                                code: code.clone(),
                                message,
                            };
                        }
                    }
                }
                return GeminiApiError::HttpStatus {
                    status,
                    code: code_str,
                    message,
                };
            }
        }
        GeminiApiError::HttpStatus {
            status,
            code: None,
            message: body.to_string(),
        }
    }
}

#[async_trait]
impl DecisionsClient for GeminiHttpClient {
    async fn create(&self, request: DecisionRequest) -> Result<DecisionResponse, GeminiApiError> {
        let key = self.api_key()?;
        let url = format!("{}/decisions", self.base_url);
        let response = self
            .http
            .post(&url)
            .header("x-goog-api-key", key)
            .json(&request)
            .send()
            .await
            .map_err(|e| GeminiApiError::Transport(e.to_string()))?;

        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| GeminiApiError::Transport(e.to_string()))?;

        if !status.is_success() {
            return Err(Self::parse_error(status.as_u16(), &body));
        }

        serde_json::from_str::<DecisionResponse>(&body)
            .map_err(|e| GeminiApiError::Parse(format!("{e}: {body}")))
    }
}

#[async_trait]
impl FilesClient for GeminiHttpClient {
    async fn upload_bytes(
        &self,
        display_name: &str,
        mime_type: &str,
        bytes: Vec<u8>,
    ) -> Result<GeminiFileInfo, GeminiApiError> {
        let key = self.api_key()?;
        let start_url = format!("{}/files", self.upload_base_url);
        let num_bytes = bytes.len();

        let start_res = self
            .http
            .post(&start_url)
            .header("x-goog-api-key", key)
            .header("X-Goog-Upload-Protocol", "resumable")
            .header("X-Goog-Upload-Command", "start")
            .header("X-Goog-Upload-Header-Content-Length", num_bytes.to_string())
            .header("X-Goog-Upload-Header-Content-Type", mime_type)
            .json(&json!({ "file": { "display_name": display_name } }))
            .send()
            .await
            .map_err(|e| GeminiApiError::Transport(e.to_string()))?;

        let start_status = start_res.status();
        let upload_url = start_res
            .headers()
            .get("x-goog-upload-url")
            .and_then(|v| v.to_str().ok())
            .map(ToString::to_string);
        if !start_status.is_success() {
            let body = start_res.text().await.unwrap_or_default();
            return Err(Self::parse_error(start_status.as_u16(), &body));
        }
        let upload_url = upload_url.ok_or_else(|| {
            GeminiApiError::Parse("missing x-goog-upload-url header from Files API".into())
        })?;

        let upload_res = self
            .http
            .post(&upload_url)
            .header("Content-Length", num_bytes.to_string())
            .header("X-Goog-Upload-Offset", "0")
            .header("X-Goog-Upload-Command", "upload, finalize")
            .body(bytes)
            .send()
            .await
            .map_err(|e| GeminiApiError::Transport(e.to_string()))?;

        let status = upload_res.status();
        let body = upload_res
            .text()
            .await
            .map_err(|e| GeminiApiError::Transport(e.to_string()))?;
        if !status.is_success() {
            return Err(Self::parse_error(status.as_u16(), &body));
        }
        let parsed: FileEnvelope = serde_json::from_str(&body)
            .map_err(|e| GeminiApiError::Parse(format!("{e}: {body}")))?;
        parsed.into_info()
    }

    async fn get_file(&self, name: &str) -> Result<GeminiFileInfo, GeminiApiError> {
        let key = self.api_key()?;
        let clean = name.trim_start_matches('/');
        let url = format!("{}/{clean}", self.base_url);
        let res = self
            .http
            .get(&url)
            .header("x-goog-api-key", key)
            .send()
            .await
            .map_err(|e| GeminiApiError::Transport(e.to_string()))?;
        let status = res.status();
        let body = res
            .text()
            .await
            .map_err(|e| GeminiApiError::Transport(e.to_string()))?;
        if !status.is_success() {
            return Err(Self::parse_error(status.as_u16(), &body));
        }
        let parsed: FileEnvelope = serde_json::from_str(&body)
            .map_err(|e| GeminiApiError::Parse(format!("{e}: {body}")))?;
        parsed.into_info()
    }
}

#[async_trait]
impl InteractionsClient for GeminiHttpClient {
    async fn create_interaction(&self, body: Value) -> Result<InteractionRecord, GeminiApiError> {
        let key = self.api_key()?;
        let url = format!("{}/interactions", self.base_url);
        let res = self
            .http
            .post(&url)
            .header("x-goog-api-key", key)
            .header("Api-Revision", INTERACTIONS_API_REVISION)
            .json(&body)
            .send()
            .await
            .map_err(|e| GeminiApiError::Transport(e.to_string()))?;
        let status = res.status();
        let text = res
            .text()
            .await
            .map_err(|e| GeminiApiError::Transport(e.to_string()))?;
        if !status.is_success() {
            return Err(Self::parse_error(status.as_u16(), &text));
        }
        let raw: Value = serde_json::from_str(&text)
            .map_err(|e| GeminiApiError::Parse(format!("{e}: {text}")))?;
        parse_interaction_record(&raw)
    }

    async fn get_interaction(&self, id: &str) -> Result<InteractionRecord, GeminiApiError> {
        let key = self.api_key()?;
        let url = format!("{}/interactions/{id}", self.base_url);
        let res = self
            .http
            .get(&url)
            .header("x-goog-api-key", key)
            .header("Api-Revision", INTERACTIONS_API_REVISION)
            .send()
            .await
            .map_err(|e| GeminiApiError::Transport(e.to_string()))?;
        let status = res.status();
        let text = res
            .text()
            .await
            .map_err(|e| GeminiApiError::Transport(e.to_string()))?;
        if !status.is_success() {
            return Err(Self::parse_error(status.as_u16(), &text));
        }
        let raw: Value = serde_json::from_str(&text)
            .map_err(|e| GeminiApiError::Parse(format!("{e}: {text}")))?;
        parse_interaction_record(&raw)
    }
}
