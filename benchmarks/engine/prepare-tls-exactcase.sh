#!/usr/bin/env bash
# Preserve both frozen crypto/dispatch/timed IR arms, changing only main's warmup.
set -euo pipefail
if [[ $# != 2 ]]; then
  echo "usage: bash $0 ORIGINAL_FROZEN_DIRECTORY NEW_ARTIFACT_DIRECTORY" >&2
  exit 2
fi
input="$(cd "$1" && pwd)"
mkdir "$2"
out="$(cd "$2" && pwd)"
script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# Authenticate the immutable inputs before constructing a new measurement arm.
jq -r '[.source,{path:.baseline.ir_path,sha256:.baseline.ir_sha256},
  {path:.intrinsic.ir_path,sha256:.intrinsic.ir_sha256},
  {path:.matched_native_link.runtime_path,sha256:.matched_native_link.runtime_sha256}]
  |.[]|"\(.sha256)  \(.path)"' "$input/manifest.json" > "$out/input.sha256"
(cd "$input" && shasum -a 256 -c "$out/input.sha256") > "$out/input-hash-check.txt"
# The source fixture differs only in the two untimed, disjoint nonce ranges.
awk '/    let _ = cycle-records key addr 1 8 0 in/ {
  print "    -- Two sustained untimed runs; their nonce ranges exclude the timed 100..611."
  print "    let _ = cycle-records key addr 1000000 8192 0 in"
  print "    let _ = cycle-records key addr 2000000 8192 0 in"; n++; next
} {print} END {if(n!=1) exit 1}' "$input/Main.cinch" > "$out/Main.cinch"
cmp "$script_dir/tls-exactcase.cinch" "$out/Main.cinch"
for ir in asm-baseline.ll llvm-intrinsic.ll; do
  awk '
    /^define i64 @"Main.main"/ {inmain=1}
    inmain && /^  %t91 = trunc i64 8 to i32$/ {
      print "  %t91 = trunc i64 8192 to i32"; n++; next
    }
    inmain && /^  %t92 = call i64 @"Main.cycle-records"/ {
      if($0!="  %t92 = call i64 @\"Main.cycle-records\"({ i64, i64 } %t89, i64 %t90, i64 1, i32 %t91, i64 0)") exit 1
      print "  %t92 = call i64 @\"Main.cycle-records\"({ i64, i64 } %t89, i64 %t90, i64 1000000, i32 %t91, i64 0)"
      print "  %tls_warmup_second = call i64 @\"Main.cycle-records\"({ i64, i64 } %t89, i64 %t90, i64 2000000, i32 %t91, i64 0)"
      n++; next
    }
    /^}/ {inmain=0}
    {print}
    END {if(n!=2) exit 1}
  ' "$input/$ir" > "$out/$ir"
  # Every crypto, dispatch, and timed workload function remains byte-identical.
  cmp <(awk '/^define i64 @"Main.main"/ {skip=1} !skip {print} skip && /^}/ {skip=0}' "$input/$ir") \
      <(awk '/^define i64 @"Main.main"/ {skip=1} !skip {print} skip && /^}/ {skip=0}' "$out/$ir")
done
clang=/usr/bin/clang
"$clang" --version > "$out/clang-version.txt"
"$clang" -O3 "$out/asm-baseline.ll" "$input/libcinchruntime.a" -liconv -lresolv -o "$out/asm-clang-matched"
"$clang" -O3 "$out/llvm-intrinsic.ll" "$input/libcinchruntime.a" -liconv -lresolv -o "$out/intrinsic-clang-matched"
"$clang" -O3 "$out/asm-baseline.ll" "$input/layout-control.o" "$input/libcinchruntime.a" -liconv -lresolv -o "$out/asm-layout-control"
sha() { shasum -a 256 "$1" | awk '{print $1}'; }
jq --arg input "$input" --arg source "$(sha "$out/Main.cinch")" \
   --arg base_ir "$(sha "$out/asm-baseline.ll")" --arg candidate_ir "$(sha "$out/llvm-intrinsic.ll")" \
   --arg baseline "$(sha "$out/asm-clang-matched")" --arg candidate "$(sha "$out/intrinsic-clang-matched")" \
   --arg control "$(sha "$out/asm-layout-control")" --arg clang "$(sha "$clang")" \
   --arg layout "$(sha "$input/layout-control.o")" '
  .purpose="Matched sustained untimed warmup; fixed timed workload unchanged"
  | .source={path:"Main.cinch",sha256:$source}
  | .workload.warmup_cycles=16384
  | .workload.warmup_runs=[{first_nonce:1000000,cycles:8192},{first_nonce:2000000,cycles:8192}]
  | .baseline.ir_sha256=$base_ir | .intrinsic.ir_sha256=$candidate_ir
  | .intrinsic.compiler_path=($input+"/cinch-intrinsic")
  | .matched_native_link.baseline_sha256=$baseline
  | .matched_native_link.candidate_sha256=$candidate
  | .matched_native_link.inert_layout_control_sha256=$control
  | .matched_native_link.clang_sha256=$clang
  | .baseline.path=($input+"/asm-baseline")
  | .intrinsic.path=($input+"/llvm-intrinsic")
  | .matched_native_link.runtime_path=($input+"/libcinchruntime.a")
  | .matched_native_link.flags="-O3 -liconv -lresolv"
  | .warmup_provenance={original_frozen_directory:$input,
      method:"Exact Main.main warmup-only IR transformation plus matching source; no frontend rerun. All other IR function bytes unchanged. Original missing baseline frontend digest remains missing.",
      layout_control_object:($input+"/layout-control.o"),layout_control_object_sha256:$layout}
  | .timing_status="Not yet measured with sustained warmup"' "$input/manifest.json" > "$out/manifest.json"
