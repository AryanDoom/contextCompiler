//! Core data types for contextCompiler.
//!
//! This crate starts with the shared data model. Storage and compilation
//! behavior will be added in later implementation steps.

use serde::{Deserialize, Serialize};

pub mod compile;
pub mod evaluation;
pub mod local_model;
#[cfg(feature = "sqlite")]
pub mod sqlite;
pub mod store;

pub use compile::{compile_context, CharTokenEstimator, CompileError, TokenCounter};
#[cfg(feature = "sqlite")]
pub use sqlite::SqliteStore;
pub use store::{InMemoryStore, Store, StoreError};

/// A stable identifier used to connect events, context items, and sources.
pub type Id = String;

/// An event recorded from a coding-agent session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub id: Id,
    pub session_id: Id,
    pub timestamp_unix_ms: u64,
    pub kind: EventKind,
    pub content: String,
}

/// The kind of event received from an agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    UserMessage,
    AssistantMessage,
    ToolCall,
    ToolResult,
    FileReference,
    TaskBoundary,
    Other(String),
}

/// A reference to the origin of a context item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRef {
    pub event_id: Id,
    /// Optional file, symbol, or other location within the source event.
    pub location: Option<String>,
}

/// The context layer an item currently belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    /// Information needed for the current task or next inference.
    Immediate,
    /// Project information likely to matter across tasks.
    ActiveProject,
    /// Information retained for possible future retrieval.
    Retained,
}

/// How faithfully an item must be represented in compiled context.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Exactness {
    /// Preserve the content verbatim or omit it with an explanation.
    Exact,
    /// Condensation is allowed if its source remains available.
    Summarizable,
}

/// A derived or explicitly supplied piece of context.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextItem {
    pub id: Id,
    pub content: String,
    pub sources: Vec<SourceRef>,
    pub dependencies: Vec<Id>,
    pub layer: Layer,
    pub exactness: Exactness,
    /// Higher values indicate greater importance when choosing items.
    pub priority: i32,
    /// Optional human-readable explanation of how this item was obtained.
    pub extraction_method: Option<String>,
}

/// Information about the task for which context is being compiled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskQuery {
    pub description: String,
    pub relevant_files: Vec<String>,
    pub relevant_symbols: Vec<String>,
}

/// Maximum context size accepted by a compiler.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenBudget {
    pub max_tokens: usize,
}

/// Why a context item was included, summarized, or omitted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "status")]
pub enum ItemDisposition {
    Included,
    Summarized { summary: String },
    Omitted { reason: String },
}

/// One item and the compiler's decision about it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub item_id: Id,
    pub disposition: ItemDisposition,
    pub source_ids: Vec<Id>,
    pub estimated_tokens: usize,
}

/// The prompt-ready result and an explanation of the compiler's choices.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompilationResult {
    pub content: String,
    pub estimated_tokens: usize,
    pub manifest: Vec<ManifestEntry>,
}
