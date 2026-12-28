//! Runs the real ffprobe/ffmpeg on media generated on the fly. Skips (with a
//! note) when the tools aren't installed.

use std::path::{Path, PathBuf};
use std::process::Command;

use rdownloader_core::library::{MediaProber, ProbeError};
use rdownloader_core::tools::locate;
use rdownloader_media::FfmpegProber;

fn ffmpeg() -> Option<PathBuf> {
    let found = locate("ffmpeg", None, rdownloader_media::ENV_FFMPEG);
    if found.is_none() {
        eprintln!("ffmpeg not installed; skipping");
    }
    found
}

fn generate(ffmpeg: &Path, args: &[&str], out: &Path) {
    let status = Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .arg(out)
        .status()
        .unwrap();
    assert!(status.success());
}

#[tokio::test]
async fn probes_video_and_writes_a_thumbnail() {
    let Some(ff) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("clip with spaces -i.mp4");
    generate(
        &ff,
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=640x360:rate=25:duration=4",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=4",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ],
        &clip,
    );
    let prober = FfmpegProber::discover();
    assert!(prober.available());
    let info = prober.probe(&clip).await.unwrap();
    let video = info.video.clone().unwrap();
    assert_eq!((video.width, video.height), (Some(640), Some(360)));
    assert_eq!(video.codec.as_deref(), Some("h264"));
    assert_eq!(info.audio_codec.as_deref(), Some("aac"));
    assert!(info.container.unwrap().contains("mp4"));
    assert!((info.duration.unwrap() - 4.0).abs() < 0.2);

    let thumb = dir.path().join("t.jpg");
    prober.thumbnail(&clip, 0.4, &thumb).await.unwrap();
    let bytes = std::fs::read(&thumb).unwrap();
    assert_eq!(&bytes[..2], &[0xFF, 0xD8], "a JPEG");
    let t = prober.probe(&thumb).await.unwrap().video.unwrap();
    assert_eq!(t.width, Some(320));
}

#[tokio::test]
async fn audio_with_cover_art_is_not_video() {
    let Some(ff) = ffmpeg() else { return };
    let dir = tempfile::tempdir().unwrap();
    let cover = dir.path().join("cover.png");
    generate(
        &ff,
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=red:size=300x300",
            "-frames:v",
            "1",
        ],
        &cover,
    );
    let song = dir.path().join("song.mp3");
    generate(
        &ff,
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=duration=2",
            "-i",
            cover.to_str().unwrap(),
            "-map",
            "0:a",
            "-map",
            "1:v",
            "-c:a",
            "libmp3lame",
            "-c:v",
            "png",
            "-disposition:v",
            "attached_pic",
        ],
        &song,
    );
    let prober = FfmpegProber::discover();
    let info = prober.probe(&song).await.unwrap();
    assert_eq!(info.video, None);
    assert!(info.has_cover);
    assert_eq!(info.audio_codec.as_deref(), Some("mp3"));
    let thumb = dir.path().join("cover.jpg");
    prober.thumbnail(&song, 0.0, &thumb).await.unwrap();
    assert!(thumb.exists());
}

#[tokio::test]
async fn unreadable_files_and_missing_tools_are_errors() {
    let dir = tempfile::tempdir().unwrap();
    let junk = dir.path().join("junk.mp4");
    std::fs::write(&junk, b"not a video").unwrap();
    let prober = FfmpegProber::discover();
    if prober.available() {
        assert!(matches!(
            prober.probe(&junk).await,
            Err(ProbeError::Failed(_))
        ));
        assert!(
            prober
                .thumbnail(&junk, 0.0, &dir.path().join("x.jpg"))
                .await
                .is_err()
        );
        assert!(!dir.path().join("x.tmp.jpg").exists(), "no leftovers");
    }
    let none = FfmpegProber::with_paths(None, None);
    assert!(!none.available());
    assert_eq!(none.probe(&junk).await, Err(ProbeError::ToolMissing));
}
