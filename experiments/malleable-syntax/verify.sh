#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
compiler="${CINCH_EXPERIMENT_COMPILER:-${CINCH_BOOTSTRAP_BUILD:-$root/build/bootstrap}/stage0/cinch}"
evidence="${1:-$(mktemp -d "${TMPDIR:-/tmp}/cinch-malleable-evidence.XXXXXX")}"
exec "$root/tooling/verify-malleable.sh" --source "$root" --evidence "$evidence" --compiler "$compiler"
