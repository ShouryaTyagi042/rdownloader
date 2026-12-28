//! Launching aria2 and waiting until its RPC endpoint answers.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rdownloader_core::engine_settings::EngineSettings;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

use crate::config::{self, ConfInputs};
use crate::rpc::{Notification, RpcClient};

const STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
const STARTUP_POLL: Duration = Duration::from_millis(100);
const CONF_PREFIX: &str = "aria2-";
const CONF_SUFFIX: &str = ".conf";

#[derive(Debug, Clone)]
pub struct LaunchConfig {
    pub binary: PathBuf,
    /// Private folder for the short-lived config file.
    pub run_dir: PathBuf,
    pub download_dir: PathBuf,
    pub settings: EngineSettings,
}

/// A running aria2 with a connected RPC client.
#[derive(Debug)]
pub struct Running {
    pub child: Child,
    pub rpc: RpcClient,
    pub version: String,
    pub port: u16,
}

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("could not prepare aria2: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Config(#[from] config::ConfError),
    #[error("aria2 exited during startup ({status}): {stderr}")]
    Exited { status: String, stderr: String },
    #[error("aria2 did not start answering within {0:?}")]
    Timeout(Duration),
}

/// Removes config files left behind by a crash.
pub fn clean_stale_configs(run_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(run_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(CONF_PREFIX) && name.ends_with(CONF_SUFFIX) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Starts aria2 and returns once `aria2.getVersion` succeeds. The config file
/// holding the RPC secret is deleted before this returns, whether launch
/// succeeded or not: aria2 only reads it at startup.
pub async fn launch(
    cfg: &LaunchConfig,
    notifications: mpsc::UnboundedSender<Notification>,
) -> Result<Running, LaunchError> {
    std::fs::create_dir_all(&cfg.run_dir)?;
    let port = free_loopback_port()?;
    let secret = config::random_secret();
    let conf = config::render(&ConfInputs {
        port,
        secret: &secret,
        download_dir: &cfg.download_dir,
        settings: &cfg.settings,
        parent_pid: std::process::id(),
    })?;
    let conf_path = cfg.run_dir.join(format!(
        "{CONF_PREFIX}{}-{}{CONF_SUFFIX}",
        std::process::id(),
        config::random_gid()
    ));
    write_private(&conf_path, &conf)?;

    let result = start_and_connect(cfg, &conf_path, port, &secret, notifications).await;
    let _ = std::fs::remove_file(&conf_path);
    result
}

async fn start_and_connect(
    cfg: &LaunchConfig,
    conf_path: &Path,
    port: u16,
    secret: &str,
    notifications: mpsc::UnboundedSender<Notification>,
) -> Result<Running, LaunchError> {
    let mut child = Command::new(&cfg.binary)
        .arg(format!("--conf-path={}", conf_path.display()))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let recent_output = Arc::new(Mutex::new(VecDeque::new()));
    if let Some(out) = child.stdout.take() {
        tokio::spawn(forward_lines(out, recent_output.clone()));
    }
    if let Some(err) = child.stderr.take() {
        tokio::spawn(forward_lines(err, recent_output.clone()));
    }

    let deadline = Instant::now() + STARTUP_TIMEOUT;
    loop {
        if let Some(status) = child.try_wait()? {
            let stderr = recent_output
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(" | ");
            return Err(LaunchError::Exited {
                status: status.to_string(),
                stderr,
            });
        }
        if let Ok(rpc) = RpcClient::connect(port, secret, notifications.clone()).await
            && let Ok(version) = rpc.call("aria2.getVersion", vec![]).await
        {
            let version = version["version"].as_str().unwrap_or("unknown").to_owned();
            tracing::info!(%version, port, "aria2 ready");
            return Ok(Running {
                child,
                rpc,
                version,
                port,
            });
        }
        if Instant::now() >= deadline {
            let _ = child.kill().await;
            return Err(LaunchError::Timeout(STARTUP_TIMEOUT));
        }
        tokio::time::sleep(STARTUP_POLL).await;
    }
}

async fn forward_lines(stream: impl AsyncRead + Unpin, recent: Arc<Mutex<VecDeque<String>>>) {
    let mut lines = BufReader::new(stream).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let line = line.trim().to_owned();
        if line.is_empty() {
            continue;
        }
        tracing::debug!(target: "aria2", "{line}");
        let mut recent = recent.lock().unwrap_or_else(PoisonError::into_inner);
        if recent.len() == 8 {
            recent.pop_front();
        }
        recent.push_back(line);
    }
}

fn free_loopback_port() -> std::io::Result<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    Ok(listener.local_addr()?.port())
}

/// Creates a file only the current user can read.
fn write_private(path: &Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(contents.as_bytes())?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn private_files_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.conf");
        write_private(&path, "rpc-secret=x").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert!(write_private(&path, "again").is_err(), "must not overwrite");
    }

    #[test]
    fn stale_configs_are_removed_and_other_files_kept() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("aria2-1-abc.conf"), "x").unwrap();
        std::fs::write(dir.path().join("keep.txt"), "x").unwrap();
        clean_stale_configs(dir.path());
        assert!(!dir.path().join("aria2-1-abc.conf").exists());
        assert!(dir.path().join("keep.txt").exists());
    }
}
