use crate::domain::{Preset, VersionedPreset};
use crate::repositories::{PresetRepository, PresetRepositoryError};
use std::sync::Arc;
use tracing::{info, instrument, warn};

#[instrument(skip_all)]
pub async fn load_presets_from_repository(
    preset_repository: &PresetRepository,
) -> Result<Vec<VersionedPreset>, PresetRepositoryError> {
    info!("🗄️ Loading presets...");
    let stored_presets = preset_repository.list().await?;
    let mut presets = Vec::with_capacity(stored_presets.len());
    let mut failed = 0;

    for stored_preset in stored_presets {
        match serde_json::from_value(stored_preset.value) {
            Ok(value) => presets.push(VersionedPreset {
                preset: Arc::new(Preset { id: stored_preset.id, name: stored_preset.name, value }),
                revision: stored_preset.revision,
            }),
            Err(err) => {
                failed += 1;
                warn!("⚠️ Failed to load preset '{}': {}", stored_preset.id, err);
            }
        }
    }

    info!("🗄️ Loading presets... OK, {} loaded, {failed} failed", presets.len());
    Ok(presets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{Database, DatabaseError};
    use crate::domain::{Color, Number, Value};
    use chrono::Utc;
    use rusqlite::params;
    use std::path::Path;

    fn open_in_memory() -> (Database, PresetRepository) {
        let database = Database::open(Path::new(":memory:"), crate::database::MIGRATIONS)
            .expect("failed to open in-memory database");
        (database.clone(), PresetRepository::new(database))
    }

    // PresetRepository can't write presets yet, so write the rows directly
    async fn insert_row(database: &Database, id: &str, value: &str) {
        let (id, value) = (id.to_string(), value.to_string());
        database
            .call(move |conn| {
                let now = Utc::now().to_rfc3339();
                conn.execute(
                    "INSERT INTO presets (id, revision, name, value, created_at) VALUES (?1, 0, ?1, ?2, ?3)",
                    params![id, value, now],
                )
                .map_err(DatabaseError::from)
            })
            .await
            .expect("insert row");
    }

    #[tokio::test]
    async fn load_presets_from_repository_converts_the_stored_values() {
        let (database, preset_repository) = open_in_memory();
        insert_row(&database, "brightness", "42").await;
        insert_row(&database, "red", r##"{"type":"color","value":"#ff0000"}"##).await;

        let presets = load_presets_from_repository(&preset_repository).await.expect("load succeeded");

        assert_eq!(presets.len(), 2);
        assert_eq!(presets[0].id, "brightness");
        assert_eq!(presets[0].name, "brightness");
        assert_eq!(presets[0].value, Value::Number(Number::PositiveInt(42)));
        assert_eq!(presets[0].revision, 0);
        assert_eq!(presets[1].id, "red");
        assert_eq!(presets[1].value, Value::Color(Color::Hex("#ff0000".to_string())));
    }

    #[tokio::test]
    async fn load_presets_from_repository_keeps_the_stored_revision() {
        let (database, preset_repository) = open_in_memory();
        insert_row(&database, "brightness", "42").await;
        database
            .call(|conn| conn.execute("UPDATE presets SET revision = 7", []).map_err(DatabaseError::from))
            .await
            .expect("set revision");

        let presets = load_presets_from_repository(&preset_repository).await.expect("load succeeded");

        assert_eq!(presets[0].revision, 7);
    }

    #[tokio::test]
    async fn load_presets_from_repository_skips_invalid_presets() {
        let (database, preset_repository) = open_in_memory();
        insert_row(&database, "valid", "true").await;
        // Valid JSON, but not a valid value
        insert_row(&database, "invalid", r#"{"type":"temperature","value":20}"#).await;

        let presets = load_presets_from_repository(&preset_repository).await.expect("load succeeded");

        assert_eq!(presets.len(), 1);
        assert_eq!(presets[0].id, "valid");
        assert_eq!(presets[0].value, Value::Boolean(true));
    }

    #[tokio::test]
    async fn load_presets_from_repository_fails_when_the_repository_fails() {
        let (database, preset_repository) = open_in_memory();
        insert_row(&database, "valid", "true").await;
        insert_row(&database, "corrupt", "not valid json").await;

        let result = load_presets_from_repository(&preset_repository).await;

        assert!(matches!(result, Err(PresetRepositoryError::Sqlite(_))), "got {result:?}");
    }
}
