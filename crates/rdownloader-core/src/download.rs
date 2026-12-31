//! Download domain types shared by the manager, the repository and the UI.

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

/// Application-level identifier for a download. The UI only ever sees this,
/// never an engine's own ID (aria2 GID, yt-dlp job).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TS)]
#[ts(export, type = "string")]
pub struct DownloadId(Uuid);

impl Serialize for DownloadId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0.hyphenated())
    }
}

impl<'de> Deserialize<'de> for DownloadId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

impl DownloadId {
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for DownloadId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for DownloadId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.hyphenated().fmt(f)
    }
}

impl FromStr for DownloadId {
    type Err = uuid::Error;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Uuid::parse_str(s).map(Self)
    }
}

/// Where a download request came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DownloadOrigin {
    #[default]
    Manual,
    Extension,
    Playlist,
}

impl DownloadOrigin {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Extension => "extension",
            Self::Playlist => "playlist",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Manual, Self::Extension, Self::Playlist]
            .into_iter()
            .find(|o| o.as_str() == s)
    }
}

/// One HTTP request header to send with a download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HttpHeader {
    pub name: String,
    pub value: String,
}

/// Digest algorithms aria2 can verify.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ChecksumAlgorithm {
    #[serde(rename = "md5")]
    Md5,
    #[serde(rename = "sha-1")]
    Sha1,
    #[serde(rename = "sha-224")]
    Sha224,
    #[serde(rename = "sha-256")]
    Sha256,
    #[serde(rename = "sha-384")]
    Sha384,
    #[serde(rename = "sha-512")]
    Sha512,
}

impl ChecksumAlgorithm {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Md5 => "md5",
            Self::Sha1 => "sha-1",
            Self::Sha224 => "sha-224",
            Self::Sha256 => "sha-256",
            Self::Sha384 => "sha-384",
            Self::Sha512 => "sha-512",
        }
    }

    /// Length of the digest in hex characters.
    #[must_use]
    pub const fn hex_len(self) -> usize {
        match self {
            Self::Md5 => 32,
            Self::Sha1 => 40,
            Self::Sha224 => 56,
            Self::Sha256 => 64,
            Self::Sha384 => 96,
            Self::Sha512 => 128,
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [
            Self::Md5,
            Self::Sha1,
            Self::Sha224,
            Self::Sha256,
            Self::Sha384,
            Self::Sha512,
        ]
        .into_iter()
        .find(|a| a.as_str() == s)
    }
}

/// Expected digest of the finished file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Checksum {
    pub algorithm: ChecksumAlgorithm,
    /// Lowercase hex digest.
    pub digest: String,
}

impl Checksum {
    /// aria2's `checksum` option format: `<algorithm>=<hex>`.
    #[must_use]
    pub fn to_aria2(&self) -> String {
        format!("{}={}", self.algorithm.as_str(), self.digest)
    }

    #[must_use]
    pub fn from_aria2(s: &str) -> Option<Self> {
        let (algo, digest) = s.split_once('=')?;
        Some(Self {
            algorithm: ChecksumAlgorithm::parse(algo)?,
            digest: digest.to_owned(),
        })
    }
}

/// A request to start a download, as sent by the UI or the extension.
/// Validated by [`crate::validation::validate_request`] before use.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AddDownloadRequest {
    pub url: String,
    #[serde(default)]
    #[ts(optional)]
    pub filename: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub destination_dir: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub headers: Option<Vec<HttpHeader>>,
    #[serde(default)]
    #[ts(optional)]
    pub checksum: Option<Checksum>,
    /// Add the download paused instead of starting (or queueing) it.
    #[serde(default)]
    #[ts(optional)]
    pub start_paused: Option<bool>,
    /// Connections for this download (aria2 `split`), 1–16.
    #[serde(default)]
    #[ts(optional)]
    pub connections: Option<u32>,
    /// Per-download speed limit in bytes per second.
    #[serde(default)]
    #[ts(optional, type = "number")]
    pub speed_limit_bps: Option<u64>,
    #[serde(default)]
    #[ts(optional)]
    pub origin: Option<DownloadOrigin>,
    /// Where the download joins the queue. Defaults to the back.
    #[serde(default)]
    #[ts(optional)]
    pub queue_position: Option<QueuePosition>,
    /// Download with yt-dlp using this selection instead of fetching the URL directly.
    #[serde(default)]
    #[ts(optional)]
    pub media: Option<crate::media::MediaSelection>,
    /// Display metadata from extraction (title, thumbnail…), stored with the download.
    #[serde(default)]
    #[ts(optional)]
    pub media_info: Option<crate::media::MediaInfo>,
    /// Page the link was found on (recorded with the download, never sent).
    #[serde(default)]
    #[ts(optional)]
    pub page_url: Option<String>,
    /// Add even if the same link is already downloaded or in progress.
    #[serde(default)]
    #[ts(optional)]
    pub allow_duplicate: Option<bool>,
    /// Start at this time instead of now (held until then).
    #[serde(default)]
    #[ts(optional)]
    pub scheduled_at: Option<DateTime<Utc>>,
}

/// Direct file (aria2) or extracted media (yt-dlp).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DownloadKind {
    #[default]
    File,
    Media,
}

impl DownloadKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Media => "media",
        }
    }
}

/// A place in the download queue.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum QueuePosition {
    /// Starts as soon as a slot is free, ahead of everything waiting.
    Front,
    #[default]
    Back,
}

/// Why a download failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DownloadError {
    /// Stable machine code, e.g. `aria2:3` (resource not found) or `engine-unavailable`.
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DuplicateReason {
    /// The same link is already queued, downloading or paused.
    InProgress,
    /// The same link was downloaded and the file is still there.
    AlreadyDownloaded,
    /// A rule skips files whose name already exists in the folder.
    FileExists,
}

/// Why a download wasn't added (the user can choose "download anyway").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DuplicateInfo {
    pub reason: DuplicateReason,
    pub existing_id: Option<DownloadId>,
    pub path: Option<String>,
    pub message: String,
}

/// Why the app paused a download on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum HoldReason {
    /// Waiting for its scheduled start time.
    Schedule,
    /// Waiting for the network to come back.
    Offline,
    /// Waiting for free disk space.
    LowDisk,
}

impl HoldReason {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Schedule => "schedule",
            Self::Offline => "offline",
            Self::LowDisk => "lowDisk",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Schedule, Self::Offline, Self::LowDisk]
            .into_iter()
            .find(|h| h.as_str() == s)
    }
}

/// A planned automatic retry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RetryPlan {
    /// This will be retry number `attempt` (1-based).
    pub attempt: u32,
    pub max_attempts: u32,
    pub at: DateTime<Utc>,
}

/// Lifecycle state plus the data that only exists in that state. Serialised
/// with a `status` tag so TypeScript sees a discriminated union.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "status", rename_all = "camelCase")]
#[ts(export)]
pub enum DownloadState {
    Queued,
    Extracting,
    Downloading {
        #[serde(rename = "speedBps")]
        #[ts(type = "number")]
        speed_bps: u64,
        connections: u32,
    },
    Processing,
    Completed {
        #[serde(rename = "completedAt")]
        completed_at: DateTime<Utc>,
    },
    Paused {
        /// False when the app paused it (e.g. after a restart it could not
        /// safely resume).
        #[serde(rename = "byUser")]
        by_user: bool,
        note: Option<String>,
        /// Why automation is holding it; it resumes on its own.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        hold: Option<HoldReason>,
        #[serde(rename = "scheduledAt", skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        scheduled_at: Option<DateTime<Utc>>,
    },
    Failed {
        error: DownloadError,
        /// An automatic retry is planned.
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        retry: Option<RetryPlan>,
    },
    Cancelled,
}

/// A download as the UI sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DownloadTask {
    pub id: DownloadId,
    pub url: String,
    /// Final file name once known (requested name, or the one aria2 chose).
    pub filename: Option<String>,
    pub destination_dir: String,
    pub file_path: Option<String>,
    #[ts(type = "number | null")]
    pub total_bytes: Option<u64>,
    #[ts(type = "number")]
    pub downloaded_bytes: u64,
    pub origin: DownloadOrigin,
    pub kind: DownloadKind,
    /// Media title (media downloads).
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    /// Queue order among waiting downloads: higher starts first.
    #[ts(type = "number")]
    pub priority: i64,
    /// The download rule that shaped it (folder, speed limit…), if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rule_name: Option<String>,
    /// Web page the download came from, to get a fresh link if it fails.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub page_url: Option<String>,
    #[serde(flatten)]
    #[ts(flatten)]
    pub state: DownloadState,
}

/// Live progress for one download, pushed to the UI about once a second.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProgressUpdate {
    pub id: DownloadId,
    #[ts(type = "number")]
    pub downloaded_bytes: u64,
    #[ts(type = "number | null")]
    pub total_bytes: Option<u64>,
    #[ts(type = "number")]
    pub speed_bps: u64,
    pub connections: u32,
}

/// Engine-wide counters.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GlobalStats {
    #[ts(type = "number")]
    pub download_speed_bps: u64,
    pub active: u32,
    pub waiting: u32,
    pub stopped: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_id_round_trips_as_hyphenated_string() {
        let id = DownloadId::new();
        let parsed: DownloadId = id.to_string().parse().unwrap();
        assert_eq!(id, parsed);
        assert_eq!(id.to_string().len(), 36);
    }

    #[test]
    fn download_id_serialises_as_plain_string() {
        let id = DownloadId::new();
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, format!("\"{id}\""));
        assert_eq!(serde_json::from_str::<DownloadId>(&json).unwrap(), id);
        assert!(serde_json::from_str::<DownloadId>("\"nope\"").is_err());
    }

    #[test]
    fn checksum_aria2_format_round_trips() {
        let c = Checksum {
            algorithm: ChecksumAlgorithm::Sha256,
            digest: "ab".repeat(32),
        };
        assert_eq!(Checksum::from_aria2(&c.to_aria2()), Some(c));
        assert_eq!(Checksum::from_aria2("crc32=abcd"), None);
    }

    #[test]
    fn state_serialises_as_tagged_union() {
        let task_state = DownloadState::Downloading {
            speed_bps: 10,
            connections: 4,
        };
        let json = serde_json::to_value(&task_state).unwrap();
        assert_eq!(json["status"], "downloading");
        assert_eq!(json["speedBps"], 10);

        let paused = serde_json::to_value(DownloadState::Paused {
            by_user: true,
            note: None,
            hold: None,
            scheduled_at: None,
        })
        .unwrap();
        assert_eq!(paused["status"], "paused");
        assert_eq!(paused["byUser"], true);
    }

    #[test]
    fn request_accepts_minimal_json() {
        let req: AddDownloadRequest =
            serde_json::from_str(r#"{"url":"https://example.com/a.zip"}"#).unwrap();
        assert_eq!(req.url, "https://example.com/a.zip");
        assert!(req.filename.is_none() && req.headers.is_none());
    }
}
