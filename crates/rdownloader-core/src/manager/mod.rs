//! The download manager: the only component that combines the database, the
//! task state machine and a download engine.
//!
//! Commands (`add`, `pause`, …) and engine events are serialised through one
//! async lock so a user action and an engine notification for the same
//! download can't interleave.

mod automation;
mod engine_events;
mod files;
mod playlists;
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
    AddDownloadRequest, DownloadError, DownloadId, DownloadKind, DownloadState, DownloadTask,
    GlobalStats, HttpHeader, ProgressUpdate, QueuePosition,
};
use crate::engine::{
    DownloadEngine, EngineAddRequest, EngineError, EngineEvent, EngineHealth, EngineKind,
};
use crate::engine_settings::{
    ENGINE_SETTINGS_KEY, EngineSettings, SLOW_MODE_KEY, SlowMode, effective_limit,
};
use crate::error::{CoreError, Result};
use crate::media::{ExtractionError, ExtractionErrorKind, MediaExtractionResult, MediaExtractor};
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
    Task(Box<DownloadTask>),
    /// Live progress for in-flight downloads plus engine-wide counters.
    Progress {
        updates: Vec<ProgressUpdate>,
        stats: GlobalStats,
    },
    Engine(EngineHealth),
    /// A download was removed from the list.
    Removed(DownloadId),
    /// Automation status changed (network, disk, schedules, recovery).
    Automation(Box<crate::automation::AutomationStatus>),
}

#[derive(Clone)]
pub struct DownloadManager {
    inner: Arc<Inner>,
}

const RECENT_PLAYLIST_TTL: std::time::Duration = std::time::Duration::from_secs(600);
const RECENT_PLAYLIST_CAP: usize = 4;

struct Inner {
    repo: DownloadRepository,
    playlists: crate::playlist_repo::PlaylistRepository,
    settings: SettingsRepository,
    rules: crate::automation::repo::RulesRepository,
    system: Mutex<Arc<dyn crate::automation::SystemProbe>>,
    automation: Mutex<automation::AutomationState>,
    /// Download engines; the first handles plain files, others by kind.
    engines: Vec<Arc<dyn DownloadEngine>>,
    /// Reads media pages (yt-dlp). Optional: the app works without it.
    extractor: std::sync::OnceLock<Arc<dyn MediaExtractor>>,
    /// Recent playlist extractions, so importing a playlist the user just
    /// fetched doesn't read the page a second time.
    recent_playlists: Mutex<Vec<(String, std::time::Instant, MediaExtractionResult)>>,
    /// The OS Downloads folder, used when settings don't name one.
    os_download_dir: PathBuf,
    events: broadcast::Sender<ManagerEvent>,
    /// Latest progress sample per in-flight download.
    live: Mutex<HashMap<DownloadId, ProgressUpdate>>,
    /// Credentials headers, kept in memory only, never persisted.
    secrets: Mutex<HashMap<DownloadId, Vec<HttpHeader>>>,
    ops: tokio::sync::Mutex<()>,
    /// Serialises changes to the global speed limit.
    limits: tokio::sync::Mutex<()>,
    shutdown: watch::Sender<bool>,
    background: Mutex<Vec<JoinHandle<()>>>,
    /// Engines that have been ready at least once; distinguishes app
    /// startup from a mid-session engine restart.
    started: Mutex<std::collections::HashSet<EngineKind>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl DownloadManager {
    /// A manager with a single engine (plain file downloads).
    #[must_use]
    pub fn new(db: Database, engine: Arc<dyn DownloadEngine>, os_download_dir: PathBuf) -> Self {
        Self::with_engines(db, vec![engine], os_download_dir)
    }

    /// A manager with several engines. The first handles plain files; media
    /// downloads go to the yt-dlp engine if one is present.
    #[must_use]
    pub fn with_engines(
        db: Database,
        engines: Vec<Arc<dyn DownloadEngine>>,
        os_download_dir: PathBuf,
    ) -> Self {
        assert!(!engines.is_empty(), "at least one engine is required");
        let (events, _) = broadcast::channel(256);
        let (shutdown, _) = watch::channel(false);
        Self {
            inner: Arc::new(Inner {
                repo: DownloadRepository::new(db.clone()),
                playlists: crate::playlist_repo::PlaylistRepository::new(db.clone()),
                rules: crate::automation::repo::RulesRepository::new(db.clone()),
                system: Mutex::new(Arc::new(crate::automation::OsSystemProbe)),
                automation: Mutex::new(automation::AutomationState::new()),
                settings: SettingsRepository::new(db),
                engines,
                extractor: std::sync::OnceLock::new(),
                recent_playlists: Mutex::new(Vec::new()),
                os_download_dir,
                events,
                live: Mutex::new(HashMap::new()),
                secrets: Mutex::new(HashMap::new()),
                ops: tokio::sync::Mutex::new(()),
                limits: tokio::sync::Mutex::new(()),
                shutdown,
                background: Mutex::new(Vec::new()),
                started: Mutex::new(std::collections::HashSet::new()),
            }),
        }
    }

    /// Starts consuming the primary engine's events and sampling progress.
    pub fn start(&self, engine_events: mpsc::UnboundedReceiver<EngineEvent>) {
        self.start_with(vec![(self.primary().kind(), engine_events)]);
    }

    /// Starts one event loop per engine plus the progress sampler.
    pub fn start_with(&self, receivers: Vec<(EngineKind, mpsc::UnboundedReceiver<EngineEvent>)>) {
        let mut handles: Vec<_> = receivers
            .into_iter()
            .map(|(kind, rx)| tokio::spawn(self.clone().run_event_loop(kind, rx)))
            .collect();
        handles.push(tokio::spawn(self.clone().run_progress_loop()));
        handles.push(tokio::spawn(self.clone().run_automation_loop()));
        lock(&self.inner.background).extend(handles);
    }

    /// Enables media extraction. Call once, before use.
    pub fn set_extractor(&self, extractor: Arc<dyn MediaExtractor>) {
        let _ = self.inner.extractor.set(extractor);
    }

    /// Reads what a media page offers (formats, subtitles, playlist).
    pub async fn extract(&self, raw_url: &str) -> Result<MediaExtractionResult> {
        let url = crate::validation::validate_url(raw_url)?;
        let extractor = self.inner.extractor.get().ok_or_else(|| {
            CoreError::Extraction(ExtractionError::new(
                ExtractionErrorKind::ToolMissing,
                "Media extraction isn't available: yt-dlp wasn't found.",
            ))
        })?;
        let result = extractor
            .extract(&url)
            .await
            .map_err(CoreError::Extraction)?;
        if result.playlist.is_some() {
            let mut recent = lock(&self.inner.recent_playlists);
            recent.retain(|(u, at, _)| u != url.as_str() && at.elapsed() < RECENT_PLAYLIST_TTL);
            if recent.len() >= RECENT_PLAYLIST_CAP {
                recent.remove(0);
            }
            recent.push((url.to_string(), std::time::Instant::now(), result.clone()));
        }
        Ok(result)
    }

    /// A playlist extraction from the last few minutes, if any.
    fn recent_playlist(&self, url: &url::Url) -> Option<MediaExtractionResult> {
        lock(&self.inner.recent_playlists)
            .iter()
            .find(|(u, at, _)| u == url.as_str() && at.elapsed() < RECENT_PLAYLIST_TTL)
            .map(|(_, _, r)| r.clone())
    }

    /// Health of the media (yt-dlp) engine, if configured.
    #[must_use]
    pub fn media_health(&self) -> EngineHealth {
        self.engine(EngineKind::YtDlp).map_or_else(
            |_| EngineHealth::Unavailable {
                reason: "yt-dlp isn't configured".into(),
            },
            |e| e.health(),
        )
    }

    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<ManagerEvent> {
        self.inner.events.subscribe()
    }

    #[must_use]
    pub fn health(&self) -> EngineHealth {
        self.primary().health()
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

    /// Counters summed over every engine.
    pub async fn global_stats(&self) -> Result<GlobalStats> {
        let mut total = self.primary().global_stats().await?;
        for engine in self.inner.engines.iter().skip(1) {
            if let Ok(s) = engine.global_stats().await {
                total.download_speed_bps += s.download_speed_bps;
                total.active += s.active;
                total.waiting += s.waiting;
                total.stopped += s.stopped;
            }
        }
        Ok(total)
    }

    pub async fn add(&self, request: AddDownloadRequest) -> Result<DownloadTask> {
        let _guard = self.inner.ops.lock().await;
        let default_dir = self.default_download_dir().await?;
        let plan = self.plan_add(&request, &default_dir).await?;
        let request = plan.request;
        let valid = validate_request(&request, &default_dir)?;

        let id = DownloadId::new();
        let (kind, engine_kind) = if valid.media.is_some() {
            (DownloadKind::Media, EngineKind::YtDlp)
        } else {
            (DownloadKind::File, self.primary().kind())
        };
        let engine = self.engine(engine_kind)?.clone();
        let engine_ref = engine.new_ref();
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
                kind,
                media: valid.media.clone(),
                media_info: valid.media_info.clone(),
                engine: engine_kind,
                engine_ref: engine_ref.clone(),
                initial_status,
                hold: plan.hold,
                scheduled_at: plan.scheduled_at,
                rule_name: plan.rule_name,
            })
            .await?;
        if !valid.sensitive_headers.is_empty() {
            lock(&self.inner.secrets).insert(id, valid.sensitive_headers.clone());
        }

        let mut headers = valid.safe_headers;
        headers.extend(valid.sensitive_headers);
        let result = engine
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
                media: valid.media,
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
            // A download automation is holding becomes the user's pause.
            TaskStatus::Paused => return self.inner.repo.take_over_hold(id).await,
            TaskStatus::Queued | TaskStatus::Extracting | TaskStatus::Downloading => {}
            from => return Err(invalid(from, TaskStatus::Paused)),
        }
        if let Some(engine_ref) = &record.engine_ref {
            match self.engine(record.engine)?.pause(engine_ref).await {
                // Unknown to a restarted or missing engine: resume re-adds it.
                Ok(()) | Err(EngineError::NotFound(_) | EngineError::Unavailable(_)) => {}
                Err(e) => return Err(e.into()),
            }
            self.sync_progress(record.engine, id, engine_ref).await;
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
        self.resume_with(id, "resumed by user").await
    }

    /// Resumes a paused download, recording `detail`. Caller holds `ops`.
    async fn resume_with(&self, id: DownloadId, detail: &str) -> Result<()> {
        let record = self.inner.repo.get(id).await?;
        if record.status != TaskStatus::Paused {
            return Err(invalid(record.status, TaskStatus::Queued));
        }
        let engine_ref = record
            .engine_ref
            .clone()
            .ok_or_else(|| CoreError::Corrupt(format!("download {id}: no engine ref")))?;
        let resubmit = match self.engine(record.engine)?.resume(&engine_ref).await {
            Ok(()) | Err(EngineError::Unavailable(_)) => false,
            Err(EngineError::NotFound(_)) => true,
            Err(e) => return Err(e.into()),
        };
        let ctx = Transition {
            detail: Some(detail.into()),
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
            match self.engine(record.engine)?.cancel(engine_ref).await {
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
        // A manual retry starts the automatic-retry budget over.
        self.inner.repo.reset_retries(id).await?;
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
        let _limits = self.inner.limits.lock().await;
        self.inner
            .settings
            .set(ENGINE_SETTINGS_KEY, &settings)
            .await?;
        self.apply_limits(self.scheduled_limit()).await?;
        Ok(settings)
    }

    pub async fn slow_mode(&self) -> Result<SlowMode> {
        Ok(self
            .inner
            .settings
            .get::<SlowMode>(SLOW_MODE_KEY)
            .await?
            .unwrap_or_default())
    }

    /// Saves slow mode and applies it to running downloads at once.
    pub async fn set_slow_mode(&self, slow: SlowMode) -> Result<SlowMode> {
        slow.validate()?;
        let _limits = self.inner.limits.lock().await;
        self.inner.settings.set(SLOW_MODE_KEY, &slow).await?;
        let limit = self.apply_limits(self.scheduled_limit()).await?;
        tracing::info!(enabled = slow.enabled, limit, "slow mode changed");
        Ok(slow)
    }

    /// Sends the settings to every engine with the tightest global limit:
    /// the user's own, slow mode's or the schedule's. Returns that limit.
    /// Call with `limits` held.
    async fn apply_limits(&self, schedule: Option<u64>) -> Result<u64> {
        let settings = self.engine_settings().await?;
        let slow = self.slow_mode().await?.limit();
        let limit = effective_limit(
            effective_limit(settings.max_overall_download_limit_bps, slow),
            schedule,
        );
        let applied = EngineSettings {
            max_overall_download_limit_bps: limit,
            ..settings
        };
        for engine in &self.inner.engines {
            match engine.apply_settings(&applied).await {
                Ok(()) | Err(EngineError::Unavailable(_)) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(limit)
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
                    self.sync_progress(record.engine, record.id, engine_ref)
                        .await;
                }
            }
        }
        for engine in &self.inner.engines {
            engine.shutdown().await;
        }
        tracing::info!("download manager stopped");
    }

    // ── internals ──────────────────────────────────────────────────────────

    pub(crate) async fn default_download_dir(&self) -> Result<PathBuf> {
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
        let engine = self
            .engine(record.engine)
            .map_err(|_| {
                EngineError::Unavailable(format!(
                    "{} engine isn't configured",
                    record.engine.as_str()
                ))
            })?
            .clone();
        // The engine may still hold a finished entry under this ref.
        let _ = engine.forget(&engine_ref).await;
        let mut headers = record.safe_headers.clone();
        if let Some(secret) = lock(&self.inner.secrets).get(&record.id) {
            headers.extend(secret.iter().cloned());
        }
        engine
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
                media: record.media.clone(),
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
    async fn sync_progress(
        &self,
        kind: EngineKind,
        id: DownloadId,
        engine_ref: &crate::engine::EngineRef,
    ) {
        let Ok(engine) = self.engine(kind) else {
            return;
        };
        if let Ok(snapshot) = engine.status(engine_ref).await {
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
        let _ = self
            .inner
            .events
            .send(ManagerEvent::Task(Box::new(task.clone())));
        Ok(task)
    }

    fn primary(&self) -> &Arc<dyn DownloadEngine> {
        &self.inner.engines[0]
    }

    fn engine(&self, kind: EngineKind) -> Result<&Arc<dyn DownloadEngine>> {
        self.inner
            .engines
            .iter()
            .find(|e| e.kind() == kind)
            .ok_or_else(|| {
                CoreError::Engine(EngineError::Unavailable(format!(
                    "the {} engine isn't available",
                    kind.as_str()
                )))
            })
    }
}

fn invalid(from: TaskStatus, to: TaskStatus) -> CoreError {
    CoreError::InvalidTransition(InvalidTransition { from, to })
}
