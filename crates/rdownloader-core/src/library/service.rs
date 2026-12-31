//! Background processing for the library. Completed downloads are queued
//! and handled by a small pool of workers (ffprobe, thumbnail, category,
//! hashes, optional move into a category folder), so large files never block
//! commands or the UI.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;

use super::categorize::{CategoryInput, categorize};
use super::repo::{ItemSource, LibraryRepository, Processed};
use super::{
    Category, LIBRARY_SETTINGS_KEY, LibraryItem, LibraryPage, LibraryQuery, LibrarySettings,
    MediaProber, ProbeError, ProbeInfo, ProcessingStatus, hash, organize,
};
use crate::db::Database;
use crate::download::{DownloadId, DownloadOrigin, DownloadState};
use crate::error::Result;
use crate::manager::{DownloadManager, ManagerEvent};
use crate::playlist::sanitize_component;
use crate::settings::SettingsRepository;

const WORKERS: usize = 2;
const RECENT: u32 = 8;

/// Something in the library changed; the UI refreshes its view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryEvent {
    Changed(Option<DownloadId>),
}

#[derive(Debug, Clone, Copy)]
struct Job {
    id: DownloadId,
    /// Newly completed: move into the category folder if configured.
    organize: bool,
}

#[derive(Clone)]
pub struct LibraryService {
    inner: Arc<Inner>,
}

struct Inner {
    repo: LibraryRepository,
    settings: SettingsRepository,
    manager: DownloadManager,
    prober: Arc<dyn MediaProber>,
    thumbs: PathBuf,
    tx: mpsc::UnboundedSender<Job>,
    rx: tokio::sync::Mutex<mpsc::UnboundedReceiver<Job>>,
    /// Queued jobs and whether each should be organised.
    queued: Mutex<HashMap<DownloadId, bool>>,
    /// Downloads completed after this are "new" (eligible for organising).
    started: std::sync::OnceLock<chrono::DateTime<chrono::Utc>>,
    events: broadcast::Sender<LibraryEvent>,
    shutdown: watch::Sender<bool>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl LibraryService {
    /// `thumbs` is the folder for generated thumbnails (`<id>.jpg`).
    #[must_use]
    pub fn new(
        db: Database,
        manager: DownloadManager,
        prober: Arc<dyn MediaProber>,
        thumbs: PathBuf,
    ) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        Self {
            inner: Arc::new(Inner {
                repo: LibraryRepository::new(db.clone()),
                settings: SettingsRepository::new(db),
                manager,
                prober,
                thumbs,
                tx,
                rx: tokio::sync::Mutex::new(rx),
                queued: Mutex::new(HashMap::new()),
                started: std::sync::OnceLock::new(),
                events: broadcast::channel(64).0,
                shutdown: watch::channel(false).0,
                tasks: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Starts the workers, follows the download manager, and queues anything
    /// not processed yet (including downloads finished before this phase).
    pub fn start(&self) {
        let _ = self.inner.started.set(chrono::Utc::now());
        let mut tasks = lock(&self.inner.tasks);
        for _ in 0..WORKERS {
            let me = self.clone();
            tasks.push(tokio::spawn(async move { me.work().await }));
        }
        let me = self.clone();
        let rx = self.inner.manager.subscribe();
        tasks.push(tokio::spawn(async move { me.follow(rx).await }));
        let me = self.clone();
        tasks.push(tokio::spawn(async move {
            if let Err(e) = me.catch_up().await {
                tracing::warn!(error = %e, "library catch-up failed");
            }
        }));
    }

    pub async fn shutdown(&self) {
        let _ = self.inner.shutdown.send(true);
        let tasks: Vec<_> = lock(&self.inner.tasks).drain(..).collect();
        for t in tasks {
            t.abort();
            let _ = t.await;
        }
    }

    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<LibraryEvent> {
        self.inner.events.subscribe()
    }

    /// Path of a generated thumbnail (it may not exist).
    #[must_use]
    pub fn thumbnail_path(&self, id: DownloadId) -> PathBuf {
        self.inner.thumbs.join(format!("{id}.jpg"))
    }

    pub async fn list(&self, query: &LibraryQuery) -> Result<LibraryPage> {
        let repo = &self.inner.repo;
        let (mut items, total) = repo.list(query).await?;
        self.refresh_missing(&mut items).await?;
        let counts = repo.counts(query.search.as_deref()).await?;
        let mut recent = repo.recent(RECENT).await?;
        self.refresh_missing(&mut recent).await?;
        Ok(LibraryPage {
            items,
            total,
            counts,
            recent,
            pending: repo.pending_count().await?,
            tools_available: self.inner.prober.available(),
        })
    }

    pub async fn item(&self, id: DownloadId) -> Result<LibraryItem> {
        self.inner.repo.get(id).await
    }

    /// Sets (or with `None` clears) the user's category for an item.
    pub async fn set_category(
        &self,
        id: DownloadId,
        category: Option<Category>,
    ) -> Result<LibraryItem> {
        self.inner.repo.set_override(id, category).await?;
        self.changed(Some(id));
        self.inner.repo.get(id).await
    }

    /// Processes failed and missing items again.
    pub async fn rescan(&self) -> Result<u32> {
        let ids = self.inner.repo.requeue_problems().await?;
        let n = u32::try_from(ids.len()).unwrap_or(u32::MAX);
        for (id, _) in ids {
            self.push(Job {
                id,
                organize: false,
            });
        }
        self.changed(None);
        Ok(n)
    }

    pub async fn settings(&self) -> Result<LibrarySettings> {
        Ok(self
            .inner
            .settings
            .get::<LibrarySettings>(LIBRARY_SETTINGS_KEY)
            .await?
            .unwrap_or_default())
    }

    pub async fn update_settings(&self, settings: LibrarySettings) -> Result<LibrarySettings> {
        settings.validate()?;
        self.inner
            .settings
            .set(LIBRARY_SETTINGS_KEY, &settings)
            .await?;
        Ok(settings)
    }

    fn changed(&self, id: Option<DownloadId>) {
        let _ = self.inner.events.send(LibraryEvent::Changed(id));
    }

    /// Queues a job once; a second request only upgrades `organize`.
    fn push(&self, job: Job) {
        let mut queued = lock(&self.inner.queued);
        if let Some(organize) = queued.get_mut(&job.id) {
            *organize |= job.organize;
        } else {
            queued.insert(job.id, job.organize);
            let _ = self.inner.tx.send(job);
        }
    }

    async fn catch_up(&self) -> Result<()> {
        let added = self.inner.repo.backfill().await?;
        if added > 0 {
            tracing::info!(added, "existing downloads added to the library");
        }
        // Anything completed since the service started is a new download
        // (it can be seen here before its completion event arrives).
        for (id, completed_at) in self.inner.repo.pending().await? {
            self.push(Job {
                id,
                organize: self.inner.started.get().is_some_and(|s| completed_at >= *s),
            });
        }
        Ok(())
    }

    async fn follow(&self, mut rx: broadcast::Receiver<ManagerEvent>) {
        let mut stop = self.inner.shutdown.subscribe();
        loop {
            let event = tokio::select! {
                e = rx.recv() => e,
                _ = stop.changed() => return,
            };
            match event {
                Ok(ManagerEvent::Task(task)) => {
                    if let DownloadState::Completed { completed_at } = task.state {
                        // Moves by the library itself republish the task; only
                        // new completions are queued.
                        let known = self.inner.repo.get(task.id).await.ok();
                        if known.is_none_or(|i| i.added_at != completed_at) {
                            match self.inner.repo.enqueue(task.id, completed_at).await {
                                Ok(()) => {
                                    self.push(Job {
                                        id: task.id,
                                        organize: true,
                                    });
                                    self.changed(Some(task.id));
                                }
                                Err(e) => {
                                    tracing::warn!(error = %e, "could not queue library item");
                                }
                            }
                        }
                    }
                }
                Ok(ManagerEvent::Removed(id)) => {
                    let _ = tokio::fs::remove_file(self.thumbnail_path(id)).await;
                    self.changed(Some(id));
                }
                Ok(_) => {}
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    tracing::debug!(n, "library missed manager events; catching up");
                    let _ = self.catch_up().await;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            }
        }
    }

    async fn work(&self) {
        loop {
            let job = {
                let mut rx = self.inner.rx.lock().await;
                rx.recv().await
            };
            let Some(mut job) = job else { return };
            if let Some(organize) = lock(&self.inner.queued).remove(&job.id) {
                job.organize = organize;
            }
            if *self.inner.shutdown.borrow() {
                return;
            }
            match self.process(job).await {
                Ok(()) => self.changed(Some(job.id)),
                Err(crate::error::CoreError::NotFound(_)) => {}
                Err(e) => {
                    tracing::warn!(id = %job.id, error = %e, "library processing failed");
                    let failed = Processed {
                        status: Some(ProcessingStatus::Failed),
                        error: Some(e.to_string()),
                        ..Processed::default()
                    };
                    if self.inner.repo.save(job.id, &failed).await.is_ok() {
                        self.changed(Some(job.id));
                    }
                }
            }
        }
    }

    async fn process(&self, job: Job) -> Result<()> {
        let src = self.inner.repo.source(job.id).await?;
        let mut path = src.file_path.clone();
        let filename = path
            .as_deref()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .or_else(|| src.filename.clone())
            .unwrap_or_default();
        let extension = Path::new(&filename)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase());
        let title = src
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| {
                Path::new(&filename)
                    .file_stem()
                    .map_or_else(|| filename.clone(), |s| s.to_string_lossy().into_owned())
            });
        let mut out = Processed {
            title: title.clone(),
            filename: filename.clone(),
            ..Processed::default()
        };

        let size = match &path {
            Some(p) => tokio::fs::metadata(p).await.ok().map(|m| m.len()),
            None => None,
        };
        let Some(size) = size else {
            out.missing = true;
            out.category = Some(categorize(&input(&src, extension.as_deref(), None, &title)));
            out.status = Some(ProcessingStatus::Ready);
            return self.inner.repo.save(job.id, &out).await;
        };
        let file = path.clone().unwrap_or_default();
        out.size_bytes = Some(size);

        let probe = self.probe(&file, extension.as_deref(), &mut out).await;
        let category = categorize(&input(&src, extension.as_deref(), probe.as_ref(), &title));
        out.category = Some(category);
        out.has_thumbnail = self
            .thumbnail(job.id, &file, category, probe.as_ref())
            .await;
        self.hashes(job.id, &file, &mut out).await?;

        if job.organize
            && let Some(dir) = self
                .target_dir(&src, src.category_override.unwrap_or(category), &file)
                .await?
        {
            match organize::move_into(&file, &dir).await {
                Ok(moved) if moved != file => {
                    out.filename = moved
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or(filename);
                    self.inner.manager.relocate_file(job.id, &moved).await?;
                    path = Some(moved);
                }
                Ok(_) => {}
                Err(e) => {
                    out.error = Some(format!("couldn't move the file to {}: {e}", dir.display()));
                }
            }
        }
        tracing::debug!(id = %job.id, ?category, path = ?path, "library item processed");
        out.status = Some(ProcessingStatus::Ready);
        self.inner.repo.save(job.id, &out).await
    }

    async fn probe(
        &self,
        file: &Path,
        ext: Option<&str>,
        out: &mut Processed,
    ) -> Option<ProbeInfo> {
        const SKIP: &[&str] = &[
            "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "csv", "zip", "rar",
            "7z", "tar", "gz", "dmg", "pkg", "exe", "msi", "iso", "epub", "json", "xml", "html",
        ];
        if !self.inner.prober.available() || ext.is_some_and(|e| SKIP.contains(&e)) {
            return None;
        }
        match self.inner.prober.probe(file).await {
            Ok(info) => {
                out.container.clone_from(&info.container);
                out.duration_ms = info.duration.and_then(|d| {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    (d.is_finite() && d >= 0.0).then(|| (d * 1000.0).round() as u64)
                });
                out.bitrate = info.bitrate;
                out.acodec.clone_from(&info.audio_codec);
                if let Some(v) = &info.video {
                    out.vcodec.clone_from(&v.codec);
                    out.width = v.width;
                    out.height = v.height;
                }
                Some(info)
            }
            Err(ProbeError::ToolMissing) => None,
            Err(ProbeError::Failed(msg)) => {
                tracing::debug!(file = %file.display(), %msg, "ffprobe couldn't read the file");
                None
            }
        }
    }

    /// One frame at 10% of a video, cover art for audio, a scaled copy of
    /// an image. Returns whether a thumbnail exists afterwards.
    async fn thumbnail(
        &self,
        id: DownloadId,
        file: &Path,
        category: Category,
        probe: Option<&ProbeInfo>,
    ) -> bool {
        let Some(probe) = probe else { return false };
        let at = match category {
            Category::Video | Category::Course if probe.video.is_some() => probe
                .duration
                .filter(|d| d.is_finite() && *d > 0.0)
                .map_or(0.0, |d| d * 0.1),
            Category::Audio | Category::Podcast if probe.has_cover => 0.0,
            Category::Image if probe.video.is_some() => 0.0,
            _ => return false,
        };
        if tokio::fs::create_dir_all(&self.inner.thumbs).await.is_err() {
            return false;
        }
        let out = self.thumbnail_path(id);
        match self.inner.prober.thumbnail(file, at, &out).await {
            Ok(()) => tokio::fs::try_exists(&out).await.unwrap_or(false),
            Err(e) => {
                tracing::debug!(error = %e, file = %file.display(), "no thumbnail");
                false
            }
        }
    }

    /// Partial hash always; full hashes only when another item looks the
    /// same (same size and partial hash).
    async fn hashes(&self, id: DownloadId, file: &Path, out: &mut Processed) -> Result<()> {
        let hashes = match hash::partial(file).await {
            Ok(h) => h,
            Err(e) => {
                out.error = Some(format!("couldn't read the file: {e}"));
                return Ok(());
            }
        };
        out.partial_hash = Some(hashes.partial.clone());
        out.content_hash.clone_from(&hashes.full);
        let candidates = self
            .inner
            .repo
            .candidates(id, hashes.size, &hashes.partial)
            .await?;
        if candidates.is_empty() {
            return Ok(());
        }
        if out.content_hash.is_none() {
            out.content_hash = hash::full(file).await.ok();
        }
        for c in candidates {
            if c.content_hash.is_none()
                && let Some(p) = &c.file_path
                && let Ok(h) = hash::full(p).await
            {
                self.inner.repo.set_content_hash(c.id, &h).await?;
                self.changed(Some(c.id));
            }
        }
        Ok(())
    }

    /// The category folder when organising is on. A subfolder the file was
    /// saved in (a playlist's own, or one inside the default download folder)
    /// is kept inside the category folder.
    async fn target_dir(
        &self,
        src: &ItemSource,
        category: Category,
        file: &Path,
    ) -> Result<Option<PathBuf>> {
        let Some(mut dir) = self.settings().await?.folder_for(category) else {
            return Ok(None);
        };
        let Some(current) = file.parent() else {
            return Ok(Some(dir));
        };
        // Already in place, possibly in a subfolder.
        if current.starts_with(&dir) {
            return Ok(None);
        }
        let default_dir = self.inner.manager.default_download_dir().await?;
        if let Ok(subfolder) = current.strip_prefix(&default_dir) {
            dir.push(subfolder);
        } else if src.origin == Some(DownloadOrigin::Playlist)
            && let (Some(title), Some(parent)) = (&src.playlist_title, current.file_name())
            && parent.to_string_lossy() == sanitize_component(title)
        {
            dir.push(parent);
        }
        Ok(Some(dir))
    }

    async fn refresh_missing(&self, items: &mut [LibraryItem]) -> Result<()> {
        for item in items.iter_mut() {
            let exists = match &item.file_path {
                Some(p) => tokio::fs::try_exists(p).await.unwrap_or(false),
                None => false,
            };
            if exists == item.missing {
                self.inner.repo.set_missing(item.id, !exists).await?;
                item.missing = !exists;
            }
        }
        Ok(())
    }
}

fn input<'a>(
    src: &'a ItemSource,
    extension: Option<&'a str>,
    probe: Option<&'a ProbeInfo>,
    title: &'a str,
) -> CategoryInput<'a> {
    CategoryInput {
        extension,
        probe,
        title,
        url: &src.url,
        page_url: src.page_url.as_deref(),
        extractor: src.extractor.as_deref(),
        playlist_title: src.playlist_title.as_deref(),
        origin: src.origin,
    }
}
