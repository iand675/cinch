# Platform experiments

The report in [platform-costs.md](../../platform-costs.md) describes the hypotheses and limitations. All paths below start here. Data are from Cinch revision `d548c660242e2a81795b11788405c56d9da04403`. These exploratory probes do not install prices.

## Inspect the saved summaries

The `data` and `repeat` directories contain aggregate CPU and wall times from the two sessions. Recompute the transfer comparison with `python3 repeat.py data repeat`. The raw batches, LLVM IR and assembly are excluded from this documentation change. To regenerate them on a new machine, run the probes below on the pinned checkout. Use Python 3.10+ and LLVM 20.1.8.

The scheduler extracts the final unrolled hot loop from each captured x86-64 export or its tail call. Inspect any new assembly before relying on this assumption. It runs llvm-mca on each block 1,000 times and normalizes by scalar multiplies. Scaling to the observed single-chain time is a shape comparison against this guest only. Skylake and Alder Lake are alternative scheduling models of identical machine code. Neither was timed here.

## Collect new samples

Run from the Cinch tree with a matching Rust seed, release runtime, LLVM on PATH, GNU binutils, Python, glibc and util-linux. Use absolute paths for both variables. Pick an allowed logical CPU. The native driver requires x86-64 Linux, 64-byte lines, 4 KiB base pages and a pipe capacity of at least 4 KiB. It aborts on unexpected sizes, short transfers or check failures. The output path must be new.

```sh
export CINCH=/absolute/path/to/cinch RUNTIME=/absolute/path/to/libcinchruntime.a
./run.sh /tmp/cinch-measurements 2
for t in aarch64-unknown-linux-gnu riscv64-unknown-linux-gnu wasm32-unknown-unknown; do
  ./cross.sh "$t" /tmp/cinch-objects
done
```

The cross script needs only the compiler and LLVM toolchain plus file and sha256sum. The cross script reports object fingerprints only. The native object disassembly is in `workers.asm`. The separately generated clang assembly is in `workers.s`. The cache rows in `data/environment.txt` give level, type, size, ways, line bytes and shared CPU list as reported by the VM.

## Units and sampling

Each CSV row reports elapsed thread CPU and monotonic wall nanoseconds for a batch. Divide by operations. One operation means a scalar recurrence step, one 8-byte load, one pointer advance, one raw getpid or one complete 4 KiB transfer. The argument means chain count, byte stride, offset within a line, or write count per transfer respectively. Span is the allocated byte range for memory tests. A sparse traversal touches only a subset. Warm-up batches are discarded. The three seeds shuffle orders and pointer permutations. Round numbers index batches, not independent hosts.

Each arithmetic worker is checked against an unsigned reference for 29 iterations, with results consumed in the timed loop. Memory is pre-touched. The randomized cycles are rebuilt immediately before each measurement, so their starting cache state is not controlled cold. The stride and split tests check sums. The pipe test compares the final payload after each batch, outside the timer. The null device simply discards data. No PMU counters, disk or network timing enter this experiment. A VM, clock changes, compiler transformations and differing loop overheads limit attribution. Repeat in independent sessions on dedicated machines before using any numbers for tuning.

## Repeat session

Run the native driver in a second fresh directory with the same CPU and environment. Use `python3 repeat.py FIRST SECOND` with the two output directories to evaluate the first session's predictions against the second. The stored `repeat/transfer.txt` gives the original comparison.
