# Compiler scaling

The baseline is `32ec95d4`. Two compilers participate in a bootstrap. The Rust
seed produces Stage 1. Stage 1 then compiles the Cinch implementation, and
Stage 2 repeats that build. The bootstrap pins its Rust sources independently
of this checkout. Optimizations in `seed/src` affect a locally built Rust
compiler immediately and require a future pin update to affect the ladder.

## Measured results

Both Stage 2 binaries were compiled by the same Stage 1 executable, with
identical base package and runtime hashes, four LLVM shards and no PGO.
Each time below is the median of five uninstrumented runs in milliseconds,
alternating order. CPU time includes parallel workers. Allocation totals
come from a separate run. All instrumented runs reported zero leaks.
The generated source modules produced byte-identical packed interfaces
or LLVM IR for each respective emission test.

| Workload | Wall before | Wall after | CPU before | CPU after | Allocated MB before | Allocated MB after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Check 256 functions | 139.0 | 112.8 | 213.7 | 181.4 | 59.09 | 59.11 |
| Check 512 functions | 259.2 | 227.6 | 394.4 | 374.1 | 119.13 | 119.17 |
| Check 1,024 functions | 753.7 | 535.3 | 999.7 | 845.7 | 240.38 | 240.47 |
| Export 256 functions | 188.1 | 187.3 | 261.5 | 263.5 | 85.10 | 84.58 |
| Export 512 functions | 396.2 | 373.6 | 549.7 | 505.8 | 172.86 | 170.30 |
| Export 1,024 functions | 814.6 | 755.3 | 1,084.2 | 1,040.5 | 354.49 | 343.16 |
| Emit IR for 256 data types | 291.5 | 248.4 | 323.3 | 296.3 | 129.78 | 129.77 |
| Export a record with 67,108,865 array elements | 27.5 | 10.6 | 25.5 | 7.2 | 0.65 | 0.65 |

The largest generated check took 29% less wall time. Allocated bytes on
that check rose by 0.04%. For the largest export, allocation fell by
11.3 MB while peak live storage increased by about 23 kB. Small changes,
especially on short inputs, can fall within scheduling noise.

In one uninstrumented check of the original compiler source bundle, wall
time fell from 81.90 s to 72.19 s and CPU time from 124.71 s to 113.67 s.
This is one before-and-after pair, with the original first, and may include
cache and scheduling effects. A separate instrumented check of the same
source with the same base interfaces gave a more modest memory result. Total allocation fell from 36.205 GB to
35.996 GB, about 209 MB or 0.58%. Allocation count fell from 1,275,645,507
to 1,261,080,418. Peak live storage stayed at 668 MB. These are runtime
allocator counters, separate from process RSS. Both runs reported zero
leaks.

## Verification

* The bootstrap passed the stage smokes, byte comparison of Stage 2 and
  Stage 3 executables, LLVM IR and interfaces, interface self-check and
  changed-source probe. Both executables had SHA-256 digest
  `7c4ae098315397998a459b9c17da64a6f3472010a4ee0f6e874da47312a58ccf`.
* All 418 Rust library tests passed. The Rust and Stage 3 frontends passed
  all 34 tests in `alloc_fip_bounded`, `unboxed_ptr` and `tail_calls`.
  Aggregate ABI tests retain direct constructor calls and additionally
  supply arguments through non-inlined helpers, keeping unspecialized
  entry points observable even when partial evaluation creates scalar
  workers. Their original signature checks remain in place.
* The broader Rust runs still failed 9 of 53 tests in `simplify`, 2 of 23
  in `core_output`, and 3 of 11 in `laws`. The same test names failed on
  the unmodified baseline. The failures include optimizer tick and shape
  expectations, golden dumps and law checking. No expected outputs were
  regenerated.

## Self-hosted compiler

| Path | Previous cost | Change and remaining cost |
| --- | --- | --- |
| Global binding lookup in `Cinch.Infer` | After finding a name's ordinal, a second balanced tree required a branch and pointer chase at each level. The tree contained another internal node per split. | Freeze the binding references in ordinal order in an immutable array once per body context. The second lookup is a bounds-checked array read. Name lookup and local shadowing still run first. |
| Allocation and value checks in `Cinch.ValueRules` | Four declaration searches per definition and additional searches per annotated call. Most declarations contain no applicable hint. | One scan per declaration snapshot builds a sparse table. Check a definition by name and a callee by its dotted suffixes. The prelude's hash map uses an ordered index over hashes, so lookup still involves tree operations. |
| Interface generation in `Cinch.Export` and `Cinch.ExportNominal` | Repeated constructor, annotation and opaque declaration searches for each exported name. Insertion sorting extracted JSON keys repeatedly and copied list prefixes. | Build the indexes once for a batch. Key the rows once and merge-sort in O(r log r) comparisons for r rows. A batch with no safety hints skips the assertion walk. Some smaller incremental row builders still insert individually. |
| Fixed array and record layout | Computing a remainder by subtracting alignment a from offset n took up to floor(n/a) recursive calls. One 64 MiB field could trigger millions of steps. | Use Nat remainder and share alignment rounding in `Cinch.Layout`. Zero and unit alignment bypass division. Work depends on integer width and the number of fields. |

### Invariants

* Registration remains mutable in the sense that it can acquire more names.
  Its temporary trie is separate from the frozen array. Only the references
  are contiguous. The binding payloads and syntax trees are still heap objects.
* Allocation checking and export use the same hint parser. The first matching
  bound wins across qualified spellings, using its declaration ordinal.
  A zero bound alone does not grant the guarantees of `fip` or `no-alloc`.
* The old sort inserted after equal keys while consuming rows from the right.
  Feeding the stable sort reversed rows preserves that order. String sets
  remove duplicates. The opaque index preserves the first declaration and
  the first identity error, including successful lookups before the error.
* The array layout test checks both an interior alignment gap and tail padding,
  without allocating a 64 MiB program value. The wide module test crosses
  the registration threshold and verifies names, facts and local shadowing.

### Backend layout lookup

While a Stage 1 compiler was emitting the original compiler's IR, 379 of
720 sampled thread stacks contained `Cinch.Layout.data-for`. This was a
short interval in worker generation. It does not measure total compilation
time. Looking up the layout of a type traversed the declaration list even
for a miss, including the common case of deciding whether an ordinary word
is a value aggregate. The backend already indexes these declarations by
name. Size and alignment classification and field-path resolution now use
that index. The index is constructed from the tail first, preserving the
first occurrence of each name, and the original list still controls emission
order. A separate benchmark emits LLVM IR for workers taking distinct
nominal types and requires identical output bytes.

## Rust seed

### Product parameter specialization

Sampling a live Stage 1 build repeatedly found `has_matching_ctor_call`.
In one 120-sample window, 102 instruction pointers were in that function
and 16 in child enumeration. This describes the sampled optimizer interval,
not the fraction of total compile time.

For C candidates and N Core nodes, the earlier pass could visit O(C × N)
nodes and repeat the process for rewrites. The new pass indexes candidates
by global identity, marks matching saturated calls in a single walk, emits
workers in definition order, and rewrites all eligible calls in a second
walk. The same predicate checks arity, tag, field count and layout in both
walks. Traversal includes application heads. Read-only enumeration uses
the existing callback visitor directly. Moving fields avoids deep copies of
nested calls. Worker generation retains its existing cost for binder renaming.

A generated chain of 1,024 single-argument functions destructuring a pair
produced byte-identical LLVM IR before and after the change. Median time
between `optimization.begin` and `optimization.end` fell from 1.705 s to
0.525 s across three runs per binary. The measurements used debug builds,
jemalloc, and `CINCH_TRACE_DRIVER_PHASES=1` on Linux x86-64. Other jobs
shared the machine. Checking and loading the prelude dominate this small
end-to-end workload, so this measurement applies to the optimization phase.

### Staging inputs

A jemalloc cumulative allocation profile of the pinned seed checking
`Cinch.Layout` and its dependencies attributed about 28% of sampled
allocations to stacks containing `fold_constant`. About 25% included
cloning module fixity tables. These categories overlap. Previously the
checker copied its staging configuration for each evaluation, then the
interpreter copied the fixity tables and replay inputs again.

A checker now holds a shared handle to immutable settings and each evaluator
borrows them. Step budgets, generated declarations, captured inputs and
child process cleanup remain per evaluation. With 32 imported modules and
256 closed list literals, median jemalloc allocation requests fell from
10.66 million to 8.98 million over three runs per build. These are allocator
requests, not live bytes, resident memory or measured hardware cache misses.

### Rewrite matching

The Core driver used to construct a set of pattern holes for every rule at
every visited node. A later CPU sample showed both the rule matcher and hash
table allocation in the driving phase. The optimizer now builds one hole set
per rule for the entire program. It keeps rule order, fuel, and the per-match
substitution environment unchanged. Primitive folding also borrows constructor
identities directly from the optimization context.

### Tail calls and representation boundaries

A length-n chain ending at a non-tail callee could require n scans of the
remaining graph. The backend now numbers functions, counts outgoing edges
and propagates removals through reverse edges in O(vertices + edges) time
after graph construction. Unknown tail calls contribute a permanent edge.
Cycles, duplicate edges and callers of cycles have direct regression coverage.

Two assumptions about calling conventions surfaced while testing. A tail
apply stub must decode wide values exactly as the regular apply stub does.
A scalar tail entry cannot also define a function with an aggregate return
buffer. Similarly, a product worker that only records word classes cannot
replace a function with value-layout parameters, fields or results. The
backend now excludes these cases from the respective scalar paths.

## Reproduction

The measurements used Linux x86-64, LLVM 20.1.8 and the repository's
pinned seed and base source revisions. The pinned seed still has the old
worker search. It spent more than nine minutes in optimization before the
first build was stopped. With inlining and argument specialization disabled,
Clang 20 rejected a required tail call in `Cinch.BenchRunner.eval-filter-expr`
at `-O2`. Stage 1 linked at `-O0` with byte-identical input IR. The flags
below affect the seed build of Stage 1 only. Stages 2 and 3 use `-O2`.

```sh
ulimit -s 262144
CINCH_SEED_FLAGS='--no-inline --no-specialise-arguments --opt-level 0' \
  tooling/bootstrap.sh check --no-pgo -j 4
```

The base object root list includes `Data.HashMap.hash-map-is-empty` with
two object classes for the safety table. Rebuild the base artifact if using
one produced without that specialization.

Use two builds with matching target, allocator and optimization settings.
For Stage 2 comparison build the old and new sources with the same Stage 1
binary, base package and compiler flags. Run on an idle host when measuring
timings. The script alternates execution order, records median wall and
child CPU time, and checks allocations and leaks outside the timed runs.
It rejects mismatched packed interface and LLVM IR bytes.

```sh
python3 tooling/bench_compiler_scaling.py old/cinch new/cinch --samples 5
python3 tooling/bench_compiler_scaling.py --write-seed-inputs /tmp/cinch-seed-probes
```

For the compiler-source check, use one fixed baseline bundle for both
binaries. Set `BASELINE` to the original Stage 2 output directory and
`COMPILER` to each executable in turn. Run in separate scratch directories.
For the allocation run set `CINCH_ALLOC_STATS=1` and `CINCH_LEAK_CHECK=1`.

```sh
CINCH_HEAP_LIMIT=2G "$COMPILER" --check --interfaces "$BASELINE/base.cpk" \
  "$BASELINE/compiler.cinch" out
```

With `SEED` set to the absolute path of each Rust compiler, run the following
from the generated directory. Compare emitted IR with `cmp`. The two
`optimization` timestamps in the trace give the duration of that phase.
On Linux with jemalloc, read the first `total` row's `nrequests` column
for the allocator comparison.

```sh
(cd workers && CINCH_TRACE_DRIVER_PHASES=1 "$SEED" emit-ir Main.cinch -o worker.ll)
(cd folds && LD_PRELOAD=libjemalloc.so.2 MALLOC_CONF=stats_print:true "$SEED" check Main.cinch)
```

## Remaining costs

The two largest modules during a traced pinned-seed check were
`Cinch.Infer` and `Cinch.RuntimeIr`. Those timings measure the Rust compiler
processing their source. They do not identify which functions in the resulting
compiler take the most time. Measuring the self-hosted compiler separately
is important before splitting more modules or changing representation again.

A second worker-generation sample after indexing found `csr-plan-depth`
on 364 of 595 runnable thread stacks. The windows are samples of different
parts of the build, so their percentages cannot establish a speedup.
This pass decides whether the callee can return a two-constructor sum in
registers. It follows calls with a depth budget of four and examines branch
leaves. Several consumers request the same kind of plan. Branching means
the depth limit alone does not bound work to four lookups.

Before introducing a cache, count repeated requests by definition, class
vector, remaining depth and representation context. A plan derived with
less depth can fail even when a deeper analysis succeeds. If the hit rate
justifies retention, keep results local to an immutable compilation
snapshot and test both successful and negative plans against emitted IR.

Other candidates are temporary vectors in mutable Core visitors and
repeated type-family reduction during word classification. To isolate
locality from algorithmic effects, compare hardware cache misses and
instructions for the binding change alone on a host with performance
counters available.
