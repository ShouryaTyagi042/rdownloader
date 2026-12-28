//! The media library: every completed download, with metadata read from the
//! file (ffprobe), a thumbnail, a category, and hashes for duplicate
//! detection. Processing runs on background workers ([`service`]).

pub mod categorize;
pub mod hash;
pub mod organize;
pub mod repo;
pub mod service;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::download::DownloadId;
use crate::validation::ValidationError;

pub use service::{LibraryEvent, LibraryService};

/// Settings key for [`LibrarySettings`].
pub const LIBRARY_SETTINGS_KEY: &str = "library.settings";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Category {
    Video,
    Audio,
    Podcast,
    Course,
    Image,
    Document,
    Other,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Self::Video,
        Self::Audio,
        Self::Podcast,
        Self::Course,
        Self::Image,
        Self::Document,
        Self::Other,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Podcast => "podcast",
            Self::Course => "course",
            Self::Image => "image",
            Self::Document => "document",
            Self::Other => "other",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ProcessingStatus {
    /// Waiting for (or in) a library worker.
    Pending,
    Ready,
    Failed,
}

impl ProcessingStatus {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Failed => "failed",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Self {
        match s {
            "ready" => Self::Ready,
            "failed" => Self::Failed,
            _ => Self::Pending,
        }
    }
}

/// One library entry (a completed download) as the UI sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibraryItem {
    /// The download's id.
    #[ts(type = "string")]
    pub id: DownloadId,
    pub title: String,
    pub filename: String,
    pub file_path: Option<String>,
    pub source_url: String,
    pub extractor: Option<String>,
    pub category: Category,
    /// The category was chosen by the user.
    pub category_overridden: bool,
    pub status: ProcessingStatus,
    pub error: Option<String>,
    pub missing: bool,
    #[ts(type = "number | null")]
    pub size_bytes: Option<u64>,
    /// Container format reported by ffprobe (e.g. "mov,mp4,m4a").
    pub container: Option<String>,
    /// Seconds.
    pub duration: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    #[ts(type = "number | null")]
    pub bitrate: Option<u64>,
    pub has_thumbnail: bool,
    /// Other library items with identical content.
    pub duplicate_count: u32,
    pub added_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LibrarySort {
    #[default]
    Recent,
    Title,
    Size,
    Duration,
}

impl LibrarySort {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Title => "title",
            Self::Size => "size",
            Self::Duration => "duration",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct LibraryQuery {
    /// Words matched against titles and file names (prefix match).
    #[ts(optional)]
    pub search: Option<String>,
    #[ts(optional)]
    pub category: Option<Category>,
    /// Only items that have a duplicate.
    #[ts(optional)]
    pub duplicates_only: Option<bool>,
    #[ts(optional)]
    pub sort: Option<LibrarySort>,
    /// At most 1000; default 500.
    #[ts(optional)]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CategoryCounts {
    pub all: u32,
    pub video: u32,
    pub audio: u32,
    pub podcast: u32,
    pub course: u32,
    pub image: u32,
    pub document: u32,
    pub other: u32,
    pub duplicates: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LibraryPage {
    pub items: Vec<LibraryItem>,
    /// Matches before `limit`.
    pub total: u32,
    /// Per-category counts for the current search.
    pub counts: CategoryCounts,
    /// The latest additions, regardless of filters.
    pub recent: Vec<LibraryItem>,
    /// Items still waiting for processing.
    pub pending: u32,
    /// ffprobe/ffmpeg were found (metadata and thumbnails depend on them).
    pub tools_available: bool,
}

/// Where files of each category are moved when organising is on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct LibrarySettings {
    /// Move newly completed downloads into their category's folder.
    pub organize_by_category: bool,
    /// Category → absolute folder. Categories without a folder stay put.
    pub folders: BTreeMap<Category, String>,
}

impl LibrarySettings {
    pub fn validate(&self) -> Result<(), ValidationError> {
        for (category, folder) in &self.folders {
            let path = Path::new(folder.trim());
            if folder.trim().is_empty() || !path.is_absolute() {
                return Err(ValidationError::Destination(format!(
                    "the {} folder must be an absolute path",
                    category.as_str()
                )));
            }
            if path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err(ValidationError::Destination(format!(
                    "the {} folder must not contain ..",
                    category.as_str()
                )));
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn folder_for(&self, category: Category) -> Option<PathBuf> {
        if !self.organize_by_category {
            return None;
        }
        self.folders
            .get(&category)
            .map(|f| PathBuf::from(f.trim()))
            .filter(|p| p.is_absolute())
    }
}

/// What ffprobe reports about a file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProbeInfo {
    pub container: Option<String>,
    pub duration: Option<f64>,
    pub bitrate: Option<u64>,
    /// A real video stream (not cover art).
    pub video: Option<VideoStream>,
    pub audio_codec: Option<String>,
    /// Embedded cover art (audio files).
    pub has_cover: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VideoStream {
    pub codec: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProbeError {
    #[error("ffprobe/ffmpeg not found")]
    ToolMissing,
    #[error("{0}")]
    Failed(String),
}

/// Reads media files. Implemented with ffprobe/ffmpeg in
/// `rdownloader-media`; tests use fakes.
#[async_trait]
pub trait MediaProber: Send + Sync {
    /// Whether the tools exist on this machine.
    fn available(&self) -> bool;
    async fn probe(&self, path: &Path) -> Result<ProbeInfo, ProbeError>;
    /// Writes a JPEG thumbnail (about 320 px wide) taken `at` seconds in.
    async fn thumbnail(&self, path: &Path, at: f64, out: &Path) -> Result<(), ProbeError>;
}
