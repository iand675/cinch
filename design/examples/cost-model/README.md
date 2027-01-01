# Reproducing the cost model pilot

[Design and interpretation](../../cost-model.md) · [Pinned repository](https://github.com/iand675/cinch/tree/d548c660242e2a81795b11788405c56d9da04403)

Use Linux with Python 3, NumPy and SciPy. The recorded run used NumPy 2.3.5, SciPy 1.17.0, Rust 1.100.0 and LLVM 20.1.8 on an AMD EPYC 9V74 x86-64 host. The timings apply to these builds. Bootstrap rustc built a development seed without debug info. The Cinch runtime used the Rust release profile. The generated user program used Clang -O2.

## Replay the comparisons

From the repository root, run the following commands. The compact input tables in `data/{selector,pinned}/medians.csv` give CPU nanoseconds per operation for each of five processes, after taking the median of 11 batches. The paired comparison fits directly on those values. The absolute model, threshold and observed winners are in each build's `replay.csv`. The archive script uses the historical byte-search JSON under `benchmarks/stdlib`.

```sh
cd design/examples/cost-model
python3 contrast.py
python3 archive.py
```

The last command regenerates `archive-predictions.csv`. Regrets are fractions. A value of −1 for `m` denotes a plain run. The two-run packet has 7 framing bytes. Algorithm IDs 0, 1 and 2 mean scalar, wide and repeat. The original raw batch files, IR and executables are excluded from this documentation change. To generate new samples and fit the absolute model, follow the procedure below.

## Rebuild on the matching repository checkout

Copy design/examples/cost-model into an unmodified checkout of the pinned revision before rebuilding. Run from the repository root with cargo, rustc, clang, opt and taskset available. Set CPU to an allowed core. The two runs normally take much less time than a cold compiler build.

```sh
work=$(mktemp -d)
export CARGO_TARGET_DIR="$work/target"
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false \
  cargo build --locked --manifest-path seed/Cargo.toml --bin cinch
cargo build --locked --release --manifest-path seed/runtime/Cargo.toml --lib
export CINCH="$CARGO_TARGET_DIR/debug/cinch"
export RUNTIME="$CARGO_TARGET_DIR/release/libcinchruntime.a"
export CPU=2
src=design/examples/cost-model
bash "$src/measure.sh" "$work/selector"
PINNED=1 bash "$src/measure.sh" "$work/pinned"
python3 "$src/validate.py" "$work/selector" "$work/selector" "$work/pinned"
python3 "$src/stability.py" "$work/selector" "$work/pinned"
```

The harness omits the cached base artifact to obtain standalone IR. The fixed version replaces the algorithm parameter with direct calls in Cinch and selects one of three exported functions from C. The exported symbols return a machine integer so a buffer never crosses the C boundary. Separate verification calls reconstruct every byte for values 0, 85, 170 and 255. Timed calls return the length. Inspect the generated IR and executable to check whether the worker calls survived. Hashes of newly built binaries may change with paths or tool versions.

This is an experimental runner for the seed frontend and the compatible runtime on the pinned checkout. Do not feed the prices to a Stage 3 build. Stage 3 needs its own calibration and fresh held-out programs.
