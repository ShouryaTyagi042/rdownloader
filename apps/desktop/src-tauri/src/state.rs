use std::path::PathBuf;
use std::sync::Arc;

#[cfg(unix)]
use rdownloader_bridge::{Bridge, BridgeConfig};
use rdownloader_core::engine::EngineKind;
use rdownloader_core::engine_settings::{ENGINE_SETTINGS_KEY, EngineSettings};
use rdownloader_core::library::LibraryService;
use rdownloader_core::{CoreError, Database, DownloadManager, SettingsRepository};
use rdownloader_engine_aria2::{Aria2Config, Aria2Engine};
use rdownloader_engine_ytdlp::{YtDlpConfig, YtDlpEngine};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio::sync::mpsc;

const DATABASE_FILE: &str = "rdownloader.db";
const THUMBNAILS_DIR: &str = "thumbnails";

/// Long-lived services shared by every command.
pub struct AppState {
    pub db: Database,
    pub manager: DownloadManager,
    /// Media library processing (metadata, thumbnails, categories).
    pub library: LibraryService,
    /// Removed on a clean exit; finding it at startup means a crash.
    pub session: std::sync::Mutex<Option<rdownloader_core::session::SessionMarker>>,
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
        let (session, unclean) = rdownloader_core::session::SessionMarker::begin(&data_dir)
            .map_err(|source| StartupError::CreateDir {
                path: data_dir.clone(),
                source,
            })?;
        if unclean {
            tracing::warn!("the previous session didn't shut down cleanly; recovering downloads");
        }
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
            settings.clone(),
            engine_events,
        );
        let (ytdlp_events, ytdlp_rx) = mpsc::unbounded_channel();
        let ytdlp = Arc::new(YtDlpEngine::start(
            &YtDlpConfig::default(),
            settings,
            ytdlp_events,
        ));
        let manager = DownloadManager::with_engines(
            db.clone(),
            vec![Arc::new(engine), ytdlp.clone()],
            os_download_dir,
        );
        manager.set_extractor(ytdlp);
        if unclean {
            manager.note_unclean_shutdown();
        }
        manager.start_with(vec![
            (EngineKind::Aria2, engine_rx),
            (EngineKind::YtDlp, ytdlp_rx),
        ]);

        let library = LibraryService::new(
            db.clone(),
            manager.clone(),
            Arc::new(rdownloader_media::FfmpegProber::discover()),
            data_dir.join(THUMBNAILS_DIR),
        );
        library.start();

        #[cfg(unix)]
        let bridge = match Bridge::start(
            BridgeConfig {
                dir: rdownloader_protocol::paths::bridge_dir(),
                app_version: app.package_info().version.to_string(),
                on_capture: Some(capture_hook(app.clone())),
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
            library,
            session: std::sync::Mutex::new(Some(session)),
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
        self.library.shutdown().await;
        self.manager.shutdown().await;
        self.db.close().await;
        let marker = self
            .session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(marker) = marker {
            marker.end();
        }
    }
}

fn create_dir(path: &std::path::Path) -> Result<(), StartupError> {
    std::fs::create_dir_all(path).map_err(|source| StartupError::CreateDir {
        path: path.to_path_buf(),
        source,
    })
}

/// Opens a URL sent by the browser extension in Media Capture: brings the
/// window forward and tells the UI.
#[cfg(unix)]
fn capture_hook<R: Runtime>(app: AppHandle<R>) -> rdownloader_bridge::CaptureHook {
    Arc::new(move |url: String| {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        if let Err(e) = app.emit(rdownloader_core::ipc::events::CAPTURE, url) {
            tracing::warn!(error = %e, "could not forward capture request to the UI");
        }
    })
}
