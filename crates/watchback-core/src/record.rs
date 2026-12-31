use std::collections::BTreeMap;

use crate::schema::{
    ProcedureSpec, RecordCorrection, RecordProcedureSummary, RecordSessionSummary, RecordStep,
    RecordView, SessionEventInput, SessionEventType, StepOutcome,
};

pub fn build_record(
    spec: &ProcedureSpec,
    procedure_slug: &str,
    session: &RecordSessionSummary,
    events: &[SessionEventInput],
) -> RecordView {
    let mut started_ms: BTreeMap<String, u64> = BTreeMap::new();
    let mut finished: BTreeMap<String, (StepOutcome, u64, Option<String>)> = BTreeMap::new();
    let mut corrections: BTreeMap<String, Vec<(u64, u32, RecordCorrection)>> = BTreeMap::new();

    for event in events {
        match event.event_type {
            SessionEventType::StepStarted => {
                if let Some(step_id) = &event.step_id {
                    started_ms.entry(step_id.clone()).or_insert(event.at_ms);
                }
            }
            SessionEventType::StepFinished => {
                if let Some(step_id) = &event.step_id {
                    let outcome: StepOutcome = event
                        .payload
                        .get("outcome")
                        .and_then(|v| serde_json::from_value(v.clone()).ok())
                        .unwrap_or(StepOutcome::Skipped);
                    let evidence_url = event
                        .payload
                        .get("evidence_url")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    finished.insert(step_id.clone(), (outcome, event.at_ms, evidence_url));
                }
            }
            SessionEventType::MistakeFlagged => {
                if let Some(step_id) = &event.step_id {
                    let label = event
                        .payload
                        .get("label")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Wrong result")
                        .to_string();
                    let evidence_url = event
                        .payload
                        .get("evidence_url")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    corrections.entry(step_id.clone()).or_default().push((
                        event.at_ms,
                        event.seq,
                        RecordCorrection {
                            label,
                            at_ms: event.at_ms,
                            evidence_url,
                        },
                    ));
                }
            }
            SessionEventType::SessionFinished => {}
            _ => {}
        }
    }

    let mut steps: Vec<RecordStep> = spec
        .steps
        .iter()
        .map(|step| {
            let mut step_corrections = corrections.remove(&step.id).unwrap_or_default();
            step_corrections.sort_by_key(|(at_ms, seq, _)| (*at_ms, *seq));
            let corrections_vec = step_corrections
                .into_iter()
                .map(|(_, _, correction)| correction)
                .collect();

            match finished.get(&step.id) {
                Some((outcome, fin_ms, evidence_url)) => RecordStep {
                    step_id: step.id.clone(),
                    title: step.title.clone(),
                    outcome: *outcome,
                    started_ms: started_ms.get(&step.id).copied(),
                    finished_ms: Some(*fin_ms),
                    evidence_url: evidence_url.clone(),
                    frame_saved: evidence_url.is_some(),
                    corrections: corrections_vec,
                },
                None => RecordStep {
                    step_id: step.id.clone(),
                    title: step.title.clone(),
                    outcome: StepOutcome::Skipped,
                    started_ms: started_ms.get(&step.id).copied(),
                    finished_ms: None,
                    evidence_url: None,
                    frame_saved: false,
                    corrections: corrections_vec,
                },
            }
        })
        .collect();

    // An inferred step has no frame of its own; show the next step's frame beside it.
    for idx in 0..steps.len().saturating_sub(1) {
        if steps[idx].outcome == StepOutcome::Inferred && steps[idx].evidence_url.is_none() {
            let next_url = steps[idx + 1].evidence_url.clone();
            steps[idx].frame_saved = next_url.is_some();
            steps[idx].evidence_url = next_url;
        }
    }

    let verified_count = steps
        .iter()
        .filter(|s| matches!(s.outcome, StepOutcome::Verified | StepOutcome::Inferred))
        .count();

    RecordView {
        session: session.clone(),
        procedure: RecordProcedureSummary {
            slug: procedure_slug.to_string(),
            title: spec.title.clone(),
        },
        total_steps: steps.len(),
        verified_count,
        steps,
    }
}
