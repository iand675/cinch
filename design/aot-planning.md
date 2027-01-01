# Cinch implementation planning

**Revised language and optimizer proposal · [main at d548c6602](https://github.com/iand675/cinch/commit/d548c660242e2a81795b11788405c56d9da04403) · Stage 3 is the intended consumer**

**Revision after review.** [What we can remove and what breaks](planning-review.md) reports new search and cost comparisons. The first implementation selects whole replacements. The more elaborate solver and workload policies below remain experimental.

A caller writes an ordinary persistent operation. A library may also supply a checked implementation that updates exclusive storage, works on a private representation, or both. Cinch resolves the public meaning first, selects one legal implementation for a short sequence at compile time, and restores the public representation before it escapes. An implementation may still need a local ownership test. There is no runtime optimizer, mandatory training step or new editing syntax.

**Edit fusion** means that consecutive operations pass the same private state forward and pay the entry and exit costs once. It can survive a read or update that returns an independent answer and the successor state. It ends when a snapshot, borrowed view, effect or unsupported use needs the public value. No pairwise fusion rule or priority list is needed.

This is the primary proposal. It supersedes the earlier editor drafts on discovery, rewrite scheduling, search, pricing and pinning. [Application profiles](profile-guided-planning.md), [cost calibration](cost-model.md) and [platform models](platform-costs.md) detail the same decision. The [case catalog](examples/aot-planning/cases.csv) retains the earlier 214 design cases for stress testing. Each entry pairs an implementation idea with an adversarial check. These are review prompts, without claims of library support or measured gains.

### The decision in one pass

| Step | Evidence it consumes | What it can change |
|---|---|---|
| Resolve | Types, effects, multiplicities, `Represent`, target ABI and checked laws | Fix the operation, dictionary, public layout and observable contract. |
| Admit | Residual value flow, worker protocols, ownership facts and visible bodies | Build a bounded set of safe implementations, including the original. |
| Constrain | Function and branch pins, emission scope and hard resource limits | Replay a specified route directly or keep eligible alternatives. |
| Propose | Checked operation keys and value flow | Try a direct worker or a common carrier across the chain. |
| Decide | Portable work comparison or a calibrated difference for this decision | Require a defensible win over the current implementation or leave it alone. |
| Emit | Evidence, selected transitions and original source order | Replay once, lower one route, run the usual ownership and backend passes. |

The ordinary path remains useful with neither a profile nor a target price table. A proven reduction in work can stand on its own. Hardware prices cannot discharge safety obligations, and a hot profile cannot turn an illegal write into a legal one.

No compiler behavior has changed. The [search probe](examples/aot-planning/planner.rs) and [raw results](examples/aot-planning/results.txt) measure search in isolation. The other chapters distinguish runtime probes, generated seed code, static schedules and proposed Stage 3 validation.

## 1. What the experiments build on

**Revision boundary.** The source survey and measurements below use `d548c6602`. [The subsequent allocator change](https://github.com/iand675/cinch/pull/486) added birth-heap-aware [byte-buffer growth](https://github.com/iand675/cinch/blob/68e7ca21d3d1a5deba06910fcd096a84a2456423/packages/stdlib/data/bytes-builder.cinch#L74-L82) and [scoped-heap write barriers](https://github.com/iand675/cinch/blob/68e7ca21d3d1a5deba06910fcd096a84a2456423/seed/runtime/src/slots.rs#L68-L84). Recheck the incumbent under the active allocator and preserve heap affinity and barriers when admitting any replacement. Growth can already be in place. The earlier prices need revalidation before use on this runtime.

I traced the self-hosted program, library, test and benchmark paths. [Repository guidance](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/AGENTS.md#L16-L25) makes Stage 3 authoritative for optimization. These distinctions matter for implementation.

| Source on the pinned revision | What it establishes | Consequence |
|---|---|---|
| [Meta bindings](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/meta/tables.cinch#L1-L41), [rewrite reference](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/reference/12-rewrites-and-optimization.md), [seed schema](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/seed/src/meta_tables.rs#L3801-L3820) | Typed open sinks and closed reflection exist. The rewrite schema includes evidence, conditions, direction, cost delta, target and consumers. | Reuse that vocabulary. A local cost delta alone cannot price two operations sharing a conversion. |
| [Stage 3 inference](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/infer/driver.cinch#L329-L345), [elaboration](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/elaboration.cinch#L344-L358), [assumptions](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/elaboration.cinch#L424) | I found typed `CheckedRewrite` terms, guards and assumption reporting. I could not trace a general `compiler/RewriteRule` row into the Stage 3 partial evaluator. | Start with a canary that proves end-to-end ingestion. A declaration accepted by the checker is insufficient evidence of an optimizer hit. |
| [Relational planner](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/rel/physical.cinch#L141-L256) | Existing selection of a scan or static probe feeds column requests, lowering and explanations. | Copy the discipline of one decision driving emission and reporting. Its input is relational IR, earlier than residual Core. |
| [Represent lowering](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/infer.cinch#L644-L705), [views](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/represent.cinch#L1-L23) | Justifications and representation choices already influence the Core the optimizer sees. | Resolve the public instance once. A private implementation cannot change dictionary identity, type equality, exported layout or view behavior. |
| [Partial evaluation](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/partial-eval.cinch#L356-L413), [online reduction](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/partial-eval/online.cinch#L1550-L1590) | The normal path specializes dictionaries, lifts lambdas, runs two specialization rounds with another dictionary pass, then closure specialization and sometimes more reduction. Source emission has a distinct path. [Scoped algebraic rewriting](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/partial-eval/aegraph.cinch#L1-L15) already exists. | A planner embedded in every round could multiply build time and repeatedly consume its own output. Run it once on residual definitions. |
| [Shape limits](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/partial-eval/domain.cinch#L59-L72), [admission](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/partial-eval/spec.cinch#L866-L884), [pressure study](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/design/polyvariant-admission.md#L18-L37) | Depth 3, 4 free variables, 500 nodes, 6 clones per callee and 128 total govern specific PE paths. Some late callback shapes need repeat demand. | These are real limits with distinct scopes. Do not spend another 128 clones or depend on an optional seventh shape. |
| [Program emission](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/runtime-ir.cinch#L809-L845), [test](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/runtime-ir.cinch#L1231-L1246), [benchmark](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/runtime-ir.cinch#L1812-L1827), [library](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/runtime-ir.cinch#L677-L691) | The first three go from partial evaluation to binding and ANF indexing. Library emission constructs the definitions and indexes them directly here. | A hook inside PE alone misses a path. Share an explicit pre-index boundary. |
| [ANF ownership](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/anf/ownership.cinch#L1-L10), [worker settlement](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/runtime-ir/post-pass.cinch#L1288-L1325) | Borrow, consumption, frame and uniqueness facts settle over the selected definitions. Byte readership is separate. | A Core planner cannot assume access to final ownership results for code it has not emitted. Avoid a second whole-program ownership pass. |
| [Worker admission](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/partial-eval/worker-check.cinch#L32-L45), [structural costs](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/partial-eval/residual-cost.cinch#L1-L9) | A loop worker and its actual invocation are independently checked. Structural replay counts executable sites without predicting frequency or layout. | Reuse the admission model. An arbitrary private representation needs its own refinement witness. The loop checker does not supply one automatically. |

One useful prior result is the repository's [allocation lifetime study](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/design/memory-context.md#L145-L166). Its shared case measured 10.09 ns stock, 3.68 ns guided and 3.80 ns static. The authors also [found no eligible local calls in the compiler itself](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/design/memory-context.md#L1-L9). That combination argues for a cheap eligibility check and an explicit coverage study. These are previously reported numbers for a different optimization.

## 2. Draw the boundary around a decision

A **region** is a consecutive chain of saturated, resolved operations on one logical value in a straight-line block. It has a public input or a known constructor and a public exit. The result of each edit flows into at most one subsequent edit. A certified step may return an independent answer along with the successor state. A read is a step whose logical state is unchanged. The compiler preserves strict evaluation, including evaluation of ordinary arguments between steps.

* A second live version, escaping iterator, borrowed slice into mutable storage, hidden alias in a closure, unknown call, suspension, handler, spawn, join or unsupported control transfer ends the region. Materialize before the boundary. Keep the next region independent.
* Plan the arms of a choice separately, preserving the selector and guards. Return the public representation at the join. Never multiply the possible paths through a function.
* A pre-existing loop worker with a checked entry, invariant, step and exit can eventually be one candidate. Do not follow a back edge, infer a loop invariant during search, duplicate a body or unroll to a guessed trip count. A single supported operation inside a loop can still be planned per iteration.
* Reject a candidate that needs a hidden type-class change, weakens a usage or allocation obligation, introduces an unavailable worker or depends on an inaccessible body. Keep the original operation available even if it is opaque.

This leaves value in the existing inliner and partial evaluator. They expose direct calls and known arguments. They may also erase useful operation identities. In the first implementation, count the surviving sites and the misses. Suppressing ordinary inlining everywhere just to improve planner coverage would skew the comparison.

### One place to run it

```text
checked definitions, representations, target, lowering scope
    → existing reductions for this emission path
    → choose-regions(definitions, checked candidates, policies)
    → index-bindings-and-anf on the selected definitions
    → existing ownership, borrow, tail, worker and backend machinery
```

The proposed L2 contract contains compact IDs, boundary types, footprints and proof references. An L3 selection routine consumes those records. L4 owns lookup and actual Core emission. L5 supplies options, query dependencies and reports. This follows the [compiler layering and storage guide](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/AGENTS.md#L5-L25). Use dense IDs and bounded scratch storage. Never allocate a Core tree for a losing route.

Use an empty-index fast path and gather eligible head IDs in an existing traversal where possible. If no suitable pre-index pass exists on a path, account explicitly for a linear scan there. The ANF summary is too late to discover Core opportunities without rebuilding ANF. Skip automatic planning under [LoweringLocal](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/lowering-scope.cinch#L1-L17). Under Module, honor module visibility and exported ABI. Under Whole, use only admitted bodies or exported, checked entry points. Preserve source-emission provenance or disable planning on that path. An active hard pin on an unsupported path must produce a diagnostic.

**How to use ownership without a circular dependency.** First select only implementations safe for every input allowed by the local facts. Last use permits consumption of a handle. It says nothing about hidden references to the payload. A private allocation or a checked consuming operation can establish stronger local facts. Otherwise choose a shared-safe worker, possibly one already using copy-on-write. Later ownership analysis can simplify its implementation under the ordinary rules. A failed late optimization leaves a correct route. Never rerun planning to exploit a fact obtained from the plan itself.

## 3. The smallest useful extension to rewrites

An ordinary rewrite records a logical relationship. A physical implementation adds a way to execute a step and states what representation it leaves behind. Consumers that want just simplification can continue using their existing orientation and fuel. Only explicitly eligible alternatives participate in planning. A directed or conditional rule does not become an unconditional two-way equation.

Start with a compiler-private adapter over checked operations. Before adding any public schema, demonstrate a named lemma reaching Stage 3, surviving module import, appearing at a resolved call and being rejected if a side condition is absent. If the bridge is missing, implement that narrow bridge. Avoid a second authority for logical laws.

The following is an expanded record layout for the search experiment, independent of surface spelling. A direct replacement can use the existing key, worker and evidence references without a phase model. It is the information needed at admission, **not** a request for six new public tables.

```text
key       = operation ID, instantiated signature, resolved dictionary, target class
candidate = key, stable implementation ID, input state, output state,
            worker ID, preconditions, transfer, footprint, evidence reference
state     = private carrier ID, finite mode, resource obligations
footprint = additive work, allocations, copied bytes, RC traffic, code growth, Work ID
```

A library developer writes ordinary workers and proofs. A future meta binding could expose a single typed sink using existing syntax, for example `meta insert implementations [pushWitness]`. The name and witness API are proposed. A row is a request to check a worker. It cannot certify its own equivalence, promise exclusive storage, run arbitrary costing code at each call or outrank other rows by registration order. Resolve names with normal module visibility and capability checks. Deduplicate identical claims and reject conflicting identities. Cost inputs should come from compiler-owned templates or inspected worker summaries.

### Typing and evidence

Let `T` be the already resolved public type, `S` a private carrier, and `R(s,x)` a relation between its well-formed states and public values. It includes valid initialized ranges, ownership obligations and the representation invariant. The following signatures are schematic. The linear arrows describe single consumption inside a worker. For a destructive private state the entry creates a new ownership obligation. Its input follows the public calling convention.

| Worker | Required result |
|---|---|
| `enter : T → S` | Consumes an eligible handle or constructs independent state. Establishes `R(s,x)` while preserving all other live values. |
| `step : S ⊸ A → (B,S')` | If the public operation yields answer `b` and value `y`, produce that answer with state `s'` satisfying `R'(s',y)`. Preserve evaluation order, multiplicities and validity of all live answers under subsequent steps. |
| `finish : S ⊸ T` | Returns the represented value in its original public ABI. Consumes the carrier completely, including any holes or pending references. |

An update without an answer specializes `B` to unit, which can disappear in the worker ABI. An observer preserves the logical value and returns its observation. A queue pop can change the state and return a transferred item. No answer can expose storage overwritten by later edits. Admit replies first when the worker proves the answer independent, for instance a length. If the result retains a view or aliases mutable state, materialize or stop. Specify who owns the state and pending references on every rejection, exception and cancellation. Start with total steps or audited complete cleanup paths. A failure fallback must enter with the state its contract promises.

The initial implementation admits compiler-audited templates with bounded structural replay. General library registration requires a checked refinement mechanism for the whole worker protocol. A proof of equality of public results alone cannot justify a destructive store. Neither can a representational instance. Require preservation of termination, failure order, effects, strictness, evidence arguments, sharing visible to other values, drop behavior and applicable resource contracts. Reject unsupported cases, including observations of capacity when changing capacity.

Validate the emitted invocation, argument order, instantiated types, state transitions and exit against the selected evidence before committing. Replay references already checked lemmas. Normal compilation must not launch theorem search for every edge. If replay fails, discard the tentative region atomically and retain the original. A required pin fails the build. Never retry by successively weakening checks.

### What a library author writes

The following is a schematic API in ordinary Cinch notation. `Batch a` is an abstract working type with a hidden constructor. The names and signatures illustrate a possible library. They add no language forms.

```cinch
snoc: forall a. Seq a -> a -> Seq a
count: forall a. Seq a -> I64
begin: forall a. Seq a -> Batch a
push: forall a. Batch a %1 -> a -> Batch a
inspect-count: forall a. Batch a %1 -> (I64, Batch a)
finish: forall a. Batch a %1 -> Seq a

extend: Seq I64 -> I64 -> Seq I64
extend xs x =
  let ys = snoc xs x in
  snoc ys (count ys)

extend-explicit: Seq I64 -> I64 -> Seq I64
extend-explicit xs x =
  case inspect-count (push (begin xs) x) of
    (n, next) -> finish (push next n)
```

Here the sequence holds `I64` elements. The public program remains valid if the compiler sees no alternative. The explicit program illustrates the protocol available to trusted library code, or callers when deliberately exported. The two forms are interchangeable only with the checked worker laws above. A library can hide the entire working API and export only public functions and checked implementation evidence. Linear consumption constrains the handle. It does not recursively make its payload exclusive.

### Storage authority at a write

Walk an owned path from the outside inward. At each step verify that an eligible, compatible allocation can be consumed with no outstanding observer of this write. Require either a valid static proof or the runtime's applicable local uniqueness check under the actual reclamation mode. On failure, copy the necessary live range and retain its owned children before releasing the old edge. Use a fresh private destination or keep the public algorithm where no safe detach operation exists. Follow the selected child only after its parent is secured. A shallow parent copy can increase that child's reference count.

A writable slot grants access to that allocation and initialized range for the duration of the checked operation. Check layout, capacity, initialization and destruction obligations separately. A foreign observer, shared path, outstanding borrow, publication or reentrant call can invalidate an earlier permission. Never synthesize permission from a raw count, including an atomic count of one. Preserve cleanup on failure. If a checked protocol for a live hole or a partially initialized object is absent, do not span that boundary. Existing runtime helpers remain responsible for their own fallback behavior.

### Representation coherence

`Represent` still decides how the public operation and its dictionaries are interpreted. A plan may use that same carrier, a private worker on a different carrier, or a mixture separated by checked conversions. An internal buffer does not acquire a public instance. An abstract import with no exposed transition remains opaque. Crossing a nominal newtype, view proxy or foreign boundary requires explicit existing evidence. Two identical machine layouts prove neither interchangeability nor lawful mutation.

## 4. Three decisions the compiler can make without training

### Exact output size

The [byte builder](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/bytes-builder.cinch#L95-L145) defaults to capacity 64 and clamps explicit capacities to at least 16. [Each little-endian word](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/bytes-builder.cinch#L265-L276) reserves eight bytes. [Finish](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/bytes-builder.cinch#L661-L671) returns the existing allocation only if the range starts at zero and fills it exactly.

```cinch
import data/bytes-builder as bb

packet: U64 -> U64 -> U64 -> U64 -> Bytes
packet a b c d =
  let s0 = bb/new () in
  let s1 = bb/push-u64-le s0 a in
  let s2 = bb/push-u64-le s1 b in
  let s3 = bb/push-u64-le s2 c in
  bb/finish (bb/push-u64-le s3 d)
```

With a fresh, unobserved builder and all inputs evaluated, the proposed plan specializes the initial capacity to 32. The intermediate end offsets are 8, 16, 24 and 32. No reserve grows. The final buffer is exact. The source-level comparison is two backing allocations and 32 copied bytes versus one backing allocation and zero final copied bytes. Confirm the difference in emitted code before claiming any gain. Existing optimizations may already eliminate work.

A `cap` observation would distinguish the two programs. A length observation is fine with the [existing linear observer](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/bytes-builder.cinch#L137-L141). A single eight-byte payload hits the minimum capacity, so this exact plan fails. A variable-size input can overflow a size sum. Never add an extra traversal or move a failing computation to obtain a size hint. The compiler must also check the allocation and exhaustion semantics of changing the request size. If failure is observable in the applicable contract and equivalence is unproved, decline.

This case needs only a checked size summary and one local comparison. **Implement that direct version as the control.** If the general solver buys nothing on additional families, keep the direct optimization.

### Partial uniqueness and an open vector tail

[Vector push](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/vector.cinch#L768-L802) handles an empty vector, a small leaf, a missing tail, a partially full tail and a flush. For a partial tree tail it already calls `slots-ensure-unique` on that buffer. The [runtime](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/seed/runtime/src/slots.rs#L172-L248) reuses adequate fresh storage, moves a growing exclusive range, or copies shared storage with the required reference accounting. Charging an unconditional 32-slot copy to the public baseline would manufacture a speedup.

Consider the following schematic sequence. The first result has one advancing use and a scalar observation.

```text
v1 = push v0 a
n  = length v1
v2 = push v1 (encode n)
v3 = push v2 c
```

Assume a tree with 29 live tail elements, an exclusive header and a tail still reachable from an older snapshot. A proposed worker can consume the header, separate the owned tail handle and ensure the tail once. A shared buffer copies its 29 live elements. Three writes occupy slots 29, 30 and 31. The observer reads the logical length without exposing the buffer. Finish restores the header. Untouched trie nodes can remain shared. With an exclusive adequate tail, the same route can reuse it. With 31 elements the second push crosses a flush, so a no-flush route requires evidence of room or a fully checked slow path.

What fusion saves here is repeated reopening, ownership tests and reconstruction **if those survive existing lowering**. It cannot save a logically necessary first copy. If `encode` captures the old vector, can escape, or can interrupt with a live hole, stop at the public boundary unless a specific protocol proves safety. A duplicated root must be detached before deriving child permissions. A reference count on a child reached through a shared parent can be one even while multiple readers can observe it. The [nested array test](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/seed/runtime/src/arrays.rs#L904-L947) illustrates the order.

A second possible implementation holds the original vector plus a small private suffix and publishes the suffix once. It leaves even a shared tail untouched until publication. Its costs include storing new items, flushing and combining them with the original vector. Converting the whole vector to a flat array for three appends is an unbounded extra traversal and should lose when length is unknown. A distinct available comparison is [map](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/vector.cinch#L1496-L1526) versus [map-in-place](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/packages/stdlib/data/vector.cinch#L1552-L1578). Check equal element types, callback semantics, visit order, capture and storage invariants before admitting that pair. The two names do not prove a law.

### Consumer selection and existing branches

The [bundle workload](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/tooling/data/bundle-runners.cinch#L1-L28) has scalar and grouped traversal entries. [Existing dispatch](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/design/consumer-selected-streams.md#L7-L22) specializes the program's explicit demand. It does not infer general interchangeability of effectful folds. Preserve the selected lane. Where two implementations of one lane are proved interchangeable, an existing branch can establish that a bulk path has enough input. This avoids generating a new dispatcher. Reading one extra element after Halt, changing Skip behavior or reordering even one callback disqualifies a plan.

## 5. The first planner

**Select a complete checked replacement.** The planner needs an identity for the original operation or region, the worker recipe and its evidence. A recipe names the existing definitions, conversions, guards, observers and exit. It may be a single worker. Reuse the resolved operation key, checked evidence and existing compiler query dependencies. A separate public catalog of work phases is optional.

### Discovery and selection

```text
for each eligible region in stable source order
    if a required recipe applies, check it directly or diagnose failure
    otherwise keep the emitted public implementation as incumbent
    try the indexed direct alternatives or a carrier covering the region
    discard alternatives without matching evidence and complete exits
    compare complete costs against the incumbent where supported
    replay the chosen replacement once, or retain the original on failure
```

Begin with the maximal supported chain up to the next true boundary. Take the intersection of its supported carrier IDs. Try one enter, compatible steps and one finish for each common carrier. A read may return an answer while passing on the carrier. If no carrier covers the entire chain, use a separately admitted direct worker for the whole region or keep the original. Do not retry every subinterval. This can miss a good suffix. A mixed implementation can still be supplied as a checked worker or required recipe. The [search comparison](planning-review.md) measures the cost of this deliberate limitation.

Use a direct static improvement only when all relevant work and resources are no worse and at least one improves. Otherwise the first scorer runs in diagnostic mode. For a validated comparison family the simplest automatic rule is a conservative estimate of the paired difference at the same observable boundary.

```text
upper(s) = predicted_cost_difference(candidate minus incumbent, s)
         + calibrated_error_allowance(s)
replace only if max over feasible s of upper(s) < 0
```

The allowance estimates uncertainty. It provides no semantic guarantee. Require support for the whole workload range, use checked units and arithmetic, reject extrapolation and preserve the original on ties. Compare alternatives against the same incumbent. Select the most negative worst estimate and break equal wins by smaller emitted code then stable ID. A cheaper family-specific predicate may implement this same comparison. A required pin bypasses pricing entirely.

Carry a deterministic per-definition allowance for candidate discovery and scoring. Charge indexed descriptor visits, operation visits and price lookups including misses. Use bounded summaries, mark oversized buckets at indexing, cap region length and reserve before beginning a comparison. Stop without emitting an incomplete winner when fuel runs out. Hard resource contracts, code growth limits, mandatory verification and pin resolution remain separate. The proposed trial ceiling is 32 operations with two automatic alternatives and the incumbent. With a fixed carrier set, matching costs at most one compatibility check per operation per candidate after lookup. Account for discovery, proof replay and downstream compilation separately. Measure costs before choosing production fuel.

### The experiment that would justify more machinery

The remainder of this section describes an **optional broader search and pricing experiment**. The first planner requires none of its graph projections, phase tables, weighted objective or numerical trial limits. Keep these tools available for comparisons against direct replacement. Promote individual features only after they improve real decisions over the simpler policy. The weighted worked example illustrates the optional policy.

A database optimizer can amortize a large search over a costly query. Most Cinch call sites cannot. Start with a shortest path in a layered graph. Restrict each position to the public carrier and at most two explicitly admitted private modes. Each edge represents a **complete** transition including any boundary conversion, implementation, observer and required guards. Allow staying in a carrier or crossing via the public type. No free-standing conversion graph search. Resolve at most one checked template per source/destination pair in this first experiment. If multiple workers compete, give them distinct bounded modes or fall back on overflow. Avoid arbitrary registration-order truncation.

A mode must summarize everything needed to price and validate the next step. A known logical length can be a fact of the position. Extra capacity that depends on a chosen path requires separate modes or a conservative common bound. Never merge routes and keep the cheaper route's cost with the other route's spare capacity. If a necessary distinction exceeds the cap, drop the optimization.

### Search and extraction

Let a scenario describe one consistent input class for the entire region. For each transition estimate a signed delta against the corresponding public operation in the same scenario. Include entry and exit, use checked integer arithmetic with overflow causing rejection, and keep a zero-delta public route. For one additive score:

```text
cost[0,public] = 0
cost[0,other]  = infinity
for position in logical order
    for each admissible edge from s to t
        relax cost[position+1,t] with cost[position,s] + score(edge)
        record predecessor and implementation ID
charge finish for each possible final mode
recover one route using predecessors
```

For a known additive score, this search is exact within the admitted graph. For uncertain costs, keep two additive scores in the same forward walk. One uses equal scenario weights or compatible application counts. The other sums each edge’s worst scenario delta. Extract both proposals, deduplicate identical routes and include the incumbent. Prefer fewer conversions, smaller emitted code and stable IDs on internal ties. The Rust probe uses state order. The search can miss a good route. It cannot certify a win by itself.

Two endpoints suffice for an affine difference over a known interval. They do not bound discontinuities at size classes, tail flushes, cache transitions or changes in ownership. Use checked piecewise bounds, compare slopes for unbounded lengths or decline. Correlations across operations require explicit transition summaries. In particular, one copy can supply fresh storage to all following steps.

### One model from the worker to the target

Use existing checked metadata and compiler-owned read-only views. The worker's `footprint` has a small additive summary for search and a `Work` reference for final pricing. Store neither instruction latencies nor deployment frequencies in a logical rewrite. The planner consumes the following independent inputs.

| Input | Meaning | If missing |
|---|---|---|
| Worker and transition evidence | Which paths are legal, what they consume, what they leave live and what must be discharged at exit | Exclude the alternative. |
| Work summary | Ordered phases with counts, dependencies, memory streams, effects and a precise boundary for each cost | Keep an opaque incumbent. Decline an unsupported comparison. |
| Target and tuning data | Target fixes legal features. Tuning selects compatible offline prices for the CPU, core class, memory hierarchy, OS, runtime and backend. | Use portable structural comparisons only for the unsupported work. |
| Application feedback | Counts of correlated input scenarios at a semantic site, with provenance and missingness | Use static facts and require a robust decision. |
| Build policy | Resource caps, selected objective, permitted regression, pins and model versions | Use the conservative build policy. No implicit training or local CPU detection. |

A phase covers a contiguous piece of runtime work. Several operations can form one phase, and one operation can span several phases. Summarize repeated steps algebraically. Do not retain a hardware simulator in the compiler. Normalize the current implementation and each proposal to the same entry, observation and exit obligations. Build a fresh phase summary for each complete route. For example, the first detach may change the next two writes from conditional copies to private stores.

* **Compute.** Describe trip count, directional operand dependencies, independent recurrences, branch behavior, width and spill risk. A scheduled loop may hide latency across lanes. Calibrate short-loop startup and remainder separately. A scalar instruction count cannot capture this.
* **Memory.** Describe touched byte ranges, alignment, stride, reuse, pages, ownership traffic and independent roots. Count a union of cache lines for footprint and per-access splits separately. Charge serial pointer dependencies and allow overlapping independent walks only under a supported model. Include reference traffic, writes and dirty evictions where applicable.
* **Runtime and I/O.** Distinguish allocation, guards, locking, scheduler path, endpoint, transfer size, kernel calls, waits and wakeups. Measure CPU service separately from request latency. The first automatic planner stops at unsupported effects. It can optimize private preparation before the same callbacks. Combining visible writes needs an independent law that permits the changed boundaries.
* **Composition.** A complete measured phase owns all its internal work. Alternatively price its disjoint components. Sum serialized work, use a calibrated overlap model for concurrent components and decline when an unknown interaction could change the winner. Never add cache stalls to a measured worker that already includes them.

The [platform chapter](platform-costs.md) defines the shapes and the x86-64 measurements. The [calibration chapter](cost-model.md) defines the price and margin rows. Curves are keyed by the subset of the target environment relevant to that work. A supported Linux pipe curve says nothing about a Cinch fiber writing a file. An x86-64 model cannot price AArch64, and a Wasm target needs an engine contract for hardware-sensitive decisions. An offline tool can use LLVM schedules, microbenchmarks and paired compiled workers to produce a compact versioned artifact. A build performs no probing.

### Optional ratio and workload policy

After resolving pins and before scoring, start with the unmodified residual implementation. A direct static optimization may replace it when evidence proves at least one saving, no relevant cost or resource worsens and no unknown term could change the comparison. Call the resulting static choice the **incumbent**. Represent that choice as the public route in the search graph and compute all deltas relative to it. Without relevant prices or profiles this still supports exact-capacity builders and eliminated conversions. The measured policy below starts in report-only mode. Enable it independently per validated decision family.

For each complete proposal and the incumbent compute positive whole-region prices `C[s]` and `B[s]` in the same units, normally checked integer picoseconds. Include guards on both outcomes, entry, all phases, observation and required materialization. A shared-safe worker must work on every permitted input, including a scenario never observed in training. Let `M >= 1` be the validated margin on the whole comparison, and `D >= 0` an explicit per-scenario slowdown allowance for weighted selection. Use fixed-point ratios and checked cross multiplication.

```text
robust    accept if B[s] > M × C[s] for every feasible scenario s
weighted  accept if sum(w[s] × B[s]) > M × sum(w[s] × C[s])
                   and C[s] <= (1 + D) × B[s] for every feasible s
```

With no usable profile use robust selection. Rank eligible robust proposals by smallest worst total delta. Weighted selection additionally requires supported, representative joint counts, a validated deployment policy and an explicit downside limit. Rank eligible weighted proposals by smallest weighted total. Apply the downside check even to zero-count feasible regimes. In both modes summarize any unresolved range conservatively. An unbounded remainder, missing required curve or margin, incompatible units, zero baseline, overflow, exhausted budget or unsupported interaction keeps the incumbent for that comparison. Do not drop a scenario and renormalize. Prefer the incumbent on a tie. Use the same deterministic tie breakers as search for equal alternatives. No price grants permission to mutate, remove a guard or change a dictionary.

### One decision, from source to report

Take the three pushes above with a 29-element tail and adequate room. Assume the root can be consumed, a snapshot may still own the tail, and the length observer and intervening computation are certified. An open-tail worker performs a checked ensure once, keeps the successor private, then finishes. For 8-byte elements a necessary detachment copies 232 live bytes in **both** implementations. A 64-byte line model predicts four or five source lines depending on alignment. The savings must come from other surviving work. Price whole matched regions before attributing any difference to a particular check.

Here is a **synthetic policy test** with invented times and policy settings. It illustrates how a decision changes. These are not measurements of Cinch vectors.

| Joint input class | Entries per 100 | Ordinary pushes | Open tail with fallback |
|---|---:|---:|---:|
| Exclusive adequate tail | 80 | 100 ns | 80 ns |
| Shared adequate tail | 20 | 180 ns | 192 ns |

* Without application feedback, the shared scenario loses, so keep ordinary pushes. With an 80/20 profile the expected costs are 116 and 102.4 ns. At a 1.10 margin and 10% downside allowance, 116 exceeds 112.64 and the worst slowdown is 6.67%. The worker passes both tests. It still checks ownership at runtime.
* Tightening the downside allowance to 5%, raising the margin to 1.15 or losing support for the shared working set each keeps the incumbent. Changing the mix to 20/80 also keeps it. A required checked pin can still choose the worker with its fallback. An unconditional in-place pin fails without a storage proof.
* If the tail can start at 31, include the flush outcome or reject the no-flush worker before ranking. If a snapshot of the intermediate vector escapes, split the region before estimating. If a private packed form introduces a conversion, price its full lifetime. In the [packed traversal example](platform-costs.md), six passes save time yet fail the margin and seven pass.

A diagnostic for the weighted case should be reproducible from the decision record.

```text
Batch.extend / Fast   automatic   vector.open-tail-cow.v1
  entry 29/32   root consumed   tail unknown   keep ensure-unique
  workload 80:20   price family synthetic-v1   complete routes 2
  ordinary 116000 ps   open 102400 ps   margin 110/100   downside cap 10/100
  finish at public return   evidence replay required
```

### Experimental graph budgets

| Proposed trial limit | What is charged |
|---|---|
| 32 positions, 3 modes including public, 2 scores | At most 288 edge inspections and 576 score relaxations per full region, plus exit, backtracking and complete-route pricing. The Rust probe runs the two walks separately. |
| 8 indexed descriptors per operation, including rejected descriptors | Lookup uses a prebuilt key and overflow marker. An oversized bucket disables automatic choice there. Exact pins have a separate direct ID lookup. |
| 4 automatic regions per definition | Reserve up to 2,304 relaxations and 1,536 detailed curve reads in stable source order. Stop before starting a region that cannot fit. Long chains split at public boundaries. |
| 4 joint scenarios per region | At most 1,152 edge/scenario summaries plus up to 12 terminal summaries for three exits. Reuse each across scores. Keep envelopes for unresolved regimes or abstain. |
| 3 complete routes including incumbent, 8 summarized phases per route, 4 price reads per phase and scenario | At most 384 detailed curve reads per region, plus one margin lookup per alternative. Count entry and exit within the eight phases. Combine only with a valid summary. If a necessary phase cannot fit, decline that comparison. |
| At most 128 added residual Core nodes per definition and 32 per region | Reserve before materialization. No new PE clones, no recursive respecialization, no speculative backend runs. Charge private helper bodies too, including a newly reachable out-of-line worker. |
| One bounded replay per selected region | Cap proof references and traversal of changed terms, initially 512 visits per region. Never silently truncate verification. Exhaustion keeps the original or rejects an active hard pin. |

For a chain of length `n`, mode count `k` and score count `p`, search takes `O(p n k²)` time and `O(p n k)` predecessor storage. This assumes pre-indexed, constant-cost transitions. With variable limits, also charge O(n k² × scenarios) for shared edge summaries and O(routes × scenarios × phases × reads) for detailed pricing. Scan at most 32 positions to summarize each recovered route. These limits are trial settings. Measure build time separately. With two scores, 32 positions and three modes, even four-byte predecessor records take only 768 bytes. That excludes the catalog, emitted terms, diagnostics and compiler heap. Exact replay requires a linear walk and normal validation.

A whole compilation still pays for catalog construction, candidate discovery, indexing misses, cache dependencies, evidence, changes in downstream optimizer load and generated code. For `H` residual heads and `D` eligible definitions, the proposed automatic search cap is `2304 D` relaxations plus a linear head scan with bounded probes. This is **not a wall-clock bound**. Use per-definition budgets to avoid parallel discovery order changing code. Do not spend a mutable global first-come budget. Report total growth against the module and disable broad rollout if it accumulates unacceptably. A small exponential search per call is still unacceptable.

## 6. Pin a function or branch

Support one required recipe per selected function or existing arm in the first version. Use a versioned plan file as an explicit build input. This requires no new Cinch grammar and lets a target-specific build choose a policy. Existing attributes can later reference a named policy if the file proves awkward. The proposed workflow is to compile with explanations, select a reported definition or arm, export the recipe, review it and add it to the build. The following TOML is illustrative. The two examples select different functions.

```toml
version = 1

[[pin]]
function = "Codec.packet"
mode = "require"
plan = "bytes.exact-32.v1"

[[pin]]
function = "Batch.extend"
arm = "mode.Fast"
mode = "require"
plan = "vector.open-tail-cow.v1"
```

A named recipe resolves to a checked graph of implementation IDs with entry, step, observer, boundary, exit and guard policy. The compiler-generated file additionally records the package and module identity, normalized input fingerprint, relevant dictionary and operation identities, target predicate and recipe version. Use a semantic selector such as a match on parameter `mode` and resolved constructor `Fast`. For an `if`, use the normalized predicate and polarity under its enclosing path. The strings above are display names. Never select by line number, cost rank, block number or the hash of an entire compiler build.

* **Function pin.** Capture all region routes in the function and their public boundaries, including deliberately unchanged sites. A one-region function has a one-route recipe. Unrelated callees are outside the pin.
* **Branch pin.** Constrain only the selected arm after the guard succeeds. Siblings remain free. Reject an overlap with a function recipe unless both specify identical routes on the overlap. Reject ambiguous anchors, conflicting recipes, changed semantics and unexpected missing regions. Report the two spans and the differing decisions. No implicit priority.
* **Required versus preferred.** A required pin bypasses profitability and automatic search fuel. It still pays bounded resolution, emission, evidence and resource checks. Failure is a compilation error. A deferred preference mode could try that same recipe and fall back with a recorded reason. A pin is a request for an algorithm, never an assumption about the input.
* **Ownership and guards.** A pin on `open-tail-cow` includes the permitted ownership test and fallback. A strict guard-free route needs a static storage proof. A shared-capable function cannot demand unconditional destructive reuse. A pin on existing public code can still contain its ordinary runtime checks.
* **Optimization stability.** Resolve anchors on checked source before reduction and carry a stable origin through transformations. For required pins, protect just the selected decision until replay. If origin preservation is unavailable, diagnose an unsupported pin. Do not silently block inlining or cloning to keep the benchmark easy to identify. A removed arm, unsupported build mode or unavailable imported worker is an explicit error for an applicable hard pin. Inactive target predicates are reported as inactive. Imported clients cannot replace a provider's pinned implementation behind its ABI.
* **What stays fixed.** Verify the selected route again at the last Cinch boundary that can replace it. Later ordinary machine optimization may inline, schedule or eliminate redundant work. A pin promises no cycle count, register assignment or literal assembly. For requirements such as no reachable allocation on success, use a separate [generated-code assertion](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/design/allocation-contracts.md).

Example of proposed output:

```text
Batch.extend  match mode / Fast   required   vector.open-tail-cow.v1
  public → open tail → push → length → push → finish
  tail ownership unknown   keep ensure-unique   trie untouched
  lookup 1   search 0   replay passed
Batch.extend  match mode / Slow   automatic   public
  intermediate value escapes to retain
```

Resolve an applicable required pin before any static profitability choice. A price or profile change can alter the explanation of a required route without making its selection depend on that price.

The same report should show rejected candidates, evidence IDs, estimated costs by input class, limits hit and final materialization sites. Keep compact counters by default. Retain complete term journals only when requested. An explicit `explain` run should reproduce the same decisions.

Cache each choice by normalized residual input, scope, target, resolved instance, compiler policy version, relevant pin, consulted application profile slice, relevant tuning fields, objective, budget policy and the version of each consulted candidate, price and margin bucket, **including empty lookups**. Otherwise adding the first worker silently leaves old code cached. A required pin must revalidate the evidence and recipe on cache hits. Use [the existing query machinery](https://github.com/iand675/cinch/blob/d548c660242e2a81795b11788405c56d9da04403/compiler/cinch/query/compiler.cinch#L1-L18) where it controls the path and include an equivalent fingerprint in worker cache validity. Preserve deterministic outcomes across cold, warm and parallel builds.

## 7. Try to break the cost model

**Scope correction.** This historical experiment scores entire strings including snapshots. Real discovery ends at a retained snapshot. See the [boundary-corrected experiment](planning-review.md) before drawing conclusions about the need for graph search.

I built a [standalone Rust probe](examples/aot-planning/planner.rs) for indexed, linear regions. This isolates proposal generation and its worst-total objective before any platform support or margin test. Every price below is synthetic. The two columns within a pair describe two consistent input classes. They are deliberately small enough to compute by hand. A route starts and ends public. Switching private modes pays both boundaries.

| Operation | Public P | Suffix S | Dense D |
|---|---:|---:|---:|
| Enter | 0 | 2 | 6 / 14 |
| A · append | 4 / 8 | 1 | 1 |
| L · length | 1 | 1 | 1 |
| R · reverse | 10 / 14 | unavailable | 2 |
| K · keep snapshot | 1 | unavailable | unavailable |
| X · adversarial crossover | 10 / 30 | 2 / 22 | 3 / 5 |
| Finish | 0 | 4 | 2 |

**A local worst case loses a real opportunity in this model.** For `AR`, the public costs are 14 and 22. Staying dense costs 11 and 19, saving 3 either way. The first step's worst delta is +7 and the second's is −8. Add 2 to finish and the local method sees +1. It combined the expensive entry from one class with the smaller reversal saving from another. A complete-route comparison recovers the win.

**The average can hide the right alternative.** For `X`, dense has deltas +1 and −9. Suffix has −2 and −2. A search minimizing the sum proposes dense. Validation against both classes discards it and keeps public, missing suffix. A second search using conservative edge scores proposes suffix. This is why the proposed limit is two scores.

**Forced boundaries matter.** Four appends in a single suffix cost 10 versus public 16 in the first class. Two independent pairs cost 8 each, tying the public route in that class. A 32-step cut can hide an analogous opportunity. A kept snapshot also requires a public boundary. The experiment treats K as a mandatory public position within the same scoring horizon. A production split can be more conservative because it scores each side independently.

### Exhaustive check

Enumerate the empty trace and all traces of length one through six. For each trace, independently enumerate all assignments of the three carriers, discarding illegal operations. Compare the chosen path to the oracle minimizing the worse of the two full-route deltas. A missed win means the oracle strictly improves both cases while the policy keeps public. Suboptimal includes missed wins. Tied optima count as matches.

| Candidate search | Missed wins out of 5,461 ALRK traces | Missed wins out of 19,531 ALRKX traces | Suboptimal on ALRKX | Largest gap in cost units |
|---|---:|---:|---:|---:|
| Worst per edge | 890 | 890 | 2,582 | 7 |
| Sum across classes | 0 | 1,397 | 6,858 | 10 |
| Both proposals | 0 | 0 | 440 | 4 |
| Both plus each individual class | 0 | 0 | 0 | 0 |

The expanded set includes the first set. The per-edge DP also matched exhaustive enumeration of its own additive objective in every case. The four-proposal result has no general optimality guarantee. For example, with three possible routes having deltas `(-10, 0)`, `(0, -10)` and `(-4, -4)`, each endpoint and the sum prefer an extreme. If the balanced route pays a different early penalty in each class, the per-edge score can miss it too. Tracking all nondominated scenario totals can grow exponentially. Accept the measured misses and retain an escape through a checked pin.

### What the timings actually buy

Medians in nanoseconds per region from [this run](examples/aot-planning/results.txt). Optimized Rust on shared x86-64 Linux, 11 batches of 32,768 calls using 256 seeded inputs per length. Each input already has its candidates. Noise is substantial. The raw output includes minima and maxima.

| Operations | Sum only | Two proposals | Four proposals | Read a pinned route |
|---:|---:|---:|---:|---:|
| 4 | 249 | 494 | 1,606 | 10 |
| 8 | 563 | 1,354 | 3,263 | 36 |
| 16 | 1,547 | 2,861 | 8,274 | 117 |
| 32 | 2,681 | 5,786 | 15,791 | 231 |

Ten thousand eight-step regions at the measured two-proposal median would spend about 13.5 ms in this kernel alone. The count is hypothetical. The probe excludes Stage 3 discovery, compiler data structures, evidence, origin matching, Core emission, LLVM, cache invalidation and any runtime performance gain. Its pin check validates lengths, legal transitions and costs only. Those nanoseconds say nothing about full proof replay. No end-to-end Cinch speedup or build-time budget has been established.

### Reproduce

From the repository root with Rust available:

```sh
rustc -O -D warnings design/examples/aot-planning/planner.rs -o /tmp/cinch-plan
/tmp/cinch-plan
cargo test --locked --manifest-path seed/runtime/Cargo.toml --lib slots::tests -- --test-threads=1
cargo test --locked --manifest-path seed/runtime/Cargo.toml --lib nested_update_via_take_and_put -- --test-threads=1
```

All five slot tests and the nested-array test passed on the pinned checkout. These exercise current runtime mechanics. They do not execute the proposed planner. The probe also asserts rejection of a forced private snapshot, an unsupported reversal, malformed routes, oversized regions and exhausted search fuel. It accepts a legal but expensive pin.

## 8. What would make me abandon or shrink this design?

| Failure mode | Test and response |
|---|---|
| Hardly any chains survive PE | Collect a census of heads, chain lengths, eligible transitions and early stops on the self-hosted compiler, stdlib and real clients. Compare pre- and post-PE counts offline. If the post-PE count is tiny, prefer a targeted earlier optimization. |
| The optimizer spends more finding work than doing it | Compare off, eligibility only, dry search, emission and final codegen. Measure unproductive modules separately. Reject a design requiring another global ownership solve, an unbounded table join or Core cloning per alternative. |
| The static estimate rewards an already-eliminated copy | Compare reachable Stage 3 code and allocation counts against stock, hand-selected and best simple local versions. A model counting eliminated operations is miscalibrated. |
| A tiny win destroys other optimizations | Check lost inlining, tail calls, CPR/CSR, vectorization, dictionary sharing, peak live bytes and text size. Hard pins that block reduction can cost more than they save. Include the price of keeping a worker reachable. |
| A safe graph has an unsafe extraction | Mutate argument order, guard, capture, exit, dictionary, threshold and observer independently. Check shared grandchildren, aliasing through other arguments, weak/foreign references, atomic storage, exceptions, zero-length inputs and capacity boundaries. Reject all unsupported transitions. |
| Cost depends on the path through a loop or DAG | Use the baseline across joins and shared uses. Only add a new summary or mode when a measured workload warrants it. Local optimality says little about a branching program. |
| Pins become brittle optimizer internals | Golden tests for harmless renaming and formatting, a changed predicate, duplicate arms, deleted workers, cross-target imports, stale profiles, disabled optimization and conflicting pins. Export semantic recipes. Keep mechanical worker numbers out of source. |
| Every new library invalidates every client | Test adding a worker to an unrelated bucket, the first worker to an empty consulted bucket and a corrected proof for a pinned implementation. Only relevant consumers should rebuild. |

### Evidence that changes the design

| Pilot | Observation | Decision it supports |
|---|---|---|
| [Ownership and size](profile-guided-planning.md) | Identical size and sharing marginals hid a 1,024-fold difference in detached words per pair. | Preserve joint entry scenarios and transition histories. |
| [Byte builder](cost-model.md) | On 49 fixed-worker shapes the guarded replay saved 4.89% of summed medians versus repeat, yet missed a useful switch. | Check the selected linked implementation and measure missed opportunities as well as regressions. |
| [Platform repeat](platform-costs.md) | Four and six arithmetic chains exchanged rank with a byte-identical executable. Holding out random-walk spans gave 34.64% median error. | Fit a decision margin across sessions and leave holes around unvalidated transitions. |

The [214-case catalog](examples/aot-planning/cases.csv) covers 532 operation entries across twelve domains. It is a source of counterexamples. For A01 check a saved prefix and snapshot cost. For B01 check retained siblings in a tree. For F01 vary alignment and working set on a dense matrix. For G05 keep an older disjoint-set forest alive through path compression. For M01 preserve the writer's visible emission contract. Keep M20 as a control where ordinary constructor reuse may already suffice. Count a missed opportunity separately from a rejected unsafe plan.

### Implementation sequence and stop conditions

1. **Observe first.** Trace a checked rule into the actual consumer. Add inert counters beside existing traversals for the byte-builder, vector and stream families. Take paired cold and warm baselines on program, test, benchmark and library emission. Include an unrelated edit in a large workspace. Do not retain candidate graphs by default.
2. **Implement the simple control.** Prove the builder capacity change under the actual semantics. Compare a direct local decision with a whole-region carrier and keep the graph solver as an offline challenger. For vectors measure shared headers, exclusive headers with shared tails, fresh tails and flushes at lengths 31, 32, 33 and repeated boundaries. Verify old snapshots, reference counts and leaked allocations. If existing code already wins, record that and stop optimizing that case.
3. **Add admission, explanations and pin replay together.** Require evidence and independent checks before publishing even a single alternate route. Build Stage 3 inspection tests for one required function recipe, one arm and a deliberately impossible pin. Verify identical choices across clean, incremental and reordered parallel builds. Run the fixed-point and applicable Stage 3 gates before shipping.
4. **Run pricing in diagnostic mode.** Freeze tuning artifacts, train application profiles separately and compare predictions to paired Stage 3 variants on held-out workloads and machines. Add one supported family at a time. Test missing and stale rows, new target triples, opposite sharing distributions, altered schedules, branch pins and pricing budget exhaustion. Check selected Core and observable behavior with scoring disabled and every table missing.
5. **Gate automatic release use on evidence.** Suggested initial targets are no automatic work in Local mode, at most 1% median and 3% p95 additional release build time, at most 2% peak compiler memory increase and 1% text growth on the representative suite. Use paired repeated builds and report variance. Investigate individual regressions even if averages pass. Require convincing wins over the simple control on two independent families. Keep the planner opt-in if the signal is inconclusive.

A full Cascades memo, global equality saturation, speculative runtime multiversioning, automatic training and new editing syntax all remain outside this first implementation. The design is general over the **operation and carrier**, deliberately limited in the **control flow** it searches. The strongest reason to expand it would be measured missed opportunities that simpler checked transformations cannot recover.
