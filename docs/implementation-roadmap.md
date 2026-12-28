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
| 4     | Media extraction (yt-dlp)           | format/quality/subtitle selection, FFmpeg merging                                     | next               |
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

## Phase 3 (done)

See [`implementation-status.md`](implementation-status.md) and
[ADR 0008](adr/0008-native-messaging-bridge.md).

## Phase 4 scope (next): media extraction (yt-dlp)

- New crate `rdownloader-engine-ytdlp`.
  - Extraction with `yt-dlp -J --flat-playlist -- <url>`, with `--` so a URL can never be read as an option.
  - Mapped into `MediaExtractionResult`: title, thumbnail, duration, formats with resolution and codecs, audio-only formats, subtitles and playlist summary.
- yt-dlp download jobs implementing `DownloadEngine`.
  - Progress via `--progress-template` JSON lines, plus `--ffmpeg-location` for merging.
  - Task lifecycle `queued → extracting → downloading → processing → completed`.
- Error taxonomy: unsupported site, login or region restricted, DRM (reported, never bypassed), network, extractor outdated.
- `media_metadata` table.
- Media Capture screen: paste a URL or receive one from the extension, preview, pick format, audio-only or subtitles, then download.
- Extension: streams (`.m3u8`/`.mpd`) and page URLs become sendable for extraction.
