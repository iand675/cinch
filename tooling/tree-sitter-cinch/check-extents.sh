#!/usr/bin/env bash
# Token-extent check for the Cinch tree-sitter grammar.
#
# `tree-sitter test` compares tree *shapes* only: the corpus trees carry no
# byte offsets, so a scanner that reports zero-width or shifted tokens passes
# 100% while every consumer (seed/src/highlight.rs, the website highlighter,
# the editor queries) highlights the wrong ranges. This check parses the
# fixtures in test/highlight/ and asserts, for every leaf token, that its
# extent equals the text it was scanned from.
#
# Usage:
#
#   tooling/tree-sitter-cinch/check-extents.sh
#
# Requirements: the tree-sitter CLI on PATH and a generated parser.
set -euo pipefail

root="$(cd "$(dirname "$0")" && pwd)"
cd "$root"

if [ ! -f src/parser.c ]; then
  echo "check-extents: generating parser"
  tree-sitter generate >/dev/null
fi

exec python3 "$root/check-extents.py" "$root"
