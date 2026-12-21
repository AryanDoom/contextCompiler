//! JSON stdin/stdout adapter used by the OpenCode plugin.

use std::io::{self, Read, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use context_compiler::{
    compile_context, CharTokenEstimator, ContextItem, Event, EventKind, Exactness, ItemDisposition,
    Layer, SourceRef, SqliteStore, Store, StoreError, TaskQuery, TokenBudget,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
struct CompileRequest {
    project_id: String,
    project_directory: String,
    session_id: String,
    token_budget: usize,
    messages: Vec<IncomingMessage>,
}

#[derive(Debug, Deserialize)]
struct IncomingMessage {
    id: String,
    role: String,
    text: String,
    /// Keep this message even if it has no lexical match, such as tool or image data.
    protected: bool,
    latest_user_message: bool,
}

#[derive(Debug, Serialize)]
struct CompileResponse {
    session_id: String,
    selected_message_ids: Vec<String>,
    context_text: String,
    estimated_context_tokens: usize,
    selected_count: usize,
    omitted_count: usize,
    manifest: Vec<context_compiler::ManifestEntry>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("context-compiler: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let request: CompileRequest = serde_json::from_str(&input)?;

    let database_path = std::env::var_os("CONTEXT_COMPILER_DB")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(&request.project_directory)
                .join(".context-compiler")
                .join("context.sqlite3")
        });
    if let Some(parent) = database_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut store = SqliteStore::open(&database_path)?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_millis()
        .min(u64::MAX as u128) as u64;

    for message in &request.messages {
        let event_id = source_event_id(&request.project_id, &request.session_id, &message.id);
        let kind = match message.role.as_str() {
            "user" => EventKind::UserMessage,
            "assistant" => EventKind::AssistantMessage,
            other => EventKind::Other(other.to_owned()),
        };
        match store.append_event(Event {
            id: event_id.clone(),
            session_id: request.session_id.clone(),
            timestamp_unix_ms: timestamp,
            kind,
            content: message.text.clone(),
        }) {
            Ok(()) | Err(StoreError::DuplicateEventId(_)) => {}
            Err(error) => return Err(error.into()),
        }

        let item = ContextItem {
            id: event_id.clone(),
            content: format!("{}: {}", message.role, message.text),
            sources: vec![SourceRef {
                event_id: event_id.clone(),
                location: None,
            }],
            dependencies: Vec::new(),
            layer: Layer::ActiveProject,
            exactness: Exactness::Exact,
            priority: 0,
            extraction_method: Some("OpenCode session message".into()),
        };
        match store.insert_context_item(item) {
            Ok(()) | Err(StoreError::DuplicateContextItemId(_)) => {}
            Err(error) => return Err(error.into()),
        }

        if message.role == "user" {
            for (index, fact) in extract_explicit_facts(&message.text)
                .into_iter()
                .enumerate()
            {
                let fact_item = ContextItem {
                    id: format!("fact:{event_id}:{index}"),
                    content: fact,
                    sources: vec![SourceRef {
                        event_id: event_id.clone(),
                        location: None,
                    }],
                    dependencies: Vec::new(),
                    layer: Layer::ActiveProject,
                    exactness: Exactness::Exact,
                    priority: 30,
                    extraction_method: Some("explicit user statement rule".into()),
                };
                match store.insert_context_item(fact_item) {
                    Ok(()) | Err(StoreError::DuplicateContextItemId(_)) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
    }

    let task_text = request
        .messages
        .iter()
        .find(|message| message.latest_user_message)
        .map(|message| message.text.as_str())
        .unwrap_or_default();
    let task = TaskQuery {
        description: task_text.to_owned(),
        relevant_files: Vec::new(),
        relevant_symbols: Vec::new(),
    };
    let project_prefix = format!("opencode:{}:", request.project_id);
    let mut items: Vec<ContextItem> = store
        .context_items()?
        .into_iter()
        .filter(|item| {
            item.sources
                .iter()
                .any(|source| source.event_id.starts_with(&project_prefix))
        })
        .collect();
    let latest_id = request
        .messages
        .iter()
        .find(|message| message.latest_user_message)
        .map(|message| source_event_id(&request.project_id, &request.session_id, &message.id));
    for item in &mut items {
        if Some(item.id.as_str()) == latest_id.as_deref() {
            item.layer = Layer::Immediate;
        }
    }

    let compilation = compile_context(
        &items,
        &task,
        TokenBudget {
            max_tokens: request.token_budget,
        },
        &CharTokenEstimator,
    )?;
    let selected_item_ids = compilation
        .manifest
        .iter()
        .filter(|entry| {
            matches!(
                &entry.disposition,
                context_compiler::ItemDisposition::Included
            )
        })
        .map(|entry| entry.item_id.clone())
        .collect::<Vec<_>>();
    let selected: std::collections::HashSet<&str> =
        std::collections::HashSet::from_iter(selected_item_ids.iter().map(String::as_str));
    let current_ids: std::collections::HashSet<String> = request
        .messages
        .iter()
        .filter(|message| message.latest_user_message || message.protected)
        .map(|message| source_event_id(&request.project_id, &request.session_id, &message.id))
        .collect();
    let fact_sources: std::collections::HashSet<String> = items
        .iter()
        .filter(|item| item.id.starts_with("fact:") && selected.contains(item.id.as_str()))
        .flat_map(|item| item.sources.iter().map(|source| source.event_id.clone()))
        .collect();
    let selected_message_ids: Vec<String> = selected_item_ids
        .iter()
        .filter(|item_id| item_id.starts_with(&project_prefix) && !item_id.starts_with("fact:"))
        .cloned()
        .collect();
    let context_text = items
        .iter()
        .filter(|item| {
            selected.contains(item.id.as_str())
                && !current_ids.contains(&item.id)
                && !(item.id.starts_with("opencode:") && fact_sources.contains(&item.id))
        })
        .map(|item| item.content.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    let current_message_ids: std::collections::HashSet<String> = request
        .messages
        .iter()
        .map(|message| source_event_id(&request.project_id, &request.session_id, &message.id))
        .collect();
    let selected_count = selected_message_ids
        .iter()
        .filter(|message_id| current_message_ids.contains(*message_id))
        .count();
    let omitted_count = compilation
        .manifest
        .iter()
        .filter(|entry| matches!(&entry.disposition, ItemDisposition::Omitted { .. }))
        .count();
    let response = CompileResponse {
        session_id: request.session_id,
        selected_message_ids,
        context_text,
        estimated_context_tokens: compilation.estimated_tokens,
        selected_count,
        omitted_count,
        manifest: compilation.manifest,
    };

    serde_json::to_writer(io::stdout().lock(), &response)?;
    io::stdout().lock().write_all(b"\n")?;
    Ok(())
}

fn source_event_id(project_id: &str, session_id: &str, message_id: &str) -> String {
    format!("opencode:{project_id}:{session_id}:{message_id}")
}

fn extract_explicit_facts(text: &str) -> Vec<String> {
    text.split(['.', '!', '\n'])
        .map(str::trim)
        .filter(|sentence| {
            if sentence.is_empty() || sentence.len() > 600 || sentence.ends_with('?') {
                return false;
            }
            let sentence = sentence.to_lowercase();
            [
                "project decision:",
                "we decided",
                "we will",
                "we'll",
                "i want ",
                "i'd like ",
                "i was thinking ",
                "our goal",
                "this project",
                "always ",
                "never ",
                "avoid ",
                "must ",
                "should ",
                "prefer ",
                "do not ",
                "don't ",
                "requires ",
                "require ",
            ]
            .iter()
            .any(|marker| sentence.starts_with(marker))
        })
        .map(str::to_owned)
        .collect()
}
