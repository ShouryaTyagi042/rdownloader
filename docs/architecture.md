# Architecture

RDownloader is a local-first desktop download manager. This document describes the system as it is
built now and marks what later phases add. The full phase plan is in
[`implementation-roadmap.md`](implementation-roadmap.md).

## Target system

```text
 Chrome
 ┌──────────────────────────────────────────────────────────────┐
 │ content script ──(untrusted hints)──► service worker          │
 │ popup UI ───────────────────────────►  (Zod-validated,        │
 │ webRequest observer ────────────────►   allow-listed commands)│
 └───────────────────────────────┬──────────────────────────────┘
                                 │ connectNative (stdio, length-prefixed JSON)
                                 ▼
                 rdownloader-host  (separate small Rust binary, started by Chrome)   [Phase 3]
                                 │ Unix socket / Windows named pipe + token file (0600)
                                 ▼
 ┌────────────────────────── Tauri app (rdownloader-desktop) ──────────────────────┐
 │ React UI ◄── typed commands + events ──► Tauri command layer (thin)             │
 │                                               │                                 │
 │                               rdownloader-core (no Tauri dependency)            │
 │   DownloadManager ── TaskStateMachine ── Repository (SQLx/SQLite)               │
 │        ├── Aria2Engine ──► aria2c child (JSON-RPC + WebSocket, 127.0.0.1)  [P1] │
 │        └── YtDlpEngine ──► yt-dlp child processes                          [P4] │
 │   MediaProcessing (ffmpeg/ffprobe) [P4/P6]   Rules [P7]                          │
 └──────────────────────────────────────────────────────────────────────────────────┘
                                 │
                       Local filesystem + SQLite (per-user app data dir)
```

## What exists after Phase 1

```text
React UI ── lib/ipc/commands.ts ──invoke──► src-tauri/commands.rs ──► DownloadManager
   ▲            lib/ipc/events.ts ◄──emit── forward_events ◄── broadcast ┘   │
   │                                                                          │ async lock
   └─ stores/downloads-store.ts (pure model in features/downloads/model.ts)   ▼
                                     DownloadRepository (SQLite) ◄── TaskStatus table
                                                                          │
                                         Arc<dyn DownloadEngine> = Aria2Engine
                                           ├─ supervise(): launch → Ready → wait/exit → backoff
                                           ├─ RpcClient (WebSocket, token, notifications)
                                           └─ aria2c (127.0.0.1, secret, stop-with-process)
```

- **Startup** (`src-tauri/src/state.rs`):
  1. Resolve the app data and Downloads folders through Tauri.
  2. Open SQLite and migrate.
  3. Read the engine settings.
  4. Start `Aria2Engine` (supervisor) and `DownloadManager` (event loop + progress loop).
  5. On `EngineEvent::Ready`, the manager **resubmits unfinished downloads**, so they resume automatically.
- **A download:**
  1. Validate the request.
  2. Generate the UUID and GID.
  3. Persist (`downloads`, `download_sources`, `download_engine_refs`, `download_history` in one transaction).
  4. `aria2.addUri` with `gid`.
  5. aria2 notifications drive `queued → downloading → completed|failed`.
  6. A once-a-second `tellActive` poll (only while in flight) feeds live progress.
- **Shutdown:**
  - SIGTERM, Ctrl-C or a normal quit all reach `RunEvent::Exit` → stop the manager loops → save progress → aria2 `forcePauseAll` → SIGTERM → close the DB.
  - If the app is killed, aria2 exits on its own (`stop-with-process`).
- **UI:** the Downloads screen shows live progress, speed, ETA, size and state-specific actions, plus an engine-health banner and an add form. Settings has an engine settings form.

## What Phase 2 added

- **Downloads screen:**
  - sections: Downloading / Queued (in queue order) / Failed / Finished
  - filter tabs with counts, and search on name and URL (⌘F)
  - header summary (slots in use, total speed, queued, paused) with Pause all / Resume all
  - row actions plus a More menu: copy link, move to top/bottom, remove
- **Add dialog** (⌘N): URL, file name, folder picker, Start now / Add to queue / Add paused, header editor with a warning about sign-in headers, and checksum, connections and speed limit.
- **Settings:** download folder picker, resume-on-startup toggle, engine status, and the engine limits.
- **Open and reveal** run in Rust by download id; the page has no opener permission (ADR 0007).
- **UI end-to-end tests:** Playwright in WebKit against a test-only fake backend (`apps/desktop/tests/e2e`).

## What Phase 3 added

- `crates/rdownloader-protocol`: request types and validation, framing, bridge paths.
- `crates/rdownloader-bridge`: the socket server started by the app. It has an `examples/headless.rs` backend without a window.
- `crates/rdownloader-host`: the native messaging host binary.
- `apps/extension` (MV3, React + Vite):
  - service worker owning `connectNative`;
  - on-demand content script for page scanning;
  - optional network detection through `webRequest`;
  - context menu, per-tab badge, popup, completion notifications.
- `scripts/register-native-host.sh`: registers the host for Chrome, Chromium and Brave.
- Downloads now record `download_sources.page_url`.

## What Phase 4 added

- `crates/rdownloader-engine-ytdlp`: extraction (`yt-dlp -J`) and download jobs implementing `DownloadEngine` and `MediaExtractor` (ADR 0009).
- The manager runs several engines (aria2 for files, yt-dlp for media) and routes by the engine recorded per download. Event loops and recovery run per engine.
- Media Capture screen:
  - paste a URL or receive one from the extension;
  - preview with thumbnail, title, uploader, duration;
  - choose a video quality (paired with the best audio) or audio-only conversion, plus subtitles;
  - playlists list their entries, each of which can be opened.
- Extension: "Send this page", "Open in app" for streams, and a context-menu entry. All use the `captureMedia` command.

## What Phase 5 added

- `rdownloader-core::playlist`: quality profiles, naming templates (validation and rendering) and batch types. `playlist_repo` holds persistence, and `manager/playlists.rs` holds import and batch queueing (ADR 0010).
- A batch is a set of ordinary media downloads (`origin = playlist`) linked from `playlist_items`. Playlist progress is derived from those downloads.
- Media Capture opens playlists in a batch view with:
  - thumbnails, titles and durations;
  - per-entry checkboxes plus select all and select none;
  - quality, a name template with presets and a preview, a subfolder option and skip-existing;
  - per-entry live status and playlist progress.
- A recent-playlists list sits on the empty Capture screen, and Settings holds the playlist defaults.

## What Phase 6 added

- `crates/rdownloader-media`: ffprobe metadata and ffmpeg thumbnails behind core's `MediaProber` trait.
- `rdownloader_core::library` (ADR 0011):
  - categorisation rules;
  - the repository, with FTS5 search;
  - partial/full BLAKE3 hashing on the blocking pool;
  - moving files into category folders;
  - `LibraryService`, with two background workers following the manager's events.
- `rdownloader_core::tools`: program lookup shared with the yt-dlp engine.
- Desktop:
  - a `thumb:` URI scheme serves thumbnails by download id only;
  - library changes reach the UI as `library://changed`;
  - six library commands.
- Library screen:
  - search;
  - type filters with counts, plus duplicates;
  - recently downloaded;
  - a card grid with thumbnails and facts;
  - open, reveal and recategorise.

  Settings has a category-folder section.

- All write transactions now use `BEGIN IMMEDIATE` (`Database::begin_write`).

## What Phase 7 added

- `rdownloader_core::automation` (ADR 0012):
  - rules and bandwidth schedules, with persistence;
  - automation settings, backoff and the retryable-error policy;
  - smart file names;
  - `SystemProbe` (network interfaces, free space).
- `rdownloader_core::session` detects crashes.
- `manager/automation.rs`:
  - `plan_add` applies duplicate checks, rules, smart names, holds and priority;
  - retries are planned after failures;
  - the automation tick runs every 15 s;
  - status is reported as `automation://status`.
- Downloads are paused _by automation_ with a hold reason and released only by automation.
- UI:
  - Settings → Rules and automation (settings, rules with presets and editor, bandwidth schedules);
  - notices in Downloads (offline, low disk, schedule limit, crash recovery);
  - retry, scheduled and rule notes on rows;
  - "Start later" and "Download anyway" when adding.

## Crate and package boundaries

```text
src-tauri ──► rdownloader-core ◄── rdownloader-engine-aria2   (Phase 1, done)
    └──────────────────────────────► rdownloader-engine-aria2   (wired in at startup)
    │                         ◄── rdownloader-engine-ytdlp   [Phase 4]
    └──────────────► rdownloader-protocol ◄── rdownloader-host [Phase 3]

apps/desktop ──► packages/shared ◄── apps/extension           [Phase 3]
```

- `rdownloader-core` defines the domain and the engine trait (Phase 1). Engine crates implement it, and
  the Tauri crate wires them together (dependency inversion). Cargo forbids cycles, so these
  boundaries are enforced by the compiler.
- `packages/shared` holds TypeScript contracts: `src/generated/` is written by `ts-rs` from Rust types
  during `cargo test`, and `src/domain/` holds hand-written helpers and guards.

## Type safety across the boundary

Rust structs that cross IPC derive `ts_rs::TS` with `#[ts(export)]`. Running `cargo test` regenerates
`packages/shared/src/generated/*.ts` (output dir set in `.cargo/config.toml`). `pnpm gen:types:check`
fails if the committed files are stale. On the TS side, `TASK_STATUSES` is checked against the
generated `TaskStatus` union in both directions at compile time.

## Persistence

SQLite in WAL mode with foreign keys on every connection. Migrations live in
`crates/rdownloader-core/migrations/` and are embedded with `sqlx::migrate!`. Queries use SQLx's
compile-time-checked macros in offline mode: `.sqlx/` is committed, `SQLX_OFFLINE=true` is set in
`.cargo/config.toml`, and `pnpm db:prepare` regenerates it. See
[`database-schema.md`](database-schema.md).

## Security posture

- Tauri capabilities grant the main window only `core:app`, `core:event` and `core:window` defaults.
- A strict CSP (`default-src 'self'`, IPC origins only for `connect-src`).
- `unsafe_code = "forbid"` across the workspace.
- The only listener is aria2's RPC: loopback only, with a 256-bit secret held in a 0600 file that is
  deleted right after start (ADR 0005). The Phase 3 extension bridge will use a local socket, not HTTP.
- Every download request is validated before it reaches SQLite or aria2: http/https only, bare file
  names, existing absolute folders, header names and values (no CR/LF), and checksum format.
  Credentials headers are never persisted.
- Cancel deletes only the engine-reported file and its `.aria2` file, and only when they sit inside the
  download's destination folder.

## Key decisions

Recorded as ADRs in [`adr/`](adr/):

1. [Monorepo layout](adr/0001-monorepo-layout.md)
2. [Domain core crate without Tauri](adr/0002-core-crate-without-tauri.md)
3. [ts-rs for Rust → TS types](adr/0003-ts-rs-for-shared-types.md)
4. [SQLx compile-time queries in offline mode](adr/0004-sqlx-offline-mode.md)
5. [aria2 process, RPC security and shutdown](adr/0005-aria2-process-and-rpc.md)
6. [The database is the source of truth; the app owns engine IDs](adr/0006-database-is-source-of-truth.md)
7. [Open/reveal by id only, and UI end-to-end tests in WebKit](adr/0007-ui-capabilities-and-e2e-testing.md)
8. [Native messaging through a host binary and an authenticated local socket](adr/0008-native-messaging-bridge.md)
9. [yt-dlp as a second engine; the manager routes by download kind](adr/0009-ytdlp-engine-and-multi-engine-manager.md)
10. [Playlists as batches of media downloads; our own naming templates](adr/0010-playlists-and-naming-templates.md)
11. [Media library processed by background workers; thumbnails served by id](adr/0011-media-library-processing.md)
12. [Smart download management: rules at add time, holds, and an automation tick](adr/0012-smart-download-management.md)
