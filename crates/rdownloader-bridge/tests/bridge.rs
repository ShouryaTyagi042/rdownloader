//! The bridge over a real Unix socket with a real download manager. The
//! engine points at a missing aria2c, so downloads stay queued: these tests
//! are about the bridge, not about transferring bytes.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;

use rdownloader_bridge::{Bridge, BridgeConfig};
use rdownloader_core::engine_settings::EngineSettings;
use rdownloader_core::{Database, DownloadManager};
use rdownloader_engine_aria2::{Aria2Config, Aria2Engine};
use rdownloader_protocol::framing::read_line;
use rdownloader_protocol::paths;
use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

struct Env {
    _tmp: tempfile::TempDir,
    dir: std::path::PathBuf,
    manager: DownloadManager,
    bridge: Option<Bridge>,
}

async fn env() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let downloads = tmp.path().join("downloads");
    std::fs::create_dir(&downloads).unwrap();
    let db = Database::open(&tmp.path().join("t.db")).await.unwrap();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = Aria2Engine::start(
        Aria2Config {
            binary: Some(tmp.path().join("missing-aria2c")),
            run_dir: tmp.path().join("run"),
            download_dir: downloads.clone(),
        },
        EngineSettings::default(),
        tx,
    );
    let manager = DownloadManager::new(db, Arc::new(engine), downloads);
    manager.start(rx);
    let dir = tmp.path().join("bridge");
    let bridge = Bridge::start(
        BridgeConfig {
            dir: dir.clone(),
            app_version: "9.9.9".into(),
            on_capture: None,
        },
        manager.clone(),
    )
    .unwrap();
    Env {
        _tmp: tmp,
        dir,
        manager,
        bridge: Some(bridge),
    }
}

struct Client {
    reader: BufReader<OwnedReadHalf>,
    writer: OwnedWriteHalf,
}

impl Client {
    async fn connect(dir: &Path) -> Self {
        let stream = UnixStream::connect(paths::socket_path(dir)).await.unwrap();
        let (r, w) = stream.into_split();
        Self {
            reader: BufReader::new(r),
            writer: w,
        }
    }
    async fn send(&mut self, value: &Value) {
        self.writer
            .write_all(value.to_string().as_bytes())
            .await
            .unwrap();
        self.writer.write_all(b"\n").await.unwrap();
    }
    async fn recv(&mut self) -> Option<Value> {
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            read_line(&mut self.reader, 1 << 20),
        )
        .await
        .expect("timed out")
        .unwrap()
        .map(|l| serde_json::from_slice(&l).unwrap())
    }
    async fn authed(dir: &Path) -> Self {
        Self::authed_version(dir, "9.9.9").await
    }
    async fn authed_version(dir: &Path, version: &str) -> Self {
        let token = std::fs::read_to_string(paths::token_path(dir)).unwrap();
        let mut c = Self::connect(dir).await;
        c.send(&json!({ "version": 1, "token": token })).await;
        let welcome = c.recv().await.unwrap();
        assert_eq!(welcome["version"], 1);
        assert_eq!(welcome["appVersion"], version);
        c
    }
    async fn call(&mut self, request: Value) -> Value {
        self.send(&request).await;
        loop {
            let reply = self.recv().await.expect("connection closed");
            if reply["type"] != "event" {
                return reply;
            }
        }
    }
}

#[tokio::test]
async fn files_are_private() {
    let e = env().await;
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&e.dir), 0o700);
    assert_eq!(mode(&paths::token_path(&e.dir)), 0o600);
    assert_eq!(mode(&paths::socket_path(&e.dir)), 0o600);
}

#[tokio::test]
async fn wrong_token_is_rejected_and_the_connection_closed() {
    let e = env().await;
    let mut c = Client::connect(&e.dir).await;
    c.send(&json!({ "version": 1, "token": "guess" })).await;
    let reply = c.recv().await.unwrap();
    assert_eq!(reply["type"], "error");
    assert_eq!(reply["error"]["code"], "UNAUTHORIZED");
    assert!(c.recv().await.is_none(), "connection should be closed");
}

#[tokio::test]
async fn version_mismatch_and_garbage_handshakes_are_rejected() {
    let e = env().await;
    let token = std::fs::read_to_string(paths::token_path(&e.dir)).unwrap();
    let mut c = Client::connect(&e.dir).await;
    c.send(&json!({ "version": 99, "token": token })).await;
    assert_eq!(c.recv().await.unwrap()["error"]["code"], "VERSION_MISMATCH");

    let mut c = Client::connect(&e.dir).await;
    c.send(&json!({ "id": "1", "type": "ping" })).await;
    assert_eq!(c.recv().await.unwrap()["error"]["code"], "INVALID_REQUEST");
}

#[tokio::test]
async fn ping_add_list_pause_cancel() {
    let e = env().await;
    let mut c = Client::authed(&e.dir).await;

    let pong = c.call(json!({ "id": "p", "type": "ping" })).await;
    assert_eq!(pong["id"], "p");
    assert_eq!(pong["payload"]["appVersion"], "9.9.9");

    let added = c
        .call(json!({ "id": "a", "type": "addDownload", "payload": {
            "url": "https://example.com/clip.mp4",
            "referrer": "https://example.com/watch",
            "pageUrl": "https://example.com/watch"
        }}))
        .await;
    assert_eq!(added["type"], "result", "{added}");
    let task = &added["payload"];
    assert_eq!(task["status"], "queued");
    assert_eq!(task["origin"], "extension");
    let id = task["id"].as_str().unwrap().to_owned();

    let list = c.call(json!({ "id": "l", "type": "listDownloads" })).await;
    assert_eq!(list["payload"][0]["id"], id);

    let paused = c
        .call(json!({ "id": "x", "type": "pause", "payload": { "downloadId": id } }))
        .await;
    assert_eq!(paused["payload"]["status"], "paused");
    let cancelled = c
        .call(json!({ "id": "y", "type": "cancel", "payload": { "downloadId": id } }))
        .await;
    assert_eq!(cancelled["payload"]["status"], "cancelled");
}

#[tokio::test]
async fn add_download_can_save_into_a_subfolder_of_the_default_folder() {
    let e = env().await;
    let mut c = Client::authed(&e.dir).await;
    let added = c
        .call(json!({ "id": "a", "type": "addDownload", "payload": {
            "url": "https://example.com/clip.mp4",
            "subfolder": "Open tabs"
        }}))
        .await;
    assert_eq!(added["type"], "result", "{added}");
    let dir = std::path::PathBuf::from(added["payload"]["destinationDir"].as_str().unwrap());
    assert_eq!(dir.file_name().unwrap(), "Open tabs");
    assert_eq!(dir.parent().unwrap().file_name().unwrap(), "downloads");
    assert!(dir.is_dir());

    let escape = c
        .call(json!({ "id": "b", "type": "addDownload", "payload": {
            "url": "https://example.com/clip.mp4",
            "subfolder": "../outside"
        }}))
        .await;
    assert_eq!(escape["error"]["code"], "INVALID_REQUEST");
}

#[tokio::test]
async fn invalid_requests_get_an_error_and_the_connection_stays_usable() {
    let e = env().await;
    let mut c = Client::authed(&e.dir).await;

    let bad = c
        .call(
            json!({ "id": "1", "type": "addDownload", "payload": { "url": "file:///etc/passwd" } }),
        )
        .await;
    assert_eq!(bad["error"]["code"], "INVALID_REQUEST");
    let unknown = c.call(json!({ "id": "2", "type": "shutdown" })).await;
    assert_eq!(unknown["error"]["code"], "INVALID_REQUEST");
    let missing = c
        .call(json!({ "id": "3", "type": "pause", "payload": { "downloadId": "00000000-0000-4000-8000-000000000000" } }))
        .await;
    assert_eq!(missing["error"]["code"], "NOT_FOUND");
    assert_eq!(missing["id"], "3");

    assert_eq!(
        c.call(json!({ "id": "4", "type": "ping" })).await["type"],
        "result"
    );
}

#[tokio::test]
async fn oversized_requests_close_the_connection() {
    let e = env().await;
    let mut c = Client::authed(&e.dir).await;
    let huge = "x".repeat(100 * 1024);
    let big = json!({ "id": "1", "type": "addDownload", "payload": { "url": format!("https://e.com/{huge}") } });
    // The server may cut the connection before the whole request is written.
    let _ = c.writer.write_all(format!("{big}\n").as_bytes()).await;
    // The server replies TOO_LARGE and closes. Because it stops reading
    // mid-line, the OS may reset the socket before the reply is read, so
    // either outcome is accepted; what matters is that the connection is gone.
    let first = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        read_line(&mut c.reader, 1 << 20),
    )
    .await
    .expect("timed out");
    if let Ok(Some(line)) = &first {
        let reply: Value = serde_json::from_slice(line).unwrap();
        assert_eq!(reply["error"]["code"], "TOO_LARGE");
    }
    let after = read_line(&mut c.reader, 1 << 20).await;
    assert!(
        matches!(after, Ok(None) | Err(_)),
        "connection should be closed"
    );
}

#[tokio::test]
async fn subscribers_receive_task_events() {
    let e = env().await;
    let mut c = Client::authed(&e.dir).await;
    assert_eq!(
        c.call(json!({ "id": "s", "type": "subscribe" })).await["payload"]["subscribed"],
        true
    );

    e.manager
        .add(rdownloader_core::download::AddDownloadRequest {
            url: "https://example.com/from-app.zip".into(),
            ..Default::default()
        })
        .await
        .unwrap();

    loop {
        let msg = c.recv().await.unwrap();
        if msg["type"] == "event" && msg["event"] == "task" {
            assert_eq!(msg["payload"]["url"], "https://example.com/from-app.zip");
            break;
        }
    }
}

#[tokio::test]
async fn shutdown_removes_the_socket_and_token() {
    let mut e = env().await;
    e.bridge.take().unwrap().shutdown().await;
    assert!(!paths::socket_path(&e.dir).exists());
    assert!(!paths::token_path(&e.dir).exists());
    assert!(
        UnixStream::connect(paths::socket_path(&e.dir))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn capture_requests_reach_the_app_hook() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Database::open(&tmp.path().join("t.db")).await.unwrap();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let engine = Aria2Engine::start(
        Aria2Config {
            binary: Some(tmp.path().join("missing")),
            run_dir: tmp.path().join("run"),
            download_dir: tmp.path().to_path_buf(),
        },
        EngineSettings::default(),
        tx,
    );
    let manager = DownloadManager::new(db, Arc::new(engine), tmp.path().to_path_buf());
    manager.start(rx);
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = seen.clone();
    let dir = tmp.path().join("bridge");
    let _bridge = Bridge::start(
        BridgeConfig {
            dir: dir.clone(),
            app_version: "1".into(),
            on_capture: Some(Arc::new(move |capture| sink.lock().unwrap().push(capture))),
        },
        manager,
    )
    .unwrap();
    let mut c = Client::authed_version(&dir, "1").await;
    let reply = c.call(json!({ "id": "c", "type": "captureMedia", "payload": { "url": "https://cdn.example/live.m3u8", "pageUrl": "https://video.example/watch?v=1" } })).await;
    assert_eq!(reply["payload"]["opened"], true);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].url, "https://cdn.example/live.m3u8");
    assert_eq!(
        seen[0].page_url.as_deref(),
        Some("https://video.example/watch?v=1")
    );
}

#[tokio::test]
async fn capture_without_a_hook_is_not_supported() {
    let e = env().await;
    let mut c = Client::authed(&e.dir).await;
    let reply = c.call(json!({ "id": "c", "type": "captureMedia", "payload": { "url": "https://video.example/v" } })).await;
    assert_eq!(reply["error"]["code"], "NOT_SUPPORTED");
}
