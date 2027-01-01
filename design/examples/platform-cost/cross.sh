#!/usr/bin/env bash
# Verify IR and assemble only. No target execution or runtime required.
set -euo pipefail
export CINCH_BASE_ARTIFACT=0 RUST_MIN_STACK=67108864
ulimit -s 65536
here="$(cd "$(dirname "$0")" && pwd)"
target="${1:?pass a target triple}"
dest="${2:?pass a build directory}/$target"
mkdir -p "$dest"
cd "$dest"
cp "$here/Main.cinch" .
"$CINCH" emit-ir Main.cinch --target "$target" -o main.ll
opt -passes=verify -disable-output main.ll
clang --target="$target" -O2 -Wno-override-module -c main.ll -o main.o
file main.o
sha256sum main.ll main.o
