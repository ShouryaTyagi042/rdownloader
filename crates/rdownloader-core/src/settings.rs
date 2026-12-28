use chrono::Utc;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::db::Database;
use crate::error::{CoreError, Result};

/// Typed access to the `settings` table.
///
/// Each value is stored as JSON. Reading a key whose stored JSON doesn't
/// match the requested type is an error, never a silent default.
#[derive(Debug, Clone)]
pub struct SettingsRepository {
    db: Database,
}

impl SettingsRepository {
    #[must_use]
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// Returns the value for `key`, or `None` if it was never set.
    pub async fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let row = sqlx::query_scalar!("SELECT value FROM settings WHERE key = ?1", key)
            .fetch_optional(self.db.pool())
            .await?;

        row.map(|json| {
            serde_json::from_str(&json).map_err(|source| CoreError::SettingDecode {
                key: key.to_owned(),
                source,
            })
        })
        .transpose()
    }

    /// Inserts or replaces the value for `key`.
    pub async fn set<T: Serialize + ?Sized>(&self, key: &str, value: &T) -> Result<()> {
        let json = serde_json::to_string(value).map_err(|source| CoreError::SettingEncode {
            key: key.to_owned(),
            source,
        })?;
        let now = Utc::now();

        sqlx::query!(
            r"INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
              ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            key,
            json,
            now
        )
        .execute(self.db.pool())
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Limits {
        max_concurrent: u32,
        bandwidth_kbps: Option<u64>,
    }

    async fn repo() -> (tempfile::TempDir, SettingsRepository) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("test.db")).await.unwrap();
        (dir, SettingsRepository::new(db))
    }

    #[tokio::test]
    async fn missing_key_is_none() {
        let (_dir, repo) = repo().await;
        let value: Option<String> = repo.get("nope").await.unwrap();
        assert_eq!(value, None);
    }

    #[tokio::test]
    async fn round_trips_structured_values() {
        let (_dir, repo) = repo().await;
        let limits = Limits {
            max_concurrent: 3,
            bandwidth_kbps: None,
        };

        repo.set("limits", &limits).await.unwrap();

        assert_eq!(repo.get::<Limits>("limits").await.unwrap(), Some(limits));
    }

    #[tokio::test]
    async fn set_overwrites_existing_value() {
        let (_dir, repo) = repo().await;
        repo.set("dir", "/a").await.unwrap();
        repo.set("dir", "/b").await.unwrap();

        assert_eq!(
            repo.get::<String>("dir").await.unwrap().as_deref(),
            Some("/b")
        );
    }

    #[tokio::test]
    async fn wrong_shape_is_a_decode_error() {
        let (_dir, repo) = repo().await;
        repo.set("limits", "not an object").await.unwrap();

        let err = repo.get::<Limits>("limits").await.unwrap_err();
        assert!(matches!(err, CoreError::SettingDecode { ref key, .. } if key == "limits"));
    }

    #[tokio::test]
    async fn database_rejects_invalid_json() {
        let (_dir, repo) = repo().await;
        let result = sqlx::query(
            "INSERT INTO settings (key, value, updated_at) VALUES ('k', '{broken', 'now')",
        )
        .execute(repo.db.pool())
        .await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn values_survive_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        {
            let db = Database::open(&path).await.unwrap();
            SettingsRepository::new(db.clone())
                .set("max", &5_u32)
                .await
                .unwrap();
            db.close().await;
        }
        let repo = SettingsRepository::new(Database::open(&path).await.unwrap());
        assert_eq!(repo.get::<u32>("max").await.unwrap(), Some(5));
    }
}
