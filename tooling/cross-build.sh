#!/usr/bin/env bash
# Cross-compile the self-hosted Cinch compiler (`compiler/`) for any supported target triple.
#
# Examples:
#   # Emit native target objects on host + link & smoke-test inside a QEMU VM:
#   tooling/cross-build.sh --target aarch64-unknown-linux-gnu --vm linux-arm64
#   tooling/cross-build.sh --target aarch64-unknown-freebsd   --vm freebsd-arm64
#
#   # Emit target object bundle only (no target linker needed on host):
#   tooling/cross-build.sh --target x86_64-unknown-freebsd --skip-link
#
#   # Link directly on host with a cross-linker + target libcinchruntime.a:
#   CINCH_CLANG=clang tooling/cross-build.sh --target aarch64-unknown-linux-gnu \
#     --runtime-archive /path/to/libcinchruntime.a --link-arg --sysroot=/path/to/sysroot
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TARGET=""
OUT=""
OPT_LEVEL="1"
JOBS=""
RUNTIME_ARCHIVE=""
VM_NAME=""
SKIP_LINK=0
DO_SMOKE=1
LINK_ARG=""
BUILDER="auto"

die() { echo "cross-build: error: $*" >&2; exit 1; }

while [[ $# -gt 0 ]]; do
  case "$1" in
    --target)          TARGET="$2"; shift 2 ;;
    --out)             OUT="$2"; shift 2 ;;
    --opt-level)       OPT_LEVEL="$2"; shift 2 ;;
    -j|--jobs)         JOBS="$2"; shift 2 ;;
    --runtime-archive) RUNTIME_ARCHIVE="$2"; shift 2 ;;
    --vm)              VM_NAME="$2"; shift 2 ;;
    --skip-link)       SKIP_LINK=1; shift ;;
    --no-smoke)        DO_SMOKE=0; shift ;;
    --link-arg)        LINK_ARG="$2"; shift 2 ;;
    --builder)         BUILDER="$2"; shift 2 ;;
    -h|--help)
      sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *) die "unknown argument: $1" ;;
  esac
done

[[ -n "$TARGET" ]] || die "--target <triple> is required"
OUT="${OUT:-$ROOT/build/cross/$TARGET}"
mkdir -p "$OUT/base"

# 1. Ensure host Rust `seed` compiler binary exists (needed to emit target base.o + base.cpk).
SEED_BIN="$ROOT/seed/target/release/cinch"
if [[ ! -x "$SEED_BIN" ]]; then
  echo "cross-build: building host Rust seed compiler..."
  cargo build --release --manifest-path "$ROOT/seed/Cargo.toml" --bin cinch
fi

# 2. Emit target base library (`base.o` + `base.cpk`) using host `seed` + current `seed/prelude`.
BASE_DIR="$OUT/base"
BASE_OBJ="$BASE_DIR/base.o"
BASE_CPK="$BASE_DIR/base.cpk"
ROOTS_JSON="$ROOT/compiler/pins/base-object-roots.json"
if [[ ! -f "$ROOTS_JSON" ]]; then
  ROOTS_JSON="$(find "$HOME/.cache/cinch-bootstrap" "$ROOT/build/bootstrap" -name roots.json 2>/dev/null | head -n1 || true)"
fi
[[ -f "$ROOTS_JSON" ]] || die "could not locate base object roots.json"

BASE_SRC="$BASE_DIR/CinchBaseObject.cinch"
cat > "$BASE_SRC" <<'EOF'
module CinchBaseObject where
  export marker
  marker :: Unit -> Unit
  marker unit = unit
EOF

if [[ ! -f "$BASE_OBJ" || ! -f "$BASE_CPK" ]]; then
  echo "cross-build: emitting base library for $TARGET..."
  CINCH_BASE="$ROOT/seed/prelude" "$SEED_BIN" emit-object "$BASE_SRC" \
    --target "$TARGET" \
    --interface-package-only \
    --interface-package-private CinchBaseObject \
    --opt-level 2 \
    --object-roots "$ROOTS_JSON" \
    -o "$BASE_OBJ"
  [[ -f "$BASE_CPK" ]] || die "expected $BASE_CPK after emit-object"
else
  echo "cross-build: reusing cached target base library in $BASE_DIR"
fi

# 3. Compile all 111 compiler/ modules + Main into native target .o files on the host in parallel.
MOD_ARGS=(
  --builder "$BUILDER"
  --target "$TARGET"
  --base-object "$BASE_OBJ"
  --base-interfaces "$BASE_CPK"
  --out "$OUT"
  --opt-level "$OPT_LEVEL"
)
[[ -n "$JOBS" ]] && MOD_ARGS+=(-j "$JOBS")
if [[ -n "$VM_NAME" || "$SKIP_LINK" == "1" ]]; then
  MOD_ARGS+=(--skip-link)
else
  [[ -n "$RUNTIME_ARCHIVE" ]] || die "pass --runtime-archive <path>, --vm <vm-name>, or --skip-link"
  MOD_ARGS+=(--runtime-archive "$RUNTIME_ARCHIVE")
  [[ -n "$LINK_ARG" ]] && MOD_ARGS+=(--link-arg "$LINK_ARG")
fi

echo "cross-build: compiling self-hosted compiler modules for $TARGET on host..."
"$ROOT/tooling/module-build.sh" "${MOD_ARGS[@]}"

if [[ "$SKIP_LINK" == "1" && -z "$VM_NAME" ]]; then
  echo "cross-build: target objects ready in $OUT (link manifest: $OUT/link-objects.json)"
  exit 0
fi

# 4. If --vm was given, link inside the guest VM (and optionally smoke-test natively inside the VM).
if [[ -n "$VM_NAME" ]]; then
  VM_CLI="$ROOT/tooling/vm/cinch-vm.sh"
  VM_CACHE="${CINCH_VM_CACHE:-$HOME/.cache/cinch-vm}"
  RT_CACHE="$VM_CACHE/runtimes/$TARGET/libcinchruntime.a"
  mkdir -p "$(dirname "$RT_CACHE")"

  STARTED_BY_US=0
  if ! "$VM_CLI" status | awk '{print $1}' | grep -qx "$VM_NAME"; then
    echo "cross-build: starting VM '$VM_NAME'..."
    "$VM_CLI" start "$VM_NAME"
    STARTED_BY_US=1
  fi
  cleanup_vm() {
    if [[ "$STARTED_BY_US" == "1" ]]; then
      "$VM_CLI" stop "$VM_NAME" >/dev/null 2>&1 || true
    fi
  }
  trap cleanup_vm EXIT

  echo "cross-build: waiting for SSH on '$VM_NAME'..."
  "$VM_CLI" wait-ssh "$VM_NAME" --timeout 180

  # 4a. Ensure libcinchruntime.a exists for TARGET:
  #     1) Use --runtime-archive if supplied,
  #     2) Else cross-compile staticlib directly on host via rustup + cargo (zero VM toolchain needed!),
  #     3) Else fall back to building inside the guest VM.
  if [[ -n "$RUNTIME_ARCHIVE" ]]; then
    cp "$RUNTIME_ARCHIVE" "$RT_CACHE"
  fi
  if [[ ! -f "$RT_CACHE" ]]; then
    if command -v rustup >/dev/null 2>&1 && rustup target list | awk '{print $1}' | grep -qx "$TARGET"; then
      echo "cross-build: cross-compiling libcinchruntime.a on host for $TARGET..."
      if ! rustup target list --installed | grep -qx "$TARGET"; then
        RUSTUP_USE_CURL=1 rustup target add "$TARGET"
      fi
      cargo rustc --release --manifest-path "$ROOT/seed/runtime/Cargo.toml" --target "$TARGET" --crate-type staticlib
      cp "$ROOT/seed/runtime/target/$TARGET/release/libcinchruntime.a" "$RT_CACHE.part"
      mv "$RT_CACHE.part" "$RT_CACHE"
    else
      echo "cross-build: building libcinchruntime.a natively inside '$VM_NAME' (cached for future runs)..."
      tar -C "$ROOT/seed" -cf - runtime | "$VM_CLI" ssh "$VM_NAME" -- "rm -rf /tmp/cinch-rt-build && mkdir -p /tmp/cinch-rt-build && tar -C /tmp/cinch-rt-build -xf -"
      "$VM_CLI" ssh "$VM_NAME" -- "export PATH=\"\$HOME/.cargo/bin:/usr/local/bin:\$PATH\"; cd /tmp/cinch-rt-build/runtime && cargo build --release"
      "$VM_CLI" ssh "$VM_NAME" -- "cat /tmp/cinch-rt-build/runtime/target/release/libcinchruntime.a" > "$RT_CACHE.part"
      mv "$RT_CACHE.part" "$RT_CACHE"
    fi
  else
    echo "cross-build: reusing cached runtime archive $RT_CACHE"
  fi

  # 4b. Stream host-compiled .o files + base.o + libcinchruntime.a to the VM and link natively.
  echo "cross-build: streaming target .o bundle to '$VM_NAME' and linking native cinch..."
  OBJ_LIST="$OUT/link-files.txt"
  python3 -c '
import json, sys
doc = json.load(open(sys.argv[1]))
for o in doc["objects"]:
    print(o)
' "$OUT/link-objects.json" > "$OBJ_LIST"

  LINK_LIBS="-lpthread -lm"
  case "$TARGET" in
    *-linux-*) LINK_LIBS="-ldl -lpthread -lm" ;;
    *-illumos|*-solaris) LINK_LIBS="-lsocket -lnsl -lpthread -lm" ;;
  esac

  "$VM_CLI" ssh "$VM_NAME" -- "rm -rf /tmp/cinch-link && mkdir -p /tmp/cinch-link"
  TAR_EXTRA=()
  if tar --help 2>&1 | grep -q -- '--no-xattrs'; then TAR_EXTRA+=(--no-xattrs); fi
  COPYFILE_DISABLE=1 tar "${TAR_EXTRA[@]}" -C "$OUT" -T "$OBJ_LIST" -cf - | "$VM_CLI" ssh "$VM_NAME" -- "tar -C /tmp/cinch-link -xf -"
  cat "$BASE_OBJ" | "$VM_CLI" ssh "$VM_NAME" -- "cat > /tmp/cinch-link/base.o"
  cat "$RT_CACHE" | "$VM_CLI" ssh "$VM_NAME" -- "cat > /tmp/cinch-link/libcinchruntime.a"
  cat "$OBJ_LIST" | "$VM_CLI" ssh "$VM_NAME" -- "cat > /tmp/cinch-link/objs.txt"

  TARGET_ARCH="${TARGET%%-*}"
  GUEST_ARCH="$("$VM_CLI" ssh "$VM_NAME" -- "uname -m" | tr -d '\r\n')"
  VM_CC="cc"
  VM_RUN=""
  VM_SYSROOT=""
  IS_CROSS_ARCH=0
  case "$TARGET_ARCH:$GUEST_ARCH" in
    aarch64:aarch64|aarch64:arm64|x86_64:x86_64|x86_64:amd64|riscv64:riscv64)
      IS_CROSS_ARCH=0
      ;;
    *)
      IS_CROSS_ARCH=1
      case "$TARGET" in
        x86_64-*-linux-gnu)  VM_CC="x86_64-linux-gnu-gcc";  VM_RUN="qemu-x86_64-static";  VM_SYSROOT="/usr/x86_64-linux-gnu" ;;
        aarch64-*-linux-gnu) VM_CC="aarch64-linux-gnu-gcc"; VM_RUN="qemu-aarch64-static"; VM_SYSROOT="/usr/aarch64-linux-gnu" ;;
        riscv64-*-linux-gnu) VM_CC="riscv64-linux-gnu-gcc"; VM_RUN="qemu-riscv64-static"; VM_SYSROOT="/usr/riscv64-linux-gnu" ;;
        i686-*-linux-gnu)    VM_CC="i686-linux-gnu-gcc";    VM_RUN="qemu-i386-static";    VM_SYSROOT="/usr/i686-linux-gnu" ;;
        *) die "VM '$VM_NAME' is '$GUEST_ARCH' but target is '$TARGET'; use a matching VM or add cross-CC mapping" ;;
      esac
      ;;
  esac

  "$VM_CLI" ssh "$VM_NAME" -- "cd /tmp/cinch-link && $VM_CC -O2 \$(cat objs.txt) base.o libcinchruntime.a $LINK_LIBS -o cinch && file cinch"
  "$VM_CLI" ssh "$VM_NAME" -- "cat /tmp/cinch-link/cinch" > "$OUT/cinch.part"
  chmod +x "$OUT/cinch.part"
  mv "$OUT/cinch.part" "$OUT/cinch"
  echo "cross-build: built $TARGET compiler at $OUT/cinch ($(du -h "$OUT/cinch" | awk '{print $1}'))"

  # 4c. Live smoke test: run the cross-compiled `cinch` compiler inside the guest VM!
  if [[ "$DO_SMOKE" == "1" ]]; then
    echo "cross-build: running live compiler smoke test inside '$VM_NAME'..."
    BASE_CPK_SHA="$(shasum -a 256 "$BASE_CPK" | awk '{print $1}')"
    BASE_OBJ_SHA="$(shasum -a 256 "$BASE_OBJ" | awk '{print $1}')"
    cat > "$OUT/smoke-objects.json" <<EOF
{
  "metadata": "base.cpk",
  "metadata_sha256": "$BASE_CPK_SHA",
  "object": "base.o",
  "object_sha256": "$BASE_OBJ_SHA",
  "schema": 1,
  "target": "$TARGET"
}
EOF
    cat "$BASE_CPK" | "$VM_CLI" ssh "$VM_NAME" -- "cat > /tmp/cinch-link/base.cpk"
    cat "$OUT/smoke-objects.json" | "$VM_CLI" ssh "$VM_NAME" -- "cat > /tmp/cinch-link/objects.json"
    "$VM_CLI" ssh "$VM_NAME" -- "
      set -e
      cd /tmp/cinch-link
      RUN_PREFIX=''
      if [ '$IS_CROSS_ARCH' = '1' ]; then
        if command -v '$VM_RUN' >/dev/null 2>&1; then
          RUN_PREFIX='$VM_RUN -L $VM_SYSROOT'
        fi
      fi
      cat > Fib.cinch << 'CINCH'
module Main where
  fib :: Int -> Int
  fib n = if n == 0 then 0 else if n == 1 then 1 else fib (n - 1) + fib (n - 2)
  main :: Int
  main = if fib 10 == 55 then 0 else 1
CINCH
      set +e
      \$RUN_PREFIX ./cinch --emit-ir-only --interfaces base.cpk --objects objects.json Fib.cinch Fib.ll
      rc=\$?
      set -e
      if [ \$rc -ne 0 ]; then
        echo \"cinch exited with \$rc\" >&2
        [ -f Fib.ll.diagnostics ] && cat Fib.ll.diagnostics >&2
        exit \$rc
      fi
      head -n 5 Fib.ll
    "
    # Compile Fib.ll -> Fib.o using guest clang (when native & installed) or host clang -target,
    # then link & execute fib_bin inside the guest VM.
    if [[ "$IS_CROSS_ARCH" == "0" ]] && "$VM_CLI" ssh "$VM_NAME" -- "command -v clang >/dev/null 2>&1"; then
      "$VM_CLI" ssh "$VM_NAME" -- "
        set -e
        cd /tmp/cinch-link
        clang -O1 -Wno-override-module Fib.ll base.o libcinchruntime.a $LINK_LIBS -o fib_bin
        ./fib_bin
        echo \"SMOKE_OK: fib(10)==55 compiled & executed natively on \$(uname -s) \$(uname -m)\"
      "
    else
      "$VM_CLI" ssh "$VM_NAME" -- "cat /tmp/cinch-link/Fib.ll" > "$OUT/Fib.ll"
      HOST_CLANG="${CINCH_CLANG:-clang}"
      "$HOST_CLANG" -target "$TARGET" -O1 -Wno-override-module -c "$OUT/Fib.ll" -o "$OUT/Fib.o"
      cat "$OUT/Fib.o" | "$VM_CLI" ssh "$VM_NAME" -- "cat > /tmp/cinch-link/Fib.o"
      "$VM_CLI" ssh "$VM_NAME" -- "
        set -e
        cd /tmp/cinch-link
        RUN_PREFIX=''
        if [ '$IS_CROSS_ARCH' = '1' ] && command -v '$VM_RUN' >/dev/null 2>&1; then
          RUN_PREFIX='$VM_RUN -L $VM_SYSROOT'
        fi
        $VM_CC -O1 Fib.o base.o libcinchruntime.a $LINK_LIBS -o fib_bin
        file fib_bin
        \$RUN_PREFIX ./fib_bin
        echo \"SMOKE_OK: fib(10)==55 compiled by cross-built $TARGET cinch & executed on \$(uname -s) \$(uname -m)\"
      "
    fi
  fi
fi
