use std::collections::BTreeMap;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use base64::Engine as _;
use serde_json::{json, Value};
use tower::ServiceExt;
use watchback_core::schema::{
    Check, ClipRange, ProcedureSource, ProcedureSpec, ProcedureStatus, SampleVideo, Step,
    VerificationMode,
};
use watchback_db::quota::Limits;
use watchback_db::{ProcedureRow, TempWatchbackDb};
use watchback_server::blob::MemoryBlobStore;
use watchback_server::gemini::client::GeminiHttpClient;
use watchback_server::{build_router, AppState, FeatureFlags};

fn fixture_spec() -> ProcedureSpec {
    let mk_step = |id: &str, title: &str| Step {
        id: id.to_string(),
        title: title.to_string(),
        instruction: format!("Do {title}."),
        detail: String::new(),
        clip: ClipRange {
            start_s: 0.0,
            end_s: 10.0,
        },
        done_frame_s: 9.0,
        expected_seconds: 10,
        done_check: Check {
            question: "Done?".to_string(),
            yes_means: "Yes".to_string(),
            no_means: "No".to_string(),
        },
        mistakes: vec![],
        verification: VerificationMode::Auto,
    };
    ProcedureSpec {
        schema_version: 1,
        title: "Paper dart plane".to_string(),
        summary: "Fold a paper plane.".to_string(),
        materials: vec!["Paper".to_string()],
        camera_setup: "Point camera down.".to_string(),
        estimated_seconds: 20,
        steps: vec![
            mk_step("s1", "Fold in half"),
            mk_step("s2", "Fold top corners"),
        ],
    }
}

fn proc_row(id: &str, slug: &str, status: ProcedureStatus) -> ProcedureRow {
    let spec = fixture_spec();
    ProcedureRow {
        id: id.to_string(),
        slug: slug.to_string(),
        source: ProcedureSource::Builtin,
        status,
        title: Some(spec.title.clone()),
        spec: Some(spec),
        spec_version: 1,
        calibration: None,
        reference_frames: BTreeMap::new(),
        clips: BTreeMap::new(),
        sample_videos: vec![SampleVideo {
            label: "Mistake at step 2".to_string(),
            url: "/samples/paper-plane/mistake.mp4".to_string(),
            has_mistake: true,
        }],
        expert_video_url: None,
        expert_video_mime: None,
        expert_video_seconds: None,
        gemini_file_name: None,
        analysis_interaction_id: None,
        rejected_reason: None,
        error: None,
        attempts: 0,
        creator_ip_hash: None,
        created_at: "2026-12-31T22:00:00Z".to_string(),
        updated_at: "2026-12-31T22:00:00Z".to_string(),
        published_at: if status == ProcedureStatus::Published {
            Some("2026-12-31T22:00:00Z".to_string())
        } else {
            None
        },
    }
}

async fn send_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    ip: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("x-forwarded-for", ip);
    let req = if let Some(json_body) = body {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
        builder.body(Body::from(json_body.to_string())).unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    let parsed: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, parsed)
}

#[tokio::test]
async fn session_routes_cover_404_quota_evidence_idempotent_events_finish_and_record() {
    let tmp = TempWatchbackDb::new().unwrap();
    tmp.db()
        .insert_procedure(&proc_row("proc000001", "paper-plane", ProcedureStatus::Published))
        .unwrap();
    tmp.db()
        .insert_procedure(&proc_row("proc000002", "draft-only", ProcedureStatus::Drafted))
        .unwrap();

    let blob = Arc::new(MemoryBlobStore::new());
    let state = AppState::for_tests(
        tmp.shared_db(),
        FeatureFlags::default(), // live disabled
        Limits::default(),
        Arc::new(GeminiHttpClient::new(None)),
        blob.clone(),
    );
    let app = build_router(state);

    // Unpublished procedure -> 404
    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/sessions",
        "10.0.0.1",
        Some(json!({
            "procedure_slug": "draft-only",
            "mode": "sample",
            "sample_index": 0,
            "want_voice": "live"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Published procedure with live disabled -> 200 with voice.kind = "clips" and null tokens
    let (status, created) = send_json(
        &app,
        Method::POST,
        "/api/sessions",
        "10.0.0.1",
        Some(json!({
            "procedure_slug": "paper-plane",
            "mode": "sample",
            "sample_index": 0,
            "want_voice": "live"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let session_id = created["session_id"].as_str().unwrap().to_string();
    assert_eq!(session_id.len(), 21);
    assert_eq!(created["voice"]["kind"], "clips");
    assert!(created["voice"]["interaction_id"].is_null());
    assert!(created["voice"]["auth_token"].is_null());
    assert_eq!(
        created["sample_video_url"],
        "/samples/paper-plane/mistake.mp4"
    );

    // 10 sessions per IP/hour succeed (1 created above + 9 more), 11th returns 429
    for _ in 0..9 {
        let (st, _) = send_json(
            &app,
            Method::POST,
            "/api/sessions",
            "10.0.0.1",
            Some(json!({
                "procedure_slug": "paper-plane",
                "mode": "camera",
                "sample_index": null,
                "want_voice": "clips"
            })),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
    }
    let (st_429, _) = send_json(
        &app,
        Method::POST,
        "/api/sessions",
        "10.0.0.1",
        Some(json!({
            "procedure_slug": "paper-plane",
            "mode": "camera",
            "sample_index": null,
            "want_voice": "clips"
        })),
    )
    .await;
    assert_eq!(st_429, StatusCode::TOO_MANY_REQUESTS);

    // Upload evidence frame -> stored at sessions/{id}/evidence/{frame_seq}.jpg
    let frame_b64 = base64::engine::general_purpose::STANDARD.encode(b"fake-jpeg-bytes");
    let (st_ev, ev_body) = send_json(
        &app,
        Method::POST,
        &format!("/api/sessions/{session_id}/evidence"),
        "10.0.0.2",
        Some(json!({ "frame_seq": 4, "image_b64": frame_b64 })),
    )
    .await;
    assert_eq!(st_ev, StatusCode::OK);
    let expected_key = format!("sessions/{session_id}/evidence/4.jpg");
    let evidence_url = ev_body["url"].as_str().unwrap().to_string();
    assert!(evidence_url.ends_with(&expected_key));
    assert!(blob.stored.lock().unwrap().contains_key(&expected_key));

    // Post event batch twice -> accepted 3 then accepted 0
    let events_payload = json!({
        "events": [
            { "seq": 1, "at_ms": 0, "type": "step_started", "step_id": "s1", "payload": { "step_index": 0 } },
            { "seq": 2, "at_ms": 4000, "type": "step_finished", "step_id": "s1", "payload": { "outcome": "verified", "p_done": 0.91, "frame_seq": 4, "evidence_url": evidence_url } },
            { "seq": 3, "at_ms": 4000, "type": "step_started", "step_id": "s2", "payload": { "step_index": 1 } }
        ]
    });
    let (st_e1, e1) = send_json(
        &app,
        Method::POST,
        &format!("/api/sessions/{session_id}/events"),
        "10.0.0.2",
        Some(events_payload.clone()),
    )
    .await;
    assert_eq!(st_e1, StatusCode::OK);
    assert_eq!(e1["accepted"], 3);

    let (st_e2, e2) = send_json(
        &app,
        Method::POST,
        &format!("/api/sessions/{session_id}/events"),
        "10.0.0.2",
        Some(events_payload),
    )
    .await;
    assert_eq!(st_e2, StatusCode::OK);
    assert_eq!(e2["accepted"], 0);

    // Finish session twice -> second finish does not overwrite status or duration_ms
    let (st_f1, f1) = send_json(
        &app,
        Method::POST,
        &format!("/api/sessions/{session_id}/finish"),
        "10.0.0.2",
        Some(json!({ "reason": "completed", "duration_ms": 45000 })),
    )
    .await;
    assert_eq!(st_f1, StatusCode::OK);
    assert_eq!(f1["record_url"], format!("/r/{session_id}"));

    let (st_f2, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/sessions/{session_id}/finish"),
        "10.0.0.2",
        Some(json!({ "reason": "ended_early", "duration_ms": 99000 })),
    )
    .await;
    assert_eq!(st_f2, StatusCode::OK);

    // GET /api/sessions/{id} returns RecordView built by build_record
    let (st_get, rec) = send_json(
        &app,
        Method::GET,
        &format!("/api/sessions/{session_id}"),
        "10.0.0.2",
        None,
    )
    .await;
    assert_eq!(st_get, StatusCode::OK);
    assert_eq!(rec["session"]["status"], "completed");
    assert_eq!(rec["session"]["duration_ms"], 45000);
    assert_eq!(rec["verified_count"], 1);
    assert_eq!(rec["total_steps"], 2);
    assert_eq!(rec["steps"][0]["outcome"], "verified");
    assert_eq!(rec["steps"][0]["frame_saved"], true);
    assert_eq!(rec["steps"][1]["outcome"], "skipped");
}
