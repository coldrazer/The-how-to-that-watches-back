use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::schema::Step;

pub const BATCH_VERSION: u32 = 1;

pub const IN_VIEW_QUESTION: &str =
    "Are a person's hands or the item being worked on clearly visible in the LEARNER photo?";
pub const IN_VIEW_YES_MEANS: &str =
    "Hands or the work item are visible and sharp enough to judge.";
pub const IN_VIEW_NO_MEANS: &str =
    "No hands and no work item are visible, or the photo is too dark or blurred to judge.";
pub const JUDGE_LEARNER_SUFFIX: &str = "Judge only the LEARNER photo.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionCriteria {
    pub true_description: String,
    pub false_description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionQuestion {
    #[serde(rename = "type")]
    pub question_type: String,
    pub instructions: String,
    pub criteria: DecisionCriteria,
}

fn with_learner_suffix(question: &str) -> String {
    let trimmed = question.trim();
    if trimmed.ends_with(JUDGE_LEARNER_SUFFIX) {
        trimmed.to_string()
    } else {
        format!("{trimmed} {JUDGE_LEARNER_SUFFIX}")
    }
}

/// Builds the fixed Decisions API question batch matching `docs/04-gemini-integration.md`.
pub fn build_question_batch(
    step: &Step,
    next_step: Option<&Step>,
) -> BTreeMap<String, DecisionQuestion> {
    let mut batch = BTreeMap::new();

    batch.insert(
        "done".to_string(),
        DecisionQuestion {
            question_type: "noul".to_string(),
            instructions: with_learner_suffix(&step.done_check.question),
            criteria: DecisionCriteria {
                true_description: step.done_check.yes_means.clone(),
                false_description: step.done_check.no_means.clone(),
            },
        },
    );

    for mistake in &step.mistakes {
        batch.insert(
            mistake.id.clone(),
            DecisionQuestion {
                question_type: "noul".to_string(),
                instructions: with_learner_suffix(&mistake.check.question),
                criteria: DecisionCriteria {
                    true_description: mistake.check.yes_means.clone(),
                    false_description: mistake.check.no_means.clone(),
                },
            },
        );
    }

    if let Some(next) = next_step {
        batch.insert(
            "next_done".to_string(),
            DecisionQuestion {
                question_type: "noul".to_string(),
                instructions: with_learner_suffix(&next.done_check.question),
                criteria: DecisionCriteria {
                    true_description: next.done_check.yes_means.clone(),
                    false_description: next.done_check.no_means.clone(),
                },
            },
        );
    }

    batch.insert(
        "in_view".to_string(),
        DecisionQuestion {
            question_type: "noul".to_string(),
            instructions: IN_VIEW_QUESTION.to_string(),
            criteria: DecisionCriteria {
                true_description: IN_VIEW_YES_MEANS.to_string(),
                false_description: IN_VIEW_NO_MEANS.to_string(),
            },
        },
    );

    batch
}
