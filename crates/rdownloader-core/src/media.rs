//! Media extraction: what a page offers (formats, subtitles, playlists) and
//! what the user chose. Engine-neutral; the yt-dlp adapter fills these in.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use url::Url;

use crate::validation::ValidationError;

/// Everything known about a media URL before downloading it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MediaExtractionResult {
    pub title: String,
    pub thumbnail: Option<String>,
    /// Seconds.
    pub duration: Option<f64>,
    pub webpage_url: String,
    pub extractor: String,
    pub uploader: Option<String>,
    pub formats: Vec<MediaFormat>,
    pub subtitles: Vec<SubtitleTrack>,
    pub playlist: Option<PlaylistInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FormatKind {
    /// Video and audio in one file.
    Muxed,
    VideoOnly,
    AudioOnly,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MediaFormat {
    /// yt-dlp format id (`137`, `140`, `hls-720p`…).
    pub id: String,
    pub kind: FormatKind,
    pub ext: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    /// Average bitrate in kbit/s.
    pub tbr: Option<f64>,
    /// Exact size when known, otherwise an estimate.
    #[ts(type = "number | null")]
    pub filesize: Option<u64>,
    pub filesize_is_estimate: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SubtitleTrack {
    pub language: String,
    pub name: Option<String>,
    /// Auto-generated captions rather than uploaded subtitles.
    pub automatic: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistInfo {
    pub title: String,
    pub count: u32,
    pub entries: Vec<PlaylistEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistEntry {
    pub id: String,
    pub url: String,
    pub title: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
}

/// Conversion target for audio-only downloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AudioFormat {
    /// Keep the original audio stream (no re-encode).
    Original,
    Mp3,
    M4a,
    Opus,
    Flac,
    Wav,
}

impl AudioFormat {
    /// yt-dlp `--audio-format` value.
    #[must_use]
    pub const fn ytdlp_name(self) -> &'static str {
        match self {
            Self::Original => "best",
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Opus => "opus",
            Self::Flac => "flac",
            Self::Wav => "wav",
        }
    }
}

/// What to download from an extracted page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MediaSelection {
    /// yt-dlp format selector, e.g. `137+140`, `bv*+ba/b`, `ba`.
    pub format: String,
    /// Set for audio-only downloads.
    #[serde(default)]
    #[ts(optional)]
    pub audio_format: Option<AudioFormat>,
    /// Subtitle languages to save next to the file.
    #[serde(default)]
    pub subtitles: Vec<String>,
}

/// Display metadata the client already has from extraction.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MediaInfo {
    #[serde(default)]
    #[ts(optional)]
    pub title: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub duration: Option<f64>,
    #[serde(default)]
    #[ts(optional)]
    pub extractor: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub width: Option<u32>,
    #[serde(default)]
    #[ts(optional)]
    pub height: Option<u32>,
    #[serde(default)]
    #[ts(optional)]
    pub vcodec: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub acodec: Option<String>,
}

impl MediaSelection {
    /// Only plain format selectors and language codes ever reach yt-dlp.
    pub fn validate(&self) -> Result<(), ValidationError> {
        let format_ok = (1..=200).contains(&self.format.len())
            && !self.format.starts_with('-')
            && self
                .format
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+_-/.[]<>=*:,!?^$~".contains(c));
        if !format_ok {
            return Err(ValidationError::Media(format!(
                "format selector {:?} isn't allowed",
                self.format
            )));
        }
        if self.subtitles.len() > 20 {
            return Err(ValidationError::Media("too many subtitle languages".into()));
        }
        for lang in &self.subtitles {
            let ok = (1..=20).contains(&lang.len())
                && !lang.starts_with('-')
                && lang
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            if !ok {
                return Err(ValidationError::Media(format!(
                    "subtitle language {lang:?} isn't allowed"
                )));
            }
        }
        Ok(())
    }
}

impl MediaInfo {
    /// Trims display metadata to sane sizes; drops non-http thumbnails.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        let clip = |s: Option<String>, max: usize| {
            s.map(|v| v.chars().take(max).collect::<String>())
                .filter(|v| !v.trim().is_empty())
        };
        self.title = clip(self.title, 500);
        self.extractor = clip(self.extractor, 100);
        self.vcodec = clip(self.vcodec, 50);
        self.acodec = clip(self.acodec, 50);
        self.thumbnail = self
            .thumbnail
            .filter(|t| t.len() <= 4096 && (t.starts_with("https://") || t.starts_with("http://")));
        self.duration = self.duration.filter(|d| d.is_finite() && *d >= 0.0);
        self
    }
}

/// Why extraction failed, in categories the UI can explain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ExtractionErrorKind {
    Unsupported,
    LoginRequired,
    GeoRestricted,
    Drm,
    Live,
    Network,
    ExtractorOutdated,
    Unavailable,
    Timeout,
    ToolMissing,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
#[error("{message}")]
pub struct ExtractionError {
    pub kind: ExtractionErrorKind,
    pub message: String,
}

impl ExtractionError {
    #[must_use]
    pub fn new(kind: ExtractionErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// Reads what a media page offers without downloading it.
#[async_trait]
pub trait MediaExtractor: Send + Sync + 'static {
    async fn extract(&self, url: &Url) -> Result<MediaExtractionResult, ExtractionError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sel(format: &str, subs: &[&str]) -> MediaSelection {
        MediaSelection {
            format: format.into(),
            audio_format: None,
            subtitles: subs.iter().map(|s| (*s).to_string()).collect(),
        }
    }

    #[test]
    fn accepts_ordinary_format_selectors() {
        for f in [
            "137+140",
            "bv*+ba/b",
            "ba",
            "best",
            "hls-720p",
            "bv[height<=1080]+ba",
        ] {
            sel(f, &["en", "pt-BR"]).validate().unwrap();
        }
    }

    #[test]
    fn rejects_option_like_or_odd_selectors() {
        for f in ["", "-f", "--exec=rm", "a b", "137;rm", "$(x)", "`x`", "a|b"] {
            assert!(sel(f, &[]).validate().is_err(), "{f:?} accepted");
        }
        assert!(sel("best", &["--write"]).validate().is_err());
        assert!(sel("best", &["en us"]).validate().is_err());
    }

    #[test]
    fn sanitizes_display_metadata() {
        let info = MediaInfo {
            title: Some("t".repeat(900)),
            thumbnail: Some("javascript:alert(1)".into()),
            duration: Some(f64::NAN),
            ..MediaInfo::default()
        }
        .sanitized();
        assert_eq!(info.title.unwrap().len(), 500);
        assert_eq!(info.thumbnail, None);
        assert_eq!(info.duration, None);
    }
}
