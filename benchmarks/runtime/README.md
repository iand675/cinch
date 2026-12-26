# Profiling cost and attribution

Use the [recording guide](../../reference/13-concurrency-and-runtime.md#native-execution-tracing-and-profiling) to select a mode. The measurements below are local observations from an Apple M5 Max running macOS 27.3 with rustc 1.98.1 and Samply 0.13.1. They are unsuitable as cross-platform performance thresholds.

## Measurement

Build the release runtime from a clean reference checkout and from the candidate. Pass the two archives to the same driver. The script uses Python 3.9+, Clang, Samply and one Cinch worker.

```sh
cargo build --locked --release --manifest-path seed/runtime/Cargo.toml
python3 benchmarks/runtime/measure.py "$REFERENCE/seed/runtime/target/release/libcinchruntime.a" \
    seed/runtime/target/release/libcinchruntime.a --runs 11
```

[Raw loop times](apple-m5-max.json) compare against `75424ede21ad`. Each workload has one discarded warm-up round followed by 11 interleaved rounds. The driver shuffles the six modes in each round and checks identical program results. Medians in milliseconds measure the loop inside `cinch_run_main`. Loading, startup, serialization, symbol lookup and report generation happen outside the measured interval. A small negative difference is consistent with noise.

| Mode | 100 million arithmetic steps | 6 million block allocations and frees |
| --- | ---: | ---: |
| Reference | 145.149 | 30.602 |
| Candidate disabled | 146.717 | 30.596 |
| Task trace | 146.646 | 30.211 |
| Task trace + 250 Hz CPU | 145.265 | 30.382 |
| Task trace + 64 KiB heap sampling | 146.925 | 34.980 |
| Task trace + bounded exact heap | 146.879 | 85.125 |

The arithmetic loop uses a data-dependent integer recurrence. The second loop calls the native ABI for one 8-byte payload with an 8-byte header per iteration. This isolates runtime call costs. Generated code may also allocate inline when heap profiling is off. This benchmark does not measure the cost of disabling that optimization, many-worker synchronization, or event-heavy task scheduling. Exact mode exhausted its 4,096-record budget almost immediately in this test. Most of its time here measures counting excess records. Capturing a stack for every allocation in a smaller reproducer can cost considerably more.

## End-to-end Cinch check

Compile [profile.cinch](profile.cinch) with a native compiler linked against the candidate runtime. The two workers run a 180-million-step recurrence and a 70-million-step recurrence after a 60 ms sleep. Both call the same function. The parent joins the workers.

```sh
CINCH_THREADS=2 tooling/cinch_profile.py record --rate 500 --heap exact -o example -- ./profile.exe
```

In one Stage 3 run the program took 260.17 ms elapsed. The recording held 355.61 ms of sampled CPU deltas across threads, of which 97.3% could be assigned to a single task. `Main.churn` accounted for 98.3% of the CPU total. The waiting parent and sleeping child overlapped for 61.70 ms. Selecting the first child isolated 250.44 ms of CPU. The observed heap reached 40 bytes live at peak and zero on return out of 72 bytes allocated.

As a capacity check, run the C driver with `1 20000` and heap period `16`. On this 64-bit build the 4,096 representatives account for 320,000 bytes, including 15,904 merged observations. Exact mode reports 15,904 dropped records and suppresses both snapshots.

## Flight recorder overhead

[flight.cinch](flight.cinch) runs two cooperating Stage 3 tasks on one worker. Each task repeatedly yields before doing a batch of dependent arithmetic. The program measures only the work and joins with the monotonic clock. Warm-up, file output, report conversion and optional native CPU sampling are outside this comparison.

Build the same source with the same compiler, interfaces and base objects. Link against the pristine runtime from `ae44535102eb` and the candidate archive.

```sh
for variant in reference candidate; do
    archive="$REFERENCE/seed/runtime/target/release/libcinchruntime.a"
    if test "$variant" = candidate; then archive="$PWD/seed/runtime/target/release/libcinchruntime.a"; fi
    "$STAGE3/cinch" --interfaces "$STAGE3/base.cpk" --objects "$STAGE3/base-objects.json" \
      build "$archive" "$PWD/build/$variant" "$PWD/benchmarks/runtime/flight.cinch"
done
python3 benchmarks/runtime/measure_flight.py build/reference.exe build/candidate.exe --runs 17
```

[Raw measurements](flight-apple-m5-max.json) on the same M5 Max, one discarded warm-up and 17 shuffled rounds per workload. For the before-and-after comparison, a third binary linked to the preceding recorder on the same base was supplied with `--previous build/previous.exe`. The harness requires equal checksums, exact event counts, monotonic timestamps, zero dropped events and matching task IDs, names and arguments for every retained event. Capacity was 8,192 per worker. The mixed case retained all 5,018 events. The other cases wrapped.

Times are medians in milliseconds with heap and CPU sampling off. **Disabled** uses the candidate without capture. **Armed** adds a 20 ms latency trigger to flight mode. The percentages compare the new recorder without a trigger to pristine main.

| Work per yield | Events | Reference | Previous | Disabled | Flight | Armed | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 100,000 steps | 5,018 | 355.705 | 353.801 | 353.547 | 351.716 | 354.307 | −1.12% |
| 1,000 steps | 500,018 | 376.802 | 388.423 | 376.659 | 379.971 | 379.950 | +0.84% |
| 1 step | 2,000,018 | 98.035 | 144.438 | 98.510 | 106.928 | 106.500 | +9.07% |

The stress case executes one million cooperative yields. Relative to the reference, the median added cost fell from 46.4 to 8.9 ns per yield, an 81% reduction. The mixed result is within run-to-run variation. Dense yields met the 1% median target in this run. Pure switching still exceeded it. Production impact depends on event density, contention, platform clock, selected data sources and how frequently incidents are written.

Each actual yield retains both timestamps. The scheduler caches the OS thread's writer for the duration of a scheduling loop. A full history replaces its oldest entry in place. A snapshot seals that history and the producer continues in the second bank. On Apple silicon, the recorder reads the native uptime counter and converts each timestamp to nanoseconds during export. Calibration requires a single tick bracketing the scheduler clock reading. Other targets and failed calibrations use the ordinary monotonic clock. Armed recordings use a conservative tick threshold and check the exact nanosecond interval before triggering.

To exercise a late timer, swap the two `spawn` lines in [profile.cinch](profile.cinch) so the sleeping task starts first. Compile as above, then run with `CINCH_THREADS=1` and `--flight --trigger-ms 20`. Compare the due time, the timer-ready transition and the next dispatch. Repeat with two workers to see which worker actually services the timer.

## Ownership probes

[ownership.cinch](ownership.cinch) maps over 1,000 list cells. The `unique` case transfers the only owner directly. The `shared` case checks the original input after mapping. The `joined` case skips that check but shares a branch join with the check. On this Stage 3 build both arms retain the input across the call. All three verify their results.

```sh
rt="$PWD/seed/runtime/target/release/libcinchruntime.a"
src="$PWD/benchmarks/runtime/ownership.cinch"
"$STAGE3/cinch" --interfaces "$STAGE3/base.cpk" --objects "$STAGE3/base-objects.json" \
    build "$rt" "$PWD/build/cells" "$src"
clang -O2 -fno-omit-frame-pointer build/cells.ll build/cells.library.o "$rt" -o build/plain
tooling/cinch_profile.py instrument build/cells.ll --source "$src" --reuse-only -o build/reuse
tooling/cinch_profile.py instrument build/cells.ll --source "$src" -o build/all
CINCH_THREADS=1 tooling/cinch_profile.py record --runtime-only --heap exact -o unique -- ./build/all unique
CINCH_THREADS=1 tooling/cinch_profile.py record --runtime-only --heap exact -o joined -- ./build/all joined
tooling/cinch_profile.py diff unique joined -o compare.html
python3 benchmarks/runtime/measure_ownership.py "$PREVIOUS_ARCHIVE" "$rt" \
    build/plain build/reuse build/all --runs 31
```

With 40 passes the direct call reused all 40,000 cells. Keeping the input live through the join caused 1,000 non-exclusive resets in `Main.step`, 1,000 fresh cells and 1,000 additional increments and decrements each. Exact allocation rose from 24,192 to 48,192 bytes. The entire increase was 1,000 constructor blocks with tag 1, each 16 bytes of payload and an 8-byte header. Both runs had zero live bytes on return. This is a case of transient copying. The branch join is worth inspecting even though the original list is never read again on that arm.

[Raw timings](ownership-apple-m5-max.json) on the same M5 Max use one warm-up followed by 31 shuffled rounds on one worker. All three binaries use the same application IR, optimization flags, runtime and base object. The in-program clock covers computation and result checks, excluding startup, serialization, symbol lookup and report generation. Only task tracing is enabled for the plain build. Heap and native CPU sampling are off for this comparison. Each probe run checks the exact guarded decisions. Times are medians in milliseconds.

| Workload | Plain | Reuse only | Full counters |
| --- | ---: | ---: | ---: |
| 99,999,000 reuses and 1,000 fallbacks | 111.069 | 113.927 (+2.6%) | 106.443 (−4.2%) |
| 3,000,000 fallbacks, no reuse | 47.056 | 46.579 (−1.0%) | 53.660 (+14.0%) |

The first loop accumulates counters locally before publishing them on return. Direct atomic increments per decision cost roughly 54% in an earlier 10-million-decision trial. The second workload exercises generated RC helpers on every cell. Full mode counted three million increments and three million decrements. Start with `--reuse-only` for busy paths. Worker contention and programs with few batchable loops can have different costs. Timings varied substantially. For instance, the middle half of plain runs in the first case took 101.5–118.5 ms. Small differences in either direction are inconclusive.

The same script links [profile.c](profile.c) against the preceding recorder on the same base (`PREVIOUS_ARCHIVE`, local change `828fed3fef2a`) and the candidate. Six million allocation/free pairs took 34.211 and 35.209 ms respectively with capture disabled, and 39.679 and 41.256 ms with 64 KiB sampling. This measures the incremental cost of adding block metadata to the recorder. The spread is wider than those differences. Neither comparison bounds the cost of exact tracking or of unwinding allocation stacks in arbitrary programs.

## Constructor names

Use the [offline map](../../reference/13-concurrency-and-runtime.md#application-constructors) with the ordinary executable built above. To check that generating names leaves the application unchanged, compare its checksum before and after.

```sh
shasum -a 256 build/plain > build/plain.sha256
tooling/cinch_profile.py application-map build/cells.ll --executable build/plain
CINCH_THREADS=1 tooling/cinch_profile.py record --runtime-only --heap exact -o mapped-app -- ./build/plain joined
shasum -a 256 -c build/plain.sha256
```

On macOS arm64, the plain link and the convenience link with `instrument --constructors-only` had byte-identical machine code (23,597,064 bytes of `__text`). Mapping an older capture also left the executable and raw recording byte-identical. Map generation and lookup take time in the profiler process. The application executes no extra instructions for names.

The exact `joined` run attributed 48,000 bytes to application sites and 72 bytes to precompiled library sites on macOS arm64 and Linux arm64 and x86-64. The Linux tests used Stage 3 application IR retargeted to Linux, target-specific library objects, and PIE links with and without `-rdynamic`. Both ran in a Debian arm64 VM, with QEMU user emulation for x86-64. These checks cover attribution and binary identity, with no Linux timing claims.

### Historical named allocator measurements

The earlier implementation cloned allocator helpers. Its [raw timings](constructors-apple-m5-max.json) cover the copy-heavy loop with six million list allocations, one worker, task tracing on, one discarded warm-up and 31 shuffled rounds. The program checks both the source list and transformed list on every iteration. Medians measure the computation in milliseconds. There are no ownership counters in either executable.

| Heap capture | Ordinary | Named | Change |
| --- | ---: | ---: | ---: |
| Off | 37.980 | 38.135 | +0.41% |
| One sample per 64 KiB | 47.250 | 47.381 | +0.28% |

Both differences are within run-to-run variation on this machine. The middle half of ordinary sampled runs took 45.54–62.06 ms. The former named build grew by 72 bytes on this single-constructor workload. These timings apply only to that implementation.

### Attribution checks

The [equal-shape fixture](../../seed/tests/cinch/runtime_otel/constructors.cinch) puts three constructors with tag 0 and a 16-byte payload in the same function. The exact profile charges 24 bytes each to `Main.Ticket`, `Main.Seat` and `Main.Booking`, including headers. In the ownership example, the branch join adds 1,000 `data/core.Cons` blocks at `Main.step`. The two examples exercise local and imported constructor identities.

### Precompiled library lookup

On the same machine, generating the [offline map](../../reference/13-concurrency-and-runtime.md#precompiled-library-constructors) for the pinned SoA provider took 67 seconds with a warm package inspector. Its 453,580-byte JSON file covered 7,485 call sites in 4,944 functions across 311 constructor identities. These are counts of verified sites in that provider. Compiler versions and optimization choices can change coverage.

Reprocessing the same exact `joined` recording raised named constructor bytes from 48,000 to 48,072 of 48,072. The extra 72 bytes came from two `data/string.StrBuf` blocks, one `data/core.Cons` and one `data/core.Ok` in argument handling. Total allocations stayed at 48,192 bytes. The recording, executable and linked library object were byte-identical before and after the replay. All map work runs in the profiler process.

The [packed-colour fixture](../../seed/tests/cinch/runtime_otel/packed.cinch) stores four byte channels and a sum discriminator in one word beside an I64. Exact capture counted one 24-byte `Main.Packet` including its header. Neither `Pixel` nor `Rgba` needed a separate heap cell.
