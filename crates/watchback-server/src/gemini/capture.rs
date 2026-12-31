use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use watchback_core::schema::procedure_draft_json_schema;

use crate::gemini::GeminiApiError;

pub const CAPTURE_MODEL: &str = "gemini-helium";
pub const CAPTURE_PROCESSING: &str = "auto";

pub const CAPTURE_PROMPT: &str = r#"You are turning one expert's demonstration video into a procedure that a camera can check.

Watch the whole video and listen to what the expert says. Return the procedure as JSON matching the schema.

Steps
- 3 to 12 steps, in the order performed. One physical result per step.
- "instruction" is spoken to a learner whose hands are busy: imperative, at most two sentences. When the result cannot be seen from a fixed camera while working, end with "Then hold it up to the camera."
- "clip_start" and "clip_end" are MM:SS marks where the expert performs the step.
- "done_frame" is the MM:SS mark where the finished result of the step is most clearly visible and still.
- "expected_seconds" is how long a beginner needs for the step.

Checks
- A check is a yes/no question about ONE still photo from a learner's camera. It is answerable without motion and without earlier photos.
- Ask about the visible result in positive form, for example "Is the paper folded in half along its long side, forming a narrow rectangle?"
- "yes_means" and "no_means" each describe in one sentence what the photo shows. "no_means" covers the state just before this step.
- The check is false for the previous step's finished result and true for this step's.

Mistakes
- 0 to 2 per step: wrong results a beginner plausibly produces that are visible in one still photo.
- "label" names the wrong result in a few words. "check" follows the rules above and is true when the wrong result is visible. "correction" is one or two spoken sentences naming what is wrong and how to fix it.

Refusal
- When the video shows medical, electrical, chemical or weapons work, any task where a wrong step could injure someone, or no hands-on task, set "rejected_reason" to one sentence and return an empty "steps" array."#;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeminiFileInfo {
    pub name: String,
    pub uri: String,
    pub mime_type: String,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionRecord {
    pub id: String,
    pub status: String,
    pub output_text: Option<String>,
    pub output_audio_b64: Option<String>,
}

#[async_trait]
pub trait FilesClient: Send + Sync {
    async fn upload_bytes(
        &self,
        display_name: &str,
        mime_type: &str,
        bytes: Vec<u8>,
    ) -> Result<GeminiFileInfo, GeminiApiError>;

    async fn get_file(&self, name: &str) -> Result<GeminiFileInfo, GeminiApiError>;
}

#[async_trait]
pub trait InteractionsClient: Send + Sync {
    async fn create_interaction(&self, body: Value) -> Result<InteractionRecord, GeminiApiError>;
    async fn get_interaction(&self, id: &str) -> Result<InteractionRecord, GeminiApiError>;
}

pub fn build_capture_request(file: &GeminiFileInfo, processing: Value) -> Value {
    json!({
        "model": CAPTURE_MODEL,
        "input": [
            {
                "type": "video",
                "uri": file.uri,
                "mime_type": file.mime_type,
                "processing": processing,
            },
            {
                "type": "text",
                "text": CAPTURE_PROMPT,
            }
        ],
        "response_format": {
            "type": "text",
            "mime_type": "application/json",
            "schema": procedure_draft_json_schema(),
        },
        "background": true,
    })
}

/// Parses an Interactions API wire JSON object into `InteractionRecord`, matching
/// `@google/genai`'s `addOutputProperties` extraction over `steps` (plus fallback to `outputs` / `output_text`).
pub fn parse_interaction_record(raw: &Value) -> Result<InteractionRecord, GeminiApiError> {
    let id = raw
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| GeminiApiError::Parse(format!("missing interaction id in {raw}")))?
        .to_string();
    let status = raw
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();

    let output_text = extract_output_text(raw);
    let output_audio_b64 = extract_output_audio(raw);

    Ok(InteractionRecord {
        id,
        status,
        output_text,
        output_audio_b64,
    })
}

pub fn extract_output_text(raw: &Value) -> Option<String> {
    if let Some(direct) = raw.get("output_text").and_then(|v| v.as_str()) {
        if !direct.is_empty() {
            return Some(direct.to_string());
        }
    }

    if let Some(steps) = raw.get("steps").and_then(|v| v.as_array()) {
        let mut parts: Vec<&str> = Vec::new();
        let mut collecting = false;
        'outer: for step in steps.iter().rev() {
            let step_type = step.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if step_type == "user_input" {
                break;
            }
            if step_type == "thought" {
                continue;
            }
            if step_type != "model_output" {
                if collecting {
                    break;
                }
                continue;
            }
            let Some(content) = step.get("content").and_then(|v| v.as_array()) else {
                continue;
            };
            for item in content.iter().rev() {
                if item.get("type").and_then(|v| v.as_str()) == Some("text") {
                    collecting = true;
                    if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                        parts.push(t);
                    }
                } else if collecting {
                    break 'outer;
                }
            }
        }
        if !parts.is_empty() {
            parts.reverse();
            return Some(parts.concat());
        }
    }

    if let Some(outputs) = raw.get("outputs").and_then(|v| v.as_array()) {
        let joined: String = outputs
            .iter()
            .filter(|o| o.get("type").and_then(|v| v.as_str()) == Some("text"))
            .filter_map(|o| o.get("text").and_then(|v| v.as_str()))
            .collect();
        if !joined.is_empty() {
            return Some(joined);
        }
    }

    None
}

pub fn extract_output_audio(raw: &Value) -> Option<String> {
    if let Some(direct) = raw
        .get("output_audio")
        .and_then(|v| v.get("data"))
        .and_then(|v| v.as_str())
    {
        return Some(direct.to_string());
    }
    if let Some(steps) = raw.get("steps").and_then(|v| v.as_array()) {
        for step in steps.iter().rev() {
            let step_type = step.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if step_type == "user_input" {
                break;
            }
            if step_type == "model_output" {
                if let Some(content) = step.get("content").and_then(|v| v.as_array()) {
                    for item in content.iter().rev() {
                        if item.get("type").and_then(|v| v.as_str()) == Some("audio") {
                            if let Some(data) = item.get("data").and_then(|v| v.as_str()) {
                                return Some(data.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(outputs) = raw.get("outputs").and_then(|v| v.as_array()) {
        for item in outputs.iter().rev() {
            if item.get("type").and_then(|v| v.as_str()) == Some("audio") {
                if let Some(data) = item.get("data").and_then(|v| v.as_str()) {
                    return Some(data.to_string());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_interaction_steps_text_and_audio() {
        let raw = json!({
            "id": "int_123",
            "status": "completed",
            "steps": [
                { "type": "user_input", "content": [{ "type": "text", "text": "prompt" }] },
                { "type": "thought", "content": [{ "type": "text", "text": "thinking" }] },
                {
                    "type": "model_output",
                    "content": [
                        { "type": "text", "text": "{\"ok\":true}" },
                        { "type": "audio", "data": "UklGRg==" }
                    ]
                }
            ]
        });
        let rec = parse_interaction_record(&raw).unwrap();
        assert_eq!(rec.id, "int_123");
        assert_eq!(rec.status, "completed");
        assert_eq!(rec.output_text.as_deref(), Some("{\"ok\":true}"));
        assert_eq!(rec.output_audio_b64.as_deref(), Some("UklGRg=="));
    }
}
