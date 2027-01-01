# Profile-guided planning for Cinch

**Companion to [ahead-of-time planning](aot-planning.md) · [main at d548c6602](https://github.com/iand675/cinch/commit/d548c660242e2a81795b11788405c56d9da04403)**

**Scope after [design review](planning-review.md).** The [first planner](aot-planning.md) uses direct replacements, portable comparisons and optional paired cost differences. Detailed platform curves, general search and weighted feedback are experiments. They can be adopted independently.

Use profiles for two decisions. **Where should compilation spend its limited effort? Which legal implementation should that effort produce?** Start with the first. Keep ordinary AOT builds fully functional with no profile. Generate a single route per region by default. No JIT, background training, runtime planner or always-on counters are required.

## Existing work and the missing handoff

The [bootstrap PGO driver](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/tools/cinch-bootstrap/src/pgo.rs#L1-L28) trains the compiler executable on a toolkit workload. The [bootstrap orchestrator](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/tools/cinch-bootstrap/src/bootstrap.rs#L957-L1056) looks up profiles and invokes training. [Backend keys](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/tools/cinch-bootstrap/src/module_build.rs#L311-L355) account for Clang flags and [the module builder separates frontend and backend reuse](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/tooling/README.md#L38-L48). A faster compiler executable and better implementation selection in the application being compiled are different outcomes. I found no path feeding application-level ownership or size feedback to Stage 3 implementation selection.

There are two particularly useful precedents. The [memory context experiment](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/design/memory-context.md#L80-L102) binds feedback to the provider as well as the client and tests stale input. The [cold outlining study](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/design/cold-outlining.md#L114-L136) compares against ordinary LLVM PGO. It reports cases where additional profile-guided transformations lost. Both controls belong in every planner benchmark.

The earliest payoff may be in [existing callback admission](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/partial-eval/spec.cinch#L864-L884). Under pressure some late callback shapes need a second static request. One site inside a hot loop can deserve a worker more than a dozen cold requests. Pilot one reserved slot within the current six-per-callee ceiling for the highest-benefit eligible shape that would otherwise miss. Rank only already-known, admissible shapes using a precomputed summary. If a candidate disappears or fails verification, release the slot. Keep clone and global caps. Compare against [the existing pressure cases](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/design/polyvariant-admission.md#L55-L67) with inverted hotness. No profile can turn an unknown callee into a statically resolved one.

## The smallest useful ownership profile

For a conditional copy the missing quantity is often the sum of the **live bytes actually detached** at a particular site. Multiplying the marginal probability of detachment by the mean size assumes independence. That assumption fails even in a two-size workload.

I exercised the real [slot runtime](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/seed/runtime/src/slots.rs#L170-L256) from a [standalone Rust harness](examples/profile-planning/probe.rs). Each pair has one four-word buffer and one larger buffer. Exactly one input has an extra owner retaining a snapshot. All inputs are capacity-sized, offset zero, raw words. Both routes increment each value once and consume the input. The copy-on-write route ensures uniqueness then updates in place. The fresh route writes a new buffer directly. The snapshot must retain the old values.

In an audit run, when capacity is already adequate, an address change across ensure-unique identifies detachment here. This shortcut would confuse growth and compaction in the general case. A production counter belongs at the actual decision. Do not retain, box, inspect user payloads or increment a reference count to collect the profile. Such instrumentation can create the sharing it purports to measure.

| Sizes in words | Shared input | Words copied by COW per pair | COW ns/map | Fresh ns/map | Faster median |
|---|---|---:|---:|---:|---|
| 4 and 32 | Small | 4 | 59.5 | 62.1 | COW |
| 4 and 32 | Large | 32 | 59.3 | 65.7 | COW |
| 4 and 4,096 | Small | 4 | 858.8 | 1,297.6 | COW |
| 4 and 4,096 | Large | 4,096 | 1,541.6 | 1,238.1 | Fresh |

Each pair of rows has identical marginal size and sharing histograms. For the larger workload, predicting from the marginals gives 2,050 words copied per pair in both cases. The observed totals differ by a factor of 1,024. The favored implementation changes. The 4,096-word input is a flat buffer, not a vector leaf.

**A deliberate failure.** The toy policy charges one unit per word allocated and one per word copied, omitting work common to both routes. It predicts fresh output whenever the large input is shared. In the 32-word case that choice won only 23 of 75 paired trials. Fixed allocation overhead, cache effects and measurement noise all matter. Use a target-calibrated cost model and retain the baseline for marginal changes. Also compare against a simple static size threshold. If an ordinary size check or existing branch wins across workloads, we may need no training for this operation.

These are synthetic workloads on the actual runtime, not generated Stage 3 programs. Numbers are medians of five process medians, with 15 measured paired batches per process after two warm-ups. Each batch contains 32,768 pairs for size 32 or 1,024 pairs for size 4,096. Route order alternates. Timing includes allocating and initializing inputs, snapshots, output, checksums and release. Full content and snapshot checks run separately on 512 pairs per case. The timed implementations omit audit counters. Shared Linux x86-64 host, pinned to CPU 2, Rust 1.100.0. [Raw runs](examples/profile-planning/results.txt) show substantial variation. This establishes a profiling opportunity, with no claim of an end-to-end compiler speedup.

## A feedback contract

1. **Identify.** Freeze a semantic site before transforms can clone or erase it. Use package, resolved definition, normalized branch and call origin, instantiation, dictionary and a bounded caller context. Carry provenance through inlining. If an origin splits, aggregate only compatible records, and avoid counting both a parent entry and all of its descendants as separate traffic.
2. **Train.** In an opt-in instrumented application, record region and branch entries at stable boundaries. Record lengths at entry where already available. For storage transitions, increment local counts for reuse, detach, growth or flush and sum the live bytes moved or copied. Keep a small joint histogram only if candidate costs vary within those totals. Do not infer slots detached from the number of calls to the global helper. Start with dense per-thread counters for selected sites, merge at shutdown, and mark partial or saturated records. A training build must preserve tails, borrow lifetimes, demand and RC behavior. Compare its decisions and observable outputs with uninstrumented runs.
3. **Merge offline.** Label workloads such as interactive and batch. Merge deterministically with explicit deployment weights. Keep sample denominators, missingness and collection mode. Normalize by requests for mixes where run lengths differ. Reject malformed, truncated or incompatible records. A missing site differs from an observed zero. Never silently load the last profile on a developer machine.
4. **Consume.** Expose the validated snapshot through an optimizer-only, read-only view over existing meta machinery. Source rules may supply candidates independently. Profile observations cannot provide proof evidence, resolve instances or change program semantics. Only look up a site after the cheap eligibility test. Weight expected savings by dynamic entries when allocating limited compiler effort. Keep code size and compile work as explicit budgets. In the optional graph experiment use the two candidate scores, replacing the equal-weight proposal with a workload-weighted proposal. Retain the conservative proposal and the static incumbent. Admit a switch only with sufficient support, a meaningful improvement and a bounded downside under plausible workload shifts.
5. **Validate and emit.** A required pin overrides ranking, subject to all usual checks. On request, show any available recommendation and disagreement independently of pin replay. An old ownership observation cannot remove a guard. AOT can emit one shared-safe implementation per already-distinct arm, including any guards required by the worker. Compare held-out, reversed and unprofiled workloads. Keep the static route on missing feedback.

### Join the profile to a deployment target

The [planner](aot-planning.md) consumes **where and how often** from the application and **how much each route costs** from the [platform model](platform-costs.md). An entry record may describe a correlated length, live capacity, retained version, input layout and endpoint class. Use an ownership observation only when it can be obtained without perturbing ownership and transferred across the boundary. Keep plan-specific counters such as in-worker misses and private detach counts under their originating worker fingerprint.

In the weighted experiment map compatible evidence to at most four joint scenarios with validated cost bounds. Combine classes only if the resulting envelope covers both. Keep a conservative remainder for feasible inputs with zero or missing counts. When no such summary fits, fall back to static selection. A hotness-only record can still prioritize compiler effort. It cannot authorize distribution-sensitive pricing.

When calibrated [whole-region margins](cost-model.md) and an explicit downside policy are available, use the weighted test in the planner. The test applies the regression limit even to feasible regimes with no training hits. Missing support in the deployment model cannot be repaired with a frequency estimate. Record the workload and price dependencies separately. An otherwise compatible input profile can survive a price update. Changing the application mix should never refit hardware prices.

### The profile is partly a consequence of the old plan

Region entry rate and logical input length can transfer when boundaries and workloads match. A count of detachments inside one worker is specific to its representation, argument ownership convention and earlier decisions. If a candidate changes when aliases die, old detachment rates are predictions about the baseline alone. Model the new transitions independently or run a separate build with the candidate pinned. Never attribute subsequent exclusive writes after an initial copy to independent evidence of exclusive inputs. A route that eliminates all checks supplies no new observations at those sites.

### Cache behavior and the two training stages

A planning profile can change Core, so updating only the existing backend object key would be incorrect. Bind each planning record to a schema, target, normalized input and relevant provider and worker fingerprints. Hash the consulted slice into the planning and emitted-unit keys, including absent entries. Preserve parse, type, proof and unrelated module caches. In the first prototype require an exact input match. Relax it only after mutation tests. Record hits, stale sites, rejected candidates and pin overrides.

LLVM counters refer to a particular generated control-flow graph. Choosing a different Cinch worker can invalidate them. Test planning feedback on its own first. For combined PGO, freeze the selected plans and collect backend training on that resulting graph, or reuse only verified compatible records. Account for the extra training build in any claim of benefit. Neither step requires a JIT.

## Pilot and rejection criteria

Run stock AOT, static planning, LLVM PGO alone, planning feedback alone, combined feedback and a manually pinned control. Use distinct training and validation inputs. Check the same results, effects, reference counts and old snapshots. Track runtime distributions, allocations, copied bytes, text size, stage times, cache misses and training overhead. Report how many decisions actually changed. Reject the extra feedback path for an operation if a simple static policy performs just as well, or instrumentation changes its ownership distribution.

## Reproduce the runtime probe

At the pinned revision from the repository root, using an available CPU in place of 2 if necessary:

```sh
export CARGO_TARGET_DIR="$(mktemp -d)"
cargo build --locked --release --manifest-path seed/runtime/Cargo.toml --lib
rustc --edition 2021 -O -D warnings \
  --extern cinchruntime="$CARGO_TARGET_DIR/release/libcinchruntime.rlib" \
  design/examples/profile-planning/probe.rs -o "$CARGO_TARGET_DIR/probe"
for run in 1 2 3 4 5; do taskset -c 2 "$CARGO_TARGET_DIR/probe"; done
```
