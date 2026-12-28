//! Integration tests against a real `aria2c` and a local HTTP server.
//!
//! aria2c is a documented prerequisite (`brew install aria2`). These tests
//! fail, not skip, when it is missing, so a green run always means the real
//! engine was exercised.

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use rdownloader_core::download::{Checksum, ChecksumAlgorithm, QueuePosition};
use rdownloader_core::engine::{
    DownloadEngine, EngineAddRequest, EngineEvent, EngineRef, EngineTaskEvent, EngineTaskState,
};
use rdownloader_core::engine_settings::EngineSettings;
use rdownloader_engine_aria2::process::{LaunchConfig, launch};
use rdownloader_engine_aria2::rpc::{RpcClient, RpcError};
use rdownloader_engine_aria2::{Aria2Config, Aria2Engine, binary};
use sha2::{Digest, Sha256};
use support::{payload, serve, wait_for};
use tokio::sync::mpsc;

const STARTUP: Duration = Duration::from_secs(15);
const TRANSFER: Duration = Duration::from_secs(30);

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
    fn new() -> Self {
        binary::locate(None).expect("aria2c is required for these tests: brew install aria2");
        let env = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(env.downloads()).unwrap();
        env
    }
    fn downloads(&self) -> PathBuf {
        self.dir.path().join("downloads")
    }
    fn run_dir(&self) -> PathBuf {
        self.dir.path().join("run")
    }
    async fn engine(&self) -> (Aria2Engine, mpsc::UnboundedReceiver<EngineEvent>) {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let engine = Aria2Engine::start(
            Aria2Config {
                binary: None,
                run_dir: self.run_dir(),
                download_dir: self.downloads(),
            },
            EngineSettings::default(),
            tx,
        );
        wait_for(&mut rx, STARTUP, |e| *e == EngineEvent::Ready).await;
        (engine, rx)
    }
    fn request(&self, engine: &Aria2Engine, url: &str) -> EngineAddRequest {
        EngineAddRequest {
            engine_ref: engine.new_ref(),
            url: url.parse().unwrap(),
            destination_dir: self.downloads(),
            filename: Some("file.bin".into()),
            headers: vec![],
            checksum: None,
            start_paused: false,
            connections: Some(1),
            speed_limit_bps: None,
            media: None,
        }
    }
}

fn is_task(engine_ref: &EngineRef, wanted: EngineTaskEvent) -> impl Fn(&EngineEvent) -> bool + '_ {
    move |e| matches!(e, EngineEvent::Task { engine_ref: r, event } if r == engine_ref && *event == wanted)
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

async fn wait_for_bytes(engine: &Aria2Engine, engine_ref: &EngineRef, at_least: u64) {
    tokio::time::timeout(TRANSFER, async {
        loop {
            let s = engine.status(engine_ref).await.unwrap();
            if s.downloaded_bytes >= at_least {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("download made no progress");
}

#[tokio::test]
async fn downloads_a_file_and_reports_completion() {
    let env = Env::new();
    let content = payload(512 * 1024);
    let server = serve(content.clone(), None).await;
    let (engine, mut rx) = env.engine().await;

    let request = env.request(&engine, &server.url("/file.bin"));
    let gid = request.engine_ref.clone();
    engine.add(request).await.unwrap();
    wait_for(&mut rx, TRANSFER, is_task(&gid, EngineTaskEvent::Completed)).await;

    let file = env.downloads().join("file.bin");
    assert_eq!(read(&file), *content);
    let snapshot = engine.status(&gid).await.unwrap();
    assert_eq!(snapshot.state, EngineTaskState::Complete);
    assert_eq!(snapshot.total_bytes, Some(content.len() as u64));
    assert_eq!(snapshot.file_path, Some(file));
    engine.shutdown().await;
}

#[tokio::test]
async fn verifies_checksums() {
    let env = Env::new();
    let content = payload(256 * 1024);
    let server = serve(content.clone(), None).await;
    let (engine, mut rx) = env.engine().await;

    let mut good = env.request(&engine, &server.url("/file.bin"));
    good.filename = Some("good.bin".into());
    good.checksum = Some(Checksum {
        algorithm: ChecksumAlgorithm::Sha256,
        digest: sha256_hex(&content),
    });
    let good_gid = good.engine_ref.clone();
    engine.add(good).await.unwrap();
    wait_for(
        &mut rx,
        TRANSFER,
        is_task(&good_gid, EngineTaskEvent::Completed),
    )
    .await;

    let mut bad = env.request(&engine, &server.url("/file.bin"));
    bad.filename = Some("bad.bin".into());
    bad.checksum = Some(Checksum {
        algorithm: ChecksumAlgorithm::Sha256,
        digest: "0".repeat(64),
    });
    let bad_gid = bad.engine_ref.clone();
    engine.add(bad).await.unwrap();
    wait_for(
        &mut rx,
        TRANSFER,
        is_task(&bad_gid, EngineTaskEvent::Failed),
    )
    .await;

    let error = engine.status(&bad_gid).await.unwrap().error.unwrap();
    assert_eq!(error.code, "aria2:32");
    engine.shutdown().await;
}

#[tokio::test]
async fn missing_resource_fails_with_a_clear_error() {
    let env = Env::new();
    let server = serve(payload(10), None).await;
    let (engine, mut rx) = env.engine().await;
    let settings = EngineSettings {
        max_tries: 1,
        ..EngineSettings::default()
    };
    engine.apply_settings(&settings).await.unwrap();

    let request = env.request(&engine, &server.url("/missing"));
    let gid = request.engine_ref.clone();
    engine.add(request).await.unwrap();
    wait_for(&mut rx, TRANSFER, is_task(&gid, EngineTaskEvent::Failed)).await;

    let error = engine.status(&gid).await.unwrap().error.unwrap();
    assert_eq!(error.code, "aria2:3");
    engine.shutdown().await;
}

#[tokio::test]
async fn pause_and_resume_mid_download() {
    let env = Env::new();
    let content = payload(2 * 1024 * 1024);
    let server = serve(content.clone(), Some(Duration::from_millis(15))).await;
    let (engine, mut rx) = env.engine().await;

    let request = env.request(&engine, &server.url("/file.bin"));
    let gid = request.engine_ref.clone();
    engine.add(request).await.unwrap();
    wait_for(&mut rx, TRANSFER, is_task(&gid, EngineTaskEvent::Started)).await;
    wait_for_bytes(&engine, &gid, 64 * 1024).await;

    engine.pause(&gid).await.unwrap();
    wait_for(&mut rx, TRANSFER, is_task(&gid, EngineTaskEvent::Paused)).await;
    let paused_at = engine.status(&gid).await.unwrap();
    assert_eq!(paused_at.state, EngineTaskState::Paused);
    assert!(paused_at.downloaded_bytes < content.len() as u64);

    engine.resume(&gid).await.unwrap();
    wait_for(&mut rx, TRANSFER, is_task(&gid, EngineTaskEvent::Completed)).await;
    assert_eq!(read(&env.downloads().join("file.bin")), *content);
    assert!(
        server
            .ranges()
            .iter()
            .any(|r| r.starts_with("bytes=") && !r.starts_with("bytes=0-")),
        "resume should continue with a Range request, saw {:?}",
        server.ranges()
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn cancel_stops_the_download() {
    let env = Env::new();
    let server = serve(payload(2 * 1024 * 1024), Some(Duration::from_millis(20))).await;
    let (engine, mut rx) = env.engine().await;

    let request = env.request(&engine, &server.url("/file.bin"));
    let gid = request.engine_ref.clone();
    engine.add(request).await.unwrap();
    wait_for(&mut rx, TRANSFER, is_task(&gid, EngineTaskEvent::Started)).await;

    engine.cancel(&gid).await.unwrap();
    wait_for(&mut rx, TRANSFER, is_task(&gid, EngineTaskEvent::Stopped)).await;
    assert_eq!(
        engine.status(&gid).await.unwrap().state,
        EngineTaskState::Removed
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn start_paused_waits_for_resume() {
    let env = Env::new();
    let server = serve(payload(64 * 1024), None).await;
    let (engine, mut rx) = env.engine().await;

    let mut request = env.request(&engine, &server.url("/file.bin"));
    request.start_paused = true;
    let gid = request.engine_ref.clone();
    engine.add(request).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        engine.status(&gid).await.unwrap().state,
        EngineTaskState::Paused
    );

    engine.resume(&gid).await.unwrap();
    wait_for(&mut rx, TRANSFER, is_task(&gid, EngineTaskEvent::Completed)).await;
    engine.shutdown().await;
}

#[tokio::test]
async fn resumes_from_the_partial_file_after_an_engine_restart() {
    let env = Env::new();
    let content = payload(3 * 1024 * 1024);
    let server = serve(content.clone(), Some(Duration::from_millis(15))).await;

    let (first, mut rx1) = env.engine().await;
    let request = env.request(&first, &server.url("/file.bin"));
    let gid = request.engine_ref.clone();
    first.add(request.clone()).await.unwrap();
    wait_for(&mut rx1, TRANSFER, is_task(&gid, EngineTaskEvent::Started)).await;
    wait_for_bytes(&first, &gid, 256 * 1024).await;
    let started = std::time::Instant::now();
    first.shutdown().await;
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "shutdown took {:?}",
        started.elapsed()
    );

    let file = env.downloads().join("file.bin");
    assert!(file.exists(), "partial file kept");
    assert!(
        std::fs::metadata(&file).unwrap().len() < content.len() as u64,
        "shutdown must stop the transfer, not finish it"
    );
    assert!(
        env.downloads().join("file.bin.aria2").exists(),
        "control file kept"
    );

    // A fresh aria2 knows nothing; the app re-adds with the same GID.
    let (second, mut rx2) = env.engine().await;
    second.add(request).await.unwrap();
    wait_for(
        &mut rx2,
        TRANSFER,
        is_task(&gid, EngineTaskEvent::Completed),
    )
    .await;

    assert_eq!(sha256_hex(&read(&file)), sha256_hex(&content));
    let resumed = server
        .ranges()
        .iter()
        .filter_map(|r| r.strip_prefix("bytes="))
        .filter_map(|r| r.split('-').next()?.parse::<u64>().ok())
        .any(|start| start >= 256 * 1024);
    assert!(
        resumed,
        "restart should resume mid-file, saw {:?}",
        server.ranges()
    );
    second.shutdown().await;
}

#[tokio::test]
async fn reposition_reorders_the_waiting_queue() {
    let env = Env::new();
    let server = serve(payload(2 * 1024 * 1024), Some(Duration::from_millis(20))).await;
    let (engine, mut rx) = env.engine().await;
    engine
        .apply_settings(&EngineSettings {
            max_concurrent_downloads: 1,
            ..EngineSettings::default()
        })
        .await
        .unwrap();

    let mut refs = Vec::new();
    for name in ["a.bin", "b.bin", "c.bin"] {
        let mut request = env.request(&engine, &server.url("/file.bin"));
        request.filename = Some(name.into());
        refs.push(request.engine_ref.clone());
        engine.add(request).await.unwrap();
    }
    wait_for(
        &mut rx,
        TRANSFER,
        is_task(&refs[0], EngineTaskEvent::Started),
    )
    .await;

    // Queue is [b, c]; move c to the front.
    engine
        .reposition(&refs[2], QueuePosition::Front)
        .await
        .unwrap();
    engine.cancel(&refs[0]).await.unwrap();

    wait_for(
        &mut rx,
        TRANSFER,
        is_task(&refs[2], EngineTaskEvent::Started),
    )
    .await;
    assert_eq!(
        engine.status(&refs[1]).await.unwrap().state,
        EngineTaskState::Waiting
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn global_stats_and_active_reflect_transfers() {
    let env = Env::new();
    let server = serve(payload(2 * 1024 * 1024), Some(Duration::from_millis(20))).await;
    let (engine, mut rx) = env.engine().await;

    let request = env.request(&engine, &server.url("/file.bin"));
    let gid = request.engine_ref.clone();
    engine.add(request).await.unwrap();
    wait_for(&mut rx, TRANSFER, is_task(&gid, EngineTaskEvent::Started)).await;
    wait_for_bytes(&engine, &gid, 32 * 1024).await;

    let active = engine.active().await.unwrap();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].engine_ref, gid);
    assert_eq!(engine.global_stats().await.unwrap().active, 1);
    engine.shutdown().await;
}

#[tokio::test]
async fn rpc_requires_the_secret_and_the_config_file_is_deleted() {
    let env = Env::new();
    let (ntx, _nrx) = mpsc::unbounded_channel();
    let running = launch(
        &LaunchConfig {
            binary: binary::locate(None).unwrap(),
            run_dir: env.run_dir(),
            download_dir: env.downloads(),
            settings: EngineSettings::default(),
        },
        ntx,
    )
    .await
    .unwrap();

    let leftover: Vec<_> = std::fs::read_dir(env.run_dir()).unwrap().collect();
    assert!(
        leftover.is_empty(),
        "config file with the secret must be gone"
    );

    let (ntx2, _nrx2) = mpsc::unbounded_channel();
    let intruder = RpcClient::connect(running.port, "wrong-secret", ntx2)
        .await
        .unwrap();
    let err = intruder.call("aria2.getVersion", vec![]).await.unwrap_err();
    assert!(matches!(err, RpcError::Remote { ref message, .. } if message == "Unauthorized"));

    // Sanity: the real client works.
    assert!(running.rpc.call("aria2.getVersion", vec![]).await.is_ok());
}

#[tokio::test]
async fn reports_unavailable_when_aria2_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let engine = Aria2Engine::start(
        Aria2Config {
            binary: Some(dir.path().join("no-such-aria2c")),
            run_dir: dir.path().join("run"),
            download_dir: dir.path().to_path_buf(),
        },
        EngineSettings::default(),
        tx,
    );
    let event = wait_for(&mut rx, STARTUP, |e| {
        matches!(
            e,
            EngineEvent::Health(rdownloader_core::engine::EngineHealth::Unavailable { .. })
        )
    })
    .await;
    assert!(matches!(event, EngineEvent::Health(_)));
    let request = EngineAddRequest {
        engine_ref: engine.new_ref(),
        url: "http://127.0.0.1:1/x".parse().unwrap(),
        destination_dir: dir.path().to_path_buf(),
        filename: None,
        headers: vec![],
        checksum: None,
        start_paused: false,
        connections: None,
        speed_limit_bps: None,
        media: None,
    };
    assert!(matches!(
        engine.add(request).await,
        Err(rdownloader_core::engine::EngineError::Unavailable(_))
    ));
}
