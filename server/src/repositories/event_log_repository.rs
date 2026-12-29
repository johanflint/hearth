use crate::database::{Database, DatabaseError};
use crate::domain::property::PropertyValue;
use crate::domain::{DispatchId, FailureReason};
use crate::event_log::StoredValue;
use chrono::{DateTime, Utc};
use rusqlite::types::{Type, Value};
use rusqlite::{Row, params_from_iter};
use std::error::Error;
use std::str::FromStr;
use thiserror::Error;

const COLUMNS: &str = "events.id, events.at, kind, device_id, property_id, old_value, new_value, initiated_by, \
                       dispatch_id, integration, reason, flow_id, triggered_by, node_id, detail, user_id";
// The user is NULL when Hearth dispatched on its own, or when the dispatch was pruned or never written
const FROM: &str = "events LEFT JOIN dispatches ON dispatches.id = events.dispatch_id";

/// Reads the event log that `event_log` writes. The id is the cursor: it only grows, unlike `at` which isn't unique.
#[derive(Debug)]
pub struct EventLogRepository {
    database: Database,
}

impl EventLogRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }

    /// Returns at most `limit` events matching the filter before the given id, or the latest when there is none,
    /// newest first
    pub async fn list_before(
        &self,
        before: Option<i64>,
        limit: u32,
        filter: &EventFilter,
    ) -> Result<Vec<StoredEvent>, EventLogRepositoryError> {
        let before = before.unwrap_or(i64::MAX);
        let (conditions, mut values) = conditions("events.id < ?", before, filter);
        values.push(limit.into());
        self.database
            .call(move |conn| {
                let mut statement = conn.prepare(&format!(
                    "SELECT {COLUMNS} FROM {FROM} WHERE {conditions} ORDER BY events.id DESC LIMIT ?"
                ))?;
                let rows = statement.query_map(params_from_iter(values), row_to_stored_event)?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .await
    }

    /// Returns at most `limit` events matching the filter after the given id, oldest first. Starts at the oldest event
    /// when the id was pruned.
    pub async fn list_after(
        &self,
        after: i64,
        limit: u32,
        filter: &EventFilter,
    ) -> Result<Vec<StoredEvent>, EventLogRepositoryError> {
        let (conditions, mut values) = conditions("events.id > ?", after, filter);
        values.push(limit.into());
        self.database
            .call(move |conn| {
                let mut statement = conn
                    .prepare(&format!("SELECT {COLUMNS} FROM {FROM} WHERE {conditions} ORDER BY events.id LIMIT ?"))?;
                let rows = statement.query_map(params_from_iter(values), row_to_stored_event)?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .await
    }
}

// Only adds filters that are set, so SQLite can use their index. Use bare `?` placeholders only: the values
// bind by position, so append any later ones, like the limit, in the same order.
fn conditions(cursor: &'static str, cursor_id: i64, filter: &EventFilter) -> (String, Vec<Value>) {
    let mut conditions = vec![cursor];
    let mut values = vec![Value::Integer(cursor_id)];
    if let Some(device_id) = &filter.device_id {
        conditions.push("device_id = ?");
        values.push(Value::Text(device_id.clone()));
    }
    if let Some(flow_id) = &filter.flow_id {
        conditions.push("flow_id = ?");
        values.push(Value::Text(flow_id.clone()));
    }
    if let Some(kind) = filter.kind {
        conditions.push("kind = ?");
        values.push(Value::Text(kind.as_str().to_string()));
    }
    (conditions.join(" AND "), values)
}

// Maps the text that `event_log::write` stores back to the types; its round-trip tests keep both sides in sync
fn row_to_stored_event(row: &Row) -> rusqlite::Result<StoredEvent> {
    let at: String = row.get("at")?;
    let at = DateTime::parse_from_rfc3339(&at).map_err(|err| conversion_failure(row, "at", err))?.to_utc();

    let kind: String = row.get("kind")?;
    let kind = match kind.parse().map_err(|err| conversion_failure(row, "kind", err))? {
        EventKind::PropertyChanged => StoredEventKind::PropertyChanged {
            device_id: row.get("device_id")?,
            property_id: row.get("property_id")?,
            old_value: property_value(row, "old_value")?,
            new_value: property_value(row, "new_value")?,
            initiated_by: initiated_by(row)?,
        },
        EventKind::CommandFailed => StoredEventKind::CommandFailed {
            device_id: row.get("device_id")?,
            dispatch_id: dispatch_id(row)?,
            user_id: row.get("user_id")?,
            integration: row.get("integration")?,
            reason: reason(row)?,
            detail: row.get("detail")?,
        },
        EventKind::FlowFailed => StoredEventKind::FlowFailed {
            flow_id: row.get("flow_id")?,
            trigger: trigger(row)?,
            detail: row.get("detail")?,
        },
    };

    Ok(StoredEvent { id: row.get("id")?, at, kind })
}

fn property_value(row: &Row, column: &str) -> rusqlite::Result<Option<PropertyValue>> {
    let Some(json) = row.get::<_, Option<String>>(column)? else { return Ok(None) };
    let value: StoredValue = serde_json::from_str(&json).map_err(|err| conversion_failure(row, column, err))?;
    Ok(Some(value.into()))
}

fn initiated_by(row: &Row) -> rusqlite::Result<StoredInitiatedBy> {
    let initiated_by: String = row.get("initiated_by")?;
    match initiated_by.as_str() {
        "hearth" => Ok(StoredInitiatedBy::Hearth { dispatch_id: dispatch_id(row)?, user_id: row.get("user_id")? }),
        "external" => Ok(StoredInitiatedBy::External),
        "device" => Ok(StoredInitiatedBy::Device),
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
pub struct UnknownValue(String);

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
        old_value: Option<PropertyValue>,
        new_value: Option<PropertyValue>,
        initiated_by: StoredInitiatedBy,
    },
    CommandFailed {
        device_id: String,
        dispatch_id: DispatchId,
        user_id: Option<String>,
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

/// Who made the change. Unlike `InitiatedBy`, a dispatch carries the user who sent it.
#[derive(Debug, PartialEq)]
pub enum StoredInitiatedBy {
    Hearth { dispatch_id: DispatchId, user_id: Option<String> },
    External,
    Device,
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

#[derive(Debug, Default)]
pub struct EventFilter {
    pub device_id: Option<String>,
    pub flow_id: Option<String>,
    pub kind: Option<EventKind>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EventKind {
    PropertyChanged,
    CommandFailed,
    FlowFailed,
}

impl EventKind {
    fn as_str(&self) -> &'static str {
        match self {
            EventKind::PropertyChanged => "property_changed",
            EventKind::CommandFailed => "command_failed",
            EventKind::FlowFailed => "flow_failed",
        }
    }
}

impl FromStr for EventKind {
    type Err = UnknownValue;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "property_changed" => Ok(EventKind::PropertyChanged),
            "command_failed" => Ok(EventKind::CommandFailed),
            "flow_failed" => Ok(EventKind::FlowFailed),
            _ => Err(UnknownValue(s.to_string())),
        }
    }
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
            "INSERT INTO events (id, at, kind, device_id, property_id, initiated_by) VALUES
                (1, '2026-12-07T21:00:01+00:00', 'property_changed', 'lamp', 'on', 'device'),
                (2, '2026-12-07T21:00:02+00:00', 'property_changed', 'lamp', 'on', 'device'),
                (3, '2026-12-07T21:00:03+00:00', 'property_changed', 'lamp', 'on', 'device'),
                (4, '2026-12-07T21:00:04+00:00', 'property_changed', 'lamp', 'on', 'device'),
                (5, '2026-12-07T21:00:05+00:00', 'property_changed', 'lamp', 'on', 'device');",
        )
        .await;
    }

    // Writes an event of every kind, with flow failure 4 triggered by a change of the lamp
    async fn insert_events_of_every_kind(repository: &EventLogRepository) {
        execute(
            repository,
            "INSERT INTO events (id, at, kind, device_id, property_id, initiated_by)
             VALUES (1, '2026-12-07T21:00:01+00:00', 'property_changed', 'lamp', 'on', 'device');
             INSERT INTO events (id, at, kind, device_id, initiated_by, dispatch_id, integration, reason, detail)
             VALUES (2, '2026-12-07T21:00:02+00:00', 'command_failed', 'lamp', 'hearth',
                     '01939e6a-0000-7000-8000-000000000000', 'hue', 'timeout', 'no answer');
             INSERT INTO events (id, at, kind, device_id, property_id, initiated_by)
             VALUES (3, '2026-12-07T21:00:03+00:00', 'property_changed', 'sensor', 'motion', 'device');
             INSERT INTO events (id, at, kind, device_id, property_id, initiated_by, flow_id, triggered_by, detail)
             VALUES (4, '2026-12-07T21:00:04+00:00', 'flow_failed', 'lamp', 'on', 'hearth', 'night', 'store_change',
                     'broken');
             INSERT INTO events (id, at, kind, initiated_by, flow_id, triggered_by, detail)
             VALUES (5, '2026-12-07T21:00:05+00:00', 'flow_failed', 'hearth', 'morning', 'schedule', 'broken');",
        )
        .await;
    }

    fn ids(events: &[StoredEvent]) -> Vec<i64> {
        events.iter().map(|event| event.id).collect()
    }

    #[tokio::test]
    async fn list_before_returns_empty_for_a_fresh_database() {
        let repository = open_in_memory();

        let events = repository.list_before(None, 10, &EventFilter::default()).await.expect("list succeeded");

        assert!(events.is_empty());
    }

    #[tokio::test]
    async fn list_before_without_an_id_returns_the_latest_events_newest_first() {
        let repository = open_in_memory();
        insert_five_events(&repository).await;

        let events = repository.list_before(None, 2, &EventFilter::default()).await.expect("list succeeded");

        assert_eq!(ids(&events), vec![5, 4]);
    }

    #[tokio::test]
    async fn list_before_returns_the_events_before_the_id_newest_first() {
        let repository = open_in_memory();
        insert_five_events(&repository).await;

        let events = repository.list_before(Some(4), 2, &EventFilter::default()).await.expect("list succeeded");

        assert_eq!(ids(&events), vec![3, 2]);
    }

    #[tokio::test]
    async fn list_before_returns_empty_before_the_oldest_event() {
        let repository = open_in_memory();
        insert_five_events(&repository).await;

        let events = repository.list_before(Some(1), 2, &EventFilter::default()).await.expect("list succeeded");

        assert!(events.is_empty());
    }

    #[tokio::test]
    async fn list_after_returns_the_events_after_the_id_oldest_first() {
        let repository = open_in_memory();
        insert_five_events(&repository).await;

        let events = repository.list_after(2, 2, &EventFilter::default()).await.expect("list succeeded");

        assert_eq!(ids(&events), vec![3, 4]);
    }

    #[tokio::test]
    async fn list_after_a_pruned_id_starts_at_the_oldest_event() {
        let repository = open_in_memory();
        insert_five_events(&repository).await;
        execute(&repository, "DELETE FROM events WHERE id <= 3;").await;

        let events = repository.list_after(1, 10, &EventFilter::default()).await.expect("list succeeded");

        assert_eq!(ids(&events), vec![4, 5]);
    }

    #[tokio::test]
    async fn list_after_the_latest_id_returns_empty() {
        let repository = open_in_memory();
        insert_five_events(&repository).await;

        let events = repository.list_after(5, 10, &EventFilter::default()).await.expect("list succeeded");

        assert!(events.is_empty());
    }

    #[rstest]
    #[case::device(EventFilter { device_id: Some("lamp".to_string()), ..EventFilter::default() }, vec![4, 2, 1])]
    #[case::unknown_device(EventFilter { device_id: Some("door".to_string()), ..EventFilter::default() }, vec![])]
    #[case::flow(EventFilter { flow_id: Some("night".to_string()), ..EventFilter::default() }, vec![4])]
    #[case::property_changed(EventFilter { kind: Some(EventKind::PropertyChanged), ..EventFilter::default() }, vec![3, 1])]
    #[case::command_failed(EventFilter { kind: Some(EventKind::CommandFailed), ..EventFilter::default() }, vec![2])]
    #[case::flow_failed(EventFilter { kind: Some(EventKind::FlowFailed), ..EventFilter::default() }, vec![5, 4])]
    #[case::device_and_kind(
        EventFilter { device_id: Some("lamp".to_string()), kind: Some(EventKind::PropertyChanged), ..EventFilter::default() },
        vec![1]
    )]
    #[tokio::test]
    async fn list_before_returns_the_events_matching_the_filter(
        #[case] filter: EventFilter,
        #[case] expected: Vec<i64>,
    ) {
        let repository = open_in_memory();
        insert_events_of_every_kind(&repository).await;

        let events = repository.list_before(None, 10, &filter).await.expect("list succeeded");

        assert_eq!(ids(&events), expected);
    }

    #[tokio::test]
    async fn list_before_returns_the_events_before_the_id_matching_the_filter() {
        let repository = open_in_memory();
        insert_events_of_every_kind(&repository).await;
        let filter = EventFilter { device_id: Some("lamp".to_string()), ..EventFilter::default() };

        let events = repository.list_before(Some(4), 1, &filter).await.expect("list succeeded");

        assert_eq!(ids(&events), vec![2]);
    }

    #[tokio::test]
    async fn list_after_returns_the_events_after_the_id_matching_the_filter() {
        let repository = open_in_memory();
        insert_events_of_every_kind(&repository).await;
        let filter = EventFilter { kind: Some(EventKind::FlowFailed), ..EventFilter::default() };

        let events = repository.list_after(1, 10, &filter).await.expect("list succeeded");

        assert_eq!(ids(&events), vec![4, 5]);
    }

    #[rstest]
    #[case::property_changed(EventKind::PropertyChanged)]
    #[case::command_failed(EventKind::CommandFailed)]
    #[case::flow_failed(EventKind::FlowFailed)]
    fn event_kind_parses_its_own_text(#[case] kind: EventKind) {
        assert_eq!(kind.as_str().parse::<EventKind>().expect("parse succeeded"), kind);
    }

    #[rstest]
    #[case::invalid_moment(
        "INSERT INTO events (at, kind, device_id, property_id, initiated_by)
         VALUES ('yesterday', 'property_changed', 'lamp', 'on', 'device');",
        1
    )]
    #[case::unknown_kind(
        "INSERT INTO events (at, kind, initiated_by) VALUES ('2026-12-07T21:00:00+00:00', 'unknown', 'device');",
        2
    )]
    #[case::unreadable_old_value(
        "INSERT INTO events (at, kind, device_id, property_id, old_value, initiated_by)
         VALUES ('2026-12-07T21:00:00+00:00', 'property_changed', 'lamp', 'on', 'false', 'device');",
        5
    )]
    #[case::unreadable_new_value(
        "INSERT INTO events (at, kind, device_id, property_id, new_value, initiated_by)
         VALUES ('2026-12-07T21:00:00+00:00', 'property_changed', 'lamp', 'on', 'true', 'device');",
        6
    )]
    #[case::unknown_initiator(
        "INSERT INTO events (at, kind, device_id, property_id, initiated_by)
         VALUES ('2026-12-07T21:00:00+00:00', 'property_changed', 'lamp', 'on', 'nobody');",
        7
    )]
    #[case::invalid_dispatch_id(
        "INSERT INTO events (at, kind, device_id, property_id, initiated_by, dispatch_id)
         VALUES ('2026-12-07T21:00:00+00:00', 'property_changed', 'lamp', 'on', 'hearth', 'dispatch');",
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

        let result = repository.list_before(None, 10, &EventFilter::default()).await;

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
            "INSERT INTO events (at, kind, property_id, initiated_by)
             VALUES ('2026-12-07T21:00:00+00:00', 'property_changed', 'on', 'device');",
        )
        .await;

        let result = repository.list_before(None, 10, &EventFilter::default()).await;

        assert!(
            matches!(result, Err(EventLogRepositoryError::Sqlite(rusqlite::Error::InvalidColumnType(3, ..)))),
            "unexpected result: {result:?}"
        );
    }
}
