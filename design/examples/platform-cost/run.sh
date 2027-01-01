#!/usr/bin/env bash
# Run in a new directory. Linux x86-64, 64-byte data lines, 4 KiB pages.
set -euo pipefail
src="$(cd "$(dirname "$0")" && pwd)"
dest="${1:?pass a fresh build directory}"
cpu="${2:?pass a permitted logical CPU number}"
: "${CINCH:?absolute path to Cinch}" "${RUNTIME:?absolute path to the matching runtime archive}"
[[ "$(uname -sm)" == 'Linux x86_64' && "$(getconf PAGESIZE)" == 4096 ]]
mkdir "$dest"
cd "$dest"
export CINCH_BASE_ARTIFACT=0 RUST_MIN_STACK=67108864
ulimit -s 65536
python3 "$src/generate.py"
cmp Main.cinch "$src/Main.cinch"
"$CINCH" emit-ir Main.cinch -o main.ll
opt -passes=verify -disable-output main.ll
clang -O2 -Wno-override-module -c main.ll -o main.o
clang -O2 -Wno-override-module -S main.ll -o workers.s
objdump -d main.o >workers.asm
clang -O2 -Wall -Wextra -Werror "$src/probe.c" main.o "$RUNTIME" -lpthread -ldl -lm -o measure
for i in 1 2 3; do taskset -c "$cpu" ./measure "$i" >"run-$i.csv"; done
python3 "$src/analyze.py" . | tee summary.txt
python3 "$src/schedule.py" .
