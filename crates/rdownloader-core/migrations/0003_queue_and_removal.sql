-- Phase 2: queue ordering and "remove from list".
-- `priority` already exists (0002); higher runs first. Removing a download
-- hides it from the list but keeps its row and history.
ALTER TABLE downloads ADD COLUMN removed_at TEXT;

CREATE INDEX idx_downloads_queue ON downloads (priority DESC, created_at);
