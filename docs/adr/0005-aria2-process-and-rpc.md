# ADR 0005: aria2 process, RPC security and shutdown

**Status:** accepted · 2026-12-28

## Context

RDownloader runs aria2 as a child process and controls it over JSON-RPC. That creates three risks:

- **Exposing a download API to other local processes or web pages.** aria2's RPC can write files anywhere the user can.
- **Leaking the RPC secret.**
- **Leaving aria2 running, or corrupting resumable state, when the app exits or crashes.**

## Decision

1. **Loopback only, authenticated.** The config sets `rpc-listen-all=false`, a random free port, a 256-bit random `rpc-secret`, and `rpc-allow-origin-all=false`. Verified on the running app: it listens on `127.0.0.1` and `[::1]` only.
2. **The secret never appears on argv.** It is written to `<app data>/run/aria2-<pid>-<rand>.conf`, created `0600` with `create_new`, and passed as `--conf-path`. The file is **deleted as soon as aria2 answers `getVersion`**, because aria2 reads it only at startup. Stale files from a crash are deleted when the engine starts.
3. **aria2 never outlives the app.** `stop-with-process=<app pid>` makes aria2 exit on its own even if the app is SIGKILLed. Verified: it exits about 2 s after `kill -9` of the app. `kill_on_drop(true)` adds a second safeguard.
4. **Fast, resumable shutdown.** `aria2.shutdown` and `aria2.forceShutdown` take about 4 s to exit with aria2 1.37 and **keep transferring meanwhile**, which can finish a download and delete its control file (measured). The shutdown sequence is: `forcePauseAll` → wait until `tellActive` is empty (≤2 s) → **SIGTERM**, which exits in about 50 ms with control files intact → kill only after 5 s. Windows falls back to `forceShutdown`.
5. **Supervision.** If aria2 exits unexpectedly, the engine restarts it with exponential backoff (2–32 s). After 8 consecutive failures it reports `Unavailable`. A run longer than 60 s resets the counter. Every successful start emits `EngineEvent::Ready`.
6. **Binary lookup.** Search order: configured path → `RDOWNLOADER_ARIA2C` → `PATH` → `/opt/homebrew/bin`, `/usr/local/bin`, `/usr/bin`. Apps launched from Finder get a minimal `PATH`, which is why the Homebrew folders are listed explicitly.
7. **Transport.** One WebSocket (`ws://127.0.0.1:<port>/jsonrpc`) carries requests and push notifications. Requests are correlated by id with a 15 s timeout, and pending calls fail fast when the socket closes.

## Consequences

- Only processes that can read a `0600` file in the user's own data folder can learn the secret, and only for the second or so before it is deleted.
- Unix needs the `nix` crate (signal API only) because the workspace forbids `unsafe`.
- Progress is still polled. aria2 pushes lifecycle events but never progress. The app polls `tellActive` once a second, and only while something is queued or downloading.
