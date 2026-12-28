# Implementation status

**Current phase:** Phase 1 complete. Phase 2 (desktop UI) is next.
**Last successful verification:** 2026-12-28 on macOS (Apple Silicon), Rust 1.101.0, Node 22.16.0,
pnpm 10.34.10, aria2 1.37.0.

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

Phases 2–8: see [`implementation-roadmap.md`](implementation-roadmap.md).

## Known issues and limitations

1. **Credentials headers don't survive a restart.** `Authorization`, `Cookie` and similar headers are kept in memory only, by design. After a restart, such downloads come back paused with a note.
2. **Progress is polled once a second while downloads are in flight**, because aria2 never pushes progress. Polling stops completely when nothing is queued or downloading. Progress is written to SQLite about every 5 s and on every state change, so up to ~5 s of byte counts can be lost if the app crashes. aria2's control file still holds the true resume point.
3. **No "remove from list"** for completed, failed or cancelled downloads yet. Failed downloads can be retried but not cancelled (the transition table has no `failed → cancelled`). This is a Phase 2 queue-management item.
4. **No destination picker, header editor, global pause/resume, priority, open file or reveal in Finder yet.** These are Phase 2 UI items. The backend already accepts destination, headers, checksum, connections and speed limit per request.
5. **aria2 must be installed** (`brew install aria2`). If it is missing, the UI shows an "engine unavailable" banner and downloads stay queued. Bundling aria2 is Phase 8, after the GPL review.
6. **Windows is untested.** Shutdown there uses `aria2.forceShutdown` (about 4 s, ADR 0005), and the 0600 permission on the config file is Unix-only.
7. **No CI pipeline yet.** `pnpm check` is the local equivalent, and the real-aria2 tests need aria2c on the runner.
8. **TypeScript is pinned to 6.0.x** until typescript-eslint supports TS 7.
