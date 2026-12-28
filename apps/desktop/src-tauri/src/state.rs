use std::path::PathBuf;
use std::sync::Arc;

#[cfg(unix)]
use rdownloader_bridge::{Bridge, BridgeConfig};
use rdownloader_core::engine_settings::{ENGINE_SETTINGS_KEY, EngineSettings};
use rdownloader_core::{CoreError, Database, DownloadManager, SettingsRepository};
use rdownloader_engine_aria2::{Aria2Config, Aria2Engine};
use tauri::{AppHandle, Manager, Runtime};
use tokio::sync::mpsc;

const DATABASE_FILE: &str = "rdownloader.db";

/// Long-lived services shared by every command.
pub struct AppState {
    pub db: Database,
    pub manager: DownloadManager,
    /// Socket server for the browser extension's native messaging host.
    /// `None` if it couldn't start (the app still works without it).
    #[cfg(unix)]
    pub bridge: tokio::sync::Mutex<Option<Bridge>>,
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
    /// Resolves per-user directories (never hardcoded paths), opens the
    /// database, and starts the aria2 engine and the download manager.
    /// Must run inside the Tokio runtime.
    pub async fn initialise<R: Runtime>(app: &AppHandle<R>) -> Result<Self, StartupError> {
        let data_dir = app
            .path()
            .app_data_dir()
            .map_err(StartupError::AppDataDir)?;
        create_dir(&data_dir)?;
        let db = Database::open(&data_dir.join(DATABASE_FILE)).await?;

        let os_download_dir = app
            .path()
            .download_dir()
            .unwrap_or_else(|_| data_dir.join("Downloads"));
        create_dir(&os_download_dir)?;

        let settings = SettingsRepository::new(db.clone())
            .get::<EngineSettings>(ENGINE_SETTINGS_KEY)
            .await?
            .unwrap_or_default();
        let engine_download_dir = settings
            .default_download_dir
            .clone()
            .map_or_else(|| os_download_dir.clone(), PathBuf::from);

        let (engine_events, engine_rx) = mpsc::unbounded_channel();
        let engine = Aria2Engine::start(
            Aria2Config {
                binary: None,
                run_dir: data_dir.join("run"),
                download_dir: engine_download_dir,
            },
            settings,
            engine_events,
        );
        let manager = DownloadManager::new(db.clone(), Arc::new(engine), os_download_dir);
        manager.start(engine_rx);

        #[cfg(unix)]
        let bridge = match Bridge::start(
            BridgeConfig {
                dir: rdownloader_protocol::paths::bridge_dir(),
                app_version: app.package_info().version.to_string(),
            },
            manager.clone(),
        ) {
            Ok(bridge) => Some(bridge),
            Err(e) => {
                tracing::error!(error = %e, "browser bridge unavailable; the extension can't connect");
                None
            }
        };

        Ok(Self {
            db,
            manager,
            #[cfg(unix)]
            bridge: tokio::sync::Mutex::new(bridge),
        })
    }

    /// Stops the manager and engine (saving resumable state), then closes
    /// the database.
    pub async fn shutdown(&self) {
        #[cfg(unix)]
        if let Some(bridge) = self.bridge.lock().await.take() {
            bridge.shutdown().await;
        }
        self.manager.shutdown().await;
        self.db.close().await;
    }
}

fn create_dir(path: &std::path::Path) -> Result<(), StartupError> {
    std::fs::create_dir_all(path).map_err(|source| StartupError::CreateDir {
        path: path.to_path_buf(),
        source,
    })
}
