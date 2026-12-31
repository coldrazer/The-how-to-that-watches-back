use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use base64::Engine as _;
use serde_json::Value;
use tower::ServiceExt;
use watchback_core::question_batch::{build_question_batch, BATCH_VERSION};
use watchback_core::schema::{
    Check, ClipRange, Mistake, ProcedureSource, ProcedureSpec, ProcedureStatus, SessionMode,
    SessionStatus, Step, VerificationMode, VoiceKind,
};
use watchback_db::quota::Limits;
use watchback_db::{ProcedureRow, SessionRow, TempWatchbackDb};
use watchback_server::blob::MemoryBlobStore;
use watchback_server::gemini::verify::{
    verify_frame, DecisionAnswer, DecisionRequest, DecisionResponse, DecisionsClient,
    VerifyFrameArgs,
};
use watchback_server::gemini::GeminiApiError;
use watchback_server::{build_router, AppState, FeatureFlags};

fn check(q: &str) -> Check {
    Check {
        question: q.to_string(),
        yes_means: "Yes description.".to_string(),
        no_means: "No description.".to_string(),
    }
}

fn fixture_spec() -> ProcedureSpec {
    ProcedureSpec {
        schema_version: 1,
        title: "Paper dart plane".to_string(),
        summary: "Fold a paper plane.".to_string(),
        materials: vec!["Paper".to_string()],
        camera_setup: "Point camera down.".to_string(),
        estimated_seconds: 30,
        steps: vec![
            Step {
                id: "s1".to_string(),
                title: "Fold in half".to_string(),
                instruction: "Fold lengthwise.".to_string(),
                detail: String::new(),
                clip: ClipRange {
                    start_s: 0.0,
                    end_s: 10.0,
                },
                done_frame_s: 9.0,
                expected_seconds: 10,
                done_check: check("Is the paper folded in half lengthwise?"),
                mistakes: vec![],
                verification: VerificationMode::Auto,
            },
            Step {
                id: "s2".to_string(),
                title: "Fold top corners".to_string(),
                instruction: "Fold both top corners to the center crease.".to_string(),
                detail: String::new(),
                clip: ClipRange {
                    start_s: 10.0,
                    end_s: 20.0,
                },
                done_frame_s: 19.0,
                expected_seconds: 10,
                done_check: check("Are both top corners folded to the center crease?"),
                mistakes: vec![Mistake {
                    id: "m1".to_string(),
                    label: "Short edge".to_string(),
                    check: check("Are corners folded to the wrong edge?"),
                    correction: "Fold to the center crease instead.".to_string(),
                }],
                verification: VerificationMode::Auto,
            },
            Step {
                id: "s3".to_string(),
                title: "Fold wings".to_string(),
                instruction: "Fold wings down.".to_string(),
                detail: String::new(),
                clip: ClipRange {
                    start_s: 20.0,
                    end_s: 30.0,
                },
                done_frame_s: 29.0,
                expected_seconds: 10,
                done_check: check("Are both wings folded down?"),
                mistakes: vec![],
                verification: VerificationMode::Auto,
            },
        ],
    }
}

struct FakeDecisions {
    result: Mutex<Result<DecisionResponse, GeminiApiError>>,
    captured: Mutex<Vec<DecisionRequest>>,
}

impl FakeDecisions {
    fn ok(answers: BTreeMap<String, f64>) -> Self {
        let mapped = answers
            .into_iter()
            .map(|(k, p)| {
                (
                    k,
                    DecisionAnswer {
                        answer_type: "noul".to_string(),
                        noul: Some(p),
                        confidence: Some(0.95),
                    },
                )
            })
            .collect();
        Self {
            result: Mutex::new(Ok(DecisionResponse { answers: mapped })),
            captured: Mutex::new(Vec::new()),
        }
    }

    fn safety_block(code: &str) -> Self {
        Self {
            result: Mutex::new(Err(GeminiApiError::SafetyBlocked {
                code: code.to_string(),
                message: "Blocked by safety filter".to_string(),
            })),
            captured: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl DecisionsClient for FakeDecisions {
    async fn create(&self, request: DecisionRequest) -> Result<DecisionResponse, GeminiApiError> {
        self.captured.lock().unwrap().push(request);
        self.result.lock().unwrap().clone()
    }
}

#[test]
fn question_batch_matches_middle_and_last_step_spec() {
    assert_eq!(BATCH_VERSION, 1);
    let spec = fixture_spec();

    // Middle step with 1 mistake: keys are done, m1, next_done, in_view
    let mid = build_question_batch(&spec.steps[1], Some(&spec.steps[2]));
    let keys: Vec<&str> = mid.keys().map(String::as_str).collect();
    assert_eq!(keys, vec!["done", "in_view", "m1", "next_done"]);
    assert!(mid["done"]
        .instructions
        .ends_with("Judge only the LEARNER photo."));
    assert!(mid["m1"]
        .instructions
        .ends_with("Judge only the LEARNER photo."));
    assert!(mid["next_done"]
        .instructions
        .ends_with("Judge only the LEARNER photo."));
    assert_eq!(
        mid["in_view"].instructions,
        "Are a person's hands or the item being worked on clearly visible in the LEARNER photo?"
    );

    // Last step has no next_done
    let last = build_question_batch(&spec.steps[2], None);
    assert!(!last.contains_key("next_done"));
    assert!(last.contains_key("done"));
    assert!(last.contains_key("in_view"));
}

#[tokio::test]
async fn verify_frame_maps_probabilities_reference_blocks_and_safety_blocks() {
    let spec = fixture_spec();
    let fake = FakeDecisions::ok(BTreeMap::from([
        ("done".to_string(), 0.91),
        ("m1".to_string(), 0.05),
        ("next_done".to_string(), 0.02),
        ("in_view".to_string(), 0.99),
    ]));

    // With reference photo -> 2 image blocks, reference first at "low"
    let verdict = verify_frame(
        &fake,
        VerifyFrameArgs {
            spec: &spec,
            step_id: "s2",
            seq: 7,
            frame_b64: "bGVhcm5lcg==",
            reference_b64: Some("cmVm"),
            learner_resolution: "medium",
        },
    )
    .await
    .unwrap();

    assert_eq!(verdict.seq, 7);
    assert_eq!(verdict.step_id, "s2");
    assert_eq!(verdict.p_done, 0.91);
    assert_eq!(verdict.p_next_done, Some(0.02));
    assert_eq!(verdict.p_in_view, 0.99);
    assert_eq!(verdict.mistakes.len(), 1);
    assert_eq!(verdict.mistakes[0].id, "m1");
    assert_eq!(verdict.mistakes[0].p, 0.05);
    assert!(!verdict.blocked);

    let reqs = fake.captured.lock().unwrap();
    let image_blocks: Vec<&Value> = reqs[0]
        .input
        .iter()
        .filter(|b| b["type"] == "image")
        .collect();
    assert_eq!(image_blocks.len(), 2);
    assert_eq!(image_blocks[0]["data"], "cmVm");
    assert_eq!(image_blocks[0]["resolution"], "low");
    assert_eq!(image_blocks[1]["data"], "bGVhcm5lcg==");
    assert_eq!(image_blocks[1]["resolution"], "medium");
    drop(reqs);

    // Without reference photo -> 1 image block
    let _ = verify_frame(
        &fake,
        VerifyFrameArgs {
            spec: &spec,
            step_id: "s2",
            seq: 8,
            frame_b64: "bGVhcm5lcg==",
            reference_b64: None,
            learner_resolution: "medium",
        },
    )
    .await
    .unwrap();
    let reqs = fake.captured.lock().unwrap();
    let image_blocks: Vec<&Value> = reqs[1]
        .input
        .iter()
        .filter(|b| b["type"] == "image")
        .collect();
    assert_eq!(image_blocks.len(), 1);

    // Safety block -> blocked: true with zero probabilities
    let blocked_fake = FakeDecisions::safety_block("image_safety");
    let blocked_verdict = verify_frame(
        &blocked_fake,
        VerifyFrameArgs {
            spec: &spec,
            step_id: "s2",
            seq: 9,
            frame_b64: "bGVhcm5lcg==",
            reference_b64: None,
            learner_resolution: "medium",
        },
    )
    .await
    .unwrap();
    assert!(blocked_verdict.blocked);
    assert_eq!(blocked_verdict.p_done, 0.0);
    assert_eq!(blocked_verdict.p_in_view, 0.0);
    assert_eq!(blocked_verdict.p_next_done, Some(0.0));
    assert_eq!(blocked_verdict.mistakes[0].p, 0.0);
}

#[tokio::test]
async fn verify_route_returns_404_413_429_and_200() {
    let tmp = TempWatchbackDb::new().unwrap();
    let spec = fixture_spec();
    let proc_row = ProcedureRow {
        id: "proc000001".to_string(),
        slug: "paper-plane".to_string(),
        source: ProcedureSource::Builtin,
        status: ProcedureStatus::Published,
        title: Some(spec.title.clone()),
        spec: Some(spec),
        spec_version: 1,
        calibration: None,
        reference_frames: BTreeMap::new(),
        clips: BTreeMap::new(),
        sample_videos: vec![],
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
        published_at: Some("2026-12-31T22:00:00Z".to_string()),
    };
    tmp.db().insert_procedure(&proc_row).unwrap();
    tmp.db()
        .insert_session(&SessionRow {
            id: "sess_0000000000000001".to_string(),
            procedure_id: "proc000001".to_string(),
            spec_version: 1,
            mode: SessionMode::Sample,
            voice_kind: VoiceKind::Clips,
            status: SessionStatus::Active,
            live_interaction_id: None,
            ip_hash: Some("ip1".to_string()),
            started_at: "2026-12-31T22:00:00Z".to_string(),
            ended_at: None,
            duration_ms: None,
        })
        .unwrap();

    let mut limits = Limits::default();
    limits.verify_calls_per_day = 1;

    let fake = Arc::new(FakeDecisions::ok(BTreeMap::from([
        ("done".to_string(), 0.88),
        ("next_done".to_string(), 0.12),
        ("in_view".to_string(), 0.97),
    ])));
    let state = AppState::for_tests(
        tmp.shared_db(),
        FeatureFlags::default(),
        limits,
        fake,
        Arc::new(MemoryBlobStore::new()),
    );
    let app = build_router(state);

    let small_frame = base64::engine::general_purpose::STANDARD.encode(vec![0u8; 64]);
    let huge_frame = base64::engine::general_purpose::STANDARD.encode(vec![0u8; 48_001]);

    // 404 for unknown session
    let res_404 = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/sessions/unknown_session_id_000/verify")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "seq": 1, "step_id": "s1", "frame_b64": small_frame })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_404.status(), StatusCode::NOT_FOUND);

    // 413 for frame > 48,000 bytes
    let res_413 = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/sessions/sess_0000000000000001/verify")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "seq": 1, "step_id": "s1", "frame_b64": huge_frame })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_413.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // First valid verify -> 200
    let res_200 = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/sessions/sess_0000000000000001/verify")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "seq": 1, "step_id": "s1", "frame_b64": small_frame })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_200.status(), StatusCode::OK);
    let body = axum::body::to_bytes(res_200.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["p_done"], 0.88);
    assert_eq!(json["seq"], 1);

    // Second verify exceeds daily limit (set to 1) -> 429
    let res_429 = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/sessions/sess_0000000000000001/verify")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "seq": 2, "step_id": "s1", "frame_b64": small_frame })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res_429.status(), StatusCode::TOO_MANY_REQUESTS);
}
