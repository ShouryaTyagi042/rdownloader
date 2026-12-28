-- Phase 6: media library. One row per completed download, filled in by the
-- library workers (ffprobe metadata, thumbnail, category, hashes).

CREATE TABLE library_items (
    download_id       TEXT PRIMARY KEY NOT NULL REFERENCES downloads (id) ON DELETE CASCADE,
    status            TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'ready', 'failed')),
    category          TEXT NOT NULL DEFAULT 'other' CHECK (category IN (
                          'video', 'audio', 'podcast', 'course', 'image', 'document', 'other')),
    -- Set by the user; wins over the automatic category.
    category_override TEXT CHECK (category_override IS NULL OR category_override IN (
                          'video', 'audio', 'podcast', 'course', 'image', 'document', 'other')),
    size_bytes        INTEGER CHECK (size_bytes IS NULL OR size_bytes >= 0),
    container         TEXT,
    duration_ms       INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
    width             INTEGER,
    height            INTEGER,
    vcodec            TEXT,
    acodec            TEXT,
    bitrate           INTEGER,
    has_thumbnail     INTEGER NOT NULL DEFAULT 0 CHECK (has_thumbnail IN (0, 1)),
    -- BLAKE3 of size + first and last MiB: cheap duplicate candidates.
    partial_hash      TEXT,
    -- BLAKE3 of the whole file, computed only for candidates.
    content_hash      TEXT,
    missing           INTEGER NOT NULL DEFAULT 0 CHECK (missing IN (0, 1)),
    error             TEXT,
    added_at          TEXT NOT NULL,
    updated_at        TEXT NOT NULL
) STRICT;

CREATE INDEX idx_library_added ON library_items (added_at);
CREATE INDEX idx_library_category ON library_items (category, category_override);
CREATE INDEX idx_library_partial ON library_items (size_bytes, partial_hash);
CREATE INDEX idx_library_content ON library_items (content_hash);
CREATE INDEX idx_library_status ON library_items (status);

-- Title and file-name search. rowid = library_items.rowid.
CREATE VIRTUAL TABLE library_fts USING fts5 (
    title,
    filename,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TRIGGER library_items_fts_delete AFTER DELETE ON library_items BEGIN
    DELETE FROM library_fts WHERE rowid = old.rowid;
END;

-- Hashes now live with the library item (they cover non-media files too).
DROP INDEX idx_media_metadata_hash;
ALTER TABLE media_metadata DROP COLUMN content_hash;
