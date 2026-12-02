#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
export CINCH_TEST_ROOT="$root"
bin=$(mktemp "${TMPDIR:-/tmp}/cinch-stage3-model_cli.XXXXXX")
trap 'rm -f "$bin"' EXIT HUP INT TERM
rustc --edition=2021 --test "$root/tooling/tests/test_stage3_model_cli.rs" -o "$bin"
"$bin" --test-threads=1 "$@"
