use crate::database::{Database, DatabaseError};
use crate::domain::DispatchId;
use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;
use thiserror::Error;
use tokio::sync::mpsc;
use tokio::task;
use tracing::warn;

const BUFFER_SIZE: usize = 1024;

type DeviceId = String;
type PropertyId = String;
type FlowId = String;
pub type Origins = BTreeMap<DeviceId, BTreeMap<PropertyId, Vec<FlowId>>>;

pub enum EventLogMessage {
    Dispatched { id: DispatchId, at: DateTime<Utc>, origins: Origins },
}

pub type EventLogSender = mpsc::Sender<EventLogMessage>;

/// Starts writing the messages it receives to the event log and returns the sender to send them with
pub fn spawn(database: Database) -> EventLogSender {
    let (tx, rx) = mpsc::channel(BUFFER_SIZE);
    task::spawn(receive(database, rx));
    tx
}

/// Never blocks the caller: the event log is best effort, so a message is dropped when the channel is full
pub fn send(tx: &EventLogSender, message: EventLogMessage) {
    if let Err(e) = tx.try_send(message) {
        warn!("⚠️ Event log is full or closed, dropping event: {e}");
    }
}

async fn receive(database: Database, mut rx: mpsc::Receiver<EventLogMessage>) {
    while let Some(message) = rx.recv().await {
        if let Err(e) = database.call(move |conn| write(conn, message)).await {
            warn!("⚠️ Unable to write to the event log: {e}");
        }
    }
}

fn write(conn: &mut Connection, message: EventLogMessage) -> Result<(), EventLogError> {
    match message {
        EventLogMessage::Dispatched { id, at, origins } => {
            conn.execute(
                "INSERT INTO dispatches (id, at, origins) VALUES (?1, ?2, ?3)",
                params![id.to_string(), at.to_rfc3339(), serde_json::to_string(&origins)?],
            )
            .map_err(DatabaseError::from)?;
        }
    }
    Ok(())
}

#[derive(Error, Debug)]
pub enum EventLogError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error("unable to serialize the event: {0}")]
    Serialize(#[from] serde_json::Error),
}

pub const MIGRATIONS: &[&str] = &[
    // v1: initial schema
    "CREATE TABLE dispatches (
        id TEXT PRIMARY KEY,             -- DispatchId, a UUID v7
        at TEXT NOT NULL,
        origins TEXT NOT NULL            -- JSON: device → property → flow ids
    );
    CREATE TABLE events (
        id INTEGER PRIMARY KEY,
        at TEXT NOT NULL,
        kind TEXT NOT NULL,              -- property_changed
        device_id TEXT,
        property_id TEXT,
        old_value TEXT, new_value TEXT,  -- display values
        initiated_by TEXT NOT NULL,      -- hearth, external, device
        dispatch_id TEXT                 -- no FK: the dispatch may have been dropped
    );
    CREATE INDEX events_device_at ON events(device_id, at);
    CREATE INDEX events_at ON events(at);
    CREATE INDEX events_dispatch_id ON events(dispatch_id);",
];

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::path::Path;

    #[tokio::test]
    async fn write_inserts_a_dispatch() {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        let id = DispatchId::new();
        let at = DateTime::parse_from_rfc3339("2026-01-02T03:04:05Z").unwrap().to_utc();
        let origins = Origins::from([(
            "device_id".to_string(),
            BTreeMap::from([("on".to_string(), vec!["flow".to_string(), "other_flow".to_string()])]),
        )]);

        let row = database
            .call(move |conn| {
                write(conn, EventLogMessage::Dispatched { id, at, origins })?;
                conn.query_row("SELECT id, at, origins FROM dispatches", [], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))
                })
                .map_err(|e| EventLogError::Database(e.into()))
            })
            .await
            .unwrap();

        assert_eq!(
            row,
            (
                id.to_string(),
                "2026-01-02T03:04:05+00:00".to_string(),
                r#"{"device_id":{"on":["flow","other_flow"]}}"#.to_string()
            )
        );
    }

    #[tokio::test]
    async fn write_fails_for_a_duplicate_dispatch() {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        let id = DispatchId::new();
        let dispatched = move || EventLogMessage::Dispatched { id, at: Utc::now(), origins: Origins::new() };

        let result = database
            .call(move |conn| {
                write(conn, dispatched())?;
                write(conn, dispatched())
            })
            .await;

        assert!(matches!(result, Err(EventLogError::Database(_))));
    }
}
