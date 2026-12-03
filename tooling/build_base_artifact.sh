#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
export CINCH_ROOT="$root"
if [[ -n "${CINCH_BUILD_BASE_ARTIFACT_BIN:-}" ]]; then
  exec "$CINCH_BUILD_BASE_ARTIFACT_BIN" "$@"
fi
crate="$root/tools/cinch-bootstrap"
bin="$crate/target/release/cinch-build-base-artifact"
if [[ ! -x "$bin" ]] || [[ -n "$(find "$crate/Cargo.toml" "$crate/src" -type f -newer "$bin" 2>/dev/null)" ]]; then
  cargo build --release --offline --quiet --manifest-path "$crate/Cargo.toml" --bin cinch-build-base-artifact
fi
exec "$bin" "$@"
