//! Persistence for playlists and their entries.

use chrono::{DateTime, Utc};

use crate::db::Database;
use crate::download::DownloadId;
use crate::error::{CoreError, Result};
use crate::media::PlaylistEntry;
use crate::playlist::{PlaylistItemView, PlaylistSummary, PlaylistView, SkipReason};
use crate::task::TaskStatus;

#[derive(Debug, Clone)]
pub struct PlaylistRepository {
    db: Database,
}

/// An existing download of the same media, for duplicate detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingDownload {
    pub id: DownloadId,
    pub status: TaskStatus,
    pub file_path: Option<String>,
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn ms(seconds: Option<f64>) -> Option<i64> {
    seconds
        .filter(|d| d.is_finite() && *d >= 0.0)
        .map(|d| (d * 1000.0).round() as i64)
}

#[allow(clippy::cast_precision_loss)]
fn seconds(ms: Option<i64>) -> Option<f64> {
    ms.map(|v| v as f64 / 1000.0)
}

fn count(v: i64) -> u32 {
    u32::try_from(v).unwrap_or(0)
}

impl PlaylistRepository {
    #[must_use]
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// Stores a playlist, or refreshes it if this URL was imported before.
    /// Existing entries keep their selection and download links; entries
    /// that disappeared are dropped unless they have a download.
    pub async fn upsert(
        &self,
        source_url: &str,
        title: &str,
        extractor: &str,
        thumbnail: Option<&str>,
        entries: &[PlaylistEntry],
    ) -> Result<String> {
        let now = Utc::now();
        let entry_count = i64::try_from(entries.len()).unwrap_or(i64::MAX);
        let new_id = DownloadId::new().to_string();
        let mut tx = self.db.pool().begin().await?;
        let id = sqlx::query_scalar!(
            r"INSERT INTO playlists (id, source_url, title, extractor, thumbnail, entry_count, created_at, updated_at)
              VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
              ON CONFLICT(source_url) DO UPDATE SET
                title = excluded.title, extractor = excluded.extractor,
                thumbnail = COALESCE(excluded.thumbnail, playlists.thumbnail),
                entry_count = excluded.entry_count, updated_at = excluded.updated_at
              RETURNING id",
            new_id,
            source_url,
            title,
            extractor,
            thumbnail,
            entry_count,
            now
        )
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query!(
            "UPDATE playlist_items SET position = position + 1000000 WHERE playlist_id = ?1",
            id
        )
        .execute(&mut *tx)
        .await?;
        for (index, entry) in entries.iter().enumerate() {
            let position = i64::try_from(index + 1).unwrap_or(i64::MAX);
            let duration_ms = ms(entry.duration);
            sqlx::query!(
                r"INSERT INTO playlist_items (playlist_id, entry_id, position, url, title, duration_ms, thumbnail_url)
                  VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                  ON CONFLICT(playlist_id, entry_id) DO UPDATE SET
                    position = excluded.position, url = excluded.url, title = excluded.title,
                    duration_ms = excluded.duration_ms, thumbnail_url = excluded.thumbnail_url",
                id,
                entry.id,
                position,
                entry.url,
                entry.title,
                duration_ms,
                entry.thumbnail
            )
            .execute(&mut *tx)
            .await?;
        }
        // Entries no longer in the playlist: keep them only if downloaded.
        sqlx::query!(
            "DELETE FROM playlist_items WHERE playlist_id = ?1 AND position > 1000000 AND download_id IS NULL",
            id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(id)
    }

    pub async fn get(&self, id: &str) -> Result<PlaylistView> {
        let row = sqlx::query!(
            r#"SELECT id AS "id!", source_url, title, extractor, thumbnail, entry_count,
                created_at AS "created_at: DateTime<Utc>", updated_at AS "updated_at: DateTime<Utc>"
              FROM playlists WHERE id = ?1"#,
            id
        )
        .fetch_optional(self.db.pool())
        .await?
        .ok_or_else(|| CoreError::PlaylistNotFound(id.to_owned()))?;
        let items = sqlx::query!(
            r"SELECT entry_id, position, url, title, duration_ms, thumbnail_url, selected, download_id, skip_reason
              FROM playlist_items WHERE playlist_id = ?1 ORDER BY position",
            id
        )
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|r| PlaylistItemView {
            entry_id: r.entry_id,
            position: count(r.position),
            url: r.url,
            title: r.title,
            duration: seconds(r.duration_ms),
            thumbnail: r.thumbnail_url,
            selected: r.selected != 0,
            download_id: r.download_id.and_then(|d| d.parse().ok()),
            skip_reason: r.skip_reason.as_deref().and_then(SkipReason::parse),
        })
        .collect();
        Ok(PlaylistView {
            id: row.id,
            source_url: row.source_url,
            title: row.title,
            extractor: row.extractor,
            thumbnail: row.thumbnail,
            entry_count: count(row.entry_count),
            created_at: row.created_at,
            updated_at: row.updated_at,
            items,
        })
    }

    /// Every playlist, most recently used first.
    pub async fn list(&self) -> Result<Vec<PlaylistSummary>> {
        Ok(sqlx::query!(
            r#"SELECT p.id AS "id!", p.title, p.source_url, p.thumbnail, p.entry_count,
                p.updated_at AS "updated_at: DateTime<Utc>",
                (SELECT COUNT(*) FROM playlist_items i WHERE i.playlist_id = p.id AND i.download_id IS NOT NULL) AS "queued!: i64"
              FROM playlists p ORDER BY p.updated_at DESC"#
        )
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|r| PlaylistSummary {
            id: r.id,
            title: r.title,
            source_url: r.source_url,
            thumbnail: r.thumbnail,
            entry_count: count(r.entry_count),
            queued_count: count(r.queued),
            updated_at: r.updated_at,
        })
        .collect())
    }

    /// Marks which entries were chosen for the last batch.
    pub async fn set_selection(&self, id: &str, entry_ids: &[String]) -> Result<()> {
        let mut tx = self.db.pool().begin().await?;
        sqlx::query!(
            "UPDATE playlist_items SET selected = 0 WHERE playlist_id = ?1",
            id
        )
        .execute(&mut *tx)
        .await?;
        for entry in entry_ids {
            sqlx::query!(
                "UPDATE playlist_items SET selected = 1 WHERE playlist_id = ?1 AND entry_id = ?2",
                id,
                entry
            )
            .execute(&mut *tx)
            .await?;
        }
        let now = Utc::now();
        sqlx::query!(
            "UPDATE playlists SET updated_at = ?2 WHERE id = ?1",
            id,
            now
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn link_download(
        &self,
        id: &str,
        entry_id: &str,
        download: DownloadId,
    ) -> Result<()> {
        let download = download.to_string();
        sqlx::query!(
            "UPDATE playlist_items SET download_id = ?3, skip_reason = NULL WHERE playlist_id = ?1 AND entry_id = ?2",
            id,
            entry_id,
            download
        )
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn set_skip(&self, id: &str, entry_id: &str, reason: SkipReason) -> Result<()> {
        let reason = reason.as_str();
        sqlx::query!(
            "UPDATE playlist_items SET skip_reason = ?3 WHERE playlist_id = ?1 AND entry_id = ?2",
            id,
            entry_id,
            reason
        )
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// A live (not removed, cancelled or failed) download of this URL.
    pub async fn existing_download(&self, url: &str) -> Result<Option<ExistingDownload>> {
        let row = sqlx::query!(
            r#"SELECT d.id AS "id!", d.status, d.file_path FROM downloads d
              JOIN download_sources s ON s.download_id = d.id
              WHERE s.url = ?1 AND d.removed_at IS NULL AND d.status NOT IN ('cancelled', 'failed')
              ORDER BY d.status = 'completed' DESC, d.created_at DESC LIMIT 1"#,
            url
        )
        .fetch_optional(self.db.pool())
        .await?;
        Ok(row.and_then(|r| {
            Some(ExistingDownload {
                id: r.id.parse().ok()?,
                status: TaskStatus::ALL
                    .into_iter()
                    .find(|s| s.as_str() == r.status)?,
                file_path: r.file_path,
            })
        }))
    }
}
