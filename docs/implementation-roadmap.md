# Implementation roadmap

Phases are built strictly one at a time. Each phase ends with tests, typecheck, lint and build all
passing, docs updated, and [`implementation-status.md`](implementation-status.md) recording the
verification.

| Phase | Name                                | Deliverable                                                                           | Status             |
| ----- | ----------------------------------- | ------------------------------------------------------------------------------------- | ------------------ |
| 0     | Repository setup and architecture   | running desktop shell, toolchain, docs                                                | ✅ done 2026-12-28 |
| 1     | Core download engine (aria2)        | direct HTTP/HTTPS downloads with pause/resume/cancel, live progress, restart recovery | next               |
| 2     | Desktop application UI              | full Downloads/Settings experience on the Phase 1 engine                              |                    |
| 3     | Chrome extension + Native Messaging | extension sends downloads to the app and tracks progress                              |                    |
| 4     | Media extraction (yt-dlp)           | format/quality/subtitle selection, FFmpeg merging                                     |                    |
| 5     | Playlists and batch                 | playlist selection, skip duplicates, playlist progress                                |                    |
| 6     | Media library and processing        | ffprobe metadata, thumbnails, categories, search                                      |                    |
| 7     | Smart download management           | rules, scheduling, backoff, disk-space and network handling                           |                    |
| 8     | Production hardening and release    | security audit, packaging, signing, Windows                                           |                    |

## Phase 1 scope

- `DownloadEngine` trait in `rdownloader-core`, and a `DownloadManager` owning UUIDs, the state
  machine, persistence and queueing.
- New crate `rdownloader-engine-aria2`:
  - process lifecycle: locate the binary, write a 0600 config with a random RPC secret, use a random
    loopback port, health-check, supervise and restart, shut down cleanly
  - async JSON-RPC client over WebSocket with notifications
- aria2 options: concurrency, split/connections, bandwidth limits, retries, checksum.
- Migrations: `downloads`, `download_engine_refs`, `download_sources`, `download_history`.
- Recovery: unfinished downloads **resume automatically** after restart (user decision 2026-12-28), and
  user-paused downloads stay paused. Recovery re-adds with the same GID and `continue=true`.
- Signal handling (SIGTERM/SIGINT) so aria2 is never orphaned.
- Progress: WebSocket notifications for state changes, plus a ~1 s `tellActive` poll only while
  downloads are active.
- Tests:
  - unit tests against a mock WebSocket RPC server
  - integration tests with real aria2c against a local HTTP server with Range support
- A minimal Downloads UI to exercise the engine. Phase 2 polishes it.

The detailed per-phase plan, with design rationale, lives in the author's planning archive
(`learning/projects/rdownloader/build-plan.md`).
