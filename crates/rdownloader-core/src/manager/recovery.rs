//! Resubmitting unfinished downloads when the engine (re)starts.
//!
//! The database is the source of truth. A fresh engine knows nothing, so every
//! download that wasn't finished is handed back with its original engine ref,
//! and the engine resumes from its partial file.

use super::{DownloadManager, lock};
use crate::engine::EngineKind;
use crate::repository::Transition;
use crate::task::TaskStatus;

/// Shown on downloads that were paused because their credentials headers
/// only lived in memory.
pub const MISSING_HEADERS_NOTE: &str = "Paused after restart: this download used sign-in headers that are never saved. \
     Resume to try without them.";

/// Shown on downloads held back because "resume on startup" is off.
pub const HELD_AT_STARTUP_NOTE: &str =
    "Paused at startup because automatic resume is turned off in Settings.";

impl DownloadManager {
    pub(crate) async fn recover(&self, kind: EngineKind) -> crate::error::Result<()> {
        let _guard = self.inner.ops.lock().await;
        let startup = lock(&self.inner.started).insert(kind);
        let hold_at_startup = startup && !self.engine_settings().await?.resume_on_startup;
        let mut records: Vec<_> = self
            .inner
            .repo
            .list()
            .await?
            .into_iter()
            .filter(|r| r.engine == kind)
            .collect();
        // Resubmission order becomes the engine's queue order.
        records.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then(a.created_at.cmp(&b.created_at))
        });
        let mut resumed = 0_u32;
        for record in records {
            let id = record.id;
            let missing_secrets =
                record.had_sensitive_headers && !lock(&self.inner.secrets).contains_key(&id);

            let (start_paused, transition) = match record.status {
                TaskStatus::Paused => (true, None),
                TaskStatus::Queued
                | TaskStatus::Downloading
                | TaskStatus::Extracting
                | TaskStatus::Processing
                    if missing_secrets =>
                {
                    let ctx = Transition {
                        by_user: false,
                        note: Some(MISSING_HEADERS_NOTE.into()),
                        detail: Some("engine restarted; credentials not available".into()),
                        ..Transition::default()
                    };
                    (true, Some((TaskStatus::Paused, ctx)))
                }
                TaskStatus::Queued
                | TaskStatus::Downloading
                | TaskStatus::Extracting
                | TaskStatus::Processing
                    if hold_at_startup =>
                {
                    let ctx = Transition {
                        by_user: false,
                        note: Some(HELD_AT_STARTUP_NOTE.into()),
                        detail: Some("app started; resume on startup is off".into()),
                        ..Transition::default()
                    };
                    (true, Some((TaskStatus::Paused, ctx)))
                }
                TaskStatus::Downloading | TaskStatus::Extracting | TaskStatus::Processing => {
                    let ctx = Transition {
                        detail: Some("engine restarted; resubmitted".into()),
                        ..Transition::default()
                    };
                    (false, Some((TaskStatus::Queued, ctx)))
                }
                TaskStatus::Queued => (false, None),
                // Finished and failed tasks aren't the engine's concern.
                _ => continue,
            };

            if let Some((to, ctx)) = transition {
                self.inner.repo.transition(id, to, &ctx).await?;
            }
            let result = self.submit_record(&record, start_paused).await;
            self.after_submit(id, result).await?;
            if !start_paused {
                resumed += 1;
            }
            lock(&self.inner.live).remove(&id);
            self.publish(id).await?;
        }
        if startup {
            lock(&self.inner.automation).recovered_downloads += resumed;
        }
        tracing::info!(resumed, "recovery complete");
        Ok(())
    }
}
