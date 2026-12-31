//! [`YtDlpEngine`]: yt-dlp download jobs behind the `DownloadEngine` trait,
//! plus extraction through `MediaExtractor`.
//!
//! Each download runs as its own `yt-dlp` process. Intermediate files live
//! in a per-download folder (`<destination>/.rdownloader-<ref>`), so pausing
//! (stopping the process) keeps resumable partial files and cancelling can
//! remove everything. A queue limits how many run at once.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use rdownloader_core::download::{DownloadError, GlobalStats, QueuePosition};
use rdownloader_core::engine::{
    DownloadEngine, EngineAddRequest, EngineError, EngineEvent, EngineHealth, EngineKind,
    EngineRef, EngineSnapshot, EngineTaskEvent, EngineTaskState,
};
use rdownloader_core::engine_settings::EngineSettings;
use rdownloader_core::media::{
    ExtractionError, ExtractionErrorKind, MediaExtractionResult, MediaExtractor,
};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, watch};
use url::Url;

use crate::args::download_args;
use crate::extract;
use crate::progress::{self, Line};
use crate::tools::{self, Tools};

pub const ENV_YTDLP: &str = "RDOWNLOADER_YTDLP";
pub const ENV_FFMPEG: &str = "RDOWNLOADER_FFMPEG";
const TEMP_PREFIX: &str = ".rdownloader-";

#[derive(Debug, Clone, Default)]
pub struct YtDlpConfig {
    /// Explicit binaries; `None` searches the usual places.
    pub ytdlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
}

#[derive(Clone)]
pub struct YtDlpEngine {
    shared: Arc<Shared>,
}

struct Shared {
    tools: Option<Tools>,
    health: Mutex<EngineHealth>,
    settings: Mutex<EngineSettings>,
    /// Global speed limit (0 = none). Running jobs watch it.
    limit: watch::Sender<u64>,
    jobs: Mutex<Jobs>,
    events: mpsc::UnboundedSender<EngineEvent>,
}

#[derive(Default)]
struct Jobs {
    map: HashMap<String, Job>,
    waiting: VecDeque<String>,
}

struct Job {
    request: EngineAddRequest,
    state: EngineTaskState,
    downloaded: u64,
    total: Option<u64>,
    speed: u64,
    file_path: Option<PathBuf>,
    error: Option<DownloadError>,
    /// Stops the running process (pause/cancel/shutdown).
    stop: Option<watch::Sender<bool>>,
    /// Incremented per run so a stale process can't overwrite a newer state.
    run: u64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn temp_dir(request: &EngineAddRequest) -> PathBuf {
    request
        .destination_dir
        .join(format!("{TEMP_PREFIX}{}", request.engine_ref.as_str()))
}

impl YtDlpEngine {
    /// Finds the tools and reports readiness. Events go to `events`.
    #[must_use]
    pub fn start(
        config: &YtDlpConfig,
        settings: EngineSettings,
        events: mpsc::UnboundedSender<EngineEvent>,
    ) -> Self {
        let ytdlp = tools::locate("yt-dlp", config.ytdlp.as_deref(), ENV_YTDLP);
        let ffmpeg = tools::locate("ffmpeg", config.ffmpeg.as_deref(), ENV_FFMPEG);
        let tools = ytdlp.map(|ytdlp| Tools { ytdlp, ffmpeg });
        let health = if tools.is_some() {
            EngineHealth::Starting
        } else {
            EngineHealth::Unavailable {
                reason: "yt-dlp was not found. Install it with `brew install yt-dlp`.".into(),
            }
        };
        let shared = Arc::new(Shared {
            tools,
            health: Mutex::new(health.clone()),
            limit: watch::Sender::new(settings.max_overall_download_limit_bps),
            settings: Mutex::new(settings),
            jobs: Mutex::new(Jobs::default()),
            events,
        });
        let _ = shared.events.send(EngineEvent::Health(health));
        if let Some(tools) = shared.tools.clone() {
            let shared = shared.clone();
            tokio::spawn(async move {
                let version = Command::new(&tools.ytdlp)
                    .args(["--ignore-config", "--version"])
                    .output()
                    .await
                    .ok()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| "unknown".into());
                let health = EngineHealth::Running { version };
                *lock(&shared.health) = health.clone();
                let _ = shared.events.send(EngineEvent::Health(health));
                let _ = shared.events.send(EngineEvent::Ready);
            });
        }
        Self { shared }
    }

    fn tools(&self) -> Result<&Tools, EngineError> {
        self.shared.tools.as_ref().ok_or_else(|| {
            EngineError::Unavailable(
                "yt-dlp was not found. Install it with `brew install yt-dlp`.".into(),
            )
        })
    }

    fn emit(&self, engine_ref: &str, event: EngineTaskEvent) {
        emit(&self.shared, engine_ref, event);
    }
}

fn emit(shared: &Shared, engine_ref: &str, event: EngineTaskEvent) {
    let _ = shared.events.send(EngineEvent::Task {
        engine_ref: EngineRef(engine_ref.to_owned()),
        event,
    });
}

/// Starts waiting jobs while there are free slots.
fn pump(shared: &Arc<Shared>) {
    let Some(tools) = shared.tools.clone() else {
        return;
    };
    let limit = lock(&shared.settings).max_concurrent_downloads.max(1) as usize;
    let mut to_start = Vec::new();
    {
        let mut jobs = lock(&shared.jobs);
        let mut active = jobs
            .map
            .values()
            .filter(|j| j.state == EngineTaskState::Active)
            .count();
        while active < limit {
            let Some(gid) = jobs.waiting.pop_front() else {
                break;
            };
            let Some(job) = jobs.map.get_mut(&gid) else {
                continue;
            };
            if job.state != EngineTaskState::Waiting {
                continue;
            }
            let (stop, stop_rx) = watch::channel(false);
            job.state = EngineTaskState::Active;
            job.stop = Some(stop);
            job.run += 1;
            job.speed = 0;
            active += 1;
            to_start.push((gid, job.run, job.request.clone(), stop_rx));
        }
    }
    for (gid, run, request, stop_rx) in to_start {
        emit(shared, &gid, EngineTaskEvent::Extracting);
        tokio::spawn(run_job(
            shared.clone(),
            tools.clone(),
            gid,
            run,
            request,
            stop_rx,
        ));
    }
}

/// How one yt-dlp process ended.
enum Ended {
    Stopped,
    /// The speed limit changed; yt-dlp only reads it at startup.
    LimitChanged,
    Exited,
}

/// Runs one download to completion, failure or stop, restarting yt-dlp (which
/// continues its partial file) when the speed limit changes meanwhile.
async fn run_job(
    shared: Arc<Shared>,
    tools: Tools,
    gid: String,
    run: u64,
    request: EngineAddRequest,
    mut stop: watch::Receiver<bool>,
) {
    let mut limit = shared.limit.subscribe();
    let mut flags = RunFlags::default();
    while run_process(
        &shared, &tools, &gid, run, &request, &mut stop, &mut limit, &mut flags,
    )
    .await
    {}
}

/// Runs yt-dlp once. Returns whether to start it again with a new limit.
#[allow(clippy::too_many_arguments)]
async fn run_process(
    shared: &Arc<Shared>,
    tools: &Tools,
    gid: &str,
    run: u64,
    request: &EngineAddRequest,
    stop: &mut watch::Receiver<bool>,
    limit: &mut watch::Receiver<u64>,
    flags: &mut RunFlags,
) -> bool {
    let temp = temp_dir(request);
    let global_limit = *limit.borrow_and_update();
    let args = download_args(request, &temp, tools.ffmpeg.as_deref(), global_limit);
    let spawned = Command::new(&tools.ytdlp)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => {
            finish(
                shared,
                gid,
                run,
                Err(DownloadError {
                    code: "ytdlp:spawn".into(),
                    message: format!("couldn't start yt-dlp: {e}"),
                }),
            );
            return false;
        }
    };
    let output = Output::capture(&mut child);
    let tail = output.tail.clone();
    let mut lines = output.lines;
    let ended = loop {
        tokio::select! {
            line = lines.recv() => match line {
                Some(line) => handle_line(shared, gid, run, &line, flags),
                // Both streams closed: the process is exiting.
                None => break Ended::Exited,
            },
            _ = stop.changed() => break Ended::Stopped,
            // Merging and converting use no bandwidth; let them finish.
            Ok(()) = limit.changed(), if !flags.processing => {
                if *limit.borrow() != global_limit {
                    break Ended::LimitChanged;
                }
            }
        }
    };
    let (stdout_task, stderr_task) = (output.stdout_task, output.stderr_task);

    if !matches!(ended, Ended::Exited) {
        stop_process(&mut child).await;
        let _ = tokio::join!(stdout_task, stderr_task);
        // When stopped, the command that did it already set the state. That
        // may also have happened while restarting for a new limit.
        return matches!(ended, Ended::LimitChanged) && !*stop.borrow();
    }
    let status = child.wait().await;
    let _ = tokio::join!(stdout_task, stderr_task);
    let result = match status {
        Ok(s) if s.success() => Ok(()),
        _ => {
            let stderr = lock(&tail).iter().cloned().collect::<Vec<_>>().join("\n");
            let e = extract::classify(&stderr);
            Err(DownloadError {
                code: format!("ytdlp:{}", kind_code(e.kind)),
                message: e.message,
            })
        }
    };
    if result.is_ok() {
        let _ = tokio::fs::remove_dir_all(&temp).await;
    }
    finish(shared, gid, run, result);
    false
}

/// yt-dlp's two output streams merged into one line channel. Download
/// progress arrives on stdout; post-processing progress and errors on
/// stderr. The last stderr lines are kept for error messages.
struct Output {
    lines: mpsc::UnboundedReceiver<String>,
    tail: Arc<Mutex<VecDeque<String>>>,
    stdout_task: tokio::task::JoinHandle<()>,
    stderr_task: tokio::task::JoinHandle<()>,
}

impl Output {
    fn capture(child: &mut tokio::process::Child) -> Self {
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");
        let (line_tx, lines) = mpsc::unbounded_channel::<String>();
        let tail = Arc::new(Mutex::new(VecDeque::<String>::new()));
        let out_tx = line_tx.clone();
        let stdout_task = tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = out_tx.send(line);
            }
        });
        let tail_writer = tail.clone();
        let stderr_task = tokio::spawn(async move {
            let mut reader = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                tracing::debug!(target: "yt-dlp", "{line}");
                {
                    let mut t = lock(&tail_writer);
                    if t.len() == 20 {
                        t.pop_front();
                    }
                    t.push_back(line.clone());
                }
                let _ = line_tx.send(line);
            }
        });
        Self {
            lines,
            tail,
            stdout_task,
            stderr_task,
        }
    }
}

#[derive(Default)]
struct RunFlags {
    started: bool,
    processing: bool,
}

/// Applies one output line to the job and emits lifecycle events once each.
fn handle_line(shared: &Shared, gid: &str, run: u64, line: &str, flags: &mut RunFlags) {
    match progress::parse(line) {
        Line::Progress {
            downloaded,
            total,
            speed,
        } => {
            update(shared, gid, run, |job| {
                job.downloaded = downloaded;
                job.total = total.or(job.total);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                {
                    job.speed = speed.map_or(0, |s| s as u64);
                }
            });
            if !flags.started {
                flags.started = true;
                emit(shared, gid, EngineTaskEvent::Started);
            }
        }
        Line::PostProcess(Some(_)) if !flags.processing => {
            flags.processing = true;
            update(shared, gid, run, |job| job.speed = 0);
            if !flags.started {
                flags.started = true;
                emit(shared, gid, EngineTaskEvent::Started);
            }
            emit(shared, gid, EngineTaskEvent::Processing);
        }
        Line::FinalPath(path) => update(shared, gid, run, |job| job.file_path = Some(path)),
        _ => {}
    }
}

fn kind_code(kind: ExtractionErrorKind) -> &'static str {
    match kind {
        ExtractionErrorKind::Unsupported => "unsupported",
        ExtractionErrorKind::LoginRequired => "login-required",
        ExtractionErrorKind::GeoRestricted => "geo-restricted",
        ExtractionErrorKind::Drm => "drm",
        ExtractionErrorKind::Live => "live",
        ExtractionErrorKind::Network => "network",
        ExtractionErrorKind::ExtractorOutdated => "extractor-outdated",
        ExtractionErrorKind::Unavailable => "unavailable",
        ExtractionErrorKind::Timeout => "timeout",
        ExtractionErrorKind::ToolMissing => "tool-missing",
        ExtractionErrorKind::Failed => "failed",
    }
}

/// Graceful stop (SIGTERM lets yt-dlp keep its partial file), then kill.
async fn stop_process(child: &mut tokio::process::Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id().and_then(|id| i32::try_from(id).ok()) {
        let _ = nix::sys::signal::kill(
            nix::unistd::Pid::from_raw(pid),
            nix::sys::signal::Signal::SIGTERM,
        );
    }
    if tokio::time::timeout(std::time::Duration::from_secs(5), child.wait())
        .await
        .is_err()
    {
        let _ = child.kill().await;
    }
}

fn update(shared: &Shared, gid: &str, run: u64, f: impl FnOnce(&mut Job)) {
    if let Some(job) = lock(&shared.jobs).map.get_mut(gid)
        && job.run == run
    {
        f(job);
    }
}

/// Records the outcome of a run that ended on its own.
fn finish(shared: &Arc<Shared>, gid: &str, run: u64, result: Result<(), DownloadError>) {
    let event = {
        let mut jobs = lock(&shared.jobs);
        let Some(job) = jobs.map.get_mut(gid) else {
            return;
        };
        if job.run != run || job.state != EngineTaskState::Active {
            return;
        }
        job.stop = None;
        job.speed = 0;
        match result {
            Ok(()) => {
                job.state = EngineTaskState::Complete;
                if let Some(total) = job.total {
                    job.downloaded = total;
                }
                EngineTaskEvent::Completed
            }
            Err(e) => {
                job.state = EngineTaskState::Error;
                job.error = Some(e);
                EngineTaskEvent::Failed
            }
        }
    };
    emit(shared, gid, event);
    pump(shared);
}

fn snapshot(gid: &str, job: &Job) -> EngineSnapshot {
    EngineSnapshot {
        engine_ref: EngineRef(gid.to_owned()),
        state: job.state,
        total_bytes: job.total,
        downloaded_bytes: job.downloaded,
        speed_bps: job.speed,
        connections: u32::from(job.state == EngineTaskState::Active),
        file_path: job.file_path.clone(),
        error: job.error.clone(),
    }
}

async fn remove_temp(dir: PathBuf) {
    // Only ever our own per-download folder.
    if dir
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with(TEMP_PREFIX))
    {
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}

#[async_trait]
impl DownloadEngine for YtDlpEngine {
    fn kind(&self) -> EngineKind {
        EngineKind::YtDlp
    }

    fn new_ref(&self) -> EngineRef {
        use std::fmt::Write as _;
        let mut bytes = [0u8; 8];
        getrandom::fill(&mut bytes).expect("the OS random number generator is unavailable");
        EngineRef(bytes.iter().fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        }))
    }

    async fn add(&self, request: EngineAddRequest) -> Result<(), EngineError> {
        self.tools()?;
        if request.media.is_none() {
            return Err(EngineError::Rejected(
                "yt-dlp downloads need a media selection".into(),
            ));
        }
        let gid = request.engine_ref.0.clone();
        let paused = request.start_paused;
        {
            let mut jobs = lock(&self.shared.jobs);
            if jobs
                .map
                .get(&gid)
                .is_some_and(|j| j.state == EngineTaskState::Active)
            {
                return Err(EngineError::Rejected(format!(
                    "download {gid} is already running"
                )));
            }
            jobs.map.insert(
                gid.clone(),
                Job {
                    request,
                    state: if paused {
                        EngineTaskState::Paused
                    } else {
                        EngineTaskState::Waiting
                    },
                    downloaded: 0,
                    total: None,
                    speed: 0,
                    file_path: None,
                    error: None,
                    stop: None,
                    run: 0,
                },
            );
            if !paused {
                jobs.waiting.push_back(gid);
            }
        }
        pump(&self.shared);
        Ok(())
    }

    async fn pause(&self, engine_ref: &EngineRef) -> Result<(), EngineError> {
        {
            let mut jobs = lock(&self.shared.jobs);
            let job = jobs
                .map
                .get_mut(&engine_ref.0)
                .ok_or_else(|| EngineError::NotFound(engine_ref.0.clone()))?;
            match job.state {
                EngineTaskState::Active | EngineTaskState::Waiting => {
                    job.state = EngineTaskState::Paused;
                    job.speed = 0;
                    if let Some(stop) = job.stop.take() {
                        let _ = stop.send(true);
                    }
                }
                EngineTaskState::Paused => return Ok(()),
                _ => return Err(EngineError::Rejected("download can't be paused now".into())),
            }
            jobs.waiting.retain(|g| g != &engine_ref.0);
        }
        self.emit(&engine_ref.0, EngineTaskEvent::Paused);
        pump(&self.shared);
        Ok(())
    }

    async fn resume(&self, engine_ref: &EngineRef) -> Result<(), EngineError> {
        {
            let mut jobs = lock(&self.shared.jobs);
            let job = jobs
                .map
                .get_mut(&engine_ref.0)
                .ok_or_else(|| EngineError::NotFound(engine_ref.0.clone()))?;
            match job.state {
                EngineTaskState::Paused => job.state = EngineTaskState::Waiting,
                EngineTaskState::Waiting | EngineTaskState::Active => return Ok(()),
                _ => return Err(EngineError::NotFound(engine_ref.0.clone())),
            }
            jobs.waiting.push_back(engine_ref.0.clone());
        }
        pump(&self.shared);
        Ok(())
    }

    async fn cancel(&self, engine_ref: &EngineRef) -> Result<(), EngineError> {
        let temp = {
            let mut jobs = lock(&self.shared.jobs);
            let job = jobs
                .map
                .get_mut(&engine_ref.0)
                .ok_or_else(|| EngineError::NotFound(engine_ref.0.clone()))?;
            job.state = EngineTaskState::Removed;
            job.speed = 0;
            if let Some(stop) = job.stop.take() {
                let _ = stop.send(true);
            }
            let temp = temp_dir(&job.request);
            jobs.waiting.retain(|g| g != &engine_ref.0);
            temp
        };
        self.emit(&engine_ref.0, EngineTaskEvent::Stopped);
        // Give the process a moment to exit, then remove its files.
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            remove_temp(temp).await;
        });
        pump(&self.shared);
        Ok(())
    }

    async fn forget(&self, engine_ref: &EngineRef) -> Result<(), EngineError> {
        let mut jobs = lock(&self.shared.jobs);
        if jobs
            .map
            .get(&engine_ref.0)
            .is_some_and(|j| j.state == EngineTaskState::Active)
        {
            return Err(EngineError::Rejected("download is running".into()));
        }
        jobs.map
            .remove(&engine_ref.0)
            .map(|_| ())
            .ok_or_else(|| EngineError::NotFound(engine_ref.0.clone()))
    }

    async fn reposition(
        &self,
        engine_ref: &EngineRef,
        position: QueuePosition,
    ) -> Result<(), EngineError> {
        let mut jobs = lock(&self.shared.jobs);
        let Some(index) = jobs.waiting.iter().position(|g| g == &engine_ref.0) else {
            return Err(EngineError::NotFound(engine_ref.0.clone()));
        };
        if let Some(gid) = jobs.waiting.remove(index) {
            match position {
                QueuePosition::Front => jobs.waiting.push_front(gid),
                QueuePosition::Back => jobs.waiting.push_back(gid),
            }
        }
        Ok(())
    }

    async fn status(&self, engine_ref: &EngineRef) -> Result<EngineSnapshot, EngineError> {
        lock(&self.shared.jobs)
            .map
            .get(&engine_ref.0)
            .map(|job| snapshot(&engine_ref.0, job))
            .ok_or_else(|| EngineError::NotFound(engine_ref.0.clone()))
    }

    async fn active(&self) -> Result<Vec<EngineSnapshot>, EngineError> {
        Ok(lock(&self.shared.jobs)
            .map
            .iter()
            .filter(|(_, j)| j.state == EngineTaskState::Active)
            .map(|(gid, job)| snapshot(gid, job))
            .collect())
    }

    async fn global_stats(&self) -> Result<GlobalStats, EngineError> {
        let jobs = lock(&self.shared.jobs);
        let count = |s: EngineTaskState| {
            u32::try_from(jobs.map.values().filter(|j| j.state == s).count()).unwrap_or(u32::MAX)
        };
        Ok(GlobalStats {
            download_speed_bps: jobs.map.values().map(|j| j.speed).sum(),
            active: count(EngineTaskState::Active),
            waiting: count(EngineTaskState::Waiting),
            stopped: count(EngineTaskState::Complete) + count(EngineTaskState::Error),
        })
    }

    async fn apply_settings(&self, settings: &EngineSettings) -> Result<(), EngineError> {
        *lock(&self.shared.settings) = settings.clone();
        let limit = settings.max_overall_download_limit_bps;
        self.shared.limit.send_if_modified(|current| {
            let changed = *current != limit;
            *current = limit;
            changed
        });
        pump(&self.shared);
        Ok(())
    }

    fn health(&self) -> EngineHealth {
        lock(&self.shared.health).clone()
    }

    async fn shutdown(&self) {
        let stops: Vec<_> = {
            let mut jobs = lock(&self.shared.jobs);
            jobs.waiting.clear();
            jobs.map
                .values_mut()
                .filter_map(|j| {
                    if j.state == EngineTaskState::Active {
                        // Left resumable: the manager resubmits it next start.
                        j.state = EngineTaskState::Paused;
                    }
                    j.stop.take()
                })
                .collect()
        };
        for stop in stops {
            let _ = stop.send(true);
        }
        // Let processes exit (SIGTERM, up to 5 s each, in parallel).
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        *lock(&self.shared.health) = EngineHealth::Stopped;
    }
}

#[async_trait]
impl MediaExtractor for YtDlpEngine {
    async fn extract(&self, url: &Url) -> Result<MediaExtractionResult, ExtractionError> {
        let tools = self
            .tools()
            .map_err(|e| ExtractionError::new(ExtractionErrorKind::ToolMissing, e.to_string()))?;
        extract::run(&tools.ytdlp, url.as_str()).await
    }
}
