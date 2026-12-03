#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
export CINCH_ROOT="$root"
if [[ -n "${CINCH_UNICODE_TOOLS_BIN:-}" ]]; then
  exec "$CINCH_UNICODE_TOOLS_BIN" "$@"
fi
if command -v cinch-unicode-tools >/dev/null 2>&1; then
  exec cinch-unicode-tools "$@"
fi
exec cargo run --release --offline --quiet --manifest-path "$root/tools/cinch-unicode-tools/Cargo.toml" -- "$@"
