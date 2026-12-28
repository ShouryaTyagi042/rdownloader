//! Test fixtures: a minimal HTTP/1.1 file server with Range support and
//! optional throttling, and helpers for waiting on engine events.

#![allow(dead_code)]

use std::fmt::Write as _;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rdownloader_core::engine::EngineEvent;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

pub struct TestServer {
    pub addr: SocketAddr,
    /// `Range` header of each GET, or "" when absent.
    pub ranges: Arc<Mutex<Vec<String>>>,
}

impl TestServer {
    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }
    pub fn ranges(&self) -> Vec<String> {
        self.ranges.lock().unwrap().clone()
    }
}

/// Serves `content` at `/file.bin`; any other path is 404. With `throttle`,
/// the body is written in 16 KiB chunks with that delay between chunks.
pub async fn serve(content: Arc<Vec<u8>>, throttle: Option<Duration>) -> TestServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let ranges = Arc::new(Mutex::new(Vec::new()));
    let seen = ranges.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(handle(stream, content.clone(), throttle, seen.clone()));
        }
    });
    TestServer { addr, ranges }
}

async fn handle(
    mut stream: TcpStream,
    content: Arc<Vec<u8>>,
    throttle: Option<Duration>,
    ranges: Arc<Mutex<Vec<String>>>,
) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let head = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();
    let range = lines
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("range").then(|| v.trim().to_owned())
        })
        .unwrap_or_default();

    if path != "/file.bin" {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }
    if method == "GET" {
        ranges.lock().unwrap().push(range.clone());
    }

    let total = content.len();
    let (start, end) = parse_range(&range, total).unwrap_or((0, total - 1));
    let partial = !range.is_empty();
    let status = if partial {
        "206 Partial Content"
    } else {
        "200 OK"
    };
    let mut header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n",
        end - start + 1
    );
    if partial {
        let _ = write!(header, "Content-Range: bytes {start}-{end}/{total}\r\n");
    }
    header.push_str("\r\n");
    if stream.write_all(header.as_bytes()).await.is_err() || method == "HEAD" {
        return;
    }
    for piece in content[start..=end].chunks(16 * 1024) {
        if stream.write_all(piece).await.is_err() {
            return;
        }
        if let Some(delay) = throttle {
            tokio::time::sleep(delay).await;
        }
    }
}

fn parse_range(range: &str, total: usize) -> Option<(usize, usize)> {
    let spec = range.strip_prefix("bytes=")?;
    let (a, b) = spec.split_once('-')?;
    let start: usize = a.parse().ok()?;
    let end: usize = if b.is_empty() {
        total - 1
    } else {
        b.parse().ok()?
    };
    (start <= end && end < total).then_some((start, end))
}

/// Deterministic test payload.
pub fn payload(len: usize) -> Arc<Vec<u8>> {
    Arc::new((0..len).map(|i| u8::try_from(i % 251).unwrap()).collect())
}

/// Waits until `pred` accepts an event, failing after `timeout`.
pub async fn wait_for(
    rx: &mut mpsc::UnboundedReceiver<EngineEvent>,
    timeout: Duration,
    mut pred: impl FnMut(&EngineEvent) -> bool,
) -> EngineEvent {
    tokio::time::timeout(timeout, async {
        loop {
            let event = rx.recv().await.expect("engine event channel closed");
            if pred(&event) {
                return event;
            }
        }
    })
    .await
    .expect("timed out waiting for engine event")
}
