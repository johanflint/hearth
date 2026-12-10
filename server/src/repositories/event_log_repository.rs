use crate::database::{Database, DatabaseError};
use chrono::{DateTime, Utc};
use rusqlite::{Row, params};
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

fn row_to_stored_event(row: &Row) -> rusqlite::Result<StoredEvent> {
    let at: String = row.get(1)?;
    let at = DateTime::parse_from_rfc3339(&at)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| rusqlite::Error::FromSqlConversionFailure(1, rusqlite::types::Type::Text, Box::new(err)))?;

    Ok(StoredEvent {
        id: row.get(0)?,
        at,
        kind: row.get(2)?,
        device_id: row.get(3)?,
        property_id: row.get(4)?,
        old_value: row.get(5)?,
        new_value: row.get(6)?,
        initiated_by: row.get(7)?,
        dispatch_id: row.get(8)?,
        integration: row.get(9)?,
        reason: row.get(10)?,
        flow_id: row.get(11)?,
        triggered_by: row.get(12)?,
        node_id: row.get(13)?,
        detail: row.get(14)?,
    })
}

/// A row of the events table; which fields are set depends on the kind, see `event_log::MIGRATIONS`
#[derive(Debug, PartialEq)]
pub struct StoredEvent {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub kind: String,
    pub device_id: Option<String>,
    pub property_id: Option<String>,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub initiated_by: String,
    pub dispatch_id: Option<String>,
    pub integration: Option<String>,
    pub reason: Option<String>,
    pub flow_id: Option<String>,
    pub triggered_by: Option<String>,
    pub node_id: Option<String>,
    pub detail: Option<String>,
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
            "INSERT INTO events (id, at, kind, initiated_by) VALUES
                (1, '2026-12-07T21:00:01+00:00', 'property_changed', 'device'),
                (2, '2026-12-07T21:00:02+00:00', 'property_changed', 'device'),
                (3, '2026-12-07T21:00:03+00:00', 'property_changed', 'device'),
                (4, '2026-12-07T21:00:04+00:00', 'property_changed', 'device'),
                (5, '2026-12-07T21:00:05+00:00', 'property_changed', 'device');",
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

    #[tokio::test]
    async fn list_maps_every_column() {
        let repository = open_in_memory();
        execute(
            &repository,
            "INSERT INTO events (id, at, kind, device_id, property_id, old_value, new_value, initiated_by, dispatch_id,
                                 integration, reason, flow_id, triggered_by, node_id, detail)
             VALUES (1, '2026-12-07T21:00:00+00:00', 'kind', 'device', 'property', 'old', 'new', 'hearth', 'dispatch',
                     'integration', 'reason', 'flow', 'trigger', 'node', 'detail');",
        )
        .await;

        let events = repository.list_before(None, 10).await.expect("list succeeded");

        assert_eq!(
            events,
            vec![StoredEvent {
                id: 1,
                at: "2026-12-07T21:00:00Z".parse().unwrap(),
                kind: "kind".to_string(),
                device_id: Some("device".to_string()),
                property_id: Some("property".to_string()),
                old_value: Some("old".to_string()),
                new_value: Some("new".to_string()),
                initiated_by: "hearth".to_string(),
                dispatch_id: Some("dispatch".to_string()),
                integration: Some("integration".to_string()),
                reason: Some("reason".to_string()),
                flow_id: Some("flow".to_string()),
                triggered_by: Some("trigger".to_string()),
                node_id: Some("node".to_string()),
                detail: Some("detail".to_string()),
            }]
        );
    }

    #[tokio::test]
    async fn list_fails_for_an_invalid_moment() {
        let repository = open_in_memory();
        execute(
            &repository,
            "INSERT INTO events (id, at, kind, initiated_by) VALUES (1, 'yesterday', 'property_changed', 'device');",
        )
        .await;

        let result = repository.list_before(None, 10).await;

        assert!(matches!(
            result,
            Err(EventLogRepositoryError::Sqlite(rusqlite::Error::FromSqlConversionFailure(1, ..)))
        ));
    }
}
