# ADR 0002: Domain logic in a Tauri-free core crate

**Status:** accepted · 2026-12-28

## Context

The download manager's correctness lives in the state machine, persistence, recovery and engine
orchestration. If that code depends on Tauri, every test needs a Tauri runtime, and engines can't be
swapped or tested in isolation.

## Decision

`crates/rdownloader-core` holds the domain types, the task state machine, the SQLite layer and the
engine trait (Phase 1). It has **no Tauri dependency**. The Tauri crate (`apps/desktop/src-tauri`) only
wires state, registers commands and handles app lifecycle, so its commands are short adapters. Engine
implementations live in their own crates and depend on the core (dependency inversion).

## Consequences

- Core tests run with plain `cargo test -p rdownloader-core` and a temp SQLite file.
- Cargo forbids dependency cycles, so the compiler enforces the boundary.
- A few more `Cargo.toml` files to maintain.
- Commands are generic over `tauri::Runtime`, so they can be exercised with real IPC requests through
  Tauri's mock runtime (`tauri` `test` feature, dev-only).
