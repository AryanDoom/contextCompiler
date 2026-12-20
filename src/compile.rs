//! Deterministic task-aware context selection and budget enforcement.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt;

use crate::{
    CompilationResult, ContextItem, ItemDisposition, Layer, ManifestEntry, TaskQuery, TokenBudget,
};

/// Provides an estimated token count for text.
pub trait TokenCounter {
    fn count_tokens(&self, text: &str) -> usize;
}

/// A rough estimator for early experiments, not a model-specific tokenizer.
#[derive(Clone, Copy, Debug, Default)]
pub struct CharTokenEstimator;

impl TokenCounter for CharTokenEstimator {
    fn count_tokens(&self, text: &str) -> usize {
        text.chars().count().div_ceil(4)
    }
}

/// Errors caused by invalid context item relationships.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompileError {
    DuplicateItemId(String),
    MissingDependency {
        item_id: String,
        dependency_id: String,
    },
    DependencyCycle(String),
}

impl fmt::Display for CompileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateItemId(id) => write!(formatter, "duplicate context item ID: {id}"),
            Self::MissingDependency {
                item_id,
                dependency_id,
            } => write!(
                formatter,
                "context item {item_id} requires missing item {dependency_id}"
            ),
            Self::DependencyCycle(id) => {
                write!(formatter, "dependency cycle includes context item {id}")
            }
        }
    }
}

impl Error for CompileError {}

/// Select and order context items for a task while respecting a token budget.
///
/// Selection uses transparent lexical overlap, layer preference, and item
/// priority. Content is copied verbatim; this function does not summarize.
pub fn compile_context<C: TokenCounter>(
    items: &[ContextItem],
    task: &TaskQuery,
    budget: TokenBudget,
    token_counter: &C,
) -> Result<CompilationResult, CompileError> {
    let mut indices = HashMap::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        if indices.insert(item.id.as_str(), index).is_some() {
            return Err(CompileError::DuplicateItemId(item.id.clone()));
        }
    }

    let mut ranked: Vec<(usize, i64)> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| relevance_score(item, task).map(|score| (index, score)))
        .collect();
    ranked.sort_by(|(left_index, left_score), (right_index, right_score)| {
        right_score
            .cmp(left_score)
            .then_with(|| left_index.cmp(right_index))
    });

    let mut selected = HashSet::new();
    let mut omitted_reasons: HashMap<String, String> = HashMap::new();
    let mut ordered = Vec::new();

    for (index, _) in ranked {
        let item = &items[index];
        if selected.contains(&item.id) {
            continue;
        }

        let mut bundle = Vec::new();
        let mut visiting = HashSet::new();
        collect_dependency_closure(
            index,
            items,
            &indices,
            &selected,
            &mut visiting,
            &mut bundle,
        )?;

        let additional: Vec<usize> = bundle
            .into_iter()
            .filter(|dependency_index| !selected.contains(&items[*dependency_index].id))
            .collect();
        let additional_text = additional
            .iter()
            .map(|dependency_index| items[*dependency_index].content.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let mut combined_content = ordered
            .iter()
            .map(|selected_index| items[*selected_index].content.as_str())
            .collect::<Vec<_>>();
        combined_content.extend(
            additional
                .iter()
                .map(|selected_index| items[*selected_index].content.as_str()),
        );
        let combined_tokens = token_counter.count_tokens(&combined_content.join("\n\n"));

        if combined_tokens <= budget.max_tokens {
            for selected_index in additional {
                selected.insert(items[selected_index].id.clone());
                ordered.push(selected_index);
            }
        } else {
            omitted_reasons.insert(
                item.id.clone(),
                format!("would exceed token budget of {}", budget.max_tokens),
            );
        }
    }

    for item in items {
        if !selected.contains(&item.id) && !omitted_reasons.contains_key(&item.id) {
            omitted_reasons.insert(item.id.clone(), "not relevant to the current task".into());
        }
    }

    let content = ordered
        .iter()
        .map(|index| items[*index].content.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    let estimated_tokens = token_counter.count_tokens(&content);
    let manifest = items
        .iter()
        .map(|item| {
            let source_ids = item
                .sources
                .iter()
                .map(|source| source.event_id.clone())
                .collect();
            let item_tokens = token_counter.count_tokens(&item.content);
            let disposition = if selected.contains(&item.id) {
                ItemDisposition::Included
            } else {
                ItemDisposition::Omitted {
                    reason: omitted_reasons
                        .get(&item.id)
                        .cloned()
                        .unwrap_or_else(|| "not selected".into()),
                }
            };
            ManifestEntry {
                item_id: item.id.clone(),
                disposition,
                source_ids,
                estimated_tokens: item_tokens,
            }
        })
        .collect();

    Ok(CompilationResult {
        content,
        estimated_tokens,
        manifest,
    })
}

fn relevance_score(item: &ContextItem, task: &TaskQuery) -> Option<i64> {
    let layer_score = match item.layer {
        Layer::Immediate => 30,
        Layer::ActiveProject => 20,
        Layer::Retained => 5,
    };
    let item_terms = terms(&item.content);
    let task_terms = terms(&task.description);
    let lexical_matches = task_terms.intersection(&item_terms).count() as i64;
    let item_lower = item.content.to_lowercase();
    let path_matches = task
        .relevant_files
        .iter()
        .filter(|value| !value.is_empty() && item_lower.contains(&value.to_lowercase()))
        .count() as i64;
    let symbol_matches = task
        .relevant_symbols
        .iter()
        .filter(|value| !value.is_empty() && item_lower.contains(&value.to_lowercase()))
        .count() as i64;

    let has_task_match = lexical_matches > 0 || path_matches > 0 || symbol_matches > 0;
    if item.layer != Layer::Immediate && !has_task_match {
        return None;
    }

    Some(
        layer_score
            + i64::from(item.priority)
            + lexical_matches * 3
            + path_matches * 12
            + symbol_matches * 10,
    )
}

fn terms(text: &str) -> HashSet<String> {
    text.split(|character: char| !character.is_alphanumeric() && character != '_')
        .filter(|term| !term.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn collect_dependency_closure(
    index: usize,
    items: &[ContextItem],
    indices: &HashMap<&str, usize>,
    selected: &HashSet<String>,
    visiting: &mut HashSet<String>,
    ordered: &mut Vec<usize>,
) -> Result<(), CompileError> {
    let item = &items[index];
    if selected.contains(&item.id) {
        return Ok(());
    }
    if !visiting.insert(item.id.clone()) {
        return Err(CompileError::DependencyCycle(item.id.clone()));
    }

    for dependency_id in &item.dependencies {
        let dependency_index = indices
            .get(dependency_id.as_str())
            .copied()
            .ok_or_else(|| CompileError::MissingDependency {
                item_id: item.id.clone(),
                dependency_id: dependency_id.clone(),
            })?;
        collect_dependency_closure(
            dependency_index,
            items,
            indices,
            selected,
            visiting,
            ordered,
        )?;
    }

    visiting.remove(&item.id);
    ordered.push(index);
    Ok(())
}
