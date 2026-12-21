//! A small paired comparison between recent-history and compiled context.

use std::error::Error;
use std::fmt;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::compile::{compile_context, CompileError, TokenCounter};
use crate::local_model::{ModelClient, ModelError};
use crate::{ContextItem, Event, TaskQuery, TokenBudget};

/// One reproducible coding task for the local-model experiment.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvaluationCase {
    pub id: String,
    pub task: TaskQuery,
    pub events: Vec<Event>,
    pub context_items: Vec<ContextItem>,
    /// Every phrase must appear in the output for the simple check to pass.
    pub expected_phrases: Vec<String>,
}

/// Results from both input strategies for one task.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CaseResult {
    pub case_id: String,
    pub baseline_output: String,
    pub compiled_output: String,
    pub baseline_tokens: usize,
    pub compiled_tokens: usize,
    pub baseline_elapsed_ms: u128,
    pub compiled_elapsed_ms: u128,
    pub baseline_passed: bool,
    pub compiled_passed: bool,
}

/// Aggregate report for a paired evaluation run.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvaluationReport {
    pub results: Vec<CaseResult>,
    pub baseline_pass_count: usize,
    pub compiled_pass_count: usize,
    pub baseline_average_tokens: usize,
    pub compiled_average_tokens: usize,
}

#[derive(Debug)]
pub enum EvaluationError {
    Compile(CompileError),
    Model(ModelError),
}

impl fmt::Display for EvaluationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Compile(error) => write!(formatter, "context compilation failed: {error}"),
            Self::Model(error) => write!(formatter, "model request failed: {error}"),
        }
    }
}

impl Error for EvaluationError {}

/// Run baseline and compiled prompts for each case using the same model.
pub fn run_evaluation<C: TokenCounter, M: ModelClient>(
    cases: &[EvaluationCase],
    budget: TokenBudget,
    recent_event_limit: usize,
    max_output_tokens: usize,
    token_counter: &C,
    model: &M,
) -> Result<EvaluationReport, EvaluationError> {
    let mut results = Vec::with_capacity(cases.len());

    for case in cases {
        let mut recent_events: Vec<&Event> =
            case.events.iter().rev().take(recent_event_limit).collect();
        recent_events.reverse();
        let baseline_context = recent_events
            .into_iter()
            .map(|event| format!("{:?}: {}", event.kind, event.content))
            .collect::<Vec<_>>()
            .join("\n");
        let baseline_prompt = format!(
            "Task:\n{}\n\nRecent conversation history:\n{}",
            case.task.description, baseline_context
        );

        let compilation = compile_context(&case.context_items, &case.task, budget, token_counter)
            .map_err(EvaluationError::Compile)?;
        let compiled_prompt = format!(
            "Task:\n{}\n\nCompiled project context:\n{}",
            case.task.description, compilation.content
        );

        let baseline_tokens = token_counter.count_tokens(&baseline_prompt);
        let compiled_tokens = token_counter.count_tokens(&compiled_prompt);

        let started = Instant::now();
        let baseline_output = model
            .generate(&baseline_prompt, max_output_tokens)
            .map_err(EvaluationError::Model)?;
        let baseline_elapsed_ms = started.elapsed().as_millis();

        let started = Instant::now();
        let compiled_output = model
            .generate(&compiled_prompt, max_output_tokens)
            .map_err(EvaluationError::Model)?;
        let compiled_elapsed_ms = started.elapsed().as_millis();

        results.push(CaseResult {
            case_id: case.id.clone(),
            baseline_passed: contains_expected(&baseline_output, &case.expected_phrases),
            compiled_passed: contains_expected(&compiled_output, &case.expected_phrases),
            baseline_output,
            compiled_output,
            baseline_tokens,
            compiled_tokens,
            baseline_elapsed_ms,
            compiled_elapsed_ms,
        });
    }

    let count = results.len();
    let baseline_token_sum: usize = results.iter().map(|result| result.baseline_tokens).sum();
    let compiled_token_sum: usize = results.iter().map(|result| result.compiled_tokens).sum();
    Ok(EvaluationReport {
        baseline_pass_count: results
            .iter()
            .filter(|result| result.baseline_passed)
            .count(),
        compiled_pass_count: results
            .iter()
            .filter(|result| result.compiled_passed)
            .count(),
        baseline_average_tokens: if count == 0 {
            0
        } else {
            baseline_token_sum / count
        },
        compiled_average_tokens: if count == 0 {
            0
        } else {
            compiled_token_sum / count
        },
        results,
    })
}

fn contains_expected(output: &str, expected_phrases: &[String]) -> bool {
    let output = output.to_lowercase();
    expected_phrases
        .iter()
        .all(|phrase| output.contains(&phrase.to_lowercase()))
}
