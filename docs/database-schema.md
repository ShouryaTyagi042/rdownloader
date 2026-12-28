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

### `downloads` (migration 0002)

One row per task. `id` is the application UUID as hyphenated TEXT.

| Column                                                             | Notes                                                                     |
| ------------------------------------------------------------------ | ------------------------------------------------------------------------- |
| `status`                                                           | `CHECK` against the eight lifecycle states, indexed                       |
| `paused_by_user`, `pause_note`                                     | why a download is paused (user vs. recovery)                              |
| `kind`                                                             | `file` (Phase 1) or `media` (Phase 4)                                     |
| `filename`, `destination_dir`, `file_path`                         | requested or detected name, folder, and final path reported by the engine |
| `total_bytes`, `downloaded_bytes`, `speed_bps`                     | progress, written about every 5 s and on state changes                    |
| `priority`, `connections`, `speed_limit_bps`, `checksum`           | per-download options (`checksum` as `algo=hex`)                           |
| `error_code`, `error_message`                                      | set only in `failed`, e.g. `aria2:3`                                      |
| `created_at` (indexed), `started_at`, `completed_at`, `updated_at` | RFC 3339 UTC                                                              |

### `download_engine_refs` (migration 0002)

`(download_id, engine)` primary key, plus a unique index on `(engine, engine_ref)`. Holds the aria2
GID, which the app generates and stores _before_ calling aria2 (ADR 0006). `ON DELETE CASCADE`.

### `download_sources` (migration 0002)

`url`, `safe_headers` (a JSON array, `json_valid` check), `had_sensitive_headers`, `origin`
(`manual` / `extension` / `playlist`), `page_url`. **Credentials headers are never stored.** Only the
fact that they existed is recorded.

### `download_history` (migration 0002)

Append-only: `from_status`, `to_status`, `at`, `detail` (e.g. "paused by user", "engine restarted;
resubmitted"). Indexed on `(download_id, at)`. Written in the same transaction as each status change.

### Migration 0003: queue and removal

- `downloads.removed_at` (TEXT, nullable): set by "Remove from list". Removed rows are excluded from every query but keep their history (a `removed from list` history entry is added).
- Index `idx_downloads_queue (priority DESC, created_at)`. `priority` (higher runs first) is set by "Move to top/bottom" and "Start now", and orders resubmission after a restart.

### Migration 0004: media downloads

- `downloads.media_options` (JSON, `json_valid`): the chosen `MediaSelection` (format selector, audio conversion, subtitle languages), used to resubmit after a restart.
- `media_metadata` (one row per media download, `ON DELETE CASCADE`): `title`, `duration_ms`, `width`, `height`, `vcodec`, `acodec`, `extractor`, `thumbnail_url`, `content_hash` (filled in Phase 6), `updated_at`. Indexed on `content_hash`.
- `download_engine_refs.engine` is now `aria2` or `ytdlp`, and every manager operation routes by it.

### Migration 0005: playlists

- `playlists`: `id`, `source_url` (`UNIQUE`; a re-import refreshes the row), `title`, `extractor`, `thumbnail`, `entry_count`, `created_at`, `updated_at`. Indexed on `updated_at` (recent list).
- `playlist_items`, keyed by `(playlist_id, entry_id)` and `ON DELETE CASCADE` from the playlist:
  - `position` (≥ 1), `url`, `title`, `duration_ms`, `thumbnail_url`;
  - `selected` (0/1, default 1);
  - `download_id` (FK to `downloads`, `ON DELETE SET NULL`);
  - `skip_reason` (`alreadyDownloaded` / `inProgress` / `duplicate`).
  - Indexed on `(playlist_id, position)` and `download_id`.
- `idx_download_sources_url` on `download_sources(url)` speeds up the duplicate check.
- Playlist batch defaults are stored as JSON under the `playlist.defaults` key in `settings`.

### Migration 0006: media library

- `library_items`: one row per completed download, `ON DELETE CASCADE`.
  - Processing: `status` (`pending` / `ready` / `failed`), `error`, `missing`.
  - Category: `category` (automatic) and `category_override` (set by the user). Both use `video`, `audio`, `podcast`, `course`, `image`, `document` or `other`.
  - ffprobe metadata: `size_bytes`, `container`, `duration_ms`, `width`, `height`, `vcodec`, `acodec`, `bitrate`, and `has_thumbnail`.
  - Hashes: `partial_hash` (BLAKE3 of size + first and last MiB) and `content_hash` (full BLAKE3, only for duplicate candidates).
  - `added_at` (when the download completed) and `updated_at`.
  - Indexed on `added_at`, `(category, category_override)`, `(size_bytes, partial_hash)`, `content_hash` and `status`.
- `library_fts`: an FTS5 table over `title` and `filename` (`unicode61`, diacritics removed), keyed by `library_items.rowid`. A trigger deletes the index row with its item.
- `media_metadata.content_hash` and its index are dropped. Hashes live on the library row.
- Organising settings are stored as JSON under the `library.settings` key in `settings`.

### Migration 0007: smart download management

- `downloads` gains:
  - `hold_reason` (`schedule` / `offline` / `lowDisk`): a pause made by automation, released only by automation;
  - `scheduled_at`;
  - `retry_count`, `retry_max` and `next_retry_at` (planned automatic retry);
  - `rule_name`.
  - Partial indexes on `hold_reason` and `next_retry_at`.
- `download_rules`: `id`, `name`, `enabled`, `position` (evaluation order), `conditions` (JSON: domains, extensions, categories), `actions` (JSON: folder, skipIfExists, speedLimitBps, priority).
- `bandwidth_schedules`: `id`, `name`, `enabled`, `days` (JSON, 0 = Monday), `start_minute`, `end_minute` (local time; end < start = overnight), `limit_bps`.
- Automation settings are stored as JSON under `automation.settings` in `settings`.

## Planned tables

| Table            | Phase | Purpose                                                                                      |
| ---------------- | ----- | -------------------------------------------------------------------------------------------- |
| `media_metadata` | 4/6   | ffprobe / yt-dlp metadata: title, duration, dimensions, codecs, thumbnail path, content hash |

Phase 8 may add a diagnostics/log index; no further tables are planned.
