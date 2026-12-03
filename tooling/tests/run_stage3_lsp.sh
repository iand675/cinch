#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
export CINCH_TEST_ROOT="$root"
bin=$(mktemp "${TMPDIR:-/tmp}/cinch-stage3-lsp.XXXXXX")
trap 'rm -f "$bin"' EXIT HUP INT TERM
rustc --edition=2021 --test "$root/tooling/tests/test_stage3_lsp.rs" -o "$bin"
"$bin" --test-threads=1 "$@"
