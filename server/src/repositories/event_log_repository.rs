use crate::database::{Database, DatabaseError};
use crate::domain::{DispatchId, FailureReason, InitiatedBy};
use chrono::{DateTime, Utc};
use rusqlite::types::Type;
use rusqlite::{Row, params};
use std::error::Error;
use thiserror::Error;

const COLUMNS: &str = "id, at, kind, device_id, property_id, old_value, new_value, initiated_by, dispatch_id, \
                       integration, reason, flow_id, triggered_by, node_id, detail";

/// Reads the event log that `event_log` writes. The id is the cursor: it only grows, unlike `at` which isn't unique.
#[derive(Debug)]
pub struct EventLogRepository {
    database: Database,
}

impl EventLogRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }

    /// Returns at most `limit` events before the given id, or the latest when there is none, newest first
    pub async fn list_before(
        &self,
        before: Option<i64>,
        limit: u32,
    ) -> Result<Vec<StoredEvent>, EventLogRepositoryError> {
        let before = before.unwrap_or(i64::MAX);
        self.database
            .call(move |conn| {
                let mut statement =
                    conn.prepare(&format!("SELECT {COLUMNS} FROM events WHERE id < ?1 ORDER BY id DESC LIMIT ?2"))?;
                let rows = statement.query_map(params![before, limit], row_to_stored_event)?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .await
    }

    /// Returns at most `limit` events after the given id, oldest first. Starts at the oldest event when the id was pruned.
    pub async fn list_after(&self, after: i64, limit: u32) -> Result<Vec<StoredEvent>, EventLogRepositoryError> {
        self.database
            .call(move |conn| {
                let mut statement =
                    conn.prepare(&format!("SELECT {COLUMNS} FROM events WHERE id > ?1 ORDER BY id LIMIT ?2"))?;
                let rows = statement.query_map(params![after, limit], row_to_stored_event)?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .await
    }
}

// Maps the text that `event_log::write` stores back to the types; its round-trip tests keep both sides in sync
fn row_to_stored_event(row: &Row) -> rusqlite::Result<StoredEvent> {
    let at: String = row.get("at")?;
    let at = DateTime::parse_from_rfc3339(&at).map_err(|err| conversion_failure(row, "at", err))?.to_utc();

    let kind: String = row.get("kind")?;
    let kind = match kind.as_str() {
        "property_changed" => StoredEventKind::PropertyChanged {
            device_id: row.get("device_id")?,
            property_id: row.get("property_id")?,
            old_value: row.get("old_value")?,
            new_value: row.get("new_value")?,
            initiated_by: initiated_by(row)?,
        },
        "command_failed" => StoredEventKind::CommandFailed {
            device_id: row.get("device_id")?,
            dispatch_id: dispatch_id(row)?,
            integration: row.get("integration")?,
            reason: reason(row)?,
            detail: row.get("detail")?,
        },
        "flow_failed" => StoredEventKind::FlowFailed {
            flow_id: row.get("flow_id")?,
            trigger: trigger(row)?,
            detail: row.get("detail")?,
        },
        other => return Err(conversion_failure(row, "kind", UnknownValue(other.to_string()))),
    };

    Ok(StoredEvent { id: row.get("id")?, at, kind })
}

fn initiated_by(row: &Row) -> rusqlite::Result<InitiatedBy> {
    let initiated_by: String = row.get("initiated_by")?;
    match initiated_by.as_str() {
        "hearth" => Ok(InitiatedBy::Hearth(dispatch_id(row)?)),
        "external" => Ok(InitiatedBy::External),
        "device" => Ok(InitiatedBy::Device),
        other => Err(conversion_failure(row, "initiated_by", UnknownValue(other.to_string()))),
    }
}

fn dispatch_id(row: &Row) -> rusqlite::Result<DispatchId> {
    let dispatch_id: String = row.get("dispatch_id")?;
    dispatch_id.parse().map_err(|err| conversion_failure(row, "dispatch_id", err))
}

fn reason(row: &Row) -> rusqlite::Result<FailureReason> {
    let reason: String = row.get("reason")?;
    match reason.as_str() {
        "timeout" => Ok(FailureReason::Timeout),
        "unreachable" => Ok(FailureReason::Unreachable),
        "rate_limited" => Ok(FailureReason::RateLimited),
        "rejected" => Ok(FailureReason::Rejected),
        other => Err(conversion_failure(row, "reason", UnknownValue(other.to_string()))),
    }
}

fn trigger(row: &Row) -> rusqlite::Result<StoredTrigger> {
    let triggered_by: String = row.get("triggered_by")?;
    match triggered_by.as_str() {
        "schedule" => Ok(StoredTrigger::Schedule),
        "store_change" => {
            // The device and property are written together, so the device tells whether there was a change
            let device_id: Option<String> = row.get("device_id")?;
            let changed = match device_id {
                Some(device_id) => Some(ChangedProperty { device_id, property_id: row.get("property_id")? }),
                None => None,
            };
            Ok(StoredTrigger::StoreChange(changed))
        }
        "wake" => Ok(StoredTrigger::Wake { node_id: row.get("node_id")? }),
        other => Err(conversion_failure(row, "triggered_by", UnknownValue(other.to_string()))),
    }
}

/// Fails like rusqlite does for a value it can't convert, so every unreadable column is reported the same way
fn conversion_failure(row: &Row, column: &str, err: impl Error + Send + Sync + 'static) -> rusqlite::Error {
    match row.as_ref().column_index(column) {
        Ok(index) => rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(err)),
        Err(err) => err,
    }
}

#[derive(Error, Debug)]
#[error("unknown value '{0}'")]
struct UnknownValue(String);

#[derive(Debug, PartialEq)]
pub struct StoredEvent {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub kind: StoredEventKind,
}

#[derive(Debug, PartialEq)]
pub enum StoredEventKind {
    PropertyChanged {
        device_id: String,
        property_id: String,
        old_value: Option<String>,
        new_value: String,
        initiated_by: InitiatedBy,
    },
    CommandFailed {
        device_id: String,
        dispatch_id: DispatchId,
        integration: String,
        reason: FailureReason,
        detail: String,
    },
    FlowFailed {
        flow_id: String,
        trigger: StoredTrigger,
        detail: String,
    },
}

/// What made the failed flow run. Unlike `FlowTrigger`, the change has no `initiated_by` as it isn't stored.
#[derive(Debug, PartialEq)]
pub enum StoredTrigger {
    Schedule,
    StoreChange(Option<ChangedProperty>),
    Wake { node_id: String },
}

#[derive(Debug, PartialEq)]
pub struct ChangedProperty {
    pub device_id: String,
    pub property_id: String,
}

#[derive(Error, Debug)]
pub enum EventLogRepositoryError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use std::path::Path;

    fn open_in_memory() -> EventLogRepository {
        let database = Database::open(Path::new(":memory:"), crate::event_log::MIGRATIONS)
            .expect("failed to open in-memory database");
        EventLogRepository::new(database)
    }

    // Bypasses the repository to write rows directly
    async fn execute(repository: &EventLogRepository, sql: &'static str) {
        repository
            .database
            .call(move |conn| conn.execute_batch(sql).map_err(DatabaseError::from))
            .await
            .expect("execute");
    }

    // Writes the events with ids 1 to 5
    async fn insert_five_events(repository: &EventLogRepository) {
        execute(
            repository,
            "INSERT INTO events (id, at, kind, device_id, property_id, new_value, initiated_by) VALUES
                (1, '2026-12-07T21:00:01+00:00', 'property_changed', 'lamp', 'on', 'true', 'device'),
                (2, '2026-12-07T21:00:02+00:00', 'property_changed', 'lamp', 'on', 'false', 'device'),
                (3, '2026-12-07T21:00:03+00:00', 'property_changed', 'lamp', 'on', 'true', 'device'),
                (4, '2026-12-07T21:00:04+00:00', 'property_changed', 'lamp', 'on', 'false', 'device'),
                (5, '2026-12-07T21:00:05+00:00', 'property_changed', 'lamp', 'on', 'true', 'device');",
        )
        .await;
    }

    fn ids(events: &[StoredEvent]) -> Vec<i64> {
        events.iter().map(|event| event.id).collect()
    }

    #[tokio::test]
    async fn list_before_returns_empty_for_a_fresh_database() {
        let repository = open_in_memory();

        let events = repository.list_before(None, 10).await.expect("list succeeded");

        assert!(events.is_empty());
    }

    #[tokio::test]
    async fn list_before_without_an_id_returns_the_latest_events_newest_first() {
        let repository = open_in_memory();
        insert_five_events(&repository).await;

        let events = repository.list_before(None, 2).await.expect("list succeeded");

        assert_eq!(ids(&events), vec![5, 4]);
    }

    #[tokio::test]
    async fn list_before_returns_the_events_before_the_id_newest_first() {
        let repository = open_in_memory();
        insert_five_events(&repository).await;

        let events = repository.list_before(Some(4), 2).await.expect("list succeeded");

        assert_eq!(ids(&events), vec![3, 2]);
    }

    #[tokio::test]
    async fn list_before_returns_empty_before_the_oldest_event() {
        let repository = open_in_memory();
        insert_five_events(&repository).await;

        let events = repository.list_before(Some(1), 2).await.expect("list succeeded");

        assert!(events.is_empty());
    }

    #[tokio::test]
    async fn list_after_returns_the_events_after_the_id_oldest_first() {
        let repository = open_in_memory();
        insert_five_events(&repository).await;

        let events = repository.list_after(2, 2).await.expect("list succeeded");

        assert_eq!(ids(&events), vec![3, 4]);
    }

    #[tokio::test]
    async fn list_after_a_pruned_id_starts_at_the_oldest_event() {
        let repository = open_in_memory();
        insert_five_events(&repository).await;
        execute(&repository, "DELETE FROM events WHERE id <= 3;").await;

        let events = repository.list_after(1, 10).await.expect("list succeeded");

        assert_eq!(ids(&events), vec![4, 5]);
    }

    #[tokio::test]
    async fn list_after_the_latest_id_returns_empty() {
        let repository = open_in_memory();
        insert_five_events(&repository).await;

        let events = repository.list_after(5, 10).await.expect("list succeeded");

        assert!(events.is_empty());
    }

    #[rstest]
    #[case::invalid_moment(
        "INSERT INTO events (at, kind, device_id, property_id, new_value, initiated_by)
         VALUES ('yesterday', 'property_changed', 'lamp', 'on', 'true', 'device');",
        1
    )]
    #[case::unknown_kind(
        "INSERT INTO events (at, kind, initiated_by) VALUES ('2026-12-07T21:00:00+00:00', 'unknown', 'device');",
        2
    )]
    #[case::unknown_initiator(
        "INSERT INTO events (at, kind, device_id, property_id, new_value, initiated_by)
         VALUES ('2026-12-07T21:00:00+00:00', 'property_changed', 'lamp', 'on', 'true', 'nobody');",
        7
    )]
    #[case::invalid_dispatch_id(
        "INSERT INTO events (at, kind, device_id, property_id, new_value, initiated_by, dispatch_id)
         VALUES ('2026-12-07T21:00:00+00:00', 'property_changed', 'lamp', 'on', 'true', 'hearth', 'dispatch');",
        8
    )]
    #[case::unknown_reason(
        "INSERT INTO events (at, kind, device_id, initiated_by, dispatch_id, integration, reason, detail)
         VALUES ('2026-12-07T21:00:00+00:00', 'command_failed', 'lamp', 'hearth',
                 '01939e6a-0000-7000-8000-000000000000', 'hue', 'tired', 'detail');",
        10
    )]
    #[case::unknown_trigger(
        "INSERT INTO events (at, kind, initiated_by, flow_id, triggered_by, detail)
         VALUES ('2026-12-07T21:00:00+00:00', 'flow_failed', 'hearth', 'night', 'moon', 'detail');",
        12
    )]
    #[tokio::test]
    async fn list_fails_for_an_unreadable_value(#[case] sql: &'static str, #[case] column: usize) {
        let repository = open_in_memory();
        execute(&repository, sql).await;

        let result = repository.list_before(None, 10).await;

        assert!(
            matches!(result, Err(EventLogRepositoryError::Sqlite(rusqlite::Error::FromSqlConversionFailure(index, ..))) if index == column),
            "unexpected result: {result:?}"
        );
    }

    #[tokio::test]
    async fn list_fails_for_a_missing_value_its_kind_requires() {
        let repository = open_in_memory();
        execute(
            &repository,
            "INSERT INTO events (at, kind, property_id, new_value, initiated_by)
             VALUES ('2026-12-07T21:00:00+00:00', 'property_changed', 'on', 'true', 'device');",
        )
        .await;

        let result = repository.list_before(None, 10).await;

        assert!(
            matches!(result, Err(EventLogRepositoryError::Sqlite(rusqlite::Error::InvalidColumnType(3, ..)))),
            "unexpected result: {result:?}"
        );
    }
}
