use watchback_core::constants::{CONFIRM_DELAY_MS, SESSION_MAX_MS};
use watchback_core::schema::{
    Check, CheckResultKind, CheckSource, ClipRange, EngineContext, EngineEffect, EngineEvent,
    EngineStatus, FinishReason, Mistake, MistakeProbability, ProcedureSpec, SessionEventType,
    SessionMode, Step, StepOutcome, Verdict, VerificationMode, VoiceEventKind, VoiceKind,
};
use watchback_core::step_engine::{initial_state, reduce};

fn check(q: &str) -> Check {
    Check {
        question: q.to_string(),
        yes_means: "Yes.".to_string(),
        no_means: "No.".to_string(),
    }
}

fn fixture_ctx() -> EngineContext {
    EngineContext {
        spec: ProcedureSpec {
            schema_version: 1,
            title: "Paper dart plane".to_string(),
            summary: "Fold a paper plane.".to_string(),
            materials: vec!["Paper".to_string()],
            camera_setup: "Point the camera at the desk.".to_string(),
            estimated_seconds: 45,
            steps: vec![
                Step {
                    id: "s1".to_string(),
                    title: "Fold in half".to_string(),
                    instruction: "Fold the sheet in half lengthwise.".to_string(),
                    detail: String::new(),
                    clip: ClipRange {
                        start_s: 0.0,
                        end_s: 10.0,
                    },
                    done_frame_s: 9.0,
                    expected_seconds: 10,
                    done_check: check("Folded in half?"),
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
                        end_s: 25.0,
                    },
                    done_frame_s: 24.0,
                    expected_seconds: 20,
                    done_check: check("Top corners folded?"),
                    mistakes: vec![Mistake {
                        id: "m1".to_string(),
                        label: "Short-edge fold".to_string(),
                        check: check("Corners folded to the wrong edge?"),
                        correction: "Unfold and bring the two top corners to the center line."
                            .to_string(),
                    }],
                    verification: VerificationMode::Auto,
                },
                Step {
                    id: "s3".to_string(),
                    title: "Fold wings".to_string(),
                    instruction: "Fold each wing down along the bottom edge.".to_string(),
                    detail: String::new(),
                    clip: ClipRange {
                        start_s: 25.0,
                        end_s: 40.0,
                    },
                    done_frame_s: 39.0,
                    expected_seconds: 15,
                    done_check: check("Wings folded?"),
                    mistakes: vec![],
                    verification: VerificationMode::Auto,
                },
            ],
        },
        calibration: None,
    }
}

fn make_verdict(seq: u32, step_id: &str) -> Verdict {
    Verdict {
        seq,
        step_id: step_id.to_string(),
        p_done: 0.1,
        p_next_done: Some(0.1),
        p_in_view: 0.95,
        mistakes: vec![],
        latency_ms: 200,
        blocked: false,
    }
}

fn start_engine(ctx: &EngineContext) -> (watchback_core::schema::EngineState, Vec<EngineEffect>) {
    reduce(
        &initial_state(),
        &EngineEvent::Start {
            at_ms: 0,
            mode: SessionMode::Camera,
            voice_kind: VoiceKind::Clips,
        },
        ctx,
    )
}

#[test]
fn start_logs_session_and_step_and_speaks_camera_setup_and_step1() {
    let ctx = fixture_ctx();
    let (state, effects) = start_engine(&ctx);
    assert_eq!(state.status, EngineStatus::Running);
    assert_eq!(state.step_index, 0);

    assert!(effects.iter().any(|e| matches!(
        e,
        EngineEffect::Log { event } if event.event_type == SessionEventType::SessionStarted
    )));
    assert!(effects.iter().any(|e| matches!(
        e,
        EngineEffect::Log { event } if event.event_type == SessionEventType::StepStarted
    )));
    let say = effects.iter().find_map(|e| match e {
        EngineEffect::Say { event } => Some(event),
        _ => None,
    });
    let say = say.expect("expected start say effect");
    assert_eq!(say.kind, VoiceEventKind::Start);
    assert_eq!(say.clip_keys, vec!["camera_setup", "s1.instruction"]);
}

#[test]
fn one_hit_emits_verify_now_and_two_in_a_row_pass_with_frame_seq() {
    let ctx = fixture_ctx();
    let (s, _) = start_engine(&ctx);

    let mut v1 = make_verdict(1, "s1");
    v1.p_done = 0.80;
    let (s, e1) = reduce(&s, &EngineEvent::Verdict { at_ms: 2500, verdict: v1 }, &ctx);
    assert_eq!(s.step_index, 0);
    assert!(e1
        .iter()
        .any(|e| matches!(e, EngineEffect::VerifyNow { delay_ms } if *delay_ms == CONFIRM_DELAY_MS)));

    let mut v2 = make_verdict(2, "s1");
    v2.p_done = 0.82;
    let (s, e2) = reduce(&s, &EngineEvent::Verdict { at_ms: 3200, verdict: v2 }, &ctx);
    assert_eq!(s.step_index, 1);
    assert_eq!(s.outcomes.len(), 1);
    assert_eq!(s.outcomes[0].outcome, StepOutcome::Verified);

    let finished = e2
        .iter()
        .find_map(|e| match e {
            EngineEffect::Log { event } if event.event_type == SessionEventType::StepFinished => {
                Some(event)
            }
            _ => None,
        })
        .expect("step_finished log");
    assert_eq!(finished.payload["outcome"], "verified");
    assert_eq!(finished.payload["frame_seq"], 2);

    let say = e2
        .iter()
        .find_map(|e| match e {
            EngineEffect::Say { event } => Some(event),
            _ => None,
        })
        .expect("step_passed say");
    assert_eq!(say.kind, VoiceEventKind::StepPassed);
    assert_eq!(say.clip_keys, vec!["sys.got_it", "s2.instruction"]);
}

#[test]
fn instant_pass_passes_on_single_high_confidence_verdict() {
    let ctx = fixture_ctx();
    let (s, _) = start_engine(&ctx);

    let mut v1 = make_verdict(1, "s1");
    v1.p_done = 0.96;
    let (s, _) = reduce(&s, &EngineEvent::Verdict { at_ms: 2500, verdict: v1 }, &ctx);
    assert_eq!(s.step_index, 1);
    assert_eq!(s.outcomes[0].outcome, StepOutcome::Verified);
}

#[test]
fn low_verdict_between_two_highs_resets_done_streak() {
    let ctx = fixture_ctx();
    let (s, _) = start_engine(&ctx);

    let mut v1 = make_verdict(1, "s1");
    v1.p_done = 0.80;
    let (s, _) = reduce(&s, &EngineEvent::Verdict { at_ms: 2500, verdict: v1 }, &ctx);

    let mut v2 = make_verdict(2, "s1");
    v2.p_done = 0.30;
    let (s, _) = reduce(&s, &EngineEvent::Verdict { at_ms: 3200, verdict: v2 }, &ctx);
    assert_eq!(s.done_streak, 0);

    let mut v3 = make_verdict(3, "s1");
    v3.p_done = 0.80;
    let (s, _) = reduce(&s, &EngineEvent::Verdict { at_ms: 5700, verdict: v3 }, &ctx);
    assert_eq!(s.step_index, 0);
    assert_eq!(s.done_streak, 1);
}

#[test]
fn inferred_pass_marks_current_inferred_and_next_verified() {
    let ctx = fixture_ctx();
    let (s, _) = start_engine(&ctx);

    let mut v1 = make_verdict(1, "s1");
    v1.p_next_done = Some(0.80);
    let (s, _) = reduce(&s, &EngineEvent::Verdict { at_ms: 2500, verdict: v1 }, &ctx);

    let mut v2 = make_verdict(2, "s1");
    v2.p_next_done = Some(0.81);
    let (s, e2) = reduce(&s, &EngineEvent::Verdict { at_ms: 3200, verdict: v2 }, &ctx);

    assert_eq!(s.step_index, 2);
    assert_eq!(s.outcomes.len(), 2);
    assert_eq!(s.outcomes[0].step_id, "s1");
    assert_eq!(s.outcomes[0].outcome, StepOutcome::Inferred);
    assert_eq!(s.outcomes[1].step_id, "s2");
    assert_eq!(s.outcomes[1].outcome, StepOutcome::Verified);

    let say = e2
        .iter()
        .find_map(|e| match e {
            EngineEffect::Say { event } => Some(event),
            _ => None,
        })
        .expect("inferred say");
    assert_eq!(say.clip_keys, vec!["sys.inferred", "s3.instruction"]);
}

#[test]
fn mistake_streak_cooldown_and_max_spoken_limit() {
    let ctx = fixture_ctx();
    let (s, _) = start_engine(&ctx);
    let mut pass_s1 = make_verdict(1, "s1");
    pass_s1.p_done = 0.96;
    let (s, _) = reduce(&s, &EngineEvent::Verdict { at_ms: 2000, verdict: pass_s1 }, &ctx);
    assert_eq!(s.step_index, 1);

    let mk = |seq: u32| {
        let mut v = make_verdict(seq, "s2");
        v.mistakes = vec![MistakeProbability {
            id: "m1".to_string(),
            p: 0.85,
        }];
        v
    };

    // First mistake streak -> speaks
    let (s, _) = reduce(&s, &EngineEvent::Verdict { at_ms: 4000, verdict: mk(2) }, &ctx);
    let (s, e) = reduce(&s, &EngineEvent::Verdict { at_ms: 4700, verdict: mk(3) }, &ctx);
    assert!(e.iter().any(|x| matches!(
        x,
        EngineEffect::Log { event } if event.event_type == SessionEventType::MistakeFlagged
    )));
    let say = e
        .iter()
        .find_map(|x| match x {
            EngineEffect::Say { event } => Some(event),
            _ => None,
        })
        .expect("first mistake spoken");
    assert_eq!(say.kind, VoiceEventKind::Mistake);
    assert_eq!(say.clip_keys, vec!["s2.m1"]);

    // Inside 15_000 ms cooldown -> silent
    let (s, _) = reduce(&s, &EngineEvent::Verdict { at_ms: 10_000, verdict: mk(4) }, &ctx);
    let (s, e) = reduce(&s, &EngineEvent::Verdict { at_ms: 10_700, verdict: mk(5) }, &ctx);
    assert!(!e.iter().any(|x| matches!(x, EngineEffect::Say { .. })));

    // After 15_000 ms -> speaks second time
    let (s, _) = reduce(&s, &EngineEvent::Verdict { at_ms: 20_000, verdict: mk(6) }, &ctx);
    let (s, e) = reduce(&s, &EngineEvent::Verdict { at_ms: 20_700, verdict: mk(7) }, &ctx);
    assert!(e
        .iter()
        .any(|x| matches!(x, EngineEffect::Say { event } if event.kind == VoiceEventKind::Mistake)));

    // Third time even after cooldown -> silent (MAX_SPOKEN_PER_MISTAKE = 2)
    let (s, _) = reduce(&s, &EngineEvent::Verdict { at_ms: 40_000, verdict: mk(8) }, &ctx);
    let (_s, e) = reduce(&s, &EngineEvent::Verdict { at_ms: 40_700, verdict: mk(9) }, &ctx);
    assert!(!e.iter().any(|x| matches!(x, EngineEffect::Say { .. })));
}

#[test]
fn pass_wins_over_mistake_on_same_verdict() {
    let ctx = fixture_ctx();
    let (s, _) = start_engine(&ctx);
    let mut pass_s1 = make_verdict(1, "s1");
    pass_s1.p_done = 0.96;
    let (s, _) = reduce(&s, &EngineEvent::Verdict { at_ms: 1000, verdict: pass_s1 }, &ctx);

    let mut both = make_verdict(2, "s2");
    both.p_done = 0.96;
    both.mistakes = vec![MistakeProbability {
        id: "m1".to_string(),
        p: 0.90,
    }];
    let (s, e) = reduce(&s, &EngineEvent::Verdict { at_ms: 3000, verdict: both }, &ctx);
    assert_eq!(s.step_index, 2);
    assert!(!e.iter().any(|x| matches!(
        x,
        EngineEffect::Log { event } if event.event_type == SessionEventType::MistakeFlagged
    )));
}

#[test]
fn out_of_view_and_blocked_reset_streaks_and_prompt_after_three() {
    let ctx = fixture_ctx();
    let (s, _) = start_engine(&ctx);

    let mut hit = make_verdict(1, "s1");
    hit.p_done = 0.80;
    let (s, _) = reduce(&s, &EngineEvent::Verdict { at_ms: 2000, verdict: hit }, &ctx);
    assert_eq!(s.done_streak, 1);

    let mut oov1 = make_verdict(2, "s1");
    oov1.p_in_view = 0.2;
    let (s, e1) = reduce(&s, &EngineEvent::Verdict { at_ms: 4500, verdict: oov1 }, &ctx);
    assert_eq!(s.done_streak, 0);
    assert!(!e1.iter().any(|x| matches!(x, EngineEffect::Say { .. })));

    let mut oov2 = make_verdict(3, "s1");
    oov2.blocked = true;
    let (s, e2) = reduce(&s, &EngineEvent::Verdict { at_ms: 7000, verdict: oov2 }, &ctx);
    assert!(!e2.iter().any(|x| matches!(x, EngineEffect::Say { .. })));

    let mut oov3 = make_verdict(4, "s1");
    oov3.p_in_view = 0.2;
    let (s, e3) = reduce(&s, &EngineEvent::Verdict { at_ms: 9500, verdict: oov3 }, &ctx);
    assert_eq!(s.done_streak, 0);
    assert!(s.mistake_streak.is_empty());
    assert!(e3.iter().any(|x| matches!(
        x,
        EngineEffect::Say { event } if event.kind == VoiceEventKind::OutOfView
    )));
}

#[test]
fn stuck_check_requested_skip_repeat_stale_and_finish_rules() {
    let mut ctx = fixture_ctx();
    let (s, _) = start_engine(&ctx);

    // Stuck fires once past max(30000, expected_seconds * 2000) = 30000 for s1 (expected 10s)
    let (s, e_early) = reduce(&s, &EngineEvent::Tick { at_ms: 25_000 }, &ctx);
    assert!(!e_early.iter().any(|x| matches!(x, EngineEffect::Say { .. })));

    let (s, e_stuck) = reduce(&s, &EngineEvent::Tick { at_ms: 30_001 }, &ctx);
    assert!(e_stuck
        .iter()
        .any(|x| matches!(x, EngineEffect::Say { event } if event.kind == VoiceEventKind::Stuck)));

    // Second tick does not prompt stuck again on same step
    let (s, e_stuck2) = reduce(&s, &EngineEvent::Tick { at_ms: 35_000 }, &ctx);
    assert!(!e_stuck2.iter().any(|x| matches!(x, EngineEffect::Say { .. })));

    // check_requested emits verify_now(0), next failing verdict answers check_result(not_yet)
    let (s, e_chk) = reduce(
        &s,
        &EngineEvent::CheckRequested {
            at_ms: 36_000,
            source: CheckSource::Button,
        },
        &ctx,
    );
    assert!(e_chk
        .iter()
        .any(|x| matches!(x, EngineEffect::VerifyNow { delay_ms: 0 })));
    let (s, e_res) = reduce(
        &s,
        &EngineEvent::Verdict {
            at_ms: 36_500,
            verdict: make_verdict(10, "s1"),
        },
        &ctx,
    );
    assert!(e_res.iter().any(|x| matches!(
        x,
        EngineEffect::Say { event }
            if event.kind == VoiceEventKind::CheckResult
                && event.result == Some(CheckResultKind::NotYet)
    )));

    // Stale verdict for wrong step_id changes nothing
    let stale = make_verdict(11, "s2");
    let (s_after_stale, e_stale) = reduce(
        &s,
        &EngineEvent::Verdict {
            at_ms: 37_000,
            verdict: stale,
        },
        &ctx,
    );
    assert_eq!(s_after_stale, s);
    assert!(e_stale.is_empty());

    // Skip s1 confirmed=true -> self_attested, advances to s2
    let (s, _) = reduce(
        &s,
        &EngineEvent::SkipRequested {
            at_ms: 38_000,
            confirmed: true,
        },
        &ctx,
    );
    assert_eq!(s.step_index, 1);
    assert_eq!(s.outcomes[0].outcome, StepOutcome::SelfAttested);

    // repeat_requested on s2 speaks s2.instruction
    let (s, e_rep) = reduce(&s, &EngineEvent::RepeatRequested { at_ms: 39_000 }, &ctx);
    let rep = e_rep
        .iter()
        .find_map(|x| match x {
            EngineEffect::Say { event } => Some(event),
            _ => None,
        })
        .expect("repeat say");
    assert_eq!(rep.kind, VoiceEventKind::Repeat);
    assert_eq!(rep.clip_keys, vec!["s2.instruction"]);

    // Assisted step ignores confirmed=false
    ctx.spec.steps[1].verification = VerificationMode::Assisted;
    let (s_ignored, e_ignored) = reduce(
        &s,
        &EngineEvent::SkipRequested {
            at_ms: 40_000,
            confirmed: false,
        },
        &ctx,
    );
    assert_eq!(s_ignored, s);
    assert!(e_ignored.is_empty());

    // Restore Auto and skip s2 confirmed=false -> skipped
    ctx.spec.steps[1].verification = VerificationMode::Auto;
    let (s, _) = reduce(
        &s,
        &EngineEvent::SkipRequested {
            at_ms: 41_000,
            confirmed: false,
        },
        &ctx,
    );
    assert_eq!(s.step_index, 2);
    assert_eq!(s.outcomes[1].outcome, StepOutcome::Skipped);

    // Passing last step finishes completed
    let mut pass_s3 = make_verdict(12, "s3");
    pass_s3.p_done = 0.96;
    pass_s3.p_next_done = None;
    let (s, e_done) = reduce(
        &s,
        &EngineEvent::Verdict {
            at_ms: 45_000,
            verdict: pass_s3,
        },
        &ctx,
    );
    assert_eq!(s.status, EngineStatus::Finished);
    assert!(e_done
        .iter()
        .any(|x| matches!(x, EngineEffect::Say { event } if event.kind == VoiceEventKind::Finished)));
    assert!(e_done.iter().any(|x| matches!(
        x,
        EngineEffect::Finish {
            reason: FinishReason::Completed
        }
    )));
}

#[test]
fn timeout_marks_remaining_steps_skipped_and_end_requested_finishes_early() {
    let ctx = fixture_ctx();
    let (s, _) = start_engine(&ctx);

    let (timed_out, e_to) = reduce(
        &s,
        &EngineEvent::Tick {
            at_ms: SESSION_MAX_MS + 1,
        },
        &ctx,
    );
    assert_eq!(timed_out.status, EngineStatus::Finished);
    assert_eq!(timed_out.outcomes.len(), 3);
    assert!(timed_out
        .outcomes
        .iter()
        .all(|o| o.outcome == StepOutcome::Skipped));
    assert!(e_to.iter().any(|x| matches!(
        x,
        EngineEffect::Finish {
            reason: FinishReason::TimedOut
        }
    )));

    let (ended, e_end) = reduce(&s, &EngineEvent::EndRequested { at_ms: 5000 }, &ctx);
    assert_eq!(ended.status, EngineStatus::Finished);
    assert!(e_end.iter().any(|x| matches!(
        x,
        EngineEffect::Finish {
            reason: FinishReason::EndedEarly
        }
    )));
}
