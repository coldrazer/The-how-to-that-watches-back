use std::collections::BTreeMap;

use watchback_core::constants::DEFAULT_THRESHOLD;
use watchback_core::schema::{
    Calibration, Check, ClipRange, EngineContext, MistakeCalibration, ProcedureSpec, Step,
    StepCalibration, VerificationMode,
};
use watchback_core::thresholds::{compute_threshold, mistake_threshold, threshold_for};

fn approx(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "expected {a} ≈ {b}");
}

#[test]
fn compute_threshold_clamps_and_detects_weak_separation() {
    let strong = compute_threshold(0.9, 0.1);
    approx(strong.threshold, 0.6);
    approx(strong.separation, 0.8);
    assert!(!strong.weak);

    let weak = compute_threshold(0.7, 0.5);
    approx(weak.threshold, 0.6);
    approx(weak.separation, 0.2);
    assert!(weak.weak);

    let high = compute_threshold(0.99, 0.95);
    approx(high.threshold, 0.9);
    assert!(high.weak);
}

#[test]
fn mistake_threshold_clamps_between_bounds() {
    approx(mistake_threshold(0.1), 0.6);
    approx(mistake_threshold(0.7), 0.9);
    approx(mistake_threshold(0.4), 0.75);
}

#[test]
fn threshold_for_uses_calibration_or_falls_back_to_default() {
    let spec = ProcedureSpec {
        schema_version: 1,
        title: "Test".to_string(),
        summary: "Test".to_string(),
        materials: vec![],
        camera_setup: "Setup.".to_string(),
        estimated_seconds: 10,
        steps: vec![Step {
            id: "s1".to_string(),
            title: "Step 1".to_string(),
            instruction: "Do step 1.".to_string(),
            detail: String::new(),
            clip: ClipRange {
                start_s: 0.0,
                end_s: 5.0,
            },
            done_frame_s: 4.0,
            expected_seconds: 10,
            done_check: Check {
                question: "Done?".to_string(),
                yes_means: "Yes".to_string(),
                no_means: "No".to_string(),
            },
            mistakes: vec![],
            verification: VerificationMode::Auto,
        }],
    };

    let uncalibrated = EngineContext {
        spec: spec.clone(),
        calibration: None,
    };
    approx(threshold_for(&uncalibrated, "s1", None), DEFAULT_THRESHOLD);
    approx(
        threshold_for(&uncalibrated, "s1", Some("m1")),
        DEFAULT_THRESHOLD,
    );

    let mut mistakes = BTreeMap::new();
    mistakes.insert(
        "m1".to_string(),
        MistakeCalibration {
            threshold: 0.82,
            p_on_correct: 0.47,
        },
    );
    let mut steps = BTreeMap::new();
    steps.insert(
        "s1".to_string(),
        StepCalibration {
            threshold: 0.68,
            p_pos: 0.9,
            p_neg: 0.46,
            separation: 0.44,
            weak: false,
            repairs: 0,
            mistakes,
        },
    );
    let calibrated = EngineContext {
        spec,
        calibration: Some(Calibration {
            model: "gemini-decision-2".to_string(),
            batch_version: 1,
            use_reference: true,
            calibrated_at: "2026-12-31T00:00:00Z".to_string(),
            steps,
        }),
    };
    approx(threshold_for(&calibrated, "s1", None), 0.68);
    approx(threshold_for(&calibrated, "s1", Some("m1")), 0.82);
    approx(
        threshold_for(&calibrated, "s1", Some("m2")),
        DEFAULT_THRESHOLD,
    );
}
