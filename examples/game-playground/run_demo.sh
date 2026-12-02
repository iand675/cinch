#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$DIR/../.." && pwd)"
CINCH="${CINCH_BIN:-$ROOT/seed/target/debug/cinch}"
if [[ -z "${CINCH_CLANG:-}" ]] && command -v clang-20 >/dev/null 2>&1; then
  export CINCH_CLANG=clang-20
fi
CC="${CINCH_CLANG:-clang}"

cd "$DIR"
mkdir -p build/v1 build/v2 build/v3 frames

echo "=== 1. Compiling native OpenGL/EGL/SDL2 shim ==="
"$CC" -O2 -c native/game_gl_host.c -o build/game_gl_host.o

echo "=== 2. Installing cinch/opengl package dependency ==="
if [[ ! -d vendor/cinch/opengl ]]; then
  "$CINCH" pkg install
fi

echo "=== 3. Inspecting & verifying hotpatch revisions (V1 -> V2 -> V3) ==="
"$CINCH" hotpatch inspect revisions/rev3/Game.cinch
"$CINCH" hotpatch verify revisions/rev1/Game.cinch revisions/rev2/Game.cinch
"$CINCH" hotpatch verify revisions/rev2/Game.cinch revisions/rev3/Game.cinch

echo "=== 4. Bundling native .so revisions + .hotpatch.json manifests ==="
"$CINCH" hotpatch bundle revisions/rev1/Game.cinch \
  --out-dir build/v1 --state-repr 1 --strategy drain
"$CINCH" hotpatch bundle revisions/rev2/Game.cinch \
  --out-dir build/v2 --from revisions/rev1/Game.cinch --state-repr 1 --strategy drain
"$CINCH" hotpatch bundle revisions/rev3/Game.cinch \
  --out-dir build/v3 --from revisions/rev2/Game.cinch --from-repr 1 --state-repr 2 \
  --strategy drain --migrate-symbol game_migrate --rollback-symbol game_rollback

echo "=== 5. Running live OpenGL hot-swap + schema migration + rollback showcase ==="
"$CINCH" run --native-object build/game_gl_host.o ./Host.cinch

echo "=== Captured OpenGL PPM frames ==="
ls -lh frames/*.ppm
