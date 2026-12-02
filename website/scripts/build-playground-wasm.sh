#!/usr/bin/env bash
# Compile the Cinch WebGL2 + Web Audio playground sketches to wasm32-unknown-unknown.
set -euo pipefail
cd "$(dirname "$0")/../.."
root="$PWD"
clang="${CINCH_CLANG:-clang-20}"
linker="${CINCH_WASM_LD:-wasm-ld-20}"
if ! command -v "$clang" >/dev/null 2>&1; then clang="clang"; fi
if ! command -v "$linker" >/dev/null 2>&1; then linker="wasm-ld"; fi

if [[ -z "${CINCH:-}" ]]; then
  if [[ -x "$root/seed/target/release/cinch" ]]; then
    cinch="$root/seed/target/release/cinch"
  elif [[ -x "$root/seed/target/debug/cinch" ]]; then
    cinch="$root/seed/target/debug/cinch"
  else
    cargo build --locked --release --manifest-path seed/Cargo.toml --bin cinch
    cinch="$root/seed/target/release/cinch"
  fi
else
  cinch="$CINCH"
fi

runtime_lib="$root/seed/runtime/target/wasm32-unknown-unknown/release/libcinchruntime.a"
if [[ ! -f "$runtime_lib" ]]; then
  cargo build --locked --release --manifest-path seed/runtime/Cargo.toml --target wasm32-unknown-unknown
fi

src_dir="$root/website/src/data/playground"
out_dir="$root/website/public/playground"
mkdir -p "$out_dir"

scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

# Copy the cinch/webgl and cinch/webaudio packages into the build scratch workspace.
cp -r "$root/packages/webgl/src/." "$scratch/"
cp -r "$root/packages/webaudio/src/." "$scratch/"

sketches=(
  "HarmonicScope:harmonic-scope"
  "AcousticField:acoustic-field"
  "OrbitalClock:orbital-clock"
  "ResonantSwarm:resonant-swarm"
)

exports=(
  sketch_init
  sketch_render
  sketch_audio
  sketch_pulse
  sketch_reset
  cinch_alloc
)
export_args=()
for sym in "${exports[@]}"; do
  export_args+=("--export=$sym")
done

for entry in "${sketches[@]}"; do
  mod="${entry%%:*}"
  slug="${entry##*:}"
  echo "[playground] compiling $mod.cinch -> $slug.wasm"
  cp "$src_dir/$mod.cinch" "$scratch/$mod.cinch"
  "$cinch" emit-ir --target wasm32-unknown-unknown "$scratch/$mod.cinch" -o "$scratch/$slug.ll"
  "$clang" --target=wasm32-unknown-unknown -O2 -c "$scratch/$slug.ll" -o "$scratch/$slug.o"
  "$linker" --no-entry --export-memory --allow-undefined --strip-all \
    "${export_args[@]}" \
    "$scratch/$slug.o" "$runtime_lib" \
    -o "$out_dir/$slug.wasm"
  ls -lh "$out_dir/$slug.wasm"
done

echo "[playground] compiling SubtractiveSynth.cinch -> subtractive-synth.wasm"
cp "$src_dir/SubtractiveSynth.cinch" "$scratch/SubtractiveSynth.cinch"
"$cinch" emit-ir --target wasm32-unknown-unknown "$scratch/SubtractiveSynth.cinch" -o "$scratch/subtractive-synth.ll"
"$clang" --target=wasm32-unknown-unknown -O2 -c "$scratch/subtractive-synth.ll" -o "$scratch/subtractive-synth.o"
synth_exports=(
  synth_init
  synth_set_param
  synth_note_on
  synth_note_off
  synth_all_notes_off
  synth_audio
  synth_render
  synth_active_voices
  cinch_alloc
)
synth_export_args=()
for sym in "${synth_exports[@]}"; do
  synth_export_args+=("--export=$sym")
done
"$linker" --no-entry --export-memory --allow-undefined --strip-all \
  "${synth_export_args[@]}" \
  "$scratch/subtractive-synth.o" "$runtime_lib" \
  -o "$out_dir/subtractive-synth.wasm"
chmod 644 "$out_dir"/*.wasm
ls -lh "$out_dir/subtractive-synth.wasm"
echo "[playground] all sketches and subtractive synth built cleanly."
