# Platform costs for Cinch’s AOT planner

**Design proposal and measurement report · [Cinch d548c6602](https://github.com/iand675/cinch/commit/d548c660242e2a81795b11788405c56d9da04403)**

**Scope after [design review](planning-review.md).** The [first planner](aot-planning.md) uses direct replacements, portable comparisons and optional paired cost differences. Detailed platform curves, general search and weighted feedback are experiments. They can be adopted independently.

[Cost model](cost-model.md) · [AOT planner](aot-planning.md) · [Application profiles](profile-guided-planning.md) · [Reproduction](examples/platform-cost/README.md)

**Recommendation.** Describe the work once. Calibrate small tables of how much that work costs for each supported execution environment. Give the compiler an explicit way to decline a prediction. A release build can then pick one checked implementation ahead of time, without a JIT, startup benchmarking, online learning or a cycle simulator.

The first x86-64 experiment found a practical dividing line. Counting calls predicted a narrow Linux pipe workload within 5.2% on all five withheld write counts. Counting cache lines alone missed a split load by almost 99%. A dependent walk over a previously unseen span was much harder to predict than changing the number of independent walks over a known span. The safest initial optimization is often to remove work whose cost is uncertain.

## 1. What the planner can know

[Cinch’s target profile](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/target.cinch#L67-L83) already carries the target triple, word size, byte order, features and portability settings. [Supported triples](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/target.cinch#L182-L208) include Darwin, Linux, BSD, Windows and WebAssembly. Preserve the [host and target distinction](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/target.cinch#L1-L23). Add a separately selected *tuning* input. A native build on an Intel laptop targeting a generic x86-64 server cannot assume that server’s cache geometry, allocator or kernel entry cost.

Use the existing checked, immutable metadata tables. The following are proposed row contents. They require no new Cinch surface syntax.

```text
Work       worker/version, entry and exit layout, case, ordered phase IDs
Phase      shape, trips, live state, chain count, streams, effects, coverage
Stream     base family, offset range, alignment, width, stride or next-edge,
           reads/writes, distinct span, reuse window, independent roots
Effect     operation, runtime path, endpoint class, calls, bytes, flush policy
Tune       target ABI, legal features, CPU/core class, memory geometry,
           OS/kernel family, runtime, scheduler, allocator, backend, flags
Curve      phase shape, relevant Tune fields, input intervals, price function,
           coverage, units, observed error, evidence ID, support status
```

An admitted compiler template or inspected worker supplies a bounded cost description over known lengths, layout and ownership states. The compiler checks units, domains and agreement with available evidence. A descriptor can be inaccurate. It has no authority over aliasing, effects, law proofs or target legality. Treat undocumented calls as opaque. An implementation pin selects a checked worker and bypasses ranking, including on an unpriced target. It cannot grant capabilities. Record an optional diagnostic when a pin falls outside calibration.

**Scope the keys.** Index only the fields that affect a row. A pure compute curve may survive a kernel upgrade. A file-write curve depends on the runtime, kernel path and endpoint. Track whether each value was measured, statically modeled, inferred from a validated family, or is unknown. A VM profile and bare-metal profile are distinct. A binary intended for mixed cores can use a supplied workload mixture or require a win across all supported core classes.

| Available support | What can be compared |
|---|---|
| Any target with layout information | Exact counts, omitted conversions, bounded storage and dominance under known monotone costs. Retain the incumbent when prices could reverse the decision. |
| Target with backend schedules | Dependency and resource estimates for familiar instruction shapes. Use only where target-specific validation supports ranking. |
| Native CPU with memory probes | Calibrated access, copy, allocation and reference-counting curves by regime. |
| Runtime and OS with endpoint probes | Blocking, buffered, scheduler and async paths, each within its observed range. |
| Wasm or another hosted target | Key by engine, tier, enabled features, memory mode and host imports. Without that contract, compare portable work only. |

Use the same interface on x86-64, AArch64, RISC-V, 32-bit machines and future targets. The probes themselves need adapters for clocks, affinity, page geometry, syscalls and available measurements. A missing PMU is fine. An unaligned load that lowers to multiple instructions or traps must first be handled by the legal lowering for that target. Never substitute x86 prices on another platform.

## 2. Pricing one region

Split a region at dependencies that actually serialize work, such as following an address before accessing its child, a representation change that must finish before the next phase, or a required flush. Inside a repeated loop represent dependent steps as a recurrence. Never build one planner node per element.

```text
region(s) = entry(s) + sum(price(phase, state, s)) + required_exit(s)
price     = matched whole-phase measurement
         or startup + steady_state(trips, shape) + tail
         or unknown
```

Choose one owner for every cost. A measured detach-and-copy phase includes its internal loads, allocations and reference-count operations. An analytic version may charge those components separately. Reject duplicate coverage or unexplained gaps. Use checked integer picoseconds in shipped tables. Keep code size, allocation volume and peak live storage visible as separate budgets.

### Instruction scheduling

For a fixed loop body, use the actual backend lowering offline. Keep the operand edges, including which output feeds which input on the next iteration. For a steady-state block, a useful lower estimate in cycles is

```text
recurrence bound = max over cycles in the dependence graph
                   (sum of edge latencies / iterations advanced)
resource bound   = max over constrained resources (assigned work / capacity)
block bound      = max(recurrence bound, resource bound, front-end bound)
```

Use a scheduler’s feasible port assignment when operations can use multiple ports. Include decode width, load/store and address-generation resources, vector width, fused operations, branch behavior and spill traffic. Distinguish predictable bounds checks from data-dependent branches. Branch frequency alone cannot establish misprediction rate. Short loops need entry, prologue, remainder and exit prices. Hot code footprint and instruction cache pressure can reverse a win from extra unrolling or specialization.

LLVM scheduling models and llvm-mca provide initial estimates. Where supported, llvm-exegesis or an independently checked assembly harness can probe dependent operand pairs and independent streams. Recheck with the production flags and the emitted Cinch loop. Changes in lane count can change the lowering. Avoid converting cycles to time via an advertised boost frequency. Use a matched time calibration or keep comparisons in one unit.

### Cache lines, reuse and translation

For a contiguous access at byte offset `o` from a line-aligned base, width `w` and line size `L` at this level,

```text
lines(o, 0, L) = 0
lines(o, w, L) = floor((o+w-1)/L) - floor(o/L) + 1     for w > 0
```

Count the union of touched lines for a stream. Eight adjacent aligned 8-byte loads can share one 64-byte line. Track per-instruction splits separately. Reading the same line twice can cost one fill and two load operations. A stream writing new data may cause a read for ownership and eventual dirty writeback. Include source and destination, header bytes and retained state. Distinguish ordinary stores, streaming stores, atomic updates, contended lines and false sharing.

* For known alignment and stride, precompute periodic split fractions or use a closed form. With unknown alignment, price the allowed residues as a range unless there is a measured distribution. Never assume uniformly random padding.
* Estimate reuse from **distinct competing lines between uses**. For a known simple set index, also count competing lines per set against associativity. Index hashing, replacement policy, prefetch, sibling threads and shared caches make nominal capacity an unreliable threshold. Learn transition bands from repeated sweeps. Use separate warm, cold and mixed scenarios.
* Repeat the footprint calculation for pages. Distinguish translation lookaside buffer misses, page walks, first touch and major faults. Treat huge pages, NUMA placement and VM translation as profile conditions. A timed slowdown alone cannot identify its cause.
* For contiguous, strided, gathered and scattered patterns, fit separate sustainable rates. Count bytes transferred across each boundary, including wasted bytes. Use a bandwidth floor only for covered throughput regimes. Do not sum service times across levels for transfers that overlap.

### Pointer chasing and overlap

Record both the serial length of a walk and the number of independent roots. A chain of eight dependent loads can expose only one next address at a time. Eight independent roots may overlap misses. A packed array can expose addresses before any data arrive.

For a homogeneous loop with independent chains, test a bound such as

```text
latency floor   = dependent steps on the longest chain × matched step latency
concurrency cost ≈ total misses × service latency / effective outstanding misses
transfer floor  = transferred bytes / sustainable bandwidth
```

Use a maximum only for components modeled as overlapping in the same interval. A blocking call followed by dependent work is additive. If overlap is unknown, use a range from the maximum to the sum of disjoint work components, or decline the comparison. Never add a matched pointer-walk time to its own modeled memory stalls. The apparent speedup of several chains can exceed their count when the effective latency changes. Fit joint curves for span, access pattern and chain count. A single global constant for memory-level parallelism is unsafe.

### System calls and runtime boundaries

For each path, keep CPU service and elapsed request time separate. A local approximation within a measured range is

```text
service = setup + calls × per_call + bytes × per_byte + copies + completions
elapsed = critical path through submission, queue, service, waits and wakeups
```

Only add separately measured residual work. Do not include an additional kernel-entry fee inside an end-to-end write price. Vary bytes and call count independently to identify their coefficients. Distinguish a vDSO fast path, real kernel entry, buffered I/O, pipe, file, socket, driver hook and fiber transfer. Model queue depth, retries, backpressure and synchronization where measured. A p95 request time needs a joint distribution or end-to-end samples. Summing individual p95s does not produce it.

Cinch already has relevant distinctions. [Seed stdout](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/seed/runtime/src/abi.rs#L1991-L2006) writes and flushes. [File output](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/seed/runtime/src/platform.rs#L724-L748) can invoke a hook, copy to a fiber path, or write directly. A [byte sink](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/bytes-builder.cinch#L713-L798) can invoke a user callback. Changing chunk size can change visible callback counts, error timing, interleaving, cancellation or flush behavior. Only compare coalesced writes under an explicit contract allowing those changes. Otherwise the planner can still compare private buffer construction before the same observable calls.

## 3. What changes for a persistent collection

Consider an illustrative vector with 32 slots per tail, 8-byte references and a 64-byte line. The tail has 29 live elements. Three appends fit. The root is unique, its tail is shared, and there is no intervening snapshot. This is a hypothetical layout.

* Copying 29 live slots consumes 232 payload bytes. At byte offset 0 that spans four lines. At offset 32 it spans five. The destination’s 256 payload bytes span four or five lines after all appends. A detached destination may require retaining each counted child. The header has its own footprint, possibly overlapping the payload.
* An implementation that always copies a live prefix on every append copies `8 × (29 + 30 + 31) = 720` bytes before the three stores. A checked fused worker could detach once, copy 232 bytes and store three new references. If ordinary Perceus reuse already detaches once, the estimated saving of 488 bytes disappears. Price the emitted incumbent.
* If the tail is also exclusive and writable, an admitted worker can just store at offsets 232, 240 and 248. At payload offset 0 those stores share one line. An intervening capture, published snapshot, growth boundary or loss of the necessary capability invalidates the transition. A guard for the root can never stand in for a guard on its child.
* A private packed builder might replace a tree of boxed values for a longer region. Price packing, live storage, traversals, growth, reference traffic and the required conversion back. Representation selection must respect the resolved instance, equality, ordering, identity and ABI. Keep the public representation fixed at escape points. A new representation wins only if enough subsequent work amortizes the transitions.

For example, suppose a **hypothetical** conversion in and out costs 900 ns total, one linked pass costs 300 ns and one packed pass 120 ns. Five passes tie. Six save 180 ns before uncertainty. If a valid margin requires a 1.15 ratio, six fail (`1800 / 1620 = 1.11`) and seven pass (`2100 / 1740 = 1.21`). A larger working set or independent lookups could change both pass prices. Do not copy the pointer probe’s raw numbers into a tree model.

## 4. Keeping compilation bounded

Resolve the public instance, admit checked workers and apply pins first. Instantiate their cost summaries once after specialization exposes layouts. Feed the bounded planner a few regime lookups per phase. It does not invoke LLVM separately for each alternative. New or heavily changed workers without a matched lowering can use portable counts or remain unpriced.

1. Restrict by effects, ownership, target features, exit requirements, resource ceilings and pins. Preserve the incumbent.
2. Build joint scenarios from static facts and optional PGO. Keep size, ownership at entry, independent roots and endpoint correlated. An observed low detach rate never proves uniqueness. Internal misses or guard rates from one plan cannot automatically be assigned to another.
3. Look up compatible curves and domain limits. Cancel common work only when its state and interactions are unchanged. Evaluate the remaining scenarios with checked fixed-point arithmetic and the [whole-decision margin](cost-model.md). Require a win after the margin for every feasible regime, or use a validated profile-weighted comparison with an explicit regression budget. An unsupported essential term causes abstention.
4. Save the choice and explanation with the versions and rows consulted, including missing rows. Replay safety checks after selection. Changing the tuning file can reprice affected choices without rechecking unrelated source.

For the graph experiment use the [planner’s trial limits](aot-planning.md). Search up to 32 operations with three modes and two additive scores. Only the incumbent and up to two recovered routes receive detailed prices. Four joint scenarios, eight summarized phases including entry and exit, and four curve reads per phase allow at most 384 detailed price reads per region. Edge summaries and margin queries are metered separately. The eight indexed descriptors per operation bound admission, not the number of complete routes. Keep budgets deterministic per definition and report module totals. No per-instruction scheduling or repeated backend runs enter a build. The search microbenchmark excludes these pricing costs.

## 5. The x86-64 experiment

I built the [Cinch recurrence workers](examples/platform-cost/Main.cinch) with the Rust bootstrap compiler and LLVM 20.1.8 at `-O2`. The [driver](examples/platform-cost/probe.c) times the Cinch code and separate C controls for memory and Linux calls. The guest reported AMD EPYC 9V74 under KVM, a 32 KiB L1 data cache, 1 MiB L2, shared 32 MiB L3, 64-byte lines and 4 KiB base pages. All runs used logical CPU 2. Guest topology alone cannot identify physical cache residency.

I also emitted IR, verified it and assembled the same Cinch workers for AArch64 Linux, RISC-V 64 Linux and wasm32. Those are cross-compilation checks only. The bundled capture includes no native timings on those targets, no hardware miss counters and no Stage 3 measurements.

### What the measurements say

| Experiment | Thread CPU time per operation | Consequence |
|---|---|---|
| Cinch wrapping square and add | 1, 2, 4, 6, 8 chains gave 1.547, 0.646, 0.322, 0.312, 0.359 ns per scalar step | Independent work matters. The six- and eight-chain ranges overlap across processes. There is no established optimum. |
| 8-byte load at offsets 0 and 60, spacing 128 B | 16 KiB span gave 0.283 and 0.285 ns. 256 KiB gave 0.569 and 1.218 ns. 64 MiB gave 14.155 and 15.129 ns. | A split touches two lines. Its time penalty depends on the surrounding stream. |
| Stride 64 and 128 B, 64 MiB span | 6.405 and 15.035 ns per load | Both issue one load per visited line. The visited subsets, prefetch patterns and page behavior differ. |
| Random linked walk, 64 MiB span | 1, 2, 4, 8 chains gave 382.35, 146.66, 60.59, 31.01 ns per advance | Holding total nodes fixed does not make latency a constant divided by chain count. |
| Linux controls | Raw getpid 58.18 ns. A single 4 KiB write to the null device 69.99 ns. One pipe write plus read 357.48 ns. | Kernel entry is only part of an endpoint-specific cost. |
| Same 4 KiB pipe transfer | Eight writes and one read 1,265.89 ns. Sixty-four writes and one read 8,325.09 ns. | Local call counts are informative when payload, endpoint and completion behavior stay fixed. |

The arithmetic benchmark processes 2.4 million scalar updates per invocation across independent accumulators. The assembly inspected by the [schedule script](examples/platform-cost/schedule.py) shows scalar multiply chains with different unrolling and loop overheads. The [offline schedule](examples/platform-cost/data/schedule.csv) for LLVM’s `znver4` estimates a reciprocal block throughput of one cycle per step throughout, yet the dependency-aware simulation takes about four cycles per step for one chain, two for two and one for four. Scaling that simulation to the single-chain observation misses the six-chain time by 24.2%. The other LLVM CPU models in the file are hypothetical schedules for the same instructions. There were no Intel hardware measurements.

### How the simple models failed

Three processes with different seeds produced 3,717 measured batches across 165 configurations. For each configuration take the median time per operation within each process, then the median of those three values. The reported range is the full range of process medians. CPU time is the scoring metric. The [measurements](examples/platform-cost/data/prices.csv) include monotonic elapsed time too.

For each pattern and span, withhold complete argument values across all repetitions. Compute absolute percentage error as `100 × abs(prediction / observed - 1)`. The p90 is nearest rank. Small samples make it descriptive only.

| Test | Calibration and prediction | Withheld | Median error | p90 error |
|---|---|---:|---:|---:|
| Cinch pipeline | Use larger of one-chain time divided by k and eight-chain time | 4 | 19.62% | 20.28% |
| Random chains | Same calculation for each span | 18 | 7.02% | 38.30% |
| Stride | Linear between 8 and 64 bytes, then flat | 63 | 16.06% | 42.95% |
| Offset | Aligned price times lines touched by one load | 18 | 8.74% | 87.13% |
| Null writes | Linear in write count from 1 to 64 at fixed payload | 5 | 1.07% | 5.25% |
| Pipe transfer | Same fit, including one read | 5 | 2.31% | 5.19% |

**A harder check.** Remove each interior memory span in turn and predict from adjacent spans at the same argument. Interpolate log time against log size. The [span results](examples/platform-cost/data/span-check.csv) give median errors of 18.18% for stride, 20.47% for offset and **34.64% for random walks**, with a 70.10% p90 for random walks. A single chain at 8 MiB took 208.85 ns per advance against a prediction of 112.00 ns. Reject smooth interpolation across unvalidated transitions.

These are two different prediction tasks with different withheld sets. Neither evaluates a new application, nor does either prove why an access stalled. Timings combine instruction mix, control flow, cache and translation behavior, scheduling and virtualization. The pipe test has one thread, one read and no external consumer. It cannot identify a per-byte slope, disk latency, backpressure or a complete Cinch I/O path.

### Can the same VM reuse saved prices?

I rebuilt from the packaged runner. Both native object and executable hashes matched. I repeated all 3,717 batches in three fresh processes on the same virtual CPU with the same seeds. [Frozen predictions](examples/platform-cost/repeat/transfer.txt) from the first session, scored without refitting on the same withheld arguments, produced these median errors.

| Model | First session | Repeat |
|---|---:|---:|
| Pipe | 2.31% | 9.06% |
| Null | 1.07% | 4.23% |
| Offset | 8.74% | 10.91% |
| Random chains | 7.02% | 15.23% |
| Stride | 16.06% | 21.22% |
| Cinch pipeline | 19.62% | 12.45% |

Four chains took 0.322 ns and six took 0.312 ns in the first session. In the repeat they took 0.318 ns and 0.329 ns respectively. **The ranking reversed.** A planner deciding between otherwise equivalent implementations with a gap this small should keep the existing choice. The measured workers themselves compute different recurrence sets and are probes, never interchangeable program implementations. This repeat tests short-term stability on one guest. It says little about later kernels, physical machines or unrelated applications.

## 6. What would qualify a table for release?

1. **Collect offline on the deployment class.** Record CPU and core class, page and line geometry, NUMA policy, VM, kernel, frequency policy, runtime, scheduler, backend and flags. Run balanced paired orders in several sessions. Retain the raw data, IR, assembly, harness and hashes. Use counters where available to check competing explanations for surprises.
2. **Fit only supported regions.** Sweep both sides of observed transitions with dense samples, multiple alignments, independent pointer permutations, cold and warm starts, read/write mixes, and independent payload and call counts. Test competing curve families on development data. Publish small integer tables and explicit gaps. Include a plain baseline with no machine-specific detail.
3. **Test transfer on real Cinch.** Use Stage 3 to compile pinned variants of byte-builder chunks, tree lookups, packed scans, detach-heavy updates and file output with a fixed effect contract. Compare final linked code with the same flags and input. Validate identical values, effects, failure cases and traces before timing. Hold out entire workers, workload distributions, input spans and sessions. Reserve separate physical machines for any family-wide claim.
4. **Score decisions.** Compare against today’s incumbent, a cheap portable heuristic and the best measured legal plan. Report slowdown relative to that best plan, worst regressions against the incumbent, coverage, abstentions, code growth, peak memory and clean and incremental build cost. Run with and without PGO. Remove each layer in turn. Delete expensive detail that fails to improve decisions on unseen applications.
5. **Start in diagnostic mode.** Keep shipped choices unchanged until the measured decision gains beat noise and the configured build and regression budgets. Invalidate affected curves on incompatible lowering, allocator, kernel or runtime changes. A platform can graduate one family at a time.

I would start with bulk copies, known detached tails and byte-builder transitions. Then add dependent walks and streaming scans where profiles constrain working sets. Keep syscall batching diagnostic until an API explicitly permits it and measurements cover the actual runtime path. The current artifacts are a pilot and a proposed design. No compiler behavior has changed.
