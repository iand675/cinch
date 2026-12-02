#!/usr/bin/env bash
# Time only the frozen 16-KiB TLS seal/open workload; never rebuild either arm.
set -euo pipefail
if [[ $# != 3 || ( $3 != diagnostic && $3 != quiescent ) ]]; then
  echo "usage: bash $0 FROZEN_DIRECTORY NEW_OUTPUT_DIRECTORY diagnostic|quiescent" >&2
  echo 'quiescent requires CINCH_QUIESCENT_WINDOW naming the parent-granted window' >&2
  exit 2
fi
frozen="$(cd "$1" && pwd)"
out="$2"
mode="$3"
if [[ $mode == quiescent && -z ${CINCH_QUIESCENT_WINDOW:-} ]]; then
  echo 'No parent-granted quiescent window recorded' >&2
  exit 2
fi
# A reused output directory could silently mix measurements from two sessions.
mkdir "$out"
out="$(cd "$out" && pwd)"
cp "$frozen/manifest.json" "$out/input-manifest.json"
jq -r '[.source, {path:.baseline.ir_path,sha256:.baseline.ir_sha256},
  {path:.intrinsic.ir_path,sha256:.intrinsic.ir_sha256},
  {path:.intrinsic.compiler_path,sha256:.intrinsic.compiler_sha256},
  {path:.matched_native_link.runtime_path,sha256:.matched_native_link.runtime_sha256},
  {path:.matched_native_link.baseline_path,sha256:.matched_native_link.baseline_sha256},
  {path:.matched_native_link.candidate_path,sha256:.matched_native_link.candidate_sha256},
  {path:.matched_native_link.inert_layout_control_path,sha256:.matched_native_link.inert_layout_control_sha256}]
  | .[] | "\(.sha256)  \(.path)"' "$out/input-manifest.json" > "$out/expected.sha256"
(cd "$frozen" && shasum -a 256 -c "$out/expected.sha256") > "$out/hash-check.txt"
{
  date -u '+%Y-%m-%dT%H:%M:%SZ'
  uname -a
  uptime
  printf 'mode=%s\nwindow=%s\nCINCH_BUILD_SLOTS=%s\n' "$mode" "${CINCH_QUIESCENT_WINDOW:-none}" "${CINCH_BUILD_SLOTS:-unset(default6)}"
  if [[ -n ${CINCH_BENCH_OBSERVER:-} ]]; then
    printf 'observer='
    shasum -a 256 "$CINCH_BENCH_OBSERVER"
  fi
  printf 'CINCH_CPU_FEATURES=unset (runtime auto; not force:)\n'
  sysctl hw.model machdep.cpu.brand_string hw.ncpu hw.optional.arm.FEAT_AES hw.optional.arm.FEAT_PMULL hw.optional.arm.FEAT_SHA3
} > "$out/host-before.txt"
printf '[]\n' > "$out/runs.json"
# Six balanced orders put each arm in each position twice, including reverse.
orders=('baseline candidate control' 'control candidate baseline'
        'candidate control baseline' 'baseline control candidate'
        'control baseline candidate' 'candidate baseline control')
round=0
for order in "${orders[@]}"; do
  round=$((round + 1))
  for arm in $order; do
    case "$arm" in
      baseline) file=asm-clang-matched ;;
      candidate) file=intrinsic-clang-matched ;;
      control) file=asm-layout-control ;;
    esac
    log="$out/round-$round-$arm.txt"
    uptime > "$log"
    set +e
    if [[ -n ${CINCH_BENCH_OBSERVER:-} ]]; then
      env -u CINCH_CPU_FEATURES CINCH_LEAK_CHECK=1 "$CINCH_BENCH_OBSERVER" run "$frozen/$file" >> "$log" 2>&1
    else
      env -u CINCH_CPU_FEATURES CINCH_LEAK_CHECK=1 "$frozen/$file" >> "$log" 2>&1
    fi
    status=$?
    set -e
    printf 'exit=%s\n' "$status" >> "$log"
    uptime >> "$log"
  done
done
echo 'TLS_TIMING_DONE'
# Parse only after the finite interleaved timing window has closed.
for round in 1 2 3 4 5 6; do
  for arm in baseline candidate control; do
    log="$out/round-$round-$arm.txt"
    status="$(awk -F= '/^exit=/ {print $2}' "$log")"
    jq -n --arg arm "$arm" --argjson round "$round" --argjson exit "$status" --rawfile raw "$log" '
      {arm:$arm,round:$round,exit:$exit,features:"auto",raw:$raw,
       batches:[$raw|split("\n")[]|select(startswith("ns="))
         | capture("^ns=(?<ns>[0-9]+) checksum=(?<checksum>[0-9]+) allocs=(?<allocs>[0-9]+) rc=(?<rc>[0-9]+)$")
         | .ns|=tonumber | .allocs|=tonumber | .rc|=tonumber
         | . + {decimal_gbps:(16777216/.ns)}]}' > "$out/run.json"
    jq -s '.[0]+[.[1]]' "$out/runs.json" "$out/run.json" > "$out/runs.next.json"
    mv "$out/runs.next.json" "$out/runs.json"
    jq -e '.exit==0 and (.batches|length)==5
      and all(.batches[]; .ns>0 and .checksum=="17723909719233265664" and .allocs==0 and .rc==0)
      and (.raw|contains("cinch-leak: live=0 immortal=0 leaked=0"))' "$out/run.json" > /dev/null
  done
done
rm "$out/run.json"
uptime > "$out/host-after.txt"
jq --arg mode "$mode" --arg window "${CINCH_QUIESCENT_WINDOW:-none}" '
  def median: sort | length as $n | if $n%2==1 then .[($n/2|floor)] else (.[($n/2)-1]+.[$n/2])/2 end;
  . as $runs | {mode:$mode,window:$window,counted_plaintext_bytes_per_batch:16777216,
    scope:"TLS AES128GCM 16384-byte record seal+open; not network throughput",
    arms:[$runs|group_by(.arm)[] | .[0].arm as $arm | [.[].batches[].ns] as $ns |
      {arm:$arm,batches:($ns|length),median_ns:($ns|median),min_ns:($ns|min),max_ns:($ns|max),
       median_decimal_gbps:(16777216/($ns|median)),
       min_decimal_gbps:(16777216/($ns|max)),max_decimal_gbps:(16777216/($ns|min))}],
    threshold_observed:([$runs[]|select(.arm=="candidate")|.batches[].ns]|median|16777216/.>=9.2),
    runs:$runs}' "$out/runs.json" > "$out/report.json"
jq '{mode,window,arms,threshold_observed}' "$out/report.json"
