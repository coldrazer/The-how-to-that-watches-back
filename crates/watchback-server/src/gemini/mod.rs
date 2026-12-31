pub mod client;
pub mod verify;

use thiserror::Error;

pub const GEMINI_API_BASE_V1BETA: &str = "https://generativelanguage.googleapis.com/v1beta";
pub const GEMINI_UPLOAD_BASE_V1BETA: &str =
    "https://generativelanguage.googleapis.com/upload/v1beta";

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
