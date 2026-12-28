//! The manager's side of smart download management: rules and duplicate
//! checks when adding, automatic retries after failures, and the periodic
//! tick that handles scheduled starts, network loss, low disk space and
//! bandwidth schedules.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Local, Utc};

use super::{DownloadManager, ManagerEvent, lock};
use crate::automation::rules::{active_limit, evaluate};
use crate::automation::{
    AUTOMATION_SETTINGS_KEY, AutomationSettings, AutomationStatus, BandwidthSchedule, DiskWarning,
    DownloadRule, RuleInput, RulePriority, SystemProbe, backoff_secs, filename, is_retryable,
    unique_dirs,
};
use crate::download::{
    AddDownloadRequest, DownloadId, DownloadOrigin, DuplicateInfo, DuplicateReason, HoldReason,
    QueuePosition,
};
use crate::engine::EngineError;
use crate::error::{CoreError, Result};
use crate::library::Category;
use crate::library::categorize::{CategoryInput, categorize};
use crate::repository::Transition;
use crate::task::TaskStatus;

const TICK: Duration = Duration::from_secs(15);
/// Release low-disk holds only with some headroom, so downloads don't flap.
const DISK_HEADROOM: f64 = 1.1;

/// Live automation state (not persisted).
#[derive(Debug, Default)]
pub(super) struct AutomationState {
    pub online: bool,
    pub low_disk: Vec<DiskWarning>,
    /// The schedule limit currently applied to the engines.
    pub schedule_limit: Option<(u64, String)>,
    pub recovered_after_crash: bool,
    pub recovered_downloads: u32,
    pub last_status: Option<AutomationStatus>,
    pub checked_at: Option<DateTime<Utc>>,
}

impl AutomationState {
    pub(super) fn new() -> Self {
        Self {
            online: true,
            ..Self::default()
        }
    }
}

/// What the rules and checks decided for a new download.
#[derive(Debug, Default)]
pub(super) struct AddPlan {
    pub request: AddDownloadRequest,
    pub hold: Option<(HoldReason, String)>,
    pub scheduled_at: Option<DateTime<Utc>>,
    pub rule_name: Option<String>,
}

fn duplicate(
    reason: DuplicateReason,
    existing: Option<DownloadId>,
    path: Option<String>,
    message: &str,
) -> CoreError {
    CoreError::Duplicate(DuplicateInfo {
        reason,
        existing_id: existing,
        path,
        message: message.to_owned(),
    })
}

fn jitter() -> f64 {
    // 0.8 ..= 1.2 from a random UUID: no extra RNG dependency.
    #[allow(clippy::cast_precision_loss)]
    let unit = (uuid::Uuid::new_v4().as_u128() % 10_001) as f64 / 10_000.0;
    0.8 + 0.4 * unit
}

impl DownloadManager {
    /// Replaces the OS checks (tests simulate network and disk).
    pub fn set_system(&self, probe: Arc<dyn SystemProbe>) {
        *lock(&self.inner.system) = probe;
    }

    fn system(&self) -> Arc<dyn SystemProbe> {
        lock(&self.inner.system).clone()
    }

    /// The previous session crashed; recovery results are reported.
    pub fn note_unclean_shutdown(&self) {
        lock(&self.inner.automation).recovered_after_crash = true;
    }

    pub async fn automation_settings(&self) -> Result<AutomationSettings> {
        Ok(self
            .inner
            .settings
            .get::<AutomationSettings>(AUTOMATION_SETTINGS_KEY)
            .await?
            .unwrap_or_default())
    }

    pub async fn update_automation_settings(
        &self,
        s: AutomationSettings,
    ) -> Result<AutomationSettings> {
        s.validate()?;
        self.inner.settings.set(AUTOMATION_SETTINGS_KEY, &s).await?;
        if !s.pause_when_offline {
            self.release(HoldReason::Offline, "network checks turned off")
                .await?;
        }
        Ok(s)
    }

    pub async fn rules(&self) -> Result<Vec<DownloadRule>> {
        self.inner.rules.rules().await
    }

    pub async fn save_rule(&self, mut rule: DownloadRule) -> Result<DownloadRule> {
        rule.name = rule.name.trim().to_owned();
        if rule.id.trim().is_empty() {
            rule.id = uuid::Uuid::new_v4().to_string();
        }
        rule.validate()?;
        self.inner.rules.save_rule(&rule).await?;
        Ok(rule)
    }

    pub async fn delete_rule(&self, id: &str) -> Result<()> {
        if !self.inner.rules.delete_rule(id).await? {
            return Err(CoreError::Validation(
                crate::validation::ValidationError::Setting("that rule no longer exists".into()),
            ));
        }
        Ok(())
    }

    pub async fn reorder_rules(&self, ids: Vec<String>) -> Result<Vec<DownloadRule>> {
        self.inner.rules.reorder_rules(&ids).await?;
        self.rules().await
    }

    pub async fn schedules(&self) -> Result<Vec<BandwidthSchedule>> {
        self.inner.rules.schedules().await
    }

    pub async fn save_schedule(&self, mut s: BandwidthSchedule) -> Result<BandwidthSchedule> {
        s.name = s.name.trim().to_owned();
        if s.id.trim().is_empty() {
            s.id = uuid::Uuid::new_v4().to_string();
        }
        s.days.sort_unstable();
        s.days.dedup();
        s.validate()?;
        self.inner.rules.save_schedule(&s).await?;
        self.apply_bandwidth(Local::now().naive_local()).await?;
        self.emit_status(Utc::now()).await?;
        Ok(s)
    }

    pub async fn delete_schedule(&self, id: &str) -> Result<()> {
        self.inner.rules.delete_schedule(id).await?;
        self.apply_bandwidth(Local::now().naive_local()).await?;
        self.emit_status(Utc::now()).await?;
        Ok(())
    }

    pub async fn automation_status(&self) -> Result<AutomationStatus> {
        self.build_status(Utc::now()).await
    }

    /// Rules, duplicate checks, smart file name, holds and priority for a
    /// new download. Caller holds `ops`.
    pub(super) async fn plan_add(
        &self,
        request: &AddDownloadRequest,
        default_dir: &std::path::Path,
    ) -> Result<AddPlan> {
        let settings = self.automation_settings().await?;
        let url = crate::validation::validate_url(&request.url)?;
        let insist = request.allow_duplicate.unwrap_or(false);
        let mut req = request.clone();

        if settings.prevent_duplicates && !insist {
            self.check_duplicate(url.as_str()).await?;
        }

        // Rules see the site, the file type and its category.
        let is_media = req.media.is_some();
        let smart = if is_media {
            None
        } else {
            filename::from_url(&url)
        };
        let name = req.filename.clone().or_else(|| smart.clone());
        let extension = name
            .as_deref()
            .and_then(|n| std::path::Path::new(n).extension())
            .map(|e| e.to_string_lossy().to_ascii_lowercase());
        let category = request_category(&req, extension.as_deref(), url.as_str());
        let rules = self.inner.rules.rules().await?;
        let decision = evaluate(
            &rules,
            &RuleInput {
                host: url.host_str(),
                extension: extension.as_deref(),
                category: Some(category),
            },
        );

        if req.destination_dir.is_none()
            && let Some(folder) = &decision.folder
        {
            tokio::fs::create_dir_all(folder).await.map_err(|e| {
                CoreError::Validation(crate::validation::ValidationError::Destination(format!(
                    "{folder}: {e}"
                )))
            })?;
            req.destination_dir = Some(folder.clone());
        }
        let dir = req
            .destination_dir
            .as_ref()
            .map_or_else(|| default_dir.to_path_buf(), PathBuf::from);
        if !is_media && let Some(n) = &name {
            if decision.skip_if_exists && !insist && dir.join(n).exists() {
                return Err(duplicate(
                    DuplicateReason::FileExists,
                    None,
                    Some(dir.join(n).display().to_string()),
                    &format!(
                        "“{n}” already exists in {}; skipped by a rule.",
                        dir.display()
                    ),
                ));
            }
            // Never overwrite: "name (1).ext" when taken.
            req.filename = Some(filename::unique_in(&dir, n));
        }
        if req.speed_limit_bps.is_none() {
            req.speed_limit_bps = decision.speed_limit_bps;
        }
        if req.queue_position.is_none() {
            req.queue_position = match decision.priority {
                Some(RulePriority::High) => Some(QueuePosition::Front),
                Some(RulePriority::Low) => Some(QueuePosition::Back),
                None if settings.prioritize_single_downloads
                    && req.origin != Some(DownloadOrigin::Playlist)
                    && self.playlist_items_waiting().await? =>
                {
                    Some(QueuePosition::Front)
                }
                None => None,
            };
        }

        let mut plan = AddPlan {
            rule_name: (!decision.matched.is_empty()).then(|| decision.matched.join(", ")),
            ..AddPlan::default()
        };
        if !req.start_paused.unwrap_or(false) {
            plan.hold = self.initial_hold(&req, &settings, &dir);
            if plan
                .hold
                .as_ref()
                .is_some_and(|(h, _)| *h == HoldReason::Schedule)
            {
                plan.scheduled_at = req.scheduled_at;
            }
            if plan.hold.is_some() {
                req.start_paused = Some(true);
            }
        }
        plan.request = req;
        Ok(plan)
    }

    fn initial_hold(
        &self,
        req: &AddDownloadRequest,
        settings: &AutomationSettings,
        dir: &std::path::Path,
    ) -> Option<(HoldReason, String)> {
        if let Some(at) = req.scheduled_at.filter(|at| *at > Utc::now()) {
            let local = at.with_timezone(&Local).format("%a %-d %b, %H:%M");
            return Some((HoldReason::Schedule, format!("Scheduled to start {local}.")));
        }
        if settings.pause_when_offline && !lock(&self.inner.automation).online {
            return Some((HoldReason::Offline, OFFLINE_NOTE.into()));
        }
        let threshold = settings.low_disk_bytes();
        if threshold > 0
            && let Some(free) = self.system().free_space(dir)
            && free < threshold
        {
            return Some((HoldReason::LowDisk, low_disk_note(free)));
        }
        None
    }

    async fn check_duplicate(&self, url: &str) -> Result<()> {
        for (id, status, path) in self.inner.repo.by_url(url).await? {
            match status {
                TaskStatus::Queued
                | TaskStatus::Extracting
                | TaskStatus::Downloading
                | TaskStatus::Processing
                | TaskStatus::Paused => {
                    return Err(duplicate(
                        DuplicateReason::InProgress,
                        Some(id),
                        None,
                        "This link is already in your downloads.",
                    ));
                }
                TaskStatus::Completed if path.as_ref().is_some_and(|p| p.exists()) => {
                    return Err(duplicate(
                        DuplicateReason::AlreadyDownloaded,
                        Some(id),
                        path.map(|p| p.display().to_string()),
                        "You've already downloaded this link.",
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }

    async fn playlist_items_waiting(&self) -> Result<bool> {
        Ok(self
            .inner
            .repo
            .list()
            .await?
            .iter()
            .any(|r| r.origin == DownloadOrigin::Playlist && r.status == TaskStatus::Queued))
    }

    /// After a failure: plan an automatic retry if the error is transient
    /// and attempts remain.
    pub(super) async fn plan_retry_after_failure(&self, id: DownloadId) -> Result<()> {
        let settings = self.automation_settings().await?;
        let record = self.inner.repo.get(id).await?;
        let code = record.error.as_ref().map_or("", |e| e.code.as_str());
        if !settings.auto_retry || !is_retryable(code) || record.retry_count >= settings.max_retries
        {
            return Ok(());
        }
        let attempt = record.retry_count + 1;
        let delay = backoff_secs(&settings, attempt, jitter());
        let at = Utc::now() + chrono::Duration::seconds(i64::try_from(delay).unwrap_or(i64::MAX));
        self.inner
            .repo
            .plan_retry(id, attempt, settings.max_retries, at)
            .await?;
        tracing::info!(%id, attempt, delay, code, "automatic retry planned");
        Ok(())
    }

    /// One automation pass. Runs every 15 s; tests call it directly.
    pub async fn automation_tick(&self, now: DateTime<Utc>) -> Result<()> {
        let settings = self.automation_settings().await?;
        let online = !settings.pause_when_offline || self.system().online();
        let was_online = std::mem::replace(&mut lock(&self.inner.automation).online, online);

        // Network: hold everything while offline, release when back.
        if online && !was_online {
            tracing::info!("network is back; resuming downloads");
            self.release(HoldReason::Offline, "network is back").await?;
        } else if !online {
            if was_online {
                tracing::info!("network lost; holding downloads");
            }
            self.hold_active(|_| true, HoldReason::Offline, OFFLINE_NOTE.into())
                .await?;
        }

        // Scheduled starts that are due.
        for id in self.inner.repo.due_scheduled(now).await? {
            self.release_one(id, "scheduled start").await?;
        }

        // Automatic retries (not while offline: they'd just fail again).
        if online {
            for id in self.inner.repo.due_retries(now).await? {
                self.auto_retry(id).await?;
            }
        }

        self.check_disk(&settings).await?;
        self.apply_bandwidth(now.with_timezone(&Local).naive_local())
            .await?;
        lock(&self.inner.automation).checked_at = Some(now);
        self.emit_status(now).await
    }

    async fn check_disk(&self, settings: &AutomationSettings) -> Result<()> {
        let threshold = settings.low_disk_bytes();
        let records = self.inner.repo.list().await?;
        let active = |s: TaskStatus| {
            matches!(
                s,
                TaskStatus::Queued | TaskStatus::Extracting | TaskStatus::Downloading
            )
        };
        let dirs = unique_dirs(
            records
                .iter()
                .filter(|r| active(r.status) || r.hold_reason == Some(HoldReason::LowDisk))
                .map(|r| r.destination_dir.clone()),
        );
        let system = self.system();
        let mut warnings = Vec::new();
        for dir in dirs {
            let Some(free) = system.free_space(&dir) else {
                continue;
            };
            #[allow(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss
            )]
            let release_at = (threshold as f64 * DISK_HEADROOM) as u64;
            if threshold > 0 && free < threshold {
                warnings.push(DiskWarning {
                    path: dir.display().to_string(),
                    free_bytes: free,
                    threshold_bytes: threshold,
                });
                self.hold_active(
                    |r| r.destination_dir == dir,
                    HoldReason::LowDisk,
                    low_disk_note(free),
                )
                .await?;
            } else if threshold == 0 || free >= release_at {
                let held: Vec<_> = records
                    .iter()
                    .filter(|r| {
                        r.hold_reason == Some(HoldReason::LowDisk) && r.destination_dir == dir
                    })
                    .map(|r| r.id)
                    .collect();
                for id in held {
                    self.release_one(id, "disk space available").await?;
                }
            }
        }
        lock(&self.inner.automation).low_disk = warnings;
        Ok(())
    }

    /// Applies the tightest active bandwidth schedule (or removes it).
    async fn apply_bandwidth(&self, now: chrono::NaiveDateTime) -> Result<()> {
        let schedules = self.inner.rules.schedules().await?;
        let wanted = active_limit(&schedules, now);
        let current = lock(&self.inner.automation).schedule_limit.clone();
        if wanted.as_ref().map(|w| w.0) == current.as_ref().map(|c| c.0) {
            if wanted != current {
                lock(&self.inner.automation).schedule_limit = wanted;
            }
            return Ok(());
        }
        let settings = self.engine_settings().await?;
        let effective = effective_limit(
            settings.max_overall_download_limit_bps,
            wanted.as_ref().map(|w| w.0),
        );
        let applied = crate::engine_settings::EngineSettings {
            max_overall_download_limit_bps: effective,
            ..settings
        };
        for engine in &self.inner.engines {
            match engine.apply_settings(&applied).await {
                Ok(()) | Err(EngineError::Unavailable(_)) => {}
                Err(e) => return Err(e.into()),
            }
        }
        tracing::info!(limit = effective, schedule = ?wanted.as_ref().map(|w| &w.1), "bandwidth limit changed");
        lock(&self.inner.automation).schedule_limit = wanted;
        Ok(())
    }

    /// The global limit to apply given the user's setting (0 = unlimited)
    /// and any active schedule.
    pub(super) fn scheduled_limit(&self) -> Option<u64> {
        lock(&self.inner.automation)
            .schedule_limit
            .as_ref()
            .map(|s| s.0)
    }

    async fn build_status(&self, now: DateTime<Utc>) -> Result<AutomationStatus> {
        let records = self.inner.repo.list().await?;
        let a = lock(&self.inner.automation);
        Ok(AutomationStatus {
            online: a.online,
            low_disk: a.low_disk.clone(),
            schedule_limit_bps: a.schedule_limit.as_ref().map(|s| s.0),
            active_schedule: a.schedule_limit.as_ref().map(|s| s.1.clone()),
            recovered_after_crash: a.recovered_after_crash,
            recovered_downloads: a.recovered_downloads,
            scheduled: u32::try_from(
                records
                    .iter()
                    .filter(|r| r.hold_reason == Some(HoldReason::Schedule))
                    .count(),
            )
            .unwrap_or(0),
            retrying: u32::try_from(
                records
                    .iter()
                    .filter(|r| r.status == TaskStatus::Failed && r.next_retry_at.is_some())
                    .count(),
            )
            .unwrap_or(0),
            checked_at: a.checked_at.or(Some(now)),
        })
    }

    async fn emit_status(&self, now: DateTime<Utc>) -> Result<()> {
        let status = self.build_status(now).await?;
        let changed = {
            let mut a = lock(&self.inner.automation);
            let same = a.last_status.as_ref().is_some_and(|s| {
                AutomationStatus {
                    checked_at: None,
                    ..s.clone()
                } == AutomationStatus {
                    checked_at: None,
                    ..status.clone()
                }
            });
            a.last_status = Some(status.clone());
            !same
        };
        if changed {
            let _ = self
                .inner
                .events
                .send(ManagerEvent::Automation(Box::new(status)));
        }
        Ok(())
    }

    /// Pauses matching active downloads with an automation reason.
    async fn hold_active(
        &self,
        matches: impl Fn(&crate::repository::DownloadRecord) -> bool,
        reason: HoldReason,
        note: String,
    ) -> Result<()> {
        let _guard = self.inner.ops.lock().await;
        let records = self.inner.repo.list().await?;
        for r in records.iter().filter(|r| {
            matches!(
                r.status,
                TaskStatus::Queued | TaskStatus::Extracting | TaskStatus::Downloading
            ) && matches(r)
        }) {
            if let Some(engine_ref) = &r.engine_ref {
                match self.engine(r.engine)?.pause(engine_ref).await {
                    Ok(()) | Err(EngineError::NotFound(_) | EngineError::Unavailable(_)) => {}
                    Err(e) => {
                        tracing::warn!(id = %r.id, error = %e, "couldn't hold download");
                        continue;
                    }
                }
                self.sync_progress(r.engine, r.id, engine_ref).await;
            }
            let ctx = Transition {
                hold: Some(reason),
                note: Some(note.clone()),
                detail: Some(format!("held: {}", reason.as_str())),
                ..Transition::default()
            };
            self.inner
                .repo
                .transition(r.id, TaskStatus::Paused, &ctx)
                .await?;
            lock(&self.inner.live).remove(&r.id);
            self.publish(r.id).await?;
        }
        Ok(())
    }

    /// Resumes everything automation held for `reason`.
    async fn release(&self, reason: HoldReason, why: &str) -> Result<()> {
        for id in self.inner.repo.held(reason).await? {
            self.release_one(id, why).await?;
        }
        Ok(())
    }

    async fn release_one(&self, id: DownloadId, why: &str) -> Result<()> {
        let _guard = self.inner.ops.lock().await;
        let record = self.inner.repo.get(id).await?;
        if record.status != TaskStatus::Paused || record.hold_reason.is_none() {
            return Ok(());
        }
        if let Err(e) = self.resume_with(id, &format!("resumed: {why}")).await {
            tracing::warn!(%id, error = %e, "couldn't release held download");
            return Ok(());
        }
        self.publish(id).await?;
        Ok(())
    }

    async fn auto_retry(&self, id: DownloadId) -> Result<()> {
        let _guard = self.inner.ops.lock().await;
        let record = self.inner.repo.get(id).await?;
        if record.status != TaskStatus::Failed || record.next_retry_at.is_none() {
            return Ok(());
        }
        let ctx = Transition {
            detail: Some(format!("automatic retry {}", record.retry_count)),
            ..Transition::default()
        };
        self.inner
            .repo
            .transition(id, TaskStatus::Queued, &ctx)
            .await?;
        let result = self.submit_record(&record, false).await;
        self.after_submit(id, result).await?;
        self.publish(id).await?;
        Ok(())
    }

    /// Runs the tick every 15 s until shutdown.
    pub(super) async fn run_automation_loop(self) {
        let mut shutdown = self.inner.shutdown.subscribe();
        // Let engines start first.
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(2)) => {}
            _ = shutdown.changed() => return,
        }
        let mut ticker = tokio::time::interval(TICK);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = ticker.tick() => {}
                _ = shutdown.changed() => break,
            }
            if let Err(e) = self.automation_tick(Utc::now()).await {
                tracing::warn!(error = %e, "automation pass failed");
            }
        }
    }
}

const OFFLINE_NOTE: &str = "Waiting for the network to come back.";

fn low_disk_note(free: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let mib = free as f64 / (1024.0 * 1024.0);
    format!("Waiting for free disk space ({mib:.0} MB left).")
}

/// User limit (0 = unlimited) combined with a schedule limit.
#[must_use]
pub fn effective_limit(user: u64, schedule: Option<u64>) -> u64 {
    match (user, schedule) {
        (0, Some(s)) => s,
        (u, Some(s)) => u.min(s),
        (u, None) => u,
    }
}

/// The category rules see for a new download (from the file type; media by
/// what's being downloaded), refined by title and site hints.
fn request_category(req: &AddDownloadRequest, extension: Option<&str>, url: &str) -> Category {
    let title = req
        .media_info
        .as_ref()
        .and_then(|m| m.title.clone())
        .unwrap_or_default();
    let probe = req.media.as_ref().map(|m| {
        let audio_only = m.audio_format.is_some() || m.format.starts_with("ba");
        crate::library::ProbeInfo {
            video: (!audio_only).then(crate::library::VideoStream::default),
            audio_codec: Some(String::new()),
            ..crate::library::ProbeInfo::default()
        }
    });
    categorize(&CategoryInput {
        extension: if req.media.is_some() { None } else { extension },
        probe: probe.as_ref(),
        title: &title,
        url,
        page_url: req.page_url.as_deref(),
        extractor: req.media_info.as_ref().and_then(|m| m.extractor.as_deref()),
        playlist_title: None,
        origin: req.origin,
    })
}
