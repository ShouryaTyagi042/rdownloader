//! Integration tests against real `yt-dlp` and `ffmpeg` (both documented
//! prerequisites) and a local HTTP server. They fail, not skip, when a tool
//! is missing, so a green run means the real tools were exercised.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rdownloader_core::download::{AddDownloadRequest, DownloadState};
use rdownloader_core::engine::{
    DownloadEngine, EngineAddRequest, EngineEvent, EngineRef, EngineTaskEvent, EngineTaskState,
};
use rdownloader_core::engine_settings::EngineSettings;
use rdownloader_core::media::{
    AudioFormat, ExtractionErrorKind, FormatKind, MediaExtractor, MediaSelection,
};
use rdownloader_core::{Database, DownloadManager, ManagerEvent};
use rdownloader_engine_ytdlp::{YtDlpConfig, YtDlpEngine, tools};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

const TIMEOUT: Duration = Duration::from_secs(60);

/// A real 2-second H.264/AAC MP4 made by ffmpeg.
fn make_clip(dir: &Path, seconds: u32) -> Vec<u8> {
    let ffmpeg =
        tools::locate("ffmpeg", None, "RD_UNSET").expect("ffmpeg is required: brew install ffmpeg");
    let out = dir.join("clip.mp4");
    let status = std::process::Command::new(ffmpeg)
        .args([
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x240:rate=25",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440",
        ])
        .args([
            "-t",
            &seconds.to_string(),
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
        ])
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::read(out).unwrap()
}

/// Serves fixed paths; optional delay between 4 KiB chunks.
async fn serve(
    files: HashMap<&'static str, (Vec<u8>, &'static str)>,
    delay: Option<Duration>,
) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let files = Arc::new(files);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let files = files.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&buf).into_owned();
                let mut parts = head.split_whitespace();
                let method = parts.next().unwrap_or_default().to_owned();
                let path = parts.next().unwrap_or_default().to_owned();
                let Some((body, ctype)) = files.get(path.as_str()) else {
                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                    return;
                };
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                if stream.write_all(header.as_bytes()).await.is_err() || method == "HEAD" {
                    return;
                }
                for piece in body.chunks(4096) {
                    if stream.write_all(piece).await.is_err() {
                        return;
                    }
                    if let Some(d) = delay {
                        tokio::time::sleep(d).await;
                    }
                }
            });
        }
    });
    addr
}

fn site(clip: Vec<u8>) -> HashMap<&'static str, (Vec<u8>, &'static str)> {
    HashMap::from([
        ("/clip.mp4", (clip, "video/mp4")),
        (
            "/page.html",
            (
                b"<html><body>no media here</body></html>".to_vec(),
                "text/html",
            ),
        ),
    ])
}

async fn engine() -> (YtDlpEngine, mpsc::UnboundedReceiver<EngineEvent>) {
    tools::locate("yt-dlp", None, "RD_UNSET").expect("yt-dlp is required: brew install yt-dlp");
    let (tx, mut rx) = mpsc::unbounded_channel();
    let engine = YtDlpEngine::start(&YtDlpConfig::default(), EngineSettings::default(), tx);
    wait(&mut rx, |e| *e == EngineEvent::Ready).await;
    (engine, rx)
}

async fn wait(
    rx: &mut mpsc::UnboundedReceiver<EngineEvent>,
    pred: impl Fn(&EngineEvent) -> bool,
) -> EngineEvent {
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let e = rx.recv().await.expect("events closed");
            if pred(&e) {
                return e;
            }
        }
    })
    .await
    .expect("timed out waiting for engine event")
}

fn task_event(r: &EngineRef, ev: EngineTaskEvent) -> impl Fn(&EngineEvent) -> bool + '_ {
    move |e| matches!(e, EngineEvent::Task { engine_ref, event } if engine_ref == r && *event == ev)
}

fn request(
    engine: &YtDlpEngine,
    url: &str,
    dest: &Path,
    media: MediaSelection,
) -> EngineAddRequest {
    EngineAddRequest {
        engine_ref: engine.new_ref(),
        url: url.parse().unwrap(),
        destination_dir: dest.to_path_buf(),
        filename: None,
        headers: vec![],
        checksum: None,
        start_paused: false,
        connections: None,
        speed_limit_bps: None,
        media: Some(media),
    }
}

fn best() -> MediaSelection {
    MediaSelection {
        format: "best".into(),
        audio_format: None,
        subtitles: vec![],
    }
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn extracts_a_direct_media_file() {
    let tmp = tempfile::tempdir().unwrap();
    let addr = serve(site(make_clip(tmp.path(), 2)), None).await;
    let (engine, _rx) = engine().await;

    let result = engine
        .extract(&format!("http://{addr}/clip.mp4").parse().unwrap())
        .await
        .unwrap();
    assert_eq!(result.title, "clip");
    assert_eq!(result.extractor.to_lowercase(), "generic");
    assert_eq!(result.formats.len(), 1);
    assert_eq!(result.formats[0].kind, FormatKind::Muxed);
    assert!(result.playlist.is_none());
}

#[tokio::test]
async fn unsupported_pages_are_classified() {
    let tmp = tempfile::tempdir().unwrap();
    let addr = serve(site(make_clip(tmp.path(), 1)), None).await;
    let (engine, _rx) = engine().await;

    let err = engine
        .extract(&format!("http://{addr}/page.html").parse().unwrap())
        .await
        .unwrap_err();
    assert_eq!(err.kind, ExtractionErrorKind::Unsupported);
}

#[tokio::test]
async fn downloads_through_the_full_lifecycle_and_cleans_its_temp_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let clip = make_clip(tmp.path(), 2);
    let addr = serve(site(clip.clone()), None).await;
    let dest = tmp.path().join("out");
    std::fs::create_dir(&dest).unwrap();
    let (engine, mut rx) = engine().await;

    let req = request(&engine, &format!("http://{addr}/clip.mp4"), &dest, best());
    let gid = req.engine_ref.clone();
    engine.add(req).await.unwrap();
    wait(&mut rx, task_event(&gid, EngineTaskEvent::Extracting)).await;
    wait(&mut rx, task_event(&gid, EngineTaskEvent::Started)).await;
    wait(&mut rx, task_event(&gid, EngineTaskEvent::Completed)).await;

    let snap = engine.status(&gid).await.unwrap();
    assert_eq!(snap.state, EngineTaskState::Complete);
    let path = snap.file_path.expect("final path reported");
    assert_eq!(path.parent().unwrap(), dest);
    assert_eq!(std::fs::read(&path).unwrap(), clip);
    assert_eq!(
        files_in(&dest),
        [path.file_name().unwrap().to_string_lossy().into_owned()],
        "temp folder removed"
    );
}

#[tokio::test]
async fn audio_only_conversion_reports_processing() {
    let tmp = tempfile::tempdir().unwrap();
    let addr = serve(site(make_clip(tmp.path(), 2)), None).await;
    let dest = tmp.path().join("out");
    std::fs::create_dir(&dest).unwrap();
    let (engine, mut rx) = engine().await;

    let media = MediaSelection {
        format: "best".into(),
        audio_format: Some(AudioFormat::Mp3),
        subtitles: vec![],
    };
    let mut req = request(&engine, &format!("http://{addr}/clip.mp4"), &dest, media);
    req.filename = Some("tone.mp3".into());
    let gid = req.engine_ref.clone();
    engine.add(req).await.unwrap();
    wait(&mut rx, task_event(&gid, EngineTaskEvent::Processing)).await;
    wait(&mut rx, task_event(&gid, EngineTaskEvent::Completed)).await;

    let path: PathBuf = engine.status(&gid).await.unwrap().file_path.unwrap();
    assert_eq!(path.file_name().unwrap(), "tone.mp3");
    assert!(std::fs::metadata(&path).unwrap().len() > 0);
}

#[tokio::test]
async fn cancel_stops_the_process_and_removes_partial_files() {
    let tmp = tempfile::tempdir().unwrap();
    let addr = serve(
        site(make_clip(tmp.path(), 6)),
        Some(Duration::from_millis(40)),
    )
    .await;
    let dest = tmp.path().join("out");
    std::fs::create_dir(&dest).unwrap();
    let (engine, mut rx) = engine().await;

    let req = request(&engine, &format!("http://{addr}/clip.mp4"), &dest, best());
    let gid = req.engine_ref.clone();
    engine.add(req).await.unwrap();
    wait(&mut rx, task_event(&gid, EngineTaskEvent::Started)).await;
    engine.cancel(&gid).await.unwrap();
    wait(&mut rx, task_event(&gid, EngineTaskEvent::Stopped)).await;

    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(
        files_in(&dest).is_empty(),
        "left behind: {:?}",
        files_in(&dest)
    );
    assert_eq!(
        engine.status(&gid).await.unwrap().state,
        EngineTaskState::Removed
    );
}

#[tokio::test]
async fn pause_and_resume_finish_the_download() {
    let tmp = tempfile::tempdir().unwrap();
    let clip = make_clip(tmp.path(), 6);
    let addr = serve(site(clip.clone()), Some(Duration::from_millis(20))).await;
    let dest = tmp.path().join("out");
    std::fs::create_dir(&dest).unwrap();
    let (engine, mut rx) = engine().await;

    let req = request(&engine, &format!("http://{addr}/clip.mp4"), &dest, best());
    let gid = req.engine_ref.clone();
    engine.add(req).await.unwrap();
    wait(&mut rx, task_event(&gid, EngineTaskEvent::Started)).await;
    engine.pause(&gid).await.unwrap();
    wait(&mut rx, task_event(&gid, EngineTaskEvent::Paused)).await;
    assert_eq!(
        engine.status(&gid).await.unwrap().state,
        EngineTaskState::Paused
    );

    engine.resume(&gid).await.unwrap();
    wait(&mut rx, task_event(&gid, EngineTaskEvent::Completed)).await;
    let path = engine.status(&gid).await.unwrap().file_path.unwrap();
    assert_eq!(std::fs::read(path).unwrap(), clip);
}

#[tokio::test]
async fn a_new_speed_limit_reaches_a_running_download() {
    let tmp = tempfile::tempdir().unwrap();
    let clip = make_clip(tmp.path(), 6);
    let addr = serve(site(clip.clone()), Some(Duration::from_millis(20))).await;
    let dest = tmp.path().join("out");
    std::fs::create_dir(&dest).unwrap();
    let (engine, mut rx) = engine().await;

    let req = request(&engine, &format!("http://{addr}/clip.mp4"), &dest, best());
    let gid = req.engine_ref.clone();
    engine.add(req).await.unwrap();
    wait(&mut rx, task_event(&gid, EngineTaskEvent::Started)).await;
    let pid_args = || {
        let out = std::process::Command::new("ps")
            .args(["-axww", "-o", "args"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .any(|l| l.contains(&addr.to_string()) && l.contains("--limit-rate 5000000"))
    };
    assert!(!pid_args());
    engine
        .apply_settings(&EngineSettings {
            max_overall_download_limit_bps: 5_000_000,
            ..EngineSettings::default()
        })
        .await
        .unwrap();
    tokio::time::timeout(TIMEOUT, async {
        while !pid_args() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("yt-dlp wasn't restarted with the limit");
    assert_eq!(
        engine.status(&gid).await.unwrap().state,
        EngineTaskState::Active
    );
    wait(&mut rx, task_event(&gid, EngineTaskEvent::Completed)).await;
    let path = engine.status(&gid).await.unwrap().file_path.unwrap();
    assert_eq!(std::fs::read(path).unwrap(), clip);
}

#[tokio::test]
async fn missing_yt_dlp_is_reported() {
    let (tx, _rx) = mpsc::unbounded_channel();
    let engine = YtDlpEngine::start(
        &YtDlpConfig {
            ytdlp: Some("/nope/yt-dlp".into()),
            ffmpeg: None,
        },
        EngineSettings::default(),
        tx,
    );
    assert!(matches!(
        engine.health(),
        rdownloader_core::engine::EngineHealth::Unavailable { .. }
    ));
    let err = engine
        .extract(&"https://x.example/v".parse().unwrap())
        .await
        .unwrap_err();
    assert_eq!(err.kind, ExtractionErrorKind::ToolMissing);
}

#[tokio::test(flavor = "multi_thread")]
async fn manager_downloads_media_end_to_end() {
    let tmp = tempfile::tempdir().unwrap();
    let clip = make_clip(tmp.path(), 2);
    let addr = serve(site(clip.clone()), None).await;
    let downloads = tmp.path().join("downloads");
    std::fs::create_dir(&downloads).unwrap();
    let db = Database::open(&tmp.path().join("app.db")).await.unwrap();

    // Files engine isn't exercised here; yt-dlp is the media engine.
    let (ytx, yrx) = mpsc::unbounded_channel();
    let yt = Arc::new(YtDlpEngine::start(
        &YtDlpConfig::default(),
        EngineSettings::default(),
        ytx,
    ));
    let (ftx, frx) = mpsc::unbounded_channel();
    let files = Arc::new(rdownloader_engine_aria2_free::NoopFiles::new(ftx));
    let manager = DownloadManager::with_engines(db, vec![files, yt.clone()], downloads.clone());
    manager.set_extractor(yt);
    let mut events = manager.subscribe();
    manager.start_with(vec![
        (rdownloader_core::engine::EngineKind::Aria2, frx),
        (rdownloader_core::engine::EngineKind::YtDlp, yrx),
    ]);

    let url = format!("http://{addr}/clip.mp4");
    let info = manager.extract(&url).await.unwrap();
    let task = manager
        .add(AddDownloadRequest {
            url,
            media: Some(MediaSelection {
                format: info.formats[0].id.clone(),
                audio_format: None,
                subtitles: vec![],
            }),
            media_info: Some(rdownloader_core::media::MediaInfo {
                title: Some(info.title.clone()),
                ..Default::default()
            }),
            ..AddDownloadRequest::default()
        })
        .await
        .unwrap();
    assert_eq!(task.title.as_deref(), Some("clip"));

    let done = tokio::time::timeout(TIMEOUT, async {
        loop {
            if let Ok(ManagerEvent::Task(t)) = events.recv().await
                && t.id == task.id
                && matches!(t.state, DownloadState::Completed { .. })
            {
                return t;
            }
        }
    })
    .await
    .expect("media download didn't complete");
    assert_eq!(std::fs::read(done.file_path.unwrap()).unwrap(), clip);
    manager.shutdown().await;
}

/// A do-nothing file engine so the manager test needs only yt-dlp.
mod rdownloader_engine_aria2_free {
    use async_trait::async_trait;
    use rdownloader_core::download::{GlobalStats, QueuePosition};
    use rdownloader_core::engine::*;
    use rdownloader_core::engine_settings::EngineSettings;
    use tokio::sync::mpsc;

    pub struct NoopFiles;

    impl NoopFiles {
        pub fn new(_events: mpsc::UnboundedSender<EngineEvent>) -> Self {
            Self
        }
    }

    #[async_trait]
    impl DownloadEngine for NoopFiles {
        fn kind(&self) -> EngineKind {
            EngineKind::Aria2
        }
        fn new_ref(&self) -> EngineRef {
            EngineRef("0".into())
        }
        async fn add(&self, _: EngineAddRequest) -> Result<(), EngineError> {
            Err(EngineError::Unavailable("noop".into()))
        }
        async fn pause(&self, r: &EngineRef) -> Result<(), EngineError> {
            Err(EngineError::NotFound(r.0.clone()))
        }
        async fn resume(&self, r: &EngineRef) -> Result<(), EngineError> {
            Err(EngineError::NotFound(r.0.clone()))
        }
        async fn cancel(&self, r: &EngineRef) -> Result<(), EngineError> {
            Err(EngineError::NotFound(r.0.clone()))
        }
        async fn forget(&self, r: &EngineRef) -> Result<(), EngineError> {
            Err(EngineError::NotFound(r.0.clone()))
        }
        async fn reposition(&self, r: &EngineRef, _: QueuePosition) -> Result<(), EngineError> {
            Err(EngineError::NotFound(r.0.clone()))
        }
        async fn status(&self, r: &EngineRef) -> Result<EngineSnapshot, EngineError> {
            Err(EngineError::NotFound(r.0.clone()))
        }
        async fn active(&self) -> Result<Vec<EngineSnapshot>, EngineError> {
            Ok(vec![])
        }
        async fn global_stats(&self) -> Result<GlobalStats, EngineError> {
            Ok(GlobalStats::default())
        }
        async fn apply_settings(&self, _: &EngineSettings) -> Result<(), EngineError> {
            Ok(())
        }
        fn health(&self) -> EngineHealth {
            EngineHealth::Running {
                version: "noop".into(),
            }
        }
        async fn shutdown(&self) {}
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn playlist_import_batch_download_and_skip_on_rerun() {
    let tmp = tempfile::tempdir().unwrap();
    let clip = make_clip(tmp.path(), 1);
    let page = b"<html><head><title>Test Playlist</title></head><body>\
        <video src=\"/clip.mp4\"></video><video src=\"/clip2.mp4\"></video><video src=\"/clip3.mp4\"></video>\
        </body></html>"
        .to_vec();
    let addr = serve(
        HashMap::from([
            ("/clip.mp4", (clip.clone(), "video/mp4")),
            ("/clip2.mp4", (clip.clone(), "video/mp4")),
            ("/clip3.mp4", (clip.clone(), "video/mp4")),
            ("/list.html", (page, "text/html")),
        ]),
        None,
    )
    .await;
    let downloads = tmp.path().join("downloads");
    std::fs::create_dir(&downloads).unwrap();
    let db = Database::open(&tmp.path().join("app.db")).await.unwrap();
    let (ytx, yrx) = mpsc::unbounded_channel();
    let yt = Arc::new(YtDlpEngine::start(
        &YtDlpConfig::default(),
        EngineSettings::default(),
        ytx,
    ));
    let (ftx, frx) = mpsc::unbounded_channel();
    let files = Arc::new(rdownloader_engine_aria2_free::NoopFiles::new(ftx));
    let manager = DownloadManager::with_engines(db, vec![files, yt.clone()], downloads.clone());
    manager.set_extractor(yt);
    let mut events = manager.subscribe();
    manager.start_with(vec![
        (rdownloader_core::engine::EngineKind::Aria2, frx),
        (rdownloader_core::engine::EngineKind::YtDlp, yrx),
    ]);

    let playlist = manager
        .import_playlist(&format!("http://{addr}/list.html"), false)
        .await
        .unwrap();
    assert_eq!(playlist.title, "Test Playlist");
    assert_eq!(playlist.items.len(), 3);

    let result = manager
        .download_playlist(rdownloader_core::playlist::PlaylistDownloadRequest {
            playlist_id: playlist.id.clone(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(result.queued.len(), 3);
    let ids: Vec<_> = result.queued.iter().map(|q| q.download_id).collect();

    let mut done = std::collections::HashSet::new();
    tokio::time::timeout(TIMEOUT, async {
        while done.len() < 3 {
            if let Ok(ManagerEvent::Task(t)) = events.recv().await
                && ids.contains(&t.id)
                && matches!(t.state, DownloadState::Completed { .. })
            {
                done.insert(t.id);
            }
        }
    })
    .await
    .expect("playlist didn't finish");

    let folder = downloads.join("Test Playlist");
    let mut names = files_in(&folder);
    names.sort();
    assert_eq!(
        names,
        [
            "01 - Test Playlist (1).mp4",
            "02 - Test Playlist (2).mp4",
            "03 - Test Playlist (3).mp4"
        ]
    );
    for name in &names {
        assert_eq!(std::fs::read(folder.join(name)).unwrap(), clip);
    }

    let rerun = manager
        .download_playlist(rdownloader_core::playlist::PlaylistDownloadRequest {
            playlist_id: playlist.id,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(rerun.queued, Vec::new());
    assert_eq!(rerun.skipped.len(), 3);
    assert!(
        rerun
            .skipped
            .iter()
            .all(|s| s.reason == rdownloader_core::playlist::SkipReason::AlreadyDownloaded)
    );
    manager.shutdown().await;
}
