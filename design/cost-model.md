# Calibrating Cinch’s ahead-of-time cost model

**Proposed design and reproducible pilot · [Cinch d548c6602](https://github.com/iand675/cinch/commit/d548c660242e2a81795b11788405c56d9da04403)**

**Scope after [design review](planning-review.md).** The [first planner](aot-planning.md) uses direct replacements, portable comparisons and optional paired cost differences. Detailed platform curves, general search and weighted feedback are experiments. They can be adopted independently.

[Bounded planning](aot-planning.md) · [Workload feedback](profile-guided-planning.md) · [Platform costs](platform-costs.md) · [Pilot files](examples/cost-model/)

**Decision to make.** Given several implementations already known to be legal, should Cinch replace the ordinary implementation at this particular site? Estimate the difference in cost of the *whole affected region*. Keep the ordinary path when evidence is weak. The cost model never decides which programs are correct.

A model earns its place by improving over a cheap policy on new programs at acceptable build cost. Accurate predictions on its own training kernels, good average timing error and a high fraction of correct winners can all coexist with worse user performance.

## 1. What the compiler should ask

One query takes a target tuning key, a checked implementation ID, an abstract input state, a bounded description of the workload and an exit requirement. The answer carries the successor state, a central time estimate per invocation, an uncertainty class, resource counts, provenance and an optional reason to abstain.

| Input | Example | Authority |
|---|---|---|
| Facts established by checking | One live use, known length, resolved dictionary, required target features | May restrict legality. A last use alone cannot establish exclusive descendants. |
| Machine and runtime measurements | Cost of detaching 32 counted slots, latency of a dependent multiply, allocation size class | Price an already legal route. |
| Application feedback | Calls per request, joint distribution of payload length and detachment | Weight legal scenarios. Missing observations stay unknown. |
| Build policy | Size budget, planner work limit, applicable pin | Bound the work and constrain selection. A hard pin still requires replay. |

The distinction already matters on [Cinch’s target path](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/target.cinch#L1-L23). A portable binary may be tuned for a particular CPU while using only the features guaranteed by its target. Changing the tuning choice must never implicitly enable an instruction.

### What gets priced

Use a small vector of events with units. Begin with calls, elements visited, groups of lanes processed, bytes read or copied, allocation count by size class, owned references duplicated or released, and conversions. Include exit and boundary work exactly once. Track peak live storage, growth in residual nodes and object text separately. A byte is not a unit of time. A code size ceiling and a runtime objective should remain independently inspectable.

For route `r` under consistent input scenario `s`, use

```text
time(r,s) = entry(r,s) + sum over steps of price(step,state,arguments) + finish(r,s)
delta(r,s) = time(r,s) - time(incumbent,s)
benefit per request = -sum over scenarios of entries_per_request(s) × delta(r,s)
```

Use a small fixed-point format for shipped prices, e.g. signed 64-bit picoseconds with checked multiplication, addition and deterministic rounding. A cycle model needs a documented clock assumption before it can mix with a nanosecond measurement. Overflow, out-of-domain extrapolation and missing coefficients produce an unknown answer. No arbitrary callbacks, floating-point regressions, dynamic graph construction or instruction simulators in ordinary compilation.

Choose **one accounting boundary per piece of work**. A measured whole-worker price includes its internal allocations and instruction schedule. An analytic template can instead sum separately calibrated components. Never charge for both. When comparing two paths with common costs, calibrate the paired difference directly if possible. Avoid subtracting two imprecise large predictions for a tiny change.

### Transitions beat average prices

Consider three pushes against a 29-element tree tail with room for three. Let `D(29)` denote detaching this tail, including reference duplication for a counted element type. A safe private worker may ensure the tail once. In the shared scenario charge one detachment and three writes. In the exclusive scenario charge no detachment. Both end with a tail of length 32. The fourth push needs a different transition. A retained intermediate snapshot can make the next tail shared again.

The public [push implementation](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/vector.cinch#L768-L802) also ensures storage and can reuse a newly detached buffer. Model its state transitions too. Charging three detachments to the baseline incorrectly credits the alternative with two avoided copies. Relevant savings could instead be header work, branch checks and reference traffic. [The slot implementation](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/seed/runtime/src/slots.rs#L172-L248) distinguishes fresh growth, shared copying and direct reuse.

Where state depends on history, make it part of the bounded mode or return an interval. Keep the existing planner's limit on modes. Do not retain the lowest cost of one route together with the capacity or ownership of another. Dynamic evidence of sharing may influence which checked worker the compiler selects. It can never remove a required guard.

## 2. What to calibrate, in order

| Level | Procedure | Use in selection |
|---|---|---|
| A. Cinch operations and conversions | Run actual compiled workers with the same call convention, optimization level and runtime. Vary only the intended change. Include publication of a public result. | Prefer directly measured route differences when the worker and workload domain match. |
| B. Runtime events | Measure allocation and release together and separately, reference traffic, borrow versus consume, growth, copying, guard success and failure. Keep raw and counted storage separate. | Supply missing terms in new compositions. Include fixed overhead and size dependence. |
| C. Inner loops | Inspect emitted assembly and IR. Use dependency chains, independent lanes, alignment and working-set sweeps. Measure short and steady-state loops separately. | Explain crossovers, estimate a new loop shape and detect a missing term. |
| D. Instructions | Use LLVM scheduling models, llvm-mca and optional target-local exegesis or WINIC experiments. Keep operand edges, register classes and measurement conditions. | Inform priors for arithmetic kernels and diagnose outliers. Do not price a whole program by summing opcode latencies. |

A multiply-add recurrence may depend on the previous accumulator or on a previous multiplicand. The same opcode count can yield very different critical paths. A useful compute estimate for a long loop is the maximum of dependency-chain, execution-resource and bandwidth lower bounds per iteration, plus separately measured setup and tail terms. It is a bound under assumptions, not a measured wall time. Validate against complete kernels. Cache misses, branch predictability, frequency changes and allocator state can dominate it.

Use generic target priors for cross-compilation, with optional immutable overlays by microarchitecture, core class and runtime. Characterize Apple performance and efficiency cores separately when that distinction is measurable. Keep frequency and scheduling limitations visible. This pilot ran on Linux x86-64. No AArch64 cycle or performance measurement is claimed.

### A calibration run

1. **Freeze the experiment.** Record sources, compiler and provider hashes, runtime ABI and archive, target and CPU, LLVM versions, optimization flags, PGO provenance, allocator, RC mode, OS, sample unit and harness. Partition by code family and deployment class before looking at outcomes. Variants of one case stay together.
2. **Generate differential pairs.** Change one quantity at a time where possible. Measure a zero-work control and geometric sizes, with dense samples around boundaries such as 15/16/17, 31/32/33 and 63/64/65. Cross those with alias shape, raw versus counted storage, homogeneous versus mixed branches and streaming versus cache-resident data. A full Cartesian product is unnecessary. Add targeted interaction pairs where residuals justify them.
3. **Prove the measurements mean something.** Compare complete values against an independent oracle. Preserve and check snapshots. Check drops, leaks, allocation counts and observable effects in separate audited runs. Inspect reachable code for eliminated loops, unexpected calls, spills and accidentally identical candidates. A fast incorrect or optimized-away benchmark is rejected.
4. **Time without audit counters.** Warm up, alternate or randomize candidates in blocks, vary inputs, batch enough work to exceed timer resolution, isolate processes, retain raw samples and process IDs. Pin a CPU when available. Run a second workload regime to detect cache and allocator dependence. Use process-level or build-level clusters for uncertainty. Inner iterations are not independent samples.
5. **Fit offline.** Start with a transparent piecewise linear model. Fit nonnegative costs to measured event counts, with relative-error weights and bounded influence for outliers. Preserve a free signed difference when modeling a net saving. Inspect identifiability. Two features that always move together need a combined price or an additional experiment. Never infer separate causal costs from collinear counts. Split a regime only for a known discontinuity or a gain on independent validation.
6. **Quantize and replay.** Emit a small versioned artifact. Re-evaluate the exact integer scorer on all held-out cases and at every boundary. Compare floating and shipped decisions. Keep detailed sample receipts outside compiler inputs. A model change needs a reviewable diff of affected choices.

Cinch already has a [benchmark runner](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/bench-runner.cinch#L1-L26), [statistical routines](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/effect/benchmark.cinch#L1-L27), [paired stdlib measurement guidance](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/benchmarks/stdlib/README.md#L20-L45) and [reachable-code inspection](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/design/generated-code-inspection.md#L1-L21). Use them for a production calibration job. The pilot below uses a small external driver to make the calling and timing boundary explicit.

## 3. Confidence and the decision rule

Distinguish model error from timing noise. Repeating one kernel estimates noise for that kernel. It cannot reveal bias on a different program. Hold out entire shapes for a calibration margin, then hold out additional shapes and whole functions to evaluate decisions. Keep CPU families and toolchain revisions separate. A model fitted on one host is not a hardware-independent prior.

For each calibration shape, calculate the largest absolute error in log candidate-to-baseline time ratios across its legal alternatives. Sort these **per-shape** errors and take a high order statistic. Given that margin `g`, a time-only switch requires

```text
predicted_baseline > predicted_candidate × exp(g)
```

The example pilot uses the 11th of 12 sorted errors with a floor of log(1.05). Use a precomputed, conservatively rounded fixed-point ratio in the compiler. This is a conservative heuristic. Hand-selected sizes, shared workers and tiny calibration sets do not justify a probability guarantee. In particular, a margin obtained from individual calls has no verified coverage on a new composition.

For a production model, attach margins to the *decision family* and support domain. Evaluate the route chosen by search against the incumbent at the same boundary. Do not accumulate independent confidence claims across the edges of a fused route. When a new family has no transfer evidence, collect shadow predictions and keep the existing policy. A calibration miss should cause abstention. An explicit pin can still select any admitted implementation.

### Integration with the planner

* Generate one or two proposals using additive integer prices in the [bounded planner](aot-planning.md). Reprice only complete proposed routes, including conversions and finalization. An unseen size at a discontinuity is a separate regime. Avoid interpolation across a tail flush or a size-class change.
* If size is an interval, compare extrema and intervening breakpoints where a piecewise bound is valid. Otherwise retain a robust existing route. With [profile feedback](profile-guided-planning.md), keep entry counts separate from conditional transition probabilities. A detach rate measured in one implementation may not transfer to another.
* Keep the independent [residual cost ceiling](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/partial-eval/residual-cost.cinch#L1-L9) and the [worker admission checks](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/partial-eval/worker-check.cinch#L32-L49). Do not reinterpret a structural proof as evidence of elapsed time.
* For the graph experiment apply the [trial search and pricing limits](aot-planning.md). Price up to three complete routes including the incumbent. Keep the two additive search scores independent of detailed curve lookups. Reuse prepared prices for the same shape. Cache by target, policy, selected worker versions and consulted coefficient buckets, including missing buckets. Import a read-only model once per compiler session. Keep fitted data separate from user rules and from application profiles.
* If a developer requires a checked plan, skip ranking and report the model's disagreement on demand. A strict pin cannot grant permission to mutate a shared child. Keep a distinct diagnostic for unsupported target, unavailable evidence, unavailable model and insufficient gain.

The [optional workload policy](aot-planning.md) applies the ratio threshold to every feasible scenario by default. A validated workload-weighted comparison applies the threshold to weighted totals and checks a per-scenario slowdown cap separately. Never average per-scenario ratios or add together independently fitted margins. The pilots below test isolated policies. Their thresholds do not license a new family, platform or objective.

### Proposed serialized contract

```text
ModelHeader  schema, model digest, target triple, feature mask, tuning CPU,
             core class, backend revision, runtime ABI and implementation,
             allocator/RC mode, flags, training corpus digest, units
PriceRow     template ID and version, parameter regime, feature IDs,
             integer coefficients, validated input ranges, missing-data policy
MarginRow    comparison family, exit requirement, workload class,
             ratio threshold, calibration count, held-out loss, support status
Receipt      source and binary fingerprints, host conditions, commands,
             raw samples, splits, fitting code, rejected runs and reason
```

The [platform description](platform-costs.md) specializes these records. `Tune` describes the target environment in the header, including the OS, kernel class, memory geometry and scheduler when relevant. A `Curve` is a `PriceRow` with the applicable tuning fields, phase shape, units, coverage and support metadata. `Work`, `Phase`, `Stream` and `Effect` belong to checked worker summaries. Bind the summary version and lowering fingerprint to each applicable price. Keep the application profile in a separate input. Reject mismatched units and invalidate a decision on changes to any consulted bucket, including a previous miss.

Ship only the small validated header, price and margin rows. Retain the receipt with the compiler release. Calibrating on the local host is an explicit developer task. A clean cross-build never probes the build CPU implicitly. When no compatible model exists, keep current static choices and report the miss. A deterministic bootstrap must see the same model input at both stages.

## 4. How to score a policy

The primary unit is one decision on new code. Let `T(a)` denote the measured median for legal route `a` with that input. Use the same evaluation harness for all candidates.

| Metric | Definition and diagnostic value |
|---|---|
| Regret | `T(chosen) / min T(a) − 1`. A 1% miss and a 10× miss should get different weight. |
| Relative gain versus default | `1 − T(chosen) / T(default)`. Report cold and warm execution separately, and the number of cases made worse. |
| Weighted application gain | `1 − sum(entries × T(chosen)) / sum(entries × T(default))`. Weights must come from an independent deployment mix. |
| Prediction error | Median and p90 of `abs(predicted / measured − 1)` on all alternatives. Look at signed residuals by size, ownership and algorithm. |
| Coverage and risk | Fraction of sites switched, fraction within 5% of fastest, worst regression, p90 regret and abstentions. Report paired uncertainty, including inconclusive comparisons. |
| Compiler impact | Additional frontend and backend CPU, clean and incremental wall time, peak RSS, affected cache entries, text size, extra specializations and time in discovery, scoring and replay. |

The observed minimum is an optimistic comparison because it selects among noisy timings. Treat near-ties as uncertain and remeasure large losses. Equal case weighting is a diagnostic convention. It does not imply the same gain for an application with a skewed call distribution.

## 5. Independent test on archived native Cinch code

I used the repository's [corrected native byte-search measurements](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/benchmarks/stdlib/byte-search-native-O2-2026-11-16.json), [driver](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/tooling/bench_byte_search.py#L50-L84) and [measurement notes](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/benchmarks/stdlib/byte-search-notes.md#L60-L80). These are archived observations from a separate compiler and host. No rates transfer to or from the local run.

The [analysis](examples/cost-model/archive.py) learns one fixed cost and one nonnegative cost per byte visited, separately for each of three implementations and three query operations. Fit only standalone index, last and count at 17 and 4,097 bytes, with dense and sparse needles. This gives four observations per two-parameter fit. Use the actual benchmark distribution to calculate the expected distance to a match. Sparse needles alternate between two middle positions. Dense needles are at the edge or one byte in. A count visits every byte.

Hold out every standalone call at 65,537 bytes and **every combined pipeline at every size**. Predict the combined pipeline by charging the mean fixed overhead once, then summing forward search, backward search, count and another forward search for contains. This deliberately tests whether composition works. It assumes knowledge of the input pattern and prices the three implementation choices on equal terms.

| Held-out decisions | Exact fastest | Within 5% | Mean regret of the model | Always packed | Median time prediction error |
|---|---:|---:|---:|---:|---:|
| Larger standalone calls | 4 / 6 | 5 / 6 | 1.05% | 0.00% | 9.2% |
| Combined pipelines | 5 / 6 | 5 / 6 | 1.51% | 1.10% | 26.9% |
| All | 9 / 12 | 10 / 12 | 1.28% | 0.55% | 18.6% |

**Keep the packed implementation as the default on this evidence.** The model ranks many choices correctly while losing to a constant rule. Its largest miss selects scalar for a dense 17-byte pipeline, 9.1% behind the observed fastest. For sparse input at the same size, scalar actually wins. Even knowing the distribution did not resolve the composition overhead. The short dense cases were noisy in the original study. These 12 decisions cannot establish statistical superiority. [Per-case predictions](examples/cost-model/archive-predictions.csv)

A second warning comes from [Cinch’s relational probe study](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/design/relational-follow-ups.md#L67-L82). With 128 rows and colliding keys, the fused first-match strategy took 36.07 ms versus 14.03 ms for producing all indexed matches, despite reducing allocation. An allocation-only score would reward the wrong implementation. Bucket occupancy and comparisons per probe belong in that family’s model.

## 6. Fresh calibration on Cinch’s byte builder

I built the Rust seed compiler and release runtime at the pinned revision, emitted LLVM from [new Cinch source](examples/cost-model/Main.cinch) against that checkout's standard library, verified the IR and linked with Clang 20.1.8 at `-O2`. This is real Cinch code running on an AMD EPYC 9V74 Linux x86-64 host. It is **seed-generated code**. The self-hosted Stage 3 compiler is authoritative for optimization and was unavailable as a built executable. The archived native experiment above uses its own historical artifacts and does not establish parity with today's Stage 3.

### Three physical algorithms

Each worker appends `n` copies of one runtime byte to a linear [BytesBuilder](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/bytes-builder.cinch#L119-L145). All consume and return the same carrier. The caller supplies the requested final capacity. It is exact unless the builder clamps it to 16. The workload never grows, so it cannot estimate growth, sharing or heap contention.

* **Scalar** calls [push-u8](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/bytes-builder.cinch#L222-L229) once per byte.
* **Wide** replicates the byte into a 64-bit word, calls [push-u64-le](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/bytes-builder.cinch#L265-L276) for each group of eight and uses the scalar worker on the remainder.
* **Repeat**, the incumbent, uses [push-repeat](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/bytes-builder.cinch#L326-L355). It fills up to 16 bytes directly. Above that it seeds eight bytes and doubles the initialized range until done.

For a plain run, charge one entry, the total payload size and one [finish copy](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/bytes-builder.cinch#L661-L671) if the result is below the minimum capacity. For a packet, add a four-byte header, one separator and two-byte footer, approximating the header and footer as two word pushes and the separator as a scalar push. Price two separately initialized byte runs. No packet coefficient is fitted. The model has nine terms.

[The frozen cases](examples/cost-model/cases.py) include 31 single-run fitting lengths, 12 disjoint single-run margin lengths, 25 unseen single-run tests and 24 two-run packet tests. Some tests exceed the largest fit size of 1,024 to measure extrapolation risk. These are exploratory predictions. A release model would mark unsupported sizes explicitly.

### Measurement and fit

[The external C driver](examples/cost-model/run.c) checks every output position against a separate byte oracle for four byte values before timing, rebuilding the result for each requested position. During timing each call varies the byte, returns the result length across the C ABI, and consumes the buffer inside Cinch. It checks aggregate lengths. The compiler must keep both content and length observable to the caller. The measured boundary includes the C call, builder construction, writes, finish, release and harness loop. This is a fixed hot workload. It does not time the planner.

Each executable ran in five processes pinned to CPU 2. Each process randomized shape order and rotated algorithm order for two warm-ups and 11 recorded rounds. One batch contains more repetitions for smaller shapes. The clock measures thread CPU nanoseconds. Median per-call cost within a process is followed by the median across processes. There are 92 shapes × 3 choices × 11 rounds × 5 processes = 15,180 recorded batches per executable. Repeated runs share one binary and one host.

[The fit](examples/cost-model/model.py) uses nonnegative least squares on relative errors with one reweighting step reducing influence above 10% residual. The observations for fitting are 31 × 3 medians. A smooth term for total bytes is only an approximation to size classes. The prices below are *effective prices of these code paths*. A scalar push includes loop and builder costs. Its coefficient is not the latency of a byte store.

| Feature | Fitted ns | Example count |
|---|---:|---|
| Entry and common work | 41.186 | Once per result |
| Final trim | 19.006 | Logical length below 16 |
| Output byte | 0.035 | Entire output length |
| Scalar push | 2.529 | Scalar bytes plus wide remainder |
| Word push | 3.010 | Complete eight-byte groups |
| Wide setup | 1.556 | Once per wide run |
| Repeat setup | 2.474 | Once per repeat run |
| Repeat seed byte | 0.946 | All bytes up to 16, otherwise eight |
| Doubling copy | 8.022 | Above 16, ceil(log₂ n) − 3 |

The margin floor won, giving a required predicted ratio of 1.05. [Integer replay](examples/cost-model/validate.py) rounds each coefficient to picoseconds, computes integer dot products and compares ratios by cross multiplication. A separate cheap control learns a single cutoff using only the 31 fitting lengths. It chooses wide through 96 payload bytes and repeat above that. The cutoff is a retrospective comparator. It was added after the initial experiment and fitted without the held-out times.

**Worked example.** For 25 bytes, wide uses three complete words and one scalar push. Repeat seeds eight bytes and performs two doubling copies. The fitted estimates are 55.17 and 68.14 ns. With the shared selector the measured medians were 54.99 and 69.59 ns. A difference of a few bytes changes the remainder and can reverse a choice even when the total length barely changes.

### Does a price learned under dispatch survive a fixed implementation?

The calibration executable contains an algorithm selector in Cinch. That can affect code generation. I therefore generated three direct Cinch workers with [a source generator](examples/cost-model/pin.py), compiled them into a second executable and measured them with the same cases. The C harness selects the exported worker by function pointer. Each Cinch entry has a fixed algorithm. This approximates a pin without implementing new pin syntax. The test checks transfer across two calling shapes on the same host, not across unrelated libraries.

The model and threshold stayed frozen. Quantization changed zero held-out decisions on either build. Columns below report decisions on the 49 test shapes. Mean regret gives each shape equal weight. The last column instead compares the sum of per-case median times, assuming one call to every case.

| Executable and policy | Fastest | Within 5% | Mean regret | Worst regret | Lower time vs repeat |
|---|---:|---:|---:|---:|---:|
| Selector, always repeat | 27 | 30 | 6.96% | 36.03% | 0% |
| Selector, simple cutoff | 32 | 38 | 3.37% | 35.75% | 2.20% |
| Selector, best estimate | 47 | 49 | 0.05% | 1.51% | 5.00% |
| Selector, with margin | 44 | 47 | 0.33% | 6.86% | 4.79% |
| Fixed workers, always repeat | 28 | 31 | 7.14% | 35.65% | 0% |
| Fixed workers, simple cutoff | 31 | 39 | 3.30% | 36.42% | 2.38% |
| Fixed workers, best estimate | 48 | 49 | <0.01% | 0.11% | 5.13% |
| Fixed workers, with margin | 45 | 48 | 0.32% | 5.86% | 4.89% |

The fixed-worker median absolute percentage error was 1.14% across 147 predicted times. The 90th percentile was 3.63%. The single raw miss at 11 bytes cost about 0.08 ns. Only 43 of 49 shapes had the same fastest worker in all five processes. The exact-winner count therefore overstates precision.

The guard switched 17 of 49 cases. It gave up a useful win at 29 bytes, where wide took 65.03 ns and repeat 68.84 ns. A margin protects the incumbent from a speculative change. It cannot guarantee that staying put is within 5% of optimal. Replaying the same guarded choices against each validation process separately gave a 4.41–4.84% reduction in summed time versus repeat. The 4.89% in the table sums per-case medians first. Different aggregation orders need not agree. These are replay estimates using measured alternatives, **not an end-to-end application speedup**.

[Selector replay](examples/cost-model/data/selector/replay.csv) · [Fixed-worker replay](examples/cost-model/data/pinned/replay.csv) · [Prices and input hashes](examples/cost-model/data/selector/fit.json)

### Retrospective control

The [revised comparison](planning-review.md) tests a four-term direct difference on the same fit and calibration split. It recovered similar aggregate savings on this workload. Use that comparison and the cutoff as controls before adopting a full time model. This reuses the known test cases. Any new selection policy needs a fresh test set.

## 7. What to ship and what to refuse to ship

**Start with a shadow scorer** over selected Stage 3 worker choices, with no change to generated code. Begin with the existing builder and query families. For a small offline corpus, generate equivalent fixed-route variants, inspect reachable machine code and compare the predictions recorded before emission to the timings observed afterward. Freeze the artifacts before opening the held-out results. If a test family informs a revision, move it into development and reserve a new test family.

| Expansion test | Required stress cases | What it could invalidate |
|---|---|---|
| Bytes and serialization | Real serializers, variable payloads, front headroom, captured capacity, forced growth, interrupted writes | The pilot's exact final size and fixed boundary costs |
| Persistent structures | Fresh root with shared grandchildren, alias through another parameter, snapshots, 31/32/33 slots, atomic references, counted payloads | Any assumption that logical last use implies exclusive storage |
| Streams and queries | Early stop, collisions, misses, grouped lanes, expensive callbacks | Linear pricing by total input size |
| Compiler workload | Self-build, incremental edits, separately built providers, opaque imports, workers near admission caps | Site coverage, invalidation and clone pressure |
| Target transfer | A second x86-64 CPU and real AArch64 machines, differing core classes, thermal state and memory pressure | Portability of coefficients and margins |

**Proposed rollout gates.** Compare against stock, the strongest simple policy selected on development data, static scoring and optional PGO. Include the same target settings and LLVM PGO controls on both sides. Require a reproducible net gain over that simple policy on at least two independent application families before enabling a generic scorer. Use paired process or independent build intervals. Investigate any reproducible application regression above 2% and any material tail-latency loss. Preserve existing verification, Stage 3 fixed point and leak checks. As starting budgets, keep extra median release build time below 1%, p95 below 3%, compiler RSS growth below 2% and text growth below 1%. These thresholds have not been tested by the pilot.

If a fixed threshold matches a model, compile the threshold. If a new term helps only on the fitting suite, discard it. If two algorithms differ only under unknown runtime circumstances, keep the safe ordinary path unless a checked pre-existing branch or an explicitly evaluated guard pays for itself. The compiler should be able to explain why it declined a change.

### Reproduce or inspect

The [reproduction guide](examples/cost-model/README.md) includes an offline comparison using process medians, a clean rebuild path, source identities, the fixed-worker generator, the model and its controls. No training runs in an ordinary build. No compiler behavior or standard library implementation changed.
