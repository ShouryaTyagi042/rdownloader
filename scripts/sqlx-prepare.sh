#!/usr/bin/env bash
# Regenerates SQLx's offline query metadata (`.sqlx/`) from the migrations.
#
# Run after adding a migration or changing any `query!` macro. Builds use the
# committed `.sqlx/` data (SQLX_OFFLINE=true in .cargo/config.toml), so no
# developer or CI machine needs a database to compile.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

export DATABASE_URL="sqlite://$scratch/prepare.db"
export SQLX_OFFLINE=false

cd "$root"
sqlx database create
sqlx migrate run --source crates/rdownloader-core/migrations
cargo sqlx prepare --workspace -- --all-targets

echo "✓ .sqlx/ regenerated"
