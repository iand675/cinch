# Runtime upgrades and temporal contracts

Long-running services fail during updates when new code misreads old in-memory state, and concurrent protocols fail in production when separate design specs drift away from the shipped code. Cinch addresses both problems directly inside your module source:

1. **Checked schema upgrades (`Upgrade`):** relate an old and new state type with a linear migration (`Old %1 -> New`), enforce field-compatibility rules via `meta rule`, and pair with runtime version-activation primitives (`cinch_evo_*`) and safe slot wrapping (`compiler/WrapFn`).
2. **Temporal verification (`machine`, `#[invariant]`, `#[liveness]`, `#[refines]`):** check state invariants, liveness guarantees, and protocol refinements over the exact Cinch functions your program runs.

The compiler records discharged evidence in the module's binary `.cpk` package and build manifest (`.manifest.json`), refusing any claim it cannot establish.

# Schema upgrades and live wrapping

Instead of introducing a dedicated upgrade syntax, Cinch models state migrations with a standard `Upgrade` signature and validates additive views with relational `meta rule` checks.

## Declaring linear migrations (`instance Upgrade`)

An `Upgrade` instance defines how to consume an old state value once (`%1`) and produce the new state, plus an optional reverse migration for live rollback:

<!-- cinch:run exit=0 -->
```cinch
signature Upgrade old new
  migrate: old %1 -> new
  rollback: new %1 -> old

data StateV1 = { value: Nat }

data StateV2 = { base: Nat, delta: Nat }

instance Upgrade StateV1 StateV2
  migrate s = StateV2 { base = s.value, delta = 0 }
  rollback s = StateV1 { value = s.base + s.delta }

#[inline(never)]
view-v2: StateV2 -> Nat
view-v2 s = s.base + s.delta

main: Int
main = if view-v2 (migrate (StateV1 { value = 5 })) == 5 then 0 else 1
```

Marking live entry points `#[inline(never)]` (or `#[wrappable]`) stops callers from inlining a stale function body before a slot swap.

## Migration obligations and compatibility

Every `Upgrade` migration obeys strict ownership and structural checks:

- **Linear forward migration (`Old %1 -> New`):** `migrate` must consume the old state exactly once and return the new state. Any mismatched signature fails typechecking:

<!-- cinch:reject contains="type mismatch" -->
```cinch
signature Upgrade old new
  migrate: old %1 -> new

data StateV1 = { value: Nat }

data StateV2 = { base: Nat }

instance Upgrade StateV1 StateV2
  migrate s = s

main: Int
main = 0
```

- **Linear rollback (`New %1 -> Old`):** `rollback` must consume the new state once and return the old state, authorizing live rollback across a state representation change.
- **Additive compatibility checks (`meta rule`):** When you evolve a state type without writing a custom migration, a `meta rule` over `meta/fields` verifies that no field was removed or retyped and emits a `compiler/Diagnostic` error otherwise:

<!-- cinch:reject contains="incompatible field change" -->
```cinch
import meta/compiler (diag)

meta table AdditiveView = { old_ty: Symbol, new_ty: Symbol }

data StateV1 = { value: Nat }

data StateV2 = { value: Int }

fact AdditiveView { old_ty = 'StateV1, new_ty = 'StateV2 }

meta rule check-additive-view = do
  req <- package/AdditiveView
  old-f <- package/meta/fields { owner = req.old_ty }
  new-f <- package/meta/fields { owner = req.new_ty, name = old-f.name }
  guard (old-f.field_type /= new-f.field_type)
  insert compiler/Diagnostic (
    diag/error "incompatible-field-change" new-f.span
      ("incompatible field change on `" <> new-f.name <> "`: write an explicit Upgrade instance")
  )

main: Int
main = 0
```

- **Additive changes and layout drift:** Purely additive field changes pass compatibility checks without a manual migration. Changing a type's `#[repr(...)]` alters its ABI layout and `.cpk` interface hash, marking downstream dependents stale until recompiled.

## Live instrumentation and slot wrapping (`compiler/WrapFn`)

Teams often need live telemetry, retry middleware, or deterministic test stubs without manually threading wrappers through every caller. Rather than relying on runtime reflection proxies, Cinch compiles function wrappers statically through the `compiler/WrapFn` table.

| Mode | Purpose | Soundness guarantee |
| --- | --- | --- |
| `Observe` | Telemetry, logging, and spans | Receives read-only `%borrow` views; cannot mutate arguments, alter control flow, or pollute pure signatures (uses write-only `[Telemetry]` sinks, forbidden in `#[constant-time]`). |
| `Around` | Retries, auth checks, and caching | Preserves the target's exact type, effect row, `%1` linearity, and totality; rejected (`E-META-WRAP-VERIFIED`) on verified `machine` or `#[rewrite]` functions unless marked `#[allow-wrap]`. |
| `MockReplace` | Test-only stubbing | Sets `exclusive = True` to catch duplicate mocks (`E-META-CONFLICT`) and fails in production builds (`E-META-MOCK-IN-PROD`). |

Wrappers targeting functions inside the current package inline directly at Step 3 (`target$inner` calling convention). Wrappers targeting precompiled dependencies apply at Step 4 `world` linking through native `--wrap` linker flags or Mach-O thunks; annotate exported targets with `#[wrappable]` or build dependencies with `--preserve-wrap-hooks` so cross-module inlining does not bypass them.

```cinch
import meta/compiler (wrap)

meta rule trace-hot-slots = do
  fn <- package/meta/functions
  guard (has-attr fn.symbol "wrappable")
  insert compiler/WrapFn (
    wrap/observe fn.symbol 'telemetry/record-span
      |> wrap/priority 10
  )
```

To protect allocation-critical paths or cryptographic code from any `Observe` or `Around` advice, annotate the function or module with `#[no-instrument]` (or `#![no-instrument]`).

## Recorded interface evidence

Checking writes `Upgrade` instance facts, `WrapFn` bindings, and state-machine evidence into the binary `.cpk` package archive (schema version `11`). You can inspect the recorded interface metadata as JSON through the CLI:

```sh
cinch iface dump --json build/main.cpk
```

# CLI workflow (`cinch hotpatch` and `cinch meta`)

Use the CLI to inspect, verify, bundle, and roll back live-patchable modules alongside relational metadata:

| Command | Purpose |
| --- | --- |
| `cinch hotpatch inspect <file.cinch> [--json]` | Typecheck `<file.cinch>` and print registered slots, state schemas, verified `Upgrade` instances, foreign C exports, and ABI layouts. |
| `cinch hotpatch verify <old.cinch> <new.cinch> [--json]` | Check cross-revision compatibility: slot preservation, `state_repr` transitions, linear migrations, rollback authorization, and dependent staleness. |
| `cinch hotpatch bundle <file.cinch> --out-dir <dir> [options]` | Compile a content-addressed native shared library (`.so`/`.dylib`) and atomically publish `<dir>/<Module>.hotpatch.json` (plus `<Module>.hotpatch.history.json`). |
| `cinch hotpatch watch <file.cinch> --out-dir <dir> [--interval-ms <N>]` | Watch `<file.cinch>` and re-bundle + atomically swap the manifest on save; failed compiles leave the previous active epoch untouched. |
| `cinch hotpatch rollback <manifest.hotpatch.json> [--json]` | Atomically publish the prior authorized revision from `<Module>.hotpatch.history.json` into the active manifest. |
| `cinch meta inspect package/meta/machines` | Print every checked `machine` summary, state count, edge count, and cap status. |

# Standard library (`effect/evolution`) and runtime (`cinch_evo_*`)

The standard library module `effect/evolution` wraps the runtime's `cinch_evo_*` C ABI behind typed handles such as `EvoModule` and `EvoVersion`:

- **Live bundle loading and manifest watching:** `evo-bundle-load` opens a shared library with `RTLD_NOW | RTLD_LOCAL` so coexisting revisions never collide globally. `evo-watch-poll` checks an atomically updated `.hotpatch.json` manifest and activates new epochs, running migration callbacks when `state_repr` changes.
- **Frame-guarded dispatch:** `evo-call0` through `evo-call4` and `evo-call-state` enter a tracked frame on the active epoch, invoke the exported slot, and exit cleanly so retired shared libraries unload only once zero live frames remain.
- **Authorized rollback:** `evo-rollback` restores the previous epoch and runs the authorized rollback callback across state representation changes, returning `Err EvoOldOverNewState` (`-4`) if no reverse transition exists.

You can also call the low-level `cinch_evo_*` C ABI directly via `foreign import ccall` under `[Global, IO r]`:

<!-- cinch:run exit=0 -->
```cinch
foreign import ccall "cinch_evo_module_new" evo-new: I64 -> [Global, IO r] I64
foreign import ccall "cinch_evo_version_new" evo-ver: I64 -> I64 -> I64 -> [Global, IO r] I64
foreign import ccall "cinch_evo_current_version" evo-cur: I64 -> [Global, IO r] I64
foreign import ccall "cinch_evo_update_begin" evo-beg: I64 -> I64 -> [Global, IO r] I64
foreign import ccall "cinch_evo_add_replacement" evo-add: I64 -> I64 -> I64 -> [Global, IO r] I64
foreign import ccall "cinch_evo_mark_complete" evo-cmp: I64 -> I64 -> I64 -> [Global, IO r] I64
foreign import ccall "cinch_evo_activate" evo-act: I64 -> [Global, IO r] I64

main: [Global, IO r] Int
main =
  let m = evo-new 0
      v1 = evo-ver m 0 0
      b = evo-beg m v1
      _ = evo-add b 0 v1
      _ = evo-cmp b 1 0
      _ = evo-act b
      v2 = evo-ver m 1 0
      u2 = evo-beg m v2
      _ = evo-add u2 1 v2
      act = evo-act u2
      cur = evo-cur m
  in if act == -2 then (if cur == v1 then 0 else 1) else 2
```

In this program, `v1` activates cleanly, while `u2` is incomplete: `cinch_evo_activate` returns `-2` and leaves `v1` active. Key runtime error codes across `cinch_evo_*` include:

| Code | `EvoError` | Meaning |
| --- | --- | --- |
| `-1` | `EvoNoHandle` | Unknown module, version, update, or frame handle. |
| `-2` | `EvoIncompleteUpdateSet` | Incomplete update set rejected before activation. |
| `-3` | `EvoTargetUnavailable` | Target instruction or capability requirement failed compatibility check. |
| `-4` | `EvoOldOverNewState` | Attempt to resume old code or roll back over migrated state without an authorized reverse transition. |
| `-5` | `EvoInvalidUpdate` | Invalid update set or live `state_repr` mismatch. |
| `-6` | `EvoRetainedCode` | Cannot drop a code version while live frames still execute it. |
| `-7` | `EvoUnsafeDeopt` | Deoptimization cannot transfer linear (`%1`) obligations safely. |
| `-8` | `EvoBundleLoadFailed` | Shared library `dlopen` or symbol `dlsym` lookup failed. |
| `-9` | `EvoManifestInvalid` | Unreadable or malformed `.hotpatch.json` manifest. |
| `-10` | `EvoMigrationFailed` | Missing or incompatible live state migration callback. |
| `-11` | `EvoNoRollback` | No previous revision is available on the rollback stack. |
| `-12` | `EvoQuiescenceRequired` | `drain` strategy activation refused while live frames remain active. |

See [`examples/hotpatch/`](../examples/hotpatch/README.md) for four runnable live-migration examples and [`examples/game-playground/`](../examples/game-playground/README.md) for a live-hotpatchable OpenGL arena game.

Active frames retain their code version (`cinch_evo_frame_enter`, `cinch_evo_version_retired`) until all in-flight calls drain.

<span class="support-tag support-tag--planned">Coming soon</span> **Operator-facing upgrade CLI and rollout tooling.** There is no `cinch upgrade` service supervisor, package activation command, or distributed rollout controller yet; driving `cinch_evo_*` directly from compiled code is the current workflow.

# Temporal contract declarations

Checking temporal invariants on a function or state machine does not require a separate specification sublanguage. Cinch attaches temporal checks directly to ordinary typed functions using attributes:

- **`#[invariant(target, assume = ...)]`** checks safety (`always`) or stability (`stable`) on a mutable-state function or `machine`.
- **`#[liveness(target, kind = ..., assume = ...)]`** checks `eventually`, `leads_to`, `recur`, or `fair_handoff`.
- **`#[refines(Concrete, Abstract, measure = ...)]`** checks stuttering simulation from a concrete `machine` to an abstract specification `machine`.

Because temporal predicates are ordinary Cinch functions, they receive full typechecking, LSP hover, and go-to-definition.

<!-- cinch:run exit=0 -->
```cinch
countdown: Mut region Nat -> Int -> Nat
countdown m n =
  if n == 0
  then copyOut m
  else
    let _ = refSet m 3
    in countdown m (n - 1)

#[invariant(countdown, assume = copyOut m < 5)]
loop-inv: Mut region Nat -> Bool
loop-inv m = copyOut m < 5

main: Int
main = 0
```

The checker walks the state transitions over borrowed mutable state (`Mut`) and verifies the invariant at every step. Discharged contracts appear in `build/<entry>.manifest.json` under `temporal.contracts`:

```json
{
  "temporal": {
    "contracts": [
      {
        "assumptions": ["assume (copyOut m < 5)"],
        "contract": "loop-inv",
        "definition": "countdown",
        "formula": "always (copyOut m < 5)",
        "kind": "safety",
        "result": "verified (the invariant holds at every step: 2 transition(s) of the state, 1 discharged by the inductive step)"
      }
    ]
  }
}
```

Any write transition that breaks the invariant fails checking with the offending line, written value, and violated formula:

<!-- cinch:reject contains="is falsified by the step" -->
```cinch
countdown: Mut region Nat -> Int -> Nat
countdown m n =
  if n == 0
  then copyOut m
  else
    let _ = refSet m 9
    in countdown m (n - 1)

#[invariant(countdown, assume = copyOut m < 5)]
loop-inv: Mut region Nat -> Bool
loop-inv m = copyOut m < 5

main: Int
main = 0
```

```text
cinch: 6:13: temporal safety: the contract `loop-inv` on `countdown` is falsified by the step at 6:13: the write leaves the state `9 < 5` false, so `always (copyOut m < 5)` fails at this transition (in main.cinch)
```

# The checked temporal fragment

Cinch checks temporal properties across three surfaces: borrowed mutable-state functions, explicit-state `machine` declarations (including `#[refines]` simulations), and concurrency primitives (`withScope`, fair `MVar`, and `effect/stm`).

| Kind | Operator | Checked today |
| --- | --- | --- |
| `safety` | `always` | On `Mut` functions: inductive invariant at entry and across every write transition. On `machine` declarations: exhaustive bounded BFS over every reachable state, reporting a shortest counterexample trace on failure. |
| `safety` | `deadlock_free` | On `machine` declarations: verifies every reachable state has at least one enabled outgoing transition, or prints a shortest path to a deadlocked state. |
| `stability` | `stable` | On `Mut` functions: verifies footprint invariance across untouched transitions. On `machine` declarations: verifies that once `P` holds, no reachable transition makes `P` false. |
| `liveness` | `eventually` | On `withScope` functions: discharges finite structured-scope obligations (`joined`, `cleanup`). On `effect/concurrent/mvar` functions: discharges `fair_handoff` automatically from FIFO mutex and queue fairness (`effect/stm` requires an explicit `assume`). On `machine` declarations: checks absence of fair cycles avoiding `Q` via Tarjan SCC and Emerson-Lei fairness checking. |
| `liveness` | `leads_to` | On `machine` declarations (`(P) ~> (Q)`): verifies that from every reachable `P`-state, every fair infinite run reaches a `Q`-state, or prints a fair-cycle lasso counterexample. |
| `recurrence` | `recur` | On recursive functions: structural recursion at every cycle. On `machine` declarations: verifies `Q` holds infinitely often on every fair run. |

Claims outside these fragments receive a named check-time refusal. Because `liveness` cannot prove that external I/O or network calls eventually succeed, external guarantees require an explicit `assume` clause.

# Explicit-state machines (`machine`)

A `machine` block defines a finite-state transition system directly in Cinch using the exact data types, refinements, and functions your program executes:

```text
machine Name
  state = StateType
  init = initialStateExpr
  actions = [act1, act2, ...]
  fair = [act1]                 -- optional: weak fairness (WF)
  strong_fair = [act2]          -- optional: strong fairness (SF)
  symmetry = [NodeType]         -- optional: type-checked symmetry reduction
  max_states = 4096             -- optional: BFS exploration cap (default 4096)
  observe = projectionFn        -- optional: observation function
```

## Action signatures and finite parameter domains

Each action in `actions` is a pure Cinch function whose last parameter is `StateType`, returning one of three shapes:

- `... -> StateType -> StateType` for an unconditionally enabled deterministic step.
- `... -> StateType -> Option StateType` for a guarded step (`Some next` enabled, `None` disabled).
- `... -> StateType -> List StateType` for a non-deterministic step (`Nil` disabled).

The model checker automatically enumerates any prefix parameters before `StateType` from their types, up to 1,024 combinations per state (with each individual domain capped at 256 values):

| Parameter type | Enumerated domain |
| --- | --- |
| `Bool` | `[False, True]` |
| `Unit` | `[()]` |
| Nullary `data` enum | All declared constructors in declaration order |
| `Fin n` (static numeral `n <= 256`) | `0 .. n - 1` |
| `{ x: Nat \| lo <= x && x <= hi }` (`hi - lo <= 256`) | `lo .. hi` |
| `Option T` (finite `T`) | `None`, then `Some v` for every `v` in `T` |
| Tuples `(A, B, ...)` of finite types | Lexicographic Cartesian product |
| User records or ADTs with `data/finite/Finite` | Evaluates `enumerate ()` at check time (up to 256 values) |

Unbounded parameter types (such as bare `Nat`, `String`, or `List a`) and unhashable state fields (closures, thunks, `codata`, `Mut`, `MVar`) are rejected instead of silently truncated. For large-state randomized simulation with integrated shrinking over the same pure actions, use `prop-check-machine` in `effect/test/property`. See [Chapter 30](30-tla-plus-guide-and-value-domains.md) for the complete value-domain matrix and TLA+ comparison.

## Machine invariants, fairness, and stuttering invariance

An `#[invariant(Machine)]` or `#[liveness(Machine)]` function inspects states with normal Cinch expressions:

<!-- cinch:run exit=0 -->
```cinch
data Pool =
  { queued: Nat
  , running: Nat
  , done: Nat
  }

accept: Pool -> Option Pool
accept s =
  if s.queued + s.running < 2
  then Some (Pool { ..s, queued = s.queued + 1 })
  else None

start: Pool -> Option Pool
start s =
  let q = s.queued
  in if q > 0 && s.running < 1
     then Some (Pool { ..s, queued = q - 1, running = s.running + 1 })
     else None

finish: Pool -> Option Pool
finish s =
  let r = s.running
  in if r > 0 && s.done < 3
     then Some (Pool { ..s, running = r - 1, done = s.done + 1 })
     else None

machine WorkerPool
  state = Pool
  init = Pool { queued = 0, running = 0, done = 0 }
  actions = [accept, start, finish]

#[invariant(WorkerPool)]
bound-inv: Pool -> Bool
bound-inv s = s.queued + s.running <= 2 && s.running <= 1

main: Int
main = 0
```

- **Weak fairness (`fair`)** discards any cycle where a listed action stays continuously enabled without firing.
- **Strong fairness (`strong_fair`)** discards any cycle where a listed action is enabled in at least one state without firing.
- **Environment assumptions (`assume = ...`)** restrict exploration to states reachable while the assumption holds, recording the predicate in `build/<entry>.manifest.json` and `cinch model inspect`.
- **Per-field counterexample diffs:** Failing traces annotate each step with the exact modified fields (`(changed: field: old -> new)`).
- **Stuttering invariance (`next` forbidden):** Temporal contracts reject a raw `next` operator so properties proved on an abstract machine remain valid under any stuttering refinement:

<!-- cinch:reject contains="stuttering-invariant" -->
```cinch
data S = { x: Nat }

step: S -> S
step s = S { x = s.x }

machine M
  state = S
  init = S { x = 0 }
  actions = [step]

#[invariant(M, kind = next)]
bad-next: S -> Bool
bad-next s = s.x == 0

main: Int
main = 0
```

## Symmetry reduction and Partial Order Reduction (POR)

- **Symmetry reduction (`symmetry = [T1, ...]`)** canonicalizes states under permutations of each listed enum type, collapsing symmetric states during BFS. Soundness forbids an `Ord T` instance in scope; if `Ord T` exists, checking fails with `unsound symmetry reduction`.
- **Static field-footprint POR** detects pairs of actions whose record field reads and writes are disjoint and reports them in the manifest summary (`symmetry_merged`, `por_independent_pairs`).

<!-- cinch:run exit=0 -->
```cinch
data Node
  | N0
  | N1

data Sys =
  { owner: Option Node
  , left: Nat
  , right: Nat
  }

acquire: Node -> Sys -> Option Sys
acquire n s = case s.owner of
  None -> Some (Sys { ..s, owner = Some n })
  Some _ -> None

release: Sys -> Option Sys
release s = case s.owner of
  Some _ -> Some (Sys { ..s, owner = None })
  None -> None

bump-left: { d: Nat | d <= 1 } -> Sys -> Option Sys
bump-left d s =
  if s.left == 0 && d == 1
  then Some (Sys { ..s, left = 1 })
  else None

bump-right: Sys -> Option Sys
bump-right s =
  if s.right == 0
  then Some (Sys { ..s, right = 1 })
  else None

machine LockSys
  state = Sys
  init = Sys { owner = None, left = 0, right = 0 }
  actions = [acquire, release, bump-left, bump-right]
  symmetry = [Node]

#[invariant(LockSys)]
bounded-counts: Sys -> Bool
bounded-counts s = s.left <= 1 && s.right <= 1

main: Int
main = 0
```

# Checked stuttering refinement (`#[refines]`)

Attach `#[refines(ConcreteMachine, AbstractMachine, measure = rankFn)]` to a projection function `ConcreteState -> AbstractState` to prove a stuttering simulation between an implementation machine and an abstract specification:

The checker explores every reachable state and edge of `ConcreteMachine` and verifies three conditions:

1. `project concreteInit == abstractInit`.
2. Every concrete transition `c1 --[act]--> c2` either stutters (`project c1 == project c2`) or matches an existing transition `project c1 -> project c2` in `AbstractMachine`.
3. When `measure` is present, every stuttering step strictly decreases the rank (`rank c2 < rank c1`), ruling out silent livelocks.

<!-- cinch:run exit=0 -->
```cinch
data AbsState = { done: Bool }

abs-finish: AbsState -> Option AbsState
abs-finish s = if not s.done then Some (AbsState { done = True }) else None

machine AbsSpec
  state = AbsState
  init = AbsState { done = False }
  actions = [abs-finish]

data ConcState = { phase: Nat }

prepare: ConcState -> Option ConcState
prepare s = if s.phase == 0 then Some (ConcState { phase = 1 }) else None

commit: ConcState -> Option ConcState
commit s = if s.phase == 1 then Some (ConcState { phase = 2 }) else None

machine ConcImpl
  state = ConcState
  init = ConcState { phase = 0 }
  actions = [prepare, commit]

stutter-rank: ConcState -> Nat
stutter-rank s = if s.phase == 0 then 2 else (if s.phase == 1 then 1 else 0)

#[refines(ConcImpl, AbsSpec, measure = stutter-rank)]
project: ConcState -> AbsState
project s = AbsState { done = s.phase == 2 }

main: Int
main = 0
```

Discharged refinements appear in `build/<entry>.manifest.json` under `temporal.contracts` with `"kind": "refinement"`. Every checked machine, action kernel, and refinement also populates `meta/machines` and `meta/machine-actions` so project lints can enforce that model actions call real shipped code.

# Concurrency fairness contracts (`fair_handoff`)

`#[liveness(..., kind = fair_handoff)]` connects liveness verification directly to the runtime's synchronization guarantees (see [Chapter 13](13-concurrency-and-runtime.md#fair-mvar-and-temporal-handoff-guarantees)):

- Functions using `effect/concurrent/mvar` (`MVar`) or `effect/channel` (`Channel`) discharge `fair_handoff` automatically because both primitives use strict-FIFO ticketed locks and FIFO waiter queues.
- Functions using `effect/stm` (`STM`) require an explicit `assume` clause because optimistic transactions can retry indefinitely under contention.

<span class="support-tag support-tag--planned">Coming soon</span> **Unbounded inductive proofs over arbitrary state spaces and process trees.** Bounded explicit-state model checking, weak and strong fairness, symmetry reduction, POR, stuttering refinement, clocked `Later k`, and fair `MVar`/`Channel` discharge work today; unbounded symbolic proofs beyond `max_states` and proofs over dynamically spawned process trees remain planned.

For guided walkthroughs, see [state evolution and temporal contracts](../learn/21-upgrades-and-contracts.md), [state machines, fairness, and model checking](../learn/23-state-machines-and-model-checking.md), [composing state machines and debugging models](../learn/24-composing-state-machines.md), and the [guide for TLA+ users and checkable value domains](30-tla-plus-guide-and-value-domains.md).
