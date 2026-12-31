use watchback_core::schema::{
    check_json_schema, normalize_draft, parse_mark, procedure_draft_json_schema, Check,
    DraftError, DraftMistake, DraftStep, ProcedureDraft, VerificationMode,
};

fn sample_check(question: &str) -> Check {
    Check {
        question: question.to_string(),
        yes_means: "Result is visible.".to_string(),
        no_means: "Previous state is visible.".to_string(),
    }
}

fn sample_draft_step(title: &str, start: &str, end: &str, done: &str) -> DraftStep {
    DraftStep {
        title: title.to_string(),
        instruction: format!("Do {title}."),
        detail: String::new(),
        clip_start: start.to_string(),
        clip_end: end.to_string(),
        done_frame: done.to_string(),
        expected_seconds: 15,
        done_check: sample_check(&format!("Is {title} done?")),
        mistakes: vec![],
    }
}

fn base_draft(steps: Vec<DraftStep>) -> ProcedureDraft {
    ProcedureDraft {
        title: "Paper dart plane".to_string(),
        summary: "Fold a paper dart plane from one sheet of paper.".to_string(),
        materials: vec!["One sheet of paper".to_string()],
        camera_setup: "Point the camera down at the desk.".to_string(),
        rejected_reason: String::new(),
        steps,
    }
}

#[test]
fn parse_mark_handles_valid_and_invalid_strings() {
    assert_eq!(parse_mark("01:05").unwrap(), 65.0);
    assert_eq!(parse_mark("0:07").unwrap(), 7.0);
    assert_eq!(parse_mark("00:00").unwrap(), 0.0);
    assert_eq!(parse_mark("02:30.5").unwrap(), 150.5);
    assert!(parse_mark("abc").is_err());
    assert!(parse_mark("01:65").is_err());
    assert!(parse_mark("").is_err());
    assert!(parse_mark("-1:00").is_err());
}

#[test]
fn normalize_draft_assigns_step_and_mistake_ids() {
    let mut step1 = sample_draft_step("Fold in half", "00:05", "00:15", "00:14");
    step1.mistakes = vec![
        DraftMistake {
            label: "Wrong side".to_string(),
            check: sample_check("Folded short side?"),
            correction: "Unfold and fold lengthwise.".to_string(),
        },
        DraftMistake {
            label: "Crooked".to_string(),
            check: sample_check("Edges misaligned?"),
            correction: "Align the long edges.".to_string(),
        },
    ];
    let step2 = sample_draft_step("Fold top corners", "00:20", "00:35", "00:34");

    let spec = normalize_draft(base_draft(vec![step1, step2]), 90.0).unwrap();
    assert_eq!(spec.schema_version, 1);
    assert_eq!(spec.steps.len(), 2);
    assert_eq!(spec.steps[0].id, "s1");
    assert_eq!(spec.steps[1].id, "s2");
    assert_eq!(spec.steps[0].mistakes[0].id, "m1");
    assert_eq!(spec.steps[0].mistakes[1].id, "m2");
    assert!(spec
        .steps
        .iter()
        .all(|s| s.verification == VerificationMode::Auto));
    assert_eq!(spec.estimated_seconds, 30);
}

#[test]
fn normalize_draft_sorts_steps_by_clip_start() {
    let late = sample_draft_step("Second", "00:30", "00:45", "00:44");
    let early = sample_draft_step("First", "00:05", "00:20", "00:18");

    let spec = normalize_draft(base_draft(vec![late, early]), 90.0).unwrap();
    assert_eq!(spec.steps[0].title, "First");
    assert_eq!(spec.steps[0].id, "s1");
    assert_eq!(spec.steps[1].title, "Second");
    assert_eq!(spec.steps[1].id, "s2");
}

#[test]
fn normalize_draft_clamps_marks_into_video_duration() {
    let step = sample_draft_step("Late done", "00:10", "09:59", "09:59");
    let spec = normalize_draft(base_draft(vec![step]), 90.0).unwrap();
    assert_eq!(spec.steps[0].done_frame_s, 90.0);
    assert_eq!(spec.steps[0].clip.end_s, 90.0);
    assert_eq!(spec.steps[0].clip.start_s, 10.0);
}

#[test]
fn normalize_draft_caps_steps_at_12_and_mistakes_at_2() {
    let mut steps = Vec::new();
    for i in 0..14 {
        let mut step = sample_draft_step(
            &format!("Step {}", i + 1),
            &format!("00:{:02}", i * 4),
            &format!("00:{:02}", i * 4 + 3),
            &format!("00:{:02}", i * 4 + 2),
        );
        step.mistakes = vec![
            DraftMistake {
                label: "M1".to_string(),
                check: sample_check("M1?"),
                correction: "Fix 1.".to_string(),
            },
            DraftMistake {
                label: "M2".to_string(),
                check: sample_check("M2?"),
                correction: "Fix 2.".to_string(),
            },
            DraftMistake {
                label: "M3".to_string(),
                check: sample_check("M3?"),
                correction: "Fix 3.".to_string(),
            },
        ];
        steps.push(step);
    }

    let spec = normalize_draft(base_draft(steps), 120.0).unwrap();
    assert_eq!(spec.steps.len(), 12);
    assert_eq!(spec.steps[11].id, "s12");
    assert_eq!(spec.steps[0].mistakes.len(), 2);
    assert_eq!(spec.steps[0].mistakes[1].id, "m2");
}

#[test]
fn normalize_draft_truncates_overlong_strings() {
    let mut step = sample_draft_step("Long", "00:01", "00:10", "00:09");
    step.done_check.question = "q".repeat(300);

    let spec = normalize_draft(base_draft(vec![step]), 60.0).unwrap();
    assert_eq!(spec.steps[0].done_check.question.chars().count(), 200);
}

#[test]
fn normalize_draft_rejects_when_rejected_reason_present() {
    let mut draft = base_draft(vec![]);
    draft.rejected_reason = "Shows electrical work.".to_string();

    let err = normalize_draft(draft, 60.0).unwrap_err();
    match err {
        DraftError::Rejected(rej) => assert_eq!(rej.reason, "Shows electrical work."),
        other => panic!("expected DraftError::Rejected, got {other:?}"),
    }
}

#[test]
fn gemini_json_schemas_have_expected_top_level_properties() {
    let draft_schema = procedure_draft_json_schema();
    assert_eq!(draft_schema["type"], "object");
    assert!(draft_schema["properties"]["rejected_reason"].is_object());
    assert!(draft_schema["properties"]["steps"].is_object());

    let check_schema = check_json_schema();
    assert_eq!(check_schema["type"], "object");
    assert!(check_schema["properties"]["question"].is_object());
    assert!(check_schema["properties"]["yes_means"].is_object());
    assert!(check_schema["properties"]["no_means"].is_object());
}
