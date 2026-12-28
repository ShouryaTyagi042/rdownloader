use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::SqlitePool;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

use crate::error::Result;

/// Migrations are embedded in the binary at compile time.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// Handle to the application's SQLite database.
///
/// Cloning is cheap: the pool is reference-counted.
#[derive(Debug, Clone)]
pub struct Database {
    pool: SqlitePool,
    path: PathBuf,
}

impl Database {
    /// Opens (creating if needed) the database at `path` and applies any
    /// pending migrations.
    ///
    /// WAL mode lets the UI read while the download manager writes, and
    /// foreign keys are enforced on every connection.
    pub async fn open(path: &Path) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await?;

        MIGRATOR.run(&pool).await?;
        tracing::info!(path = %path.display(), "database ready");

        Ok(Self {
            pool,
            path: path.to_path_buf(),
        })
    }

    #[must_use]
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Starts a write transaction that takes the write lock up front
    /// (`BEGIN IMMEDIATE`). A deferred transaction that reads first fails
    /// at once with `SQLITE_BUSY` if another connection writes in between;
    /// an immediate one waits (`busy_timeout`) instead.
    pub async fn begin_write(&self) -> Result<sqlx::Transaction<'static, sqlx::Sqlite>> {
        Ok(self.pool.begin_with("BEGIN IMMEDIATE").await?)
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Highest applied migration version (0 when none has run).
    pub async fn schema_version(&self) -> Result<i64> {
        let version = sqlx::query_scalar!(
            r#"SELECT COALESCE(MAX(version), 0) AS "version!: i64" FROM _sqlx_migrations WHERE success = 1"#
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(version)
    }

    /// Waits for in-flight queries and closes every connection.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn latest_migration() -> i64 {
        MIGRATOR.iter().map(|m| m.version).max().unwrap()
    }

    #[tokio::test]
    async fn open_creates_file_and_applies_migrations() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");

        let db = Database::open(&path).await.unwrap();

        assert!(path.exists());
        assert_eq!(db.schema_version().await.unwrap(), latest_migration());
        db.close().await;
    }

    #[tokio::test]
    async fn reopening_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");

        Database::open(&path).await.unwrap().close().await;
        let db = Database::open(&path).await.unwrap();

        assert_eq!(db.schema_version().await.unwrap(), latest_migration());
        db.close().await;
    }

    #[tokio::test]
    async fn foreign_keys_and_wal_are_enabled() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("test.db")).await.unwrap();

        let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(db.pool())
            .await
            .unwrap();
        let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(db.pool())
            .await
            .unwrap();

        assert_eq!(fk, 1);
        assert_eq!(mode, "wal");
        db.close().await;
    }
}
