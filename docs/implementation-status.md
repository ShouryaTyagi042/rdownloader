# Implementation status

**Current phase:** Phase 7 complete. Phase 8 (production hardening and release) is next.
**Last successful verification:** 2026-12-28 on macOS (Apple Silicon), Rust 1.101.0, Node 22.16.0,
pnpm 10.34.10, aria2 1.37.0, FFmpeg/ffprobe 7.1.1, Playwright 1.66 (WebKit).

## Phase 7: Smart download management ✅

### Completed

| Requirement                      | Where                                                                                                  | Verified by                                       |
| -------------------------------- | ------------------------------------------------------------------------------------------------------ | ------------------------------------------------- |
| Smart filename generation        | `automation::filename`: decoded, sanitised names from links; server name when generic; never overwrite | unit tests; manager tests                         |
| Automatic file categorization    | category of each new download (extension / media kind + hints) drives rules                            | rule tests; manager rule test                     |
| Duplicate prevention             | `DUPLICATE` for links in progress or already downloaded; "Download anyway"; skip-if-exists rule        | manager tests; IPC test; Vitest; Playwright       |
| Download scheduling              | `scheduledAt` → held until due ("Start later")                                                         | manager test; Vitest                              |
| Retry with exponential backoff   | transient errors only; base × 2^(n−1), capped, ±20% jitter; persisted plan; manual retry resets        | backoff/policy tests; manager test; Vitest (row)  |
| Automatic queue prioritization   | single downloads before queued playlist items; rule priority high/low                                  | manager tests                                     |
| Low disk space warnings          | hold below threshold (default 1 GiB), release at +10%; warning banner                                  | manager test; Vitest (banner)                     |
| Network interruption handling    | offline → hold active downloads; back online → resume only automation's holds                          | manager test; Vitest (banner)                     |
| Automatic recovery after crashes | `session.lock` marker + existing recovery; notice with resumed count; panic logging                    | marker test; manager test; **real app (kill -9)** |
| Configurable download rules      | sites, file types, categories → folder, skip existing, speed limit, priority; presets; reorder         | rule tests; manager test; IPC; Vitest; Playwright |
| Bandwidth during specified hours | bandwidth schedules (days, overnight windows), tightest wins, combined with the user limit             | schedule tests; manager test; Vitest; Playwright  |
| Rules toggle independently       | per-rule and per-schedule switches                                                                     | rule tests; manager test; Vitest; Playwright      |

### Verification (2026-12-28)

| Check                                                                      | Result                                                                                                                                                                                                                                                    |
| -------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Format, typecheck, lint (ESLint 0 warnings, clippy pedantic `-D warnings`) | ✅                                                                                                                                                                                                                                                        |
| Rust tests                                                                 | ✅ 308: core 200 (32 new automation tests), media 3 + **real ffmpeg 3**, yt-dlp 14 + **real 9**, aria2 21 + **real 11 + end-to-end 4**, bridge 12, host 7, protocol 12, IPC 12                                                                            |
| TS tests                                                                   | ✅ 237 (desktop 139, extension 49, shared 49)                                                                                                                                                                                                             |
| Playwright                                                                 | ✅ desktop 13 (WebKit, including rules, duplicate prompt, schedules and automation settings); extension 6 (Chromium, real host)                                                                                                                           |
| Real app                                                                   | ✅ debug bundle on the existing database: migration 0007 applied; the automation loop ran without errors. **Crash test:** force-killed (SIGKILL) and relaunched; the app reported the unclean shutdown and ran recovery. A clean quit removed the marker. |

### Phase 7 known limitations

1. **Offline detection is local** (network interfaces only, nothing sent to a test server). A Wi-Fi network without internet shows up as transient errors, which automatic retries handle.
2. **Rules apply when a download is added.** Editing a rule doesn't move existing downloads. Size-based conditions were left out because sizes are rarely known in advance.
3. **Bandwidth schedules cap the global speed.** A media (yt-dlp) download picks up a new limit when it next starts (yt-dlp has no live global limit; see Phase 4).
4. **The extension shows duplicate errors as messages.** "Download anyway" is in the app only.
5. **Notices in the real window weren't checked visually** (no Accessibility permission for automated navigation). The behaviour is covered by Vitest and Playwright.

## Phase 6: Media library and processing ✅

### Completed

| Requirement                                                            | Where                                                                                    | Verified by                                     |
| ---------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- | ----------------------------------------------- |
| Categories: videos, audio, podcasts, courses, images, documents, other | `library::categorize` (extension → streams → title/playlist/site hints), user override   | rule tests; service tests; Vitest; Playwright   |
| 1. Metadata with FFprobe                                               | `rdownloader-media` (`ffprobe -show_format -show_streams`)                               | parser tests; **real ffprobe tests**            |
| 2. Thumbnails with FFmpeg                                              | frame at 10% of a video, cover art for audio, scaled image; served by `thumb://<id>.jpg` | **real ffmpeg tests**; service tests; URL tests |
| 3. Duration and resolution                                             | `duration_ms`, `width`, `height` on `library_items`                                      | real ffprobe test; Vitest (facts line)          |
| 4. Media format                                                        | container, codecs, bitrate                                                               | real ffprobe test; model tests                  |
| 5. Organize files by category                                          | type filters with counts; optional move into category folders                            | service test (move); Vitest; Playwright         |
| 6. User-defined folders                                                | Settings → Library: a folder per category (`library.settings`)                           | validation tests; IPC test; Vitest; Playwright  |
| 7. Search by title and filename                                        | FTS5 `library_fts`, prefix terms, injection-safe                                         | query-builder test; service test; Playwright    |
| 8. Filter by media type                                                | `LibraryQuery.category`                                                                  | service test; Vitest; Playwright                |
| 9. Detect duplicates                                                   | partial BLAKE3 → full BLAKE3 for candidates only, on the blocking pool                   | hash tests; duplicate service test; Playwright  |
| 10. Open media / 11. Reveal in Finder                                  | reuses `open_download` / `reveal_download` by id                                         | Vitest                                          |
| 12. Recently downloaded                                                | `LibraryPage.recent` strip                                                               | Vitest; Playwright                              |
| Async processing that never blocks the UI                              | `LibraryService`: 2 workers, event-driven, backfill on start                             | service tests; real app (backfill logged)       |

### Verification (2026-12-28)

| Check                                                                      | Result                                                                                                                                                                                                                                                |
| -------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Format, typecheck, lint (ESLint 0 warnings, clippy pedantic `-D warnings`) | ✅                                                                                                                                                                                                                                                    |
| Rust tests                                                                 | ✅ 275: core 168 (27 new library tests), media unit 3, **real ffprobe/ffmpeg 3**, yt-dlp unit 14, **real yt-dlp 9**, aria2 unit 21, **real aria2 11 + end-to-end 4**, bridge 12, host 7, protocol 12, IPC 11 (library commands, `thumb:` path checks) |
| TS tests                                                                   | ✅ 226 (desktop 128, extension 49, shared 49)                                                                                                                                                                                                         |
| Playwright                                                                 | ✅ desktop 11 (WebKit, including library browsing and library settings); extension 6 (Chromium, real host)                                                                                                                                            |
| Real app                                                                   | ✅ debug bundle: migration 0006 applied to the existing database; the earlier download was backfilled and processed in the background (`Other`, ffprobe rejected the `.dat` file as expected); clean shutdown. ⚠️ See limitation 1.                   |

### Phase 6 known limitations

1. **The Library screen and `thumb:` thumbnails weren't checked in the real window.** macOS blocked automated navigation (no Accessibility permission), and adding a real media download would have written into the real Downloads folder. The UI is covered by Vitest and Playwright and the protocol's path checks by unit tests. Please open the Library once after downloading a video.
2. **Only downloads are indexed.** Files copied into folders by hand don't appear.
3. **Organising applies to downloads that finish after it's turned on.** Existing files aren't moved.
4. **Missing files are detected when the library is viewed.** Rescan re-processes failed and missing items.
5. **Categories are heuristics.** Podcasts and courses are inferred from titles, playlists and sites, and can be corrected per item.
6. **Results are capped at 500 per view.** Search and filters narrow it down.

### Also fixed in this phase

- **Concurrent writers:** all write transactions now use `BEGIN IMMEDIATE`. Deferred read-then-write transactions failed immediately with `SQLITE_BUSY` once the library became a second writer, which the new tests caught. See ADR 0011.

## Phase 5: Playlists and batch downloading ✅

### Completed

| Requirement                                                       | Where                                                                                                 | Verified by                                    |
| ----------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- | ---------------------------------------------- |
| Detect playlists; show entries with thumbnails, titles, durations | `import_playlist` → `PlaylistView`; `PlaylistPanel`                                                   | core tests; real yt-dlp test; Vitest; real app |
| Select individual entries, select all, select none                | per-entry checkboxes, Select all / Select none                                                        | Vitest; Playwright                             |
| Skip already-downloaded items and duplicates                      | `skip_reason`: in progress, completed with the file present, or the same URL downloaded elsewhere     | core tests; real yt-dlp rerun test; Playwright |
| Download selected or the entire playlist                          | `download_playlist` (`entryIds` or all)                                                               | core tests; Vitest; Playwright                 |
| Default quality and naming templates                              | `QualityProfile`, `{index} {title} {id} {playlist}` templates, presets and preview; Settings defaults | template tests (Rust + TS); Vitest             |
| Playlist-level progress                                           | derived from the linked downloads (`playlistProgress`), plus per-entry status badges                  | model tests; Vitest; Playwright                |
| Clear batch-selection UI                                          | Media Capture batch view and recent playlists                                                         | Vitest; Playwright; real app screenshot        |
| Persist playlist info and per-item status                         | migration 0005 (`playlists`, `playlist_items`)                                                        | repository/manager tests; IPC test             |
| Partial failures don't fail the playlist                          | per-entry `queued` / `skipped` / `failed` result                                                      | core test (unwritable folder); Vitest          |

### Verification (2026-12-28)

| Check                                                                      | Result                                                                                                                                                                                                                 |
| -------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Format, typecheck, lint (ESLint 0 warnings, clippy pedantic `-D warnings`) | ✅                                                                                                                                                                                                                     |
| Rust tests                                                                 | ✅ 242: core 142 (8 new playlist tests), yt-dlp unit 15, **real yt-dlp + FFmpeg 9** (including import → batch → skip on rerun), aria2 unit 21, **real aria2 11 + end-to-end 4**, bridge 12, host 7, protocol 12, IPC 9 |
| TS tests                                                                   | ✅ 216 (desktop 118, extension 49, shared 49)                                                                                                                                                                          |
| Playwright                                                                 | ✅ desktop 9 (WebKit, including the playlist batch flow); extension 6 (Chromium, real host)                                                                                                                            |
| Real app                                                                   | ✅ debug bundle: migration 0005 applied; a local three-video page sent through the real native host (`captureMedia`) opened in the playlist view (window screenshot checked). The Phase 4 window check is also closed. |

### Phase 5 known limitations

1. **The real-app check stopped before clicking Download**, so no files were written into the real Downloads folder. The download path is covered by the real yt-dlp batch test.
2. **Subtitles for batches** are part of the defaults and the API, but have no UI yet.
3. **Playlist skipping is by URL** (and by linked download). Identical files are flagged in the Library since Phase 6.
4. **Thumbnails and durations depend on the extractor's flat-playlist data.** Some sites omit them, and the UI then shows a blank tile.
5. **There's no "delete playlist" action yet.** Playlists stay in the recent list, and removing their downloads unlinks them.

## Phase 4: Media extraction engine ✅

### Completed

| Requirement                                               | Where                                                                           | Verified by                                               |
| --------------------------------------------------------- | ------------------------------------------------------------------------------- | --------------------------------------------------------- |
| URL extraction; site metadata, title, thumbnail, duration | `extract.rs` (`yt-dlp -J`), `MediaExtractionResult`                             | fixture tests; real yt-dlp test                           |
| Available formats, resolution, codec info                 | `MediaFormat` (kind, size, codecs, fps); quality options in `capture-model.ts`  | fixture + model tests                                     |
| Audio-only options                                        | `AudioFormat` (original, mp3, m4a, opus, flac, wav)                             | real MP3 conversion test (processing stage)               |
| Playlist detection and metadata                           | flat playlist → `PlaylistInfo`                                                  | fixture test; Vitest (open an entry)                      |
| Subtitle discovery and language selection                 | uploaded vs auto-generated; `--write-subs --sub-langs`                          | fixture + args tests; Vitest                              |
| Extraction error handling                                 | 11 categories with explanations; DRM and live refused                           | classifier tests; Vitest; Playwright                      |
| Choose quality and format before downloading              | Media Capture screen                                                            | Vitest; Playwright (WebKit)                               |
| FFmpeg merging of separate audio and video                | `--ffmpeg-location`, `--merge-output-format mp4/mkv`, `137+140`-style selectors | args tests; real tests                                    |
| No DRM or access-control bypass                           | DRM formats dropped, DRM-only → error, no cookies, `--ignore-config`            | tests; ADR 0009                                           |
| Extension hand-off                                        | `captureMedia` protocol command → app hook                                      | bridge tests; extension Playwright (real host + headless) |

### Verification (2026-12-28)

| Check                                                                      | Result                                                                                                                                                                                                                                                 |
| -------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Format, typecheck, lint (ESLint 0 warnings, clippy pedantic `-D warnings`) | ✅                                                                                                                                                                                                                                                     |
| Rust tests                                                                 | ✅ 214: core 117, yt-dlp unit 14, **real yt-dlp + FFmpeg 8**, aria2 unit 21, **real aria2 11 + end-to-end 4**, bridge 12, host 7, protocol 12, IPC 8                                                                                                   |
| TS tests                                                                   | ✅ 206 (desktop 108, extension 49, shared 49)                                                                                                                                                                                                          |
| Playwright                                                                 | ✅ desktop 8 (WebKit, including the capture flow); extension 6 (Chromium, real host, headless backend with aria2 and yt-dlp, including captureMedia)                                                                                                   |
| Real app                                                                   | ✅ backend healthy; the real host's `captureMedia` returned `{opened: true}`. ⚠️ No window screenshot: the Mac's screen was **locked**, so macOS didn't paint the window. The production frontend bundle was checked separately in WebKit and renders. |

### Phase 4 known limitations

1. ~~The real window wasn't visually checked this phase~~ **Checked in Phase 5** (window screenshot).
2. **The global speed limit applies per media download** (yt-dlp has no shared limit). aria2 downloads share it.
3. **Live streams and sign-in-only media are refused** by design; DRM is never bypassed.
4. ~~Playlists can be browsed but not downloaded as a batch~~ **Resolved in Phase 5.**
5. **Remote thumbnails**: the app's content security policy now allows `https:`/`http:` for images only. Viewing a preview makes a request to the site's image server.
6. **The tests use direct media files (yt-dlp's generic extractor)**, so they stay offline and reproducible. Site-specific extractors (YouTube etc.) aren't exercised by automated tests; their output shapes are covered by recorded JSON fixtures.

## Phase 3: Chrome extension and Native Messaging ✅

### Completed

| Requirement                                                                             | Where                                                                                      | Verified by                                                  |
| --------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ | ------------------------------------------------------------ |
| Detect direct downloadable resources (mp4, webm, mp3, m4a, wav, flac, zip, pdf, images) | `apps/extension/src/lib/detect.ts`, on-demand content script                               | Vitest; Playwright (page scan)                               |
| Detect media network requests                                                           | `webRequest.onHeadersReceived` (optional `<all_urls>`); streams flagged "needs extraction" | Vitest (`fromResponse`)                                      |
| Right-click "Download with RDownloader"                                                 | `contextMenus` in the service worker                                                       | manual (Playwright can't open native menus)                  |
| Badge with detected media count                                                         | `chrome.action.setBadgeText` per tab                                                       | Playwright (badge "2")                                       |
| Popup: detected media, select, download selected                                        | `popup/Popup.tsx`                                                                          | Vitest; Playwright                                           |
| Active downloads with live progress                                                     | task and progress events → popup                                                           | Vitest; Playwright (Completed)                               |
| Completion notifications                                                                | `chrome.notifications` for extension-started downloads                                     | code path; manual                                            |
| Native host validates schemas, closed command set, size limits                          | `rdownloader-protocol`, `rdownloader-host`                                                 | shared fixtures (Rust + Zod), host tests                     |
| No unauthenticated public endpoint                                                      | peer user ID + 256-bit token, 0700/0600 files (ADR 0008)                                   | bridge tests; manual check on the real app                   |
| Disconnected app handling and reconnect                                                 | `APP_NOT_RUNNING`; host retries every 2 s and sends `connection` events                    | host tests; Playwright offline → connected → offline         |
| Content scripts → service worker only; pages can't issue commands                       | sender checks by URL, no `externally_connectable`                                          | Vitest; Playwright ("web pages can't talk to the extension") |

### Verification (2026-12-28)

| Check                                                                      | Result                                                                                                                                                                             |
| -------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Format, typecheck, lint (ESLint 0 warnings, clippy pedantic `-D warnings`) | ✅                                                                                                                                                                                 |
| Rust tests                                                                 | ✅ 168: core 95, protocol 12, bridge 10, host 7 (incl. the full chain to real aria2), IPC 7, aria2 unit 21, real-aria2 11, manager end-to-end 4                                    |
| TS tests                                                                   | ✅ 185 (desktop 94, extension 47, shared 44)                                                                                                                                       |
| Playwright                                                                 | ✅ desktop 6 (WebKit); extension 5 (real extension in Chromium + real host + headless backend + real aria2)                                                                        |
| Real app                                                                   | ✅ bridge folder `drwx------`, socket and token `rw-------`; the real host binary got `ping` (app 0.1.0, aria2 running) and `listDownloads`; quitting removes the socket and token |

### Phase 3 known limitations

1. **The context menu and notifications aren't covered by automated tests.** Playwright can't open native menus or observe OS notifications. Both use the same `sendDownload` path the tests cover.
2. **Network detection needs the optional "all sites" permission.** Without it, detection is page scanning on the tab where the popup opens, plus the context menu.
3. **macOS and Linux only for the bridge and host.** Windows needs a named pipe and registry registration (Phase 8).
4. **Development registration.** The host is registered from `target/debug` by a script. Bundling it in the `.app` and registering at install time is Phase 8.
5. **Streams (HLS/DASH) are detected but can't be sent yet.** Phase 4 adds yt-dlp extraction.
6. **Sign-in cookies are never forwarded**, by design. Pages that need cookies won't download through the extension until a deliberate, opt-in design exists.

## Phase 2: Desktop application UI ✅

### Completed

| Requirement                                                                                                                | Where                                                                                       | Verified by                                                                       |
| -------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| Sections for active, queued, completed and failed downloads                                                                | `features/downloads/model.ts` (`sections`, `GROUP_ORDER`)                                   | model tests, Playwright                                                           |
| Progress, file size, speed, time remaining, connections                                                                    | `DownloadRow.tsx`                                                                           | Vitest, Playwright                                                                |
| Pause/resume, cancel, retry                                                                                                | row actions → existing commands                                                             | Vitest, Playwright                                                                |
| Open file, reveal in Finder (by id; no page permission)                                                                    | `open_download` / `reveal_download`, `DownloadManager::completed_file`                      | manager tests, IPC test, Vitest, Playwright                                       |
| Search and filtering                                                                                                       | tabs with counts, search on name and URL, ⌘F                                                | model tests, Vitest, Playwright                                                   |
| Global pause/resume                                                                                                        | `pause_all` / `resume_all`                                                                  | manager + IPC tests, Vitest, Playwright                                           |
| Concurrent-download indicator, overall speed                                                                               | header summary ("1 of 3 slots in use · 512 KB/s · 2 queued")                                | Vitest, Playwright                                                                |
| Queue management and priority                                                                                              | `move_download`, `priority` column, `aria2.changePosition`, priority-ordered recovery       | manager tests, **real-aria2 `reposition_reorders_the_waiting_queue`**, Playwright |
| Remove from list (keeps history; never deletes finished files)                                                             | `remove_download`, migration 0003 `removed_at`                                              | repository + manager tests, Playwright                                            |
| Add dialog: URL, file name, destination (folder picker), HTTP headers, start now / queue / paused                          | `AddDownloadDialog.tsx`, `add-request.ts`                                                   | unit tests, Vitest, Playwright                                                    |
| Settings: download folder, concurrency, connections per server, bandwidth limit, retries, startup behaviour, engine status | `EngineSettingsForm.tsx`, `EngineSettings.resumeOnStartup`                                  | manager test (startup hold vs. mid-session restart), Vitest, Playwright           |
| Keyboard navigation                                                                                                        | ⌘N add, ⌘F search, ⌘1–5 views, roving focus in sidebar, Esc closes dialog and clears search | Vitest, Playwright                                                                |
| Loading, empty, error and success states                                                                                   | every screen                                                                                | Vitest                                                                            |

### Verification (2026-12-28)

| Check                   | Command                                            | Result                                                                                                                                                                                                      |
| ----------------------- | -------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Format, typecheck, lint | `pnpm format:check && pnpm typecheck && pnpm lint` | ✅ (ESLint 0 warnings, clippy pedantic `-D warnings`)                                                                                                                                                       |
| Rust tests              | `pnpm test:rust`                                   | ✅ 138: core 95, IPC 7, aria2 unit 21, real-aria2 11, manager end-to-end 4                                                                                                                                  |
| TS tests                | `pnpm test:ts`                                     | ✅ 108 (94 desktop + 14 shared)                                                                                                                                                                             |
| UI end-to-end tests     | `pnpm test:e2e`                                    | ✅ 6 Playwright tests in WebKit (test-only fake backend, ADR 0007)                                                                                                                                          |
| Generated types fresh   | `pnpm gen:types:check`                             | ✅                                                                                                                                                                                                          |
| Debug bundle + launch   | `pnpm build:debug`                                 | ✅ the app starts, migration 3 is applied (`removed_at` present), SIGTERM shuts it down cleanly; a 100 MB download made through the Phase 1 build was preserved and shows in Finished with Open/Reveal/More |

### Phase 2 known limitations

1. **Removing never deletes the downloaded file.** Moving it to the Trash needs a trash API; deferred.
2. **Playwright drives the real UI against a fake backend** because tauri-driver doesn't support macOS. Engine behaviour is proven by the Rust tests against real aria2. Clicking through the real `.app` window is still manual.
3. **"Start now" jumps the queue but doesn't preempt** a running download. It starts when a slot frees.
4. **No launch-at-login option.** It would need the autostart plugin; out of scope until asked for. "Startup behaviour" currently means resuming or holding unfinished downloads.
5. **Priority is only meaningful among waiting downloads.** Moving a download that is already transferring is rejected.

## Phase 1: Core download engine ✅

### Completed

| #   | Requirement                                                                                  | Where                                                           | Verified by                                                           |
| --- | -------------------------------------------------------------------------------------------- | --------------------------------------------------------------- | --------------------------------------------------------------------- |
| 1   | aria2 integrated with the backend                                                            | `crates/rdownloader-engine-aria2`                               | integration + e2e tests                                               |
| 2   | Process lifecycle: launch, health check, supervise and restart with backoff                  | `process.rs`, `engine.rs::supervise`                            | `aria2_engine` tests, manual                                          |
| 3   | RPC with a random 256-bit secret, in a 0600 file deleted after start                         | `config.rs`, `process.rs`                                       | `rpc_requires_the_secret_and_the_config_file_is_deleted`, manual `ps` |
| 4   | RPC bound to loopback only                                                                   | `config.rs` (`rpc-listen-all=false`)                            | unit test, manual `lsof` (127.0.0.1 and ::1 only)                     |
| 5   | Async RPC client (WebSocket, id correlation, notifications)                                  | `rpc.rs`                                                        | mock-server unit tests                                                |
| 6   | Download creation                                                                            | `DownloadManager::add`                                          | manager + e2e tests                                                   |
| 7   | Pause, resume, cancel (cancel removes partial and control files inside the destination)      | manager, `files.rs`                                             | manager + aria2 integration tests                                     |
| 8   | Download status                                                                              | `DownloadEngine::status`, `list_downloads`                      | tests                                                                 |
| 9   | Global statistics                                                                            | `getGlobalStat` → `GlobalStats`                                 | integration test                                                      |
| 10  | Configurable concurrent downloads                                                            | `EngineSettings`, `changeGlobalOption`                          | IPC + manager tests                                                   |
| 11  | Bandwidth limits (global and per download)                                                   | `max-overall-download-limit`, `max-download-limit`              | unit tests                                                            |
| 12  | Segmented downloads                                                                          | `split`, `max-connection-per-server`, `min-split-size`          | unit tests                                                            |
| 13  | Retry handling (`max-tries`, `retry-wait`, manual retry)                                     | settings, `DownloadManager::retry`                              | e2e `failed_download_can_be_retried`                                  |
| 14  | Checksum verification                                                                        | `checksum` option + `check-integrity`                           | `verifies_checksums` (pass, and mismatch → `aria2:32`)                |
| 15  | Graceful shutdown                                                                            | pause all → SIGTERM; SIGTERM/Ctrl-C handler in the app          | integration test (<2 s), manual SIGTERM and SIGKILL                   |
| —   | Persistence of every listed field                                                            | migration `0002_downloads`, `DownloadRepository`                | repository tests                                                      |
| —   | Recovery after restart (auto-resume; user-paused stay paused)                                | `manager/recovery.rs`                                           | manager tests, e2e restart tests                                      |
| —   | Engine failures handled gracefully                                                           | `EngineError::Unavailable` keeps downloads queued; banner in UI | manager + IPC tests                                                   |
| —   | Minimal UI: add, list, live progress, speed, ETA, pause/resume/cancel/retry, engine settings | `features/downloads`, `features/settings`                       | Vitest (64 tests)                                                     |

### Verification (2026-12-28)

| Check                 | Command                | Result                                                                                                 |
| --------------------- | ---------------------- | ------------------------------------------------------------------------------------------------------ |
| Format                | `pnpm format:check`    | ✅                                                                                                     |
| Typecheck             | `pnpm typecheck`       | ✅                                                                                                     |
| Lint                  | `pnpm lint`            | ✅ ESLint 0 warnings; clippy pedantic `-D warnings` clean                                              |
| TS tests              | `pnpm test:ts`         | ✅ 78 (64 desktop + 14 shared)                                                                         |
| Rust tests            | `pnpm test:rust`       | ✅ 123: core 83, desktop IPC 5, aria2 unit 21, **real-aria2 integration 10**, **manager end-to-end 4** |
| Generated types fresh | `pnpm gen:types:check` | ✅                                                                                                     |
| Debug bundle          | `pnpm build:debug`     | ✅                                                                                                     |

**Manual checks on the built app:**

- Launched with Finder's minimal `PATH`: Homebrew aria2 was found and the shell loaded downloads from the backend.
- aria2's argv contains only `--conf-path`, with no secret. It listens on 127.0.0.1 and ::1 only. The run folder is empty after start. The database is at schema 2.
- SIGTERM to the app logs "termination signal received" → "aria2 stopped" → "download manager stopped" → "shutdown complete", and both processes exit.
- SIGKILL to the app: aria2 exits on its own about 2 s later (`stop-with-process`), so nothing is orphaned.

**Not manually verified:** adding a download by clicking in the running app. Scripted UI input is blocked by macOS accessibility permissions in this environment. The same path is covered by the IPC tests (real commands through Tauri's mock runtime) and the end-to-end tests (manager + SQLite + real aria2).

## Phase 0: Repository setup ✅ (2026-12-28)

Tauri 2 + React 19 + TS 6 + Vite 8 + Tailwind 4/shadcn shell, Cargo and pnpm workspaces, SQLite/SQLx
offline mode, ts-rs shared types, lint/format/test tooling, ADRs 0001–0004.

## Pending

Phase 8: see [`implementation-roadmap.md`](implementation-roadmap.md).

## Known issues and limitations

1. **Credentials headers don't survive a restart.** `Authorization`, `Cookie` and similar headers are kept in memory only, by design. After a restart, such downloads come back paused with a note.
2. **Progress is polled once a second while downloads are in flight**, because aria2 never pushes progress. Polling stops completely when nothing is queued or downloading. Progress is written to SQLite about every 5 s and on every state change, so up to ~5 s of byte counts can be lost if the app crashes. aria2's control file still holds the true resume point.
3. ~~No "remove from list"~~ **Resolved in Phase 2** (`remove_download`). Failed downloads still can't be _cancelled_, but they can be removed.
4. ~~No destination picker, header editor, global pause/resume, priority, open or reveal~~ **Resolved in Phase 2.**
5. **aria2 must be installed** (`brew install aria2`). If it is missing, the UI shows an "engine unavailable" banner and downloads stay queued. Bundling aria2 is Phase 8, after the GPL review.
6. **Windows is untested.** Shutdown there uses `aria2.forceShutdown` (about 4 s, ADR 0005), and the 0600 permission on the config file is Unix-only.
7. **No CI pipeline yet.** `pnpm check` is the local equivalent, and the real-aria2 tests need aria2c on the runner.
8. **TypeScript is pinned to 6.0.x** until typescript-eslint supports TS 7.
