#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
export CINCH_MALLEABLE_ROOT="$root"
if [[ -n "${CINCH_MALLEABLE_BIN:-}" ]]; then
  exec "$CINCH_MALLEABLE_BIN" "$@"
fi
# Keep compilation products out of frozen source snapshots.
key="$(printf '%s' "$root" | cksum | cut -d ' ' -f 1)"
target="${CINCH_MALLEABLE_TARGET_DIR:-${TMPDIR:-/tmp}/cinch-malleable-$key}"
exec cargo run --offline --quiet --manifest-path "$root/tools/cinch-malleable/Cargo.toml" --target-dir "$target" --bin cinch-malleable -- "$@"
