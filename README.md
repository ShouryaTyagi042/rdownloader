# RDownloader

A local-first, media-first download manager for macOS (Windows later): a Tauri 2 desktop app with a
Rust core, aria2 for general downloads, yt-dlp + FFmpeg for media, and a Chrome extension that talks
to the app over Native Messaging. No cloud backend.

> **Status:** Phase 2 complete: a full desktop UI over the aria2 engine. Search, filters, queue
> order, pause/resume all, open and reveal in Finder, and an add dialog with folder picker and
> headers. See
> [`docs/implementation-status.md`](docs/implementation-status.md).

## Prerequisites

| Tool                     | Version used         | Install                                                                 |
| ------------------------ | -------------------- | ----------------------------------------------------------------------- |
| Node.js                  | ≥ 22.12 (22.16 used) | [nvm](https://github.com/nvm-sh/nvm)                                    |
| pnpm                     | 10.x                 | `corepack enable && corepack prepare pnpm@10 --activate`                |
| Rust                     | stable (1.101 used)  | [rustup](https://rustup.rs)                                             |
| Xcode Command Line Tools | —                    | `xcode-select --install`                                                |
| sqlx-cli                 | 0.9                  | `cargo install sqlx-cli --no-default-features --features sqlite,rustls` |
| aria2                    | 1.37                 | `brew install aria2` (**required**; also needed by the Rust tests)      |
| yt-dlp                   | recent               | `brew install yt-dlp` (needed from Phase 4)                             |
| FFmpeg                   | 7.x                  | `brew install ffmpeg` (needed from Phase 4)                             |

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

## Layout

```text
apps/desktop/            React + Vite UI (src/) and the Tauri crate (src-tauri/)
crates/rdownloader-core/ domain logic: lifecycle, SQLite, download manager, engine trait — no Tauri
crates/rdownloader-engine-aria2/ aria2 adapter: process supervision, JSON-RPC over WebSocket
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
