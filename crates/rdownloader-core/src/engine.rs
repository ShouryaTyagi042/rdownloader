//! The contract every download engine implements.
//!
//! The manager talks only to [`DownloadEngine`]; aria2 and yt-dlp adapters
//! live in their own crates and are injected at startup.

use std::path::PathBuf;

use async_trait::async_trait;
use serde::Serialize;
use ts_rs::TS;
use url::Url;

use crate::download::{Checksum, DownloadError, GlobalStats, HttpHeader, QueuePosition};
use crate::engine_settings::EngineSettings;

/// Which engine owns a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EngineKind {
    Aria2,
    YtDlp,
}

impl EngineKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Aria2 => "aria2",
            Self::YtDlp => "ytdlp",
        }
    }
}

/// An engine's own identifier for a download (an aria2 GID, for example).
/// Never leaves the backend.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EngineRef(pub String);

impl EngineRef {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Everything an engine needs to start a download. Already validated.
#[derive(Debug, Clone)]
pub struct EngineAddRequest {
    /// Chosen by the engine's [`DownloadEngine::new_ref`] and persisted by the
    /// manager *before* the engine sees the request, so every engine event
    /// maps to a known download.
    pub engine_ref: EngineRef,
    pub url: Url,
    pub destination_dir: PathBuf,
    pub filename: Option<String>,
    pub headers: Vec<HttpHeader>,
    pub checksum: Option<Checksum>,
    pub start_paused: bool,
    pub connections: Option<u32>,
    pub speed_limit_bps: Option<u64>,
    /// Media downloads: what to fetch (format, audio conversion, subtitles).
    pub media: Option<crate::media::MediaSelection>,
}

/// The engine's view of a download's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineTaskState {
    Waiting,
    Active,
    Paused,
    Complete,
    Error,
    Removed,
}

/// Point-in-time engine status for one download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineSnapshot {
    pub engine_ref: EngineRef,
    pub state: EngineTaskState,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub speed_bps: u64,
    pub connections: u32,
    pub file_path: Option<PathBuf>,
    pub error: Option<DownloadError>,
}

/// Lifecycle notifications an engine pushes for a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineTaskEvent {
    /// Reading the page / resolving formats before bytes flow (yt-dlp).
    Extracting,
    Started,
    /// Post-processing: merging streams, converting audio (yt-dlp + FFmpeg).
    Processing,
    Paused,
    Stopped,
    Completed,
    Failed,
}

/// Health of an engine process, shown in the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "state", rename_all = "camelCase")]
#[ts(export)]
pub enum EngineHealth {
    Starting,
    Running { version: String },
    Restarting { attempt: u32, reason: String },
    Unavailable { reason: String },
    Stopped,
}

/// Everything an engine reports back to the manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    Task {
        engine_ref: EngineRef,
        event: EngineTaskEvent,
    },
    Health(EngineHealth),
    /// The engine (re)started and has no downloads. The manager resubmits
    /// unfinished downloads.
    Ready,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    #[error("download engine unavailable: {0}")]
    Unavailable(String),
    #[error("engine has no download {0}")]
    NotFound(String),
    #[error("engine rejected the request: {0}")]
    Rejected(String),
    #[error("engine communication failed: {0}")]
    Communication(String),
}

#[async_trait]
pub trait DownloadEngine: Send + Sync + 'static {
    fn kind(&self) -> EngineKind;

    /// A fresh engine identifier for a new download.
    fn new_ref(&self) -> EngineRef;

    async fn add(&self, request: EngineAddRequest) -> Result<(), EngineError>;
    async fn pause(&self, engine_ref: &EngineRef) -> Result<(), EngineError>;
    async fn resume(&self, engine_ref: &EngineRef) -> Result<(), EngineError>;
    async fn cancel(&self, engine_ref: &EngineRef) -> Result<(), EngineError>;
    /// Moves a waiting download to the front or back of the engine's queue.
    async fn reposition(
        &self,
        engine_ref: &EngineRef,
        position: QueuePosition,
    ) -> Result<(), EngineError>;
    /// Drops the engine's record of a finished download so its ref can be reused (retry).
    async fn forget(&self, engine_ref: &EngineRef) -> Result<(), EngineError>;
    async fn status(&self, engine_ref: &EngineRef) -> Result<EngineSnapshot, EngineError>;
    /// Snapshots of every actively transferring download.
    async fn active(&self) -> Result<Vec<EngineSnapshot>, EngineError>;
    async fn global_stats(&self) -> Result<GlobalStats, EngineError>;
    async fn apply_settings(&self, settings: &EngineSettings) -> Result<(), EngineError>;
    fn health(&self) -> EngineHealth;
    /// Stops the engine gracefully so partial downloads can resume later.
    async fn shutdown(&self);
}
