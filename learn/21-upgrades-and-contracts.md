# 21. State evolution and temporal contracts

Upgrading a live service safely requires more than checking that the new code compiles. Old in-memory state must convert cleanly to the new layout, instrumentation or retry middleware must preserve signatures and linearity, and concurrent loops must uphold safety and liveness properties. This chapter shows how Cinch checks state migrations (`Upgrade`), adds typed function wrappers, and verifies temporal properties (`#[invariant]` and `#[liveness]`).

Prerequisites: [modules](08-modules.md) for records and packages, [ownership and regions](12-ownership-and-regions.md) for `%1` multiplicity, and [structured concurrency](17-structured-concurrency.md) for `withScope` and `spawn`.

# Version the state

When a service changes its state layout from one field (`value`) to two (`base` and `delta`), declare a `signature Upgrade` instance to map the old record to the new one:

<!-- cinch:run exit=0 -->
```cinch
import data/upgrade

data StateV1 = { value: Nat }

data StateV2 = { base: Nat, delta: Nat }

migrate-v1: StateV1 %1 -> StateV2
migrate-v1 s = StateV2 { base = s.value, delta = 0 }

instance Upgrade StateV1 StateV2
  migrate = migrate-v1
  strategy = Drain

view-v2: StateV2 -> Nat
view-v2 s = s.base + s.delta

main: Int
main = if view-v2 (migrate (StateV1 { value = 5 })) == 5 then 0 else 1
```

`migrate: old %1 -> new` requires the old state at multiplicity `%1`. Consuming the old state once prevents callers from accidentally keeping or double-freeing stale state after the migration runs.

An `Upgrade` instance names the pieces rather than defining them inline. `migrate` is the name of a `New` to `Old` shaped function, `rollback` is either `Some f` (with `f: New %1 -> Old`) or `None`, and `strategy` picks how in-flight calls are treated during the switch: `Drain` finishes them on the old code, `Coexist` runs both revisions side by side, and `Checkpoint` switches at the next checkpoint the program declares. The instance records those symbols and the field mapping as interface evidence, which `cinch hotpatch` reads back.

# The migration must match the declared change

The compiler checks the `Upgrade` instance signature strictly. Returning the old state unchanged when `StateV2` is required fails checking immediately:

<!-- cinch:reject contains="type mismatch" -->
```cinch
import data/upgrade

data StateV1 = { value: Nat }

data StateV2 = { base: Nat, delta: Nat }

unchanged: StateV1 %1 -> StateV1
unchanged s = s

instance Upgrade StateV1 StateV2
  migrate = unchanged
  strategy = Drain

main: Int
main = 0
```

When a schema evolution is purely additive (every existing field keeps its name and type), you can enforce compatibility across revisions without writing a manual migration by using a `meta rule` over `meta/fields` to reject retyped or removed fields (prefixing a name with `'`, such as `'StateV1`, passes its compile-time `Symbol`):

<!-- cinch:reject contains="incompatible field change" -->
```cinch
import algebra/semigroup ((<>))
import meta/compiler (diag)

meta table AdditiveView = { old_ty: Symbol, new_ty: Symbol }

data StateV1 = { value: Nat }

data StateV2 = { value: Int }

fact AdditiveView { old_ty = 'Main/StateV1, new_ty = 'Main/StateV2 }

meta rule check-additive-view = do
  req <- package/AdditiveView
  old-f <- package/meta/fields { owner = req.old_ty }
  new-f <- package/meta/fields { owner = req.new_ty, name = old-f.name }
  guard (old-f.field_type /= new-f.field_type)
  insert compiler/Diagnostic (
    diag/error "incompatible-field-change" new-f.span
      ("incompatible field change on `" <> new-f.name <> "`: write an Upgrade instance")
  )

main: Int
main = 0
```

Changing `value` from `Nat` to `Int` breaks prefix compatibility, so the rule emits a compile-time error instructing the author to write an `Upgrade` instance instead.

# The evidence an upgrade leaves

Checking records `Upgrade` instances, layout identities, and verified contracts in the module's compiled `.cpk` interface and `build/main.manifest.json`. Inspect the compiled interface from the CLI:

```sh
cinch emit-ir main.cinch --out main.ll && \
  cinch iface dump --json build/main.cpk
```

Changing a `#[repr(...)]` layout attribute changes the ABI hash recorded in `.cpk`, so dependents compiled against the old representation are flagged as stale and rebuilt automatically.

<a id="registering-hotpatch-support-and-shipping-live-updates"></a>
# Safe function wrapping and live updates

Production services often need telemetry spans, retry policies, or test mocks applied across functions without rewriting every call site. Instead of unsafe runtime monkey-patching, Cinch lets `meta rule`s register typed wrappers in `compiler/WrapFn` across three checked tiers:

| Tier | What it does | Safety check |
| --- | --- | --- |
| `Observe` | Emits logs, metrics, or traces | Receives read-only borrows; cannot alter arguments or return values |
| `Around` | Adds retries, auth, or caching | Must preserve exact signature, effect row, `%1` linearity, and totality |
| `MockReplace` | Replaces a target in tests | Forbidden in production builds (`E-META-MOCK-IN-PROD`) |

To wrap an exported function across precompiled module boundaries (so cross-module inlining does not bypass the hook), mark the function `#[wrappable]` or build dependencies with `--preserve-wrap-hooks`. This rule matches every `#[wrappable]` function in the package and attaches a span-recording observer, `record-span`, defined alongside it:

<!-- cinch:check -->
```cinch
import meta/compiler (wrap, has-attr)

-- The observer receives the wrapped function's symbol.
record-span: Symbol -> Unit
record-span _ = ()

#[wrappable]
step: I64 -> I64 -> I64
step packed inc = wrapping-add-i64 packed inc

meta rule trace-wrappable = do
  fn <- package/meta/functions
  guard (has-attr fn.symbol "wrappable")
  insert compiler/WrapFn (
    wrap/observe fn.symbol 'Main/record-span
      |> wrap/priority 10
  )
```

Sensitive or cryptographic functions opt out of all wrapping with `#[no-instrument]` or `#[constant-time]`. When swapping shared-library updates in a running process, `effect/evolution` tracks active call frames so older code stays loaded until in-flight calls finish, while running your `Upgrade` migration on live state. See [`examples/hotpatch/`](../examples/hotpatch/README.md) and [`examples/game-playground/`](../examples/game-playground/README.md) for runnable walkthroughs.

# Temporal contracts

Temporal attributes attach to ordinary typed functions and name the `machine` they contract. Each attribute is one clause of a temporal logic, and the annotated function's own body is the predicate, so there is no second copy to keep in sync:

| Attribute | Formula |
| --- | --- |
| `#[invariant(M)] f` | `always f`: `f` holds in every reachable state of `M`. |
| `#[deadlock-free(M)] f` | Every reachable state where `f` holds has an enabled action. |
| `#[stable(M)] f` | `<>[] f`: once `f` holds it survives every fair step. |
| `#[liveness(M)] f` | `eventually f`. |
| `#[liveness(M, to = Q)] f` | `f ~> Q`, under the machine's fairness. |
| `#[recurrence(M)] f` | `[]<> f`: `f` holds infinitely often on every fair run. |
| `#[refines(A)]` with `#[measure(g)]` | A checked stuttering simulation of `A`, whose silent steps strictly decrease `g`. |

A countdown over mutable state is the loop shape these contracts police. Its counter is a `Nat`, so the termination checker proves `countdown` total from the counter alone (`Nat` is non-negative by type, and the surface `-` on `Nat` is the exact difference), which is what lets the `#[invariant]` below quantify over every reachable step:

<!-- cinch:run exit=0 -->
```cinch
data Cell = {
  value: Nat,
  steps: Nat,
}

countdown: Mut region Nat -> Nat -> Option Cell
countdown m n =
  if n == 0
  then Some (Cell { value = copyOut m, steps = 0 })
  else
    let _ = refSet m 3
    in countdown m (n - 1)

main: Int
main = 0
```

Here, `loop-inv` verifies that a bounded writer never stores a value `>= 5` into its state:

<!-- cinch:run exit=0 -->
```cinch
data Cell = {
  value: Nat,
  steps: Nat,
}

write-three: Cell -> Option Cell
write-three s =
  let left = s.steps
  in if left == 0
     then None
     else Some (Cell { value = 3, steps = left - 1 })

machine Writer
  state = Cell
  init = Cell { value = 0, steps = 2 }
  actions = [write-three]

#[invariant(Writer)]
loop-inv: Cell -> Bool
loop-inv s = s.value < 5

main: Int
main = 0
```

Because every `write-three` step stores `3` and `steps` bounds the loop at two iterations, the checker explores the whole reachable graph and verifies `loop-inv`, recording the result in `build/main.manifest.json` under `temporal.contracts`. Changing `value = 3` to `value = 9` fails compilation with the shortest trace and the offending state (`9 < 5` is false).

# Liveness needs a fair scheduling assumption

A liveness claim promises that some good outcome eventually happens. It is only true relative to a scheduling rule, so a machine states that rule in its `fair` or `strong_fair` list, and the checker looks for a fair cycle that avoids the promised state. Without the rule, the same claim is rightly rejected:

<!-- cinch:reject contains="temporal liveness violation" -->
```cinch
data Job = {
  pending: Bool,
  ticks: Nat,
}

tick: Job -> Option Job
tick s =
  if s.ticks < 2
  then Some (Job { ..s, ticks = s.ticks + 1 })
  else Some (Job { ..s, ticks = 0 })

complete: Job -> Option Job
complete s = if s.pending then Some (Job { ..s, pending = False }) else None

machine Service
  state = Job
  init = Job { pending = True, ticks = 0 }
  actions = [tick, complete]

#[liveness(Service, to = (\s -> not s.pending))]
eventually-completes: Job -> Bool
eventually-completes = (\s -> s.pending)

main: Int
main = 0
```

Nothing stops a run from ticking forever, so the fair-cycle search finds that loop and reports it. Declaring `complete` weakly fair rules the loop out, because a continuously enabled action must eventually fire:

<!-- cinch:run exit=0 -->
```cinch
data Job = {
  pending: Bool,
  ticks: Nat,
}

tick: Job -> Option Job
tick s =
  if s.ticks < 2
  then Some (Job { ..s, ticks = s.ticks + 1 })
  else Some (Job { ..s, ticks = 0 })

complete: Job -> Option Job
complete s = if s.pending then Some (Job { ..s, pending = False }) else None

machine FairService
  state = Job
  init = Job { pending = True, ticks = 0 }
  actions = [tick, complete]
  fair = [complete]

#[liveness(FairService, to = (\s -> not s.pending))]
eventually-completes: Job -> Bool
eventually-completes = (\s -> s.pending)

main: Int
main = 0
```

The fairness list, the checked formula, and the verdict all appear in `build/main.manifest.json` under `temporal.contracts`, so every liveness promise stays auditable. A `#[liveness(M, assume = A)]` clause narrows the same check to runs whose every state satisfies `A`, and an `assume` that no reachable state satisfies is refused as vacuous rather than passed.

To check full multi-step protocols, deadlocks, fairness, and `#[refines]` between explicit `machine` models, continue to [chapter 23: state machines, fairness, and model checking](23-state-machines-and-model-checking.md).

# What the compiler enforces

- `Upgrade` requires `migrate: old %1 -> new`, consuming the old state once; the instance names that function, and there is no implicit record view standing in for it.
- `rollback` is `None` or `Some f` with `f: new %1 -> old`, and `strategy` is one of `Drain`, `Coexist`, or `Checkpoint`.
- `compiler/WrapFn` preserves signatures, effect rows, and `%1` linearity for `Around`, keeps `Observe` read-only, and rejects `MockReplace` in production builds (`E-META-MOCK-IN-PROD`).
- `#[invariant(M)]`, `#[deadlock-free(M)]`, `#[stable(M)]`, `#[liveness(M, ...)]`, `#[recurrence(M)]`, and `#[refines(A)]` name the machine they contract, and every clause the checker does not understand is an error naming it.
- Every reachable state of every checked `machine` is explored up to `max_states` (default `4096`), and a capped exploration is reported rather than passed off as exhaustive.
- All verified contracts and stated assumptions are recorded in `.cpk` interfaces and `build/<entry>.manifest.json`.

# Diagnostics you will meet

| You wrote | The compiler says |
| --- | --- |
| `migrate = unchanged` where `unchanged: StateV1 %1 -> StateV1` | `type mismatch` between `StateV1` and `StateV2` |
| `rollback s = ...` inside `instance Upgrade` | `an Upgrade rollback is written None or Some f` |
| Additive view across a retyped field | `incompatible field change` |
| `MockReplace` wrapper in `cinch build` | `E-META-MOCK-IN-PROD` |
| `Around` wrapper on verified `machine` or `#[rewrite]` without `#[allow-wrap]` | `E-META-WRAP-VERIFIED` |
| A `#[liveness]` claim with a starvation loop | `temporal liveness violation` with a fair cycle |
| `value = 9` under `loop-inv` (`< 5`) | `temporal safety violation` naming the state |

# Exercises

**Exercise 1.** A migration adds an `extra: Nat` field initialized to `0`, while an older function from version 1 is still running on a background thread. Why does consuming the old state once (`StateV1 %1 -> StateV2`) not solve in-flight call safety by itself?

<details><summary>Answer</summary>

`migrate: StateV1 %1 -> StateV2` guarantees the old state value is consumed once when migrating, but a function compiled against version 1's layout can still be executing on an active call frame. Runtime activation (`effect/evolution`) tracks active frames (`drain` or `coexist`) so old code finishes before its shared library unloads or before state layouts swap.

</details>

**Exercise 2.** Why should you mark an exported function `#[wrappable]` (or compile dependencies with `--preserve-wrap-hooks`) when attaching a `compiler/WrapFn` hook?

<details><summary>Answer</summary>

Without `#[wrappable]` or `--preserve-wrap-hooks`, cross-module inlining can copy the function body directly into callers in another package, bypassing the linker hook (`W-META-WRAP-INLINED`). Marking the target `#[wrappable]` keeps the call boundary intact so `Observe` and `Around` wrappers intercept every call reliably.

</details>

Next: [build a small order calculator](22-putting-it-together.md).
