# How much optimizer does Cinch actually need?

**Design review and revision · [Integrated proposal](aot-planning.md) · [Cinch d548c6602](https://github.com/iand675/cinch/commit/d548c660242e2a81795b11788405c56d9da04403)**

I put most of the engineering effort into choosing between implementations before demonstrating that the compiler can reliably recognize, validate and emit even one useful alternative. **The highest-risk work is the handoff from a checked law to a safe storage update.** A better planner cannot fix a lost operation identity, an unsound observer or a copy that Perceus has already removed.

My revised recommendation is to **make a complete, checked replacement the unit of choice**. Let a worker use any lawful algorithm and private layout. Start automatic discovery with the original code and a small set of whole-region alternatives. Make more elaborate search earn its place by finding profitable replacements on real programs that this simpler control misses.

## 1. What to cut, keep and add

| Earlier proposal | Revised first implementation | Reason |
|---|---|---|
| Two scoring passes over a graph of carriers for every eligible chain | Try a direct local replacement or a single working representation across a region. Validate a supplied mixed recipe through the same interface. | The original synthetic evidence for cross-carrier search was weaker than I claimed. |
| A general description of instruction, stream and effect costs for every worker | Keep detailed measurements offline. Compile a supported comparison into a small rule or price difference. A worker can be legal and unpriced. | The compiler usually needs the sign and uncertainty of a difference. |
| Several stage-specific limits and a fixed partition into four workload classes | Keep mandatory size, safety and resource checks. Meter discovery with one deterministic work allowance per definition. Unsupported ranges stay unknown. | Exact caps were placeholders. They gave a false impression that compilation cost had been established. |
| Automatic workload-weighted tradeoffs and configurable tail-risk policy | Use application profiles first to prioritize where to look. Enable weighted selection only for families that beat a static control on held-out workloads. | A marginal size histogram can suggest exactly the wrong algorithm. |
| Hard and preferred pins, automatic origin protection and branch fingerprints | One required recipe for a function or existing arm. Diagnose an anchor that cannot be preserved. Defer preferences and automatic barriers to inlining. | A pin that silently disables inlining can corrupt the benchmark used to justify it. |
| New registration APIs and a public costing vocabulary | Consume existing checked rewrite facts with a private adapter. Prove import, recognition and rejection before proposing another public table. | A row declaring equivalence cannot grant permission to mutate a shared child. |
| Step returns the next state, with a special scalar reader | A consuming step may return an independent answer and the next state. Failure, cleanup and escaping answers are explicit proof obligations. | This covers pop, intern and observations without a separate class of read-only operations. |

Keep representation coherence, path-specific uniqueness, lawful fallbacks, pinned decisions, deterministic replay and the ability to decline a prediction. These are the parts that keep the language predictable.

## 2. The benchmark rewarded a problem we said we would avoid

The original probe lets `K` materialize a snapshot and then continues optimizing the same stream against the same two scenarios. The language proposal ends a region there. The synthetic calculation is legitimate for its own objective. Its headline count was misleading evidence about a compiler that would split there.

I reran exhaustive comparisons on every nonempty sequence of length one through six over append, length, reverse and the adversarial crossover operation. That gives **5,460** sequences. The public route is always allowed. The simpler algorithm compares it with keeping one suffix or one dense representation throughout, where supported. The oracle enumerates every legal transition sequence, charges entry and exit, and minimizes the worse of two total cost differences. All prices here are invented units.

* With the original prices, one representation matched the oracle on every sequence. **All 440 suboptimal outcomes** of the earlier two-score policy occurred among the 14,069 strings containing a snapshot. Splitting those strings gave zero suboptimal fragments for the simple control.
* That result is fragile. Append originally costs one unit in **both** private representations. Dense also supports reverse. The benchmark gives little reason to switch away from dense after paying to enter it. I changed only its append price and reran the same exhaustive test.

| Dense append price | Profitable sequences | Missed wins with one carrier | Suboptimal with one carrier | Suboptimal with two scores |
|---:|---:|---:|---:|---:|
| 1 | 5,377 | 0 | 0 | 0 |
| 2 | 5,377 | 0 | 0 | 16 |
| 4 | 5,153 | 76 | 690 | 80 |
| 8 | 5,115 | 671 | 2,688 | 204 |

A missed win means retaining the public implementation when an alternative improves both scenarios. A suboptimal choice also includes taking a smaller win. The counts give each synthetic string equal weight. No application frequency or compiler speedup follows.

**A counterexample worth keeping.** At price four, take reverse followed by five appends. Public totals are 30 and 54. Dense totals are 30 and 38 including conversion. The first scenario ties, so a strict robust policy keeps public. A suffix cannot reverse. But reverse publicly and then open a suffix for five appends and the totals are 21 and 25. The mixed route wins by at least nine. A public boundary is sometimes a useful strategic choice even when no snapshot forces it.

A library could supply that mixed worker under the proposed protocol. The smaller discovery algorithm gives up finding some such compositions automatically. That is a genuine tradeoff. Retain the graph solver as a comparison and turn it on for a family if real mixed workloads justify it. Do not paper over that gap by writing a rewrite for every pair of operations.

[Experiment](examples/aot-planning/simplify.rs) · [Price sweep](examples/aot-planning/sweep.py) · [All results](examples/aot-planning/simplify.txt)

## 3. Price the difference that can change the decision

Consider a 100 ns baseline and an 80 ns worker. A 10% ratio threshold switches. Put the same 1,000 ns of unrelated work around both and it stops switching. The missing design decision is **what counts as the unit of comparison**. Changing an unrelated surrounding expression should not move an otherwise identical optimization boundary. Relative budgets remain useful for application-level rollout.

For a matched boundary and input class, start with the predicted difference `Δ = candidate − incumbent` and an empirically calibrated allowance for underestimating it. Switch automatically only if `Δ + allowance < 0` across the supported feasible inputs. Condition this estimate on the actual emitted calling shape. If growth, aliasing, cache residence, failure behavior or subsequent use changes, the supposedly common work may no longer cancel. Widen the boundary or abstain. A validated ratio test on a fixed boundary remains an alternative. Do not stack both margins by default.

### A smaller model on the existing Cinch byte-worker data

I fit four terms directly to wide minus repeat using the original 31 selector fitting shapes. They count whole words, remainder bytes, seed bytes and doubling copies. The fitted coefficients in picoseconds are 3,135, 2,418, −920 and −8,849. I used the 11th of 12 sorted absolute errors on the separate calibration shapes, rounded up to 1,944 ps. This is a conservative heuristic with no statistical coverage guarantee.

| Policy on the 49 fixed-worker cases | Switches | Saving versus repeat | Worst slowdown versus repeat | Worst gap to fastest measured worker |
|---|---:|---:|---:|---:|
| One size cutoff | 32 | 2.38% | 36.42% | 36.42% |
| Nine-term absolute times with ratio guard | 17 | 4.89% | 0.00% | 5.86% |
| Four-term difference with error allowance | 17 | 4.90% | 0.00% | 5.26% |

Savings compare sums of per-case median times at one call per case. Among 23 single-run test sizes within the fitting range, the guarded results were 5.01% and 5.21%. On the full set the corresponding per-process ranges were 4.41–4.84% and 3.82–4.92%. Those ranges show how little the difference in aggregate savings tells us.

**This is a retrospective comparison.** The original outcomes were already known. The small model considers two workers, while the larger one can also select scalar. Both the model family and guard changed. Packets and extrapolated sizes test transfer outside the training shapes. These are replays on generated bootstrap code from one host. The 0.01 percentage-point gap establishes no victory. It does undermine a claim that a universal time model is a prerequisite.

Keep the [platform measurements](platform-costs.md). Use them to design counterexamples and explain changes in a particular comparison. For example, vary working set and independent walks before trusting a linked-versus-packed decision. Add a cache or scheduling term to ordinary compilation only if it improves held-out decisions enough to pay for itself.

[Comparison script](examples/cost-model/contrast.py) · [All builds and subsets](examples/cost-model/contrast.txt)

## 4. The real holes in the language design

**A value can outlive the storage permission that produced it.** A queue pop can return an element that aliases storage still held by the queue. An intern operation returns an ID whose meaning depends on stable numbering. A lookup can return a view into a buffer. A pair type does not establish independence. Require the answer to remain valid across every permitted successor step. Transfer or retain owned values correctly. If the answer aliases future writes, materialize or end the region. The catch applies even when the answer is scalar if it encodes an observable identity.

**Failure is a transition.** A checked array update can reject an index, return the original collection or raise before allocating. Which state survives, who owns every reference and which cleanup runs? A candidate that mutates a prefix before a later rejection may already have broken the source contract. Cover every exit. The first automatic path should accept only total steps or workers whose entire error protocol is independently verified. An ordinary fallback cannot repair an already published partial update.

**Storage ownership is a property of a path at an instant.** Two slots in one unique parent can name the same child. Two arguments can contain overlapping slices even when the caller uses each handle once. Test a sibling alias and an element supplied from the very tail about to be detached. Secure the parent before the child and preserve argument evaluation and old versions. A profile showing 100% reuse proves none of this. The planner should select an existing safe primitive. It should never synthesize raw stores from a reference count.

**The original protocol overfit a single advancing collection.** The earlier [catalog labels](examples/aot-planning/review-labels.csv) marked 23 of 214 cases primarily as needing a reply, six as failure-sensitive and two as consuming two inputs. The labels are an editorial review of an earlier draft. They do not measure compiler coverage. An explicit whole worker can accept both heaps in a meld, return multiple results from partition or handle an indexed transpose. The first automatic matcher follows only one advancing state. It must not infer ownership of the second input or manufacture type equality. Keep that distinction visible in coverage reports.

**A source rewrite can be checked and still be useless.** Inlining can erase the head. An imported module may expose a law but hide its worker. Pre-ownership selection can credit a copy that later disappears. Trace one real operation through direct, imported and specialized use. Compare stock, hand-written alternative and emitted alternative after ordinary lowering. Count disappearances separately from rejected replacements. If there are no surviving sites, fix recognition before investing in ranking.

**A profile can measure the outcome of the very decision it is trying to make.** A pinned worker that detaches once will artificially lower the rate of later detachments. A sampling probe that retains a reference can create a copy. Model the counterfactual from stable inputs or separately measure the alternative. Keep unobserved, unsupported and measured zero distinct. Even a perfectly stable estimate of thread CPU time says little about blocked request latency.

**A pin can be a confounder.** If the pinned build prevents inlining while the baseline permits it, the benchmark changes two variables. Compare the same outer shell with each variant forced and a normal unpinned control. Record surviving calls, allocations and code size. If a required pin cannot be replayed without changing unrelated optimizations, diagnose the conflict. Do not silently install a barrier.

## 5. The smallest experiment I would fund

1. **Start from the emitted program.** Find one real byte-builder site and one shared-tail or tree update. Prove an eligible head and the incumbent cost survive Stage 3. Record how often each is absent, escapes or already optimizes away. Run a hand-written control before building any planner.
2. **Make one replacement falsifiable.** Use a compiler-audited worker and the existing law machinery. Check the original and new boundary, answer, ownership and every exit. Deliberately change a guard, callback order, dictionary, alias and failure path. Require rejection. Show a direct and imported example. If we cannot do this, stop here.
3. **Test fusion with no general search.** Compare public code, a checked single operation and one fused worker through a certified observer. Retain the old snapshot, test 29/31/32 slots and add a real representation conversion. Run a second workload where the conversion must lose. Require the same results, effects and ownership behavior.
4. **Only then choose automatically.** Compare portable structural wins, a family-specific cutoff and a paired difference. Keep the existing code on unsupported inputs. Use compiler work, text size, missed wins, regressions and application latency as release criteria. Run the existing graph solver offline on missed regions. Promote it only if the missed gains persist on unseen workloads after accounting for compile cost.

The important generality is the range of legal workers the language can describe. Automatic discovery can be deliberately incomplete and improve independently. If two hand-written workers fail to outperform present lowering, the right outcome may be a better library primitive and no new compiler pass.

### Reproduce the review

From the repository or extracted archive root, use Rust 2021, Python 3, NumPy and SciPy. The first command builds temporary variants of the standalone Rust probe. The second reads the stored observations. Neither changes compiler behavior.

```sh
python3 design/examples/aot-planning/sweep.py
python3 design/examples/cost-model/contrast.py
```
