#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
export CINCH_ROOT="$root"

if [[ -n "${CINCH_BOOTSTRAP_BIN:-}" ]]; then
  exec "$CINCH_BOOTSTRAP_BIN" "$@"
fi
if command -v cinch-bootstrap >/dev/null 2>&1; then
  exec cinch-bootstrap "$@"
fi

crate="$root/tools/cinch-bootstrap"
bin="$crate/target/release/cinch-bootstrap"
if [[ ! -x "$bin" ]] || [[ -n "$(find "$crate/Cargo.toml" "$crate/src" -type f -newer "$bin" 2>/dev/null)" ]]; then
  cargo build --release --offline --quiet --manifest-path "$crate/Cargo.toml" -j "${CINCH_CARGO_JOBS:-2}"
fi
exec "$bin" "$@"
