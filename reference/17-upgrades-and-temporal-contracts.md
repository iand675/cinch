# Runtime upgrades and temporal contracts

This chapter covers two verification-backed mechanisms whose evidence is recorded in compiled interfaces (`.cinchif`) and build manifests (`.manifest.json`):

1. **Schema upgrades (`upgrade`)** relate an old and new state representation, check migration signatures and field compatibility, and pair with runtime version-activation primitives (`cinch_evo_*`).
2. **Temporal contracts (`contract`)** assert invariants across a definition's state transitions and discharge bounded safety, stability, liveness, and recurrence properties during checking.

Both mechanisms refuse claims they cannot establish rather than accepting them unchecked.

# Upgrade declarations and `#[hotpatch]` registration

```text
#[hotpatch(strategy = "drain", version = 2)]
module Counter where
  #[hotpatch(state = 1)]
  record StateV1 where
    value :: Nat

  #[hotpatch(state = 2)]
  record StateV2 where
    base :: Nat
    delta :: Nat

  upgrade StateV1 to StateV2 where
    migrate = migrate-state
    rollback = rollback-state
    strategy = "drain"

  #[hotpatch(slot = "counter_step")]
  step :: StateV2 -> Nat
  step s = s.base + s.delta
```

## Registering hotpatch support in code (`#[hotpatch]`)

The `#[hotpatch]` attribute registers explicit hotpatch contracts on three declaration kinds and records them in `.cinchif` (hashed into `iface_hash` so callers detect contract drift):

| Placement | Supported options | Effect |
| --- | --- | --- |
| Module header (`#[hotpatch(...)] module M where`) | `strategy = "drain" \| "coexist" \| "checkpoint"`, `version = N`, `slot = "..."` | Sets the module's default activation strategy and revision number. |
| Record declaration (`#[hotpatch(state = N)] record S where`) | `state = N`, `slot = "..."`, `version = N` | Registers a versioned state schema representation ID (`state_repr = N`) tracked across live migrations. |
| Function signature / equation (`#[hotpatch(slot = "...")]`) | `slot = "..."` (or shorthand `#[hotpatch("...")]`), `strategy = "..."`, `version = N` | Marks a hotpatchable entry point and **automatically enforces `#[inline(never)]`** so callers cannot silently inline a stale revision body. |

## `upgrade` clauses

An `upgrade OldState to NewState where { ... }` block accepts four reserved component bindings—`migrate`, `rollback`, `related`, and `strategy`—each at most once:

- **`migrate = fn`** — checked linear forward migration with exact type `OldState %1 -> NewState`. Consumes the old state once and produces the new state.
- **`rollback = fn`** — optional checked linear reverse transition with exact type `NewState %1 -> OldState`. Authorizes live rollback across a state representation change (runtime evolution specification §10).
- **`related = OldState`** — migration-free record view admitted only for compatible additive changes (no retyped or removed fields).
- **`strategy = "drain" | "coexist" | "checkpoint"`** — declares the activation policy for this upgrade (`drain` requires zero live frames before swapping state representation; `coexist` retains old code while live frames drain; `checkpoint` pairs with checkpointed state transfer).

<!-- cinch:run exit=0 -->
```cinch
#[hotpatch(strategy = "drain", version = 2)]
module Main where
  #[hotpatch(state = 1)]
  record StateV1 where
    value :: Nat

  #[hotpatch(state = 2)]
  record StateV2 where
    base :: Nat
    delta :: Nat

  migrate :: StateV1 %1 -> StateV2
  migrate s = StateV2 { base = s.value, delta = 0 }

  rollback-v2 :: StateV2 %1 -> StateV1
  rollback-v2 s = StateV1 { value = s.base + s.delta }

  upgrade StateV1 to StateV2 where
    migrate = migrate
    rollback = rollback-v2
    strategy = "drain"

  #[hotpatch(slot = "view_v2")]
  viewV2 :: StateV2 -> Nat
  viewV2 s = s.base + s.delta

  main :: Int
  main = if viewV2 (migrate (StateV1 { value = 5 })) == 5 then 0 else 1
```

## Migration obligations and compatibility

Every `upgrade` declaration is checked against the structural diff between `OldState` and `NewState`:

- **Linear migration type.** When `migrate` is supplied, it must have exact type `OldState %1 -> NewState` so the old state value is consumed exactly once. Any other signature is rejected:

<!-- cinch:reject contains="the migration must have type" -->
```cinch
module Main where
  record StateV1 where
    value :: Nat

  record StateV2 where
    base :: Nat

  bad :: StateV1 %1 -> StateV1
  bad s = s

  upgrade StateV1 to StateV2 where
    migrate = bad

  main :: Int
  main = 0
```

- **Linear rollback type.** When `rollback` is supplied, it must have exact type `NewState %1 -> OldState`; mismatches are rejected with `the rollback must have type ...`.
- **Incompatible changes require a migration.** Retyping OR removing a field cannot be bridged with `related` alone:

<!-- cinch:reject contains="incompatible field change" -->
```cinch
module Main where
  record StateV1 where
    value :: Nat

  record StateV2 where
    value :: Int

  upgrade StateV1 to StateV2 where
    related = StateV1

  main :: Int
  main = 0
```

- **Additive changes.** Purely additive record evolutions are admitted without a migration, with added fields recorded explicitly rather than defaulted silently.
- **Representation changes.** Changing a type's `#[repr(...)]` changes its recorded ABI layout and interface identity, marking dependents built against the old identity stale until replaced.

## Recorded interface evidence

Checking writes both `upgrades` and `hotpatch` metadata into `build/<Module>.cinchif`:

```json
{
  "hotpatch": [
    { "kind": "fn", "name": "viewV2", "slot": "view_v2" },
    { "kind": "module", "name": "Main", "slot": "Main", "strategy": "drain", "version": 2 },
    { "kind": "state", "name": "StateV1", "slot": "StateV1", "state_repr": 1 },
    { "kind": "state", "name": "StateV2", "slot": "StateV2", "state_repr": 2 }
  ],
  "upgrades": [
    {
      "added": [ { "name": "base", "type": "Nat" }, { "name": "delta", "type": "Nat" } ],
      "migrate_symbol": "migrate",
      "migrated": true,
      "new": "StateV2",
      "old": "StateV1",
      "removed": [ "value" ],
      "retyped": [],
      "rollback": true,
      "rollback_symbol": "rollback-v2",
      "strategy": "drain"
    }
  ]
}
```

# CLI workflow (`cinch hotpatch` / `cinch upgrade`)

The compiler CLI provides an end-to-end workflow for inspecting, verifying, bundling, watching, and rolling back live-patchable modules:

| Command | Purpose |
| --- | --- |
| `cinch hotpatch inspect <file.cinch> [--json]` | Typecheck `<file.cinch>` and print registered `#[hotpatch]` slots, state schemas, verified `upgrade`/`rollback` declarations, foreign C exports, and ABI layouts. |
| `cinch hotpatch verify <old.cinch> <new.cinch> [--json]` | Check cross-revision compatibility: slot preservation, `state_repr` transitions, required linear migrations, rollback authorization, and `iface_hash` dependent staleness. |
| `cinch hotpatch bundle <file.cinch> --out-dir <dir> [options]` | Compile a content-addressed native shared library (`.so`/`.dylib`) and atomically publish `<dir>/<Module>.hotpatch.json` (plus append to `<dir>/<Module>.hotpatch.history.json`). Supports `--from <old.cinch>`, `--from-repr <N>`, `--state-repr <N>`, `--migrate-symbol <sym>`, `--rollback-symbol <sym>`, `--strategy <mode>`. |
| `cinch hotpatch watch <file.cinch> --out-dir <dir> [--interval-ms <N>]` | Watch `<file.cinch>` and re-bundle + atomically swap the manifest on save; failed compiles keep the previous active epoch untouched. |
| `cinch hotpatch rollback <manifest.hotpatch.json> [--json]` | Atomically publish the prior authorized revision from `<Module>.hotpatch.history.json` into the active manifest. |

# Standard library (`Effect.Evolution`) and runtime (`cinch_evo_*`)

The standard library module `Effect.Evolution` wraps the runtime's `cinch_evo_*` C ABI behind typed handles (`EvoModule`, `EvoVersion`, `EvoUpdate`, `EvoFrame`, `EvoStrategy`, `EvoError`):

- **Live bundle loading & manifest watching:** `evo-bundle-load` loads a shared library with `RTLD_NOW | RTLD_LOCAL` so coexisting revisions never collide globally; `evo-watch-poll m path` polls an atomically updated `.hotpatch.json` manifest and activates new epochs (running compiled migration callbacks atomically when `state_repr` changes).
- **Frame-guarded dispatch:** `evo-call0..4` and `evo-call-state` enter a tracked frame on the active epoch, resolve and invoke the C-exported slot, and exit the frame cleanly so retired shared libraries are only `dlclose`d once `live == 0`.
- **Authorized rollback:** `evo-rollback m` restores the previous epoch and runs the authorized `rollback_symbol` callback whenever rolling back across a state representation change; unauthorized rollbacks return `Err EvoOldOverNewState` (`-4`).

The low-level `cinch_evo_*` C ABI remains directly callable via `foreign import ccall` under `{Global, IO}`:

<!-- cinch:run exit=0 -->
```cinch
module Main where
  foreign import ccall "cinch_evo_module_new" evoNew :: I64 ->{Global, IO} I64
  foreign import ccall "cinch_evo_version_new" evoVer :: I64 -> I64 -> I64 ->{Global, IO} I64
  foreign import ccall "cinch_evo_current_version" evoCur :: I64 ->{Global, IO} I64
  foreign import ccall "cinch_evo_update_begin" evoBeg :: I64 -> I64 ->{Global, IO} I64
  foreign import ccall "cinch_evo_add_replacement" evoAdd :: I64 -> I64 -> I64 ->{Global, IO} I64
  foreign import ccall "cinch_evo_mark_complete" evoCmp :: I64 -> I64 -> I64 ->{Global, IO} I64
  foreign import ccall "cinch_evo_activate" evoAct :: I64 ->{Global, IO} I64

  main :: Unit ->{Global, IO} Int
  main u =
    let m = evoNew 0 in
    let v1 = evoVer m 0 0 in
    let b = evoBeg m v1 in
    let z1 = evoAdd b 0 v1 in
    let z2 = evoCmp b 1 0 in
    let z3 = evoAct b in
    let v2 = evoVer m 1 0 in
    let u2 = evoBeg m v2 in
    let z4 = evoAdd u2 1 v2 in
    let act = evoAct u2 in
    let cur = evoCur m in
    if act == -2 then (if cur == v1 then 0 else 1) else 2
```

In this example, `v1` is marked complete and activated, whereas `u2` is incomplete: `cinch_evo_activate` returns `-2` and leaves `v1` active. Key runtime error codes across the `cinch_evo_*` surface include:

| Code | `EvoError` | Meaning |
| --- | --- | --- |
| `-1` | `EvoNoHandle` | Unknown module, version, update, or frame handle. |
| `-2` | `EvoIncompleteUpdateSet` | Incomplete update set rejected before activation. |
| `-3` | `EvoTargetUnavailable` | Target instruction/capability requirement failed compatibility check. |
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

<span class="support-tag support-tag--planned">Coming soon</span> **Operator-facing upgrade CLI and rollout tooling.** There is no `cinch upgrade` subcommand, service supervisor, package activation command, or distributed rollout controller yet; driving `cinch_evo_*` directly from compiled code is the current workflow.

# Temporal contract declarations

A `contract` attaches a temporal property to a named definition:

```text
contract <kind> <name> for <definition> where
  <operator> = (<formula>)
  assume = (<formula>)
```

Each contract kind pairs with one temporal operator: `safety` with `always`, `stability` with `stable`, `liveness` with `eventually`, and `recurrence` with `recur`. An optional `assume` clause states preconditions the proof relies on.

<!-- cinch:run exit=0 -->
```cinch
module Main where
  countdown :: forall region. Mut region Nat -> Int -> Nat
  countdown m n =
    if n == 0
    then copyOut m
    else
      let u = refSet m 3 in
      countdown m (n - 1)

  contract safety loopInv for countdown where
    always = (copyOut m < 5)
    assume = (copyOut m < 5)

  main :: Int
  main = 0
```

The checker traverses the definition's state transitions over borrowed mutable state (`Mut`) and verifies the invariant at every step. Discharged contracts are recorded in `build/<entry>.manifest.json` under `temporal.contracts`:

```json
{
  "temporal": {
    "contracts": [
      {
        "assumptions": ["assume (copyOut m < 5)"],
        "contract": "loopInv",
        "definition": "Main.countdown",
        "formula": "always (copyOut m < 5)",
        "kind": "safety",
        "result": "verified (the invariant holds at every step: 2 transition(s) of the state, 1 discharged by the inductive step)"
      }
    ]
  }
}
```

Any write transition that violates the invariant is rejected with the failing source location, written state, and violated formula:

<!-- cinch:reject contains="is falsified by the step" -->
```cinch
module Main where
  countdown :: forall region. Mut region Nat -> Int -> Nat
  countdown m n =
    if n == 0
    then copyOut m
    else
      let u = refSet m 9 in
      countdown m (n - 1)

  contract safety loopInv for countdown where
    always = (copyOut m < 5)
    assume = (copyOut m < 5)

  main :: Int
  main = 0
```

```text
cinch: 7:15: temporal safety: the contract `loopInv` on `Main.countdown` is falsified by the step at 7:15: the write leaves the state `9 < 5` false, so `always (copyOut m < 5)` fails at this transition (core specification section 10) (in Main.cinch)
```

# The checked temporal fragment

Cinch checks temporal contracts across three surfaces: borrowed mutable-state functions, explicit-state `machine` declarations (with checked stuttering refinement via `refines`), and concurrency primitives (`withScope`, fair `MVar`, and `Effect.Stm`).

| Kind | Operator | Checked today |
| --- | --- | --- |
| `safety` | `always` | On `Mut` functions: inductive invariant at entry and across every write transition. On `machine` declarations: exhaustive bounded BFS over every reachable state, reporting a shortest counterexample trace on failure. |
| `safety` | `deadlock_free` | On `machine` declarations: verifies every reachable state has at least one enabled outgoing transition, or prints a shortest path to a deadlocked state. |
| `stability` | `stable` | On `Mut` functions: verifies footprint invariance across untouched transitions. On `machine` declarations: verifies that once `P` holds, no reachable transition makes `P` false. |
| `liveness` | `eventually` | On `withScope` functions: discharges finite structured-scope obligations (`joined`, `cleanup`). On `Effect.Concurrent.MVar` functions: discharges `fair_handoff` automatically from FIFO mutex and queue fairness (`Effect.Stm` requires an explicit `assume`). On `machine` declarations: checks absence of fair cycles avoiding `Q` via Tarjan SCC and Emerson-Lei fairness checking. |
| `liveness` | `leads_to` | On `machine` declarations (`(P) ~> (Q)`): verifies that from every reachable `P`-state, every fair infinite run reaches a `Q`-state, or prints a fair-cycle lasso counterexample. |
| `recurrence` | `recur` | On recursive functions: structural recursion at every cycle. On `machine` declarations: verifies `Q` holds infinitely often on every fair run. |

Non-structural and unbounded temporal claims outside these fragments receive a named check-time refusal. In particular, `liveness` cannot prove that external I/O or network calls eventually succeed; any external guarantee must be stated explicitly via `assume`.

# Explicit-state machines (`machine`)

A `machine` declaration defines a finite-state transition system directly in ordinary Cinch code, reusing the same records, enums, refinements, and functions your program executes:

```text
machine Name where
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

Each action listed in `actions` is a pure Cinch function whose **last** parameter is `StateType`, returning one of three shapes:

- `... -> StateType -> StateType` — unconditionally enabled deterministic step.
- `... -> StateType -> Option StateType` — guarded step (`Some next` = enabled, `None` = disabled).
- `... -> StateType -> List StateType` — non-deterministic step (`Nil` = disabled).

Any parameters before `StateType` are automatically enumerated by the model checker from their Cinch types (multi-parameter actions enumerate the Cartesian product up to 1,024 tuples per state; each individual domain is capped at 256 values):

| Parameter type | Enumerated domain |
| --- | --- |
| `Bool` | `[False, True]` |
| `Unit` | `[()]` |
| Nullary `data` enum | All declared constructors in declaration order |
| `Fin n` (static numeral `n <= 256`) | `0 .. n - 1` |
| `InRange lo hi Nat` (and refined integer ranges, `hi - lo <= 256`) | `lo .. hi` |
| `Option T` (finite `T`) | `None`, then `Some v` for every `v` in `T` |
| Tuples `(A, B, ...)` of finite types | Lexicographic Cartesian product |
| User records / payload ADTs with `Data.Finite.Finite` | Evaluates `enumerate () :: List P` at check time (up to 256 values) |

Unbounded parameter types (such as bare `Nat`, `String`, or `List a`) and unhashable state field types (closures, thunks, `codata`, `Mut`, `MVar`) are rejected rather than silently truncated. For large-state randomized simulation with integrated shrinking over the same pure actions, use `Effect.Test.Hegel`. See [Chapter 30](30-tla-plus-guide-and-value-domains.md) for the complete value-domain matrix and TLA+ comparison.

## Machine contracts, fairness, and stuttering invariance

A `contract` targeting a `machine` uses predicate lambdas `\s -> ... :: StateType -> Bool` (or `(True)` for `deadlock_free`):

<!-- cinch:run exit=0 -->
```cinch
module Main where
  record Pool where
    queued :: Nat
    running :: Nat
    done :: Nat

  accept :: Pool -> Option Pool
  accept s =
    if s.queued + s.running < 2
    then Some (Pool { queued = s.queued + 1, running = s.running, done = s.done })
    else None

  start :: Pool -> Option Pool
  start s =
    let q = s.queued in
    if q > 0 && s.running < 1
    then Some (Pool { queued = q - 1, running = s.running + 1, done = s.done })
    else None

  finish :: Pool -> Option Pool
  finish s =
    let r = s.running in
    if r > 0 && s.done < 3
    then Some (Pool { queued = s.queued, running = r - 1, done = s.done + 1 })
    else None

  machine WorkerPool where
    state = Pool
    init = Pool { queued = 0, running = 0, done = 0 }
    actions = [accept, start, finish]

  contract safety boundInv for WorkerPool where
    always = (\s -> s.queued + s.running <= 2 && s.running <= 1)

  main :: Int
  main = 0
```

- **Weak fairness (`fair`)** discards any cycle in which a listed action remains continuously enabled in every state of the cycle without firing.
- **Strong fairness (`strong_fair`)** discards any cycle in which a listed action is enabled in at least one state of the cycle without firing.
- **Environment assumptions (`assume = (\s -> Env s)`)** restrict checked reachable states and fair cycles to states reachable from `init` while `Env` holds continuously, recording the assumption explicitly in `build/<entry>.manifest.json` and `cinch model inspect` for assume-guarantee composition.
- Fairness clauses can be placed on the `machine` (applying to all contracts on it) or overridden/extended on an individual `contract`.
- Counterexample traces annotate each transition with per-field diffs (`(changed: field: old -> new)`).
- **Stuttering invariance (`next` forbidden):** Public contracts reject a raw `next` operator (`\`next\` is forbidden in public temporal contracts; contracts must be stuttering-invariant`) so that properties proved on an abstract machine are preserved by every stuttering refinement:

<!-- cinch:reject contains="stuttering-invariant" -->
```cinch
module Main where
  record S where
    x :: Nat

  step :: S -> S
  step s = S { x = s.x }

  machine M where
    state = S
    init = S { x = 0 }
    actions = [step]

  contract safety badNext for M where
    next = (\s -> s.x == 0)

  main :: Int
  main = 0
```

## Symmetry reduction and Partial Order Reduction (POR)

- **Symmetry reduction (`symmetry = [T1, ...]`)** canonicalizes reachable states under permutations of each listed enum type, collapsing symmetric states during BFS. Soundness requires that no listed type has an `Ord` instance in scope; if `Ord T` is present, checking fails with `unsound symmetry reduction`.
- **Static field-footprint POR** analyses which record fields each action reads and writes. Pairs of actions with disjoint read/write footprints are identified automatically and reported in the manifest summary (`symmetry_merged`, `por_independent_pairs`).

<!-- cinch:run exit=0 -->
```cinch
module Main where
  data Node where
    N0 :: Node
    N1 :: Node

  record Sys where
    owner :: Option Node
    left :: Nat
    right :: Nat

  acquire :: Node -> Sys -> Option Sys
  acquire n s = case s.owner of
    None -> Some (Sys { owner = Some n, left = s.left, right = s.right })
    Some _ -> None

  release :: Sys -> Option Sys
  release s = case s.owner of
    Some _ -> Some (Sys { owner = None, left = s.left, right = s.right })
    None -> None

  bumpLeft :: InRange 0 1 Nat -> Sys -> Option Sys
  bumpLeft d s =
    if s.left == 0 && d == 1
    then Some (Sys { owner = s.owner, left = 1, right = s.right })
    else None

  bumpRight :: Sys -> Option Sys
  bumpRight s =
    if s.right == 0
    then Some (Sys { owner = s.owner, left = s.left, right = 1 })
    else None

  machine LockSys where
    state = Sys
    init = Sys { owner = None, left = 0, right = 0 }
    actions = [acquire, release, bumpLeft, bumpRight]
    symmetry = [Node]

  contract safety boundedCounts for LockSys where
    always = (\s -> s.left <= 1 && s.right <= 1)

  main :: Int
  main = 0
```

# Checked stuttering refinement (`refines`)

A `refines` declaration prevents specification-implementation drift by verifying a stuttering simulation from a concrete machine to an abstract machine:

```text
refines ConcreteMachine AbstractMachine where
  view = projectFn              -- ConcreteState -> AbstractState
  measure = rankFn              -- optional: ConcreteState -> Nat
```

The checker explores every reachable state and edge of `ConcreteMachine` and verifies:

1. `view concreteInit == abstractInit`.
2. For every concrete transition `c1 --[act]--> c2`, either `view c1 == view c2` (a stuttering step) or `view c1 -> view c2` is an existing transition in `AbstractMachine`'s reachable transition graph.
3. When `measure` is provided, every stuttering step (`view c1 == view c2`) must satisfy `measure c2 < measure c1`, ruling out infinite silent stuttering (livelock).

<!-- cinch:run exit=0 -->
```cinch
module Main where
  record AbsState where
    done :: Bool

  absFinish :: AbsState -> Option AbsState
  absFinish s = if not s.done then Some (AbsState { done = True }) else None

  machine AbsSpec where
    state = AbsState
    init = AbsState { done = False }
    actions = [absFinish]

  record ConcState where
    phase :: Nat

  prepare :: ConcState -> Option ConcState
  prepare s = if s.phase == 0 then Some (ConcState { phase = 1 }) else None

  commit :: ConcState -> Option ConcState
  commit s = if s.phase == 1 then Some (ConcState { phase = 2 }) else None

  machine ConcImpl where
    state = ConcState
    init = ConcState { phase = 0 }
    actions = [prepare, commit]

  project :: ConcState -> AbsState
  project s = AbsState { done = s.phase == 2 }

  stutterRank :: ConcState -> Nat
  stutterRank s = if s.phase == 0 then 2 else (if s.phase == 1 then 1 else 0)

  refines ConcImpl AbsSpec where
    view = project
    measure = stutterRank

  main :: Int
  main = 0
```

Discharged refinements are recorded in `build/<entry>.manifest.json` under `temporal.contracts` with `"kind": "refinement"`, and any illegal transition or non-decreasing stuttering step fails check time with the exact offending action and state trace.

# Concurrency fairness contracts (`fair_handoff`)

`eventually = (fair_handoff)` connects liveness verification to the runtime's synchronization guarantees (see [Chapter 13](13-concurrency-and-runtime.md#fair-mvar-and-temporal-handoff-guarantees)):

- Functions performing the `MVar` effect (`Effect.Concurrent.MVar`) or the `Channel` effect (`Effect.Channel`) discharge `eventually = (fair_handoff)` automatically because both use a strict-FIFO ticketed mutex and FIFO waiter queues.
- Functions performing `STM` (`Effect.Stm`) are refused unless an explicit `assume = "..."` documents the external fairness assumption, because optimistic transactions can retry indefinitely under contention.

<span class="support-tag support-tag--planned">Coming soon</span> **Unbounded inductive proofs over arbitrary state spaces and process trees.** Bounded explicit-state model checking, weak/strong fairness, symmetry reduction, POR, stuttering refinement, clocked `Later k`, and fair `MVar`/`Channel` discharge are implemented today; unbounded symbolic/inductive proofs beyond `max_states` and proofs over dynamically spawned concurrent process trees remain planned.

For guided walkthroughs, see [state evolution and temporal contracts](../learn/21-upgrades-and-contracts.md), [state machines, fairness, and model checking](../learn/23-state-machines-and-model-checking.md), [composing state machines and debugging models](../learn/24-composing-state-machines.md), and the [guide for TLA+ users and checkable value domains](30-tla-plus-guide-and-value-domains.md).
