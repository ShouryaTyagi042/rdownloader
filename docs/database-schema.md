# Database schema

SQLite, one file per user at `<app data dir>/rdownloader.db`. Connections are opened with:

| Setting        | Value  | Why                                               |
| -------------- | ------ | ------------------------------------------------- |
| `journal_mode` | WAL    | the UI can read while the download manager writes |
| `synchronous`  | NORMAL | safe with WAL, far fewer fsyncs                   |
| `foreign_keys` | ON     | enforced on every connection                      |
| `busy_timeout` | 5 s    | wait on brief write contention instead of failing |

Migrations: `crates/rdownloader-core/migrations/NNNN_description.sql`, applied at startup by
`sqlx::migrate!` and tracked in `_sqlx_migrations`. Migrations are append-only. A shipped migration is
never edited.

Large media files are never stored in SQLite. Only paths and metadata are.

## Current tables

### `settings` (migration 0001)

| Column       | Type    | Notes                             |
| ------------ | ------- | --------------------------------- |
| `key`        | TEXT PK | setting name                      |
| `value`      | TEXT    | JSON, `CHECK (json_valid(value))` |
| `updated_at` | TEXT    | RFC 3339 UTC timestamp            |

`STRICT` table. Accessed only through `SettingsRepository`, which (de)serialises with serde. Reading a
value of the wrong shape is a `CoreError::SettingDecode`, never a silent default.

## Planned tables

Finalised in the phase that introduces them.

| Table                  | Phase | Purpose                                                           | Key columns                                                                                                                                                                                  |
| ---------------------- | ----- | ----------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `downloads`            | 1     | one row per task, app UUID primary key                            | `id`, `status`, `kind`, `filename`, `destination_dir`, `total_bytes`, `downloaded_bytes`, `speed_bps`, `priority`, `error_code`, `error_message`, `created_at`, `started_at`, `completed_at` |
| `download_engine_refs` | 1     | engine IDs (aria2 GID, yt-dlp job) kept apart from the domain row | `download_id` FK, `engine`, `engine_ref`, `active`                                                                                                                                           |
| `download_sources`     | 1     | origin of a download, **no secrets**                              | `download_id` FK, `url`, `referrer`, `safe_headers` (JSON), `origin`, `page_url`                                                                                                             |
| `download_history`     | 1     | append-only log of state transitions                              | `download_id` FK, `from_status`, `to_status`, `at`, `detail`                                                                                                                                 |
| `media_metadata`       | 4/6   | ffprobe / yt-dlp metadata                                         | `download_id` FK, `title`, `duration_ms`, `width`, `height`, codecs, `thumbnail_path`, `content_hash`                                                                                        |
| `playlists`            | 5     | playlist header                                                   | `id`, `source_url`, `title`, `extractor`                                                                                                                                                     |
| `playlist_items`       | 5     | entries and their selection and download state                    | `playlist_id` FK, `position`, `entry_url`, `selected`, `download_id` FK                                                                                                                      |

Planned indexes: `downloads(status)`, `downloads(created_at)`, `download_engine_refs(engine, engine_ref)`,
`download_history(download_id, at)`, `playlist_items(playlist_id, position)`,
`media_metadata(content_hash)`.

Every status change writes the `downloads` row and its `download_history` row in one transaction.
