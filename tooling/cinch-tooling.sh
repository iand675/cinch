#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
export CINCH_ROOT="$root"
if [[ -n "${CINCH_TOOLING_BIN:-}" ]]; then
  exec "$CINCH_TOOLING_BIN" "$@"
fi
crate="$root/tools/cinch-tooling"
bin="$crate/target/release/cinch-tooling"
if [[ ! -x "$bin" ]] || [[ -n "$(find "$crate" "$root/tools/cinch-bootstrap" "$root/tools/cinch-unicode-tools" -type d -name target -prune -o -type f -newer "$bin" -print 2>/dev/null)" ]]; then
  cargo build --release --offline --quiet --manifest-path "$crate/Cargo.toml" --target-dir "$crate/target"
fi
exec "$bin" "$@"
