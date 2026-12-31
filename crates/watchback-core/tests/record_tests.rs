use serde_json::json;
use watchback_core::record::build_record;
use watchback_core::schema::{
    Check, ClipRange, ProcedureSpec, RecordSessionSummary, SessionEventInput, SessionEventType,
    SessionMode, SessionStatus, Step, StepOutcome, VerificationMode, VoiceKind,
};

fn sample_spec() -> ProcedureSpec {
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
        materials: vec![],
        camera_setup: "Setup.".to_string(),
        estimated_seconds: 40,
        steps: vec![
            mk_step("s1", "Fold in half"),
            mk_step("s2", "Fold top corners"),
            mk_step("s3", "Fold edges again"),
            mk_step("s4", "Fold wings"),
        ],
    }
}

fn sample_session() -> RecordSessionSummary {
    RecordSessionSummary {
        id: "sess_12345678901234567".to_string(),
        mode: SessionMode::Sample,
        voice_kind: VoiceKind::Clips,
        status: SessionStatus::Completed,
        started_at: "2026-12-31T22:00:00Z".to_string(),
        duration_ms: Some(42_000),
    }
}

#[test]
fn build_record_handles_verified_missing_frame_inferred_skipped_and_corrections() {
    let spec = sample_spec();
    let session = sample_session();
    let events = vec![
        SessionEventInput {
            seq: 1,
            at_ms: 0,
            event_type: SessionEventType::StepStarted,
            step_id: Some("s1".to_string()),
            payload: json!({ "step_index": 0 }),
        },
        // s1 inferred (no frame of its own -> should show s2's evidence_url)
        SessionEventInput {
            seq: 2,
            at_ms: 5000,
            event_type: SessionEventType::StepFinished,
            step_id: Some("s1".to_string()),
            payload: json!({
                "outcome": "inferred",
                "p_done": null,
                "frame_seq": null,
                "evidence_url": null
            }),
        },
        SessionEventInput {
            seq: 3,
            at_ms: 5000,
            event_type: SessionEventType::StepStarted,
            step_id: Some("s2".to_string()),
            payload: json!({ "step_index": 1 }),
        },
        // Two mistake_flagged events on s2 out of arrival order (should sort by at_ms)
        SessionEventInput {
            seq: 5,
            at_ms: 9000,
            event_type: SessionEventType::MistakeFlagged,
            step_id: Some("s2".to_string()),
            payload: json!({
                "mistake_id": "m1",
                "label": "Second warning",
                "p": 0.88,
                "frame_seq": 5,
                "evidence_url": "https://blob.example/m2.jpg"
            }),
        },
        SessionEventInput {
            seq: 4,
            at_ms: 6500,
            event_type: SessionEventType::MistakeFlagged,
            step_id: Some("s2".to_string()),
            payload: json!({
                "mistake_id": "m1",
                "label": "Short-edge fold",
                "p": 0.85,
                "frame_seq": 4,
                "evidence_url": "https://blob.example/m1.jpg"
            }),
        },
        // s2 verified with evidence_url
        SessionEventInput {
            seq: 6,
            at_ms: 12_000,
            event_type: SessionEventType::StepFinished,
            step_id: Some("s2".to_string()),
            payload: json!({
                "outcome": "verified",
                "p_done": 0.92,
                "frame_seq": 6,
                "evidence_url": "https://blob.example/s2.jpg"
            }),
        },
        SessionEventInput {
            seq: 7,
            at_ms: 12_000,
            event_type: SessionEventType::StepStarted,
            step_id: Some("s3".to_string()),
            payload: json!({ "step_index": 2 }),
        },
        // s3 verified but evidence_url is null -> frame_saved: false
        SessionEventInput {
            seq: 8,
            at_ms: 20_000,
            event_type: SessionEventType::StepFinished,
            step_id: Some("s3".to_string()),
            payload: json!({
                "outcome": "verified",
                "p_done": 0.91,
                "frame_seq": 8,
                "evidence_url": null
            }),
        },
        // s4 has no step_finished -> skipped
    ];

    let record = build_record(&spec, "paper-plane", &session, &events);
    assert_eq!(record.total_steps, 4);
    assert_eq!(record.verified_count, 3); // s1 inferred, s2 verified, s3 verified
    assert_eq!(record.procedure.slug, "paper-plane");
    assert_eq!(record.procedure.title, "Paper dart plane");

    // s1 inferred borrows s2's evidence_url
    assert_eq!(record.steps[0].outcome, StepOutcome::Inferred);
    assert_eq!(
        record.steps[0].evidence_url.as_deref(),
        Some("https://blob.example/s2.jpg")
    );
    assert!(record.steps[0].frame_saved);

    // s2 verified with frame_saved: true and 2 corrections sorted by at_ms
    assert_eq!(record.steps[1].outcome, StepOutcome::Verified);
    assert!(record.steps[1].frame_saved);
    assert_eq!(
        record.steps[1].evidence_url.as_deref(),
        Some("https://blob.example/s2.jpg")
    );
    assert_eq!(record.steps[1].corrections.len(), 2);
    assert_eq!(record.steps[1].corrections[0].label, "Short-edge fold");
    assert_eq!(record.steps[1].corrections[0].at_ms, 6500);
    assert_eq!(record.steps[1].corrections[1].label, "Second warning");
    assert_eq!(record.steps[1].corrections[1].at_ms, 9000);

    // s3 verified with missing frame
    assert_eq!(record.steps[2].outcome, StepOutcome::Verified);
    assert!(!record.steps[2].frame_saved);
    assert_eq!(record.steps[2].evidence_url, None);

    // s4 missing step_finished -> skipped
    assert_eq!(record.steps[3].outcome, StepOutcome::Skipped);
    assert!(!record.steps[3].frame_saved);
}
