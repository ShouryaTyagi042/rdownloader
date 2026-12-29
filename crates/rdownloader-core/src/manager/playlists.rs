//! Playlist import and batch downloading.

use std::path::PathBuf;

use super::DownloadManager;
use crate::download::{AddDownloadRequest, DownloadOrigin};
use crate::error::{CoreError, Result};
use crate::media::MediaInfo;
use crate::playlist::{
    FailedEntry, NameContext, PLAYLIST_DEFAULTS_KEY, PlaylistDefaults, PlaylistDownloadRequest,
    PlaylistDownloadResult, PlaylistSummary, PlaylistView, QueuedEntry, SkipReason, SkippedEntry,
    render_name, sanitize_component, validate_template,
};
use crate::task::TaskStatus;

const ACTIVE: [TaskStatus; 5] = [
    TaskStatus::Queued,
    TaskStatus::Extracting,
    TaskStatus::Downloading,
    TaskStatus::Processing,
    TaskStatus::Paused,
];

impl DownloadManager {
    /// Extracts a playlist URL and stores (or refreshes) its entries. A
    /// fetch of the same URL in the last few minutes is reused unless
    /// `refresh` is set.
    pub async fn import_playlist(&self, url: &str, refresh: bool) -> Result<PlaylistView> {
        let parsed = crate::validation::validate_url(url)?;
        let cached = if refresh {
            None
        } else {
            self.recent_playlist(&parsed)
        };
        let result = match cached {
            Some(r) => r,
            None => self.extract(url).await?,
        };
        let playlist = result.playlist.ok_or(CoreError::NotAPlaylist)?;
        let source = if result.webpage_url.is_empty() {
            url.trim().to_owned()
        } else {
            result.webpage_url
        };
        let id = self
            .inner
            .playlists
            .upsert(
                &source,
                &playlist.title,
                &result.extractor,
                result.thumbnail.as_deref(),
                &playlist.entries,
            )
            .await?;
        self.inner.playlists.get(&id).await
    }

    pub async fn playlist(&self, id: &str) -> Result<PlaylistView> {
        self.inner.playlists.get(id).await
    }

    pub async fn playlists(&self) -> Result<Vec<PlaylistSummary>> {
        self.inner.playlists.list().await
    }

    pub async fn playlist_defaults(&self) -> Result<PlaylistDefaults> {
        Ok(self
            .inner
            .settings
            .get::<PlaylistDefaults>(PLAYLIST_DEFAULTS_KEY)
            .await?
            .unwrap_or_default())
    }

    pub async fn update_playlist_defaults(
        &self,
        defaults: PlaylistDefaults,
    ) -> Result<PlaylistDefaults> {
        defaults.validate()?;
        self.inner
            .settings
            .set(PLAYLIST_DEFAULTS_KEY, &defaults)
            .await?;
        Ok(defaults)
    }

    /// Queues the chosen entries with one quality profile. Entries already
    /// downloaded, in progress or duplicated elsewhere are skipped (when
    /// asked), and a failure on one entry never stops the others.
    pub async fn download_playlist(
        &self,
        request: PlaylistDownloadRequest,
    ) -> Result<PlaylistDownloadResult> {
        let defaults = self.playlist_defaults().await?;
        let template = request.name_template.unwrap_or(defaults.name_template);
        validate_template(&template)?;
        let profile = request.profile.unwrap_or(defaults.profile);
        let subtitles = request.subtitles.unwrap_or(defaults.subtitles);
        let selection = profile.selection(&subtitles);
        selection.validate()?;
        let skip_existing = request.skip_existing.unwrap_or(defaults.skip_existing);

        let playlist = self.inner.playlists.get(&request.playlist_id).await?;
        let chosen: Vec<_> = match &request.entry_ids {
            Some(ids) => playlist
                .items
                .iter()
                .filter(|i| ids.contains(&i.entry_id))
                .collect(),
            None => playlist.items.iter().collect(),
        };
        let chosen_ids: Vec<String> = chosen.iter().map(|i| i.entry_id.clone()).collect();
        self.inner
            .playlists
            .set_selection(&playlist.id, &chosen_ids)
            .await?;

        let destination = self
            .batch_destination(
                request.destination_dir.as_deref(),
                request.subfolder.unwrap_or(defaults.subfolder),
                &playlist.title,
            )
            .await?;

        let total = u32::try_from(playlist.items.len()).unwrap_or(u32::MAX);
        let mut result = PlaylistDownloadResult::default();
        for item in chosen {
            if skip_existing
                && let Some(reason) = self.skip_reason(item.download_id, &item.url).await?
            {
                self.inner
                    .playlists
                    .set_skip(&playlist.id, &item.entry_id, reason)
                    .await?;
                result.skipped.push(SkippedEntry {
                    entry_id: item.entry_id.clone(),
                    reason,
                });
                continue;
            }
            let title = item.title.clone().unwrap_or_else(|| item.entry_id.clone());
            let name = render_name(
                &template,
                &NameContext {
                    index: item.position,
                    total,
                    title: &title,
                    id: &item.entry_id,
                    playlist: &playlist.title,
                },
            );
            let added = self
                .add(entry_request(
                    item,
                    title,
                    name,
                    &destination,
                    &selection,
                    &playlist,
                ))
                .await;
            match added {
                Ok(task) => {
                    self.inner
                        .playlists
                        .link_download(&playlist.id, &item.entry_id, task.id)
                        .await?;
                    result.queued.push(QueuedEntry {
                        entry_id: item.entry_id.clone(),
                        download_id: task.id,
                    });
                }
                Err(e) => result.failed.push(FailedEntry {
                    entry_id: item.entry_id.clone(),
                    message: e.to_string(),
                }),
            }
        }
        tracing::info!(
            playlist = %playlist.id,
            queued = result.queued.len(),
            skipped = result.skipped.len(),
            failed = result.failed.len(),
            "playlist batch submitted"
        );
        Ok(result)
    }

    /// The batch's folder: the requested or default folder, plus a
    /// subfolder named after the playlist when asked (created here).
    async fn batch_destination(
        &self,
        requested: Option<&str>,
        subfolder: bool,
        title: &str,
    ) -> Result<PathBuf> {
        let mut destination = match requested.map(str::trim).filter(|d| !d.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => self.default_download_dir().await?,
        };
        if subfolder {
            let folder = sanitize_component(title);
            destination.push(if folder.is_empty() {
                "Playlist".to_owned()
            } else {
                folder
            });
            tokio::fs::create_dir_all(&destination).await.map_err(|e| {
                CoreError::Validation(crate::validation::ValidationError::Destination(format!(
                    "{}: {e}",
                    destination.display()
                )))
            })?;
        }
        Ok(destination)
    }

    /// A folder named `name` inside the default download folder, created if
    /// missing. Used for batches the browser extension sends together.
    pub async fn default_subfolder(&self, name: &str) -> Result<PathBuf> {
        let folder = sanitize_component(name);
        if folder.is_empty() {
            return Err(CoreError::Validation(
                crate::validation::ValidationError::Destination(name.to_owned()),
            ));
        }
        self.batch_destination(None, true, &folder).await
    }

    /// Why an entry shouldn't be queued again, if any.
    async fn skip_reason(
        &self,
        linked: Option<crate::download::DownloadId>,
        url: &str,
    ) -> Result<Option<SkipReason>> {
        if let Some(id) = linked
            && let Ok(record) = self.inner.repo.get(id).await
        {
            if ACTIVE.contains(&record.status) {
                return Ok(Some(SkipReason::InProgress));
            }
            if record.status == TaskStatus::Completed
                && record.file_path.as_deref().is_some_and(file_exists)
            {
                return Ok(Some(SkipReason::AlreadyDownloaded));
            }
        }
        if let Some(existing) = self.inner.playlists.existing_download(url).await? {
            if ACTIVE.contains(&existing.status) {
                return Ok(Some(SkipReason::InProgress));
            }
            if existing.status == TaskStatus::Completed
                && existing
                    .file_path
                    .as_deref()
                    .is_some_and(|p| file_exists(std::path::Path::new(p)))
            {
                return Ok(Some(if Some(existing.id) == linked {
                    SkipReason::AlreadyDownloaded
                } else {
                    SkipReason::Duplicate
                }));
            }
        }
        Ok(None)
    }
}

fn file_exists(path: &std::path::Path) -> bool {
    path.is_file()
}

/// The download request for one playlist entry.
fn entry_request(
    item: &crate::playlist::PlaylistItemView,
    title: String,
    name: String,
    destination: &std::path::Path,
    selection: &crate::media::MediaSelection,
    playlist: &PlaylistView,
) -> AddDownloadRequest {
    AddDownloadRequest {
        url: item.url.clone(),
        filename: Some(name),
        destination_dir: Some(destination.display().to_string()),
        media: Some(selection.clone()),
        media_info: Some(MediaInfo {
            title: Some(title),
            thumbnail: item.thumbnail.clone(),
            duration: item.duration,
            extractor: Some(playlist.extractor.clone()),
            ..MediaInfo::default()
        }),
        origin: Some(DownloadOrigin::Playlist),
        page_url: Some(playlist.source_url.clone()).filter(|u| u.starts_with("http")),
        // The batch applies its own skip rules (and "skip existing" off
        // means the user wants them again).
        allow_duplicate: Some(true),
        ..AddDownloadRequest::default()
    }
}
