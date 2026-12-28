# Implementation roadmap

Phases are built strictly one at a time. Each phase ends with tests, typecheck, lint and build all
passing, docs updated, and [`implementation-status.md`](implementation-status.md) recording the
verification.

| Phase | Name                                | Deliverable                                                                           | Status             |
| ----- | ----------------------------------- | ------------------------------------------------------------------------------------- | ------------------ |
| 0     | Repository setup and architecture   | running desktop shell, toolchain, docs                                                | ✅ done 2026-12-28 |
| 1     | Core download engine (aria2)        | direct HTTP/HTTPS downloads with pause/resume/cancel, live progress, restart recovery | ✅ done 2026-12-28 |
| 2     | Desktop application UI              | full Downloads/Settings experience on the Phase 1 engine                              | next               |
| 3     | Chrome extension + Native Messaging | extension sends downloads to the app and tracks progress                              |                    |
| 4     | Media extraction (yt-dlp)           | format/quality/subtitle selection, FFmpeg merging                                     |                    |
| 5     | Playlists and batch                 | playlist selection, skip duplicates, playlist progress                                |                    |
| 6     | Media library and processing        | ffprobe metadata, thumbnails, categories, search                                      |                    |
| 7     | Smart download management           | rules, scheduling, backoff, disk-space and network handling                           |                    |
| 8     | Production hardening and release    | security audit, packaging, signing, Windows                                           |                    |

## Phase 1 (done)

See [`implementation-status.md`](implementation-status.md) for the requirement-by-requirement
verification, and ADRs [0005](adr/0005-aria2-process-and-rpc.md) and
[0006](adr/0006-database-is-source-of-truth.md) for the design.

## Phase 2 scope (next)

Builds on the Phase 1 engine. No new engine work is needed for most items.

- Downloads screen:
  - search and filters (active / queued / completed / failed)
  - remove from list, with an option to delete the file
  - open file and reveal in Finder (`tauri-plugin-opener`)
  - global pause/resume
  - queue reordering and priority (`aria2.changePosition` plus the `priority` column)
  - concurrent-download indicator
- Add dialog:
  - destination picker (`tauri-plugin-dialog`)
  - HTTP header editor, with a warning that sign-in headers aren't saved
  - start now or queue
  - optional checksum, connections and speed limit
- Settings:
  - default download folder picker
  - startup behaviour
  - engine status details
- Lifecycle addition: `failed → cancelled` (dismiss a failed download).
- Playwright smoke tests against the built UI.

The detailed per-phase plan, with design rationale, lives in the author's planning archive
(`learning/projects/rdownloader/build-plan.md`).
