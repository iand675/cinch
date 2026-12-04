#!/usr/bin/env bash
# Git/jj 3-way set-merge driver for compiler/pins/*-roots.json.
# Usage (git): tooling/merge-roots-driver.sh %O %A %B
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
exec "$root/tooling/bootstrap.sh" merge-roots "$1" "$2" "$3"
