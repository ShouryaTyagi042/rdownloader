//! Queue-wide operations: pause/resume all, reordering, removal, and
//! locating finished files.

use std::path::PathBuf;

use super::{DownloadManager, ManagerEvent, files, invalid, lock};
use crate::download::{DownloadId, DownloadTask, QueuePosition};
use crate::engine::EngineError;
use crate::error::{CoreError, Result};
use crate::task::TaskStatus;

impl DownloadManager {
    /// Pauses every queued or transferring download. Returns how many changed.
    pub async fn pause_all(&self) -> Result<u32> {
        let _guard = self.inner.ops.lock().await;
        let targets: Vec<_> = self
            .inner
            .repo
            .list()
            .await?
            .into_iter()
            .filter(|r| {
                matches!(
                    r.status,
                    TaskStatus::Queued | TaskStatus::Extracting | TaskStatus::Downloading
                )
            })
            .map(|r| r.id)
            .collect();
        let mut changed = 0;
        for id in targets {
            match self.pause_locked(id).await {
                Ok(()) => {
                    changed += 1;
                    self.publish(id).await?;
                }
                Err(e) => tracing::warn!(%id, error = %e, "pause all: skipped"),
            }
        }
        Ok(changed)
    }

    /// Resumes every paused download, highest priority first. Returns how many changed.
    pub async fn resume_all(&self) -> Result<u32> {
        let _guard = self.inner.ops.lock().await;
        let mut targets: Vec<_> = self
            .inner
            .repo
            .list()
            .await?
            .into_iter()
            .filter(|r| r.status == TaskStatus::Paused)
            .collect();
        targets.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then(a.created_at.cmp(&b.created_at))
        });
        let mut changed = 0;
        for record in targets {
            match self.resume_locked(record.id).await {
                Ok(()) => {
                    changed += 1;
                    self.publish(record.id).await?;
                }
                Err(e) => tracing::warn!(id = %record.id, error = %e, "resume all: skipped"),
            }
        }
        Ok(changed)
    }

    /// Moves a waiting (queued or paused) download to the front or back of the queue.
    pub async fn move_in_queue(
        &self,
        id: DownloadId,
        position: QueuePosition,
    ) -> Result<DownloadTask> {
        let _guard = self.inner.ops.lock().await;
        self.move_locked(id, position).await?;
        self.publish(id).await
    }

    /// Caller holds `ops`. The order is stored as a priority so it also
    /// governs resubmission after a restart, and applied in the engine now.
    pub(super) async fn move_locked(&self, id: DownloadId, position: QueuePosition) -> Result<()> {
        let record = self.inner.repo.get(id).await?;
        if !matches!(record.status, TaskStatus::Queued | TaskStatus::Paused) {
            return Err(invalid(record.status, TaskStatus::Queued));
        }
        let (max, min) = self.inner.repo.queue_priority_bounds().await?;
        let priority = match position {
            QueuePosition::Front => max.saturating_add(1),
            QueuePosition::Back => min.saturating_sub(1),
        };
        self.inner.repo.set_priority(id, priority).await?;
        if let Some(engine_ref) = &record.engine_ref {
            match self
                .engine(record.engine)?
                .reposition(engine_ref, position)
                .await
            {
                // Not in the engine's queue (just started, or engine down):
                // the stored priority still orders the next resubmission.
                Ok(())
                | Err(
                    EngineError::NotFound(_)
                    | EngineError::Unavailable(_)
                    | EngineError::Rejected(_),
                ) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    /// Removes a finished, cancelled or failed download from the list. The
    /// downloaded file is never touched; a failed download's partial file is
    /// cleaned up.
    pub async fn remove(&self, id: DownloadId) -> Result<()> {
        let _guard = self.inner.ops.lock().await;
        let record = self.inner.repo.get(id).await?;
        match record.status {
            TaskStatus::Completed | TaskStatus::Cancelled => {}
            TaskStatus::Failed => {
                if let Some(engine_ref) = &record.engine_ref
                    && let Ok(engine) = self.engine(record.engine)
                {
                    let _ = engine.forget(engine_ref).await;
                }
                files::remove_partial(&record).await;
            }
            other => {
                return Err(CoreError::Validation(
                    crate::validation::ValidationError::NotRemovable(other.as_str()),
                ));
            }
        }
        self.inner.repo.mark_removed(id).await?;
        lock(&self.inner.live).remove(&id);
        lock(&self.inner.secrets).remove(&id);
        let _ = self.inner.events.send(ManagerEvent::Removed(id));
        Ok(())
    }

    /// Path of a completed download's file, if it still exists.
    /// Points a completed download at its file's new location (after the
    /// library moved it) and tells listeners.
    pub async fn relocate_file(&self, id: DownloadId, path: &std::path::Path) -> Result<()> {
        let dir = path.parent().map_or_default(|p| p.display().to_string());
        self.inner
            .repo
            .relocate(id, &path.display().to_string(), &dir)
            .await?;
        self.publish(id).await?;
        Ok(())
    }

    pub async fn completed_file(&self, id: DownloadId) -> Result<PathBuf> {
        let record = self.inner.repo.get(id).await?;
        if record.status != TaskStatus::Completed {
            return Err(invalid(record.status, TaskStatus::Completed));
        }
        let path = record
            .file_path
            .ok_or_else(|| CoreError::Corrupt(format!("download {id} has no file path")))?;
        if tokio::fs::metadata(&path).await.is_err() {
            return Err(CoreError::FileMissing(path));
        }
        Ok(path)
    }
}
