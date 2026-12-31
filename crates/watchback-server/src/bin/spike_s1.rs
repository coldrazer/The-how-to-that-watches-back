#![forbid(unsafe_code)]

//! Spike S1: measures `gemini-decision-2` separation and latency across 4 configs
//! (reference photo on/off × learner resolution low/medium) on labelled frames.
//!
//! Usage:
//!   cargo run -p watchback-server --bin spike_s1 -- <task: paper-plane|figure-8-knot> <footage_dir> [ref_dir]
//!
//! Expects `<footage_dir>/labels.csv` with header `frame,state` and JPEG files `<footage_dir>/<frame>.jpg`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use watchback_core::schema::{Check, ClipRange, Mistake, ProcedureSpec, Step, VerificationMode};
use watchback_server::gemini::client::GeminiHttpClient;
use watchback_server::gemini::verify::{verify_frame, VerifyFrameArgs};

fn mk_check(q: &str, yes: &str, no: &str) -> Check {
    Check {
        question: q.to_string(),
        yes_means: yes.to_string(),
        no_means: no.to_string(),
    }
}

fn paper_plane_spec() -> ProcedureSpec {
    let steps = vec![
        Step {
            id: "s1".into(),
            title: "Fold in half lengthwise".into(),
            instruction: "Fold the sheet in half lengthwise and reopen it flat.".into(),
            detail: String::new(),
            clip: ClipRange { start_s: 0.0, end_s: 12.0 },
            done_frame_s: 10.0,
            expected_seconds: 12,
            done_check: mk_check(
                "Is the rectangular sheet of paper creased down the center lengthwise?",
                "A visible vertical center crease runs down the middle of the sheet.",
                "The sheet is flat with no center crease.",
            ),
            mistakes: vec![],
            verification: VerificationMode::Auto,
        },
        Step {
            id: "s2".into(),
            title: "Fold top corners to center".into(),
            instruction: "Fold both top corners down to meet along the center crease.".into(),
            detail: String::new(),
            clip: ClipRange { start_s: 12.0, end_s: 28.0 },
            done_frame_s: 26.0,
            expected_seconds: 15,
            done_check: mk_check(
                "Are both top corners folded inward to form a sharp triangle point at the top?",
                "Both top corners meet along the center line forming a pointed nose.",
                "The top edge is still flat or only one corner is folded.",
            ),
            mistakes: vec![Mistake {
                id: "m1".into(),
                label: "Folded across the short side".into(),
                check: mk_check(
                    "Is the paper folded in half across its short width instead of top corners forming a point?",
                    "The paper is a short wide rectangle with a flat top edge instead of a triangle nose.",
                    "Top corners are folded to a point or paper is unfolded.",
                ),
                correction: "Unfold that horizontal fold and bring the two top corners to the center crease.".into(),
            }],
            verification: VerificationMode::Auto,
        },
        Step {
            id: "s3".into(),
            title: "Fold angled edges to center".into(),
            instruction: "Fold both new angled top edges inward to meet the center crease.".into(),
            detail: String::new(),
            clip: ClipRange { start_s: 28.0, end_s: 45.0 },
            done_frame_s: 43.0,
            expected_seconds: 18,
            done_check: mk_check(
                "Are the angled edges folded in a second time to form a narrow dart nose?",
                "The nose is a narrow acute dart point with long folded flaps meeting at the center.",
                "The nose is still a wide 90-degree triangle from the first corner fold.",
            ),
            mistakes: vec![],
            verification: VerificationMode::Auto,
        },
        Step {
            id: "s4".into(),
            title: "Fold plane in half".into(),
            instruction: "Fold the plane in half lengthwise so the flaps are inside.".into(),
            detail: String::new(),
            clip: ClipRange { start_s: 45.0, end_s: 58.0 },
            done_frame_s: 56.0,
            expected_seconds: 12,
            done_check: mk_check(
                "Is the dart folded in half along its center spine into a single narrow triangular profile?",
                "The paper is folded closed in half showing one triangular side.",
                "The dart is still lying open flat with both sides spread out.",
            ),
            mistakes: vec![],
            verification: VerificationMode::Auto,
        },
        Step {
            id: "s5".into(),
            title: "Fold wings down".into(),
            instruction: "Fold each wing down so its outer edge aligns with the bottom spine.".into(),
            detail: String::new(),
            clip: ClipRange { start_s: 58.0, end_s: 75.0 },
            done_frame_s: 73.0,
            expected_seconds: 15,
            done_check: mk_check(
                "Are both wings folded out from the center body forming a finished paper dart plane?",
                "A finished dart plane with two symmetric wings and a center keel is visible.",
                "The paper is still folded flat in half with no wings folded down.",
            ),
            mistakes: vec![],
            verification: VerificationMode::Auto,
        },
    ];
    ProcedureSpec {
        schema_version: 1,
        title: "Paper dart plane".into(),
        summary: "Fold a five-step paper dart plane.".into(),
        materials: vec!["One sheet of paper".into()],
        camera_setup: "Point the camera down at a contrasting desk surface.".into(),
        estimated_seconds: 72,
        steps,
    }
}

fn figure_8_knot_spec() -> ProcedureSpec {
    let steps = vec![
        Step {
            id: "s1".into(),
            title: "Form an overhand loop".into(),
            instruction: "Cross the working end over the standing part to make a clear loop.".into(),
            detail: String::new(),
            clip: ClipRange { start_s: 0.0, end_s: 15.0 },
            done_frame_s: 13.0,
            expected_seconds: 15,
            done_check: mk_check(
                "Does the cord form a single open loop with one end crossing over the standing line?",
                "One clean loop is visible with the working end crossing over.",
                "The cord is straight or tangled with no single loop.",
            ),
            mistakes: vec![],
            verification: VerificationMode::Auto,
        },
        Step {
            id: "s2".into(),
            title: "Wrap behind the standing line".into(),
            instruction: "Pass the working end behind the standing line so the cord forms an S shape.".into(),
            detail: String::new(),
            clip: ClipRange { start_s: 15.0, end_s: 32.0 },
            done_frame_s: 30.0,
            expected_seconds: 15,
            done_check: mk_check(
                "Does the working end wrap around the back of the standing line, ready to enter the top loop?",
                "The cord crosses over and then back behind the standing line in a figure-8 outline.",
                "The working end only crosses once or goes straight through the loop.",
            ),
            mistakes: vec![Mistake {
                id: "m1".into(),
                label: "Simple overhand knot".into(),
                check: mk_check(
                    "Was the working end tucked straight through the first loop without wrapping behind the standing line?",
                    "A simple single-twist overhand knot is formed instead of a figure-8 wrap.",
                    "The cord wraps behind the standing line or has not been tucked yet.",
                ),
                correction: "Pull the end back out, wrap it behind the standing line first, then tuck it through the loop.".into(),
            }],
            verification: VerificationMode::Auto,
        },
        Step {
            id: "s3".into(),
            title: "Tuck through the loop".into(),
            instruction: "Push the working end down through the front of the first loop.".into(),
            detail: String::new(),
            clip: ClipRange { start_s: 32.0, end_s: 48.0 },
            done_frame_s: 46.0,
            expected_seconds: 15,
            done_check: mk_check(
                "Is the working end threaded through the first loop, forming a loose figure-8 shape?",
                "A loose symmetrical figure-8 shape with two loops is clearly visible.",
                "The end has not been threaded through the loop yet.",
            ),
            mistakes: vec![],
            verification: VerificationMode::Auto,
        },
        Step {
            id: "s4".into(),
            title: "Dress and tighten".into(),
            instruction: "Pull both ends evenly to tighten the figure-8 knot neatly.".into(),
            detail: String::new(),
            clip: ClipRange { start_s: 48.0, end_s: 62.0 },
            done_frame_s: 60.0,
            expected_seconds: 12,
            done_check: mk_check(
                "Is the figure-8 knot pulled snug and compact with its classic double-collar shape?",
                "A tight, neat figure-8 knot sits compactly on the cord.",
                "The knot is still wide open and loose.",
            ),
            mistakes: vec![],
            verification: VerificationMode::Auto,
        },
    ];
    ProcedureSpec {
        schema_version: 1,
        title: "Figure-8 knot".into(),
        summary: "Tie a four-step figure-8 stopper knot.".into(),
        materials: vec!["60 cm of thick bright cord".into()],
        camera_setup: "Lay the cord on a plain contrasting surface in full view.".into(),
        estimated_seconds: 57,
        steps,
    }
}

fn load_labels(dir: &Path) -> Vec<(String, String)> {
    let csv = std::fs::read_to_string(dir.join("labels.csv"))
        .unwrap_or_else(|e| panic!("failed to read {}/labels.csv: {e}", dir.display()));
    csv.lines()
        .skip(1)
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            let (frame, state) = trimmed.split_once(',')?;
            Some((frame.trim().to_string(), state.trim().to_string()))
        })
        .collect()
}

fn load_frame_b64(dir: &Path, frame: &str) -> String {
    let name = if frame.ends_with(".jpg") {
        frame.to_string()
    } else {
        format!("{frame}.jpg")
    };
    let bytes = std::fs::read(dir.join(&name))
        .unwrap_or_else(|e| panic!("failed to read {}/{name}: {e}", dir.display()));
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn percentile(sorted: &[u64], pct: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = (((sorted.len() - 1) as f64) * pct).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("Usage: cargo run -p watchback-server --bin spike_s1 -- <paper-plane|figure-8-knot> <footage_dir> [ref_dir]");
        std::process::exit(2);
    }
    let spec = match args[1].as_str() {
        "paper-plane" => paper_plane_spec(),
        "figure-8-knot" => figure_8_knot_spec(),
        other => {
            eprintln!("Unknown task '{other}'. Use paper-plane or figure-8-knot.");
            std::process::exit(2);
        }
    };
    let footage_dir = PathBuf::from(&args[2]);
    let ref_dir = args.get(3).map(PathBuf::from);
    let labels = load_labels(&footage_dir);
    if labels.is_empty() {
        eprintln!("No labelled frames found in {}/labels.csv", footage_dir.display());
        std::process::exit(1);
    }

    // Pick reference frame per step: either `<ref_dir>/<step_id>.jpg` or the last frame labelled with `<step_id>`
    let mut ref_b64_by_step: BTreeMap<String, String> = BTreeMap::new();
    for step in &spec.steps {
        if let Some(ref rd) = ref_dir {
            let p = rd.join(format!("{}.jpg", step.id));
            if p.exists() {
                let bytes = std::fs::read(&p).expect("read ref frame");
                ref_b64_by_step.insert(
                    step.id.clone(),
                    base64::engine::general_purpose::STANDARD.encode(bytes),
                );
                continue;
            }
        }
        if let Some((frame, _)) = labels.iter().rev().find(|(_, st)| st == &step.id) {
            ref_b64_by_step.insert(step.id.clone(), load_frame_b64(&footage_dir, frame));
        }
    }

    let client = GeminiHttpClient::from_env();
    let configs = [
        (true, "medium"),
        (true, "low"),
        (false, "medium"),
        (false, "low"),
    ];

    let mut report = format!(
        "# Spike S1 Result — {}\n\nFootage: `{}` ({} labelled frames)\n\n",
        spec.title,
        footage_dir.display(),
        labels.len()
    );

    for (use_ref, resolution) in configs {
        let mut latencies: Vec<u64> = Vec::new();
        let mut passed_steps = 0usize;
        report.push_str(&format!(
            "## Config: `use_reference={use_ref}`, `resolution={resolution}`\n\n| Step | Mean pos | Mean prev | Separation | Pass (>=0.40) |\n| :--- | ---: | ---: | ---: | :---: |\n"
        ));

        for (idx, step) in spec.steps.iter().enumerate() {
            let prev_state = if idx == 0 {
                "before".to_string()
            } else {
                spec.steps[idx - 1].id.clone()
            };
            let pos_frames: Vec<&String> = labels
                .iter()
                .filter(|(_, st)| st == &step.id)
                .map(|(f, _)| f)
                .collect();
            let neg_frames: Vec<&String> = labels
                .iter()
                .filter(|(_, st)| st == &prev_state)
                .map(|(f, _)| f)
                .collect();

            let ref_b64 = if use_ref {
                ref_b64_by_step.get(&step.id).map(String::as_str)
            } else {
                None
            };

            let mut pos_scores = Vec::new();
            for (seq, frame) in pos_frames.iter().enumerate() {
                let fb64 = load_frame_b64(&footage_dir, frame);
                let v = verify_frame(
                    &client,
                    VerifyFrameArgs {
                        spec: &spec,
                        step_id: &step.id,
                        seq: seq as u32 + 1,
                        frame_b64: &fb64,
                        reference_b64: ref_b64,
                        learner_resolution: resolution,
                    },
                )
                .await
                .expect("Decisions API call failed");
                latencies.push(v.latency_ms);
                pos_scores.push(v.p_done);
            }

            let mut neg_scores = Vec::new();
            for (seq, frame) in neg_frames.iter().enumerate() {
                let fb64 = load_frame_b64(&footage_dir, frame);
                let v = verify_frame(
                    &client,
                    VerifyFrameArgs {
                        spec: &spec,
                        step_id: &step.id,
                        seq: (pos_frames.len() + seq) as u32 + 1,
                        frame_b64: &fb64,
                        reference_b64: ref_b64,
                        learner_resolution: resolution,
                    },
                )
                .await
                .expect("Decisions API call failed");
                latencies.push(v.latency_ms);
                neg_scores.push(v.p_done);
            }

            let mean_pos = if pos_scores.is_empty() {
                0.0
            } else {
                pos_scores.iter().sum::<f64>() / pos_scores.len() as f64
            };
            let mean_neg = if neg_scores.is_empty() {
                0.0
            } else {
                neg_scores.iter().sum::<f64>() / neg_scores.len() as f64
            };
            let sep = mean_pos - mean_neg;
            let ok = sep >= 0.40;
            if ok {
                passed_steps += 1;
            }
            report.push_str(&format!(
                "| {} ({}) | {:.3} | {:.3} | {:.3} | {} |\n",
                step.id,
                step.title,
                mean_pos,
                mean_neg,
                sep,
                if ok { "YES" } else { "NO" }
            ));
        }

        latencies.sort_unstable();
        let p50 = percentile(&latencies, 0.50);
        let p95 = percentile(&latencies, 0.95);
        report.push_str(&format!(
            "\nSteps passing: **{passed_steps}/{}** · Latency p50: **{p50} ms** · p95: **{p95} ms**\n\n",
            spec.steps.len()
        ));
    }

    let out_dir = Path::new("docs/spikes");
    std::fs::create_dir_all(out_dir).expect("create docs/spikes");
    let out_path = out_dir.join(format!("S1-{}-result.md", args[1]));
    std::fs::write(&out_path, &report).expect("write S1 result");
    println!("{report}");
    println!("Wrote {}", out_path.display());
}
