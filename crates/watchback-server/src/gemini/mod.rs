pub mod capture;
pub mod client;
pub mod verify;

use thiserror::Error;

pub const GEMINI_API_BASE_V1BETA: &str = "https://generativelanguage.googleapis.com/v1beta";
pub const GEMINI_UPLOAD_BASE_V1BETA: &str =
    "https://generativelanguage.googleapis.com/upload/v1beta";
pub const INTERACTIONS_API_REVISION: &str = "2026-05-20";

#[derive(Debug, Clone, Error)]
pub enum GeminiApiError {
    #[error("GEMINI_API_KEY is not configured")]
    MissingApiKey,
    #[error("safety filter blocked request ({code}): {message}")]
    SafetyBlocked { code: String, message: String },
    #[error("Gemini HTTP error ({status}): {message}")]
    HttpStatus {
        status: u16,
        code: Option<String>,
        message: String,
    },
    #[error("Gemini transport error: {0}")]
    Transport(String),
    #[error("Gemini response parse error: {0}")]
    Parse(String),
}

pub fn is_safety_code(code: &str) -> bool {
    matches!(
        code,
        "safety" | "prohibited_content" | "blocklist" | "image_safety" | "content_blocked"
    )
}

/// Reads an env var from process env first, falling back to `.env.local`.
pub fn env_or_dotenv(key: &str) -> Option<String> {
    if let Ok(val) = std::env::var(key) {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let text = std::fs::read_to_string(".env.local").ok()?;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == key {
                let val = v.trim().trim_matches('"').trim_matches('\'').trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}
