#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
CINCH="${CINCH_BIN:-$ROOT/seed/target/debug/cinch}"
if [[ -z "${CINCH_CLANG:-}" ]] && command -v clang-20 >/dev/null 2>&1; then
  export CINCH_CLANG=clang-20
fi

cleanup() {
  rm -rf \
    "$ROOT/examples/hotpatch/01-counter-live-migration/build" \
    "$ROOT/examples/hotpatch/02-pricing-rules-engine/build" \
    "$ROOT/examples/hotpatch/04-audio-dsp-synth/build"
}
trap cleanup EXIT

echo "=== Example 01: Counter Live Migration & Rollback ==="
EX1="$ROOT/examples/hotpatch/01-counter-live-migration"
(
  cd "$EX1"
  rm -rf build
  "$CINCH" hotpatch inspect rev2/Counter.cinch
  "$CINCH" hotpatch verify rev1/Counter.cinch rev2/Counter.cinch
  "$CINCH" hotpatch bundle rev1/Counter.cinch --out-dir build/v1 --state-repr 1 --strategy drain
  "$CINCH" hotpatch bundle rev2/Counter.cinch --out-dir build/v2 \
    --from rev1/Counter.cinch --from-repr 1 --state-repr 2 --strategy drain \
    --migrate-symbol counter_migrate --rollback-symbol counter_rollback
  "$CINCH" run Host.cinch
)

echo "=== Example 02: Pricing Rules Engine (+ Negative V3 Schema Rejection) ==="
EX2="$ROOT/examples/hotpatch/02-pricing-rules-engine"
(
  cd "$EX2"
  rm -rf build
  "$CINCH" hotpatch verify rev1/Pricing.cinch rev2/Pricing.cinch
  if "$CINCH" check rev3_broken/Pricing.cinch >/dev/null 2>&1; then
    echo "ERROR: rev3_broken/Pricing.cinch should have been rejected!" >&2
    exit 1
  else
    echo "[OK] rev3_broken/Pricing.cinch rejected at compile time (field removal without migration)"
  fi
  "$CINCH" hotpatch bundle rev1/Pricing.cinch --out-dir build/v1 --state-repr 1 --strategy drain
  "$CINCH" hotpatch bundle rev2/Pricing.cinch --out-dir build/v2 \
    --from rev1/Pricing.cinch --from-repr 1 --state-repr 2 --strategy drain \
    --migrate-symbol pricing_migrate --rollback-symbol pricing_rollback
  "$CINCH" run Host.cinch
)

echo "=== Example 03: Protocol Flow-Control State Machine + Upgrade ==="
EX3="$ROOT/examples/hotpatch/03-protocol-state-machine"
"$CINCH" hotpatch inspect "$EX3/ProtocolRouter.cinch"
"$CINCH" run "$EX3/ProtocolRouter.cinch"

echo "=== Example 04: Zero-Click Live Audio DSP Synth ==="
EX4="$ROOT/examples/hotpatch/04-audio-dsp-synth"
(
  cd "$EX4"
  rm -rf build
  "$CINCH" hotpatch verify rev1/SynthDsp.cinch rev2/SynthDsp.cinch
  "$CINCH" hotpatch bundle rev1/SynthDsp.cinch --out-dir build/v1 --state-repr 1 --strategy drain
  "$CINCH" hotpatch bundle rev2/SynthDsp.cinch --out-dir build/v2 \
    --from rev1/SynthDsp.cinch --from-repr 1 --state-repr 2 --strategy drain \
    --migrate-symbol synth_migrate --rollback-symbol synth_rollback
  "$CINCH" run Host.cinch
)

echo "=== ALL 4 HOTPATCH EXAMPLES PASSED ==="
