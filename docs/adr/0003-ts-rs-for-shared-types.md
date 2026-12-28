# ADR 0003: ts-rs to generate TypeScript types from Rust

**Status:** accepted · 2026-12-28 (revisit when tauri-specta reaches a stable release)

## Context

The UI and the backend must agree on payload shapes. Hand-maintained duplicate types drift silently.

Options:

1. **tauri-specta**: generates types _and_ typed command bindings. Version 2.0.0-rc.30 at decision
   time, still a release candidate for Tauri 2.
2. **ts-rs**: stable (v12) and generates types only.
3. Hand-written TS types: no tooling, but drift is invisible.

## Decision

Use **ts-rs**. Types that cross IPC derive `TS` with `#[ts(export)]`. `cargo test` writes them to
`packages/shared/src/generated/` (configured with `TS_RS_EXPORT_DIR` in `.cargo/config.toml`).
Command wrappers in `apps/desktop/src/lib/ipc/commands.ts` are hand-written, one small function per
command.

## Consequences

- Shapes can't drift: `pnpm gen:types:check` fails CI if generated files are stale.
- Command _names_ and argument lists are still hand-written in one place. A mismatch shows up as a
  runtime error, which the IPC round-trip tests catch.
- When tauri-specta is stable, migrating removes the hand-written wrappers. The generated types stay
  compatible because both derive from serde.
