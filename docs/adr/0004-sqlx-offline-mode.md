# ADR 0004: SQLx compile-time-checked queries in offline mode

**Status:** accepted · 2026-12-28

## Context

SQLx's `query!` macros check SQL against a real database at compile time: column names, types and
nullability. By default this needs `DATABASE_URL` pointing at a live database during every build,
which is awkward for a desktop app with no dev database and for CI.

## Decision

- Use `query!` / `query_scalar!` for application queries.
- Commit the `.sqlx/` query metadata and set `SQLX_OFFLINE=true` in `.cargo/config.toml`, so builds
  never touch a database.
- `pnpm db:prepare` (`scripts/sqlx-prepare.sh`) creates a scratch database, applies the migrations
  and regenerates `.sqlx/`. Run it after changing a migration or any query.
- Migrations are embedded with `sqlx::migrate!` and applied at app startup.

## Consequences

- Type errors in SQL fail the build, not the user's session.
- Forgetting `db:prepare` after a query change fails the build with a clear "no cached data" error.
  It never silently passes.
- Dynamic `sqlx::query` (unchecked) is allowed only in tests and for PRAGMAs.
