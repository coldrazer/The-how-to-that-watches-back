#![forbid(unsafe_code)]

//! Task 0 key verification binary: runs the Decisions API quickstart check from `docs/04-gemini-integration.md`.
//! Usage: `cargo run -p watchback-server --bin verify_key`

use std::collections::BTreeMap;
use std::time::Instant;

use serde_json::json;
use watchback_core::question_batch::{DecisionCriteria, DecisionQuestion};
use watchback_server::gemini::client::GeminiHttpClient;
use watchback_server::gemini::verify::{DecisionRequest, DecisionsClient, DECISIONS_MODEL};

#[tokio::main]
async fn main() {
    let client = GeminiHttpClient::from_env();
    let mut questions = BTreeMap::new();
    questions.insert(
        "is_damaged".to_string(),
        DecisionQuestion {
            question_type: "noul".to_string(),
            instructions: "Did the item arrive damaged?".to_string(),
            criteria: DecisionCriteria {
                true_description: "The item itself arrived broken, cracked, or damaged.".to_string(),
                false_description: "The item arrived intact with no damage.".to_string(),
            },
        },
    );

    let req = DecisionRequest {
        model: DECISIONS_MODEL.to_string(),
        input: vec![json!({
            "type": "text",
            "text": "The blue mug I ordered on Monday arrived cracked on Wednesday."
        })],
        questions,
    };

    let started = Instant::now();
    match client.create(req).await {
        Ok(res) => {
            let ms = started.elapsed().as_millis();
            println!("HTTP 200 OK ({ms} ms)");
            for (k, ans) in &res.answers {
                println!(
                    "  {k}: type={} noul={:?} confidence={:?}",
                    ans.answer_type, ans.noul, ans.confidence
                );
            }
        }
        Err(err) => {
            eprintln!("Key verification failed: {err}");
            eprintln!("Put GEMINI_API_KEY=... in .env.local or your shell environment and re-run.");
            std::process::exit(1);
        }
    }
}
