#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
export CINCH_ROOT="$root"
if command -v cinch-stdlib-bench >/dev/null 2>&1; then
  exec cinch-stdlib-bench "$@"
fi
crate="$root/tools/cinch-stdlib-bench"
cargo build --release --offline --quiet --manifest-path "$crate/Cargo.toml" -j "${CINCH_CARGO_JOBS:-2}"
exec "$crate/target/release/cinch-stdlib-bench" "$@"
