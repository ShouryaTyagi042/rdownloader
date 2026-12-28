//! Smart download management: rules, bandwidth schedules, automatic
//! retries, holds for offline / low-disk / scheduled downloads, and the
//! system checks behind them. The manager drives it from a periodic tick
//! (`manager::automation`).

pub mod filename;
pub mod repo;
pub mod rules;
pub mod system;

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::validation::ValidationError;

pub use rules::{
    BandwidthSchedule, DownloadRule, RuleActions, RuleConditions, RuleDecision, RuleInput,
    RulePriority,
};
pub use system::{OsSystemProbe, SystemProbe};

/// Settings key for [`AutomationSettings`].
pub const AUTOMATION_SETTINGS_KEY: &str = "automation.settings";

// A settings form: independent on/off switches are the point.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct AutomationSettings {
    /// Refuse to add a link that's already downloaded or in progress
    /// (the user can still choose "download anyway").
    pub prevent_duplicates: bool,
    /// Retry failed downloads with exponential backoff.
    pub auto_retry: bool,
    /// Automatic retries per download.
    pub max_retries: u32,
    /// First delay; doubles each attempt (with ±20% jitter).
    pub retry_base_secs: u32,
    /// Longest delay between attempts.
    pub retry_max_secs: u32,
    /// Pause downloads while the computer is offline; resume when back.
    pub pause_when_offline: bool,
    /// Pause downloads when their disk has less free space than this (MiB).
    pub low_disk_mib: u32,
    /// Single downloads you start jump ahead of queued playlist batches.
    pub prioritize_single_downloads: bool,
}

impl Default for AutomationSettings {
    fn default() -> Self {
        Self {
            prevent_duplicates: true,
            auto_retry: true,
            max_retries: 5,
            retry_base_secs: 30,
            retry_max_secs: 1800,
            pause_when_offline: true,
            low_disk_mib: 1024,
            prioritize_single_downloads: true,
        }
    }
}

impl AutomationSettings {
    pub fn validate(&self) -> Result<(), ValidationError> {
        let check = |name: &str, v: u32, min: u32, max: u32| {
            if (min..=max).contains(&v) {
                Ok(())
            } else {
                Err(ValidationError::Setting(format!(
                    "{name} must be between {min} and {max}"
                )))
            }
        };
        check("maxRetries", self.max_retries, 0, 50)?;
        check("retryBaseSecs", self.retry_base_secs, 1, 3600)?;
        check("retryMaxSecs", self.retry_max_secs, 1, 86_400)?;
        check("lowDiskMib", self.low_disk_mib, 0, 1_048_576)?;
        if self.retry_max_secs < self.retry_base_secs {
            return Err(ValidationError::Setting(
                "retryMaxSecs must be at least retryBaseSecs".into(),
            ));
        }
        Ok(())
    }

    #[must_use]
    pub fn low_disk_bytes(&self) -> u64 {
        u64::from(self.low_disk_mib) * 1024 * 1024
    }
}

/// Delay before automatic retry number `attempt` (1-based): base × 2^(n−1),
/// capped, then scaled by `jitter` (expected in 0.8..=1.2).
#[must_use]
pub fn backoff_secs(settings: &AutomationSettings, attempt: u32, jitter: f64) -> u64 {
    let exp = attempt.saturating_sub(1).min(30);
    let raw = u64::from(settings.retry_base_secs).saturating_mul(1_u64 << exp);
    let capped = raw.min(u64::from(settings.retry_max_secs));
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let scaled = (capped as f64 * jitter.clamp(0.5, 1.5)).round() as u64;
    scaled.max(1)
}

/// Whether a failure is worth retrying automatically (network trouble,
/// timeouts, server overload) as opposed to permanent errors (404, disk
/// full, unsupported site).
#[must_use]
pub fn is_retryable(code: &str) -> bool {
    match code.split_once(':') {
        // aria2 exit codes: 1 unknown, 2 timeout, 6 network problem,
        // 19 name resolution, 22 bad HTTP response (5xx), 29 server overload.
        Some(("aria2", n)) => matches!(n, "1" | "2" | "6" | "19" | "22" | "29"),
        Some(("ytdlp", kind)) => matches!(kind, "network" | "timeout"),
        _ => matches!(code, "engine-error" | "engine-unavailable"),
    }
}

/// Free space below the threshold on one folder's disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiskWarning {
    pub path: String,
    #[ts(type = "number")]
    pub free_bytes: u64,
    #[ts(type = "number")]
    pub threshold_bytes: u64,
}

/// What automation is doing right now (shown as banners in Downloads).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AutomationStatus {
    pub online: bool,
    pub low_disk: Vec<DiskWarning>,
    /// Speed limit from an active bandwidth schedule (bytes/s).
    #[ts(type = "number | null")]
    pub schedule_limit_bps: Option<u64>,
    pub active_schedule: Option<String>,
    /// The app didn't shut down cleanly last time and recovered.
    pub recovered_after_crash: bool,
    pub recovered_downloads: u32,
    /// Downloads waiting for their scheduled start.
    pub scheduled: u32,
    /// Failed downloads with an automatic retry planned.
    pub retrying: u32,
    pub checked_at: Option<DateTime<Utc>>,
}

/// Which folders hold active downloads (for disk checks).
#[must_use]
pub fn unique_dirs(dirs: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for d in dirs {
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_doubles_up_to_the_cap() {
        let s = AutomationSettings {
            retry_base_secs: 30,
            retry_max_secs: 300,
            ..AutomationSettings::default()
        };
        let delays: Vec<u64> = (1..=6).map(|n| backoff_secs(&s, n, 1.0)).collect();
        assert_eq!(delays, vec![30, 60, 120, 240, 300, 300]);
        assert_eq!(backoff_secs(&s, 1, 0.8), 24);
        assert_eq!(
            backoff_secs(&s, 40, 1.2),
            360,
            "no overflow on huge attempts"
        );
    }

    #[test]
    fn only_transient_errors_are_retried() {
        for code in [
            "aria2:2",
            "aria2:6",
            "aria2:19",
            "aria2:22",
            "ytdlp:network",
            "engine-unavailable",
        ] {
            assert!(is_retryable(code), "{code}");
        }
        for code in [
            "aria2:3",
            "aria2:9",
            "aria2:13",
            "ytdlp:unsupported",
            "ytdlp:drm",
            "engine-rejected",
        ] {
            assert!(!is_retryable(code), "{code}");
        }
    }

    #[test]
    fn settings_are_validated() {
        assert!(AutomationSettings::default().validate().is_ok());
        let bad = AutomationSettings {
            retry_base_secs: 600,
            retry_max_secs: 60,
            ..AutomationSettings::default()
        };
        assert!(bad.validate().is_err());
    }
}
