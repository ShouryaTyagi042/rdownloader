-- Phase 7: smart download management.

-- Why the app (not the user) paused a download, so automation can resume
-- exactly what it paused once the condition clears.
ALTER TABLE downloads ADD COLUMN hold_reason TEXT
    CHECK (hold_reason IS NULL OR hold_reason IN ('schedule', 'offline', 'lowDisk'));
-- Start time for a scheduled download (held with reason 'schedule').
ALTER TABLE downloads ADD COLUMN scheduled_at TEXT;
-- Automatic retries after failures (exponential backoff).
ALTER TABLE downloads ADD COLUMN retry_count INTEGER NOT NULL DEFAULT 0 CHECK (retry_count >= 0);
ALTER TABLE downloads ADD COLUMN next_retry_at TEXT;
-- Retry budget at the time the retry was planned (shown as "attempt 2 of 5").
ALTER TABLE downloads ADD COLUMN retry_max INTEGER NOT NULL DEFAULT 0 CHECK (retry_max >= 0);
-- The rule that shaped this download (shown in the UI).
ALTER TABLE downloads ADD COLUMN rule_name TEXT;

CREATE INDEX idx_downloads_hold ON downloads (hold_reason) WHERE hold_reason IS NOT NULL;
CREATE INDEX idx_downloads_next_retry ON downloads (next_retry_at) WHERE next_retry_at IS NOT NULL;

-- Download rules: conditions → actions, evaluated in `position` order; the
-- first enabled match wins for each action.
CREATE TABLE download_rules (
    id         TEXT PRIMARY KEY NOT NULL,
    name       TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    enabled    INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    position   INTEGER NOT NULL,
    conditions TEXT NOT NULL CHECK (json_valid(conditions)),
    actions    TEXT NOT NULL CHECK (json_valid(actions)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE INDEX idx_download_rules_position ON download_rules (position);

-- Speed limits for time windows (local time).
CREATE TABLE bandwidth_schedules (
    id           TEXT PRIMARY KEY NOT NULL,
    name         TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    enabled      INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    -- JSON array of weekdays, 0 = Monday … 6 = Sunday.
    days         TEXT NOT NULL CHECK (json_valid(days)),
    start_minute INTEGER NOT NULL CHECK (start_minute BETWEEN 0 AND 1439),
    end_minute   INTEGER NOT NULL CHECK (end_minute BETWEEN 0 AND 1439),
    limit_bps    INTEGER NOT NULL CHECK (limit_bps >= 0),
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
) STRICT;
