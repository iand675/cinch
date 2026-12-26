# Profiling the self-hosted compiler

The [scaling measurements](compiler-scaling.md) compare normal Stage 3
and baseline executables. To attribute costs to callers, use the same
workload in two additional builds with preserved function names and frame
pointers. These instructions are for Linux x86-64, LLVM 20, GNU nm and
Python 3.9+.

[PR #409](https://github.com/iand675/cinch/pull/409) supplies the runtime
allocation recorder and differential flamegraph viewer. Its normal CPU
recorder uses Samply. On hosts that disable kernel performance events,
`tooling/profile_compiler.py` imports gperftools CPU samples into the same
viewer. It also labels runtime allocation stacks with decoded compiler
function names. The viewer runs offline. Captures contain paths and symbol
names, so keep them private.

## Prepare a fixed input

Use two builds with the same base provider. Set `old` and `new` to the
absolute directories containing their respective `compiler.ll` files.
Keep the provider files referenced by the old object manifest available.
Set `input` to the original bundle, typically the baseline build's
`build/bootstrap/stage1/compiler.cinch`. Run these Bash commands from the
repository root with gperftools' `libprofiler.so.0` installed. Fetch the
merge commit from origin if it is missing locally.

```bash
set -eu
ulimit -s 262144
work=$(mktemp -d)
mkdir "$work/pr"
git archive 4c816d18e62cb31d48f46189916c0589c2b9cd80 tooling seed/runtime |
  tar -x -C "$work/pr"
export PYTHONPATH="$PWD/tooling:$work/pr/tooling"
export CINCH_HEAP_LIMIT=2G CINCH_LEAK_CHECK=1
args=(--emit-ir-only --interfaces "$old/base.cpk"
      --objects "$old/base-objects.json" "$input")
provider=$(python3 -c 'from pathlib import Path
import sys, json
print(Path(json.loads(Path(sys.argv[1]).read_text())["object"]).parent)' \
  "$old/base-objects.json")
"$old/cinch" "${args[@]}" "$work/reference.ll"
```

## Capture CPU stacks

Give private LLVM functions internal linkage in the scratch shards to
preserve local symbols. Keep the bootstrap IR untouched. Each capture must
stay paired with its unstripped executable. The importer uses the basename
in the recorded memory map for relocation, assuming a zero-based first
load segment for PIE.

```bash
for side in before after; do
  build=$old
  if [[ $side == after ]]; then build=$new; fi
  mkdir "$work/$side"
  python3 -c 'from pathlib import Path
import sys, shard_ir
shard_ir.write_shards(Path(sys.argv[1]), Path(sys.argv[2]), 4)' \
    "$build/compiler.ll" "$work/$side"
  for ir in "$work/$side"/*.shard*.ll; do
    sed -i -e 's/^define private /define internal /' \
      -e '/^define .* {$/s/ {$/ "frame-pointer"="all" {/' "$ir"
    clang -Wno-override-module -O2 -g -fno-omit-frame-pointer \
      -c "$ir" -o "${ir%.ll}.o"
  done
  clang -O2 "$work/$side"/*.o "$provider/library.o" "$provider/libcinchruntime.a" \
    -o "$work/$side-cpu" -ldl -lpthread -lm
  CPUPROFILE="$work/$side.prof" CPUPROFILE_FREQUENCY=150 LD_PRELOAD=libprofiler.so.0 \
    "$work/$side-cpu" "${args[@]}" "$work/$side-cpu.ll"
  cmp "$work/reference.ll" "$work/$side-cpu.ll"
done
python3 tooling/profile_compiler.py cpu \
  "$work/before-cpu" "$work/before.prof" "$work/after-cpu" "$work/after.prof" \
  -o "$work/cpu.html"
```

## Capture allocations

This branch's base object still calls `cinch_utf8_validate`. The profiling
runtime at the pinned revision has the validator but lacks that entry
point. Restore the wrapper only in the extracted runtime. Link a separate
non-PIE executable so sampled return addresses can be resolved offline.

```bash
cat >> "$work/pr/seed/runtime/src/string.rs" <<'RS'

#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_utf8_validate(ptr: *const u8, len: i64) -> i64 {
    if len == 0 { return 1; }
    if len < 0 || ptr.is_null() { return 0; }
    i64::from(validate(unsafe { std::slice::from_raw_parts(ptr, len as usize) }))
}
RS
(cd "$work/pr/seed/runtime" && cargo build --locked --release)
for side in before after; do
  clang -O2 -no-pie "$work/$side"/*.o "$provider/library.o" \
    "$work/pr/seed/runtime/target/release/libcinchruntime.a" \
    -o "$work/$side-heap" -ldl -lpthread -lm
  python3 "$work/pr/tooling/cinch_profile.py" record --runtime-only \
    --heap 16000000 -o "$work/$side-profile" -- \
    "$work/$side-heap" "${args[@]}" "$work/$side-heap.ll"
  cmp "$work/reference.ll" "$work/$side-heap.ll"
done
python3 tooling/profile_compiler.py heap \
  "$work/before-heap" "$work/before-profile" "$work/after-heap" "$work/after-profile" \
  -o "$work/heap.html"
```

Open `cpu.html` and `heap.html` locally. Width shows the larger cost for
each path. Teal shows decreases and red shows increases. Filter by function
name to see its callers. Inlining and changes in call paths can move costs
between frames. The CPU profile weights samples by the nominal period and
has no task or timestamp data. Heap estimates use a random sample per
16 million bytes on average. Confirm changes with allocation counters and
timings from ordinary binaries on the same input.
