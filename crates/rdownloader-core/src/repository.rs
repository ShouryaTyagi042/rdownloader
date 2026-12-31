//! Persistence for downloads. Every status change and its history row are
//! written in one transaction.

use std::path::PathBuf;

use chrono::{DateTime, Utc};

use crate::db::Database;
use crate::download::{
    Checksum, DownloadError, DownloadId, DownloadKind, DownloadOrigin, DownloadState, DownloadTask,
    HoldReason, HttpHeader, RetryPlan,
};
use crate::engine::{EngineKind, EngineRef};
use crate::error::{CoreError, Result};
use crate::media::{MediaInfo, MediaSelection};
use crate::task::TaskStatus;

/// A download row joined with its source and engine reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRecord {
    pub id: DownloadId,
    pub status: TaskStatus,
    pub paused_by_user: bool,
    pub pause_note: Option<String>,
    pub url: String,
    pub filename: Option<String>,
    pub destination_dir: PathBuf,
    pub file_path: Option<PathBuf>,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub speed_bps: u64,
    pub connections: Option<u32>,
    pub speed_limit_bps: Option<u64>,
    pub checksum: Option<Checksum>,
    pub error: Option<DownloadError>,
    pub safe_headers: Vec<HttpHeader>,
    pub had_sensitive_headers: bool,
    pub origin: DownloadOrigin,
    pub page_url: Option<String>,
    pub engine_ref: Option<EngineRef>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    /// Queue order: higher runs first.
    pub priority: i64,
    pub kind: DownloadKind,
    /// Engine that owns this download.
    pub engine: EngineKind,
    pub media: Option<MediaSelection>,
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub hold_reason: Option<HoldReason>,
    pub scheduled_at: Option<DateTime<Utc>>,
    pub retry_count: u32,
    pub next_retry_at: Option<DateTime<Utc>>,
    /// Set while an automatic retry is planned.
    pub retry_plan: Option<RetryPlan>,
    pub rule_name: Option<String>,
}

impl DownloadRecord {
    /// The page to open for a fresh link. A media download without a recorded
    /// page was started from the page itself; so was every playlist entry,
    /// whose recorded page is only the playlist.
    fn source_page(&self) -> Option<String> {
        let own = (self.kind == DownloadKind::Media).then(|| self.url.clone());
        match self.origin {
            DownloadOrigin::Playlist => own.or_else(|| self.page_url.clone()),
            _ => self.page_url.clone().or(own),
        }
    }

    /// The UI view of this record.
    #[must_use]
    pub fn to_task(&self) -> DownloadTask {
        let state = match self.status {
            TaskStatus::Queued => DownloadState::Queued,
            TaskStatus::Extracting => DownloadState::Extracting,
            TaskStatus::Downloading => DownloadState::Downloading {
                speed_bps: self.speed_bps,
                connections: 0,
            },
            TaskStatus::Processing => DownloadState::Processing,
            TaskStatus::Completed => DownloadState::Completed {
                completed_at: self.completed_at.unwrap_or(self.created_at),
            },
            TaskStatus::Paused => DownloadState::Paused {
                by_user: self.paused_by_user,
                note: self.pause_note.clone(),
                hold: self.hold_reason,
                scheduled_at: self
                    .scheduled_at
                    .filter(|_| self.hold_reason == Some(HoldReason::Schedule)),
            },
            TaskStatus::Failed => DownloadState::Failed {
                error: self.error.clone().unwrap_or_else(|| DownloadError {
                    code: "unknown".into(),
                    message: "The download failed for an unknown reason.".into(),
                }),
                retry: self.retry_plan.clone(),
            },
            TaskStatus::Cancelled => DownloadState::Cancelled,
        };
        DownloadTask {
            id: self.id,
            url: self.url.clone(),
            filename: self.filename.clone(),
            destination_dir: self.destination_dir.display().to_string(),
            file_path: self.file_path.as_ref().map(|p| p.display().to_string()),
            total_bytes: self.total_bytes,
            downloaded_bytes: self.downloaded_bytes,
            origin: self.origin,
            kind: self.kind,
            title: self.title.clone(),
            thumbnail: self.thumbnail.clone(),
            priority: self.priority,
            rule_name: self.rule_name.clone(),
            page_url: self.source_page(),
            created_at: self.created_at,
            started_at: self.started_at,
            state,
        }
    }
}

/// Data for a new download row.
#[derive(Debug, Clone)]
pub struct NewDownload {
    pub id: DownloadId,
    pub url: String,
    pub filename: Option<String>,
    pub destination_dir: PathBuf,
    pub connections: Option<u32>,
    pub speed_limit_bps: Option<u64>,
    pub checksum: Option<Checksum>,
    pub safe_headers: Vec<HttpHeader>,
    pub had_sensitive_headers: bool,
    pub origin: DownloadOrigin,
    pub page_url: Option<String>,
    pub kind: DownloadKind,
    pub media: Option<MediaSelection>,
    pub media_info: Option<MediaInfo>,
    pub engine: EngineKind,
    pub engine_ref: EngineRef,
    /// `Queued`, or `Paused` when the request asked to start paused.
    pub initial_status: TaskStatus,
    /// Paused by automation from the start (scheduled, low disk…), with a note.
    pub hold: Option<(HoldReason, String)>,
    pub scheduled_at: Option<DateTime<Utc>>,
    pub rule_name: Option<String>,
}

/// Context for a status change.
#[derive(Debug, Clone, Default)]
pub struct Transition {
    /// Only meaningful when moving to `Paused`.
    pub by_user: bool,
    /// Only meaningful when moving to `Paused`.
    pub note: Option<String>,
    /// Only meaningful when moving to `Paused`: automation's reason.
    pub hold: Option<HoldReason>,
    /// Only meaningful when moving to `Failed`.
    pub error: Option<DownloadError>,
    /// Free text recorded in `download_history`.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionOutcome {
    Applied {
        from: TaskStatus,
    },
    /// The download was already in the requested state.
    Unchanged,
}

/// Progress fields written periodically and on state changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProgressRecord {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: u64,
    pub file_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct DownloadRepository {
    db: Database,
}

struct Row {
    id: String,
    status: String,
    paused_by_user: i64,
    pause_note: Option<String>,
    filename: Option<String>,
    destination_dir: String,
    file_path: Option<String>,
    total_bytes: Option<i64>,
    downloaded_bytes: i64,
    speed_bps: i64,
    connections: Option<i64>,
    speed_limit_bps: Option<i64>,
    checksum: Option<String>,
    error_code: Option<String>,
    error_message: Option<String>,
    created_at: DateTime<Utc>,
    started_at: Option<DateTime<Utc>>,
    completed_at: Option<DateTime<Utc>>,
    url: String,
    safe_headers: String,
    had_sensitive_headers: i64,
    origin: String,
    page_url: Option<String>,
    engine_ref: Option<String>,
    engine: Option<String>,
    priority: i64,
    kind: String,
    media_options: Option<String>,
    title: Option<String>,
    thumbnail: Option<String>,
    hold_reason: Option<String>,
    scheduled_at: Option<DateTime<Utc>>,
    retry_count: i64,
    next_retry_at: Option<DateTime<Utc>>,
    retry_max: i64,
    rule_name: Option<String>,
}

impl TryFrom<Row> for DownloadRecord {
    type Error = CoreError;

    fn try_from(row: Row) -> Result<Self> {
        let corrupt = |what: &str| CoreError::Corrupt(format!("download {}: {what}", row.id));
        let error = row.error_code.clone().map(|code| DownloadError {
            code,
            message: row.error_message.clone().unwrap_or_default(),
        });
        Ok(Self {
            id: row.id.parse().map_err(|_| corrupt("invalid id"))?,
            status: parse_status(&row.status).ok_or_else(|| corrupt("invalid status"))?,
            paused_by_user: row.paused_by_user != 0,
            pause_note: row.pause_note,
            url: row.url,
            filename: row.filename,
            destination_dir: PathBuf::from(row.destination_dir),
            file_path: row.file_path.map(PathBuf::from),
            total_bytes: row.total_bytes.map(to_u64),
            downloaded_bytes: to_u64(row.downloaded_bytes),
            speed_bps: to_u64(row.speed_bps),
            connections: row.connections.and_then(|c| u32::try_from(c).ok()),
            speed_limit_bps: row.speed_limit_bps.map(to_u64),
            checksum: row.checksum.as_deref().and_then(Checksum::from_aria2),
            error,
            safe_headers: serde_json::from_str(&row.safe_headers)
                .map_err(|_| corrupt("invalid headers JSON"))?,
            had_sensitive_headers: row.had_sensitive_headers != 0,
            origin: parse_origin(&row.origin).ok_or_else(|| corrupt("invalid origin"))?,
            page_url: row.page_url,
            engine_ref: row.engine_ref.map(EngineRef),
            created_at: row.created_at,
            started_at: row.started_at,
            completed_at: row.completed_at,
            priority: row.priority,
            kind: if row.kind == "media" {
                DownloadKind::Media
            } else {
                DownloadKind::File
            },
            engine: if row.engine.as_deref() == Some("ytdlp") {
                EngineKind::YtDlp
            } else {
                EngineKind::Aria2
            },
            media: row
                .media_options
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .map_err(|_| corrupt("invalid media options"))?,
            title: row.title,
            thumbnail: row.thumbnail,
            hold_reason: row.hold_reason.as_deref().and_then(HoldReason::parse),
            scheduled_at: row.scheduled_at,
            retry_count: u32::try_from(row.retry_count).unwrap_or(0),
            next_retry_at: row.next_retry_at,
            retry_plan: row.next_retry_at.map(|at| RetryPlan {
                attempt: u32::try_from(row.retry_count).unwrap_or(0),
                max_attempts: u32::try_from(row.retry_max).unwrap_or(0),
                at,
            }),
            rule_name: row.rule_name,
        })
    }
}

fn ids(rows: &[String]) -> Result<Vec<DownloadId>> {
    rows.iter()
        .map(|s| {
            s.parse()
                .map_err(|_| CoreError::Corrupt(format!("invalid download id {s:?}")))
        })
        .collect()
}

fn parse_status(s: &str) -> Option<TaskStatus> {
    TaskStatus::ALL.into_iter().find(|t| t.as_str() == s)
}

fn parse_origin(s: &str) -> Option<DownloadOrigin> {
    [
        DownloadOrigin::Manual,
        DownloadOrigin::Extension,
        DownloadOrigin::Playlist,
    ]
    .into_iter()
    .find(|o| o.as_str() == s)
}

fn to_u64(v: i64) -> u64 {
    u64::try_from(v).unwrap_or(0)
}

fn to_i64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

fn path_str(p: &std::path::Path) -> String {
    p.display().to_string()
}

/// Stores display metadata for a media download (inside the insert transaction).
async fn insert_media_metadata(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    id: &str,
    info: &MediaInfo,
    now: DateTime<Utc>,
) -> Result<()> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let duration_ms = info.duration.map(|d| (d * 1000.0).round() as i64);
    let width = info.width.map(i64::from);
    let height = info.height.map(i64::from);
    sqlx::query!(
        r"INSERT INTO media_metadata (download_id, title, duration_ms, width, height, vcodec,
            acodec, extractor, thumbnail_url, updated_at)
          VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        id,
        info.title,
        duration_ms,
        width,
        height,
        info.vcodec,
        info.acodec,
        info.extractor,
        info.thumbnail,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

impl DownloadRepository {
    #[must_use]
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub async fn insert(&self, new: &NewDownload) -> Result<()> {
        let id = new.id.to_string();
        let now = Utc::now();
        let status = new.initial_status.as_str();
        let paused_by_user =
            i64::from(new.initial_status == TaskStatus::Paused && new.hold.is_none());
        let hold_reason = new.hold.as_ref().map(|(h, _)| h.as_str());
        let pause_note = new.hold.as_ref().map(|(_, n)| n.clone());
        let destination = path_str(&new.destination_dir);
        let connections = new.connections.map(i64::from);
        let speed_limit = new.speed_limit_bps.map(to_i64);
        let checksum = new.checksum.as_ref().map(Checksum::to_aria2);
        let headers = serde_json::to_string(&new.safe_headers).map_err(|source| {
            CoreError::SettingEncode {
                key: "safe_headers".into(),
                source,
            }
        })?;
        let had_sensitive = i64::from(new.had_sensitive_headers);
        let origin = new.origin.as_str();
        let engine = new.engine.as_str();
        let engine_ref = new.engine_ref.as_str();
        let kind = new.kind.as_str();
        let media_options = new
            .media
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|source| CoreError::SettingEncode {
                key: "media_options".into(),
                source,
            })?;

        let mut tx = self.db.begin_write().await?;
        sqlx::query!(
            r"INSERT INTO downloads (id, status, paused_by_user, filename, destination_dir,
                connections, speed_limit_bps, checksum, created_at, updated_at, kind, media_options,
                hold_reason, pause_note, scheduled_at, rule_name)
              VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            id,
            status,
            paused_by_user,
            new.filename,
            destination,
            connections,
            speed_limit,
            checksum,
            now,
            kind,
            media_options,
            hold_reason,
            pause_note,
            new.scheduled_at,
            new.rule_name
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            r"INSERT INTO download_sources (download_id, url, safe_headers, had_sensitive_headers, origin, page_url)
              VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            id,
            new.url,
            headers,
            had_sensitive,
            origin,
            new.page_url
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            r"INSERT INTO download_engine_refs (download_id, engine, engine_ref, created_at)
              VALUES (?1, ?2, ?3, ?4)",
            id,
            engine,
            engine_ref,
            now
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            r"INSERT INTO download_history (download_id, from_status, to_status, at, detail)
              VALUES (?1, NULL, ?2, ?3, 'created')",
            id,
            status,
            now
        )
        .execute(&mut *tx)
        .await?;
        if let Some(info) = &new.media_info {
            insert_media_metadata(&mut tx, &id, info, now).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn select(&self, id: Option<DownloadId>) -> Result<Vec<DownloadRecord>> {
        let id = id.map(|i| i.to_string());
        let rows = sqlx::query_as!(
            Row,
            r#"SELECT d.id AS "id!", d.status, d.paused_by_user, d.pause_note, d.filename,
                d.destination_dir, d.file_path, d.total_bytes, d.downloaded_bytes, d.speed_bps,
                d.connections, d.speed_limit_bps, d.checksum, d.error_code, d.error_message,
                d.created_at AS "created_at: DateTime<Utc>",
                d.started_at AS "started_at: DateTime<Utc>",
                d.completed_at AS "completed_at: DateTime<Utc>",
                s.url, s.safe_headers, s.had_sensitive_headers, s.origin, s.page_url,
                r.engine_ref AS "engine_ref?", r.engine AS "engine?", d.priority, d.kind,
                d.media_options, m.title AS "title?", m.thumbnail_url AS "thumbnail?",
                d.hold_reason, d.scheduled_at AS "scheduled_at: DateTime<Utc>", d.retry_count,
                d.next_retry_at AS "next_retry_at: DateTime<Utc>", d.retry_max, d.rule_name
              FROM downloads d
              JOIN download_sources s ON s.download_id = d.id
              LEFT JOIN download_engine_refs r ON r.download_id = d.id
              LEFT JOIN media_metadata m ON m.download_id = d.id
              WHERE (?1 IS NULL OR d.id = ?1) AND d.removed_at IS NULL
              ORDER BY d.created_at DESC"#,
            id
        )
        .fetch_all(self.db.pool())
        .await?;
        rows.into_iter().map(DownloadRecord::try_from).collect()
    }

    pub async fn get(&self, id: DownloadId) -> Result<DownloadRecord> {
        self.select(Some(id))
            .await?
            .into_iter()
            .next()
            .ok_or(CoreError::NotFound(id))
    }

    /// Every download, newest first.
    pub async fn list(&self) -> Result<Vec<DownloadRecord>> {
        self.select(None).await
    }

    pub async fn find_by_engine_ref(
        &self,
        engine: EngineKind,
        engine_ref: &EngineRef,
    ) -> Result<Option<DownloadId>> {
        let engine = engine.as_str();
        let engine_ref = engine_ref.as_str();
        let id = sqlx::query_scalar!(
            "SELECT download_id FROM download_engine_refs WHERE engine = ?1 AND engine_ref = ?2",
            engine,
            engine_ref
        )
        .fetch_optional(self.db.pool())
        .await?;
        id.map(|s| {
            s.parse()
                .map_err(|_| CoreError::Corrupt(format!("engine ref {engine_ref}: invalid id")))
        })
        .transpose()
    }

    /// Number of downloads the engine is (or should be) working on.
    pub async fn count_in_flight(&self) -> Result<i64> {
        Ok(sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "n!: i64" FROM downloads WHERE status IN ('queued', 'extracting', 'downloading', 'processing') AND removed_at IS NULL"#
        )
        .fetch_one(self.db.pool())
        .await?)
    }

    /// Hides a download from the list. Its row and history are kept.
    pub async fn mark_removed(&self, id: DownloadId) -> Result<()> {
        let id_str = id.to_string();
        let now = Utc::now();
        let mut tx = self.db.begin_write().await?;
        let status = sqlx::query_scalar!(
            "UPDATE downloads SET removed_at = ?2, updated_at = ?2 WHERE id = ?1 AND removed_at IS NULL RETURNING status",
            id_str,
            now
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CoreError::NotFound(id))?;
        sqlx::query!(
            r"INSERT INTO download_history (download_id, from_status, to_status, at, detail)
              VALUES (?1, ?2, ?2, ?3, 'removed from list')",
            id_str,
            status,
            now
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Plans an automatic retry: `attempt` of `max` at `at`.
    pub async fn plan_retry(
        &self,
        id: DownloadId,
        attempt: u32,
        max: u32,
        at: DateTime<Utc>,
    ) -> Result<()> {
        let key = id.to_string();
        let (attempt, max) = (i64::from(attempt), i64::from(max));
        sqlx::query!(
            "UPDATE downloads SET retry_count = ?2, retry_max = ?3, next_retry_at = ?4 WHERE id = ?1",
            key,
            attempt,
            max,
            at
        )
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Forgets automatic-retry history (the user retried or it succeeded).
    pub async fn reset_retries(&self, id: DownloadId) -> Result<()> {
        let key = id.to_string();
        sqlx::query!(
            "UPDATE downloads SET retry_count = 0, retry_max = 0, next_retry_at = NULL WHERE id = ?1",
            key
        )
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Failed downloads whose automatic retry is due.
    pub async fn due_retries(&self, now: DateTime<Utc>) -> Result<Vec<DownloadId>> {
        ids(&sqlx::query_scalar!(
            r#"SELECT id AS "id!" FROM downloads WHERE status = 'failed' AND removed_at IS NULL
               AND next_retry_at IS NOT NULL AND next_retry_at <= ?1 ORDER BY next_retry_at"#,
            now
        )
        .fetch_all(self.db.pool())
        .await?)
    }

    /// Downloads automation paused for `reason`.
    pub async fn held(&self, reason: HoldReason) -> Result<Vec<DownloadId>> {
        let reason = reason.as_str();
        ids(&sqlx::query_scalar!(
            r#"SELECT id AS "id!" FROM downloads WHERE status = 'paused' AND removed_at IS NULL
               AND hold_reason = ?1 ORDER BY priority DESC, created_at"#,
            reason
        )
        .fetch_all(self.db.pool())
        .await?)
    }

    /// Scheduled downloads whose start time has come.
    pub async fn due_scheduled(&self, now: DateTime<Utc>) -> Result<Vec<DownloadId>> {
        ids(&sqlx::query_scalar!(
            r#"SELECT id AS "id!" FROM downloads WHERE status = 'paused' AND removed_at IS NULL
               AND hold_reason = 'schedule' AND scheduled_at <= ?1 ORDER BY scheduled_at"#,
            now
        )
        .fetch_all(self.db.pool())
        .await?)
    }

    /// Turns an automation hold into a pause by the user (who then decides).
    pub async fn take_over_hold(&self, id: DownloadId) -> Result<()> {
        let key = id.to_string();
        let now = Utc::now();
        sqlx::query!(
            "UPDATE downloads SET paused_by_user = 1, hold_reason = NULL, scheduled_at = NULL,
               pause_note = NULL, updated_at = ?2 WHERE id = ?1 AND status = 'paused'",
            key,
            now
        )
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Non-removed downloads of a URL: id, status and file path.
    pub async fn by_url(
        &self,
        url: &str,
    ) -> Result<Vec<(DownloadId, TaskStatus, Option<PathBuf>)>> {
        sqlx::query!(
            r#"SELECT d.id AS "id!", d.status, d.file_path FROM downloads d
               JOIN download_sources s ON s.download_id = d.id
               WHERE s.url = ?1 AND d.removed_at IS NULL ORDER BY d.created_at DESC"#,
            url
        )
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|r| {
            Ok((
                r.id.parse()
                    .map_err(|_| CoreError::Corrupt(format!("invalid id {}", r.id)))?,
                parse_status(&r.status).ok_or_else(|| {
                    CoreError::Corrupt(format!("download {}: invalid status", r.id))
                })?,
                r.file_path.map(PathBuf::from),
            ))
        })
        .collect()
    }

    /// Records that a completed download's file moved (library organising).
    pub async fn relocate(
        &self,
        id: DownloadId,
        file_path: &str,
        destination_dir: &str,
    ) -> Result<()> {
        let key = id.to_string();
        let now = Utc::now();
        let done = sqlx::query!(
            "UPDATE downloads SET file_path = ?2, destination_dir = ?3, updated_at = ?4
             WHERE id = ?1 AND status = 'completed'",
            key,
            file_path,
            destination_dir,
            now
        )
        .execute(self.db.pool())
        .await?;
        if done.rows_affected() == 0 {
            return Err(CoreError::NotFound(id));
        }
        Ok(())
    }

    pub async fn set_priority(&self, id: DownloadId, priority: i64) -> Result<()> {
        let id_str = id.to_string();
        let now = Utc::now();
        let updated = sqlx::query!(
            "UPDATE downloads SET priority = ?2, updated_at = ?3 WHERE id = ?1 AND removed_at IS NULL",
            id_str,
            priority,
            now
        )
        .execute(self.db.pool())
        .await?;
        if updated.rows_affected() == 0 {
            return Err(CoreError::NotFound(id));
        }
        Ok(())
    }

    /// Highest and lowest priority among waiting downloads (queued or paused).
    pub async fn queue_priority_bounds(&self) -> Result<(i64, i64)> {
        let row = sqlx::query!(
            r#"SELECT COALESCE(MAX(priority), 0) AS "max!: i64", COALESCE(MIN(priority), 0) AS "min!: i64"
              FROM downloads WHERE status IN ('queued', 'paused') AND removed_at IS NULL"#
        )
        .fetch_one(self.db.pool())
        .await?;
        Ok((row.max, row.min))
    }

    /// Validates and applies a status change, recording it in history.
    pub async fn transition(
        &self,
        id: DownloadId,
        to: TaskStatus,
        ctx: &Transition,
    ) -> Result<TransitionOutcome> {
        let id_str = id.to_string();
        let mut tx = self.db.begin_write().await?;
        let current = sqlx::query_scalar!("SELECT status FROM downloads WHERE id = ?1", id_str)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(CoreError::NotFound(id))?;
        let from = parse_status(&current)
            .ok_or_else(|| CoreError::Corrupt(format!("download {id}: invalid status")))?;
        if from == to {
            return Ok(TransitionOutcome::Unchanged);
        }
        from.transition(to)?;

        let now = Utc::now();
        let to_str = to.as_str();
        let paused_by_user = i64::from(to == TaskStatus::Paused && ctx.by_user);
        let hold = if to == TaskStatus::Paused {
            ctx.hold.map(HoldReason::as_str)
        } else {
            None
        };
        let note = if to == TaskStatus::Paused {
            ctx.note.clone()
        } else {
            None
        };
        let (error_code, error_message) = match (&ctx.error, to) {
            (Some(e), TaskStatus::Failed) => (Some(e.code.clone()), Some(e.message.clone())),
            _ => (None, None),
        };
        sqlx::query!(
            r"UPDATE downloads SET
                status = ?2,
                paused_by_user = ?3,
                pause_note = ?4,
                error_code = ?5,
                error_message = ?6,
                started_at = CASE WHEN ?2 = 'downloading' AND started_at IS NULL THEN ?7 ELSE started_at END,
                completed_at = CASE WHEN ?2 = 'completed' THEN ?7 ELSE completed_at END,
                speed_bps = CASE WHEN ?2 = 'downloading' THEN speed_bps ELSE 0 END,
                hold_reason = ?8,
                scheduled_at = CASE WHEN ?8 = 'schedule' THEN scheduled_at ELSE NULL END,
                next_retry_at = NULL,
                updated_at = ?7
              WHERE id = ?1",
            id_str,
            to_str,
            paused_by_user,
            note,
            error_code,
            error_message,
            now,
            hold
        )
        .execute(&mut *tx)
        .await?;
        let from_str = from.as_str();
        sqlx::query!(
            r"INSERT INTO download_history (download_id, from_status, to_status, at, detail)
              VALUES (?1, ?2, ?3, ?4, ?5)",
            id_str,
            from_str,
            to_str,
            now,
            ctx.detail
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(TransitionOutcome::Applied { from })
    }

    /// Records the latest progress. `None` fields keep their stored value.
    pub async fn update_progress(&self, id: DownloadId, progress: &ProgressRecord) -> Result<()> {
        let id_str = id.to_string();
        let downloaded = to_i64(progress.downloaded_bytes);
        let total = progress.total_bytes.map(to_i64);
        let speed = to_i64(progress.speed_bps);
        let file_path = progress.file_path.as_deref().map(path_str);
        let file_name = progress
            .file_path
            .as_deref()
            .and_then(std::path::Path::file_name)
            .map(|n| n.to_string_lossy().into_owned());
        let now = Utc::now();
        sqlx::query!(
            r"UPDATE downloads SET
                downloaded_bytes = ?2,
                total_bytes = COALESCE(?3, total_bytes),
                speed_bps = ?4,
                file_path = COALESCE(?5, file_path),
                filename = COALESCE(filename, ?6),
                updated_at = ?7
              WHERE id = ?1",
            id_str,
            downloaded,
            total,
            speed,
            file_path,
            file_name,
            now
        )
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// History rows for one download, oldest first: `(from, to, detail)`.
    pub async fn history(
        &self,
        id: DownloadId,
    ) -> Result<Vec<(Option<String>, String, Option<String>)>> {
        let id_str = id.to_string();
        let rows = sqlx::query!(
            "SELECT from_status, to_status, detail FROM download_history WHERE download_id = ?1 ORDER BY id",
            id_str
        )
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.from_status, r.to_status, r.detail))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn repo() -> (tempfile::TempDir, DownloadRepository) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("t.db")).await.unwrap();
        (dir, DownloadRepository::new(db))
    }

    fn new_download(status: TaskStatus) -> NewDownload {
        NewDownload {
            id: DownloadId::new(),
            url: "https://example.com/a.zip".into(),
            filename: None,
            destination_dir: PathBuf::from("/tmp"),
            connections: Some(4),
            speed_limit_bps: None,
            checksum: None,
            safe_headers: vec![HttpHeader {
                name: "Referer".into(),
                value: "https://example.com".into(),
            }],
            had_sensitive_headers: true,
            origin: DownloadOrigin::Manual,
            page_url: None,
            kind: DownloadKind::File,
            media: None,
            media_info: None,
            engine: EngineKind::Aria2,
            engine_ref: EngineRef(format!("{:016x}", rand_u64())),
            initial_status: status,
            hold: None,
            scheduled_at: None,
            rule_name: None,
        }
    }

    fn rand_u64() -> u64 {
        u64::from_le_bytes(uuid::Uuid::new_v4().as_bytes()[..8].try_into().unwrap())
    }

    #[tokio::test]
    async fn insert_then_get_round_trips() {
        let (_d, repo) = repo().await;
        let new = new_download(TaskStatus::Queued);
        repo.insert(&new).await.unwrap();

        let rec = repo.get(new.id).await.unwrap();
        assert_eq!(rec.status, TaskStatus::Queued);
        assert_eq!(rec.url, new.url);
        assert_eq!(rec.connections, Some(4));
        assert_eq!(rec.safe_headers, new.safe_headers);
        assert!(rec.had_sensitive_headers);
        assert_eq!(rec.engine_ref, Some(new.engine_ref.clone()));
        assert_eq!(
            repo.find_by_engine_ref(EngineKind::Aria2, &new.engine_ref)
                .await
                .unwrap(),
            Some(new.id)
        );
    }

    #[tokio::test]
    async fn start_paused_is_recorded_as_paused_by_user() {
        let (_d, repo) = repo().await;
        let new = new_download(TaskStatus::Paused);
        repo.insert(&new).await.unwrap();
        let rec = repo.get(new.id).await.unwrap();
        assert!(rec.paused_by_user);
        assert!(matches!(
            rec.to_task().state,
            DownloadState::Paused { by_user: true, .. }
        ));
    }

    #[tokio::test]
    async fn transitions_are_validated_and_logged() {
        let (_d, repo) = repo().await;
        let new = new_download(TaskStatus::Queued);
        repo.insert(&new).await.unwrap();

        let out = repo
            .transition(new.id, TaskStatus::Downloading, &Transition::default())
            .await
            .unwrap();
        assert_eq!(
            out,
            TransitionOutcome::Applied {
                from: TaskStatus::Queued
            }
        );
        assert!(repo.get(new.id).await.unwrap().started_at.is_some());

        // Same state again is a no-op, not an error.
        let again = repo
            .transition(new.id, TaskStatus::Downloading, &Transition::default())
            .await
            .unwrap();
        assert_eq!(again, TransitionOutcome::Unchanged);

        repo.transition(new.id, TaskStatus::Completed, &Transition::default())
            .await
            .unwrap();
        let err = repo
            .transition(new.id, TaskStatus::Downloading, &Transition::default())
            .await
            .unwrap_err();
        assert!(matches!(err, CoreError::InvalidTransition(_)));

        let history = repo.history(new.id).await.unwrap();
        let tos: Vec<_> = history.iter().map(|h| h.1.as_str()).collect();
        assert_eq!(tos, ["queued", "downloading", "completed"]);
        assert!(repo.get(new.id).await.unwrap().completed_at.is_some());
    }

    #[tokio::test]
    async fn failure_stores_error_and_retry_clears_it() {
        let (_d, repo) = repo().await;
        let new = new_download(TaskStatus::Queued);
        repo.insert(&new).await.unwrap();
        let ctx = Transition {
            error: Some(DownloadError {
                code: "aria2:3".into(),
                message: "Resource not found".into(),
            }),
            ..Transition::default()
        };
        repo.transition(new.id, TaskStatus::Failed, &ctx)
            .await
            .unwrap();
        let rec = repo.get(new.id).await.unwrap();
        assert_eq!(rec.error.as_ref().unwrap().code, "aria2:3");

        repo.transition(new.id, TaskStatus::Queued, &Transition::default())
            .await
            .unwrap();
        assert_eq!(repo.get(new.id).await.unwrap().error, None);
    }

    #[tokio::test]
    async fn progress_updates_keep_unknown_fields() {
        let (_d, repo) = repo().await;
        let new = new_download(TaskStatus::Queued);
        repo.insert(&new).await.unwrap();
        repo.update_progress(
            new.id,
            &ProgressRecord {
                downloaded_bytes: 10,
                total_bytes: Some(100),
                speed_bps: 5,
                file_path: Some(PathBuf::from("/tmp/a.zip")),
            },
        )
        .await
        .unwrap();
        repo.update_progress(
            new.id,
            &ProgressRecord {
                downloaded_bytes: 20,
                ..ProgressRecord::default()
            },
        )
        .await
        .unwrap();
        let rec = repo.get(new.id).await.unwrap();
        assert_eq!(rec.downloaded_bytes, 20);
        assert_eq!(rec.total_bytes, Some(100));
        assert_eq!(rec.file_path, Some(PathBuf::from("/tmp/a.zip")));
        assert_eq!(rec.filename.as_deref(), Some("a.zip"));
    }

    #[tokio::test]
    async fn list_is_newest_first_and_counts_in_flight() {
        let (_d, repo) = repo().await;
        let a = new_download(TaskStatus::Queued);
        repo.insert(&a).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        let b = new_download(TaskStatus::Paused);
        repo.insert(&b).await.unwrap();

        let ids: Vec<_> = repo.list().await.unwrap().iter().map(|r| r.id).collect();
        assert_eq!(ids, [b.id, a.id]);
        assert_eq!(repo.count_in_flight().await.unwrap(), 1);
    }

    #[tokio::test]
    async fn removed_downloads_disappear_but_keep_history() {
        let (_d, repo) = repo().await;
        let new = new_download(TaskStatus::Queued);
        repo.insert(&new).await.unwrap();
        repo.transition(new.id, TaskStatus::Cancelled, &Transition::default())
            .await
            .unwrap();

        repo.mark_removed(new.id).await.unwrap();

        assert_eq!(repo.list().await.unwrap(), Vec::new());
        assert!(matches!(
            repo.get(new.id).await,
            Err(CoreError::NotFound(_))
        ));
        let history = repo.history(new.id).await.unwrap();
        assert_eq!(
            history.last().unwrap().2.as_deref(),
            Some("removed from list")
        );
        assert!(matches!(
            repo.mark_removed(new.id).await,
            Err(CoreError::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn priorities_are_stored_and_bounded_over_the_queue() {
        let (_d, repo) = repo().await;
        let a = new_download(TaskStatus::Queued);
        let b = new_download(TaskStatus::Paused);
        repo.insert(&a).await.unwrap();
        repo.insert(&b).await.unwrap();
        assert_eq!(repo.queue_priority_bounds().await.unwrap(), (0, 0));

        repo.set_priority(a.id, 5).await.unwrap();
        repo.set_priority(b.id, -2).await.unwrap();

        assert_eq!(repo.queue_priority_bounds().await.unwrap(), (5, -2));
        assert_eq!(repo.get(a.id).await.unwrap().priority, 5);
        assert_eq!(repo.get(a.id).await.unwrap().to_task().priority, 5);
    }

    #[tokio::test]
    async fn media_downloads_keep_options_engine_and_metadata() {
        let (_d, repo) = repo().await;
        let mut new = new_download(TaskStatus::Queued);
        new.kind = DownloadKind::Media;
        new.engine = EngineKind::YtDlp;
        new.media = Some(MediaSelection {
            format: "137+140".into(),
            audio_format: None,
            subtitles: vec!["en".into()],
        });
        new.media_info = Some(MediaInfo {
            title: Some("A talk".into()),
            thumbnail: Some("https://i.example/t.jpg".into()),
            duration: Some(61.5),
            ..MediaInfo::default()
        });
        repo.insert(&new).await.unwrap();

        let rec = repo.get(new.id).await.unwrap();
        assert_eq!(rec.engine, EngineKind::YtDlp);
        assert_eq!(rec.kind, DownloadKind::Media);
        assert_eq!(rec.media, new.media);
        assert_eq!(rec.title.as_deref(), Some("A talk"));
        assert_eq!(
            repo.find_by_engine_ref(EngineKind::YtDlp, &new.engine_ref)
                .await
                .unwrap(),
            Some(new.id)
        );
        let task = rec.to_task();
        assert_eq!(task.kind, DownloadKind::Media);
        assert_eq!(task.thumbnail.as_deref(), Some("https://i.example/t.jpg"));
    }

    #[tokio::test]
    async fn missing_download_is_not_found() {
        let (_d, repo) = repo().await;
        let id = DownloadId::new();
        assert!(matches!(repo.get(id).await, Err(CoreError::NotFound(x)) if x == id));
    }
}
