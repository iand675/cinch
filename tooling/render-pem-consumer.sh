#!/usr/bin/env bash
set -euo pipefail
exec "$(dirname "$0")/cinch-tooling.sh" render-pem-consumer "$@"
