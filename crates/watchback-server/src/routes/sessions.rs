use axum::extract::{Path, State};
use axum::Json;
use base64::Engine as _;
use chrono::Utc;
use watchback_core::constants::FRAME_MAX_BYTES;
use watchback_core::schema::{Verdict, VerifyRequest};
use watchback_db::quota::{check_and_count, QuotaWindow};

use crate::gemini::verify::{
    verify_frame, VerifyFrameArgs, VERIFY_LEARNER_RESOLUTION, VERIFY_USE_REFERENCE,
};
use crate::routes::error::ApiError;
use crate::AppState;

pub async fn verify(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(body): Json<VerifyRequest>,
) -> Result<Json<Verdict>, ApiError> {
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(body.frame_b64.trim())
        .map_err(|_| ApiError::bad_request("invalid_frame", "frame_b64 must be valid base64"))?;
    if decoded.len() > FRAME_MAX_BYTES {
        return Err(ApiError::payload_too_large(format!(
            "frame exceeds {FRAME_MAX_BYTES} bytes"
        )));
    }

    let session = state
        .db
        .get_session(&session_id)
        .map_err(|e| ApiError::internal(e.to_string()))?
        .ok_or_else(|| ApiError::not_found("session not found"))?;

    let procedure = state
        .db
        .get_procedure_by_id(&session.procedure_id)
        .map_err(|e| ApiError::internal(e.to_string()))?
        .ok_or_else(|| ApiError::not_found("procedure not found"))?;

    let spec = procedure
        .spec
        .as_ref()
        .ok_or_else(|| ApiError::bad_request("missing_spec", "procedure has no spec"))?;

    if !spec.steps.iter().any(|s| s.id == body.step_id) {
        return Err(ApiError::bad_request("unknown_step", "unknown step_id"));
    }

    let quota = check_and_count(
        &state.db,
        "verify:all",
        state.limits.verify_calls_per_day,
        QuotaWindow::Day,
        Utc::now(),
        1,
    )
    .map_err(|e| ApiError::internal(e.to_string()))?;
    if !quota.ok {
        return Err(ApiError::too_many_requests(
            "Daily verification quota reached.",
        ));
    }

    let reference_b64 = if VERIFY_USE_REFERENCE {
        if let Some(ref_url) = procedure.reference_frames.get(&body.step_id) {
            state.load_reference_b64(ref_url).await.ok()
        } else {
            None
        }
    } else {
        None
    };

    let verdict = verify_frame(
        state.decisions.as_ref(),
        VerifyFrameArgs {
            spec,
            step_id: &body.step_id,
            seq: body.seq,
            frame_b64: body.frame_b64.trim(),
            reference_b64: reference_b64.as_deref(),
            learner_resolution: VERIFY_LEARNER_RESOLUTION,
        },
    )
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?;

    Ok(Json(verdict))
}
