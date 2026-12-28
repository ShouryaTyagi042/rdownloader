# RDownloader

A local-first, media-first download manager for macOS (Windows later): a Tauri 2 desktop app with a
Rust core, aria2 for general downloads, yt-dlp + FFmpeg for media, and a Chrome extension that talks
to the app over Native Messaging. No cloud backend.

> **Status:** Phase 7 complete: download rules (folders per file type, category or site, skip
> existing, speed limits), bandwidth schedules, duplicate warnings, scheduled starts, automatic
> retries with backoff, and pauses for lost network or low disk that resume on their own. See
> [`docs/implementation-status.md`](docs/implementation-status.md).

## Prerequisites

| Tool                     | Version used         | Install                                                                               |
| ------------------------ | -------------------- | ------------------------------------------------------------------------------------- |
| Node.js                  | ≥ 22.12 (22.16 used) | [nvm](https://github.com/nvm-sh/nvm)                                                  |
| pnpm                     | 10.x                 | `corepack enable && corepack prepare pnpm@10 --activate`                              |
| Rust                     | stable (1.101 used)  | [rustup](https://rustup.rs)                                                           |
| Xcode Command Line Tools | —                    | `xcode-select --install`                                                              |
| sqlx-cli                 | 0.9                  | `cargo install sqlx-cli --no-default-features --features sqlite,rustls`               |
| aria2                    | 1.37                 | `brew install aria2` (**required**; also needed by the Rust tests)                    |
| yt-dlp                   | recent               | `brew install yt-dlp` (**required** for media; also needed by the Rust tests)         |
| FFmpeg                   | 7.x                  | `brew install ffmpeg` (**required** for media and library metadata; includes ffprobe) |

`pnpm@latest` (12.x) does not start under the corepack bundled with Node 22.16, so pnpm is pinned to 10.

## Commands

```bash
pnpm install            # install JS dependencies
pnpm dev                # run the desktop app with hot reload
pnpm build:debug        # build a debug .app bundle (target/debug/bundle/macos/)
pnpm build              # build a release bundle

pnpm check              # everything below, in CI order
pnpm format:check       # Prettier + rustfmt
pnpm typecheck          # tsc across the workspace
pnpm lint               # ESLint + clippy (-D warnings)
pnpm test               # Vitest + cargo test
pnpm test:e2e           # Playwright UI tests in WebKit (first: pnpm --filter @rdownloader/desktop exec playwright install webkit)
pnpm gen:types          # regenerate TS types from Rust (ts-rs)
pnpm db:prepare         # regenerate SQLx offline query data after changing SQL
```

Logs go to stderr. Set `RDOWNLOADER_LOG=debug` (any `tracing` filter) for more detail.

## Chrome extension (development)

```bash
pnpm build:extension     # builds apps/extension/dist
pnpm register-host       # builds the native host and registers it for Chrome/Chromium/Brave
```

Then open `chrome://extensions`, turn on **Developer mode**, click **Load unpacked** and pick
`apps/extension/dist`. Its ID is fixed to `aefohmbgmknbpeoekckkolagmokgddcc` by the manifest key.
Keep RDownloader running. The popup shows whether the app and the host are reachable. Remove the host
registration with `scripts/register-native-host.sh --uninstall`.

The extension end-to-end tests need Playwright's Chromium:
`pnpm --filter @rdownloader/extension exec playwright install chromium`.

## Layout

```text
apps/desktop/            React + Vite UI (src/) and the Tauri crate (src-tauri/)
crates/rdownloader-core/ domain logic: lifecycle, SQLite, download manager, engine trait — no Tauri
crates/rdownloader-engine-aria2/ aria2 adapter: process supervision, JSON-RPC over WebSocket
crates/rdownloader-engine-ytdlp/ yt-dlp adapter: extraction and media download jobs
crates/rdownloader-protocol/ native messaging protocol: validation, framing, bridge paths
crates/rdownloader-bridge/ app-side socket server for the extension (+ headless example)
crates/rdownloader-host/ native messaging host binary started by Chrome
apps/extension/          Chrome MV3 extension (service worker, popup, content script)
packages/shared/         TS contracts shared by UI and extension (generated + hand-written)
docs/                    architecture, schema, contracts, roadmap, status, ADRs
scripts/                 developer scripts
```

The app stores its database at
`~/Library/Application Support/io.github.shouryatyagi042.rdownloader/rdownloader.db` on macOS.

## Documentation

- [Architecture](docs/architecture.md)
- [Database schema](docs/database-schema.md)
- [API contracts](docs/api-contracts.md)
- [Implementation roadmap](docs/implementation-roadmap.md)
- [Implementation status](docs/implementation-status.md)
- [Architecture decision records](docs/adr/)
