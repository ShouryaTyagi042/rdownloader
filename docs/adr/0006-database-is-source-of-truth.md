# ADR 0006: The database is the source of truth; the app owns engine IDs

**Status:** accepted · 2026-12-28

## Context

aria2 has its own session file and assigns its own GIDs. If the app relied on either, recovery would depend on aria2's file format, and there would be a window where aria2 knows a download the app doesn't.

## Decision

- **The app generates each GID** (16 random hex characters, via `DownloadEngine::new_ref`) and **persists it before calling `addUri`** with the `gid` option. Every notification therefore maps to a known download.
- Engine IDs live in `download_engine_refs`, separate from `downloads`. The UI only sees application UUIDs.
- aria2's session file is not used. When the engine reports `Ready` (first start or restart), the manager resubmits every unfinished download **with its original GID** and `continue=true`. aria2 then resumes from the partial file and its `.aria2` control file.
- Recovery rules (user decision, 2026-12-28: unfinished downloads resume automatically):
  - `downloading` / `extracting` → `queued`, then resubmitted and started.
  - `queued` → resubmitted and started.
  - `paused` → resubmitted _paused_ (with the same GID, so a later resume works).
  - A download that needed credentials headers, which are held only in memory → `paused` with a note explaining why.
- Commands and engine events go through one async lock. Each engine event moves a download only from the states it can legitimately arrive in, so a late `started` after a user pause is ignored.

## Consequences

- Recovery is tested without aria2 (manager unit tests) and with real aria2 (`manager_e2e`: restart mid-download resumes from a non-zero byte offset; user-paused downloads stay paused).
- Two transitions were added to the lifecycle table: `downloading → queued` and `extracting → queued` (resubmitted after an engine restart).
