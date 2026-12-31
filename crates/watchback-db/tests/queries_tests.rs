use std::collections::BTreeMap;

use serde_json::json;
use watchback_core::schema::{
    ProcedureSource, ProcedureStatus, SessionEventInput, SessionEventType, SessionMode,
    SessionStatus, VoiceKind,
};
use watchback_db::ids::{hash_ip, new_procedure_id, new_session_id, slug_for};
use watchback_db::{DbStoreError, ProcedureRow, SessionRow, TempWatchbackDb};

fn sample_procedure(id: &str, slug: &str) -> ProcedureRow {
    ProcedureRow {
        id: id.to_string(),
        slug: slug.to_string(),
        source: ProcedureSource::User,
        status: ProcedureStatus::Created,
        title: Some("Paper dart plane".to_string()),
        spec: None,
        spec_version: 0,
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
        creator_ip_hash: Some("hash1".to_string()),
        created_at: "2026-12-31T22:00:00Z".to_string(),
        updated_at: "2026-12-31T22:00:00Z".to_string(),
        published_at: None,
    }
}

#[test]
fn ids_and_hashing_follow_schema_conventions() {
    assert_eq!(new_procedure_id().len(), 10);
    assert_eq!(new_session_id().len(), 21);
    let slug = slug_for("Paper Dart Plane!");
    assert!(slug.starts_with("paper-dart-plane-"));
    let h1 = hash_ip("127.0.0.1", "salt-a");
    let h2 = hash_ip("127.0.0.1", "salt-b");
    assert_eq!(h1.len(), 64);
    assert_ne!(h1, h2);
}

#[test]
fn procedures_crud_unique_slug_and_optimistic_spec_version() {
    let tmp = TempWatchbackDb::new().unwrap();
    let db = tmp.db();

    let p = sample_procedure("proc000001", "paper-plane");
    db.insert_procedure(&p).unwrap();

    // Duplicate slug rejected
    let dup = sample_procedure("proc000002", "paper-plane");
    assert!(matches!(
        db.insert_procedure(&dup),
        Err(DbStoreError::Conflict(_))
    ));

    let fetched = db.get_procedure_by_id("proc000001").unwrap().unwrap();
    assert_eq!(fetched.slug, "paper-plane");
    let by_slug = db.get_procedure_by_slug("paper-plane").unwrap().unwrap();
    assert_eq!(by_slug.id, "proc000001");

    // Optimistic version match succeeds
    let updated = db
        .update_procedure("proc000001", Some(0), |row| {
            row.status = ProcedureStatus::Drafted;
            row.spec_version = 1;
        })
        .unwrap();
    assert_eq!(updated.spec_version, 1);
    assert_eq!(updated.status, ProcedureStatus::Drafted);

    // Stale expected spec_version returns VersionConflict
    let stale = db.update_procedure("proc000001", Some(0), |row| {
        row.spec_version = 2;
    });
    assert!(matches!(stale, Err(DbStoreError::VersionConflict)));
}

#[test]
fn sessions_events_idempotency_finish_idempotency_and_tts_cache() {
    let tmp = TempWatchbackDb::new().unwrap();
    let db = tmp.db();

    db.insert_procedure(&sample_procedure("proc000001", "paper-plane"))
        .unwrap();

    let sess = SessionRow {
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
    };
    db.insert_session(&sess).unwrap();

    let batch = vec![
        SessionEventInput {
            seq: 2,
            at_ms: 1000,
            event_type: SessionEventType::StepStarted,
            step_id: Some("s1".to_string()),
            payload: json!({ "step_index": 0 }),
        },
        SessionEventInput {
            seq: 1,
            at_ms: 0,
            event_type: SessionEventType::SessionStarted,
            step_id: None,
            payload: json!({ "mode": "sample", "voice_kind": "clips" }),
        },
        SessionEventInput {
            seq: 3,
            at_ms: 5000,
            event_type: SessionEventType::StepFinished,
            step_id: Some("s1".to_string()),
            payload: json!({ "outcome": "verified", "p_done": 0.9, "frame_seq": 3, "evidence_url": "https://blob/3.jpg" }),
        },
    ];

    // First append accepts all 3; retry accepts 0 and stores no duplicates
    assert_eq!(
        db.append_events("sess_0000000000000001", &batch).unwrap(),
        3
    );
    assert_eq!(
        db.append_events("sess_0000000000000001", &batch).unwrap(),
        0
    );

    // list_events returns rows sorted by seq ascending
    let events = db.list_events("sess_0000000000000001").unwrap();
    assert_eq!(events.len(), 3);
    assert_eq!(
        events.iter().map(|e| e.seq).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );

    // Finish session is idempotent (second finish does not overwrite)
    let f1 = db
        .finish_session(
            "sess_0000000000000001",
            SessionStatus::Completed,
            "2026-12-31T22:01:00Z",
            60_000,
        )
        .unwrap()
        .unwrap();
    assert_eq!(f1.status, SessionStatus::Completed);
    assert_eq!(f1.duration_ms, Some(60_000));

    let f2 = db
        .finish_session(
            "sess_0000000000000001",
            SessionStatus::EndedEarly,
            "2026-12-31T22:02:00Z",
            120_000,
        )
        .unwrap()
        .unwrap();
    assert_eq!(f2.status, SessionStatus::Completed);
    assert_eq!(f2.duration_ms, Some(60_000));

    // TTS cache
    assert_eq!(db.get_tts_cache("abc").unwrap(), None);
    db.put_tts_cache("abc", "https://blob/abc.wav", "2026-12-31T22:00:00Z")
        .unwrap();
    assert_eq!(
        db.get_tts_cache("abc").unwrap().as_deref(),
        Some("https://blob/abc.wav")
    );
}
