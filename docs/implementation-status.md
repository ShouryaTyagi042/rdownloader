# Implementation status

**Current phase:** Phase 0 complete. Phase 1 (core download engine) is next.
**Last successful verification:** 2026-12-28 on macOS (Apple Silicon), Rust 1.101.0, Node 22.16.0,
pnpm 10.34.10.

## Phase 0: Repository setup and architecture ✅

### Completed

- [x] Git repo, pnpm workspace (`apps/*`, `packages/*`), Cargo workspace (`apps/desktop/src-tauri`, `crates/*`)
- [x] Tauri 2 app `RDownloader`, identifier `io.github.shouryatyagi042.rdownloader`, minimal capabilities, strict CSP
- [x] React 19 + TypeScript 6 (strict, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`) + Vite 8
- [x] Tailwind CSS 4 + shadcn/ui setup (dark-only tokens; `button`, `separator`)
- [x] App shell: five-section sidebar, roving-focus keyboard navigation, ⌘1–⌘5 shortcuts, honest empty states
- [x] `rdownloader-core`: `CoreError`, `Database` (WAL, FKs, embedded migrations), `SettingsRepository`, `TaskStatus` transition table, IPC types
- [x] Migration `0001_settings`
- [x] SQLx compile-time queries in offline mode (`.sqlx/` committed, `pnpm db:prepare`)
- [x] Typed IPC: `app_info` command → `getAppInfo()` wrapper → Settings → About
- [x] `packages/shared` with ts-rs-generated types plus a freshness check (`pnpm gen:types:check`)
- [x] ESLint (typescript-eslint strict, type-checked) + Prettier, rustfmt + clippy pedantic (`-D warnings`)
- [x] Tests: 22 core + 1 IPC (Rust); 22 desktop + 14 shared (Vitest)
- [x] Docs: architecture, database schema, API contracts, roadmap, ADRs 0001–0004

### Verification (2026-12-28)

| Check        | Command             | Result                                                                                                                  |
| ------------ | ------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| Format       | `pnpm format:check` | ✅                                                                                                                      |
| Typecheck    | `pnpm typecheck`    | ✅                                                                                                                      |
| Lint         | `pnpm lint`         | ✅ 0 warnings (ESLint + clippy `-D warnings`)                                                                           |
| Tests (TS)   | `pnpm test:ts`      | ✅ 36 passed                                                                                                            |
| Tests (Rust) | `pnpm test:rust`    | ✅ 23 passed                                                                                                            |
| Debug bundle | `pnpm build:debug`  | ✅ `RDownloader.app` (41 MiB)                                                                                           |
| Manual       | launched the bundle | ✅ window renders the shell; DB created in app data dir, migration 1 applied, WAL on; quitting logs `shutdown complete` |

The About panel's real backend path is covered by `commands::tests::app_info_round_trips_over_ipc`
(a real IPC request through Tauri's mock runtime) rather than by a manual click: scripted keystrokes
were blocked by macOS accessibility permissions during manual testing.

## Pending

- Phase 1 onwards (see [`implementation-roadmap.md`](implementation-roadmap.md)).
- Playwright E2E is deferred to Phase 2, once there is interactive UI worth driving.

## Known issues and limitations

1. **SIGTERM/SIGINT skip the shutdown hook.** Tauri only emits `RunEvent::Exit` on a normal quit.
   This is harmless now (SQLite WAL recovers on the next open) but must be fixed in Phase 1 before the
   app owns an aria2 child process.
2. **Release bundle is not yet built in CI and is unsigned.** Signing and notarisation are Phase 8.
3. **No CI pipeline yet.** `pnpm check` is the local equivalent. A GitHub Actions workflow would
   need a macOS runner for the Tauri build.
4. **`tauri-specta` not used.** It was still a release candidate (2.0.0-rc.30), so command wrappers
   are hand-written over `ts-rs` types (ADR 0003).
5. **TypeScript pinned to 6.0.x** because typescript-eslint 8.77 supports `<6.1`. TS 7 (native) can
   be adopted once typescript-eslint supports it.
