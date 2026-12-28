//! Connection to the app's bridge socket.

use std::io;
use std::time::Duration;

use rdownloader_protocol::framing::read_line;
use rdownloader_protocol::reply::{Hello, Welcome};
use rdownloader_protocol::{MAX_SOCKET_LINE_BYTES, PROTOCOL_VERSION, Request, paths};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::OwnedWriteHalf;
use tokio::sync::{Mutex, mpsc};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(3);

pub enum AppEvent {
    Line(Vec<u8>),
    Closed,
}

pub struct AppLink {
    writer: Mutex<OwnedWriteHalf>,
}

impl AppLink {
    /// Connects, authenticates with the token and starts relaying lines
    /// from the app to `events`.
    pub async fn connect(events: mpsc::UnboundedSender<AppEvent>) -> io::Result<Self> {
        let dir = paths::bridge_dir();
        paths::check_private_dir(&dir)?;
        let token = std::fs::read_to_string(paths::token_path(&dir))?;
        let stream = UnixStream::connect(paths::socket_path(&dir)).await?;
        let (read, mut write) = stream.into_split();
        let mut reader = BufReader::new(read);

        let hello = Hello {
            version: PROTOCOL_VERSION,
            token: token.trim().to_owned(),
        };
        write_line(
            &mut write,
            &serde_json::to_vec(&hello).map_err(io::Error::other)?,
        )
        .await?;
        let line = tokio::time::timeout(
            HANDSHAKE_TIMEOUT,
            read_line(&mut reader, MAX_SOCKET_LINE_BYTES),
        )
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "no welcome from the app"))?
        .map_err(io::Error::other)?
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "app closed the connection",
            )
        })?;
        let _welcome: Welcome = serde_json::from_slice(&line).map_err(|_| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "app rejected the handshake",
            )
        })?;

        tokio::spawn(async move {
            while let Ok(Some(line)) = read_line(&mut reader, MAX_SOCKET_LINE_BYTES).await {
                if events.send(AppEvent::Line(line)).is_err() {
                    return;
                }
            }
            let _ = events.send(AppEvent::Closed);
        });
        Ok(Self {
            writer: Mutex::new(write),
        })
    }

    pub async fn send(&self, request: &Request) -> io::Result<()> {
        let bytes = serde_json::to_vec(request).map_err(io::Error::other)?;
        write_line(&mut *self.writer.lock().await, &bytes).await
    }
}

async fn write_line(write: &mut OwnedWriteHalf, bytes: &[u8]) -> io::Result<()> {
    write.write_all(bytes).await?;
    write.write_all(b"\n").await?;
    write.flush().await
}
