# 24. Composing state machines and debugging models

In [chapter 23](23-state-machines-and-model-checking.md), you checked single-component state machines. Real systems involve multiple actors, interacting subsystems, layered specifications, and failures that span several steps.

In this chapter you compose larger models without blowing up the state space, run native-speed randomized simulations with `effect/test/property`, and debug counterexamples using `cinch model`, `cinch test`, the REPL, and the editor LSP.

# Multi-actor actions with multiple parameters, `Option`, and tuples

Protocol actions often take multiple arguments before the final `State` parameter, such as a `(sender, receiver)` pair and a transfer amount. Cinch enumerates any finite parameter combination automatically from types like `Bool`, `Unit`, nullary `data` enums, `Fin n`, `InRange lo hi Nat`, `Option T`, and tuples.

Here is a two-account transfer ledger where `transfer` takes `(Account, Account)` and an `InRange 1 1 Nat` amount:

<!-- cinch:run exit=0 -->
```cinch
data Account
  | Alice
  | Bob

data Ledger = {
  alice: Nat,
  bob: Nat,
}

transfer: (Account, Account) -> InRange 1 1 Nat -> Ledger -> Option Ledger
transfer pair amt s = case pair of
  (Alice, Bob) ->
    let a = s.alice
    in if a >= amt
       then Some (Ledger { alice = a - amt, bob = s.bob + amt })
       else None
  (Bob, Alice) ->
    let b = s.bob
    in if b >= amt
       then Some (Ledger { alice = s.alice + amt, bob = b - amt })
       else None
  _ -> None

machine Bank
  state = Ledger
  init = Ledger { alice = 2, bob = 1 }
  actions = [transfer]

  #[invariant]
  conservation = \s -> s.alice + s.bob == 3

  #[invariant]
  deadlock_free = True

main: Int
main = 0
```

Cinch enumerates all four `(Account, Account)` pairs with `amt = 1`, skips disabled self-transfers (`None`), and verifies that `alice + bob == 3` holds in every reachable state without deadlocks.

For payload-carrying ADTs or records, implement `Finite` (`enumerate: Unit -> List a`) from `data/finite`, and the model checker calls `enumerate ()` automatically. See [Reference Chapter 30](../reference/30-tla-plus-guide-and-value-domains.md#extensible-domains-with-datafinite) for the complete table of enumerable domains.

<a id="native-speed-randomized-simulation-with-effecttesthegel"></a>
## Native-speed randomized simulation with `effect/test/property`

Compile-time `machine` checking gives exhaustive small-scope guarantees (up to a few thousand states). When inputs are unbounded or state spaces reach millions of states, reuse the exact same pure action functions at native speed with `prop-check-machine` from `effect/test/property`:

<!-- cinch:run exit=0 -->
```cinch
import data/finite
import data/list
import data/option
import data/result
import effect/test/property

data Vault = { balance: Nat }

deposit: Nat -> Vault -> Option Vault
deposit amt s =
  if s.balance + amt <= 10
  then Some (Vault { balance = s.balance + amt })
  else None

withdraw: Vault -> Option Vault
withdraw s =
  let b = s.balance
  in if b > 0 then Some (Vault { balance = b - 1 }) else None

main: Int
main =
  let actions = [
        step-action-gen "deposit" (gen-range 1 5) deposit,
        step-action "withdraw" withdraw,
      ]
  in case prop-check-machine (Vault { balance = 0 }) actions (\s -> s.balance <= 10) of
       Err _ -> 1
       Ok _ ->
         case prop-check-machine (Vault { balance = 0 }) actions (\s -> s.balance < 5) of
           Ok _ -> 2
           Err fail ->
             let fin = machine-failure-final-state fail
             in if fin.balance >= 5 then 0 else 3
```

Because `effect/test/property` records every random draw as a discrete choice stream, shrinking automatically drops extra steps and minimizes action arguments when an invariant fails, without requiring manual shrinkers. Running `cinch test` executes property tests alongside auto-generated machine-guard mutation checks.

# Product-record composition and automatic POR

The simplest way to combine two subsystems is a **product record** holding each subsystem's fields, paired with actions that update only the fields they own. When actions read and write disjoint record fields, Cinch's static footprint analyzer detects automatically that they commute (**Partial Order Reduction**, or POR) without manual annotations:

<!-- cinch:run exit=0 -->
```cinch
data AppState = {
  logged_in: Bool,
  queued_jobs: Nat,
  done_jobs: Nat,
}

sign-in: AppState -> Option AppState
sign-in s =
  if not s.logged_in
  then Some (AppState { ..s, logged_in = True })
  else None

sign-out: AppState -> Option AppState
sign-out s =
  if s.logged_in
  then Some (AppState { ..s, logged_in = False })
  else None

enqueue: AppState -> Option AppState
enqueue s =
  if s.queued_jobs < 2 && s.done_jobs < 2
  then Some (AppState { ..s, queued_jobs = s.queued_jobs + 1 })
  else None

process-job: AppState -> Option AppState
process-job s =
  let q = s.queued_jobs
  in if q > 0 && s.done_jobs < 2
     then Some (AppState { ..s, queued_jobs = q - 1, done_jobs = s.done_jobs + 1 })
     else None

machine App
  state = AppState
  init = AppState { logged_in = False, queued_jobs = 0, done_jobs = 0 }
  actions = [sign-in, sign-out, enqueue, process-job]

  #[invariant]
  app-bounds = \s -> s.queued_jobs <= 2 && s.done_jobs <= 2

main: Int
main = 0
```

Because `sign-in` and `sign-out` touch only `logged_in`, while `enqueue` and `process-job` touch only `queued_jobs` and `done_jobs`, the analyzer identifies all four commuting pairs automatically.

# Assume-guarantee composition (`assume = (\s -> ...)`)

For larger systems, verify a component under an explicit assumption about its environment, and then prove on the composed system that the environment actually upholds that assumption.

Adding `assume = \s -> EnvPred s` to a `#[invariant]` or `#[liveness]` property restricts exploration to states reachable while `EnvPred` holds continuously, and records the assumption verbatim in `build/<entry>.manifest.json` and `cinch model inspect`.

Without `assume`, an unconstrained environment action `slash-budget` breaks `OpenWorker`'s budget invariant:

<!-- cinch:reject contains="temporal safety violation" -->
```cinch
data BudgetState = {
  budget: Nat,
  reserved: Nat,
  committed: Nat,
}

reserve: BudgetState -> Option BudgetState
reserve s =
  if s.reserved < s.budget && s.reserved < 2
  then Some (BudgetState { ..s, reserved = s.reserved + 1 })
  else None

commit: BudgetState -> Option BudgetState
commit s =
  let r = s.reserved
  in if r > 0 && s.committed < 2
     then Some (BudgetState { ..s, reserved = r - 1, committed = s.committed + 1 })
     else None

-- Unconstrained environment action that can shrink budget arbitrarily.
slash-budget: BudgetState -> Option BudgetState
slash-budget s =
  let b = s.budget
  in if b > 0
     then Some (BudgetState { ..s, budget = b - 1 })
     else None

machine OpenWorker
  state = BudgetState
  init = BudgetState { budget = 2, reserved = 0, committed = 0 }
  actions = [reserve, commit, slash-budget]

  #[invariant]
  never-overdrawn = \s -> s.reserved <= s.budget && s.committed <= 2

main: Int
main = 0
```

Stating `assume = \s -> s.reserved <= s.budget` on `OpenWorker` checks the component against valid environments, and `GuardedSystem` then discharges that exact invariant without `assume` by guarding `safe-slash-budget`:

<!-- cinch:run exit=0 -->
```cinch
data BudgetState = {
  budget: Nat,
  reserved: Nat,
  committed: Nat,
}

reserve: BudgetState -> Option BudgetState
reserve s =
  if s.reserved < s.budget && s.reserved < 2
  then Some (BudgetState { ..s, reserved = s.reserved + 1 })
  else None

commit: BudgetState -> Option BudgetState
commit s =
  let r = s.reserved
  in if r > 0 && s.committed < 2
     then Some (BudgetState { ..s, reserved = r - 1, committed = s.committed + 1 })
     else None

slash-budget: BudgetState -> Option BudgetState
slash-budget s =
  let b = s.budget
  in if b > 0
     then Some (BudgetState { ..s, budget = b - 1 })
     else None

safe-slash-budget: BudgetState -> Option BudgetState
safe-slash-budget s =
  let b = s.budget
      r = s.reserved
  in if b > r
     then Some (BudgetState { ..s, budget = b - 1 })
     else None

-- Component checked under an explicit environment assumption:
machine OpenWorker
  state = BudgetState
  init = BudgetState { budget = 2, reserved = 0, committed = 0 }
  actions = [reserve, commit, slash-budget]

  #[invariant(assume = \s -> s.reserved <= s.budget)]
  worker-under-env = \s -> s.committed <= 2 && s.reserved <= s.budget

-- Composed system discharging the assumption with no `assume` clause:
machine GuardedSystem
  state = BudgetState
  init = BudgetState { budget = 2, reserved = 0, committed = 0 }
  actions = [reserve, commit, safe-slash-budget]

  #[invariant]
  system-guarantees-env = \s -> s.reserved <= s.budget && s.committed <= 2

main: Int
main = 0
```

# Horizontal multi-view refinement and refinement towers

Two architectural patterns connect complex implementations to readable specifications:

1. **Horizontal multi-view refinement:** One composed machine (`FullSystem`) simultaneously refines multiple independent specs (`AuthSpec` via `view-auth` and `QueueSpec` via `view-queue`).
2. **Vertical refinement towers:** Layer refinements (`LowImpl` refines `MidProtocol`, and `MidProtocol` refines `HighSpec`). Because stuttering refinement is transitive, every stuttering-invariant property proved on `HighSpec` holds on `LowImpl`.

<!-- cinch:run exit=0 -->
```cinch
-- Abstract view 1: authentication lifecycle
data AuthView = { authed: Bool }

auth-login: AuthView -> Option AuthView
auth-login s = if not s.authed then Some (AuthView { authed = True }) else None

auth-logout: AuthView -> Option AuthView
auth-logout s = if s.authed then Some (AuthView { authed = False }) else None

machine AuthSpec
  state = AuthView
  init = AuthView { authed = False }
  actions = [auth-login, auth-logout]

-- Abstract view 2: single-slot job queue
data QueueView = { busy: Bool }

q-submit: QueueView -> Option QueueView
q-submit s = if not s.busy then Some (QueueView { busy = True }) else None

q-finish: QueueView -> Option QueueView
q-finish s = if s.busy then Some (QueueView { busy = False }) else None

machine QueueSpec
  state = QueueView
  init = QueueView { busy = False }
  actions = [q-submit, q-finish]

-- Composed concrete system combining both subsystems
data FullState = {
  authed: Bool,
  busy: Bool,
  audit_count: Nat,
}

sys-login: FullState -> Option FullState
sys-login s =
  if not s.authed && s.audit_count < 2
  then Some (FullState { ..s, authed = True, audit_count = s.audit_count + 1 })
  else None

sys-logout: FullState -> Option FullState
sys-logout s =
  if s.authed && not s.busy
  then Some (FullState { ..s, authed = False, busy = False })
  else None

sys-submit: FullState -> Option FullState
sys-submit s =
  if s.authed && not s.busy
  then Some (FullState { ..s, authed = True, busy = True })
  else None

sys-finish: FullState -> Option FullState
sys-finish s =
  if s.busy
  then Some (FullState { ..s, busy = False })
  else None

view-auth: FullState -> AuthView
view-auth s = AuthView { authed = s.authed }

view-queue: FullState -> QueueView
view-queue s = QueueView { busy = s.busy }

machine FullSystem
  state = FullState
  init = FullState { authed = False, busy = False, audit_count = 0 }
  actions = [sys-login, sys-logout, sys-submit, sys-finish]

  #[refines]
  auth-ref = { target = AuthSpec, view = view-auth }

  #[refines]
  queue-ref = { target = QueueSpec, view = view-queue }

main: Int
main = 0
```

Notice that `sys-submit` and `sys-finish` stutter on `AuthSpec`, while `sys-login` and `sys-logout` stutter on `QueueSpec`. Neither specification needs to know about the other.

## Cross-module specifications

Abstract specs can live in `spec.cinch` and be imported by an implementation in `main.cinch`:

<!-- cinch:project group=24-cross-module-refines file=spec.cinch -->
```cinch
data DoorView = { open: Bool }

spec-open: DoorView -> Option DoorView
spec-open s = if not s.open then Some (DoorView { open = True }) else None

spec-close: DoorView -> Option DoorView
spec-close s = if s.open then Some (DoorView { open = False }) else None

machine DoorSpec
  state = DoorView
  init = DoorView { open = False }
  actions = [spec-open, spec-close]
```

<!-- cinch:project group=24-cross-module-refines file=main.cinch exit=0 -->
```cinch
import spec

data LatchState = {
  unlatched: Bool,
  open: Bool,
}

unlatch: LatchState -> Option LatchState
unlatch s =
  if not s.unlatched && not s.open
  then Some (LatchState { unlatched = True, open = False })
  else None

open-door: LatchState -> Option LatchState
open-door s =
  if s.unlatched && not s.open
  then Some (LatchState { unlatched = True, open = True })
  else None

close-door: LatchState -> Option LatchState
close-door s =
  if s.open
  then Some (LatchState { unlatched = False, open = False })
  else None

project-door: LatchState -> spec/DoorView
project-door s = spec/DoorView { open = s.open }

machine LatchImpl
  state = LatchState
  init = LatchState { unlatched = False, open = False }
  actions = [unlatch, open-door, close-door]

  #[refines]
  door-ref = { target = spec/DoorSpec, view = project-door }

main: Int
main = 0
```

# Debugging models with field diffs, CLI, REPL, and LSP

When a contract fails or a state space grows unexpectedly, Cinch gives you four debugging surfaces over the same model checker.

## 1. Per-step field-diff counterexamples

Every counterexample trace annotates each step with `(changed: ...)` showing only the fields modified by that transition:

```text
  State 0 (init): BudgetState { budget = 2, reserved = 0, committed = 0 }
    --[reserve]--> (changed: reserved: 0 -> 1)
  State 1: BudgetState { budget = 2, reserved = 1, committed = 0 }
    --[slash-budget]--> (changed: budget: 2 -> 1)
  State 2: BudgetState { budget = 1, reserved = 1, committed = 0 }
    --[slash-budget]--> (changed: budget: 1 -> 0)
  State 3: BudgetState { budget = 0, reserved = 1, committed = 0 }
```

## 2. CLI inspection: `cinch model`

Use `cinch model` to inspect state counts, reductions, deadlocks, shortest traces to predicates, and Graphviz graphs even while a contract is failing:

```sh
# Summarize machines and contract/refinement verdicts
cinch model inspect app.cinch --json

# Find a shortest path to a state, deadlock, or predicate
cinch model trace app.cinch App --where '\s -> s.done_jobs == 2'

# Export the transition graph to Graphviz DOT and check meta summaries
cinch model dot app.cinch App --out app.dot && \
  cinch meta inspect package/meta/machines
```

`cinch model inspect` prints the state count, POR pairs, actions, and pass/fail verdicts, exiting `0` when all properties pass and `1` when any fail.

## 3. Interactive exploration in `cinch repl`

Load a project into `cinch repl` to step interactively through reachable states:

```text
> :load app.cinch
loaded app.cinch
> :machines
app/App (16 states, 32 edges, 0 deadlocks, 1/1 contracts ok)
> :explore App 0
State #0 (init): AppState { logged_in = False, queued_jobs = 0, done_jobs = 0 }
  outgoing transitions (2):
    --[sign-in]--> #1: AppState { logged_in = True, queued_jobs = 0, done_jobs = 0 }  (changed: logged_in: False -> True)
    --[enqueue]--> #2: AppState { logged_in = False, queued_jobs = 1, done_jobs = 0 }  (changed: queued_jobs: 0 -> 1)
> :trace App 5
> :dot App
```

Use `:trace <Machine> deadlock` to jump directly to a reachable deadlock when one exists.

## 4. Editor integration in `cinch lsp`

When `cinch lsp` is attached to your editor:

- **CodeLens and hover** over a `machine` show live state counts, uncapped status, reductions, and full counterexample traces on failure.
- **Go-to-definition** jumps directly to actions, symmetry types, `#[refines]` targets, and `view`/`measure` functions.

# What the compiler enforces

- Multi-parameter actions enumerate Cartesian products of finite types up to 1,024 combinations per state and reject unbounded parameter types.
- `assume = \s -> Env s` restricts invariants and liveness checks to states reachable while `Env` holds and records the predicate in manifests.
- Multiple `#[refines]` properties on one concrete machine verify independent abstract views, including across modules.
- Static field-footprint POR detects commuting action pairs without manual annotations.
- Counterexample traces annotate each step with per-field `(changed: field: old -> new)` diffs.

# Diagnostics you will meet

| You wrote | The compiler says |
| --- | --- |
| An action parameter with an unbounded type (`Nat`, `String`, `List a`) | `has no finite enumerable domain` |
| A state record holding a closure, thunk, `codata`, or `MVar` | `is not inspectable/hashable data` |
| An effectful action inside `actions = [...]` | `must be pure for model checking` |
| Safety invariant violated without an environment guard | `temporal safety violation` with `(changed: ...)` field-diff trace |
| Concrete step violating an abstract view under `#[refines]` | `refinement violation` naming the action and projected jump |

# Exercises

**Exercise 1.** In the `OpenWorker` / `GuardedSystem` example, why is checking `worker-under-env` with `assume = \s -> s.reserved <= s.budget` not enough on its own?

<details><summary>Answer</summary>

`assume` restricts the checker to states where `s.reserved <= s.budget` holds. If the real system still allows `slash-budget` to drop below `reserved`, the assumption does not hold at runtime. Proving `s.reserved <= s.budget` without `assume` on `GuardedSystem` (with `safe-slash-budget`) closes the loop.

</details>

**Exercise 2.** When `FullSystem` combines three subsystems (`Auth`, `Queue`, `Billing`), why is writing three separate `#[refines]` declarations better than one giant abstract spec?

<details><summary>Answer</summary>

Each abstract spec stays small, readable, and reusable across modules, and you verify each concern independently without multiplying unrelated state fields together. Actions affecting other subsystems simply stutter on the unrelated views.

</details>

**Next:** For a direct comparison with TLA+ and the full reference on checkable value domains, see [Guide for TLA+ users and checkable value domains](../reference/30-tla-plus-guide-and-value-domains.md).
