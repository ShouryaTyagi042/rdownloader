-- Phase 5: playlists and their entries. Entries link to the download created
-- for them; that link (and the skip reason) is the per-item status.
CREATE TABLE playlists (
    id          TEXT PRIMARY KEY NOT NULL,
    source_url  TEXT NOT NULL UNIQUE,
    title       TEXT NOT NULL,
    extractor   TEXT NOT NULL,
    thumbnail   TEXT,
    entry_count INTEGER NOT NULL DEFAULT 0 CHECK (entry_count >= 0),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT;

CREATE INDEX idx_playlists_updated ON playlists (updated_at);

CREATE TABLE playlist_items (
    playlist_id   TEXT NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    entry_id      TEXT NOT NULL,
    position      INTEGER NOT NULL CHECK (position >= 1),
    url           TEXT NOT NULL,
    title         TEXT,
    duration_ms   INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
    thumbnail_url TEXT,
    selected      INTEGER NOT NULL DEFAULT 1 CHECK (selected IN (0, 1)),
    download_id   TEXT REFERENCES downloads (id) ON DELETE SET NULL,
    skip_reason   TEXT CHECK (skip_reason IS NULL OR skip_reason IN ('alreadyDownloaded', 'inProgress', 'duplicate')),
    PRIMARY KEY (playlist_id, entry_id)
) STRICT;

CREATE INDEX idx_playlist_items_position ON playlist_items (playlist_id, position);
CREATE INDEX idx_playlist_items_download ON playlist_items (download_id);
CREATE INDEX idx_download_sources_url ON download_sources (url);
