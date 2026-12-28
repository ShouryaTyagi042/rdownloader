-- Phase 4: media downloads (yt-dlp).
-- The chosen format/audio/subtitle options are kept so a media download can
-- be resubmitted after a restart; display metadata lives in media_metadata.
ALTER TABLE downloads ADD COLUMN media_options TEXT
    CHECK (media_options IS NULL OR json_valid(media_options));

CREATE TABLE media_metadata (
    download_id   TEXT PRIMARY KEY NOT NULL REFERENCES downloads (id) ON DELETE CASCADE,
    title         TEXT,
    duration_ms   INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
    width         INTEGER,
    height        INTEGER,
    vcodec        TEXT,
    acodec        TEXT,
    extractor     TEXT,
    thumbnail_url TEXT,
    -- Filled from the file itself by ffprobe in Phase 6.
    content_hash  TEXT,
    updated_at    TEXT NOT NULL
) STRICT;

CREATE INDEX idx_media_metadata_hash ON media_metadata (content_hash);
