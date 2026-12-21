use std::error::Error;
use std::fs;

use context_compiler::evaluation::{run_evaluation, EvaluationCase};
use context_compiler::local_model::OpenAiCompatibleClient;
use context_compiler::{CharTokenEstimator, TokenBudget};

fn main() {
    if let Err(error) = run() {
        eprintln!("context experiment failed: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().collect();
    if arguments.len() < 5 || arguments.iter().any(|argument| argument == "--help") {
        eprintln!(
            "Usage: context-experiment <cases.json> <base-url> <model> <context-token-budget> [recent-event-limit] [max-output-tokens]"
        );
        eprintln!("Example: cargo run --features local-http --bin context-experiment -- examples/experiment_cases.json http://127.0.0.1:1234 local-model 1200 1");
        return if arguments.len() < 5 {
            Err("missing required arguments".into())
        } else {
            Ok(())
        };
    }

    let case_data = fs::read(&arguments[1])?;
    let cases: Vec<EvaluationCase> = serde_json::from_slice(&case_data)?;
    let budget = TokenBudget {
        max_tokens: arguments[4].parse()?,
    };
    let recent_event_limit: usize = match arguments.get(5) {
        Some(value) => value.parse()?,
        None => 8,
    };
    let max_output_tokens: usize = match arguments.get(6) {
        Some(value) => value.parse()?,
        None => 256,
    };
    let model = OpenAiCompatibleClient::new(&arguments[2], &arguments[3]);
    let report = run_evaluation(
        &cases,
        budget,
        recent_event_limit,
        max_output_tokens,
        &CharTokenEstimator,
        &model,
    )?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
