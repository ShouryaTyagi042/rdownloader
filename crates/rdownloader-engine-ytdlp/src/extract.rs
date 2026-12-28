//! Running `yt-dlp -J` and mapping its JSON into engine-neutral types.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use rdownloader_core::media::{
    ExtractionError, ExtractionErrorKind as Kind, FormatKind, MediaExtractionResult, MediaFormat,
    PlaylistEntry, PlaylistInfo, SubtitleTrack,
};
use serde_json::Value;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::args::extract_args;

pub const EXTRACT_TIMEOUT: Duration = Duration::from_secs(90);
const MAX_JSON_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SUBTITLES: usize = 200;

/// Runs yt-dlp and returns the parsed result or a classified error.
pub async fn run(ytdlp: &Path, url: &str) -> Result<MediaExtractionResult, ExtractionError> {
    let mut child = Command::new(ytdlp)
        .args(extract_args(url))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| {
            ExtractionError::new(Kind::ToolMissing, format!("couldn't start yt-dlp: {e}"))
        })?;
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let mut stderr = child.stderr.take().expect("stderr is piped");

    let work = async {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let mut out_reader = (&mut stdout).take(MAX_JSON_BYTES);
        let mut err_reader = (&mut stderr).take(1024 * 1024);
        let (r1, r2) = tokio::join!(
            out_reader.read_to_end(&mut out),
            err_reader.read_to_end(&mut err)
        );
        r1.and(r2)
            .map_err(|e| ExtractionError::new(Kind::Failed, e.to_string()))?;
        let status = child
            .wait()
            .await
            .map_err(|e| ExtractionError::new(Kind::Failed, e.to_string()))?;
        Ok::<_, ExtractionError>((status, out, err))
    };
    let (status, out, err) = tokio::time::timeout(EXTRACT_TIMEOUT, work)
        .await
        .map_err(|_| ExtractionError::new(Kind::Timeout, "The site took too long to respond."))??;

    let stderr = String::from_utf8_lossy(&err);
    if !status.success() {
        return Err(classify(&stderr));
    }
    let json: Value = serde_json::from_slice(&out).map_err(|e| {
        ExtractionError::new(
            Kind::Failed,
            format!("yt-dlp returned unreadable data: {e}"),
        )
    })?;
    parse(&json)
}

/// Maps yt-dlp's stderr to an error category with a plain-language message.
#[must_use]
pub fn classify(stderr: &str) -> ExtractionError {
    let detail = stderr
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("ERROR:"))
        .map_or_else(
            || stderr.trim().lines().last().unwrap_or("").to_owned(),
            |l| l.trim().to_owned(),
        );
    let lower = detail.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    let (kind, text) = if has(&["unsupported url"]) {
        (
            Kind::Unsupported,
            "This site or link isn't supported for media extraction.",
        )
    } else if has(&["drm"]) {
        (
            Kind::Drm,
            "This media is protected by DRM. RDownloader doesn't bypass DRM.",
        )
    } else if has(&["is live", "live event", "premieres in", "live stream"]) {
        (Kind::Live, "Live streams can't be downloaded yet.")
    } else if has(&[
        "sign in",
        "log in",
        "login",
        "cookies",
        "members-only",
        "members only",
        "private video",
        "confirm your age",
        "age-restricted",
        "requires authentication",
        "account",
    ]) {
        (
            Kind::LoginRequired,
            "This media needs you to be signed in. RDownloader only downloads what's publicly available.",
        )
    } else if has(&[
        "your country",
        "geo restrict",
        "geo-restrict",
        "not available in your",
        "blocked it in your",
    ]) {
        (
            Kind::GeoRestricted,
            "This media isn't available in your region.",
        )
    } else if has(&[
        "unable to extract",
        "please report this issue",
        "nsig",
        "update yt-dlp",
        "signature extraction",
        "--update",
    ]) {
        (
            Kind::ExtractorOutdated,
            "yt-dlp couldn't read this page; it may need updating (brew upgrade yt-dlp).",
        )
    } else if has(&[
        "timed out",
        "getaddrinfo",
        "nodename nor servname",
        "name or service not known",
        "network is unreachable",
        "connection refused",
        "connection reset",
        "ssl",
        "http error 5",
        "temporary failure",
    ]) {
        (
            Kind::Network,
            "A network problem stopped extraction. Check your connection and try again.",
        )
    } else if has(&[
        "unavailable",
        "has been removed",
        "does not exist",
        "not found",
        "http error 404",
        "http error 410",
    ]) {
        (
            Kind::Unavailable,
            "This media is unavailable or has been removed.",
        )
    } else {
        (Kind::Failed, "yt-dlp couldn't extract this media.")
    };
    let message = if detail.is_empty() {
        text.to_owned()
    } else {
        format!("{text} ({})", truncate(&detail, 300))
    };
    ExtractionError::new(kind, message)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key)
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n >= 0.0)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn int(v: &Value, key: &str) -> Option<u64> {
    num(v, key).map(|n| n as u64)
}

/// Codec name, with yt-dlp's `"none"` meaning absent.
fn codec(v: &Value, key: &str) -> Option<String> {
    text(v, key).filter(|c| c != "none")
}

/// Maps a `yt-dlp -J` document. DRM-only and live media become errors.
pub fn parse(json: &Value) -> Result<MediaExtractionResult, ExtractionError> {
    if json.get("is_live").and_then(Value::as_bool) == Some(true)
        || text(json, "live_status").as_deref() == Some("is_live")
    {
        return Err(ExtractionError::new(
            Kind::Live,
            "Live streams can't be downloaded yet.",
        ));
    }
    let title = text(json, "title").unwrap_or_else(|| "Untitled".into());
    let webpage_url = text(json, "webpage_url")
        .or_else(|| text(json, "original_url"))
        .unwrap_or_default();
    let extractor = text(json, "extractor_key")
        .or_else(|| text(json, "extractor"))
        .unwrap_or_else(|| "generic".into());

    if text(json, "_type").as_deref() == Some("playlist") {
        let entries: Vec<PlaylistEntry> = json
            .get("entries")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |items| {
                items.iter().filter_map(playlist_entry).collect()
            });
        let count = int(json, "playlist_count")
            .and_then(|c| u32::try_from(c).ok())
            .unwrap_or_else(|| u32::try_from(entries.len()).unwrap_or(u32::MAX));
        return Ok(MediaExtractionResult {
            thumbnail: thumbnail(json).or_else(|| entries.iter().find_map(|e| e.thumbnail.clone())),
            title: title.clone(),
            duration: None,
            webpage_url,
            extractor,
            uploader: text(json, "uploader").or_else(|| text(json, "channel")),
            formats: Vec::new(),
            subtitles: Vec::new(),
            playlist: Some(PlaylistInfo {
                title,
                count,
                entries,
            }),
        });
    }

    let raw_formats = json
        .get("formats")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let drm_only = !raw_formats.is_empty()
        && raw_formats
            .iter()
            .all(|f| f.get("has_drm").and_then(Value::as_bool) == Some(true));
    if drm_only {
        return Err(ExtractionError::new(
            Kind::Drm,
            "This media is protected by DRM. RDownloader doesn't bypass DRM.",
        ));
    }
    let mut formats: Vec<MediaFormat> = raw_formats.iter().filter_map(format).collect();
    if formats.is_empty() && json.get("url").is_some() {
        // Single-format result (e.g. a direct file): yt-dlp puts it at the top level.
        formats.extend(format(json));
    }
    // Best first: tallest video, then highest bitrate.
    formats.sort_by(|a, b| {
        b.height.cmp(&a.height).then(
            b.tbr
                .partial_cmp(&a.tbr)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });

    Ok(MediaExtractionResult {
        title,
        thumbnail: thumbnail(json),
        duration: num(json, "duration"),
        webpage_url,
        extractor,
        uploader: text(json, "uploader").or_else(|| text(json, "channel")),
        formats,
        subtitles: subtitles(json),
        playlist: None,
    })
}

fn format(f: &Value) -> Option<MediaFormat> {
    if f.get("has_drm").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let ext = text(f, "ext").unwrap_or_else(|| "unknown".into());
    // Storyboards (thumbnail sprites) aren't media.
    if ext == "mhtml" || text(f, "format_note").is_some_and(|n| n.contains("storyboard")) {
        return None;
    }
    let id = text(f, "format_id")?;
    let vcodec = codec(f, "vcodec");
    let acodec = codec(f, "acodec");
    let v_none = text(f, "vcodec").as_deref() == Some("none");
    let a_none = text(f, "acodec").as_deref() == Some("none");
    let kind = match (v_none, a_none) {
        (true, false) => FormatKind::AudioOnly,
        (false, true) => FormatKind::VideoOnly,
        (true, true) => return None,
        // Unknown codecs (direct files) are assumed to carry both.
        (false, false) => FormatKind::Muxed,
    };
    let exact = int(f, "filesize");
    Some(MediaFormat {
        id,
        kind,
        ext,
        width: int(f, "width").and_then(|v| u32::try_from(v).ok()),
        height: int(f, "height").and_then(|v| u32::try_from(v).ok()),
        fps: num(f, "fps"),
        vcodec,
        acodec,
        tbr: num(f, "tbr"),
        filesize: exact.or_else(|| int(f, "filesize_approx")),
        filesize_is_estimate: exact.is_none(),
        note: text(f, "format_note"),
    })
}

fn thumbnail(v: &Value) -> Option<String> {
    text(v, "thumbnail")
        .or_else(|| {
            v.get("thumbnails")
                .and_then(Value::as_array)
                .and_then(|t| t.iter().rev().find_map(|t| text(t, "url")))
        })
        .filter(|t| t.starts_with("https://") || t.starts_with("http://"))
}

fn playlist_entry(e: &Value) -> Option<PlaylistEntry> {
    let url = text(e, "url").or_else(|| text(e, "webpage_url"))?;
    Some(PlaylistEntry {
        id: text(e, "id").unwrap_or_else(|| url.clone()),
        url,
        title: text(e, "title"),
        duration: num(e, "duration"),
        thumbnail: thumbnail(e),
    })
}

fn subtitles(json: &Value) -> Vec<SubtitleTrack> {
    let mut tracks = Vec::new();
    for (key, automatic) in [("subtitles", false), ("automatic_captions", true)] {
        let Some(map) = json.get(key).and_then(Value::as_object) else {
            continue;
        };
        let mut langs: Vec<_> = map
            .iter()
            .filter(|(lang, _)| lang.as_str() != "live_chat")
            .collect();
        langs.sort_by(|a, b| a.0.cmp(b.0));
        for (lang, formats) in langs {
            if tracks
                .iter()
                .any(|t: &SubtitleTrack| &t.language == lang && !t.automatic)
            {
                continue;
            }
            tracks.push(SubtitleTrack {
                language: lang.clone(),
                name: formats
                    .as_array()
                    .and_then(|f| f.iter().find_map(|x| text(x, "name"))),
                automatic,
            });
        }
    }
    tracks.truncate(MAX_SUBTITLES);
    tracks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Value {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn maps_a_video_with_formats_and_subtitles() {
        let r = parse(&fixture("video.json")).unwrap();
        assert_eq!(r.title, "Big Buck Bunny");
        assert_eq!(r.extractor, "Youtube");
        assert_eq!(r.duration, Some(596.0));
        assert_eq!(r.uploader.as_deref(), Some("Blender"));
        // Storyboard and DRM formats are dropped; best (tallest) first.
        assert!(
            r.formats
                .iter()
                .all(|f| f.ext != "mhtml" && f.id != "drm-1")
        );
        assert_eq!(r.formats[0].height, Some(1080));
        let audio = r.formats.iter().find(|f| f.id == "140").unwrap();
        assert_eq!(audio.kind, FormatKind::AudioOnly);
        assert_eq!(audio.acodec.as_deref(), Some("mp4a.40.2"));
        let video = r.formats.iter().find(|f| f.id == "137").unwrap();
        assert_eq!(video.kind, FormatKind::VideoOnly);
        assert!(video.filesize_is_estimate);
        assert_eq!(
            r.formats.iter().find(|f| f.id == "18").unwrap().kind,
            FormatKind::Muxed
        );
        // Manual subtitles first; auto captions marked; live_chat ignored.
        assert_eq!(
            r.subtitles[0],
            SubtitleTrack {
                language: "en".into(),
                name: Some("English".into()),
                automatic: false
            }
        );
        assert!(
            r.subtitles
                .iter()
                .any(|s| s.language == "fr" && s.automatic)
        );
        assert!(!r.subtitles.iter().any(|s| s.language == "live_chat"));
        assert!(
            !r.subtitles
                .iter()
                .any(|s| s.language == "en" && s.automatic)
        );
        assert!(r.playlist.is_none());
    }

    #[test]
    fn maps_a_flat_playlist() {
        let r = parse(&fixture("playlist.json")).unwrap();
        let p = r.playlist.unwrap();
        assert_eq!(p.title, "Open Movies");
        assert_eq!(p.count, 3);
        assert_eq!(p.entries.len(), 3);
        assert_eq!(p.entries[1].title.as_deref(), Some("Sintel"));
        assert_eq!(p.entries[1].duration, Some(888.0));
        assert_eq!(r.formats.len(), 0);
    }

    #[test]
    fn drm_only_and_live_media_are_errors() {
        assert_eq!(parse(&fixture("drm.json")).unwrap_err().kind, Kind::Drm);
        let live = serde_json::json!({ "title": "Now", "is_live": true, "formats": [] });
        assert_eq!(parse(&live).unwrap_err().kind, Kind::Live);
    }

    #[test]
    fn maps_a_direct_file_with_unknown_codecs() {
        let json = serde_json::json!({
            "_type": "video", "title": "clip", "extractor": "generic", "webpage_url": "http://127.0.0.1/clip.mp4",
            "formats": [{ "format_id": "mp4", "ext": "mp4", "url": "http://127.0.0.1/clip.mp4" }]
        });
        let r = parse(&json).unwrap();
        assert_eq!(r.formats.len(), 1);
        assert_eq!(r.formats[0].kind, FormatKind::Muxed);
    }

    #[test]
    fn classifies_errors() {
        let cases = [
            (
                "ERROR: Unsupported URL: http://x/page.html",
                Kind::Unsupported,
            ),
            (
                "ERROR: [youtube] abc: Sign in to confirm your age. This video may be inappropriate",
                Kind::LoginRequired,
            ),
            (
                "ERROR: [youtube] abc: Private video. Sign in if you've been granted access",
                Kind::LoginRequired,
            ),
            (
                "ERROR: [x] abc: The uploader has not made this video available in your country",
                Kind::GeoRestricted,
            ),
            ("ERROR: [x] abc: This video is DRM protected", Kind::Drm),
            (
                "ERROR: [youtube] abc: This live event will begin in 3 hours",
                Kind::Live,
            ),
            (
                "ERROR: [youtube] abc: Unable to extract nsig function code; please report this issue",
                Kind::ExtractorOutdated,
            ),
            (
                "ERROR: Unable to download webpage: <urlopen error [Errno 8] nodename nor servname provided>",
                Kind::Network,
            ),
            ("ERROR: [youtube] abc: Video unavailable", Kind::Unavailable),
            ("ERROR: something odd", Kind::Failed),
        ];
        for (stderr, kind) in cases {
            let e = classify(&format!("WARNING: noise\n{stderr}\n"));
            assert_eq!(e.kind, kind, "{stderr}");
            assert_ne!(e.message, "");
        }
    }
}
