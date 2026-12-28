//! yt-dlp adapter for RDownloader.
//!
//! - [`tools`] finds `yt-dlp` and `ffmpeg`.
//! - [`extract`] reads a page (`yt-dlp -J`) into a `MediaExtractionResult`
//!   and classifies failures.
//! - [`args`] builds download command lines (never through a shell).
//! - [`progress`] parses yt-dlp's machine-readable progress lines.
//! - [`engine`] runs download jobs and implements `DownloadEngine`.
//!
//! Every invocation passes `--ignore-config`, so a user's yt-dlp config
//! (which could add `--exec`, for example) can't change behaviour, and puts
//! the URL after `--`, so it can never be read as an option.

pub mod args;
pub mod engine;
pub mod extract;
pub mod progress;
pub mod tools;

pub use engine::{YtDlpConfig, YtDlpEngine};
