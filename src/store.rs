//! Storage interfaces and an in-memory implementation.

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use crate::{ContextItem, Event, Id};

/// Operations needed by the context compiler to store session data.
///
/// Events are append-only: an existing event cannot be replaced through this
/// interface. Context items can be inserted once and are updated by later
/// steps through explicit operations.
pub trait Store {
    /// Append an event. Returns an error if its ID is already present.
    fn append_event(&mut self, event: Event) -> Result<(), StoreError>;

    /// Insert a context item. Returns an error if its ID is already present.
    fn insert_context_item(&mut self, item: ContextItem) -> Result<(), StoreError>;

    /// Find one event by ID.
    fn get_event(&self, id: &str) -> Result<Option<Event>, StoreError>;

    /// Find one context item by ID.
    fn get_context_item(&self, id: &str) -> Result<Option<ContextItem>, StoreError>;

    /// Return events in the order they were appended.
    fn events(&self) -> Result<Vec<Event>, StoreError>;

    /// Return context items in the order they were inserted.
    fn context_items(&self) -> Result<Vec<ContextItem>, StoreError>;
}

/// Errors returned by storage operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    DuplicateEventId(Id),
    DuplicateContextItemId(Id),
    Backend(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateEventId(id) => write!(formatter, "event ID already exists: {id}"),
            Self::DuplicateContextItemId(id) => {
                write!(formatter, "context item ID already exists: {id}")
            }
            Self::Backend(message) => write!(formatter, "storage error: {message}"),
        }
    }
}

impl Error for StoreError {}

/// A simple store that keeps events and context items in memory.
///
/// The vectors preserve insertion order. The maps make ID lookups efficient.
#[derive(Clone, Debug, Default)]
pub struct InMemoryStore {
    events: Vec<Event>,
    event_indices: HashMap<Id, usize>,
    context_items: Vec<ContextItem>,
    context_item_indices: HashMap<Id, usize>,
}

impl InMemoryStore {
    /// Create an empty store.
    pub fn new() -> Self {
        Self::default()
    }
}

impl Store for InMemoryStore {
    fn append_event(&mut self, event: Event) -> Result<(), StoreError> {
        if self.event_indices.contains_key(&event.id) {
            return Err(StoreError::DuplicateEventId(event.id));
        }

        let index = self.events.len();
        self.event_indices.insert(event.id.clone(), index);
        self.events.push(event);
        Ok(())
    }

    fn insert_context_item(&mut self, item: ContextItem) -> Result<(), StoreError> {
        if self.context_item_indices.contains_key(&item.id) {
            return Err(StoreError::DuplicateContextItemId(item.id));
        }

        let index = self.context_items.len();
        self.context_item_indices.insert(item.id.clone(), index);
        self.context_items.push(item);
        Ok(())
    }

    fn get_event(&self, id: &str) -> Result<Option<Event>, StoreError> {
        Ok(self
            .event_indices
            .get(id)
            .map(|&index| self.events[index].clone()))
    }

    fn get_context_item(&self, id: &str) -> Result<Option<ContextItem>, StoreError> {
        Ok(self
            .context_item_indices
            .get(id)
            .map(|&index| self.context_items[index].clone()))
    }

    fn events(&self) -> Result<Vec<Event>, StoreError> {
        Ok(self.events.clone())
    }

    fn context_items(&self) -> Result<Vec<ContextItem>, StoreError> {
        Ok(self.context_items.clone())
    }
}
