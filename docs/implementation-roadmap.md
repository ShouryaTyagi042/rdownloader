# Implementation roadmap

Phases are built strictly one at a time. Each phase ends with tests, typecheck, lint and build all
passing, docs updated, and [`implementation-status.md`](implementation-status.md) recording the
verification.

| Phase | Name                                | Deliverable                                                                           | Status             |
| ----- | ----------------------------------- | ------------------------------------------------------------------------------------- | ------------------ |
| 0     | Repository setup and architecture   | running desktop shell, toolchain, docs                                                | ✅ done 2026-12-28 |
| 1     | Core download engine (aria2)        | direct HTTP/HTTPS downloads with pause/resume/cancel, live progress, restart recovery | ✅ done 2026-12-28 |
| 2     | Desktop application UI              | full Downloads/Settings experience on the Phase 1 engine                              | ✅ done 2026-12-28 |
| 3     | Chrome extension + Native Messaging | extension sends downloads to the app and tracks progress                              | ✅ done 2026-12-28 |
| 4     | Media extraction (yt-dlp)           | format/quality/subtitle selection, FFmpeg merging                                     | ✅ done 2026-12-28 |
| 5     | Playlists and batch                 | playlist selection, skip duplicates, playlist progress                                | ✅ done 2026-12-28 |
| 6     | Media library and processing        | ffprobe metadata, thumbnails, categories, search                                      | ✅ done 2026-12-28 |
| 7     | Smart download management           | rules, scheduling, backoff, disk-space and network handling                           | ✅ done 2026-12-28 |
| 8     | Production hardening and release    | security audit, packaging, signing, Windows                                           | next               |

## Phase 1 (done)

See [`implementation-status.md`](implementation-status.md) for the requirement-by-requirement
verification, and ADRs [0005](adr/0005-aria2-process-and-rpc.md) and
[0006](adr/0006-database-is-source-of-truth.md) for the design.

## Phase 2 (done)

See [`implementation-status.md`](implementation-status.md) and
[ADR 0007](adr/0007-ui-capabilities-and-e2e-testing.md).

## Phase 3 (done)

See [`implementation-status.md`](implementation-status.md) and
[ADR 0008](adr/0008-native-messaging-bridge.md).

## Phase 4 (done)

See [`implementation-status.md`](implementation-status.md) and
[ADR 0009](adr/0009-ytdlp-engine-and-multi-engine-manager.md).

## Phase 5 (done)

See [`implementation-status.md`](implementation-status.md) and
[ADR 0010](adr/0010-playlists-and-naming-templates.md). The original scope, kept for reference:

### Phase 5 scope: playlists and batch downloading

- Persist `playlists` and `playlist_items` (migration 0005), and link items to downloads.
- Playlist screen: entries with thumbnails, titles and durations; select individual entries, select all or none; download selected or the whole playlist.
- Skip already-downloaded items (by entry id or URL plus file presence) and duplicates.
- A default quality profile (best, ≤1080p, ≤720p, audio-only MP3, …) applied to every entry.
- Naming templates, from a validated set of yt-dlp fields and checked against path traversal.
- Playlist-level progress (completed / failed / remaining). A failed item never fails the playlist.
- Extension: send playlist pages; the app opens them in the playlist view.

## Phase 6 (done)

See [`implementation-status.md`](implementation-status.md) and
[ADR 0011](adr/0011-media-library-processing.md). The original scope, kept for reference:

### Phase 6 scope: media library and processing

- Probe finished files with ffprobe (duration, dimensions, codecs, bitrate) into `media_metadata`.
- Local thumbnails (from the site or generated with FFmpeg), stored in the app data folder.
- Content hashing (`media_metadata.content_hash`) for true duplicate detection.
- A Library screen: grid and list views, categories (video, audio, other), search, sort and filters.
- Open, reveal, and remove from library (optionally delete the file), with missing-file detection.

## Phase 7 (done)

See [`implementation-status.md`](implementation-status.md) and
[ADR 0012](adr/0012-smart-download-management.md). The original scope, kept for reference:

### Phase 7 scope: smart download management

- A rule engine: match on domain, file type or MIME, size and time window, then set the folder, set the bandwidth or skip if the file exists. Rules can be switched on and off and ordered, and are tested against a table of cases.
- Scheduling: start and pause windows, and a quiet-hours speed limit.
- Retries with exponential backoff and jitter.
- A low-disk-space check before each start and periodically while downloading.
- Network change detection: pause when offline, resume when back online.
- Crash-recovery hardening.

## Phase 8 scope (next): production hardening and release

- Audits:
  - process management (aria2, yt-dlp, ffmpeg spawning, timeouts, cleanup);
  - the native messaging host and bridge;
  - validation of every incoming URL and path, including canonicalising destinations against allowed roots;
  - command injection;
  - RPC authentication.
- Handle process crashes and incomplete files.
- Structured logs with rotation, plus a diagnostics export (versions and logs, no secrets).
- Resource cleanup.
- Tests: concurrent downloads, large files, interrupted downloads, restarts, and extension disconnect/reconnect.
- Verify Apple Silicon. Windows: named pipe, registry paths and a build.
- Packaging: bundled sidecars per target, licensing review, macOS signing and notarisation.
- `docs/dependencies.md` with per-platform install instructions for aria2, yt-dlp and FFmpeg.
