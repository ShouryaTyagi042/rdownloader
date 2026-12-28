use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::validation::ValidationError;

/// Settings key under which [`EngineSettings`] is stored.
pub const ENGINE_SETTINGS_KEY: &str = "engine.settings";

/// User-configurable download engine settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct EngineSettings {
    /// Downloads transferring at once; the rest wait in the queue.
    pub max_concurrent_downloads: u32,
    /// Connections per download (aria2 `split`).
    pub connections_per_download: u32,
    /// Connections to one server (aria2 `max-connection-per-server`, at most 16).
    pub max_connections_per_server: u32,
    /// Smallest segment worth its own connection, in MiB.
    pub min_split_size_mib: u32,
    /// Global speed limit in bytes per second; 0 means unlimited.
    #[ts(type = "number")]
    pub max_overall_download_limit_bps: u64,
    /// Attempts per download; 0 means unlimited.
    pub max_tries: u32,
    /// Seconds to wait between attempts.
    pub retry_wait_secs: u32,
    /// Resume unfinished downloads when the app starts. When off, they come
    /// back paused. (A mid-session engine restart always resumes.)
    pub resume_on_startup: bool,
    /// Where downloads go when the request doesn't say. `None` = the OS
    /// Downloads folder.
    pub default_download_dir: Option<String>,
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self {
            max_concurrent_downloads: 3,
            connections_per_download: 8,
            max_connections_per_server: 8,
            min_split_size_mib: 4,
            max_overall_download_limit_bps: 0,
            max_tries: 5,
            retry_wait_secs: 10,
            resume_on_startup: true,
            default_download_dir: None,
        }
    }
}

impl EngineSettings {
    pub fn validate(&self) -> Result<(), ValidationError> {
        check_range(
            "maxConcurrentDownloads",
            self.max_concurrent_downloads,
            1,
            20,
        )?;
        check_range(
            "connectionsPerDownload",
            self.connections_per_download,
            1,
            16,
        )?;
        check_range(
            "maxConnectionsPerServer",
            self.max_connections_per_server,
            1,
            16,
        )?;
        check_range("minSplitSizeMib", self.min_split_size_mib, 1, 1024)?;
        check_range("maxTries", self.max_tries, 0, 100)?;
        check_range("retryWaitSecs", self.retry_wait_secs, 0, 600)?;
        if let Some(dir) = &self.default_download_dir {
            let path = std::path::Path::new(dir);
            if !path.is_absolute() || !path.is_dir() {
                return Err(ValidationError::Destination(dir.clone()));
            }
        }
        Ok(())
    }
}

fn check_range(field: &'static str, value: u32, min: u32, max: u32) -> Result<(), ValidationError> {
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(ValidationError::OutOfRange { field, min, max })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        EngineSettings::default().validate().unwrap();
    }

    #[test]
    fn rejects_out_of_range_values() {
        let s = EngineSettings {
            max_connections_per_server: 17,
            ..EngineSettings::default()
        };
        assert!(matches!(
            s.validate(),
            Err(ValidationError::OutOfRange {
                field: "maxConnectionsPerServer",
                ..
            })
        ));
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let s: EngineSettings = serde_json::from_str(r#"{"maxConcurrentDownloads":5}"#).unwrap();
        assert_eq!(s.max_concurrent_downloads, 5);
        assert_eq!(s.max_tries, EngineSettings::default().max_tries);
    }

    #[test]
    fn rejects_relative_download_dir() {
        let s = EngineSettings {
            default_download_dir: Some("relative/dir".into()),
            ..EngineSettings::default()
        };
        assert!(matches!(s.validate(), Err(ValidationError::Destination(_))));
    }
}
