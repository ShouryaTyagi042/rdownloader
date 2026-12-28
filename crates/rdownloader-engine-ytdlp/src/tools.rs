//! Locating `yt-dlp` and `ffmpeg`. macOS apps launched from Finder get a
//! minimal `PATH`, so Homebrew folders are checked explicitly.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub ytdlp: PathBuf,
    /// Needed to merge separate video/audio streams and convert audio.
    pub ffmpeg: Option<PathBuf>,
}

pub use rdownloader_core::tools::locate;
