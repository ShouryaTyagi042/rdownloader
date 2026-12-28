//! Runs the real `rdownloader-host` binary the way Chrome does (origin as the
//! first argument, framed JSON on stdin/stdout) against the real bridge.

#![cfg(unix)]

#[path = "../../rdownloader-engine-aria2/tests/support/mod.rs"]
mod support;

use std::io::{BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use rdownloader_bridge::{Bridge, BridgeConfig};
use rdownloader_core::engine_settings::EngineSettings;
use rdownloader_core::{Database, DownloadManager};
use rdownloader_engine_aria2::{Aria2Config, Aria2Engine, binary};
use rdownloader_protocol::framing::{read_frame, write_frame};
use serde_json::{Value, json};

const ORIGIN: &str = "chrome-extension://aefohmbgmknbpeoekckkolagmokgddcc/";

struct Host {
    child: Child,
    stdin: ChildStdin,
    frames: mpsc::Receiver<Value>,
}

impl Host {
    fn spawn(bridge_dir: &Path, origin: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rdownloader-host"))
            .arg(origin)
            .env("RDOWNLOADER_BRIDGE_DIR", bridge_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let (tx, frames) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(Some(bytes)) = read_frame(&mut stdout, 1 << 20) {
                if tx.send(serde_json::from_slice(&bytes).unwrap()).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            stdin,
            frames,
        }
    }
    fn send(&mut self, value: &Value) {
        write_frame(&mut self.stdin, value.to_string().as_bytes(), 1 << 20).unwrap();
    }
    fn next(&self, timeout: Duration) -> Value {
        self.frames
            .recv_timeout(timeout)
            .expect("no message from host")
    }
    /// Next message matching `pred`, skipping others.
    fn wait(&self, timeout: Duration, pred: impl Fn(&Value) -> bool) -> Value {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let msg = self.next(left);
            if pred(&msg) {
                return msg;
            }
        }
    }
    fn reply(&mut self, request: &Value) -> Value {
        let id = request["id"].clone();
        self.send(request);
        self.wait(Duration::from_secs(10), |m| m["id"] == id)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

async fn start_app(root: &Path, bridge_dir: &Path, real_aria2: bool) -> (DownloadManager, Bridge) {
    let downloads = root.join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    let db = Database::open(&root.join("app.db")).await.unwrap();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let binary_path = if real_aria2 {
        Some(binary::locate(None).expect("aria2c is required: brew install aria2"))
    } else {
        Some(root.join("missing-aria2c"))
    };
    let engine = Aria2Engine::start(
        Aria2Config {
            binary: binary_path,
            run_dir: root.join("run"),
            download_dir: downloads.clone(),
        },
        EngineSettings::default(),
        tx,
    );
    let manager = DownloadManager::new(db, Arc::new(engine), downloads);
    manager.start(rx);
    let bridge = Bridge::start(
        BridgeConfig {
            dir: bridge_dir.to_path_buf(),
            app_version: "test".into(),
            on_capture: None,
        },
        manager.clone(),
    )
    .unwrap();
    (manager, bridge)
}

fn short_bridge_dir() -> tempfile::TempDir {
    // Socket paths must stay under ~104 bytes on macOS.
    tempfile::Builder::new()
        .prefix("rdb")
        .tempdir_in("/tmp")
        .unwrap()
}

#[test]
fn refuses_unknown_callers() {
    let dir = short_bridge_dir();
    for origin in ["chrome-extension://intruder/", "https://evil.example/"] {
        let status = Command::new(env!("CARGO_BIN_EXE_rdownloader-host"))
            .arg(origin)
            .env("RDOWNLOADER_BRIDGE_DIR", dir.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(!status.success(), "{origin} was accepted");
    }
}

#[test]
fn reports_app_not_running() {
    let dir = short_bridge_dir();
    let mut host = Host::spawn(&dir.path().join("bridge"), ORIGIN);
    let reply = host.reply(&json!({ "id": "1", "type": "ping" }));
    assert_eq!(reply["type"], "error");
    assert_eq!(reply["error"]["code"], "APP_NOT_RUNNING");
}

#[test]
fn rejects_invalid_requests_and_keeps_running() {
    let dir = short_bridge_dir();
    let mut host = Host::spawn(&dir.path().join("bridge"), ORIGIN);
    let bad = host.reply(
        &json!({ "id": "7", "type": "addDownload", "payload": { "url": "file:///etc/passwd" } }),
    );
    assert_eq!(bad["error"]["code"], "INVALID_REQUEST");
    let unknown = host.reply(&json!({ "id": "8", "type": "rm -rf" }));
    assert_eq!(unknown["error"]["code"], "INVALID_REQUEST");
    // Still alive and answering.
    assert_eq!(
        host.reply(&json!({ "id": "9", "type": "ping" }))["error"]["code"],
        "APP_NOT_RUNNING"
    );
}

#[test]
fn oversized_frames_end_the_session() {
    let dir = short_bridge_dir();
    let mut host = Host::spawn(&dir.path().join("bridge"), ORIGIN);
    host.stdin
        .write_all(&(10_000_000u32).to_ne_bytes())
        .unwrap();
    host.stdin.flush().unwrap();
    let msg = host.next(Duration::from_secs(5));
    assert_eq!(msg["error"]["code"], "TOO_LARGE");
    let status = host.child.wait().unwrap();
    assert!(!status.success());
}

#[tokio::test(flavor = "multi_thread")]
async fn full_chain_extension_to_aria2_and_back() {
    let root = tempfile::tempdir().unwrap();
    let dir = short_bridge_dir();
    let bridge_dir = dir.path().join("bridge");
    let content = support::payload(256 * 1024);
    let server = support::serve(content.clone(), None).await;
    let (manager, bridge) = start_app(root.path(), &bridge_dir, true).await;

    let url = server.url("/file.bin");
    let result = tokio::task::spawn_blocking(move || {
        let mut host = Host::spawn(&bridge_dir, ORIGIN);
        let pong = host.reply(&json!({ "id": "p", "type": "ping" }));
        assert_eq!(pong["payload"]["appVersion"], "test");
        host.reply(&json!({ "id": "s", "type": "subscribe" }));
        let added = host.reply(&json!({ "id": "a", "type": "addDownload", "payload": {
            "url": url, "filename": "from-extension.bin", "referrer": "http://127.0.0.1/page"
        }}));
        assert_eq!(added["type"], "result", "{added}");
        let id = added["payload"]["id"].clone();
        host.wait(Duration::from_secs(30), |m| {
            m["type"] == "event"
                && m["event"] == "task"
                && m["payload"]["id"] == id
                && m["payload"]["status"] == "completed"
        })
    })
    .await
    .unwrap();

    let path = result["payload"]["filePath"].as_str().unwrap();
    assert_eq!(std::fs::read(path).unwrap(), *content);
    assert_eq!(result["payload"]["origin"], "extension");
    bridge.shutdown().await;
    manager.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn reconnects_when_the_app_starts_later() {
    let root = tempfile::tempdir().unwrap();
    let dir = short_bridge_dir();
    let bridge_dir = dir.path().join("bridge");

    let bd = bridge_dir.clone();
    let host = tokio::task::spawn_blocking(move || {
        let mut host = Host::spawn(&bd, ORIGIN);
        let first = host.reply(&json!({ "id": "s1", "type": "subscribe" }));
        assert_eq!(first["error"]["code"], "APP_NOT_RUNNING");
        host
    })
    .await
    .unwrap();

    let (manager, bridge) = start_app(root.path(), &bridge_dir, false).await;
    let host = tokio::task::spawn_blocking(move || {
        let connected = host.wait(Duration::from_secs(10), |m| m["event"] == "connection");
        assert_eq!(connected["payload"]["connected"], true);
        host
    })
    .await
    .unwrap();

    // Events now flow without the extension re-subscribing.
    manager
        .add(rdownloader_core::download::AddDownloadRequest {
            url: "https://example.com/after-reconnect.zip".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    let host = tokio::task::spawn_blocking(move || {
        host.wait(Duration::from_secs(10), |m| m["event"] == "task");
        host
    })
    .await
    .unwrap();

    // The app quits: the extension is told.
    bridge.shutdown().await;
    tokio::task::spawn_blocking(move || {
        let gone = host.wait(Duration::from_secs(10), |m| m["event"] == "connection");
        assert_eq!(gone["payload"]["connected"], false);
    })
    .await
    .unwrap();
    manager.shutdown().await;
}
