# Implementation roadmap

Phases are built strictly one at a time. Each phase ends with tests, typecheck, lint and build all
passing, docs updated, and [`implementation-status.md`](implementation-status.md) recording the
verification.

| Phase | Name                                | Deliverable                                                                           | Status             |
| ----- | ----------------------------------- | ------------------------------------------------------------------------------------- | ------------------ |
| 0     | Repository setup and architecture   | running desktop shell, toolchain, docs                                                | ✅ done 2026-12-28 |
| 1     | Core download engine (aria2)        | direct HTTP/HTTPS downloads with pause/resume/cancel, live progress, restart recovery | ✅ done 2026-12-28 |
| 2     | Desktop application UI              | full Downloads/Settings experience on the Phase 1 engine                              | ✅ done 2026-12-28 |
| 3     | Chrome extension + Native Messaging | extension sends downloads to the app and tracks progress                              | next               |
| 4     | Media extraction (yt-dlp)           | format/quality/subtitle selection, FFmpeg merging                                     |                    |
| 5     | Playlists and batch                 | playlist selection, skip duplicates, playlist progress                                |                    |
| 6     | Media library and processing        | ffprobe metadata, thumbnails, categories, search                                      |                    |
| 7     | Smart download management           | rules, scheduling, backoff, disk-space and network handling                           |                    |
| 8     | Production hardening and release    | security audit, packaging, signing, Windows                                           |                    |

## Phase 1 (done)

See [`implementation-status.md`](implementation-status.md) for the requirement-by-requirement
verification, and ADRs [0005](adr/0005-aria2-process-and-rpc.md) and
[0006](adr/0006-database-is-source-of-truth.md) for the design.

## Phase 2 (done)

See [`implementation-status.md`](implementation-status.md) and
[ADR 0007](adr/0007-ui-capabilities-and-e2e-testing.md).

## Phase 3 scope (next): Chrome extension + Native Messaging

- `crates/rdownloader-protocol`: serde message types, mirrored by Zod schemas in `packages/shared`, with shared JSON fixtures tested on both sides.
- `crates/rdownloader-host`: the native messaging host binary.
  - stdio framing and size caps
  - a closed command set
  - forwards to the app over a Unix socket / named pipe with a 0600 token file
  - a clean "app not running" error
- App side: a local socket listener that checks the token and maps commands onto `DownloadManager` (`origin: extension`).
- `apps/extension` (MV3):
  - service worker owning `connectNative`
  - content script that sends hints only
  - `webRequest` media detection (optional `<all_urls>` permission)
  - context menu, badge count, popup with select and download
  - active downloads with live progress, and completion notifications
- Host manifest registration script (macOS first) and a fixed dev extension ID.
- Tests:
  - framing and validation edge cases (Rust)
  - Zod schemas
  - Playwright with the unpacked extension in Chromium
