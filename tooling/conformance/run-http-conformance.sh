#!/usr/bin/env bash
set -euo pipefail

BIN_NAME="cinch-http-conformance"
if command -v "$BIN_NAME" >/dev/null 2>&1; then
  exec "$BIN_NAME" "$@"
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
MANIFEST="$REPO_ROOT/tools/cinch-gates-bench/Cargo.toml"
RELEASE_BIN="$REPO_ROOT/tools/cinch-gates-bench/target/release/$BIN_NAME"

if [ -x "$RELEASE_BIN" ]; then
  exec "$RELEASE_BIN" "$@"
fi

cargo build --release --offline --quiet --manifest-path "$MANIFEST" --bin "$BIN_NAME"
exec "$RELEASE_BIN" "$@"
