use async_trait::async_trait;
use serde::Deserialize;

use crate::gemini::verify::{DecisionRequest, DecisionResponse, DecisionsClient};
use crate::gemini::{is_safety_code, GeminiApiError, GEMINI_API_BASE_V1BETA};

#[derive(Clone)]
pub struct GeminiHttpClient {
    api_key: Option<String>,
    base_url: String,
    http: reqwest::Client,
}

#[derive(Debug, Deserialize)]
struct ErrorEnvelope {
    error: Option<ErrorDetail>,
}

#[derive(Debug, Deserialize)]
struct ErrorDetail {
    code: Option<serde_json::Value>,
    message: Option<String>,
}

impl GeminiHttpClient {
    pub fn from_env() -> Self {
        let api_key = std::env::var("GEMINI_API_KEY")
            .ok()
            .filter(|v| !v.trim().is_empty());
        Self::new(api_key)
    }

    pub fn new(api_key: Option<String>) -> Self {
        Self {
            api_key,
            base_url: GEMINI_API_BASE_V1BETA.to_string(),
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
                    serde_json::Value::String(s) => Some(s),
                    serde_json::Value::Number(n) => Some(n.to_string()),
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
