//! Turning engine notifications and progress samples into state changes.

use tokio::sync::mpsc;

use super::{DownloadManager, ManagerEvent, PERSIST_EVERY, PROGRESS_INTERVAL, lock};
use crate::download::{DownloadError, DownloadId, GlobalStats, ProgressUpdate};
use crate::engine::{EngineEvent, EngineKind, EngineRef, EngineTaskEvent};
use crate::repository::{ProgressRecord, Transition};
use crate::task::TaskStatus;
use crate::task::TaskStatus::{Downloading, Extracting, Paused, Processing, Queued};

impl DownloadManager {
    pub(super) async fn run_event_loop(
        self,
        kind: EngineKind,
        mut rx: mpsc::UnboundedReceiver<EngineEvent>,
    ) {
        let mut shutdown = self.inner.shutdown.subscribe();
        loop {
            tokio::select! {
                event = rx.recv() => match event {
                    Some(event) => self.handle_engine_event_from(kind, event).await,
                    None => break,
                },
                _ = shutdown.changed() => break,
            }
        }
    }

    /// Handles an event from the primary (file) engine.
    #[cfg(test)]
    pub(crate) async fn handle_engine_event(&self, event: EngineEvent) {
        self.handle_engine_event_from(self.primary().kind(), event)
            .await;
    }

    pub(crate) async fn handle_engine_event_from(&self, kind: EngineKind, event: EngineEvent) {
        match event {
            EngineEvent::Task { engine_ref, event } => {
                if let Err(e) = self.apply_task_event(kind, &engine_ref, event).await {
                    tracing::warn!(engine_ref = engine_ref.as_str(), ?event, error = %e, "engine event not applied");
                }
            }
            EngineEvent::Health(health) => {
                // The UI's engine banner follows the primary engine.
                if kind == self.primary().kind() {
                    let _ = self.inner.events.send(ManagerEvent::Engine(health));
                }
            }
            EngineEvent::Ready => {
                if let Err(e) = self.recover(kind).await {
                    tracing::error!(engine = kind.as_str(), error = %e, "recovery after engine start failed");
                }
            }
        }
    }

    /// Applies one engine notification. Each event only moves a download
    /// forward from the states it can legitimately arrive in, so a late
    /// notification (e.g. "started" after the user paused) is ignored.
    async fn apply_task_event(
        &self,
        kind: EngineKind,
        engine_ref: &EngineRef,
        event: EngineTaskEvent,
    ) -> crate::error::Result<()> {
        let Some(id) = self.inner.repo.find_by_engine_ref(kind, engine_ref).await? else {
            tracing::debug!(
                engine_ref = engine_ref.as_str(),
                "event for unknown download"
            );
            return Ok(());
        };
        let _guard = self.inner.ops.lock().await;
        let current = self.inner.repo.get(id).await?.status;

        let changed = match (event, current) {
            (EngineTaskEvent::Extracting, Queued) => {
                self.move_to(id, Extracting, Transition::default()).await?
            }
            (EngineTaskEvent::Started, Queued | Extracting) => {
                self.move_to(id, Downloading, Transition::default()).await?
            }
            (EngineTaskEvent::Processing, Downloading) => {
                let ctx = Transition {
                    detail: Some("post-processing".into()),
                    ..Transition::default()
                };
                self.move_to(id, Processing, ctx).await?
            }
            (EngineTaskEvent::Paused, Queued | Extracting | Downloading) => {
                let ctx = Transition {
                    detail: Some("paused by engine".into()),
                    ..Transition::default()
                };
                self.move_to(id, Paused, ctx).await?
            }
            (EngineTaskEvent::Stopped, Queued | Extracting | Downloading | Paused) => {
                let ctx = Transition {
                    detail: Some("removed in engine".into()),
                    ..Transition::default()
                };
                self.move_to(id, TaskStatus::Cancelled, ctx).await?
            }
            (
                EngineTaskEvent::Completed,
                Queued | Extracting | Downloading | Processing | Paused,
            ) => {
                self.sync_progress(kind, id, engine_ref).await;
                if !matches!(current, Downloading | Processing) {
                    // Small files can finish before "started" is processed.
                    self.move_to(id, Downloading, Transition::default()).await?;
                }
                self.move_to(id, TaskStatus::Completed, Transition::default())
                    .await?
            }
            (EngineTaskEvent::Failed, Queued | Extracting | Downloading | Processing | Paused) => {
                self.sync_progress(kind, id, engine_ref).await;
                let error = match self.engine(kind)?.status(engine_ref).await {
                    Ok(snapshot) => snapshot.error,
                    Err(_) => None,
                }
                .unwrap_or_else(|| DownloadError {
                    code: "engine-error".into(),
                    message: "The download engine reported an error.".into(),
                });
                let ctx = Transition {
                    error: Some(error),
                    ..Transition::default()
                };
                let failed = self.move_to(id, TaskStatus::Failed, ctx).await?;
                if failed {
                    self.plan_retry_after_failure(id).await?;
                }
                failed
            }
            _ => false,
        };
        if changed {
            if !matches!(
                event,
                EngineTaskEvent::Started | EngineTaskEvent::Processing
            ) {
                lock(&self.inner.live).remove(&id);
            }
            if matches!(event, EngineTaskEvent::Completed) {
                lock(&self.inner.secrets).remove(&id);
            }
            self.publish(id).await?;
        }
        Ok(())
    }

    async fn move_to(
        &self,
        id: DownloadId,
        to: TaskStatus,
        ctx: Transition,
    ) -> crate::error::Result<bool> {
        let outcome = self.inner.repo.transition(id, to, &ctx).await?;
        Ok(matches!(
            outcome,
            crate::repository::TransitionOutcome::Applied { .. }
        ))
    }

    pub(super) async fn run_progress_loop(self) {
        let mut shutdown = self.inner.shutdown.subscribe();
        let mut ticker = tokio::time::interval(PROGRESS_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut samples: u32 = 0;
        let mut was_active = false;
        loop {
            tokio::select! {
                _ = ticker.tick() => {}
                _ = shutdown.changed() => break,
            }
            match self
                .sample_progress(samples.is_multiple_of(PERSIST_EVERY))
                .await
            {
                Ok(true) => {
                    was_active = true;
                    samples = samples.wrapping_add(1);
                }
                Ok(false) => {
                    if was_active {
                        // One final empty sample so the UI shows 0 B/s.
                        let stats = self.global_stats().await.unwrap_or_default();
                        let _ = self.inner.events.send(ManagerEvent::Progress {
                            updates: Vec::new(),
                            stats,
                        });
                    }
                    was_active = false;
                }
                Err(e) => tracing::debug!(error = %e, "progress sample skipped"),
            }
        }
    }

    /// Samples every engine once. Returns `false` when nothing is in flight,
    /// in which case no engine is queried at all.
    pub(crate) async fn sample_progress(&self, persist: bool) -> crate::error::Result<bool> {
        if self.inner.repo.count_in_flight().await? == 0 {
            return Ok(false);
        }
        let mut updates = Vec::new();
        let mut stats = GlobalStats::default();
        for engine in &self.inner.engines {
            let kind = engine.kind();
            let Ok(snapshots) = engine.active().await else {
                continue;
            };
            if let Ok(s) = engine.global_stats().await {
                stats.download_speed_bps += s.download_speed_bps;
                stats.active += s.active;
                stats.waiting += s.waiting;
                stats.stopped += s.stopped;
            }
            for snapshot in snapshots {
                let Some(id) = self
                    .inner
                    .repo
                    .find_by_engine_ref(kind, &snapshot.engine_ref)
                    .await?
                else {
                    continue;
                };
                let update = ProgressUpdate {
                    id,
                    downloaded_bytes: snapshot.downloaded_bytes,
                    total_bytes: snapshot.total_bytes,
                    speed_bps: snapshot.speed_bps,
                    connections: snapshot.connections,
                };
                if persist || snapshot.file_path.is_some() {
                    let record = ProgressRecord {
                        downloaded_bytes: update.downloaded_bytes,
                        total_bytes: update.total_bytes,
                        speed_bps: update.speed_bps,
                        file_path: snapshot.file_path,
                    };
                    self.inner.repo.update_progress(id, &record).await?;
                }
                lock(&self.inner.live).insert(id, update.clone());
                updates.push(update);
            }
        }
        let _ = self
            .inner
            .events
            .send(ManagerEvent::Progress { updates, stats });
        Ok(true)
    }
}
