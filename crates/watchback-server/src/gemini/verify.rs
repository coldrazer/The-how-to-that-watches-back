use std::collections::BTreeMap;
use std::time::Instant;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use watchback_core::question_batch::{build_question_batch, DecisionQuestion};
use watchback_core::schema::{MistakeProbability, ProcedureSpec, Verdict};

use crate::gemini::GeminiApiError;

pub const DECISIONS_MODEL: &str = "gemini-decision-2";
pub const VERIFY_USE_REFERENCE: bool = true;
pub const VERIFY_REFERENCE_RESOLUTION: &str = "low";
pub const VERIFY_LEARNER_RESOLUTION: &str = "medium";

#[derive(Debug, Clone, Serialize)]
pub struct DecisionRequest {
    pub model: String,
    pub input: Vec<Value>,
    pub questions: BTreeMap<String, DecisionQuestion>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionAnswer {
    #[serde(rename = "type")]
    pub answer_type: String,
    pub noul: Option<f64>,
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionResponse {
    pub answers: BTreeMap<String, DecisionAnswer>,
}

#[async_trait]
pub trait DecisionsClient: Send + Sync {
    async fn create(&self, request: DecisionRequest) -> Result<DecisionResponse, GeminiApiError>;
}

pub struct VerifyFrameArgs<'a> {
    pub spec: &'a ProcedureSpec,
    pub step_id: &'a str,
    pub seq: u32,
    pub frame_b64: &'a str,
    pub reference_b64: Option<&'a str>,
    pub learner_resolution: &'a str,
}

pub async fn verify_frame(
    decisions: &dyn DecisionsClient,
    args: VerifyFrameArgs<'_>,
) -> Result<Verdict, GeminiApiError> {
    let step_idx = args
        .spec
        .steps
        .iter()
        .position(|s| s.id == args.step_id)
        .ok_or_else(|| GeminiApiError::Parse(format!("unknown step_id '{}'", args.step_id)))?;
    let step = &args.spec.steps[step_idx];
    let next_step = args.spec.steps.get(step_idx + 1);
    let step_num = step_idx + 1;
    let total_steps = args.spec.steps.len();

    let mut input = Vec::with_capacity(4);
    if let Some(ref_b64) = args.reference_b64 {
        input.push(json!({
            "type": "text",
            "text": format!(
                "Task: {}. Step {} of {}: {}.\nREFERENCE photo, the expert's finished result for this step:\n",
                args.spec.title, step_num, total_steps, step.title
            ),
        }));
        input.push(json!({
            "type": "image",
            "data": ref_b64,
            "mime_type": "image/jpeg",
            "resolution": VERIFY_REFERENCE_RESOLUTION,
        }));
        input.push(json!({
            "type": "text",
            "text": "\nLEARNER photo, the live camera frame to judge:\n",
        }));
    } else {
        input.push(json!({
            "type": "text",
            "text": format!(
                "Task: {}. Step {} of {}: {}.\nLEARNER photo, the live camera frame to judge:\n",
                args.spec.title, step_num, total_steps, step.title
            ),
        }));
    }
    input.push(json!({
        "type": "image",
        "data": args.frame_b64,
        "mime_type": "image/jpeg",
        "resolution": args.learner_resolution,
    }));

    let questions = build_question_batch(step, next_step);
    let request = DecisionRequest {
        model: DECISIONS_MODEL.to_string(),
        input,
        questions,
    };

    let started = Instant::now();
    match decisions.create(request).await {
        Ok(response) => {
            let latency_ms = started.elapsed().as_millis() as u64;
            let prob = |key: &str| -> f64 {
                response
                    .answers
                    .get(key)
                    .and_then(|a| a.noul)
                    .unwrap_or(0.0)
            };

            let mistakes = step
                .mistakes
                .iter()
                .map(|m| MistakeProbability {
                    id: m.id.clone(),
                    p: prob(&m.id),
                })
                .collect();

            Ok(Verdict {
                seq: args.seq,
                step_id: step.id.clone(),
                p_done: prob("done"),
                p_next_done: next_step.map(|_| prob("next_done")),
                p_in_view: prob("in_view"),
                mistakes,
                latency_ms,
                blocked: false,
            })
        }
        Err(GeminiApiError::SafetyBlocked { .. }) => {
            let latency_ms = started.elapsed().as_millis() as u64;
            let mistakes = step
                .mistakes
                .iter()
                .map(|m| MistakeProbability {
                    id: m.id.clone(),
                    p: 0.0,
                })
                .collect();
            Ok(Verdict {
                seq: args.seq,
                step_id: step.id.clone(),
                p_done: 0.0,
                p_next_done: next_step.map(|_| 0.0),
                p_in_view: 0.0,
                mistakes,
                latency_ms,
                blocked: true,
            })
        }
        Err(err) => Err(err),
    }
}
