#!/usr/bin/env bash
set -euo pipefail
SUITE_DIR="$(cd "$(dirname "$0")" && pwd)"
exec python3 -B "$SUITE_DIR/runner/main.py" "$@"
