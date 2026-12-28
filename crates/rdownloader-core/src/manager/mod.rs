//! The download manager: the only component that combines the database, the
//! task state machine and a download engine.
//!
//! Commands (`add`, `pause`, …) and engine events are serialised through one
//! async lock so a user action and an engine notification for the same
//! download can't interleave.

mod engine_events;
mod files;
mod queue;
mod recovery;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;

use crate::db::Database;
use crate::download::{
    AddDownloadRequest, DownloadError, DownloadId, DownloadState, DownloadTask, GlobalStats,
    HttpHeader, ProgressUpdate, QueuePosition,
};
use crate::engine::{
    DownloadEngine, EngineAddRequest, EngineError, EngineEvent, EngineHealth, EngineKind,
};
use crate::engine_settings::{ENGINE_SETTINGS_KEY, EngineSettings};
use crate::error::{CoreError, Result};
use crate::repository::{
    DownloadRecord, DownloadRepository, NewDownload, ProgressRecord, Transition,
};
use crate::settings::SettingsRepository;
use crate::task::{InvalidTransition, TaskStatus};
use crate::validation::validate_request;

/// How often live progress is sampled while downloads are in flight.
const PROGRESS_INTERVAL: Duration = Duration::from_secs(1);
/// Persist sampled progress every N samples (≈5 s) rather than every second.
const PERSIST_EVERY: u32 = 5;

/// Pushed to the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerEvent {
    /// A download was created or changed state.
    Task(DownloadTask),
    /// Live progress for in-flight downloads plus engine-wide counters.
    Progress {
        updates: Vec<ProgressUpdate>,
        stats: GlobalStats,
    },
    Engine(EngineHealth),
    /// A download was removed from the list.
    Removed(DownloadId),
}

#[derive(Clone)]
pub struct DownloadManager {
    inner: Arc<Inner>,
}

struct Inner {
    repo: DownloadRepository,
    settings: SettingsRepository,
    engine: Arc<dyn DownloadEngine>,
    /// The OS Downloads folder, used when settings don't name one.
    os_download_dir: PathBuf,
    events: broadcast::Sender<ManagerEvent>,
    /// Latest progress sample per in-flight download.
    live: Mutex<HashMap<DownloadId, ProgressUpdate>>,
    /// Credentials headers, kept in memory only, never persisted.
    secrets: Mutex<HashMap<DownloadId, Vec<HttpHeader>>>,
    ops: tokio::sync::Mutex<()>,
    shutdown: watch::Sender<bool>,
    background: Mutex<Vec<JoinHandle<()>>>,
    /// False until the engine has been ready once; distinguishes app startup
    /// from a mid-session engine restart.
    started: std::sync::atomic::AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl DownloadManager {
    #[must_use]
    pub fn new(db: Database, engine: Arc<dyn DownloadEngine>, os_download_dir: PathBuf) -> Self {
        let (events, _) = broadcast::channel(256);
        let (shutdown, _) = watch::channel(false);
        Self {
            inner: Arc::new(Inner {
                repo: DownloadRepository::new(db.clone()),
                settings: SettingsRepository::new(db),
                engine,
                os_download_dir,
                events,
                live: Mutex::new(HashMap::new()),
                secrets: Mutex::new(HashMap::new()),
                ops: tokio::sync::Mutex::new(()),
                shutdown,
                background: Mutex::new(Vec::new()),
                started: std::sync::atomic::AtomicBool::new(false),
            }),
        }
    }

    /// Starts consuming engine events and sampling progress.
    pub fn start(&self, engine_events: mpsc::UnboundedReceiver<EngineEvent>) {
        let events = tokio::spawn(self.clone().run_event_loop(engine_events));
        let progress = tokio::spawn(self.clone().run_progress_loop());
        lock(&self.inner.background).extend([events, progress]);
    }

    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<ManagerEvent> {
        self.inner.events.subscribe()
    }

    #[must_use]
    pub fn health(&self) -> EngineHealth {
        self.inner.engine.health()
    }

    /// Every download, newest first, with live progress applied.
    pub async fn list(&self) -> Result<Vec<DownloadTask>> {
        let records = self.inner.repo.list().await?;
        Ok(records.iter().map(|r| self.view(r)).collect())
    }

    pub async fn get(&self, id: DownloadId) -> Result<DownloadTask> {
        let record = self.inner.repo.get(id).await?;
        Ok(self.view(&record))
    }

    pub async fn global_stats(&self) -> Result<GlobalStats> {
        Ok(self.inner.engine.global_stats().await?)
    }

    pub async fn add(&self, request: AddDownloadRequest) -> Result<DownloadTask> {
        let _guard = self.inner.ops.lock().await;
        let default_dir = self.default_download_dir().await?;
        let valid = validate_request(&request, &default_dir)?;

        let id = DownloadId::new();
        let engine_ref = self.inner.engine.new_ref();
        let initial_status = if valid.start_paused {
            TaskStatus::Paused
        } else {
            TaskStatus::Queued
        };
        self.inner
            .repo
            .insert(&NewDownload {
                id,
                url: valid.url.to_string(),
                filename: valid.filename.clone(),
                destination_dir: valid.destination_dir.clone(),
                connections: valid.connections,
                speed_limit_bps: valid.speed_limit_bps,
                checksum: valid.checksum.clone(),
                safe_headers: valid.safe_headers.clone(),
                had_sensitive_headers: !valid.sensitive_headers.is_empty(),
                origin: valid.origin,
                page_url: valid.page_url.clone(),
                engine: self.inner.engine.kind(),
                engine_ref: engine_ref.clone(),
                initial_status,
            })
            .await?;
        if !valid.sensitive_headers.is_empty() {
            lock(&self.inner.secrets).insert(id, valid.sensitive_headers.clone());
        }

        let mut headers = valid.safe_headers;
        headers.extend(valid.sensitive_headers);
        let result = self
            .inner
            .engine
            .add(EngineAddRequest {
                engine_ref,
                url: valid.url,
                destination_dir: valid.destination_dir,
                filename: valid.filename,
                headers,
                checksum: valid.checksum,
                start_paused: valid.start_paused,
                connections: valid.connections,
                speed_limit_bps: valid.speed_limit_bps,
            })
            .await;
        self.after_submit(id, result).await?;
        if request.queue_position == Some(QueuePosition::Front) {
            self.move_locked(id, QueuePosition::Front).await?;
        }
        tracing::info!(%id, "download added");
        self.publish(id).await
    }

    pub async fn pause(&self, id: DownloadId) -> Result<DownloadTask> {
        let _guard = self.inner.ops.lock().await;
        self.pause_locked(id).await?;
        self.publish(id).await
    }

    pub async fn resume(&self, id: DownloadId) -> Result<DownloadTask> {
        let _guard = self.inner.ops.lock().await;
        self.resume_locked(id).await?;
        self.publish(id).await
    }

    /// Pauses one download. Caller holds `ops`. Already paused is a no-op.
    async fn pause_locked(&self, id: DownloadId) -> Result<()> {
        let record = self.inner.repo.get(id).await?;
        match record.status {
            TaskStatus::Paused => return Ok(()),
            TaskStatus::Queued | TaskStatus::Extracting | TaskStatus::Downloading => {}
            from => return Err(invalid(from, TaskStatus::Paused)),
        }
        if let Some(engine_ref) = &record.engine_ref {
            match self.inner.engine.pause(engine_ref).await {
                // Unknown to a restarted or missing engine: resume re-adds it.
                Ok(()) | Err(EngineError::NotFound(_) | EngineError::Unavailable(_)) => {}
                Err(e) => return Err(e.into()),
            }
            self.sync_progress(id, engine_ref).await;
        }
        let ctx = Transition {
            by_user: true,
            detail: Some("paused by user".into()),
            ..Transition::default()
        };
        self.inner
            .repo
            .transition(id, TaskStatus::Paused, &ctx)
            .await?;
        lock(&self.inner.live).remove(&id);
        Ok(())
    }

    /// Resumes one paused download. Caller holds `ops`.
    async fn resume_locked(&self, id: DownloadId) -> Result<()> {
        let record = self.inner.repo.get(id).await?;
        if record.status != TaskStatus::Paused {
            return Err(invalid(record.status, TaskStatus::Queued));
        }
        let engine_ref = record
            .engine_ref
            .clone()
            .ok_or_else(|| CoreError::Corrupt(format!("download {id}: no engine ref")))?;
        let resubmit = match self.inner.engine.resume(&engine_ref).await {
            Ok(()) | Err(EngineError::Unavailable(_)) => false,
            Err(EngineError::NotFound(_)) => true,
            Err(e) => return Err(e.into()),
        };
        let ctx = Transition {
            detail: Some("resumed by user".into()),
            ..Transition::default()
        };
        self.inner
            .repo
            .transition(id, TaskStatus::Queued, &ctx)
            .await?;
        if resubmit {
            let result = self.submit_record(&record, false).await;
            self.after_submit(id, result).await?;
        }
        Ok(())
    }

    pub async fn cancel(&self, id: DownloadId) -> Result<DownloadTask> {
        let _guard = self.inner.ops.lock().await;
        let record = self.inner.repo.get(id).await?;
        if record.status == TaskStatus::Cancelled {
            return self.publish(id).await;
        }
        record.status.transition(TaskStatus::Cancelled)?;
        if let Some(engine_ref) = &record.engine_ref {
            match self.inner.engine.cancel(engine_ref).await {
                Ok(()) | Err(EngineError::NotFound(_) | EngineError::Unavailable(_)) => {}
                Err(e) => return Err(e.into()),
            }
        }
        let ctx = Transition {
            detail: Some("cancelled by user".into()),
            ..Transition::default()
        };
        self.inner
            .repo
            .transition(id, TaskStatus::Cancelled, &ctx)
            .await?;
        lock(&self.inner.live).remove(&id);
        lock(&self.inner.secrets).remove(&id);
        // Re-read: the engine may have reported the file path since `record` was loaded.
        let latest = self.inner.repo.get(id).await?;
        files::remove_partial(&latest).await;
        self.publish(id).await
    }

    pub async fn retry(&self, id: DownloadId) -> Result<DownloadTask> {
        let _guard = self.inner.ops.lock().await;
        let record = self.inner.repo.get(id).await?;
        if record.status != TaskStatus::Failed {
            return Err(invalid(record.status, TaskStatus::Queued));
        }
        let ctx = Transition {
            detail: Some("retry".into()),
            ..Transition::default()
        };
        self.inner
            .repo
            .transition(id, TaskStatus::Queued, &ctx)
            .await?;
        let result = self.submit_record(&record, false).await;
        self.after_submit(id, result).await?;
        self.publish(id).await
    }

    pub async fn engine_settings(&self) -> Result<EngineSettings> {
        Ok(self
            .inner
            .settings
            .get::<EngineSettings>(ENGINE_SETTINGS_KEY)
            .await?
            .unwrap_or_default())
    }

    /// Validates, persists and applies new engine settings. A stopped engine
    /// picks them up when it next starts.
    pub async fn update_engine_settings(&self, settings: EngineSettings) -> Result<EngineSettings> {
        settings.validate()?;
        self.inner
            .settings
            .set(ENGINE_SETTINGS_KEY, &settings)
            .await?;
        match self.inner.engine.apply_settings(&settings).await {
            Ok(()) | Err(EngineError::Unavailable(_)) => Ok(settings),
            Err(e) => Err(e.into()),
        }
    }

    /// Stops background work, saves progress and shuts the engine down so
    /// partial downloads can resume next time.
    pub async fn shutdown(&self) {
        let _ = self.inner.shutdown.send(true);
        let handles: Vec<_> = lock(&self.inner.background).drain(..).collect();
        for handle in handles {
            let _ = handle.await;
        }
        if let Ok(records) = self.inner.repo.list().await {
            for record in records
                .iter()
                .filter(|r| r.status == TaskStatus::Downloading)
            {
                if let Some(engine_ref) = &record.engine_ref {
                    self.sync_progress(record.id, engine_ref).await;
                }
            }
        }
        self.inner.engine.shutdown().await;
        tracing::info!("download manager stopped");
    }

    // ── internals ──────────────────────────────────────────────────────────

    async fn default_download_dir(&self) -> Result<PathBuf> {
        Ok(self
            .engine_settings()
            .await?
            .default_download_dir
            .map_or_else(|| self.inner.os_download_dir.clone(), PathBuf::from))
    }

    /// Re-sends a stored download to the engine with the same engine ref.
    async fn submit_record(
        &self,
        record: &DownloadRecord,
        start_paused: bool,
    ) -> std::result::Result<(), EngineError> {
        let engine_ref = record.engine_ref.clone().ok_or_else(|| {
            EngineError::Rejected(format!("download {} has no engine ref", record.id))
        })?;
        let url = url::Url::parse(&record.url)
            .map_err(|e| EngineError::Rejected(format!("stored URL is invalid: {e}")))?;
        // The engine may still hold a finished entry under this ref.
        let _ = self.inner.engine.forget(&engine_ref).await;
        let mut headers = record.safe_headers.clone();
        if let Some(secret) = lock(&self.inner.secrets).get(&record.id) {
            headers.extend(secret.iter().cloned());
        }
        self.inner
            .engine
            .add(EngineAddRequest {
                engine_ref,
                url,
                destination_dir: record.destination_dir.clone(),
                filename: record.filename.clone(),
                headers,
                checksum: record.checksum.clone(),
                start_paused,
                connections: record.connections,
                speed_limit_bps: record.speed_limit_bps,
            })
            .await
    }

    /// Applies the outcome of handing a download to the engine. An unavailable
    /// engine leaves it queued; it is resubmitted when the engine is ready.
    async fn after_submit(
        &self,
        id: DownloadId,
        result: std::result::Result<(), EngineError>,
    ) -> Result<()> {
        match result {
            Ok(()) => Ok(()),
            Err(EngineError::Unavailable(reason)) => {
                tracing::warn!(%id, %reason, "engine unavailable; download stays queued");
                Ok(())
            }
            Err(e) => {
                let ctx = Transition {
                    error: Some(DownloadError {
                        code: "engine-rejected".into(),
                        message: e.to_string(),
                    }),
                    detail: Some("engine rejected the download".into()),
                    ..Transition::default()
                };
                self.inner
                    .repo
                    .transition(id, TaskStatus::Failed, &ctx)
                    .await?;
                Ok(())
            }
        }
    }

    /// Reads the engine's current numbers for one download and stores them.
    async fn sync_progress(&self, id: DownloadId, engine_ref: &crate::engine::EngineRef) {
        if let Ok(snapshot) = self.inner.engine.status(engine_ref).await {
            let progress = ProgressRecord {
                downloaded_bytes: snapshot.downloaded_bytes,
                total_bytes: snapshot.total_bytes,
                speed_bps: 0,
                file_path: snapshot.file_path,
            };
            if let Err(e) = self.inner.repo.update_progress(id, &progress).await {
                tracing::warn!(%id, error = %e, "could not save progress");
            }
        }
    }

    /// Builds the UI view, overlaying the latest live sample.
    fn view(&self, record: &DownloadRecord) -> DownloadTask {
        let mut task = record.to_task();
        if let Some(live) = lock(&self.inner.live).get(&record.id) {
            if live.downloaded_bytes >= task.downloaded_bytes {
                task.downloaded_bytes = live.downloaded_bytes;
            }
            task.total_bytes = live.total_bytes.or(task.total_bytes);
            if let DownloadState::Downloading {
                speed_bps,
                connections,
            } = &mut task.state
            {
                *speed_bps = live.speed_bps;
                *connections = live.connections;
            }
        }
        task
    }

    /// Emits the current state of a download and returns it.
    async fn publish(&self, id: DownloadId) -> Result<DownloadTask> {
        let task = self.get(id).await?;
        let _ = self.inner.events.send(ManagerEvent::Task(task.clone()));
        Ok(task)
    }

    fn engine_kind(&self) -> EngineKind {
        self.inner.engine.kind()
    }
}

fn invalid(from: TaskStatus, to: TaskStatus) -> CoreError {
    CoreError::InvalidTransition(InvalidTransition { from, to })
}
