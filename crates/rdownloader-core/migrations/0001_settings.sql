-- Phase 0: application settings as a typed key/value store.
-- Values are JSON so each setting keeps its own shape; the Rust side
-- (de)serialises them through serde. Download tables arrive in Phase 1.
CREATE TABLE settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value      TEXT NOT NULL CHECK (json_valid(value)),
    updated_at TEXT NOT NULL
) STRICT;
