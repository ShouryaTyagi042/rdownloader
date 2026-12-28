# ADR 0001: Monorepo with pnpm and Cargo workspaces

**Status:** accepted · 2026-12-28

## Context

RDownloader has a desktop app (TS + Rust), a Chrome extension (TS, Phase 3), a native messaging host
(Rust, Phase 3) and contracts shared between them. These must change together. A contract change that
lands in the app but not the extension breaks the product.

## Decision

One repository, with the repo root as the workspace root:

- `apps/desktop`, `apps/extension`: deployable apps (pnpm packages; the desktop includes the Tauri crate).
- `crates/*`: Rust library and binary crates (Cargo workspace members).
- `packages/shared`: TS contracts used by both apps.

The repo keeps the product name `RDownloader`. There is no extra nested project folder.

## Consequences

- Atomic commits across app, extension and contracts. One `pnpm check` validates everything.
- One `Cargo.lock` and one `target/` for all Rust code, which means faster builds and consistent versions.
- Crates are created in the phase that needs them, so there are no empty placeholder crates.
