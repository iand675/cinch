# Specialization under dictionary budget pressure

The compiler used to spend all eight slots for a recursive function on
instance methods retained for dynamic dispatch. The live caller then took
the generic path. Prioritizing reachable calls restored specialization
without raising the limits. In this case the resulting generic executable
was byte-identical to both handwritten controls.

## Workload and baseline

Sixteen unused methods request distinct workers for one loop. The live
caller requests a seventeenth type. The control keeps those methods and
uses a handwritten loop for the live type. Both clients compute eight
million iterations of `x = x*x + 3` from zero with wrapping I64 arithmetic
and check the full result against Python. This measures a single-threaded
recurrence. It does not measure atomic throughput.

The archived baseline is Stage 3 from `23c81df50`. Its compiler source
differs from the branch point `94fa3768d` only in an atomic borrow-mask
arity guard. The candidate is Stage 3 with `8bc68d063`, using the harness
at `50b8b5253`. Both use the same provider, interfaces and runtime. See
[raw trials and hashes](pressure-samples.json).

## Results

Medians on an AMD EPYC 9V74 Linux VM with five visible CPUs and four CPUs
of quota, Clang and LLVM 20.1.8. The 21 timed runs include process startup
and teardown. Build columns use seven trials per client. Clean builds
include release IR, Clang and linking. Edits measure a resident development
IR request after changing the failure return code.

| Compiler | Client | Million steps/s | Clean (s) | Edit (ms) | Client text (bytes) | Executable (bytes) |
|---|---|---:|---:|---:|---:|---:|
| Baseline | Generic | 28.45 | 18.19 | 595 | 1,634 | 43,799,480 |
| Candidate | Generic | 147.23 | 18.68 | 644 | 482 | 43,798,864 |
| Baseline | Handwritten | 154.82 | 15.34 | 520 | 482 | 43,798,864 |
| Candidate | Handwritten | 134.24 | 20.50 | 437 | 482 | 43,798,864 |

The generic rate rose 5.18× by the ratio of medians. In release IR the
live call changed from `loop.r1` to `loop$dict0$pe0#b`. The client object
lost 1,152 bytes of executable text. The new generic and both handwritten
clients have matching text, relocations and linked executable SHA-256.
The speed differences among those three runs show timing variability.
The candidate generic vs handwritten median paired rate difference was
+1.2% with a sign-test interval of −34.0% to +20.5%.

The generic clean and edit medians both rose. Comparing each trial with
its paired baseline gave −11.5% for clean builds and +1.3% for edits.
Both intervals include zero. Ratios of medians can differ from medians of
paired ratios, especially with just seven trials. The handwritten client
took longer to build in all seven pairs, with a median paired increase of
17.2% for clean builds and 20.7% for release IR emission.

To check that slowdown, I repeated just the handwritten client's
`--emit-ir --release` command in seven fresh pairs. I reversed the compiler
order from each corresponding trial and checked that each compiler
reproduced its earlier IR byte for byte. The candidate was slower in six
pairs. Median wall time went from 13.33 to 15.48 seconds. The median
paired change was +13.1% for wall time and +12.8% for CPU time. The
recheck interval for wall time spans −35.3% to +57.3%. Treat the repeated
slowdown as an unresolved compile-time regression in this workload.
The timing covers the whole compiler invocation and cannot isolate a pass.

## Validation and reproduction

The N−1 seed bootstrap needed a convergence pass. Stages 2 and 3 matched
byte for byte and passed smokes, interface checking and the changed-source
probe. All 856 Rust seed release library tests, seven seed dictionary tests
and 21 focused Stage 3 tests passed. The converged Stage 3 build exceeded
the repository telemetry thresholds at 3,221 CPU seconds and 2.43 GiB
peak RSS. The archived baseline build on this VM recorded 3,207 CPU
seconds and 2.44 GiB. Those builds overlapped other jobs and were not
paired trials. The client benchmark ran after validation finished.

Use the [paired measurement setup](README.md#paired-measurements-on-linux)
with the two Stage 3 directories and run

```sh
python3 tooling/bench_dictionaries.py "$BASE" "$NEW" build/pressure \
    --cases pressure --count 8000000 --builds 7 --runs 21 --discard-executables
```

For the compiler-only follow-up, copy the generated `base-mono/Main.cinch`
into an empty directory for each invocation. Use absolute paths and the
order in `mono_emit_recheck.trials` in the samples file. Record elapsed
wall time and child user plus system CPU time for

```sh
"$STAGE/cinch" --emit-ir --release --interfaces "$BASE/base.cpk" \
    --objects "$BASE/base-objects.json" Main.cinch bench.ll
```
