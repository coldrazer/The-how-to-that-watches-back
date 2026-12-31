use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use base64::Engine as _;
use chrono::Utc;
use watchback_core::constants::FRAME_MAX_BYTES;
use watchback_core::record::build_record;
use watchback_core::schema::{
    CreateSessionRequest, CreateSessionResponse, EventsRequest, EventsResponse, EvidenceRequest,
    EvidenceResponse, FinishReason, FinishRequest, FinishResponse, ProcedureStatus, RecordView,
    SessionMode, SessionStatus, SessionVoiceGrant, Verdict, VerifyRequest, VoiceKind,
};
use watchback_db::ids::{hash_ip, new_session_id};
use watchback_db::quota::{
    check_and_count, count_live_minutes, pick_voice_kind, QuotaWindow, VoiceFlags,
};
use watchback_db::SessionRow;

use crate::gemini::verify::{
    verify_frame, VerifyFrameArgs, VERIFY_LEARNER_RESOLUTION, VERIFY_USE_REFERENCE,
};
use crate::routes::error::ApiError;
use crate::AppState;

pub fn client_ip_hash(headers: &HeaderMap, salt: &str) -> String {
    let raw_ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            headers
                .get("x-real-ip")
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("unknown");
    hash_ip(raw_ip, salt)
}

pub async fn create_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateSessionRequest>,
) -> Result<Json<CreateSessionResponse>, ApiError> {
    let procedure = state
        .db
        .get_procedure_by_slug(&body.procedure_slug)
        .map_err(|e| ApiError::internal(e.to_string()))?
        .filter(|p| p.status == ProcedureStatus::Published)
        .ok_or_else(|| ApiError::not_found("published procedure not found"))?;

    let now = Utc::now();
    let ip_hash = client_ip_hash(&headers, &state.ip_hash_salt);
    let session_quota = check_and_count(
        &state.db,
        &format!("sessions:ip:{ip_hash}"),
        state.limits.sessions_per_ip_hour,
        QuotaWindow::Hour,
        now,
        1,
    )
    .map_err(|e| ApiError::internal(e.to_string()))?;
    if !session_quota.ok {
        return Err(ApiError::too_many_requests(
            "Too many sessions from this connection. Please try again in an hour.",
        ));
    }

    let sample_video_url = match body.mode {
        SessionMode::Sample => {
            let idx = body.sample_index.unwrap_or(0);
            let sample = procedure
                .sample_videos
                .get(idx)
                .ok_or_else(|| ApiError::bad_request("invalid_sample", "sample_index not found"))?;
            Some(sample.url.clone())
        }
        SessionMode::Camera => None,
    };

    let voice_flags = VoiceFlags {
        live: state.flags.live,
        duplex: state.flags.duplex,
    };
    let voice_kind = pick_voice_kind(
        &state.db,
        body.want_voice,
        &ip_hash,
        &voice_flags,
        &state.limits,
        now,
    )
    .map_err(|e| ApiError::internal(e.to_string()))?;

    // Task 15 wires live token minting here; until then, live grants return null tokens if unconfigured.
    let (live_interaction_id, auth_token) = (None, None);

    let session_id = new_session_id();
    let row = SessionRow {
        id: session_id.clone(),
        procedure_id: procedure.id.clone(),
        spec_version: procedure.spec_version,
        mode: body.mode,
        voice_kind,
        status: SessionStatus::Active,
        live_interaction_id: live_interaction_id.clone(),
        ip_hash: Some(ip_hash),
        started_at: now.to_rfc3339(),
        ended_at: None,
        duration_ms: None,
    };
    state
        .db
        .insert_session(&row)
        .map_err(|e| ApiError::internal(e.to_string()))?;

    Ok(Json(CreateSessionResponse {
        session_id,
        procedure: procedure.to_view(),
        voice: SessionVoiceGrant {
            kind: voice_kind,
            interaction_id: live_interaction_id,
            auth_token,
        },
        sample_video_url,
    }))
}

pub async fn get_session_record(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Result<Json<RecordView>, ApiError> {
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

    let events = state
        .db
        .list_events(&session_id)
        .map_err(|e| ApiError::internal(e.to_string()))?;

    let record = build_record(spec, &procedure.slug, &session.to_record_summary(), &events);
    Ok(Json(record))
}

pub async fn upload_evidence(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(body): Json<EvidenceRequest>,
) -> Result<Json<EvidenceResponse>, ApiError> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(body.image_b64.trim())
        .map_err(|_| ApiError::bad_request("invalid_image", "image_b64 must be valid base64"))?;
    if bytes.len() > FRAME_MAX_BYTES {
        return Err(ApiError::payload_too_large(format!(
            "evidence frame exceeds {FRAME_MAX_BYTES} bytes"
        )));
    }

    let _session = state
        .db
        .get_session(&session_id)
        .map_err(|e| ApiError::internal(e.to_string()))?
        .ok_or_else(|| ApiError::not_found("session not found"))?;

    let pathname = format!("sessions/{session_id}/evidence/{}.jpg", body.frame_seq);
    let url = state
        .blob
        .put_image(&pathname, bytes)
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;

    Ok(Json(EvidenceResponse { url }))
}

pub async fn post_events(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(body): Json<EventsRequest>,
) -> Result<Json<EventsResponse>, ApiError> {
    let _session = state
        .db
        .get_session(&session_id)
        .map_err(|e| ApiError::internal(e.to_string()))?
        .ok_or_else(|| ApiError::not_found("session not found"))?;

    let accepted = state
        .db
        .append_events(&session_id, &body.events)
        .map_err(|e| ApiError::internal(e.to_string()))?;

    Ok(Json(EventsResponse { accepted }))
}

pub async fn finish_session(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Json(body): Json<FinishRequest>,
) -> Result<Json<FinishResponse>, ApiError> {
    let existing = state
        .db
        .get_session(&session_id)
        .map_err(|e| ApiError::internal(e.to_string()))?
        .ok_or_else(|| ApiError::not_found("session not found"))?;
    let was_active = existing.status == SessionStatus::Active;

    let new_status = match body.reason {
        FinishReason::Completed => SessionStatus::Completed,
        FinishReason::EndedEarly => SessionStatus::EndedEarly,
        FinishReason::TimedOut => SessionStatus::TimedOut,
    };
    let now = Utc::now();
    let updated = state
        .db
        .finish_session(&session_id, new_status, &now.to_rfc3339(), body.duration_ms)
        .map_err(|e| ApiError::internal(e.to_string()))?
        .ok_or_else(|| ApiError::not_found("session not found"))?;

    if was_active && updated.voice_kind != VoiceKind::Clips {
        let minutes = ((body.duration_ms as f64) / 60_000.0).ceil().max(1.0) as i64;
        let _ = count_live_minutes(&state.db, minutes, now);
    }

    Ok(Json(FinishResponse {
        record_url: format!("/r/{session_id}"),
    }))
}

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
