//! [`Aria2Engine`]: supervises the aria2 process and implements the
//! engine-neutral [`DownloadEngine`] contract over JSON-RPC.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use rdownloader_core::download::{GlobalStats, QueuePosition};
use rdownloader_core::engine::{
    DownloadEngine, EngineAddRequest, EngineError, EngineEvent, EngineHealth, EngineKind,
    EngineRef, EngineSnapshot,
};
use rdownloader_core::engine_settings::EngineSettings;
use serde_json::{Map, Value, json};
use tokio::sync::{RwLock, mpsc, watch};
use tokio::task::JoinHandle;

use crate::binary;
use crate::config;
use crate::process::{self, LaunchConfig};
use crate::protocol::{GlobalStatResponse, STATUS_KEYS, StatusResponse, task_event};
use crate::rpc::{Notification, RpcClient, RpcError};

/// Give up restarting after this many consecutive failures.
const MAX_RESTART_ATTEMPTS: u32 = 8;
/// A run longer than this resets the failure counter.
const STABLE_RUN: Duration = Duration::from_secs(60);
const GRACEFUL_SHUTDOWN: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct Aria2Config {
    /// Explicit `aria2c` path; `None` searches the usual places.
    pub binary: Option<PathBuf>,
    /// Private folder for aria2's short-lived config file.
    pub run_dir: PathBuf,
    /// Default download folder passed to aria2.
    pub download_dir: PathBuf,
}

#[derive(Clone)]
pub struct Aria2Engine {
    shared: Arc<Shared>,
}

struct Shared {
    config: Aria2Config,
    settings: Mutex<EngineSettings>,
    rpc: RwLock<Option<Arc<RpcClient>>>,
    health: Mutex<EngineHealth>,
    events: mpsc::UnboundedSender<EngineEvent>,
    shutdown: watch::Sender<bool>,
    supervisor: Mutex<Option<JoinHandle<()>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn set_health(&self, health: EngineHealth) {
        *lock(&self.health) = health.clone();
        let _ = self.events.send(EngineEvent::Health(health));
    }
}

impl Aria2Engine {
    /// Starts supervising aria2 in the background. Lifecycle and health
    /// events go to `events`; [`EngineEvent::Ready`] is sent each time aria2
    /// is up and empty, so the manager can resubmit unfinished work.
    #[must_use]
    pub fn start(
        config: Aria2Config,
        settings: EngineSettings,
        events: mpsc::UnboundedSender<EngineEvent>,
    ) -> Self {
        let (shutdown, _) = watch::channel(false);
        let shared = Arc::new(Shared {
            config,
            settings: Mutex::new(settings),
            rpc: RwLock::new(None),
            health: Mutex::new(EngineHealth::Starting),
            events,
            shutdown,
            supervisor: Mutex::new(None),
        });
        let handle = tokio::spawn(supervise(shared.clone()));
        *lock(&shared.supervisor) = Some(handle);
        Self { shared }
    }

    async fn rpc(&self) -> Result<Arc<RpcClient>, EngineError> {
        match &*self.shared.rpc.read().await {
            Some(rpc) if !rpc.is_closed() => Ok(rpc.clone()),
            _ => Err(EngineError::Unavailable(describe(&self.health()))),
        }
    }

    async fn call(&self, method: &str, params: Vec<Value>) -> Result<Value, EngineError> {
        self.rpc()
            .await?
            .call(method, params)
            .await
            .map_err(map_rpc_error)
    }
}

fn describe(health: &EngineHealth) -> String {
    match health {
        EngineHealth::Starting => "aria2 is starting".into(),
        EngineHealth::Running { .. } => "aria2 connection lost".into(),
        EngineHealth::Restarting { reason, .. } => format!("aria2 is restarting: {reason}"),
        EngineHealth::Unavailable { reason } => reason.clone(),
        EngineHealth::Stopped => "aria2 is stopped".into(),
    }
}

fn map_rpc_error(e: RpcError) -> EngineError {
    match e {
        RpcError::Remote { message, .. } if message.contains("is not found") => {
            EngineError::NotFound(message)
        }
        RpcError::Remote { message, .. } => EngineError::Rejected(message),
        RpcError::Connect(_) | RpcError::Disconnected => EngineError::Unavailable(e.to_string()),
        RpcError::Timeout(_) | RpcError::Protocol(_) => EngineError::Communication(e.to_string()),
    }
}

/// aria2 options for a new download. All values are strings.
fn add_options(request: &EngineAddRequest) -> Map<String, Value> {
    let mut options = Map::new();
    let mut set = |k: &str, v: String| {
        options.insert(k.to_owned(), Value::String(v));
    };
    set("gid", request.engine_ref.0.clone());
    set("dir", request.destination_dir.display().to_string());
    if let Some(name) = &request.filename {
        set("out", name.clone());
    }
    if let Some(checksum) = &request.checksum {
        set("checksum", checksum.to_aria2());
    }
    if request.start_paused {
        set("pause", "true".into());
    }
    if let Some(n) = request.connections {
        set("split", n.to_string());
        set("max-connection-per-server", n.min(16).to_string());
    }
    if let Some(bps) = request.speed_limit_bps {
        set("max-download-limit", bps.to_string());
    }
    if !request.headers.is_empty() {
        let headers = request
            .headers
            .iter()
            .map(|h| Value::String(format!("{}: {}", h.name, h.value)))
            .collect();
        options.insert("header".into(), Value::Array(headers));
    }
    options
}

fn settings_options(s: &EngineSettings) -> Value {
    json!({
        "max-concurrent-downloads": s.max_concurrent_downloads.to_string(),
        "split": s.connections_per_download.to_string(),
        "max-connection-per-server": s.max_connections_per_server.min(16).to_string(),
        "min-split-size": format!("{}M", s.min_split_size_mib),
        "max-overall-download-limit": s.max_overall_download_limit_bps.to_string(),
        "max-tries": s.max_tries.to_string(),
        "retry-wait": s.retry_wait_secs.to_string(),
    })
}

#[async_trait]
impl DownloadEngine for Aria2Engine {
    fn kind(&self) -> EngineKind {
        EngineKind::Aria2
    }

    fn new_ref(&self) -> EngineRef {
        EngineRef(config::random_gid())
    }

    async fn add(&self, request: EngineAddRequest) -> Result<(), EngineError> {
        let options = add_options(&request);
        let gid = self
            .call(
                "aria2.addUri",
                vec![json!([request.url.as_str()]), Value::Object(options)],
            )
            .await?;
        if gid.as_str() != Some(request.engine_ref.as_str()) {
            return Err(EngineError::Communication(format!(
                "aria2 assigned GID {gid} instead of {}",
                request.engine_ref.as_str()
            )));
        }
        Ok(())
    }

    async fn pause(&self, engine_ref: &EngineRef) -> Result<(), EngineError> {
        match self
            .call("aria2.forcePause", vec![json!(engine_ref.as_str())])
            .await
        {
            Err(EngineError::Rejected(m)) if m.contains("cannot be paused now") => Ok(()),
            other => other.map(|_| ()),
        }
    }

    async fn resume(&self, engine_ref: &EngineRef) -> Result<(), EngineError> {
        match self
            .call("aria2.unpause", vec![json!(engine_ref.as_str())])
            .await
        {
            Err(EngineError::Rejected(m)) if m.contains("cannot be unpaused now") => {
                // Already running or waiting is fine; anything else is lost.
                match self.status(engine_ref).await?.state {
                    rdownloader_core::engine::EngineTaskState::Active
                    | rdownloader_core::engine::EngineTaskState::Waiting => Ok(()),
                    _ => Err(EngineError::NotFound(engine_ref.0.clone())),
                }
            }
            other => other.map(|_| ()),
        }
    }

    async fn cancel(&self, engine_ref: &EngineRef) -> Result<(), EngineError> {
        self.call("aria2.forceRemove", vec![json!(engine_ref.as_str())])
            .await
            .map(|_| ())
    }

    async fn reposition(
        &self,
        engine_ref: &EngineRef,
        position: QueuePosition,
    ) -> Result<(), EngineError> {
        let how = match position {
            QueuePosition::Front => "POS_SET",
            QueuePosition::Back => "POS_END",
        };
        self.call(
            "aria2.changePosition",
            vec![json!(engine_ref.as_str()), json!(0), json!(how)],
        )
        .await
        .map(|_| ())
    }

    async fn forget(&self, engine_ref: &EngineRef) -> Result<(), EngineError> {
        self.call(
            "aria2.removeDownloadResult",
            vec![json!(engine_ref.as_str())],
        )
        .await
        .map(|_| ())
    }

    async fn status(&self, engine_ref: &EngineRef) -> Result<EngineSnapshot, EngineError> {
        let value = self
            .call(
                "aria2.tellStatus",
                vec![json!(engine_ref.as_str()), json!(STATUS_KEYS)],
            )
            .await?;
        let status: StatusResponse =
            serde_json::from_value(value).map_err(|e| EngineError::Communication(e.to_string()))?;
        Ok(status.into_snapshot())
    }

    async fn active(&self) -> Result<Vec<EngineSnapshot>, EngineError> {
        let value = self
            .call("aria2.tellActive", vec![json!(STATUS_KEYS)])
            .await?;
        let list: Vec<StatusResponse> =
            serde_json::from_value(value).map_err(|e| EngineError::Communication(e.to_string()))?;
        Ok(list
            .into_iter()
            .map(StatusResponse::into_snapshot)
            .collect())
    }

    async fn global_stats(&self) -> Result<GlobalStats, EngineError> {
        let value = self.call("aria2.getGlobalStat", vec![]).await?;
        let stats: GlobalStatResponse =
            serde_json::from_value(value).map_err(|e| EngineError::Communication(e.to_string()))?;
        Ok(stats.into_stats())
    }

    async fn apply_settings(&self, settings: &EngineSettings) -> Result<(), EngineError> {
        *lock(&self.shared.settings) = settings.clone();
        self.call("aria2.changeGlobalOption", vec![settings_options(settings)])
            .await
            .map(|_| ())
    }

    fn health(&self) -> EngineHealth {
        lock(&self.shared.health).clone()
    }

    async fn shutdown(&self) {
        let _ = self.shared.shutdown.send(true);
        let handle = lock(&self.shared.supervisor).take();
        if let Some(handle) = handle {
            let _ = handle.await;
        }
    }
}

/// Keeps aria2 running: launch, wait for exit or shutdown, back off, repeat.
async fn supervise(shared: Arc<Shared>) {
    let mut shutdown = shared.shutdown.subscribe();
    let binary = match binary::locate(shared.config.binary.as_deref()) {
        Ok(path) => path,
        Err(e) => {
            tracing::error!(error = %e, "aria2 unavailable");
            shared.set_health(EngineHealth::Unavailable {
                reason: e.to_string(),
            });
            return;
        }
    };
    process::clean_stale_configs(&shared.config.run_dir);

    let mut failures: u32 = 0;
    loop {
        if *shutdown.borrow() {
            break;
        }
        let (notify_tx, notify_rx) = mpsc::unbounded_channel();
        let forwarder = tokio::spawn(forward_notifications(notify_rx, shared.events.clone()));
        let launch_config = LaunchConfig {
            binary: binary.clone(),
            run_dir: shared.config.run_dir.clone(),
            download_dir: shared.config.download_dir.clone(),
            settings: lock(&shared.settings).clone(),
        };

        let reason = match process::launch(&launch_config, notify_tx).await {
            Ok(mut running) => {
                *shared.rpc.write().await = Some(Arc::new(running.rpc));
                shared.set_health(EngineHealth::Running {
                    version: running.version.clone(),
                });
                let _ = shared.events.send(EngineEvent::Ready);
                let started = Instant::now();

                tokio::select! {
                    status = running.child.wait() => {
                        *shared.rpc.write().await = None;
                        if started.elapsed() > STABLE_RUN {
                            failures = 0;
                        }
                        match status {
                            Ok(s) => format!("aria2 exited unexpectedly ({s})"),
                            Err(e) => format!("lost track of aria2: {e}"),
                        }
                    }
                    _ = shutdown.changed() => {
                        stop_gracefully(&shared, &mut running.child).await;
                        forwarder.abort();
                        shared.set_health(EngineHealth::Stopped);
                        return;
                    }
                }
            }
            Err(e) => e.to_string(),
        };
        forwarder.abort();

        failures += 1;
        tracing::warn!(attempt = failures, %reason, "aria2 down");
        if failures > MAX_RESTART_ATTEMPTS {
            shared.set_health(EngineHealth::Unavailable {
                reason: format!("aria2 keeps failing: {reason}"),
            });
            return;
        }
        shared.set_health(EngineHealth::Restarting {
            attempt: failures,
            reason,
        });
        let backoff = Duration::from_secs(1 << failures.min(5));
        tokio::select! {
            () = tokio::time::sleep(backoff) => {}
            _ = shutdown.changed() => break,
        }
    }
    shared.set_health(EngineHealth::Stopped);
}

/// Stops aria2 so every partial download can resume later.
///
/// `aria2.shutdown`/`forceShutdown` take ~4 s to exit and keep transferring
/// meanwhile (measured with aria2 1.37), which can finish a download and
/// delete its control file. Instead: pause everything (aria2 writes control
/// files as transfers stop), wait until nothing is active, then SIGTERM,
/// which exits in milliseconds. Kill only as a last resort.
async fn stop_gracefully(shared: &Shared, child: &mut tokio::process::Child) {
    let rpc = shared.rpc.write().await.take();
    if let Some(rpc) = &rpc {
        let _ = rpc.call("aria2.forcePauseAll", vec![]).await;
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            match rpc.call("aria2.tellActive", vec![json!(["gid"])]).await {
                Ok(Value::Array(active)) if active.is_empty() => break,
                Ok(_) => tokio::time::sleep(Duration::from_millis(25)).await,
                Err(_) => break,
            }
        }
    }
    request_exit(child, rpc.as_deref()).await;
    if tokio::time::timeout(GRACEFUL_SHUTDOWN, child.wait())
        .await
        .is_ok()
    {
        tracing::info!("aria2 stopped");
    } else {
        tracing::warn!("aria2 did not stop in time; killing it");
        let _ = child.kill().await;
    }
}

#[cfg(unix)]
#[allow(clippy::unused_async)] // async to share a signature with the non-Unix variant
async fn request_exit(child: &tokio::process::Child, _rpc: Option<&RpcClient>) {
    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;
    if let Some(pid) = child.id().and_then(|id| i32::try_from(id).ok()) {
        let _ = kill(Pid::from_raw(pid), Signal::SIGTERM);
    }
}

#[cfg(not(unix))]
async fn request_exit(_child: &tokio::process::Child, rpc: Option<&RpcClient>) {
    if let Some(rpc) = rpc {
        let _ = rpc.call("aria2.forceShutdown", vec![]).await;
    }
}

async fn forward_notifications(
    mut rx: mpsc::UnboundedReceiver<Notification>,
    events: mpsc::UnboundedSender<EngineEvent>,
) {
    while let Some(n) = rx.recv().await {
        if let Some(event) = task_event(&n.method) {
            let _ = events.send(EngineEvent::Task {
                engine_ref: EngineRef(n.gid),
                event,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rdownloader_core::download::{Checksum, ChecksumAlgorithm, HttpHeader};

    #[test]
    fn add_options_map_every_request_field() {
        let request = EngineAddRequest {
            engine_ref: EngineRef("00000000000000ab".into()),
            url: "https://example.com/a".parse().unwrap(),
            destination_dir: PathBuf::from("/tmp/dl"),
            filename: Some("a.bin".into()),
            headers: vec![HttpHeader {
                name: "Referer".into(),
                value: "https://example.com".into(),
            }],
            checksum: Some(Checksum {
                algorithm: ChecksumAlgorithm::Sha256,
                digest: "ab".repeat(32),
            }),
            start_paused: true,
            connections: Some(20),
            speed_limit_bps: Some(1024),
            media: None,
        };
        let o = add_options(&request);
        assert_eq!(o["gid"], "00000000000000ab");
        assert_eq!(o["dir"], "/tmp/dl");
        assert_eq!(o["out"], "a.bin");
        assert_eq!(o["pause"], "true");
        assert_eq!(o["split"], "20");
        assert_eq!(o["max-connection-per-server"], "16");
        assert_eq!(o["max-download-limit"], "1024");
        assert_eq!(o["header"][0], "Referer: https://example.com");
        assert!(o["checksum"].as_str().unwrap().starts_with("sha-256="));
    }

    #[test]
    fn minimal_request_sets_only_gid_and_dir() {
        let request = EngineAddRequest {
            engine_ref: EngineRef("1".into()),
            url: "https://example.com/a".parse().unwrap(),
            destination_dir: PathBuf::from("/tmp"),
            filename: None,
            headers: vec![],
            checksum: None,
            start_paused: false,
            connections: None,
            speed_limit_bps: None,
            media: None,
        };
        let o = add_options(&request);
        assert_eq!(o.len(), 2);
    }

    #[test]
    fn rpc_errors_map_to_engine_errors() {
        assert!(matches!(
            map_rpc_error(RpcError::Remote {
                code: 1,
                message: "GID 1 is not found".into()
            }),
            EngineError::NotFound(_)
        ));
        assert!(matches!(
            map_rpc_error(RpcError::Disconnected),
            EngineError::Unavailable(_)
        ));
        assert!(matches!(
            map_rpc_error(RpcError::Remote {
                code: 1,
                message: "Unauthorized".into()
            }),
            EngineError::Rejected(_)
        ));
    }
}
