//! SQLite-backed persistence for events and context items.

use rusqlite::{params, Connection, OptionalExtension};

use crate::store::{Store, StoreError};
use crate::{ContextItem, Event};

/// A SQLite store with append-only events and insertion-ordered context items.
pub struct SqliteStore {
    connection: Connection,
}

impl SqliteStore {
    /// Open or create a database at `path`.
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, StoreError> {
        let connection = Connection::open(path).map_err(backend_error)?;
        Self::from_connection(connection)
    }

    /// Create an in-memory SQLite database, useful for experiments.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        let connection = Connection::open_in_memory().map_err(backend_error)?;
        Self::from_connection(connection)
    }

    fn from_connection(connection: Connection) -> Result<Self, StoreError> {
        connection
            .execute_batch(
                "PRAGMA foreign_keys = ON;
                 CREATE TABLE IF NOT EXISTS events (
                     id TEXT PRIMARY KEY NOT NULL,
                     session_id TEXT NOT NULL,
                     timestamp_unix_ms TEXT NOT NULL,
                     payload TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS context_items (
                     id TEXT PRIMARY KEY NOT NULL,
                     insertion_order INTEGER NOT NULL UNIQUE,
                     payload TEXT NOT NULL
                 );",
            )
            .map_err(backend_error)?;
        Ok(Self { connection })
    }

    fn load_values<T: serde::de::DeserializeOwned>(&self, sql: &str) -> Result<Vec<T>, StoreError> {
        let mut statement = self.connection.prepare(sql).map_err(backend_error)?;
        let payloads = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(backend_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(backend_error)?;
        payloads
            .into_iter()
            .map(|payload| {
                serde_json::from_str(&payload)
                    .map_err(|error| StoreError::Backend(error.to_string()))
            })
            .collect()
    }
}

impl Store for SqliteStore {
    fn append_event(&mut self, event: Event) -> Result<(), StoreError> {
        let payload = serde_json::to_string(&event)
            .map_err(|error| StoreError::Backend(error.to_string()))?;
        let timestamp = event.timestamp_unix_ms.to_string();
        self.connection
            .execute(
                "INSERT INTO events (id, session_id, timestamp_unix_ms, payload)
                 VALUES (?1, ?2, ?3, ?4)",
                params![&event.id, &event.session_id, timestamp, payload,],
            )
            .map_err(|error| match error {
                rusqlite::Error::SqliteFailure(ref code, _)
                    if code.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    StoreError::DuplicateEventId(event.id.clone())
                }
                other => backend_error(other),
            })?;
        Ok(())
    }

    fn insert_context_item(&mut self, item: ContextItem) -> Result<(), StoreError> {
        let payload =
            serde_json::to_string(&item).map_err(|error| StoreError::Backend(error.to_string()))?;
        self.connection
            .execute(
                "INSERT INTO context_items (id, insertion_order, payload)
                 VALUES (?1, (SELECT COALESCE(MAX(insertion_order), -1) + 1 FROM context_items), ?2)",
                params![&item.id, payload],
            )
            .map_err(|error| match error {
                rusqlite::Error::SqliteFailure(ref code, _)
                    if code.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    StoreError::DuplicateContextItemId(item.id.clone())
                }
                other => backend_error(other),
            })?;
        Ok(())
    }

    fn get_event(&self, id: &str) -> Result<Option<Event>, StoreError> {
        let payload = self
            .connection
            .query_row("SELECT payload FROM events WHERE id = ?1", [id], |row| {
                row.get::<_, String>(0)
            })
            .optional()
            .map_err(backend_error)?;
        payload
            .map(|payload| {
                serde_json::from_str(&payload)
                    .map_err(|error| StoreError::Backend(error.to_string()))
            })
            .transpose()
    }

    fn get_context_item(&self, id: &str) -> Result<Option<ContextItem>, StoreError> {
        let payload = self
            .connection
            .query_row(
                "SELECT payload FROM context_items WHERE id = ?1",
                [id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(backend_error)?;
        payload
            .map(|payload| {
                serde_json::from_str(&payload)
                    .map_err(|error| StoreError::Backend(error.to_string()))
            })
            .transpose()
    }

    fn events(&self) -> Result<Vec<Event>, StoreError> {
        self.load_values("SELECT payload FROM events ORDER BY rowid")
    }

    fn context_items(&self) -> Result<Vec<ContextItem>, StoreError> {
        self.load_values("SELECT payload FROM context_items ORDER BY insertion_order")
    }
}

fn backend_error(error: rusqlite::Error) -> StoreError {
    StoreError::Backend(error.to_string())
}
