use crate::constants::{DEFAULT_THRESHOLD, THRESHOLD_MAX, THRESHOLD_MIN, WEAK_SEPARATION};
use crate::schema::EngineContext;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThresholdComputation {
    pub threshold: f64,
    pub separation: f64,
    pub weak: bool,
}

pub fn compute_threshold(p_pos: f64, p_neg: f64) -> ThresholdComputation {
    let threshold = ((p_pos + p_neg) / 2.0).clamp(THRESHOLD_MIN, THRESHOLD_MAX);
    let separation = p_pos - p_neg;
    let weak = separation < WEAK_SEPARATION;
    ThresholdComputation {
        threshold,
        separation,
        weak,
    }
}

pub fn mistake_threshold(p_on_correct: f64) -> f64 {
    (p_on_correct + 0.35).clamp(THRESHOLD_MIN, THRESHOLD_MAX)
}

pub fn threshold_for(ctx: &EngineContext, step_id: &str, mistake_id: Option<&str>) -> f64 {
    let Some(calibration) = &ctx.calibration else {
        return DEFAULT_THRESHOLD;
    };
    let Some(step_cal) = calibration.steps.get(step_id) else {
        return DEFAULT_THRESHOLD;
    };
    match mistake_id {
        None => step_cal.threshold,
        Some(m_id) => step_cal
            .mistakes
            .get(m_id)
            .map(|m| m.threshold)
            .unwrap_or(DEFAULT_THRESHOLD),
    }
}
