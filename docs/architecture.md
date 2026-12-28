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

## What exists after Phase 0

```text
apps/desktop/src (React)
   └─ lib/ipc/commands.ts ── invoke("app_info") ──► src-tauri/src/commands.rs
                                                        │
                                                        ▼
                                          rdownloader-core
                                            ├─ db.rs        SQLite pool, WAL, FKs, migrations
                                            ├─ settings.rs  typed JSON key/value repository
                                            ├─ task.rs      TaskStatus + transition table
                                            ├─ ipc.rs       AppInfo, IpcError (→ TS via ts-rs)
                                            └─ error.rs     CoreError
```

- **Startup** (`src-tauri/src/lib.rs`): initialise `tracing` → resolve the app data dir through Tauri
  (never a hardcoded path) → open SQLite and run embedded migrations → register `AppState`.
- **Shutdown**: `RunEvent::Exit` calls `AppState::shutdown`, which closes the pool. Phase 1 extends
  this to stop aria2. Known gap: SIGTERM/SIGINT end the process without `RunEvent::Exit`. Phase 1 must
  add signal handling before it owns a child process.
- **UI**: a five-section shell (Downloads, Media Capture, Library, History, Settings). Navigation state
  lives in a Zustand store, and backend calls go through `lib/ipc/commands.ts`, never `invoke` directly.
  Screens without functionality yet show honest empty states. There is no mock data in production code.

## Crate and package boundaries

```text
src-tauri ──► rdownloader-core ◄── rdownloader-engine-aria2   [Phase 1]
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

## Security posture (Phase 0)

- Tauri capabilities grant the main window only `core:app`, `core:event` and `core:window` defaults.
- A strict CSP (`default-src 'self'`, IPC origins only for `connect-src`).
- `unsafe_code = "forbid"` across the workspace.
- No network listeners. Later phases keep it that way: aria2 RPC binds to loopback with a secret,
  and the extension bridge uses a local socket, not HTTP.

## Key decisions

Recorded as ADRs in [`adr/`](adr/):

1. [Monorepo layout](adr/0001-monorepo-layout.md)
2. [Domain core crate without Tauri](adr/0002-core-crate-without-tauri.md)
3. [ts-rs for Rust → TS types](adr/0003-ts-rs-for-shared-types.md)
4. [SQLx compile-time queries in offline mode](adr/0004-sqlx-offline-mode.md)
