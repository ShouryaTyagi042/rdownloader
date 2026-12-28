-- Phase 1: download tasks, their engine identifiers, sources and history.
-- IDs are application UUIDs stored as hyphenated TEXT. Timestamps are
-- RFC 3339 UTC TEXT. Booleans are INTEGER 0/1 (STRICT tables).

CREATE TABLE downloads (
    id               TEXT PRIMARY KEY NOT NULL,
    status           TEXT NOT NULL CHECK (status IN (
                         'queued', 'extracting', 'downloading', 'processing',
                         'completed', 'paused', 'failed', 'cancelled')),
    paused_by_user   INTEGER NOT NULL DEFAULT 0 CHECK (paused_by_user IN (0, 1)),
    pause_note       TEXT,
    kind             TEXT NOT NULL DEFAULT 'file' CHECK (kind IN ('file', 'media')),
    filename         TEXT,
    destination_dir  TEXT NOT NULL,
    file_path        TEXT,
    total_bytes      INTEGER CHECK (total_bytes IS NULL OR total_bytes >= 0),
    downloaded_bytes INTEGER NOT NULL DEFAULT 0 CHECK (downloaded_bytes >= 0),
    speed_bps        INTEGER NOT NULL DEFAULT 0,
    priority         INTEGER NOT NULL DEFAULT 0,
    connections      INTEGER,
    speed_limit_bps  INTEGER,
    checksum         TEXT,
    error_code       TEXT,
    error_message    TEXT,
    created_at       TEXT NOT NULL,
    started_at       TEXT,
    completed_at     TEXT,
    updated_at       TEXT NOT NULL
) STRICT;

CREATE INDEX idx_downloads_status ON downloads (status);
CREATE INDEX idx_downloads_created_at ON downloads (created_at);

-- Engine-specific identifiers (aria2 GID, yt-dlp job) live apart from the
-- domain row so the rest of the app never depends on them.
CREATE TABLE download_engine_refs (
    download_id TEXT NOT NULL REFERENCES downloads (id) ON DELETE CASCADE,
    engine      TEXT NOT NULL CHECK (engine IN ('aria2', 'ytdlp')),
    engine_ref  TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    PRIMARY KEY (download_id, engine)
) STRICT;

CREATE UNIQUE INDEX idx_engine_refs_lookup ON download_engine_refs (engine, engine_ref);

-- Where a download came from. Never holds credentials: sensitive headers stay
-- in memory and only the fact that they existed is recorded.
CREATE TABLE download_sources (
    download_id           TEXT PRIMARY KEY NOT NULL REFERENCES downloads (id) ON DELETE CASCADE,
    url                   TEXT NOT NULL,
    safe_headers          TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(safe_headers)),
    had_sensitive_headers INTEGER NOT NULL DEFAULT 0 CHECK (had_sensitive_headers IN (0, 1)),
    origin                TEXT NOT NULL CHECK (origin IN ('manual', 'extension', 'playlist')),
    page_url              TEXT
) STRICT;

-- Append-only log of lifecycle transitions.
CREATE TABLE download_history (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    download_id TEXT NOT NULL REFERENCES downloads (id) ON DELETE CASCADE,
    from_status TEXT,
    to_status   TEXT NOT NULL,
    at          TEXT NOT NULL,
    detail      TEXT
) STRICT;

CREATE INDEX idx_download_history_download ON download_history (download_id, at);
