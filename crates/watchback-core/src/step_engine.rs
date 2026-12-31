use std::collections::BTreeMap;

use serde_json::json;

use crate::constants::{
    CONFIRM_DELAY_MS, INSTANT_P, IN_VIEW_MIN, MAX_SPOKEN_PER_MISTAKE, MISTAKE_COOLDOWN_MS,
    MISTAKE_STREAK, NOT_IN_VIEW_COOLDOWN_MS, NOT_IN_VIEW_STREAK, PASS_STREAK, SESSION_MAX_MS,
    STUCK_FACTOR, STUCK_MIN_MS,
};
use crate::schema::{
    CheckResultKind, EngineContext, EngineEffect, EngineEvent, EngineState, EngineStatus,
    FinishReason, Mistake, MistakeSpokenState, SessionEventInput, SessionEventType, StepOutcome,
    StepOutcomeEntry, Verdict, VerificationMode, VoiceEvent, VoiceEventKind,
};
use crate::thresholds::threshold_for;

pub const SYS_GOT_IT: &str = "Got it.";
pub const SYS_INFERRED: &str = "Looks like you're already past that one. Moving on.";
pub const SYS_NOT_YET: &str = "Not yet. Keep going.";
pub const SYS_OUT_OF_VIEW: &str = "I can't see your work. Move it into the camera's view.";
pub const SYS_STUCK: &str = "Take your time. Want me to repeat that, or show the expert's clip?";
pub const SYS_FINISHED: &str = "That's every step. Nice work.";
pub const SYS_CLIPS_NOTICE: &str =
    "Live voice is busy, so I'm using recorded prompts. Checking still runs live.";

pub fn initial_state() -> EngineState {
    EngineState {
        status: EngineStatus::Idle,
        step_index: 0,
        step_started_ms: 0,
        done_streak: 0,
        next_done_streak: 0,
        out_of_view_streak: 0,
        out_of_view_last_ms: None,
        mistake_streak: BTreeMap::new(),
        mistake_spoken: BTreeMap::new(),
        stuck_prompted: false,
        check_pending: false,
        outcomes: Vec::new(),
        next_event_seq: 1,
    }
}

#[derive(Debug, Clone, Default)]
pub struct VoiceExtra<'a> {
    pub inferred: bool,
    pub mistake: Option<&'a Mistake>,
    pub check_result: Option<CheckResultKind>,
}

pub fn voice_event_for(
    kind: VoiceEventKind,
    ctx: &EngineContext,
    step_index: usize,
    extra: VoiceExtra<'_>,
) -> VoiceEvent {
    let total = ctx.spec.steps.len() as u32;
    let current_step = ctx.spec.steps.get(step_index);
    let step_num = current_step.map(|_| (step_index + 1) as u32);

    match kind {
        VoiceEventKind::Start => {
            let first = &ctx.spec.steps[0];
            VoiceEvent {
                kind,
                say: format!("{} {}", ctx.spec.camera_setup, first.instruction)
                    .trim()
                    .to_string(),
                clip_keys: vec![
                    "camera_setup".to_string(),
                    format!("{}.instruction", first.id),
                ],
                step: Some(1),
                of: total,
                result: None,
            }
        }
        VoiceEventKind::StepPassed => {
            let next = &ctx.spec.steps[step_index];
            let (prefix, sys_key) = if extra.inferred {
                (SYS_INFERRED, "sys.inferred")
            } else {
                (SYS_GOT_IT, "sys.got_it")
            };
            VoiceEvent {
                kind,
                say: format!("{prefix} {}", next.instruction),
                clip_keys: vec![sys_key.to_string(), format!("{}.instruction", next.id)],
                step: Some((step_index + 1) as u32),
                of: total,
                result: None,
            }
        }
        VoiceEventKind::Mistake => {
            let step = current_step.expect("mistake voice event requires current step");
            let mistake = extra.mistake.expect("mistake voice event requires mistake");
            VoiceEvent {
                kind,
                say: mistake.correction.clone(),
                clip_keys: vec![format!("{}.{}", step.id, mistake.id)],
                step: step_num,
                of: total,
                result: None,
            }
        }
        VoiceEventKind::OutOfView => VoiceEvent {
            kind,
            say: SYS_OUT_OF_VIEW.to_string(),
            clip_keys: vec!["sys.out_of_view".to_string()],
            step: step_num,
            of: total,
            result: None,
        },
        VoiceEventKind::Stuck => VoiceEvent {
            kind,
            say: SYS_STUCK.to_string(),
            clip_keys: vec!["sys.stuck".to_string()],
            step: step_num,
            of: total,
            result: None,
        },
        VoiceEventKind::CheckResult => match extra.check_result.unwrap_or(CheckResultKind::NotYet) {
            CheckResultKind::Passed => {
                if let Some(next) = ctx.spec.steps.get(step_index) {
                    let (prefix, sys_key) = if extra.inferred {
                        (SYS_INFERRED, "sys.inferred")
                    } else {
                        (SYS_GOT_IT, "sys.got_it")
                    };
                    VoiceEvent {
                        kind,
                        say: format!("{prefix} {}", next.instruction),
                        clip_keys: vec![sys_key.to_string(), format!("{}.instruction", next.id)],
                        step: Some((step_index + 1) as u32),
                        of: total,
                        result: Some(CheckResultKind::Passed),
                    }
                } else {
                    VoiceEvent {
                        kind,
                        say: SYS_FINISHED.to_string(),
                        clip_keys: vec!["sys.finished".to_string()],
                        step: None,
                        of: total,
                        result: Some(CheckResultKind::Passed),
                    }
                }
            }
            CheckResultKind::Mistake => {
                let step = current_step.expect("check mistake requires current step");
                let mistake = extra.mistake.expect("check mistake requires mistake");
                VoiceEvent {
                    kind,
                    say: mistake.correction.clone(),
                    clip_keys: vec![format!("{}.{}", step.id, mistake.id)],
                    step: step_num,
                    of: total,
                    result: Some(CheckResultKind::Mistake),
                }
            }
            CheckResultKind::NotYet => VoiceEvent {
                kind,
                say: SYS_NOT_YET.to_string(),
                clip_keys: vec!["sys.not_yet".to_string()],
                step: step_num,
                of: total,
                result: Some(CheckResultKind::NotYet),
            },
        },
        VoiceEventKind::Repeat => {
            let step = current_step.expect("repeat voice event requires current step");
            VoiceEvent {
                kind,
                say: step.instruction.clone(),
                clip_keys: vec![format!("{}.instruction", step.id)],
                step: step_num,
                of: total,
                result: None,
            }
        }
        VoiceEventKind::Finished => VoiceEvent {
            kind,
            say: SYS_FINISHED.to_string(),
            clip_keys: vec!["sys.finished".to_string()],
            step: None,
            of: total,
            result: None,
        },
        VoiceEventKind::Notice => VoiceEvent {
            kind,
            say: SYS_CLIPS_NOTICE.to_string(),
            clip_keys: vec!["sys.clips_notice".to_string()],
            step: None,
            of: total,
            result: None,
        },
    }
}

fn push_log(
    state: &mut EngineState,
    effects: &mut Vec<EngineEffect>,
    at_ms: u64,
    event_type: SessionEventType,
    step_id: Option<String>,
    payload: serde_json::Value,
) {
    let seq = state.next_event_seq;
    state.next_event_seq += 1;
    effects.push(EngineEffect::Log {
        event: SessionEventInput {
            seq,
            at_ms,
            event_type,
            step_id,
            payload,
        },
    });
}

fn reset_step_counters(state: &mut EngineState, at_ms: u64) {
    state.step_started_ms = at_ms;
    state.done_streak = 0;
    state.next_done_streak = 0;
    state.out_of_view_streak = 0;
    state.mistake_streak.clear();
    state.mistake_spoken.clear();
    state.stuck_prompted = false;
}

fn verdict_payload_without_step_id(verdict: &Verdict) -> serde_json::Value {
    json!({
        "seq": verdict.seq,
        "p_done": verdict.p_done,
        "p_next_done": verdict.p_next_done,
        "p_in_view": verdict.p_in_view,
        "mistakes": verdict.mistakes,
        "latency_ms": verdict.latency_ms,
        "blocked": verdict.blocked,
    })
}

pub fn reduce(
    state: &EngineState,
    event: &EngineEvent,
    ctx: &EngineContext,
) -> (EngineState, Vec<EngineEffect>) {
    let mut next = state.clone();
    let mut effects = Vec::new();

    match event {
        EngineEvent::Start {
            at_ms,
            mode,
            voice_kind,
        } => {
            if next.status != EngineStatus::Idle || ctx.spec.steps.is_empty() {
                return (next, effects);
            }
            next.status = EngineStatus::Running;
            next.step_index = 0;
            reset_step_counters(&mut next, *at_ms);

            push_log(
                &mut next,
                &mut effects,
                *at_ms,
                SessionEventType::SessionStarted,
                None,
                json!({ "mode": mode, "voice_kind": voice_kind }),
            );
            push_log(
                &mut next,
                &mut effects,
                *at_ms,
                SessionEventType::StepStarted,
                Some(ctx.spec.steps[0].id.clone()),
                json!({ "step_index": 0 }),
            );
            effects.push(EngineEffect::Say {
                event: voice_event_for(VoiceEventKind::Start, ctx, 0, VoiceExtra::default()),
            });
            (next, effects)
        }
        EngineEvent::Verdict { at_ms, verdict } => {
            if next.status != EngineStatus::Running {
                return (next, effects);
            }
            let Some(current_step) = ctx.spec.steps.get(next.step_index) else {
                return (next, effects);
            };
            if verdict.step_id != current_step.id {
                return (next, effects);
            }

            push_log(
                &mut next,
                &mut effects,
                *at_ms,
                SessionEventType::Verdict,
                Some(current_step.id.clone()),
                verdict_payload_without_step_id(verdict),
            );

            // Out-of-view or safety-blocked frame
            if verdict.blocked || verdict.p_in_view < IN_VIEW_MIN {
                next.done_streak = 0;
                next.next_done_streak = 0;
                next.mistake_streak.clear();
                next.out_of_view_streak += 1;

                let cooldown_ok = next
                    .out_of_view_last_ms
                    .is_none_or(|last| at_ms.saturating_sub(last) >= NOT_IN_VIEW_COOLDOWN_MS);
                if next.out_of_view_streak >= NOT_IN_VIEW_STREAK && cooldown_ok {
                    next.out_of_view_last_ms = Some(*at_ms);
                    push_log(
                        &mut next,
                        &mut effects,
                        *at_ms,
                        SessionEventType::OutOfView,
                        Some(current_step.id.clone()),
                        json!({ "p_in_view": verdict.p_in_view }),
                    );
                    effects.push(EngineEffect::Say {
                        event: voice_event_for(
                            VoiceEventKind::OutOfView,
                            ctx,
                            next.step_index,
                            VoiceExtra::default(),
                        ),
                    });
                } else if next.check_pending {
                    next.check_pending = false;
                    effects.push(EngineEffect::Say {
                        event: voice_event_for(
                            VoiceEventKind::CheckResult,
                            ctx,
                            next.step_index,
                            VoiceExtra {
                                check_result: Some(CheckResultKind::NotYet),
                                ..Default::default()
                            },
                        ),
                    });
                }
                return (next, effects);
            }

            next.out_of_view_streak = 0;

            // Evaluate done check on current step (auto steps only)
            let done_passed = if current_step.verification == VerificationMode::Auto {
                let done_thresh = threshold_for(ctx, &current_step.id, None);
                if verdict.p_done >= INSTANT_P {
                    true
                } else if verdict.p_done >= done_thresh {
                    next.done_streak += 1;
                    next.done_streak >= PASS_STREAK
                } else {
                    next.done_streak = 0;
                    false
                }
            } else {
                next.done_streak = 0;
                false
            };

            if done_passed {
                let was_check = next.check_pending;
                next.check_pending = false;
                next.outcomes.push(StepOutcomeEntry {
                    step_id: current_step.id.clone(),
                    outcome: StepOutcome::Verified,
                });
                push_log(
                    &mut next,
                    &mut effects,
                    *at_ms,
                    SessionEventType::StepFinished,
                    Some(current_step.id.clone()),
                    json!({
                        "outcome": StepOutcome::Verified,
                        "p_done": verdict.p_done,
                        "frame_seq": verdict.seq,
                        "evidence_url": serde_json::Value::Null,
                    }),
                );

                next.step_index += 1;
                reset_step_counters(&mut next, *at_ms);

                if next.step_index >= ctx.spec.steps.len() {
                    next.status = EngineStatus::Finished;
                    push_log(
                        &mut next,
                        &mut effects,
                        *at_ms,
                        SessionEventType::SessionFinished,
                        None,
                        json!({ "reason": FinishReason::Completed }),
                    );
                    let voice = if was_check {
                        voice_event_for(
                            VoiceEventKind::CheckResult,
                            ctx,
                            next.step_index,
                            VoiceExtra {
                                check_result: Some(CheckResultKind::Passed),
                                ..Default::default()
                            },
                        )
                    } else {
                        voice_event_for(
                            VoiceEventKind::Finished,
                            ctx,
                            next.step_index,
                            VoiceExtra::default(),
                        )
                    };
                    effects.push(EngineEffect::Say { event: voice });
                    effects.push(EngineEffect::Finish {
                        reason: FinishReason::Completed,
                    });
                } else {
                    let idx = next.step_index;
                    let next_step_id = ctx.spec.steps[idx].id.clone();
                    push_log(
                        &mut next,
                        &mut effects,
                        *at_ms,
                        SessionEventType::StepStarted,
                        Some(next_step_id),
                        json!({ "step_index": idx }),
                    );
                    let voice = if was_check {
                        voice_event_for(
                            VoiceEventKind::CheckResult,
                            ctx,
                            next.step_index,
                            VoiceExtra {
                                check_result: Some(CheckResultKind::Passed),
                                ..Default::default()
                            },
                        )
                    } else {
                        voice_event_for(
                            VoiceEventKind::StepPassed,
                            ctx,
                            next.step_index,
                            VoiceExtra::default(),
                        )
                    };
                    effects.push(EngineEffect::Say { event: voice });
                }
                return (next, effects);
            }

            // Evaluate inferred pass via next step's done check
            let inferred_pass = if let (Some(next_step), Some(p_next)) =
                (ctx.spec.steps.get(next.step_index + 1), verdict.p_next_done)
            {
                if next_step.verification == VerificationMode::Auto {
                    let next_thresh = threshold_for(ctx, &next_step.id, None);
                    if p_next >= INSTANT_P {
                        Some((next_step, p_next))
                    } else if p_next >= next_thresh {
                        next.next_done_streak += 1;
                        if next.next_done_streak >= PASS_STREAK {
                            Some((next_step, p_next))
                        } else {
                            None
                        }
                    } else {
                        next.next_done_streak = 0;
                        None
                    }
                } else {
                    next.next_done_streak = 0;
                    None
                }
            } else {
                next.next_done_streak = 0;
                None
            };

            if let Some((next_step, p_next)) = inferred_pass {
                let was_check = next.check_pending;
                next.check_pending = false;

                next.outcomes.push(StepOutcomeEntry {
                    step_id: current_step.id.clone(),
                    outcome: StepOutcome::Inferred,
                });
                push_log(
                    &mut next,
                    &mut effects,
                    *at_ms,
                    SessionEventType::StepFinished,
                    Some(current_step.id.clone()),
                    json!({
                        "outcome": StepOutcome::Inferred,
                        "p_done": serde_json::Value::Null,
                        "frame_seq": serde_json::Value::Null,
                        "evidence_url": serde_json::Value::Null,
                    }),
                );

                let next_idx = next.step_index + 1;
                push_log(
                    &mut next,
                    &mut effects,
                    *at_ms,
                    SessionEventType::StepStarted,
                    Some(next_step.id.clone()),
                    json!({ "step_index": next_idx }),
                );
                next.outcomes.push(StepOutcomeEntry {
                    step_id: next_step.id.clone(),
                    outcome: StepOutcome::Verified,
                });
                push_log(
                    &mut next,
                    &mut effects,
                    *at_ms,
                    SessionEventType::StepFinished,
                    Some(next_step.id.clone()),
                    json!({
                        "outcome": StepOutcome::Verified,
                        "p_done": p_next,
                        "frame_seq": verdict.seq,
                        "evidence_url": serde_json::Value::Null,
                    }),
                );

                next.step_index += 2;
                reset_step_counters(&mut next, *at_ms);

                if next.step_index >= ctx.spec.steps.len() {
                    next.status = EngineStatus::Finished;
                    push_log(
                        &mut next,
                        &mut effects,
                        *at_ms,
                        SessionEventType::SessionFinished,
                        None,
                        json!({ "reason": FinishReason::Completed }),
                    );
                    let voice = if was_check {
                        voice_event_for(
                            VoiceEventKind::CheckResult,
                            ctx,
                            next.step_index,
                            VoiceExtra {
                                inferred: true,
                                check_result: Some(CheckResultKind::Passed),
                                ..Default::default()
                            },
                        )
                    } else {
                        voice_event_for(
                            VoiceEventKind::Finished,
                            ctx,
                            next.step_index,
                            VoiceExtra::default(),
                        )
                    };
                    effects.push(EngineEffect::Say { event: voice });
                    effects.push(EngineEffect::Finish {
                        reason: FinishReason::Completed,
                    });
                } else {
                    let idx = next.step_index;
                    let target_id = ctx.spec.steps[idx].id.clone();
                    push_log(
                        &mut next,
                        &mut effects,
                        *at_ms,
                        SessionEventType::StepStarted,
                        Some(target_id),
                        json!({ "step_index": idx }),
                    );
                    let voice = if was_check {
                        voice_event_for(
                            VoiceEventKind::CheckResult,
                            ctx,
                            next.step_index,
                            VoiceExtra {
                                inferred: true,
                                check_result: Some(CheckResultKind::Passed),
                                ..Default::default()
                            },
                        )
                    } else {
                        voice_event_for(
                            VoiceEventKind::StepPassed,
                            ctx,
                            next.step_index,
                            VoiceExtra {
                                inferred: true,
                                ..Default::default()
                            },
                        )
                    };
                    effects.push(EngineEffect::Say { event: voice });
                }
                return (next, effects);
            }

            // Evaluate mistakes on current step
            let mut fired_mistake: Option<(&Mistake, f64)> = None;
            let mut any_mistake_first_hit = false;

            for mistake in &current_step.mistakes {
                let p = verdict
                    .mistakes
                    .iter()
                    .find(|m| m.id == mistake.id)
                    .map(|m| m.p)
                    .unwrap_or(0.0);
                let thresh = threshold_for(ctx, &current_step.id, Some(&mistake.id));
                let spoken = next.mistake_spoken.get(&mistake.id);
                let under_limit = spoken.is_none_or(|s| s.count < MAX_SPOKEN_PER_MISTAKE);
                let cooldown_ok =
                    spoken.is_none_or(|s| at_ms.saturating_sub(s.last_ms) >= MISTAKE_COOLDOWN_MS);

                if p >= thresh && under_limit && cooldown_ok {
                    let entry = next.mistake_streak.entry(mistake.id.clone()).or_insert(0);
                    *entry += 1;
                    let streak = *entry;
                    if streak == 1 {
                        any_mistake_first_hit = true;
                    }
                    if streak >= MISTAKE_STREAK && fired_mistake.is_none() {
                        fired_mistake = Some((mistake, p));
                    }
                } else {
                    next.mistake_streak.insert(mistake.id.clone(), 0);
                }
            }

            if let Some((mistake, p)) = fired_mistake {
                let was_check = next.check_pending;
                next.check_pending = false;
                let spoken = next
                    .mistake_spoken
                    .entry(mistake.id.clone())
                    .or_insert(MistakeSpokenState {
                        count: 0,
                        last_ms: 0,
                    });
                spoken.count += 1;
                spoken.last_ms = *at_ms;
                next.mistake_streak.insert(mistake.id.clone(), 0);

                push_log(
                    &mut next,
                    &mut effects,
                    *at_ms,
                    SessionEventType::MistakeFlagged,
                    Some(current_step.id.clone()),
                    json!({
                        "mistake_id": mistake.id,
                        "label": mistake.label,
                        "p": p,
                        "frame_seq": verdict.seq,
                        "evidence_url": serde_json::Value::Null,
                    }),
                );
                let voice = if was_check {
                    voice_event_for(
                        VoiceEventKind::CheckResult,
                        ctx,
                        next.step_index,
                        VoiceExtra {
                            mistake: Some(mistake),
                            check_result: Some(CheckResultKind::Mistake),
                            ..Default::default()
                        },
                    )
                } else {
                    voice_event_for(
                        VoiceEventKind::Mistake,
                        ctx,
                        next.step_index,
                        VoiceExtra {
                            mistake: Some(mistake),
                            ..Default::default()
                        },
                    )
                };
                effects.push(EngineEffect::Say { event: voice });
                return (next, effects);
            }

            if next.check_pending {
                next.check_pending = false;
                effects.push(EngineEffect::Say {
                    event: voice_event_for(
                        VoiceEventKind::CheckResult,
                        ctx,
                        next.step_index,
                        VoiceExtra {
                            check_result: Some(CheckResultKind::NotYet),
                            ..Default::default()
                        },
                    ),
                });
            } else if next.done_streak == 1 || next.next_done_streak == 1 || any_mistake_first_hit {
                effects.push(EngineEffect::VerifyNow {
                    delay_ms: CONFIRM_DELAY_MS,
                });
            }

            (next, effects)
        }
        EngineEvent::CheckRequested { at_ms, source } => {
            if next.status != EngineStatus::Running {
                return (next, effects);
            }
            let step_id = ctx.spec.steps.get(next.step_index).map(|s| s.id.clone());
            next.check_pending = true;
            push_log(
                &mut next,
                &mut effects,
                *at_ms,
                SessionEventType::CheckRequested,
                step_id,
                json!({ "source": source }),
            );
            effects.push(EngineEffect::VerifyNow { delay_ms: 0 });
            (next, effects)
        }
        EngineEvent::SkipRequested { at_ms, confirmed } => {
            if next.status != EngineStatus::Running {
                return (next, effects);
            }
            let Some(current_step) = ctx.spec.steps.get(next.step_index) else {
                return (next, effects);
            };
            if current_step.verification == VerificationMode::Assisted && !*confirmed {
                return (next, effects);
            }

            let outcome = if *confirmed {
                StepOutcome::SelfAttested
            } else {
                StepOutcome::Skipped
            };
            next.outcomes.push(StepOutcomeEntry {
                step_id: current_step.id.clone(),
                outcome,
            });
            push_log(
                &mut next,
                &mut effects,
                *at_ms,
                SessionEventType::StepFinished,
                Some(current_step.id.clone()),
                json!({
                    "outcome": outcome,
                    "p_done": serde_json::Value::Null,
                    "frame_seq": serde_json::Value::Null,
                    "evidence_url": serde_json::Value::Null,
                }),
            );

            next.step_index += 1;
            next.check_pending = false;
            reset_step_counters(&mut next, *at_ms);

            if next.step_index >= ctx.spec.steps.len() {
                next.status = EngineStatus::Finished;
                push_log(
                    &mut next,
                    &mut effects,
                    *at_ms,
                    SessionEventType::SessionFinished,
                    None,
                    json!({ "reason": FinishReason::Completed }),
                );
                effects.push(EngineEffect::Say {
                    event: voice_event_for(
                        VoiceEventKind::Finished,
                        ctx,
                        next.step_index,
                        VoiceExtra::default(),
                    ),
                });
                effects.push(EngineEffect::Finish {
                    reason: FinishReason::Completed,
                });
            } else {
                let idx = next.step_index;
                let next_id = ctx.spec.steps[idx].id.clone();
                push_log(
                    &mut next,
                    &mut effects,
                    *at_ms,
                    SessionEventType::StepStarted,
                    Some(next_id),
                    json!({ "step_index": idx }),
                );
                effects.push(EngineEffect::Say {
                    event: voice_event_for(
                        VoiceEventKind::Repeat,
                        ctx,
                        next.step_index,
                        VoiceExtra::default(),
                    ),
                });
            }
            (next, effects)
        }
        EngineEvent::RepeatRequested { .. } => {
            if next.status != EngineStatus::Running
                || next.step_index >= ctx.spec.steps.len()
            {
                return (next, effects);
            }
            effects.push(EngineEffect::Say {
                event: voice_event_for(
                    VoiceEventKind::Repeat,
                    ctx,
                    next.step_index,
                    VoiceExtra::default(),
                ),
            });
            (next, effects)
        }
        EngineEvent::Tick { at_ms } => {
            if next.status != EngineStatus::Running {
                return (next, effects);
            }
            if *at_ms > SESSION_MAX_MS {
                for step in &ctx.spec.steps[next.step_index..] {
                    next.outcomes.push(StepOutcomeEntry {
                        step_id: step.id.clone(),
                        outcome: StepOutcome::Skipped,
                    });
                    push_log(
                        &mut next,
                        &mut effects,
                        *at_ms,
                        SessionEventType::StepFinished,
                        Some(step.id.clone()),
                        json!({
                            "outcome": StepOutcome::Skipped,
                            "p_done": serde_json::Value::Null,
                            "frame_seq": serde_json::Value::Null,
                            "evidence_url": serde_json::Value::Null,
                        }),
                    );
                }
                next.status = EngineStatus::Finished;
                push_log(
                    &mut next,
                    &mut effects,
                    *at_ms,
                    SessionEventType::SessionFinished,
                    None,
                    json!({ "reason": FinishReason::TimedOut }),
                );
                effects.push(EngineEffect::Finish {
                    reason: FinishReason::TimedOut,
                });
                return (next, effects);
            }

            if !next.stuck_prompted {
                if let Some(current_step) = ctx.spec.steps.get(next.step_index) {
                    let threshold_ms =
                        (current_step.expected_seconds as u64 * 1_000 * STUCK_FACTOR)
                            .max(STUCK_MIN_MS);
                    if at_ms.saturating_sub(next.step_started_ms) > threshold_ms {
                        next.stuck_prompted = true;
                        push_log(
                            &mut next,
                            &mut effects,
                            *at_ms,
                            SessionEventType::StuckPrompted,
                            Some(current_step.id.clone()),
                            json!({}),
                        );
                        effects.push(EngineEffect::Say {
                            event: voice_event_for(
                                VoiceEventKind::Stuck,
                                ctx,
                                next.step_index,
                                VoiceExtra::default(),
                            ),
                        });
                    }
                }
            }

            (next, effects)
        }
        EngineEvent::EndRequested { at_ms } => {
            if next.status != EngineStatus::Running {
                return (next, effects);
            }
            next.status = EngineStatus::Finished;
            push_log(
                &mut next,
                &mut effects,
                *at_ms,
                SessionEventType::SessionFinished,
                None,
                json!({ "reason": FinishReason::EndedEarly }),
            );
            effects.push(EngineEffect::Finish {
                reason: FinishReason::EndedEarly,
            });
            (next, effects)
        }
    }
}
