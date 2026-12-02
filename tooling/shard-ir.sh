#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
export CINCH_ROOT="$root"

if [[ -n "${CINCH_SHARD_IR_BIN:-}" ]]; then
  exec "$CINCH_SHARD_IR_BIN" "$@"
fi
if command -v cinch-shard-ir >/dev/null 2>&1; then
  exec cinch-shard-ir "$@"
fi

crate="$root/tools/cinch-bootstrap"
bin="$crate/target/release/cinch-shard-ir"
if [[ ! -x "$bin" ]] || [[ -n "$(find "$crate/Cargo.toml" "$crate/src" -type f -newer "$bin" 2>/dev/null)" ]]; then
  cargo build --release --offline --quiet --manifest-path "$crate/Cargo.toml" -j "${CINCH_CARGO_JOBS:-2}"
fi
exec "$bin" "$@"
