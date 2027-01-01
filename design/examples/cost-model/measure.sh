#!/usr/bin/env bash
# Set CINCH and RUNTIME to an absolute path for this checkout, then choose
# an empty output directory. Set CPU to an allowed core.
set -eu -o pipefail
src="$(cd "$(dirname "$0")" && pwd)"
dest="${1:?pass an empty output directory}"
mkdir -p "$dest"
cd "$dest"
test ! -e run-1.csv
: "${CINCH:?path to the Cinch seed}" "${RUNTIME:?path to libcinchruntime.a}"
export CINCH_BASE_ARTIFACT=0 RUST_MIN_STACK=67108864
ulimit -s 65536
if [[ ${PINNED:-0} == 1 ]]; then
    python3 "$src/pin.py" .
    driver=$PWD/driver.c
else
    cp "$src/Main.cinch" .
    driver=$src/run.c
fi
"$CINCH" emit-ir Main.cinch -o main.ll
opt -passes=verify -disable-output main.ll
clang -O2 -Wno-override-module main.ll "$driver" "$RUNTIME" -lpthread -ldl -lm -o measure
python3 "$src/cases.py" > inputs.txt
for i in 1 2 3 4 5; do
    taskset -c "${CPU:-2}" ./measure "$i" <inputs.txt > "run-$i.csv"
done
sha256sum Main.cinch main.ll measure "$CINCH" "$RUNTIME" "$driver" > build.sha256
if [[ ${PINNED:-0} != 1 ]]; then python3 "$src/model.py" .; fi
