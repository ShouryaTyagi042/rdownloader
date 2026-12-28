//! Unix socket server.

use std::io;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rdownloader_core::DownloadManager;
use rdownloader_protocol::framing::{FrameError, read_line};
use rdownloader_protocol::reply::{Hello, Welcome};
use rdownloader_protocol::{
    Command, MAX_REQUEST_BYTES, PROTOCOL_VERSION, Reply, error_codes, parse_request, paths,
};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;

use crate::dispatch::{CaptureHook, dispatch, event_reply};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct BridgeConfig {
    /// Private folder for the socket and token (see `paths::bridge_dir`).
    pub dir: PathBuf,
    pub app_version: String,
    /// Opens a URL in the app's Media Capture screen (`captureMedia`).
    pub on_capture: Option<CaptureHook>,
}

/// A running bridge. Call [`Bridge::shutdown`] to stop it and remove its files.
pub struct Bridge {
    shutdown: watch::Sender<bool>,
    accept_loop: JoinHandle<()>,
    socket: PathBuf,
    token: PathBuf,
}

impl Bridge {
    /// Writes a fresh token, binds the socket (owner-only) and starts accepting.
    /// Must be called inside a Tokio runtime.
    pub fn start(config: BridgeConfig, manager: DownloadManager) -> io::Result<Self> {
        paths::ensure_private_dir(&config.dir)?;
        let socket = paths::socket_path(&config.dir);
        let token_file = paths::token_path(&config.dir);
        let token = random_token()?;
        write_private(&token_file, &token)?;

        match std::fs::remove_file(&socket) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let listener = UnixListener::bind(&socket)?;
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
        tracing::info!(socket = %socket.display(), "browser bridge listening");

        let (shutdown, shutdown_rx) = watch::channel(false);
        let accept_loop = tokio::spawn(accept(
            listener,
            token,
            manager,
            config.app_version,
            config.on_capture,
            shutdown_rx,
        ));
        Ok(Self {
            shutdown,
            accept_loop,
            socket,
            token: token_file,
        })
    }

    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket
    }

    /// Stops accepting, closes connections and removes the socket and token.
    pub async fn shutdown(self) {
        let _ = self.shutdown.send(true);
        let _ = self.accept_loop.await;
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_file(&self.token);
        tracing::info!("browser bridge stopped");
    }
}

async fn accept(
    listener: UnixListener,
    token: String,
    manager: DownloadManager,
    app_version: String,
    on_capture: Option<CaptureHook>,
    mut shutdown: watch::Receiver<bool>,
) {
    loop {
        tokio::select! {
            result = listener.accept() => match result {
                Ok((stream, _)) => {
                    let ctx = Ctx {
                        token: token.clone(),
                        manager: manager.clone(),
                        app_version: app_version.clone(),
                        on_capture: on_capture.clone(),
                    };
                    let shutdown = shutdown.clone();
                    tokio::spawn(async move {
                        if let Err(e) = connection(stream, ctx, shutdown).await {
                            tracing::debug!(error = %e, "bridge connection ended");
                        }
                    });
                }
                Err(e) => tracing::warn!(error = %e, "bridge accept failed"),
            },
            _ = shutdown.changed() => break,
        }
    }
}

/// Per-connection context.
struct Ctx {
    token: String,
    manager: DownloadManager,
    app_version: String,
    on_capture: Option<CaptureHook>,
}

async fn connection(
    stream: UnixStream,
    ctx: Ctx,
    mut shutdown: watch::Receiver<bool>,
) -> io::Result<()> {
    let Ctx {
        token,
        manager,
        app_version,
        on_capture,
    } = ctx;
    let peer = stream.peer_cred()?;
    if peer.uid() != nix::unistd::getuid().as_raw() {
        tracing::warn!(
            uid = peer.uid(),
            "rejected bridge connection from another user"
        );
        return Ok(());
    }
    let (read, mut write) = stream.into_split();
    let mut reader = BufReader::new(read);

    if !handshake(&mut reader, &mut write, &token, &app_version).await? {
        return Ok(());
    }

    // All further writes go through one task so events and replies don't interleave.
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let writer = tokio::spawn(async move {
        while let Some(line) = out_rx.recv().await {
            if write_line(&mut write, &line).await.is_err() {
                break;
            }
        }
    });
    let send = |reply: &Reply| {
        if let Ok(bytes) = serde_json::to_vec(reply) {
            let _ = out_tx.send(bytes);
        }
    };
    let mut subscription: Option<JoinHandle<()>> = None;

    loop {
        let line = tokio::select! {
            line = read_line(&mut reader, MAX_REQUEST_BYTES) => line,
            _ = shutdown.changed() => break,
        };
        let line = match line {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(FrameError::TooLarge { .. }) => {
                send(&Reply::error(
                    None,
                    error_codes::TOO_LARGE,
                    "request too large",
                ));
                break;
            }
            Err(e) => return Err(io::Error::other(e)),
        };
        let request = match parse_request(&line) {
            Ok(r) => r,
            Err(e) => {
                send(&Reply::error(
                    None,
                    error_codes::INVALID_REQUEST,
                    e.to_string(),
                ));
                continue;
            }
        };
        if request.command == Command::Subscribe && subscription.is_none() {
            subscription = Some(tokio::spawn(forward_events(
                manager.subscribe(),
                out_tx.clone(),
            )));
        }
        let reply =
            match dispatch(&manager, &app_version, on_capture.as_ref(), request.command).await {
                Ok(payload) => Reply::Result {
                    id: request.id,
                    payload,
                },
                Err(error) => Reply::Error {
                    id: Some(request.id),
                    error,
                },
            };
        send(&reply);
    }

    if let Some(task) = subscription {
        task.abort();
    }
    drop(out_tx);
    let _ = writer.await;
    Ok(())
}

/// Reads the host's `Hello` and answers `Welcome`, or an error if the
/// version or token is wrong. Returns whether the connection may proceed.
async fn handshake(
    reader: &mut BufReader<tokio::net::unix::OwnedReadHalf>,
    write: &mut tokio::net::unix::OwnedWriteHalf,
    token: &str,
    app_version: &str,
) -> io::Result<bool> {
    let hello = tokio::time::timeout(HANDSHAKE_TIMEOUT, read_line(reader, MAX_REQUEST_BYTES))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "no handshake"))?
        .map_err(io::Error::other)?;
    let hello: Option<Hello> = hello.and_then(|l| serde_json::from_slice(&l).ok());
    let reject = match &hello {
        None => Some((error_codes::INVALID_REQUEST, "expected a hello message")),
        Some(h) if h.version != PROTOCOL_VERSION => {
            Some((error_codes::VERSION_MISMATCH, "protocol version mismatch"))
        }
        Some(h) if !constant_time_eq(h.token.as_bytes(), token.as_bytes()) => {
            Some((error_codes::UNAUTHORIZED, "invalid token"))
        }
        Some(_) => None,
    };
    if let Some((code, message)) = reject {
        tracing::warn!(code, "rejected bridge handshake");
        send_now(write, &Reply::error(None, code, message)).await?;
        return Ok(false);
    }
    let welcome = Welcome {
        version: PROTOCOL_VERSION,
        app_version: app_version.to_owned(),
    };
    write_line(
        write,
        &serde_json::to_vec(&welcome).map_err(io::Error::other)?,
    )
    .await?;
    Ok(true)
}

async fn forward_events(
    mut events: broadcast::Receiver<rdownloader_core::ManagerEvent>,
    out: mpsc::UnboundedSender<Vec<u8>>,
) {
    loop {
        match events.recv().await {
            Ok(event) => {
                let Ok(bytes) = serde_json::to_vec(&event_reply(event)) else {
                    continue;
                };
                if out.send(bytes).is_err() {
                    break;
                }
            }
            Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => break,
        }
    }
}

async fn write_line(write: &mut (impl AsyncWriteExt + Unpin), bytes: &[u8]) -> io::Result<()> {
    write.write_all(bytes).await?;
    write.write_all(b"\n").await?;
    write.flush().await
}

async fn send_now(write: &mut (impl AsyncWriteExt + Unpin), reply: &Reply) -> io::Result<()> {
    write_line(write, &serde_json::to_vec(reply).map_err(io::Error::other)?).await
}

fn random_token() -> io::Result<String> {
    use std::fmt::Write as _;
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    }))
}

/// Replaces `path` with a file only the current user can read.
fn write_private(path: &Path, contents: &str) -> io::Result<()> {
    use std::io::Write;
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(contents.as_bytes())?;
    file.sync_all()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_eq_compares_bytes() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
    }

    #[test]
    fn tokens_are_256_bit_hex() {
        let t = random_token().unwrap();
        assert_eq!(t.len(), 64);
        assert_ne!(t, random_token().unwrap());
    }
}
