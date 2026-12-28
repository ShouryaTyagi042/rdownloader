use std::path::PathBuf;

use rdownloader_core::{CoreError, Database};
use tauri::{AppHandle, Manager};

const DATABASE_FILE: &str = "rdownloader.db";

/// Long-lived services shared by every command.
pub struct AppState {
    pub db: Database,
}

#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error("could not resolve the app data directory: {0}")]
    AppDataDir(#[source] tauri::Error),
    #[error("could not create the app data directory {path}: {source}")]
    CreateDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Core(#[from] CoreError),
}

impl AppState {
    /// Resolves the per-user data directory (never a hardcoded path), opens
    /// the database and runs migrations.
    pub async fn initialise(app: &AppHandle) -> Result<Self, StartupError> {
        let dir = app
            .path()
            .app_data_dir()
            .map_err(StartupError::AppDataDir)?;
        std::fs::create_dir_all(&dir).map_err(|source| StartupError::CreateDir {
            path: dir.clone(),
            source,
        })?;

        let db = Database::open(&dir.join(DATABASE_FILE)).await?;
        Ok(Self { db })
    }

    /// Releases resources in reverse order of acquisition.
    pub async fn shutdown(&self) {
        self.db.close().await;
    }
}
