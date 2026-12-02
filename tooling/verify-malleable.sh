#!/usr/bin/env bash
set -euo pipefail
exec "$(dirname "$0")/cinch-malleable.sh" verify "$@"
