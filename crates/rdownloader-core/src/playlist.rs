//! Playlists: stored entries, quality profiles, naming templates and batch
//! download requests/results.
//!
//! File names for playlist entries are rendered here, from a small template
//! language with app-side placeholders (`{index}`, `{title}`, `{id}`,
//! `{playlist}`), into a sanitized plain file name. yt-dlp's own template
//! language is never exposed to the user.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::download::DownloadId;
use crate::media::{AudioFormat, MediaSelection};
use crate::validation::ValidationError;

pub const PLAYLIST_DEFAULTS_KEY: &str = "playlist.defaults";
pub const DEFAULT_NAME_TEMPLATE: &str = "{index} - {title}";
const MAX_TEMPLATE_LEN: usize = 200;
const MAX_NAME_CHARS: usize = 180;
const PLACEHOLDERS: &[&str] = &["index", "title", "id", "playlist"];

/// One quality applied to every entry of a batch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum QualityProfile {
    #[default]
    Best,
    Max2160,
    Max1080,
    Max720,
    Max480,
    AudioOriginal,
    AudioMp3,
    AudioM4a,
}

impl QualityProfile {
    /// The yt-dlp selection for this profile. Height caps fall back to the
    /// best available when nothing matches, so an entry never fails just
    /// because it lacks that resolution.
    #[must_use]
    pub fn selection(self, subtitles: &[String]) -> MediaSelection {
        let capped = |h: u32| format!("bv*[height<={h}]+ba/b[height<={h}]/bv*+ba/b");
        let (format, audio_format) = match self {
            Self::Best => ("bv*+ba/b".to_owned(), None),
            Self::Max2160 => (capped(2160), None),
            Self::Max1080 => (capped(1080), None),
            Self::Max720 => (capped(720), None),
            Self::Max480 => (capped(480), None),
            Self::AudioOriginal => ("ba/b".to_owned(), Some(AudioFormat::Original)),
            Self::AudioMp3 => ("ba/b".to_owned(), Some(AudioFormat::Mp3)),
            Self::AudioM4a => ("ba/b".to_owned(), Some(AudioFormat::M4a)),
        };
        MediaSelection {
            format,
            audio_format,
            subtitles: subtitles.to_vec(),
        }
    }
}

/// Batch defaults, editable in Settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct PlaylistDefaults {
    pub profile: QualityProfile,
    pub name_template: String,
    /// Put each playlist in its own folder named after it.
    pub subfolder: bool,
    /// Skip entries already downloaded (or in progress).
    pub skip_existing: bool,
    pub subtitles: Vec<String>,
}

impl Default for PlaylistDefaults {
    fn default() -> Self {
        Self {
            profile: QualityProfile::Best,
            name_template: DEFAULT_NAME_TEMPLATE.into(),
            subfolder: true,
            skip_existing: true,
            subtitles: Vec::new(),
        }
    }
}

impl PlaylistDefaults {
    pub fn validate(&self) -> Result<(), ValidationError> {
        validate_template(&self.name_template)?;
        self.profile.selection(&self.subtitles).validate()
    }
}

/// Accepts literal text plus `{index}`, `{title}`, `{id}` and `{playlist}`.
/// No path separators, no traversal, at least one placeholder that varies
/// per entry (so entries don't overwrite each other).
pub fn validate_template(template: &str) -> Result<(), ValidationError> {
    let bad = |why: &str| Err(ValidationError::Template(format!("{template:?}: {why}")));
    if template.trim().is_empty() || template.len() > MAX_TEMPLATE_LEN {
        return bad("must be 1–200 characters");
    }
    if template.contains(['/', '\\'])
        || template.contains("..")
        || template.chars().any(char::is_control)
    {
        return bad("can't contain path separators, '..' or control characters");
    }
    let mut rest = template;
    let mut varies = false;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            return bad("has an unclosed '{'");
        };
        let name = &after[..close];
        if !PLACEHOLDERS.contains(&name) {
            return bad(&format!("unknown placeholder {{{name}}}"));
        }
        varies |= matches!(name, "index" | "title" | "id");
        rest = &after[close + 1..];
    }
    if rest.contains('}') {
        return bad("has an unmatched '}'");
    }
    if !varies {
        return bad("needs {index}, {title} or {id} so entries get different names");
    }
    Ok(())
}

/// Values available to a template.
#[derive(Debug, Clone)]
pub struct NameContext<'a> {
    /// 1-based position in the playlist.
    pub index: u32,
    pub total: u32,
    pub title: &'a str,
    pub id: &'a str,
    pub playlist: &'a str,
}

/// Renders a validated template into a safe file name (without extension).
#[must_use]
pub fn render_name(template: &str, ctx: &NameContext<'_>) -> String {
    let width = ctx.total.to_string().len().max(2);
    let rendered = template
        .replace("{index}", &format!("{:0width$}", ctx.index))
        .replace("{title}", &sanitize_component(ctx.title))
        .replace("{id}", &sanitize_component(ctx.id))
        .replace("{playlist}", &sanitize_component(ctx.playlist));
    let clean = sanitize_component(&rendered);
    if clean.is_empty() {
        format!("{:0width$}", ctx.index)
    } else {
        clean
    }
}

/// Makes text safe as one file-name component on macOS, Linux and Windows.
#[must_use]
pub fn sanitize_component(text: &str) -> String {
    let replaced: String = text
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let collapsed = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches(|c: char| c == '.' || c.is_whitespace());
    trimmed
        .chars()
        .take(MAX_NAME_CHARS)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// Why an entry wasn't queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SkipReason {
    /// This entry finished before and its file still exists.
    AlreadyDownloaded,
    /// This entry is already queued or downloading.
    InProgress,
    /// The same media was downloaded through another playlist or link.
    Duplicate,
}

impl SkipReason {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AlreadyDownloaded => "alreadyDownloaded",
            Self::InProgress => "inProgress",
            Self::Duplicate => "duplicate",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::AlreadyDownloaded, Self::InProgress, Self::Duplicate]
            .into_iter()
            .find(|r| r.as_str() == s)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistItemView {
    pub entry_id: String,
    pub position: u32,
    pub url: String,
    pub title: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub selected: bool,
    /// The download created for this entry, if any.
    pub download_id: Option<DownloadId>,
    pub skip_reason: Option<SkipReason>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistView {
    pub id: String,
    pub source_url: String,
    pub title: String,
    pub extractor: String,
    pub thumbnail: Option<String>,
    pub entry_count: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub items: Vec<PlaylistItemView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistSummary {
    pub id: String,
    pub title: String,
    pub source_url: String,
    pub thumbnail: Option<String>,
    pub entry_count: u32,
    /// Entries with a linked download.
    pub queued_count: u32,
    pub updated_at: DateTime<Utc>,
}

/// Download some or all entries of a stored playlist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistDownloadRequest {
    pub playlist_id: String,
    /// `None` downloads every entry.
    #[serde(default)]
    #[ts(optional)]
    pub entry_ids: Option<Vec<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub profile: Option<QualityProfile>,
    #[serde(default)]
    #[ts(optional)]
    pub name_template: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub subfolder: Option<bool>,
    #[serde(default)]
    #[ts(optional)]
    pub skip_existing: Option<bool>,
    #[serde(default)]
    #[ts(optional)]
    pub subtitles: Option<Vec<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub destination_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QueuedEntry {
    pub entry_id: String,
    pub download_id: DownloadId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SkippedEntry {
    pub entry_id: String,
    pub reason: SkipReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FailedEntry {
    pub entry_id: String,
    pub message: String,
}

/// Outcome of a batch: one failure never stops the rest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaylistDownloadResult {
    pub queued: Vec<QueuedEntry>,
    pub skipped: Vec<SkippedEntry>,
    pub failed: Vec<FailedEntry>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_accept_known_placeholders_and_literal_text() {
        for t in [
            "{index} - {title}",
            "{title} [{id}]",
            "{playlist} {index}",
            "Episode {index}",
        ] {
            validate_template(t).unwrap();
        }
    }

    #[test]
    fn templates_reject_paths_unknown_fields_and_constant_names() {
        for t in [
            "",
            "../{title}",
            "a/{title}",
            "a\\{title}",
            "{title",
            "{title}}",
            "{uploader}",
            "{playlist}",
            "fixed name",
            "%(title)s",
        ] {
            assert!(validate_template(t).is_err(), "{t:?} accepted");
        }
    }

    #[test]
    fn renders_zero_padded_sanitized_names() {
        let ctx = NameContext {
            index: 7,
            total: 120,
            title: "What/Is: AI?",
            id: "a1",
            playlist: "Talks 2026",
        };
        assert_eq!(render_name("{index} - {title}", &ctx), "007 - What_Is_ AI_");
        assert_eq!(render_name("{playlist} {index}", &ctx), "Talks 2026 007");
        let short = NameContext {
            total: 9,
            index: 3,
            ..ctx
        };
        assert_eq!(render_name("{index}", &short), "03");
    }

    #[test]
    fn sanitizes_traversal_and_whitespace() {
        assert_eq!(sanitize_component("  ..hidden..  "), "hidden");
        assert_eq!(sanitize_component("a\nb\tc"), "a b c");
        assert_eq!(sanitize_component(&"x".repeat(400)).len(), MAX_NAME_CHARS);
    }

    #[test]
    fn profiles_map_to_validated_selections() {
        for p in [
            QualityProfile::Best,
            QualityProfile::Max2160,
            QualityProfile::Max1080,
            QualityProfile::Max720,
            QualityProfile::Max480,
            QualityProfile::AudioOriginal,
            QualityProfile::AudioMp3,
            QualityProfile::AudioM4a,
        ] {
            p.selection(&["en".into()]).validate().unwrap();
        }
        assert_eq!(
            QualityProfile::Max720.selection(&[]).format,
            "bv*[height<=720]+ba/b[height<=720]/bv*+ba/b"
        );
        assert_eq!(
            QualityProfile::AudioMp3.selection(&[]).audio_format,
            Some(AudioFormat::Mp3)
        );
    }

    #[test]
    fn defaults_are_valid() {
        PlaylistDefaults::default().validate().unwrap();
    }
}
