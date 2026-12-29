use crate::database::{Database, DatabaseError};
use crate::domain::property::PropertyValue;
use crate::domain::{DispatchId, FailureReason, InitiatedBy};
use crate::event_log::StoredValue;
use crate::flow_engine::FlowTrigger;
use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::sync::{mpsc, watch};
use tokio::task;
use tracing::{info, warn};

const BUFFER_SIZE: usize = 1024;
const PRUNE_INTERVAL: Duration = Duration::from_hours(1);

type DeviceId = String;
type PropertyId = String;
type FlowId = String;
type UserId = String;
pub type Origins = BTreeMap<DeviceId, BTreeMap<PropertyId, Vec<FlowId>>>;

pub enum EventLogMessage {
    Dispatched {
        id: DispatchId,
        at: DateTime<Utc>,
        origins: Origins,
        user_id: Option<UserId>,
    },
    PropertyChanged {
        at: DateTime<Utc>,
        device_id: DeviceId,
        property_id: PropertyId,
        old_value: Option<PropertyValue>,
        new_value: Option<PropertyValue>,
        initiated_by: InitiatedBy,
    },
    CommandFailed {
        at: DateTime<Utc>,
        dispatch_id: DispatchId,
        integration: &'static str,
        device_id: DeviceId,
        reason: FailureReason,
        detail: String,
    },
    FlowFailed {
        at: DateTime<Utc>,
        flow_id: FlowId,
        trigger: FlowTrigger,
        detail: String,
    },
}

pub type EventLogSender = mpsc::Sender<EventLogMessage>;

/// Starts writing the messages it receives to the event log. Returns the sender to send them with, and the id of the
/// latest event, which changes after every written event
pub async fn spawn(
    database: Database,
    retention: TimeDelta,
) -> Result<(EventLogSender, watch::Receiver<i64>), DatabaseError> {
    let latest_id = database.call(latest_event_id).await?;
    let (latest_event_id_tx, latest_event_id_rx) = watch::channel(latest_id);

    let (tx, rx) = mpsc::channel(BUFFER_SIZE);
    task::spawn(receive(database, rx, latest_event_id_tx, retention));
    Ok((tx, latest_event_id_rx))
}

/// Never blocks the caller: the event log is best effort, so a message is dropped when the channel is full
pub fn send(tx: &EventLogSender, message: EventLogMessage) {
    if let Err(e) = tx.try_send(message) {
        warn!("⚠️ Event log is full or closed, dropping event: {e}");
    }
}

async fn receive(
    database: Database,
    mut rx: mpsc::Receiver<EventLogMessage>,
    latest_event_id_tx: watch::Sender<i64>,
    retention: TimeDelta,
) {
    let mut last_pruned: Option<Instant> = None;
    while let Some(message) = rx.recv().await {
        if last_pruned.is_none_or(|at| at.elapsed() > PRUNE_INTERVAL) {
            let before = Utc::now() - retention;
            match database.call(move |conn| prune(conn, before)).await {
                Ok(0) => {}
                Ok(deleted) => info!("🧹 Pruned {deleted} rows before {before} from the event log"),
                Err(e) => warn!("⚠️ Unable to prune the event log: {e}"),
            }
            last_pruned = Some(Instant::now());
        }

        match database.call(move |conn| write(conn, message)).await {
            Ok(Some(id)) => {
                latest_event_id_tx.send_replace(id);
            }
            Ok(None) => {}
            Err(e) => warn!("⚠️ Unable to write to the event log: {e}"),
        }
    }
}

fn write(conn: &mut Connection, message: EventLogMessage) -> Result<Option<i64>, EventLogError> {
    match message {
        EventLogMessage::Dispatched { id, at, origins, user_id } => {
            conn.execute(
                "INSERT INTO dispatches (id, at, origins, user_id) VALUES (?1, ?2, ?3, ?4)",
                params![id.to_string(), at.to_rfc3339(), serde_json::to_string(&origins)?, user_id],
            )
            .map_err(DatabaseError::from)?;
            Ok(None)
        }
        EventLogMessage::PropertyChanged { at, device_id, property_id, old_value, new_value, initiated_by } => {
            let (initiated_by, dispatch_id) = match initiated_by {
                InitiatedBy::Hearth(dispatch_id) => ("hearth", Some(dispatch_id.to_string())),
                InitiatedBy::External => ("external", None),
                InitiatedBy::Device => ("device", None),
            };
            let old_value = old_value.map(|value| serde_json::to_string(&StoredValue::from(value))).transpose()?;
            let new_value = new_value.map(|value| serde_json::to_string(&StoredValue::from(value))).transpose()?;
            conn.execute(
                "INSERT INTO events (at, kind, device_id, property_id, old_value, new_value, initiated_by, dispatch_id)
                 VALUES (?1, 'property_changed', ?2, ?3, ?4, ?5, ?6, ?7)",
                params![at.to_rfc3339(), device_id, property_id, old_value, new_value, initiated_by, dispatch_id],
            )
            .map_err(DatabaseError::from)?;
            Ok(Some(conn.last_insert_rowid()))
        }
        EventLogMessage::CommandFailed { at, dispatch_id, integration, device_id, reason, detail } => {
            let reason = match reason {
                FailureReason::Timeout => "timeout",
                FailureReason::Unreachable => "unreachable",
                FailureReason::RateLimited => "rate_limited",
                FailureReason::Rejected => "rejected",
            };
            conn.execute(
                "INSERT INTO events (at, kind, device_id, initiated_by, dispatch_id, integration, reason, detail)
                 VALUES (?1, 'command_failed', ?2, 'hearth', ?3, ?4, ?5, ?6)",
                params![at.to_rfc3339(), device_id, dispatch_id.to_string(), integration, reason, detail],
            )
            .map_err(DatabaseError::from)?;
            Ok(Some(conn.last_insert_rowid()))
        }
        EventLogMessage::FlowFailed { at, flow_id, trigger, detail } => {
            let (triggered_by, change, node_id) = match trigger {
                FlowTrigger::Schedule => ("schedule", None, None),
                FlowTrigger::StoreChange(change) => ("store_change", change, None),
                FlowTrigger::Wake { node_id } => ("wake", None, Some(node_id)),
            };
            let (device_id, property_id) = change.map(|change| (change.device_id, change.property_id)).unzip();
            conn.execute(
                "INSERT INTO events (at, kind, device_id, property_id, initiated_by, flow_id, triggered_by, node_id, detail)
                 VALUES (?1, 'flow_failed', ?2, ?3, 'hearth', ?4, ?5, ?6, ?7)",
                params![at.to_rfc3339(), device_id, property_id, flow_id, triggered_by, node_id, detail],
            )
            .map_err(DatabaseError::from)?;
            Ok(Some(conn.last_insert_rowid()))
        }
    }
}

fn latest_event_id(conn: &mut Connection) -> Result<i64, DatabaseError> {
    Ok(conn.query_row("SELECT COALESCE(MAX(id), 0) FROM events", [], |row| row.get(0))?)
}

/// Deletes the events and dispatches before the given moment and returns how many rows it deleted
fn prune(conn: &mut Connection, before: DateTime<Utc>) -> Result<usize, EventLogError> {
    // `at` is always written by `to_rfc3339` in UTC, so comparing the text compares the moments
    let before = before.to_rfc3339();
    let events = conn.execute("DELETE FROM events WHERE at < ?1", params![before]).map_err(DatabaseError::from)?;
    let dispatches =
        conn.execute("DELETE FROM dispatches WHERE at < ?1", params![before]).map_err(DatabaseError::from)?;

    Ok(events + dispatches)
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
        origins TEXT NOT NULL,           -- JSON: device → property → flow ids
        user_id TEXT                     -- NULL when Hearth dispatched on its own
    );
    CREATE TABLE events (
        id INTEGER PRIMARY KEY AUTOINCREMENT,  -- never reused, so ids stay valid as cursors after pruning
        at TEXT NOT NULL,
        kind TEXT NOT NULL,              -- property_changed, command_failed, flow_failed
        device_id TEXT,
        property_id TEXT,
        old_value TEXT, new_value TEXT,  -- JSON: StoredValue
        initiated_by TEXT NOT NULL,      -- hearth, external, device
        dispatch_id TEXT,                -- no FK: the dispatch may have been dropped
        integration TEXT,                -- the integration that failed the command
        reason TEXT,                     -- failure reason
        flow_id TEXT,                    -- the flow that failed
        triggered_by TEXT,               -- schedule, store_change, wake: what made the failed flow run
        node_id TEXT,                    -- the node a woken flow continued at
        detail TEXT                      -- untranslated detail of why a command or flow failed, for debugging purposes
    );
    CREATE INDEX events_at ON events(at);
    CREATE INDEX events_dispatch_id ON events(dispatch_id);
    CREATE INDEX events_device_id ON events(device_id);
    CREATE INDEX events_flow_id ON events(flow_id);
    CREATE INDEX events_kind ON events(kind);
    CREATE INDEX dispatches_at ON dispatches(at);",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Number;
    use crate::domain::property::CartesianCoordinate;
    use crate::repositories::{
        ChangedProperty, EventFilter, EventLogRepository, StoredEvent, StoredEventKind, StoredInitiatedBy,
        StoredTrigger,
    };
    use crate::store::PropertyChange;
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use std::path::Path;

    type EventRow = (String, String, String, String, Option<String>, Option<String>, String, Option<String>);

    fn property_changed(initiated_by: InitiatedBy) -> EventLogMessage {
        EventLogMessage::PropertyChanged {
            at: DateTime::parse_from_rfc3339("2026-01-02T03:04:05Z").unwrap().to_utc(),
            device_id: "device_id".to_string(),
            property_id: "on".to_string(),
            old_value: Some(PropertyValue::Boolean(false)),
            new_value: Some(PropertyValue::Boolean(true)),
            initiated_by,
        }
    }

    async fn write_and_read_event(message: EventLogMessage) -> EventRow {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        database
            .call(move |conn| {
                write(conn, message)?;
                conn.query_row(
                    "SELECT at, kind, device_id, property_id, old_value, new_value, initiated_by, dispatch_id FROM events",
                    [],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get(5)?,
                            row.get(6)?,
                            row.get(7)?,
                        ))
                    },
                )
                .map_err(|e| EventLogError::Database(e.into()))
            })
            .await
            .unwrap()
    }

    #[rstest]
    #[case::by_hearth(None)]
    #[case::by_a_user(Some("johan-id".to_string()))]
    #[tokio::test]
    async fn write_inserts_a_dispatch(#[case] user_id: Option<String>) {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        let id = DispatchId::new();
        let at = DateTime::parse_from_rfc3339("2026-01-02T03:04:05Z").unwrap().to_utc();
        let origins = Origins::from([(
            "device_id".to_string(),
            BTreeMap::from([("on".to_string(), vec!["flow".to_string(), "other_flow".to_string()])]),
        )]);
        let expected_user_id = user_id.clone();

        let row = database
            .call(move |conn| {
                write(conn, EventLogMessage::Dispatched { id, at, origins, user_id })?;
                conn.query_row("SELECT id, at, origins, user_id FROM dispatches", [], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                    ))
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
                r#"{"device_id":{"on":["flow","other_flow"]}}"#.to_string(),
                expected_user_id
            )
        );
    }

    #[tokio::test]
    async fn write_fails_for_a_duplicate_dispatch() {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        let id = DispatchId::new();

        let result = database
            .call(move |conn| {
                write(conn, dispatched(id, Utc::now()))?;
                write(conn, dispatched(id, Utc::now()))
            })
            .await;

        assert!(matches!(result, Err(EventLogError::Database(_))));
    }

    #[tokio::test]
    async fn write_inserts_a_property_change_with_its_dispatch() {
        let dispatch_id = DispatchId::new();

        let row = write_and_read_event(property_changed(InitiatedBy::Hearth(dispatch_id))).await;

        assert_eq!(
            row,
            (
                "2026-01-02T03:04:05+00:00".to_string(),
                "property_changed".to_string(),
                "device_id".to_string(),
                "on".to_string(),
                Some(r#"{"kind":"boolean","value":false}"#.to_string()),
                Some(r#"{"kind":"boolean","value":true}"#.to_string()),
                "hearth".to_string(),
                Some(dispatch_id.to_string()),
            )
        );
    }

    #[rstest]
    #[case::external(InitiatedBy::External, "external")]
    #[case::device(InitiatedBy::Device, "device")]
    #[tokio::test]
    async fn write_inserts_a_property_change_without_a_dispatch(
        #[case] initiated_by: InitiatedBy,
        #[case] expected: &str,
    ) {
        let (.., initiated_by, dispatch_id) = write_and_read_event(property_changed(initiated_by)).await;

        assert_eq!((initiated_by.as_str(), dispatch_id), (expected, None));
    }

    #[rstest]
    #[case::timeout(FailureReason::Timeout, "timeout")]
    #[case::unreachable(FailureReason::Unreachable, "unreachable")]
    #[case::rate_limited(FailureReason::RateLimited, "rate_limited")]
    #[case::rejected(FailureReason::Rejected, "rejected")]
    #[tokio::test]
    async fn write_inserts_a_failed_command_with_its_dispatch(#[case] reason: FailureReason, #[case] expected: &str) {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        let dispatch_id = DispatchId::new();
        let message = EventLogMessage::CommandFailed {
            at: at("2026-01-02T03:04:05Z"),
            dispatch_id,
            integration: "hue",
            device_id: "device_id".to_string(),
            reason,
            detail: "500 Internal Server Error".to_string(),
        };

        let row: (String, String, String, String, String, String, String, String) = database
            .call(move |conn| {
                write(conn, message)?;
                conn.query_row(
                    "SELECT at, kind, device_id, initiated_by, dispatch_id, integration, reason, detail FROM events",
                    [],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get(5)?,
                            row.get(6)?,
                            row.get(7)?,
                        ))
                    },
                )
                .map_err(|e| EventLogError::Database(e.into()))
            })
            .await
            .unwrap();

        assert_eq!(
            row,
            (
                "2026-01-02T03:04:05+00:00".to_string(),
                "command_failed".to_string(),
                "device_id".to_string(),
                "hearth".to_string(),
                dispatch_id.to_string(),
                "hue".to_string(),
                expected.to_string(),
                "500 Internal Server Error".to_string(),
            )
        );
    }

    type FlowFailedRow =
        (String, String, Option<String>, Option<String>, String, String, String, Option<String>, String);

    #[rstest]
    #[case::schedule(FlowTrigger::Schedule, "schedule", None, None)]
    #[case::store_change_without_a_property(FlowTrigger::StoreChange(None), "store_change", None, None)]
    #[case::store_change(
        FlowTrigger::StoreChange(Some(PropertyChange {
            device_id: "device_id".to_string(),
            property_id: "property_id".to_string(),
            initiated_by: InitiatedBy::Device,
        })),
        "store_change",
        Some(("device_id", "property_id")),
        None
    )]
    #[case::wake(FlowTrigger::Wake { node_id: "sleep".to_string() }, "wake", None, Some("sleep"))]
    #[tokio::test]
    async fn write_inserts_a_failed_flow_with_its_trigger(
        #[case] trigger: FlowTrigger,
        #[case] triggered_by: &str,
        #[case] change: Option<(&str, &str)>,
        #[case] node_id: Option<&str>,
    ) {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        let message = EventLogMessage::FlowFailed {
            at: at("2026-01-02T03:04:05Z"),
            flow_id: "flow_id".to_string(),
            trigger,
            detail: "flow failed".to_string(),
        };

        let row: FlowFailedRow = database
            .call(move |conn| {
                write(conn, message)?;
                conn.query_row(
                    "SELECT at, kind, device_id, property_id, initiated_by, flow_id, triggered_by, node_id, detail
                     FROM events",
                    [],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get(5)?,
                            row.get(6)?,
                            row.get(7)?,
                            row.get(8)?,
                        ))
                    },
                )
                .map_err(|e| EventLogError::Database(e.into()))
            })
            .await
            .unwrap();

        let (device_id, property_id) =
            change.map(|(device_id, property_id)| (device_id.to_string(), property_id.to_string())).unzip();
        assert_eq!(
            row,
            (
                "2026-01-02T03:04:05+00:00".to_string(),
                "flow_failed".to_string(),
                device_id,
                property_id,
                "hearth".to_string(),
                "flow_id".to_string(),
                triggered_by.to_string(),
                node_id.map(str::to_string),
                "flow failed".to_string(),
            )
        );
    }

    fn dispatch_id() -> DispatchId {
        "01939e6a-0000-7000-8000-000000000000".parse().unwrap()
    }

    fn command_failed(reason: FailureReason) -> EventLogMessage {
        EventLogMessage::CommandFailed {
            at: at("2026-01-02T03:04:05Z"),
            dispatch_id: dispatch_id(),
            integration: "hue",
            device_id: "device_id".to_string(),
            reason,
            detail: "detail".to_string(),
        }
    }

    fn flow_failed(trigger: FlowTrigger) -> EventLogMessage {
        EventLogMessage::FlowFailed {
            at: at("2026-01-02T03:04:05Z"),
            flow_id: "flow_id".to_string(),
            trigger,
            detail: "detail".to_string(),
        }
    }

    fn stored_property_change(initiated_by: StoredInitiatedBy) -> StoredEventKind {
        StoredEventKind::PropertyChanged {
            device_id: "device_id".to_string(),
            property_id: "on".to_string(),
            old_value: Some(PropertyValue::Boolean(false)),
            new_value: Some(PropertyValue::Boolean(true)),
            initiated_by,
        }
    }

    fn stored_command_failure(reason: FailureReason) -> StoredEventKind {
        StoredEventKind::CommandFailed {
            device_id: "device_id".to_string(),
            dispatch_id: dispatch_id(),
            user_id: None,
            integration: "hue".to_string(),
            reason,
            detail: "detail".to_string(),
        }
    }

    fn stored_flow_failure(trigger: StoredTrigger) -> StoredEventKind {
        StoredEventKind::FlowFailed { flow_id: "flow_id".to_string(), trigger, detail: "detail".to_string() }
    }

    #[rstest]
    #[case::property_changed_by_hearth_without_its_dispatch(
        property_changed(InitiatedBy::Hearth(dispatch_id())),
        stored_property_change(StoredInitiatedBy::Hearth { dispatch_id: dispatch_id(), user_id: None })
    )]
    #[case::property_changed_externally(
        property_changed(InitiatedBy::External),
        stored_property_change(StoredInitiatedBy::External)
    )]
    #[case::property_changed_by_the_device(
        property_changed(InitiatedBy::Device),
        stored_property_change(StoredInitiatedBy::Device)
    )]
    #[case::command_timed_out(command_failed(FailureReason::Timeout), stored_command_failure(FailureReason::Timeout))]
    #[case::command_unreachable(
        command_failed(FailureReason::Unreachable),
        stored_command_failure(FailureReason::Unreachable)
    )]
    #[case::command_rate_limited(
        command_failed(FailureReason::RateLimited),
        stored_command_failure(FailureReason::RateLimited)
    )]
    #[case::command_rejected(command_failed(FailureReason::Rejected), stored_command_failure(FailureReason::Rejected))]
    #[case::flow_failed_on_its_schedule(
        flow_failed(FlowTrigger::Schedule),
        stored_flow_failure(StoredTrigger::Schedule)
    )]
    #[case::flow_failed_on_a_property_change(
        flow_failed(FlowTrigger::StoreChange(Some(PropertyChange {
            device_id: "device_id".to_string(),
            property_id: "on".to_string(),
            initiated_by: InitiatedBy::Device,
        }))),
        stored_flow_failure(StoredTrigger::StoreChange(Some(ChangedProperty {
            device_id: "device_id".to_string(),
            property_id: "on".to_string(),
        })))
    )]
    #[case::flow_failed_on_a_store_change_without_a_property(
        flow_failed(FlowTrigger::StoreChange(None)),
        stored_flow_failure(StoredTrigger::StoreChange(None))
    )]
    #[case::flow_failed_after_waking(
        flow_failed(FlowTrigger::Wake { node_id: "sleep".to_string() }),
        stored_flow_failure(StoredTrigger::Wake { node_id: "sleep".to_string() })
    )]
    #[tokio::test]
    async fn write_stores_what_the_repository_reads_back(
        #[case] message: EventLogMessage,
        #[case] expected: StoredEventKind,
    ) {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        database.call(move |conn| write(conn, message)).await.unwrap();

        let events = EventLogRepository::new(database).list_after(0, 10, &EventFilter::default()).await.unwrap();

        assert_eq!(events, vec![StoredEvent { id: 1, at: at("2026-01-02T03:04:05Z"), kind: expected }]);
    }

    #[rstest]
    #[case::by_hearth(None)]
    #[case::by_a_user(Some("johan-id".to_string()))]
    #[tokio::test]
    async fn write_stores_the_user_of_the_dispatch_that_the_repository_reads_back(#[case] user_id: Option<String>) {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        let dispatch = EventLogMessage::Dispatched {
            id: dispatch_id(),
            at: at("2026-01-02T03:04:05Z"),
            origins: Origins::new(),
            user_id: user_id.clone(),
        };
        database
            .call(move |conn| {
                write(conn, dispatch)?;
                write(conn, property_changed(InitiatedBy::Hearth(dispatch_id())))?;
                write(conn, command_failed(FailureReason::Timeout))
            })
            .await
            .unwrap();

        let events = EventLogRepository::new(database).list_after(0, 10, &EventFilter::default()).await.unwrap();

        let initiated_by = StoredInitiatedBy::Hearth { dispatch_id: dispatch_id(), user_id: user_id.clone() };
        let command_failure = StoredEventKind::CommandFailed {
            device_id: "device_id".to_string(),
            dispatch_id: dispatch_id(),
            user_id,
            integration: "hue".to_string(),
            reason: FailureReason::Timeout,
            detail: "detail".to_string(),
        };
        assert_eq!(
            events,
            vec![
                StoredEvent { id: 1, at: at("2026-01-02T03:04:05Z"), kind: stored_property_change(initiated_by) },
                StoredEvent { id: 2, at: at("2026-01-02T03:04:05Z"), kind: command_failure },
            ]
        );
    }

    #[rstest]
    #[case::no_value(None)]
    #[case::boolean(Some(PropertyValue::Boolean(true)))]
    #[case::color(Some(PropertyValue::Color(CartesianCoordinate::new(0.3, 0.4))))]
    #[case::datetime(Some(PropertyValue::DateTime(at("2026-01-02T03:04:05Z"))))]
    #[case::enumeration(Some(PropertyValue::Enum("pressed".to_string())))]
    #[case::whole_number(Some(PropertyValue::Number(Number::PositiveInt(17))))]
    #[case::negative_number(Some(PropertyValue::Number(Number::NegativeInt(-17))))]
    #[case::fractional_number(Some(PropertyValue::Number(Number::Float(17.5))))]
    #[tokio::test]
    async fn write_stores_every_kind_of_value_the_repository_reads_back(#[case] value: Option<PropertyValue>) {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        let message = EventLogMessage::PropertyChanged {
            at: at("2026-01-02T03:04:05Z"),
            device_id: "device_id".to_string(),
            property_id: "property_id".to_string(),
            old_value: value.clone(),
            new_value: value.clone(),
            initiated_by: InitiatedBy::Device,
        };
        database.call(move |conn| write(conn, message)).await.unwrap();

        let events = EventLogRepository::new(database).list_after(0, 10, &EventFilter::default()).await.unwrap();

        let expected = StoredEventKind::PropertyChanged {
            device_id: "device_id".to_string(),
            property_id: "property_id".to_string(),
            old_value: value.clone(),
            new_value: value,
            initiated_by: StoredInitiatedBy::Device,
        };
        assert_eq!(events, vec![StoredEvent { id: 1, at: at("2026-01-02T03:04:05Z"), kind: expected }]);
    }

    fn at(rfc3339: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(rfc3339).unwrap().to_utc()
    }

    fn select_at(conn: &Connection, table: &str) -> Result<Vec<String>, EventLogError> {
        let mut statement =
            conn.prepare(&format!("SELECT at FROM {table} ORDER BY id")).map_err(DatabaseError::from)?;
        let rows = statement.query_map([], |row| row.get(0)).map_err(DatabaseError::from)?;
        Ok(rows.collect::<Result<_, _>>().map_err(DatabaseError::from)?)
    }

    #[tokio::test]
    async fn prune_deletes_the_rows_before_the_cutoff() {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        let ats = [at("2026-01-02T03:04:04.500Z"), at("2026-01-02T03:04:05Z"), at("2026-01-02T03:04:05.250Z")];

        let (deleted, dispatches, events) = database
            .call(move |conn| {
                for at in ats {
                    write(
                        conn,
                        EventLogMessage::Dispatched {
                            id: DispatchId::new(),
                            at,
                            origins: Origins::new(),
                            user_id: None,
                        },
                    )?;
                    write(
                        conn,
                        EventLogMessage::PropertyChanged {
                            at,
                            device_id: "device_id".to_string(),
                            property_id: "on".to_string(),
                            old_value: None,
                            new_value: Some(PropertyValue::Boolean(true)),
                            initiated_by: InitiatedBy::Device,
                        },
                    )?;
                }
                let deleted = prune(conn, ats[1])?;
                Ok::<_, EventLogError>((deleted, select_at(conn, "dispatches")?, select_at(conn, "events")?))
            })
            .await
            .unwrap();

        let kept = vec!["2026-01-02T03:04:05+00:00".to_string(), "2026-01-02T03:04:05.250+00:00".to_string()];
        assert_eq!((deleted, dispatches, events), (2, kept.clone(), kept));
    }

    #[tokio::test]
    async fn write_does_not_reuse_the_ids_of_pruned_events() {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();

        let id = database
            .call(|conn| {
                write(conn, property_changed(InitiatedBy::Device))?;
                write(conn, property_changed(InitiatedBy::Device))?;
                prune(conn, at("2026-01-03T00:00:00Z"))?;
                write(conn, property_changed(InitiatedBy::Device))?;
                conn.query_row("SELECT id FROM events", [], |row| row.get::<_, i64>(0))
                    .map_err(|e| EventLogError::Database(e.into()))
            })
            .await
            .unwrap();

        assert_eq!(id, 3);
    }

    fn dispatched(id: DispatchId, at: DateTime<Utc>) -> EventLogMessage {
        EventLogMessage::Dispatched { id, at, origins: Origins::new(), user_id: None }
    }

    fn select_dispatch_ids(conn: &mut Connection) -> Result<Vec<String>, EventLogError> {
        let mut statement = conn.prepare("SELECT id FROM dispatches ORDER BY rowid").map_err(DatabaseError::from)?;
        let rows = statement.query_map([], |row| row.get(0)).map_err(DatabaseError::from)?;
        Ok(rows.collect::<Result<_, _>>().map_err(DatabaseError::from)?)
    }

    #[tokio::test]
    async fn receive_prunes_before_the_first_write() {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        let (expired, recent) = (DispatchId::new(), DispatchId::new());
        database.call(move |conn| write(conn, dispatched(expired, Utc::now() - TimeDelta::days(2)))).await.unwrap();
        let (tx, rx) = mpsc::channel(BUFFER_SIZE);
        send(&tx, dispatched(recent, Utc::now()));
        drop(tx);

        receive(database.clone(), rx, watch::channel(0).0, TimeDelta::days(1)).await;

        let ids = database.call(select_dispatch_ids).await.unwrap();
        assert_eq!(ids, vec![recent.to_string()]);
    }

    #[tokio::test]
    async fn receive_keeps_writing_after_a_failed_write() {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        let (first, second) = (DispatchId::new(), DispatchId::new());
        let (tx, rx) = mpsc::channel(BUFFER_SIZE);
        send(&tx, dispatched(first, Utc::now()));
        send(&tx, dispatched(first, Utc::now())); // A duplicate id, so this write fails
        send(&tx, dispatched(second, Utc::now()));
        drop(tx);

        receive(database.clone(), rx, watch::channel(0).0, TimeDelta::days(1)).await;

        let ids = database.call(select_dispatch_ids).await.unwrap();
        assert_eq!(ids, vec![first.to_string(), second.to_string()]);
    }

    #[tokio::test]
    async fn receive_publishes_the_id_of_the_latest_event() {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        let (latest_event_id_tx, latest_event_id_rx) = watch::channel(0);
        let (tx, rx) = mpsc::channel(BUFFER_SIZE);
        send(&tx, property_changed(InitiatedBy::Device));
        send(&tx, property_changed(InitiatedBy::Device));
        send(&tx, dispatched(DispatchId::new(), Utc::now())); // A dispatch is not an event, so the id stays 2
        drop(tx);

        receive(database, rx, latest_event_id_tx, TimeDelta::days(1)).await;

        assert_eq!(*latest_event_id_rx.borrow(), 2);
    }

    #[rstest]
    #[case::empty(0, 0)]
    #[case::with_events(2, 2)]
    #[tokio::test]
    async fn spawn_starts_at_the_latest_event(#[case] events: usize, #[case] expected: i64) {
        let database = Database::open(Path::new(":memory:"), MIGRATIONS).unwrap();
        database
            .call(move |conn| {
                for _ in 0..events {
                    write(conn, property_changed(InitiatedBy::Device))?;
                }
                Ok::<_, EventLogError>(())
            })
            .await
            .unwrap();

        let (_, latest_event_id_rx) = spawn(database, TimeDelta::days(1)).await.unwrap();

        assert_eq!(*latest_event_id_rx.borrow(), expected);
    }
}
