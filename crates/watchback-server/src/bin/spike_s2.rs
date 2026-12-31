#![forbid(unsafe_code)]

//! Spike S2: uploads one expert video via Gemini Files API and compares `gemini-helium`
//! capture drafts across `processing` modes: `"auto"`, `"agentic"`, and `{ type: "static", fps: 2 }`.
//!
//! Usage:
//!   cargo run -p watchback-server --bin spike_s2 -- <video_path> <video_seconds> [mime_type]

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::json;
use watchback_core::schema::{normalize_draft, ProcedureDraft};
use watchback_server::gemini::capture::{build_capture_request, FilesClient, InteractionsClient};
use watchback_server::gemini::client::GeminiHttpClient;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("Usage: cargo run -p watchback-server --bin spike_s2 -- <video_path> <video_seconds> [mime_type]");
        std::process::exit(2);
    }
    let video_path = Path::new(&args[1]);
    let video_seconds: f64 = args[2].parse().expect("video_seconds must be a number");
    let mime_type = args
        .get(3)
        .cloned()
        .unwrap_or_else(|| match video_path.extension().and_then(|e| e.to_str()) {
            Some("webm") => "video/webm".to_string(),
            Some("mov") => "video/quicktime".to_string(),
            _ => "video/mp4".to_string(),
        });

    let bytes = std::fs::read(video_path).expect("read expert video");
    let display_name = video_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("expert.mp4");

    let client = GeminiHttpClient::from_env();
    println!("Uploading {display_name} ({} bytes, {mime_type}) to Gemini Files API...", bytes.len());
    let mut file = client
        .upload_bytes(display_name, &mime_type, bytes)
        .await
        .expect("Files API upload failed");
    println!("Uploaded as {} (state={})", file.name, file.state);

    while file.state == "PROCESSING" {
        tokio::time::sleep(Duration::from_secs(3)).await;
        file = client.get_file(&file.name).await.expect("get_file failed");
        println!("  file state: {}", file.state);
    }
    if file.state != "ACTIVE" {
        eprintln!("File failed processing: {:?}", file);
        std::process::exit(1);
    }

    let modes = [
        ("auto", json!("auto")),
        ("agentic", json!("agentic")),
        ("static_2fps", json!({ "type": "static", "fps": 2 })),
    ];

    let mut report = format!(
        "# Spike S2 Result — `{display_name}`\n\nVideo length: {video_seconds:.1}s · File URI: `{}`\n\n",
        file.uri
    );

    for (label, processing) in modes {
        println!("Starting capture interaction with processing={label}...");
        let started = Instant::now();
        let req = build_capture_request(&file, processing);
        let mut inter = client
            .create_interaction(req)
            .await
            .expect("create_interaction failed");

        while inter.status == "in_progress" || inter.status == "queued" {
            tokio::time::sleep(Duration::from_secs(3)).await;
            inter = client
                .get_interaction(&inter.id)
                .await
                .expect("get_interaction failed");
            println!("  [{label}] status={} ({:.1}s)", inter.status, started.elapsed().as_secs_f64());
        }

        let elapsed = started.elapsed().as_secs_f64();
        report.push_str(&format!(
            "## Mode `{label}` (status: `{}`, elapsed: {elapsed:.1}s)\n\n",
            inter.status
        ));

        match inter.output_text {
            Some(text) => match serde_json::from_str::<ProcedureDraft>(&text) {
                Ok(draft) => match normalize_draft(draft, video_seconds) {
                    Ok(spec) => {
                        report.push_str(&format!(
                            "Title: **{}** ({} steps)\n\n",
                            spec.title,
                            spec.steps.len()
                        ));
                        for s in &spec.steps {
                            report.push_str(&format!(
                                "- **{} {}** (`{:.0}s–{:.0}s`, done `{:.0}s`): {}\n  - Done check: `{}`\n",
                                s.id,
                                s.title,
                                s.clip.start_s,
                                s.clip.end_s,
                                s.done_frame_s,
                                s.instruction,
                                s.done_check.question
                            ));
                            for m in &s.mistakes {
                                report.push_str(&format!(
                                    "  - Mistake {} ({}): `{}`\n",
                                    m.id, m.label, m.check.question
                                ));
                            }
                        }
                        report.push('\n');
                    }
                    Err(err) => {
                        report.push_str(&format!("Normalization error: `{err}`\n\n"));
                    }
                },
                Err(err) => {
                    report.push_str(&format!("JSON parse error: `{err}`\n\nRaw:\n```json\n{text}\n```\n\n"));
                }
            },
            None => {
                report.push_str("No `output_text` returned.\n\n");
            }
        }
    }

    let out_dir = Path::new("docs/spikes");
    std::fs::create_dir_all(out_dir).expect("create docs/spikes");
    let out_path = out_dir.join("S2-result.md");
    std::fs::write(&out_path, &report).expect("write S2 result");
    println!("Wrote {}", out_path.display());
}
