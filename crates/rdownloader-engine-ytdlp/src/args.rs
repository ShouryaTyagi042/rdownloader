//! yt-dlp command lines. Built as argument vectors (never a shell string);
//! every user-influenced value has already been validated by the core.

use std::ffi::OsString;
use std::path::Path;

use rdownloader_core::engine::EngineAddRequest;

use crate::progress::{PATH_PREFIX, POSTPROCESS_PREFIX, PROGRESS_PREFIX};

/// Output file name when the request doesn't set one (title limited to 200 bytes).
pub const DEFAULT_TEMPLATE: &str = "%(title).200B [%(id)s].%(ext)s";

const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "m4v", "mp3", "m4a", "opus", "ogg", "flac", "wav", "aac",
];

/// `talk.mp4` → `talk`, but `Episode 1.5` stays whole.
fn strip_media_extension(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty()
                && MEDIA_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) =>
        {
            stem
        }
        _ => name,
    }
}

/// Flags shared by extraction and downloads.
fn common() -> Vec<OsString> {
    [
        "--ignore-config",
        "--no-warnings",
        "--no-playlist",
        "--no-color",
    ]
    .into_iter()
    .map(OsString::from)
    .collect()
}

/// `yt-dlp -J --flat-playlist -- <url>`: page metadata as one JSON document.
#[must_use]
pub fn extract_args(url: &str) -> Vec<OsString> {
    let mut args = common();
    args.extend(["-J", "--flat-playlist", "--"].map(OsString::from));
    args.push(url.into());
    args
}

/// Arguments for one download job.
///
/// Intermediate files go to `temp_dir` (one per download), the finished
/// file to the request's destination. Progress, post-processing and the
/// final path are printed in machine-readable form (see `progress`).
#[must_use]
pub fn download_args(
    request: &EngineAddRequest,
    temp_dir: &Path,
    ffmpeg: Option<&Path>,
    global_limit_bps: u64,
) -> Vec<OsString> {
    let mut a = common();
    let mut push = |items: &[&str]| a.extend(items.iter().map(OsString::from));
    push(&["--newline", "--progress", "--no-simulate", "--continue"]);
    push(&[
        "--progress-template",
        &format!("download:{PROGRESS_PREFIX}%(progress)j"),
    ]);
    push(&[
        "--progress-template",
        &format!("postprocess:{POSTPROCESS_PREFIX}%(progress)j"),
    ]);
    push(&["--print", &format!("after_move:{PATH_PREFIX}%(filepath)s")]);

    let mut paths = |kind: &str, dir: &Path| {
        let mut v = OsString::from(format!("{kind}:"));
        v.push(dir.as_os_str());
        a.push("-P".into());
        a.push(v);
    };
    paths("home", &request.destination_dir);
    paths("temp", temp_dir);

    let template = request.filename.as_deref().map_or_else(
        || DEFAULT_TEMPLATE.to_owned(),
        // yt-dlp adds the real extension; a media extension the user typed is dropped.
        |name| format!("{}.%(ext)s", strip_media_extension(name).replace('%', "%%")),
    );
    a.push("-o".into());
    a.push(template.into());

    if let Some(ffmpeg) = ffmpeg {
        a.push("--ffmpeg-location".into());
        a.push(ffmpeg.as_os_str().to_owned());
    }

    if let Some(media) = &request.media {
        a.push("-f".into());
        a.push(media.format.clone().into());
        if let Some(audio) = media.audio_format {
            a.extend(["-x", "--audio-format", audio.ytdlp_name()].map(OsString::from));
        } else if ffmpeg.is_some() {
            a.extend(["--merge-output-format", "mp4/mkv"].map(OsString::from));
        }
        if !media.subtitles.is_empty() {
            a.extend(["--write-subs", "--write-auto-subs", "--sub-langs"].map(OsString::from));
            a.push(media.subtitles.join(",").into());
            if ffmpeg.is_some() {
                a.extend(["--convert-subs", "srt"].map(OsString::from));
            }
        }
    }

    // The tighter of the download's own limit and the global one (0 = none).
    let limit = [request.speed_limit_bps.unwrap_or(0), global_limit_bps]
        .into_iter()
        .filter(|&l| l > 0)
        .min();
    if let Some(limit) = limit {
        a.push("--limit-rate".into());
        a.push(limit.to_string().into());
    }
    for header in &request.headers {
        if header.name.eq_ignore_ascii_case("referer") {
            a.push("--referer".into());
            a.push(header.value.clone().into());
        } else {
            a.push("--add-header".into());
            a.push(format!("{}:{}", header.name, header.value).into());
        }
    }

    a.push("--".into());
    a.push(request.url.as_str().into());
    a
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use rdownloader_core::download::HttpHeader;
    use rdownloader_core::engine::EngineRef;
    use rdownloader_core::media::{AudioFormat, MediaSelection};

    use super::*;

    fn request() -> EngineAddRequest {
        EngineAddRequest {
            engine_ref: EngineRef("00000000000000ab".into()),
            url: "https://video.example/watch?v=1".parse().unwrap(),
            destination_dir: PathBuf::from("/Users/me/Movies"),
            filename: None,
            headers: vec![],
            checksum: None,
            start_paused: false,
            connections: None,
            speed_limit_bps: None,
            media: Some(MediaSelection {
                format: "137+140".into(),
                audio_format: None,
                subtitles: vec![],
            }),
        }
    }

    fn strings(args: &[OsString]) -> Vec<String> {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn value_after(args: &[String], flag: &str) -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1).cloned())
    }

    #[test]
    fn url_comes_last_after_a_double_dash_and_config_is_ignored() {
        for args in [
            strings(&extract_args("https://x/y")),
            strings(&download_args(&request(), Path::new("/t"), None, 0)),
        ] {
            assert_eq!(args[0], "--ignore-config");
            assert_eq!(args[args.len() - 2], "--");
            assert!(args.last().unwrap().starts_with("https://"));
        }
    }

    #[test]
    fn maps_format_paths_and_progress() {
        let args = strings(&download_args(
            &request(),
            Path::new("/tmp/job"),
            Some(Path::new("/opt/homebrew/bin/ffmpeg")),
            0,
        ));
        assert_eq!(value_after(&args, "-f").as_deref(), Some("137+140"));
        assert!(args.contains(&"home:/Users/me/Movies".to_owned()));
        assert!(args.contains(&"temp:/tmp/job".to_owned()));
        assert_eq!(value_after(&args, "-o").as_deref(), Some(DEFAULT_TEMPLATE));
        assert_eq!(
            value_after(&args, "--ffmpeg-location").as_deref(),
            Some("/opt/homebrew/bin/ffmpeg")
        );
        assert_eq!(
            value_after(&args, "--merge-output-format").as_deref(),
            Some("mp4/mkv")
        );
        assert!(args.iter().any(|a| a.starts_with("download:RDL ")));
        assert!(!args.contains(&"--limit-rate".to_owned()));
    }

    #[test]
    fn audio_only_subtitles_limits_and_headers() {
        let mut r = request();
        r.media = Some(MediaSelection {
            format: "ba".into(),
            audio_format: Some(AudioFormat::Mp3),
            subtitles: vec!["en".into(), "pt-BR".into()],
        });
        r.speed_limit_bps = Some(500_000);
        r.headers = vec![
            HttpHeader {
                name: "Referer".into(),
                value: "https://video.example/".into(),
            },
            HttpHeader {
                name: "Accept-Language".into(),
                value: "en".into(),
            },
        ];
        let tighter = strings(&download_args(&r, Path::new("/t"), None, 1_000));
        assert_eq!(
            value_after(&tighter, "--limit-rate").as_deref(),
            Some("1000"),
            "the global limit also caps downloads with their own"
        );
        let args = strings(&download_args(&r, Path::new("/t"), None, 0));
        assert_eq!(value_after(&args, "--audio-format").as_deref(), Some("mp3"));
        assert!(args.contains(&"-x".to_owned()));
        assert_eq!(
            value_after(&args, "--sub-langs").as_deref(),
            Some("en,pt-BR")
        );
        assert!(!args.contains(&"--convert-subs".to_owned()), "needs ffmpeg");
        assert_eq!(
            value_after(&args, "--limit-rate").as_deref(),
            Some("500000")
        );
        assert_eq!(
            value_after(&args, "--referer").as_deref(),
            Some("https://video.example/")
        );
        assert_eq!(
            value_after(&args, "--add-header").as_deref(),
            Some("Accept-Language:en")
        );
    }

    #[test]
    fn custom_file_names_keep_their_stem_and_escape_templates() {
        let mut r = request();
        r.filename = Some("100% talk.mp4".into());
        let args = strings(&download_args(&r, Path::new("/t"), None, 0));
        assert_eq!(
            value_after(&args, "-o").as_deref(),
            Some("100%% talk.%(ext)s")
        );
    }

    #[test]
    fn only_media_extensions_are_stripped_from_chosen_names() {
        assert_eq!(strip_media_extension("talk.MP4"), "talk");
        assert_eq!(
            strip_media_extension("01 - Episode 1.5"),
            "01 - Episode 1.5"
        );
        assert_eq!(strip_media_extension("v2.0 release"), "v2.0 release");
        assert_eq!(strip_media_extension(".mp3"), ".mp3");
    }
}
