# Cinch Engine: HTTP and TLS Performance Evidence

## Scope and status

These are parser, codec, lookup, and cryptographic microbenchmarks, not measured
whole-server request throughput. There is no demonstrated world record or
apples-to-apples victory over H2O, picohttpparser, http.zig, or another server.
Comparing an in-memory parser's operations/second to a complete server's
requests/second is invalid: socket I/O, scheduling, response generation, TLS,
backpressure, and client load are different workloads.

Historical zero-allocation, leak, and static-audit results below apply to their
recorded fixtures, not every reachable function, CPU tier, or current revision.
The Linux/io_uring performance campaign remains explicitly deferred.

## Historical measurements

The original Wave 1-6 report used an Apple M5 Max, macOS 27.2.1, and `-O3`.
Its portable TLS/QUIC measurements (about 51 MB/s) predate runtime hardware
multiversioning and are not the current hardware-path throughput.

The recovered 2026-11-30 benchmark-correction lane landed as `271a9a43190a`.
It makes the CRLF scan input data-dependent to prevent LICM hoisting and keeps
the AES/GHASH stitched kernels. Its final warm report and parity run recorded:

| Workload | Historical measurement | Interpretation |
| --- | ---: | --- |
| CRLF scan | 77.14 GB/s warm report; 96.59 GB/s auto parity run | Corrected in-memory scan, not socket bandwidth |
| HTTP/1.1 request parser | 6.37 GB/s (28.82 M parses/s) | 221-byte parser fixture, not server requests/s |
| HTTP/1.1 response parser | 6.46 GB/s | In-memory parser fixture |
| HTTP/1.1 request serializer | 2.31 GB/s | In-memory serialization fixture |
| TLS AES-128-GCM seal + open | 8.19 GB/s warm report; 7.43 GB/s auto parity run | Combined plaintext bytes sealed and opened, not network throughput |
| QUIC varints + 1-RTT protection | 5.51 GB/s warm report; 6.25 GB/s auto parity run | Packet codec/crypto fixture, not live QUIC throughput |

Those runs reported `allocs=0`, `atomic_rc=0`, and a clean leak check.
The parity run reported host load averages around 20.27. These are historical
observations, not newly reproduced performance acceptance. The commit subject
claims `>=9.2 GB/s`, but these final measurements do **not** establish that
threshold. The separately controlled frozen-cohort acceptance is recorded below.

## Fresh recovery diagnostic (2026-11-30)

A scaled native `-O3` probe ran five batches of 512 TLS 1.3 AES-128-GCM
16 KiB seal/open cycles, or 16,777,216 plaintext bytes per batch. Times were
2,169,583; 2,148,250; 2,147,250; 2,138,708; and 2,160,416 ns.
The median is 7.81 GB/s, with identical checksums, `allocs=0`, `atomic_rc=0`,
and `cinch-leak: live=0 immortal=0 leaked=0`. Host load was 29.61.
This small loaded-host diagnostic is not a controlled throughput certification.

The emitted ARM64 hardware `gcm-{seal,open}128-x16-loop-eor3$mv_hw_11`
loops had no vector stack spills or direct `BL` calls. Their frame-pointer/LR
save and restore are not data-register spills. Removing more vector spills
from these loops therefore does not explain the missing throughput.

A same-input `clang -O3 -march=armv8-a+crypto` round-chain experiment identified
a concrete optimization avenue:

| Ten-round AES implementation | Instructions | EOR | AESE | AESMC |
| --- | ---: | ---: | ---: | ---: |
| Current opaque inline-assembly round style | 38 | 11 | 10 | 9 |
| Equivalent compiler-visible crypto intrinsics | 27 | 1 | 10 | 9 |

The recovery cutover uses compiler-visible ARM AES intrinsics in `Prim.Wide`,
with matching seed and self-hosted verifier semantics and LLVM declarations.
AESE applies its key XOR before SubBytes/ShiftRows; AESMC is modeled with exact
GF(2^8) bit-vector operations. Strict LRAT checks cover old/new equivalence
and reject the wrong key ordering, without adding an opaque-function axiom.
The focused test also compares 192 native results against FIPS semantics and
executes a hardware AES fixture through the selected frontend.

In the actual Cinch `-O3` stitched seal and open loops, each 256-byte iteration
changes from 908 instructions / 259 EORs to 764 instructions / 115 EORs.
Both arms retain 72 FMOVs, 86 loads, zero vector stack spills, and zero direct
BL calls. The actual Cinch self-hosted verifier executable passed equivalence
and key-order rejection with a kernel-cert receipt and `leaked=0`.

## Controlled frozen-cohort acceptance (2026-11-30)

The final acknowledged quiet window measured **11.8742 decimal GB/s** median
for the actual 16 KiB TLS AES-128-GCM record seal + open workload. All 30
candidate batches exceeded 9.2 GB/s, including the slowest at 10.4762 GB/s.
This certifies this frozen native cohort, not network throughput, Linux/x86
execution, a world record, or the final combined compiler/Stage 3 integration.

| Matched native arm | Median ns | Min-max ns | Median GB/s | Min-max GB/s |
| --- | ---: | ---: | ---: | ---: |
| Original opaque AES assembly | 1,778,667 | 1,698,708-2,702,000 | 9.4325 | 6.2092-9.8765 |
| Compiler-visible AES intrinsics | 1,412,917 | 1,306,917-1,601,459 | **11.8742** | **10.4762-12.8372** |
| Original assembly + inert 96-byte layout control | 1,711,437.5 | 1,653,791-1,765,000 | 9.8030 | 9.5055-10.1447 |

Each arm ran six times in balanced, reversed/interleaved order, with five
512-cycle batches per process. Each batch counts exactly
`512 * (16384 seal + 16384 open) = 16777216` plaintext bytes;
decimal GB/s is `16777216 / elapsed_ns`. Every batch had checksum
`17723909719233265664`, hot `allocs=0` and `atomic_rc=0`; every process
exited zero with `cinch-leak: live=0 immortal=0 leaked=0`.
The candidate median exceeds the layout control by 21.13%, versus the
control's 3.93% displacement from the baseline.

The host was an Apple M5 Max, 18 cores, Darwin 27.2.0, on AC power.
Root coordinated acknowledgements from all known competing compiler workers
before granting the finite window. Load averages moved from
`10.78 10.79 20.65` to `10.59 10.75 20.47`; this is not a claim that every
unrelated user process stopped. `CINCH_BUILD_SLOTS` was unset (default 6).
`CINCH_CPU_FEATURES` was unset, with AES/PMULL/SHA3 advertised. A separate
probe linked to the identical archived runtime returned auto mask `196735`,
satisfying the actual emitted `0x11` AES/SHA3 specialization guard.
No forced feature mask, priority boost, or privileged tuning was used.

The first granted quiet campaign is retained as a **failure**, not discarded:
its eight-cycle warmup produced candidate median 4.7416 GB/s, baseline
3.8307 GB/s and layout control 4.1051 GB/s. Within-process candidate samples
fell from 5.475 ms to 3.020 ms. A matched changed-control diagnostic showed
that two sustained untimed 8,192-cycle runs removed most of this settling
ramp. Their nonce ranges start at 1,000,000 and 2,000,000, disjoint from
the measured 100-611 range. No warmup bytes enter the metric.

Both original frozen IR arms received only that `Main.main` warmup change,
with a matching `tls-exactcase.cinch` source fixture. Independent byte
comparisons retained every other IR function, declaration and global,
including all crypto, dispatch and timed workload bodies. All three native
arms were freshly built with the same `/usr/bin/clang -O3`, shared runtime
archive, and original inert control object. The original baseline Cinch
frontend digest remains **unknown**; this is an explicitly preserved-IR
measurement repair, not a fresh baseline frontend build.

The unchanged candidate also passed real seal/open checks with safe feature
masks `0`, `1`, `16`, `17` and `3`, retaining the same checksum and zero
allocation/RC/leak faults. These are native ARM/macOS tier checks, not
unsupported-platform fallback claims. Whole-process user/system time,
wall time, context switches, every batch, hashes, failed-window history and
provenance are retained in
[`tls-exactcase-2026-11-30.json`](tls-exactcase-2026-11-30.json).

Production AES, GCM, seed semantics and Source lowering were not changed in
this performance slice. The existing intrinsic cutover and its strict LRAT,
wrong-key-order rejection and 192 native FIPS checks belong to their original
`eb7fb2f2` proof epoch; no fresh current combined-source or Stage 3 proof claim
is inferred from these timings.
The historical self-hosted source, executable and IR remain hashed, but raw
LRAT files and the 192-case native execution logs were not retained.
Compile-time legacy AES summaries are not substituted for those runtime
intrinsic/key-order receipts.

## Static audit coverage

`b29312430cea` introduced pure-Cinch `Engine.Audit` with LLVM IR allocation,
atomic-RC, indirect-call, and cold-path checks plus native Mach-O/ELF spill
decoding and negative injection tests. `1355411ec528` added ARM64 Linux ELF
mapping-symbol filtering, executable function sections, and cross-compiled
kernel tests. Historical reports recorded 185 hot IR functions in 16 modules
and 18 selected native hot symbols with zero vector spills. These selected
budgets do not establish absence of spills in every function or CPU tier.

## Reproduction and remaining acceptance

```bash
benchmarks/engine/run-suite.sh --opt-level 3 --out build/engine-bench-report.json
benchmarks/engine/compare-baseline.sh build/engine-bench-report.json
cargo test --manifest-path seed/Cargo.toml --test engine_codegen_audit -- --nocapture
cargo test --release --manifest-path seed/Cargo.toml --test prim_verify_diff arm_aes_intrinsics_preserve_key_order_and_lrat_equivalence -- --exact
```

The exact-case campaign does not require the full benchmark suite:

```bash
bash benchmarks/engine/prepare-tls-exactcase.sh "$FROZEN_INPUT" build/tls-matched
clang -O3 -Wall -Wextra -Werror benchmarks/engine/darwin-bench-observer.c -o build/tls-observer
# Set CINCH_QUIESCENT_WINDOW only after the parent has granted a quiet window.
CINCH_BENCH_OBSERVER="$PWD/build/tls-observer" \
  bash benchmarks/engine/run-tls-exactcase.sh build/tls-matched build/tls-quiet quiescent
```

The input must contain the authenticated original frozen manifest, both IR
arms, runtime archive, inert layout object and compiler provenance artifacts.
The preparation and measurement output directories must be new.

Use a pinned compiler/library pair, record CPU feature selection and host load,
and compare interleaved arms of the same workload after other compiler jobs
finish. A baseline comparison PASS checks its configured regression bounds;
it is not proof of the separate 9.2 GB/s target. Whole-server HTTP/1.1, HTTP/2,
and HTTP/3 performance claims still require comparable end-to-end workloads,
competitor configuration, and reproducible measurements.
