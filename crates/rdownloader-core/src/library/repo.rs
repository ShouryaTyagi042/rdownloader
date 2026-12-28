//! Persistence for library items and their search index.

use std::path::PathBuf;

use chrono::{DateTime, Utc};

use super::{Category, CategoryCounts, LibraryItem, LibraryQuery, LibrarySort, ProcessingStatus};
use crate::db::Database;
use crate::download::{DownloadId, DownloadOrigin};
use crate::error::{CoreError, Result};

/// What a worker needs to process one item.
#[derive(Debug, Clone)]
pub struct ItemSource {
    pub id: DownloadId,
    pub file_path: Option<PathBuf>,
    pub filename: Option<String>,
    pub url: String,
    pub page_url: Option<String>,
    pub origin: Option<DownloadOrigin>,
    pub title: Option<String>,
    pub extractor: Option<String>,
    pub playlist_title: Option<String>,
    pub category_override: Option<Category>,
}

/// A worker's findings.
#[derive(Debug, Clone, Default)]
pub struct Processed {
    pub status: Option<ProcessingStatus>,
    pub category: Option<Category>,
    pub size_bytes: Option<u64>,
    pub container: Option<String>,
    pub duration_ms: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub bitrate: Option<u64>,
    pub has_thumbnail: bool,
    pub partial_hash: Option<String>,
    pub content_hash: Option<String>,
    pub missing: bool,
    pub error: Option<String>,
    /// Indexed for search.
    pub title: String,
    pub filename: String,
}

/// Another item with the same size and partial hash.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub id: DownloadId,
    pub content_hash: Option<String>,
    pub file_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct LibraryRepository {
    db: Database,
}

fn parse_id(s: &str) -> Result<DownloadId> {
    s.parse()
        .map_err(|_| CoreError::Corrupt(format!("invalid download id {s:?}")))
}

fn i64_of(v: Option<u64>) -> Option<i64> {
    v.and_then(|n| i64::try_from(n).ok())
}

fn u64_of(v: Option<i64>) -> Option<u64> {
    v.and_then(|n| u64::try_from(n).ok())
}

fn u32_of(v: Option<i64>) -> Option<u32> {
    v.and_then(|n| u32::try_from(n).ok())
}

fn count(n: i64) -> u32 {
    u32::try_from(n).unwrap_or(0)
}

/// Turns user text into an FTS5 query: every word must match as a prefix.
/// Returns `None` for text without words (no filtering).
#[must_use]
pub fn fts_query(text: &str) -> Option<String> {
    let terms: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(12)
        .map(|w| format!("\"{w}\"*"))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" AND "))
}

impl LibraryRepository {
    #[must_use]
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// Adds every completed download that isn't in the library yet (first
    /// run, or downloads finished while processing was off).
    pub async fn backfill(&self) -> Result<u64> {
        let now = Utc::now();
        Ok(sqlx::query!(
            "INSERT INTO library_items (download_id, added_at, updated_at)
             SELECT d.id, COALESCE(d.completed_at, d.updated_at), ?1 FROM downloads d
             WHERE d.status = 'completed' AND d.removed_at IS NULL
             ON CONFLICT (download_id) DO NOTHING",
            now
        )
        .execute(self.db.pool())
        .await?
        .rows_affected())
    }

    /// Adds (or re-queues) one completed download.
    pub async fn enqueue(&self, id: DownloadId, added_at: DateTime<Utc>) -> Result<()> {
        let id = id.to_string();
        let now = Utc::now();
        sqlx::query!(
            "INSERT INTO library_items (download_id, added_at, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (download_id) DO UPDATE SET status = 'pending', updated_at = ?3",
            id,
            added_at,
            now
        )
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    /// Items waiting for processing, with when their download completed.
    pub async fn pending(&self) -> Result<Vec<(DownloadId, DateTime<Utc>)>> {
        sqlx::query!(
            r#"SELECT l.download_id AS "id!", l.added_at AS "added_at!: DateTime<Utc>"
               FROM library_items l
               JOIN downloads d ON d.id = l.download_id
               WHERE l.status = 'pending' AND d.removed_at IS NULL
               ORDER BY l.added_at DESC"#
        )
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|r| Ok((parse_id(&r.id)?, r.added_at)))
        .collect()
    }

    /// Marks failed and missing items for another pass; returns them.
    pub async fn requeue_problems(&self) -> Result<Vec<(DownloadId, DateTime<Utc>)>> {
        let now = Utc::now();
        sqlx::query!(
            "UPDATE library_items SET status = 'pending', updated_at = ?1
             WHERE status = 'failed' OR missing = 1",
            now
        )
        .execute(self.db.pool())
        .await?;
        self.pending().await
    }

    pub async fn source(&self, id: DownloadId) -> Result<ItemSource> {
        let key = id.to_string();
        let row = sqlx::query!(
            r#"SELECT d.file_path, d.filename, s.url AS "url?", s.page_url AS "page_url?",
                      s.origin AS "origin?", mm.title AS "title?", mm.extractor AS "extractor?",
                      l.category_override,
                      (SELECT p.title FROM playlist_items i JOIN playlists p ON p.id = i.playlist_id
                        WHERE i.download_id = d.id LIMIT 1) AS "playlist_title?: String"
               FROM library_items l
               JOIN downloads d ON d.id = l.download_id
               LEFT JOIN download_sources s ON s.download_id = d.id
               LEFT JOIN media_metadata mm ON mm.download_id = d.id
               WHERE l.download_id = ?1 AND d.removed_at IS NULL"#,
            key
        )
        .fetch_optional(self.db.pool())
        .await?
        .ok_or(CoreError::NotFound(id))?;
        Ok(ItemSource {
            id,
            file_path: row.file_path.map(PathBuf::from),
            filename: row.filename,
            url: row.url.unwrap_or_default(),
            page_url: row.page_url,
            origin: row.origin.as_deref().and_then(DownloadOrigin::parse),
            title: row.title,
            extractor: row.extractor,
            playlist_title: row.playlist_title,
            category_override: row.category_override.as_deref().and_then(Category::parse),
        })
    }

    pub async fn save(&self, id: DownloadId, p: &Processed) -> Result<()> {
        let key = id.to_string();
        let now = Utc::now();
        let status = p.status.unwrap_or(ProcessingStatus::Ready).as_str();
        let category = p.category.unwrap_or(Category::Other).as_str();
        let size = i64_of(p.size_bytes);
        let duration = i64_of(p.duration_ms);
        let bitrate = i64_of(p.bitrate);
        let mut tx = self.db.begin_write().await?;
        let rowid = sqlx::query_scalar!(
            r#"UPDATE library_items SET status = ?2, category = ?3, size_bytes = ?4, container = ?5,
                 duration_ms = ?6, width = ?7, height = ?8, vcodec = ?9, acodec = ?10, bitrate = ?11,
                 has_thumbnail = ?12, partial_hash = ?13, content_hash = ?14, missing = ?15,
                 error = ?16, updated_at = ?17
               WHERE download_id = ?1 RETURNING rowid AS "rowid!: i64""#,
            key,
            status,
            category,
            size,
            p.container,
            duration,
            p.width,
            p.height,
            p.vcodec,
            p.acodec,
            bitrate,
            p.has_thumbnail,
            p.partial_hash,
            p.content_hash,
            p.missing,
            p.error,
            now
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CoreError::NotFound(id))?;
        sqlx::query!("DELETE FROM library_fts WHERE rowid = ?1", rowid)
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            "INSERT INTO library_fts (rowid, title, filename) VALUES (?1, ?2, ?3)",
            rowid,
            p.title,
            p.filename
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn candidates(
        &self,
        id: DownloadId,
        size: u64,
        partial: &str,
    ) -> Result<Vec<Candidate>> {
        let key = id.to_string();
        let size = i64_of(Some(size));
        sqlx::query!(
            r#"SELECT l.download_id AS "id!", l.content_hash, d.file_path
               FROM library_items l JOIN downloads d ON d.id = l.download_id
               WHERE l.size_bytes = ?1 AND l.partial_hash = ?2 AND l.download_id <> ?3
                 AND d.removed_at IS NULL AND l.missing = 0"#,
            size,
            partial,
            key
        )
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|r| {
            Ok(Candidate {
                id: parse_id(&r.id)?,
                content_hash: r.content_hash,
                file_path: r.file_path.map(PathBuf::from),
            })
        })
        .collect()
    }

    pub async fn set_content_hash(&self, id: DownloadId, hash: &str) -> Result<()> {
        let key = id.to_string();
        sqlx::query!(
            "UPDATE library_items SET content_hash = ?2 WHERE download_id = ?1",
            key,
            hash
        )
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn set_override(&self, id: DownloadId, category: Option<Category>) -> Result<()> {
        let key = id.to_string();
        let value = category.map(Category::as_str);
        let now = Utc::now();
        let done = sqlx::query!(
            "UPDATE library_items SET category_override = ?2, updated_at = ?3 WHERE download_id = ?1",
            key,
            value,
            now
        )
        .execute(self.db.pool())
        .await?;
        if done.rows_affected() == 0 {
            return Err(CoreError::NotFound(id));
        }
        Ok(())
    }

    pub async fn set_missing(&self, id: DownloadId, missing: bool) -> Result<()> {
        let key = id.to_string();
        let now = Utc::now();
        sqlx::query!(
            "UPDATE library_items SET missing = ?2, updated_at = ?3 WHERE download_id = ?1",
            key,
            missing,
            now
        )
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn pending_count(&self) -> Result<u32> {
        let n = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "n!: i64" FROM library_items l JOIN downloads d ON d.id = l.download_id
               WHERE l.status = 'pending' AND d.removed_at IS NULL"#
        )
        .fetch_one(self.db.pool())
        .await?;
        Ok(count(n))
    }

    pub async fn get(&self, id: DownloadId) -> Result<LibraryItem> {
        self.select(None, None, false, Some(id), LibrarySort::Recent, 1)
            .await?
            .pop()
            .ok_or(CoreError::NotFound(id))
    }

    /// Items matching the query, plus the total before the limit.
    pub async fn list(&self, q: &LibraryQuery) -> Result<(Vec<LibraryItem>, u32)> {
        let search = q.search.as_deref().and_then(fts_query);
        let dups = q.duplicates_only.unwrap_or(false);
        let limit = q.limit.unwrap_or(500).clamp(1, 1000);
        let items = self
            .select(
                q.category,
                search.as_deref(),
                dups,
                None,
                q.sort.unwrap_or_default(),
                limit,
            )
            .await?;
        let category = q.category.map(Category::as_str);
        let total = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "n!: i64" FROM library_items l JOIN downloads d ON d.id = l.download_id
               WHERE d.removed_at IS NULL
                 AND (?1 IS NULL OR COALESCE(l.category_override, l.category) = ?1)
                 AND (?2 IS NULL OR l.rowid IN (SELECT rowid FROM library_fts WHERE library_fts MATCH ?2))
                 AND (?3 = 0 OR EXISTS (SELECT 1 FROM library_items o JOIN downloads od ON od.id = o.download_id
                      WHERE o.content_hash = l.content_hash AND o.download_id <> l.download_id
                        AND od.removed_at IS NULL))"#,
            category,
            search,
            dups
        )
        .fetch_one(self.db.pool())
        .await?;
        Ok((items, count(total)))
    }

    /// Counts per category (and duplicates) for a search.
    pub async fn counts(&self, search: Option<&str>) -> Result<CategoryCounts> {
        let search = search.and_then(fts_query);
        let rows = sqlx::query!(
            r#"SELECT COALESCE(l.category_override, l.category) AS "category!: String",
                      COUNT(*) AS "n!: i64",
                      SUM(EXISTS (SELECT 1 FROM library_items o JOIN downloads od ON od.id = o.download_id
                          WHERE o.content_hash = l.content_hash AND o.download_id <> l.download_id
                            AND od.removed_at IS NULL)) AS "dups!: i64"
               FROM library_items l JOIN downloads d ON d.id = l.download_id
               WHERE d.removed_at IS NULL
                 AND (?1 IS NULL OR l.rowid IN (SELECT rowid FROM library_fts WHERE library_fts MATCH ?1))
               GROUP BY 1"#,
            search
        )
        .fetch_all(self.db.pool())
        .await?;
        let mut c = CategoryCounts::default();
        for row in rows {
            let n = count(row.n);
            c.all += n;
            c.duplicates += count(row.dups);
            match Category::parse(&row.category).unwrap_or(Category::Other) {
                Category::Video => c.video += n,
                Category::Audio => c.audio += n,
                Category::Podcast => c.podcast += n,
                Category::Course => c.course += n,
                Category::Image => c.image += n,
                Category::Document => c.document += n,
                Category::Other => c.other += n,
            }
        }
        Ok(c)
    }

    pub async fn recent(&self, limit: u32) -> Result<Vec<LibraryItem>> {
        self.select(None, None, false, None, LibrarySort::Recent, limit)
            .await
    }

    async fn select(
        &self,
        category: Option<Category>,
        search: Option<&str>,
        dups: bool,
        id: Option<DownloadId>,
        sort: LibrarySort,
        limit: u32,
    ) -> Result<Vec<LibraryItem>> {
        let category = category.map(Category::as_str);
        let id = id.map(|i| i.to_string());
        let sort = sort.as_str();
        let rows = sqlx::query!(
            r#"SELECT l.download_id AS "id!", l.status, l.category, l.category_override,
                      l.size_bytes, l.container, l.duration_ms, l.width, l.height, l.vcodec,
                      l.acodec, l.bitrate, l.has_thumbnail AS "has_thumbnail!: bool",
                      l.missing AS "missing!: bool", l.error,
                      l.added_at AS "added_at!: DateTime<Utc>", l.updated_at AS "updated_at!: DateTime<Utc>",
                      d.filename, d.file_path, s.url AS "url?", mm.title AS "title?",
                      mm.extractor AS "extractor?",
                      (SELECT COUNT(*) FROM library_items o JOIN downloads od ON od.id = o.download_id
                        WHERE o.content_hash = l.content_hash AND o.download_id <> l.download_id
                          AND od.removed_at IS NULL) AS "dups!: i64"
               FROM library_items l
               JOIN downloads d ON d.id = l.download_id
               LEFT JOIN download_sources s ON s.download_id = d.id
               LEFT JOIN media_metadata mm ON mm.download_id = d.id
               WHERE d.removed_at IS NULL
                 AND (?1 IS NULL OR COALESCE(l.category_override, l.category) = ?1)
                 AND (?2 IS NULL OR l.rowid IN (SELECT rowid FROM library_fts WHERE library_fts MATCH ?2))
                 AND (?3 = 0 OR EXISTS (SELECT 1 FROM library_items o JOIN downloads od ON od.id = o.download_id
                      WHERE o.content_hash = l.content_hash AND o.download_id <> l.download_id
                        AND od.removed_at IS NULL))
                 AND (?4 IS NULL OR l.download_id = ?4)
               ORDER BY
                 CASE WHEN ?5 = 'title' THEN COALESCE(mm.title, d.filename) END COLLATE NOCASE ASC,
                 CASE WHEN ?5 = 'size' THEN l.size_bytes END DESC,
                 CASE WHEN ?5 = 'duration' THEN l.duration_ms END DESC,
                 l.added_at DESC
               LIMIT ?6"#,
            category,
            search,
            dups,
            id,
            sort,
            limit
        )
        .fetch_all(self.db.pool())
        .await?;
        rows.into_iter()
            .map(|r| {
                let file_path = r.file_path.clone();
                let filename = file_path
                    .as_deref()
                    .and_then(|p| std::path::Path::new(p).file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .or(r.filename.clone())
                    .unwrap_or_default();
                let auto = Category::parse(&r.category).unwrap_or(Category::Other);
                let overridden = r.category_override.as_deref().and_then(Category::parse);
                Ok(LibraryItem {
                    id: parse_id(&r.id)?,
                    title: r
                        .title
                        .filter(|t| !t.trim().is_empty())
                        .unwrap_or_else(|| filename.clone()),
                    filename,
                    file_path,
                    source_url: r.url.unwrap_or_default(),
                    extractor: r.extractor,
                    category: overridden.unwrap_or(auto),
                    category_overridden: overridden.is_some(),
                    status: ProcessingStatus::parse(&r.status),
                    error: r.error,
                    missing: r.missing,
                    size_bytes: u64_of(r.size_bytes),
                    container: r.container,
                    #[allow(clippy::cast_precision_loss)]
                    duration: r.duration_ms.map(|ms| ms as f64 / 1000.0),
                    width: u32_of(r.width),
                    height: u32_of(r.height),
                    vcodec: r.vcodec,
                    acodec: r.acodec,
                    bitrate: u64_of(r.bitrate),
                    has_thumbnail: r.has_thumbnail,
                    duplicate_count: count(r.dups),
                    added_at: r.added_at,
                    updated_at: r.updated_at,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::fts_query;

    #[test]
    fn search_text_becomes_a_safe_prefix_query() {
        assert_eq!(fts_query("big buck"), Some("\"big\"* AND \"buck\"*".into()));
        // Operators and quotes can't be injected.
        assert_eq!(
            fts_query("a\" OR x NEAR(y"),
            Some("\"a\"* AND \"OR\"* AND \"x\"* AND \"NEAR\"* AND \"y\"*".into())
        );
        assert_eq!(fts_query("  -- "), None);
    }
}
