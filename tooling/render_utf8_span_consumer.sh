#!/usr/bin/env bash
set -euo pipefail
exec "$(dirname "$0")/cinch-unicode-tools.sh" utf8-span "$@"
