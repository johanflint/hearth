use crate::database::{Database, DatabaseError};
use chrono::{DateTime, Utc};
use rusqlite::{OptionalExtension, Row, params};
use thiserror::Error;

#[derive(Debug)]
pub struct PresetRepository {
    database: Database,
}

impl PresetRepository {
    pub fn new(database: Database) -> Self {
        Self { database }
    }

    pub async fn list(&self) -> Result<Vec<StoredPreset>, PresetRepositoryError> {
        self.database
            .call(|conn| {
                let mut statement =
                    conn.prepare("SELECT id, revision, name, value, created_at, updated_at FROM presets ORDER BY id")?;
                let rows = statement.query_map([], row_to_stored_preset)?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .await
    }

    pub async fn by_id(&self, id: &str) -> Result<Option<StoredPreset>, PresetRepositoryError> {
        let id = id.to_string();
        self.database
            .call(|conn| {
                let result = conn
                    .query_row(
                        "SELECT id, revision, name, value, created_at, updated_at FROM presets WHERE id = ?1",
                        [id],
                        row_to_stored_preset,
                    )
                    .optional();
                Ok(result?)
            })
            .await
    }

    pub async fn insert(
        &self,
        id: &str,
        name: &str,
        value: serde_json::Value,
    ) -> Result<StoredPreset, PresetInsertError> {
        let id = id.to_string();
        let name = name.to_string();
        self.database
            .call(move |conn| {
                let now = Utc::now().to_rfc3339();
                let stored = conn
                    .query_row(
                        "INSERT INTO presets (id, revision, name, value, created_at, updated_at)
                        VALUES (?1, 0, ?2, ?3, ?4, ?4)
                        RETURNING id, revision, name, value, created_at, updated_at",
                        params![id, name, value, now],
                        row_to_stored_preset,
                    )
                    .map_err(
                        |err| if is_name_conflict(&err) { PresetInsertError::NameAlreadyExists } else { err.into() },
                    )?;
                Ok(stored)
            })
            .await
    }

    pub async fn update(
        &self,
        id: &str,
        base_revision: u64,
        name: &str,
        value: serde_json::Value,
    ) -> Result<StoredPreset, PresetUpdateError> {
        let id = id.to_string();
        let name = name.to_string();
        self.database
            .call(move |conn| {
                let now = Utc::now().to_rfc3339();
                let updated = conn
                    .query_row(
                        "UPDATE presets SET name = ?3, value = ?4, revision = revision + 1, updated_at = ?5
                        WHERE id = ?1 AND revision = ?2
                        RETURNING id, revision, name, value, created_at, updated_at",
                        params![id, base_revision as i64, name, value, now],
                        row_to_stored_preset,
                    )
                    .optional()
                    .map_err(
                        |err| if is_name_conflict(&err) { PresetUpdateError::NameAlreadyExists } else { err.into() },
                    )?;

                if let Some(updated) = updated {
                    return Ok(updated);
                }

                // No row matched; either the preset doesn't exist or someone else updated it first
                let current: Option<i64> = conn
                    .query_row("SELECT revision FROM presets WHERE id = ?1", params![id], |row| row.get(0))
                    .optional()?;
                match current {
                    None => Err(PresetUpdateError::NotFound),
                    Some(current) => Err(PresetUpdateError::RevisionConflict {
                        base_revision,
                        current_revision: to_revision(current)?,
                    }),
                }
            })
            .await
    }

    pub async fn delete(&self, id: &str, base_revision: u64) -> Result<(), PresetDeleteError> {
        let id = id.to_string();
        self.database
            .call(move |conn| {
                let rows_deleted: usize = conn.execute(
                    "DELETE FROM presets WHERE id = ?1 AND revision = ?2",
                    params![id, base_revision as i64],
                )?;
                if rows_deleted == 1 {
                    return Ok(());
                }

                // No row matched: either the preset doesn't exist or someone else updated it first
                let current: Option<i64> = conn
                    .query_row("SELECT revision FROM presets WHERE id = ?1", params![id], |row| row.get(0))
                    .optional()?;
                match current {
                    Some(current) => Err(PresetDeleteError::RevisionConflict {
                        base_revision,
                        current_revision: to_revision(current)?,
                    }),
                    None => Err(PresetDeleteError::NotFound),
                }
            })
            .await
    }
}

fn row_to_stored_preset(row: &Row) -> rusqlite::Result<StoredPreset> {
    let id = row.get(0)?;
    let revision = to_revision(row.get(1)?)
        .map_err(|err| rusqlite::Error::FromSqlConversionFailure(1, rusqlite::types::Type::Integer, Box::new(err)))?;
    let name = row.get(2)?;
    let value: serde_json::Value = row.get(3)?;

    let created_at: String = row.get(4)?;
    let created_at = DateTime::parse_from_rfc3339(&created_at)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| rusqlite::Error::FromSqlConversionFailure(4, rusqlite::types::Type::Text, Box::new(err)))?;

    let updated_at: Option<String> = row.get(5)?;
    let updated_at = updated_at
        .map(|updated_at| {
            DateTime::parse_from_rfc3339(&updated_at)
                .map(|dt| dt.with_timezone(&Utc))
                .map_err(|err| rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(err)))
        })
        .transpose()?;

    Ok(StoredPreset { id, revision, name, value, created_at, updated_at })
}

fn is_name_conflict(err: &rusqlite::Error) -> bool {
    matches!(err, rusqlite::Error::SqliteFailure(err, _) if err.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE)
}

fn to_revision(revision: i64) -> Result<u64, PresetRepositoryError> {
    u64::try_from(revision).map_err(|_| PresetRepositoryError::InvalidRevision(revision))
}

#[derive(Debug)]
pub struct StoredPreset {
    pub id: String,
    pub revision: u64,
    pub name: String,
    pub value: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Error, Debug)]
pub enum PresetRepositoryError {
    #[error(transparent)]
    Database(#[from] DatabaseError),
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("stored revision {0} is out of range for u64")]
    InvalidRevision(i64),
}

#[derive(Error, Debug)]
pub enum PresetInsertError {
    #[error("a preset with this name already exists")]
    NameAlreadyExists,
    #[error(transparent)]
    Repository(#[from] PresetRepositoryError),
}

// `?` applies a single `From`, so `DatabaseError` and `rusqlite::Error` can't reach `Repository` via `PresetRepositoryError` on their own
impl From<DatabaseError> for PresetInsertError {
    fn from(err: DatabaseError) -> Self {
        Self::Repository(err.into())
    }
}

impl From<rusqlite::Error> for PresetInsertError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Repository(err.into())
    }
}

#[derive(Error, Debug)]
pub enum PresetUpdateError {
    #[error("preset not found")]
    NotFound,
    #[error(
        "revision conflict: update is based on revision {base_revision}, but the current revision is {current_revision}"
    )]
    RevisionConflict { base_revision: u64, current_revision: u64 },
    #[error("a preset with this name already exists")]
    NameAlreadyExists,
    #[error(transparent)]
    Repository(#[from] PresetRepositoryError),
}

// `?` applies a single `From`, so `DatabaseError` and `rusqlite::Error` can't reach `Repository` via `PresetRepositoryError` on their own
impl From<DatabaseError> for PresetUpdateError {
    fn from(err: DatabaseError) -> Self {
        Self::Repository(err.into())
    }
}

impl From<rusqlite::Error> for PresetUpdateError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Repository(err.into())
    }
}

#[derive(Error, Debug)]
pub enum PresetDeleteError {
    #[error("preset not found")]
    NotFound,
    #[error(
        "revision conflict: delete is based on revision {base_revision}, but the current revision is {current_revision}"
    )]
    RevisionConflict { base_revision: u64, current_revision: u64 },
    #[error(transparent)]
    Repository(#[from] PresetRepositoryError),
}

// `?` applies a single `From`, so `DatabaseError` and `rusqlite::Error` can't reach `Repository` via `PresetRepositoryError` on their own
impl From<DatabaseError> for PresetDeleteError {
    fn from(err: DatabaseError) -> Self {
        Self::Repository(err.into())
    }
}

impl From<rusqlite::Error> for PresetDeleteError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Repository(err.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;
    use rusqlite::params;
    use serde_json::json;
    use std::path::Path;

    fn open_in_memory() -> PresetRepository {
        let database = Database::open(Path::new(":memory:"), crate::database::MIGRATIONS)
            .expect("failed to open in-memory database");
        PresetRepository::new(database)
    }

    // Bypasses the repository to write rows directly
    async fn insert_row(repository: &PresetRepository, id: &str, name: &str, value: &str, updated_at: Option<String>) {
        let (id, name, value) = (id.to_string(), name.to_string(), value.to_string());
        repository
            .database
            .call(move |conn| {
                let now = Utc::now().to_rfc3339();
                conn.execute(
                    "INSERT INTO presets (id, revision, name, value, created_at, updated_at) VALUES (?1, 0, ?2, ?3, ?4, ?5)",
                    params![id, name, value, now, updated_at],
                )
                .map_err(DatabaseError::from)
            })
            .await
            .expect("insert row");
    }

    // Bypasses the repository to change rows in ways the repository never would
    async fn execute(repository: &PresetRepository, sql: &'static str) {
        repository
            .database
            .call(move |conn| conn.execute(sql, []).map_err(DatabaseError::from))
            .await
            .expect("execute");
    }

    #[tokio::test]
    async fn list_returns_empty_for_fresh_database() {
        let repository = open_in_memory();
        let rows = repository.list().await.expect("list succeeded");
        assert_eq!(rows.len(), 0);
    }

    #[tokio::test]
    async fn list_loads_a_valid_row() {
        let repository = open_in_memory();
        let value = r##"{"type":"color","value":"#ff0000"}"##;
        insert_row(&repository, "preset", "Red", value, Some("2000-01-01T00:00:00Z".to_string())).await;

        let rows = repository.list().await.expect("list succeeded");

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "preset");
        assert_eq!(rows[0].name, "Red");
        assert_eq!(rows[0].value, json!({ "type": "color", "value": "#ff0000" }));
        let long_ago = DateTime::parse_from_rfc3339("2000-01-01T00:00:00Z").unwrap().with_timezone(&Utc);
        assert_eq!(rows[0].updated_at, Some(long_ago));
    }

    #[tokio::test]
    async fn list_loads_the_revision() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        execute(&repository, "UPDATE presets SET revision = 7").await;

        let rows = repository.list().await.expect("list succeeded");

        assert_eq!(rows[0].revision, 7);
    }

    #[tokio::test]
    async fn list_fails_on_a_value_that_is_not_json() {
        let repository = open_in_memory();
        insert_row(&repository, "badPreset", "Bad", "not valid json", Some(Utc::now().to_rfc3339())).await;

        let result = repository.list().await;

        // Invalid JSON means the database is corrupt
        assert!(
            matches!(result, Err(PresetRepositoryError::Sqlite(rusqlite::Error::FromSqlConversionFailure(3, _, _)))),
            "got {result:?}"
        );
    }

    #[rstest]
    #[case::created_at("UPDATE presets SET created_at = 'yesterday'", 4)]
    #[case::updated_at("UPDATE presets SET updated_at = 'yesterday'", 5)]
    #[tokio::test]
    async fn list_fails_on_an_invalid_timestamp(#[case] sql: &'static str, #[case] column: usize) {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", Some(Utc::now().to_rfc3339())).await;
        execute(&repository, sql).await;

        let result = repository.list().await;

        assert!(
            matches!(result, Err(PresetRepositoryError::Sqlite(rusqlite::Error::FromSqlConversionFailure(index, _, _))) if index == column),
            "got {result:?}"
        );
    }

    #[tokio::test]
    async fn list_orders_the_presets_by_id() {
        let repository = open_in_memory();
        for id in ["b", "c", "a"] {
            insert_row(&repository, id, id, "true", None).await;
        }

        let rows = repository.list().await.expect("list succeeded");

        let ids: Vec<_> = rows.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
    }

    #[tokio::test]
    async fn list_handles_null_updated_at() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;

        let rows = repository.list().await.expect("list succeeded");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].updated_at, None);
    }

    #[tokio::test]
    async fn by_id_returns_the_requested_preset() {
        let repository = open_in_memory();
        let value = r##"{"type":"color","value":"#ff0000"}"##;
        insert_row(&repository, "other", "Other", "true", None).await;
        insert_row(&repository, "preset", "Red", value, Some("2000-01-01T00:00:00Z".to_string())).await;

        let row = repository.by_id("preset").await.expect("by_id succeeded").expect("preset exists");

        assert_eq!(row.id, "preset");
        assert_eq!(row.name, "Red");
        assert_eq!(row.value, json!({ "type": "color", "value": "#ff0000" }));
        let long_ago = DateTime::parse_from_rfc3339("2000-01-01T00:00:00Z").unwrap().with_timezone(&Utc);
        assert_eq!(row.updated_at, Some(long_ago));
    }

    #[tokio::test]
    async fn by_id_handles_null_updated_at() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;

        let row = repository.by_id("preset").await.expect("by_id succeeded").expect("preset exists");

        assert_eq!(row.updated_at, None);
    }

    #[rstest]
    #[case::fresh_database(&[])]
    #[case::other_presets(&["other"])]
    #[tokio::test]
    async fn by_id_returns_none_for_an_unknown_id(#[case] existing_ids: &[&str]) {
        let repository = open_in_memory();
        for id in existing_ids {
            insert_row(&repository, id, "Preset", "true", None).await;
        }

        let row = repository.by_id("preset").await.expect("by_id succeeded");

        assert!(row.is_none(), "got {row:?}");
    }

    #[tokio::test]
    async fn by_id_fails_on_a_value_that_is_not_json() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Bad", "not valid json", None).await;

        let result = repository.by_id("preset").await;

        assert!(
            matches!(result, Err(PresetRepositoryError::Sqlite(rusqlite::Error::FromSqlConversionFailure(3, _, _)))),
            "got {result:?}"
        );
    }

    #[rstest]
    #[case::created_at("UPDATE presets SET created_at = 'yesterday'", 4)]
    #[case::updated_at("UPDATE presets SET updated_at = 'yesterday'", 5)]
    #[tokio::test]
    async fn by_id_fails_on_an_invalid_timestamp(#[case] sql: &'static str, #[case] column: usize) {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", Some(Utc::now().to_rfc3339())).await;
        execute(&repository, sql).await;

        let result = repository.by_id("preset").await;

        assert!(
            matches!(result, Err(PresetRepositoryError::Sqlite(rusqlite::Error::FromSqlConversionFailure(index, _, _))) if index == column),
            "got {result:?}"
        );
    }

    #[tokio::test]
    async fn insert_returns_the_stored_preset_at_revision_zero() {
        let repository = open_in_memory();

        let inserted = repository.insert("preset", "Red", json!({ "type": "color", "value": "#ff0000" })).await;

        let inserted = inserted.expect("insert succeeded");
        assert_eq!(inserted.id, "preset");
        assert_eq!(inserted.revision, 0);
        assert_eq!(inserted.name, "Red");
        assert_eq!(inserted.value, json!({ "type": "color", "value": "#ff0000" }));
        assert_eq!(inserted.updated_at, Some(inserted.created_at));
    }

    #[tokio::test]
    async fn insert_persists_the_preset_and_leaves_others_untouched() {
        let repository = open_in_memory();
        insert_row(&repository, "other", "Other", "10", None).await;

        repository.insert("preset", "Red", json!(true)).await.expect("insert succeeded");

        let stored = repository.by_id("preset").await.expect("by_id succeeded").expect("preset exists");
        assert_eq!(stored.name, "Red");
        assert_eq!(stored.value, json!(true));
        assert_eq!(stored.revision, 0);
        let other = repository.by_id("other").await.expect("by_id succeeded").expect("preset exists");
        assert_eq!(other.name, "Other");
        assert_eq!(other.value, json!(10));
        assert_eq!(repository.list().await.expect("list succeeded").len(), 2);
    }

    #[rstest]
    #[case::same_case("Red")]
    #[case::different_case("rED")]
    #[tokio::test]
    async fn insert_rejects_a_name_that_is_already_in_use(#[case] name: &str) {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;

        let result = repository.insert("duplicate", name, json!(false)).await;

        assert!(matches!(result, Err(PresetInsertError::NameAlreadyExists)), "got {result:?}");
        let rows = repository.list().await.expect("list succeeded");
        assert_eq!(rows.len(), 1, "nothing must be stored");
        assert_eq!(rows[0].value, json!(true));
    }

    #[tokio::test]
    async fn insert_fails_for_an_id_that_is_already_in_use() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;

        let result = repository.insert("preset", "Blue", json!(false)).await;

        assert!(
            matches!(result, Err(PresetInsertError::Repository(PresetRepositoryError::Sqlite(_)))),
            "got {result:?}"
        );
        let stored = repository.by_id("preset").await.expect("by_id succeeded").expect("preset exists");
        assert_eq!(stored.name, "Red");
    }

    #[rstest]
    #[case::same_case("Other")]
    #[case::different_case("oTHER")]
    #[tokio::test]
    async fn update_rejects_a_name_used_by_another_preset(#[case] name: &str) {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        insert_row(&repository, "other", "Other", "10", None).await;

        let result = repository.update("preset", 0, name, json!(false)).await;

        assert!(matches!(result, Err(PresetUpdateError::NameAlreadyExists)), "got {result:?}");
        let stored = repository.by_id("preset").await.expect("by_id succeeded").expect("preset exists");
        assert_eq!(stored.name, "Red", "the preset must be unchanged");
        assert_eq!(stored.value, json!(true));
        assert_eq!(stored.revision, 0);
    }

    #[rstest]
    #[case::same_name("Red")]
    #[case::different_case("RED")]
    #[tokio::test]
    async fn update_allows_a_preset_to_keep_its_own_name(#[case] name: &str) {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;

        let updated = repository.update("preset", 0, name, json!(false)).await.expect("update succeeded");

        assert_eq!(updated.name, name);
        assert_eq!(updated.revision, 1);
    }

    #[tokio::test]
    async fn update_replaces_the_name_and_value_and_returns_the_stored_preset() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;

        let updated = repository.update("preset", 0, "Blue", json!({ "type": "color", "value": "#0000ff" })).await;

        let updated = updated.expect("update succeeded");
        assert_eq!(updated.id, "preset");
        assert_eq!(updated.name, "Blue");
        assert_eq!(updated.value, json!({ "type": "color", "value": "#0000ff" }));
        let stored = repository.by_id("preset").await.expect("by_id succeeded").expect("preset exists");
        assert_eq!(stored.name, "Blue");
        assert_eq!(stored.value, json!({ "type": "color", "value": "#0000ff" }));
    }

    #[tokio::test]
    async fn update_increments_the_revision() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;

        let first = repository.update("preset", 0, "Red", json!(false)).await.expect("first update succeeded");
        let second = repository.update("preset", 1, "Red", json!(true)).await.expect("second update succeeded");

        assert_eq!(first.revision, 1);
        assert_eq!(second.revision, 2);
        let stored = repository.by_id("preset").await.expect("by_id succeeded").expect("preset exists");
        assert_eq!(stored.revision, 2);
    }

    #[tokio::test]
    async fn update_sets_updated_at_and_keeps_created_at() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        execute(&repository, "UPDATE presets SET created_at = '2000-01-01T00:00:00Z'").await;
        let before = Utc::now();

        let updated = repository.update("preset", 0, "Red", json!(false)).await.expect("update succeeded");

        let long_ago = DateTime::parse_from_rfc3339("2000-01-01T00:00:00Z").unwrap().with_timezone(&Utc);
        assert_eq!(updated.created_at, long_ago);
        assert!(updated.updated_at.expect("updated_at is set") >= before, "got {updated:?}");
    }

    #[tokio::test]
    async fn update_leaves_other_presets_untouched() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        insert_row(&repository, "other", "Other", "10", None).await;

        repository.update("preset", 0, "Blue", json!(false)).await.expect("update succeeded");

        let other = repository.by_id("other").await.expect("by_id succeeded").expect("preset exists");
        assert_eq!(other.name, "Other");
        assert_eq!(other.value, json!(10));
        assert_eq!(other.revision, 0);
        assert_eq!(other.updated_at, None);
    }

    #[rstest]
    #[case::fresh_database(&[])]
    #[case::other_presets(&["other"])]
    #[tokio::test]
    async fn update_returns_not_found_for_an_unknown_id(#[case] existing_ids: &[&str]) {
        let repository = open_in_memory();
        for id in existing_ids {
            insert_row(&repository, id, "Preset", "true", None).await;
        }

        let result = repository.update("preset", 0, "Blue", json!(false)).await;

        assert!(matches!(result, Err(PresetUpdateError::NotFound)), "got {result:?}");
        assert!(
            repository.by_id("preset").await.expect("by_id succeeded").is_none(),
            "update must not create the preset"
        );
    }

    #[rstest]
    #[case::behind(1, 2)]
    #[case::ahead(5, 2)]
    #[tokio::test]
    async fn update_returns_a_revision_conflict_for_a_mismatching_base_revision(
        #[case] base_revision: u64,
        #[case] current_revision: u64,
    ) {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        execute(&repository, "UPDATE presets SET revision = 2").await;

        let result = repository.update("preset", base_revision, "Blue", json!(false)).await;

        assert!(
            matches!(
                result,
                Err(PresetUpdateError::RevisionConflict { base_revision: b, current_revision: c })
                    if b == base_revision && c == current_revision
            ),
            "got {result:?}"
        );
        let stored = repository.by_id("preset").await.expect("by_id succeeded").expect("preset exists");
        assert_eq!(stored.name, "Red", "a conflicting update must not change the preset");
        assert_eq!(stored.value, json!(true));
        assert_eq!(stored.revision, 2);
        assert_eq!(stored.updated_at, None);
    }

    #[tokio::test]
    async fn update_fails_when_the_stored_row_is_corrupt() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        execute(&repository, "UPDATE presets SET created_at = 'yesterday'").await;

        let result = repository.update("preset", 0, "Blue", json!(false)).await;

        assert!(
            matches!(
                result,
                Err(PresetUpdateError::Repository(PresetRepositoryError::Sqlite(
                    rusqlite::Error::FromSqlConversionFailure(4, _, _)
                )))
            ),
            "got {result:?}"
        );
    }

    #[tokio::test]
    async fn update_fails_when_the_stored_revision_is_negative() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        execute(&repository, "UPDATE presets SET revision = -1").await;

        let result = repository.update("preset", 0, "Blue", json!(false)).await;

        assert!(
            matches!(result, Err(PresetUpdateError::Repository(PresetRepositoryError::InvalidRevision(-1)))),
            "got {result:?}"
        );
    }

    #[tokio::test]
    async fn delete_removes_the_preset_when_the_base_revision_matches() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        execute(&repository, "UPDATE presets SET revision = 3").await;

        repository.delete("preset", 3).await.expect("delete succeeded");

        assert!(repository.by_id("preset").await.expect("by_id succeeded").is_none(), "preset must be deleted");
    }

    #[tokio::test]
    async fn delete_only_removes_the_given_preset() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        insert_row(&repository, "other", "Other", "10", None).await;

        repository.delete("preset", 0).await.expect("delete succeeded");

        let rows = repository.list().await.expect("list succeeded");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "other");
        assert_eq!(rows[0].name, "Other");
    }

    #[rstest]
    #[case::behind(0, 2)]
    #[case::ahead(5, 2)]
    #[tokio::test]
    async fn delete_returns_a_revision_conflict_for_a_mismatching_base_revision(
        #[case] base_revision: u64,
        #[case] current_revision: u64,
    ) {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        execute(&repository, "UPDATE presets SET revision = 2").await;

        let result = repository.delete("preset", base_revision).await;

        assert!(
            matches!(
                result,
                Err(PresetDeleteError::RevisionConflict { base_revision: b, current_revision: c })
                    if b == base_revision && c == current_revision
            ),
            "got {result:?}"
        );
        let stored = repository.by_id("preset").await.expect("by_id succeeded").expect("preset exists");
        assert_eq!(stored.revision, 2, "the preset must not be deleted");
    }

    #[rstest]
    #[case::fresh_database(&[])]
    #[case::other_presets(&["other"])]
    #[tokio::test]
    async fn delete_returns_not_found_for_an_unknown_id(#[case] existing_ids: &[&str]) {
        let repository = open_in_memory();
        for id in existing_ids {
            insert_row(&repository, id, id, "true", None).await;
        }

        let result = repository.delete("preset", 0).await;

        assert!(matches!(result, Err(PresetDeleteError::NotFound)), "got {result:?}");
        assert_eq!(repository.list().await.expect("list succeeded").len(), existing_ids.len());
    }

    #[tokio::test]
    async fn delete_fails_when_the_stored_revision_is_negative() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        execute(&repository, "UPDATE presets SET revision = -1").await;

        let result = repository.delete("preset", 0).await;

        assert!(
            matches!(result, Err(PresetDeleteError::Repository(PresetRepositoryError::InvalidRevision(-1)))),
            "got {result:?}"
        );
    }

    #[tokio::test]
    async fn delete_fails_when_the_repository_fails() {
        let repository = open_in_memory();
        execute(&repository, "DROP TABLE presets").await;

        let result = repository.delete("preset", 0).await;

        assert!(
            matches!(result, Err(PresetDeleteError::Repository(PresetRepositoryError::Sqlite(_)))),
            "got {result:?}"
        );
    }

    #[tokio::test]
    async fn list_fails_when_the_stored_revision_is_negative() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        execute(&repository, "UPDATE presets SET revision = -1").await;

        let result = repository.list().await;

        assert!(
            matches!(result, Err(PresetRepositoryError::Sqlite(rusqlite::Error::FromSqlConversionFailure(1, _, _)))),
            "got {result:?}"
        );
    }

    #[tokio::test]
    async fn by_id_loads_the_revision() {
        let repository = open_in_memory();
        insert_row(&repository, "preset", "Red", "true", None).await;
        execute(&repository, "UPDATE presets SET revision = 7").await;

        let row = repository.by_id("preset").await.expect("by_id succeeded").expect("preset exists");

        assert_eq!(row.revision, 7);
    }
}
