# 21. State evolution and temporal contracts

Upgrading a live service safely requires more than checking that the new code compiles. Old in-memory state must convert cleanly to the new layout, instrumentation or retry middleware must preserve signatures and linearity, and concurrent loops must uphold safety and liveness properties. This chapter shows how Cinch checks state migrations (`Upgrade`), adds typed function wrappers, and verifies temporal properties (`#[invariant]` and `#[liveness]`).

Prerequisites: [modules](08-modules.md) for records and packages, [ownership and regions](12-ownership-and-regions.md) for `%1` multiplicity, and [structured concurrency](17-structured-concurrency.md) for `withScope` and `spawn`.

# Version the state

When a service changes its state layout from one field (`value`) to two (`base` and `delta`), declare a `signature Upgrade` instance to map the old record to the new one:

<!-- cinch:run exit=0 -->
```cinch
signature Upgrade old new
  migrate: old %1 -> new

data StateV1 = { value: Nat }

data StateV2 = { base: Nat, delta: Nat }

instance Upgrade StateV1 StateV2
  migrate s = StateV2 { base = s.value, delta = 0 }

view-v2: StateV2 -> Nat
view-v2 s = s.base + s.delta

main: Int
main = if view-v2 (migrate (StateV1 { value = 5 })) == 5 then 0 else 1
```

`migrate: old %1 -> new` requires the old state at multiplicity `%1`. Consuming the old state once prevents callers from accidentally keeping or double-freeing stale state after the migration runs.

# The migration must match the declared change

The compiler checks the `Upgrade` instance signature strictly. Returning the old state unchanged when `StateV2` is required fails checking immediately:

<!-- cinch:reject contains="type mismatch" -->
```cinch
signature Upgrade old new
  migrate: old %1 -> new

data StateV1 = { value: Nat }

data StateV2 = { base: Nat, delta: Nat }

instance Upgrade StateV1 StateV2
  migrate s = s

main: Int
main = 0
```

When a schema evolution is purely additive (every existing field keeps its name and type), you can enforce compatibility across revisions without writing a manual migration by using a `meta rule` over `meta/fields` to reject retyped or removed fields (prefixing a name with `'`, such as `'StateV1`, passes its compile-time `Symbol`):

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

To wrap an exported function across precompiled module boundaries (so cross-module inlining does not bypass the hook), mark the function `#[wrappable]` or build dependencies with `--preserve-wrap-hooks`. This rule fragment matches every `#[wrappable]` function in the package and attaches a span-recording observer (`'telemetry/record-span`):

```cinch
import meta/compiler (wrap)

#[wrappable]
step: I64 -> I64 -> I64
step packed inc = wrapping-add-i64 packed inc

meta rule trace-wrappable = do
  fn <- package/meta/functions
  guard (has-attr fn.symbol "wrappable")
  insert compiler/WrapFn (
    wrap/observe fn.symbol 'telemetry/record-span
      |> wrap/priority 10
  )
```

Sensitive or cryptographic functions opt out of all wrapping with `#[no-instrument]` or `#[constant-time]`. When swapping shared-library updates in a running process, `effect/evolution` tracks active call frames so older code stays loaded until in-flight calls finish, while running your `Upgrade` migration on live state. See [`examples/hotpatch/`](../examples/hotpatch/README.md) and [`examples/game-playground/`](../examples/game-playground/README.md) for runnable walkthroughs.

# Temporal contracts

Temporal attributes verify properties over how mutable state or state machines evolve across steps:

- **`#[invariant(target, assume = ...)]`** checks safety (`always`) or footprint stability (`stable`) across transitions.
- **`#[liveness(target, kind = ..., assume = ...)]`** checks finite progress guarantees (`eventually`, `leads_to`, `recur`, `fair_handoff`).
- **`#[refines(Concrete, Abstract, measure = ...)]`** checks that a detailed `machine` faithfully implements a simpler specification.

Here, `loop-inv` verifies inductively that `countdown` never writes a value `>= 5` into its mutable cell:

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

Because `assume = copyOut m < 5` establishes the initial bound and every `refSet` stores `3`, the checker verifies `loop-inv` and records the result in `build/main.manifest.json` under `temporal.contracts`. Changing `refSet m 3` to `refSet m 9` fails compilation with the exact line number and failing state (`9 < 5` is false).

# A liveness claim is finite, or it is refused

A liveness claim (`#[liveness(...)]`) promises that some good outcome eventually happens, and it must name its scheduling assumption (`assume = "scheduler-fair"`). Unbounded liveness claims on arbitrary recursive loops are refused because the compiler will not guess termination bounds:

<!-- cinch:reject contains="an unbounded eventual claim" -->
```cinch
countdown: Mut region Nat -> Int -> Nat
countdown m n =
  if n == 0
  then copyOut m
  else
    let _ = refSet m 3
    in countdown m (n - 1)

#[liveness(countdown, kind = eventually, assume = "scheduler-fair")]
reaches-zero: Mut region Nat -> Bool
reaches-zero m = copyOut m < 5

main: Int
main = 0
```

Structured task scopes already guarantee finite completion: `joined` asserts that every task spawned inside `withScope` finishes before the scope exits, and `cleanup` asserts that scope cleanup handlers run on exit. Attaching `#[liveness(work, ...)]` brings those built-in scope obligations into scope so the compiler verifies them directly within the scope's lifetime:

<!-- cinch:run exit=0 -->
```cinch
import effect/concurrent

work: [Async r, Cancel r] Result LoadError (Nat, Nat)
work = withScope (\s -> do
  h <- spawn s (Ok 20)
  h2 <- spawn s (Ok 2)
  joinAllOrCancel s h h2)

#[liveness(work, kind = eventually, assume = "scheduler-fair")]
joins-run: Bool
joins-run = joined

main: Int
main = 0
```

The stated assumption (`"scheduler-fair"`) is recorded in `build/main.manifest.json` alongside the verified claim so every liveness promise stays auditable.

To check full multi-step protocols, deadlocks, fairness, and `#[refines]` between explicit `machine` models, continue to [chapter 23: state machines, fairness, and model checking](23-state-machines-and-model-checking.md).

# What the compiler enforces

- `Upgrade` requires `migrate: old %1 -> new`, consuming the old state once; `meta rule` checks enforce additive compatibility when migrating without a custom function.
- `compiler/WrapFn` preserves signatures, effect rows, and `%1` linearity for `Around`, keeps `Observe` read-only, and rejects `MockReplace` in production builds (`E-META-MOCK-IN-PROD`).
- `#[invariant]` on mutable-state functions requires establishment (`assume`) and checks every `refSet` transition.
- `#[liveness]` requires a finite provable obligation (such as `joined` or a finite `machine` property) plus an explicit fairness assumption.
- All verified contracts and stated assumptions are recorded in `.cpk` interfaces and `build/<entry>.manifest.json`.

# Diagnostics you will meet

| You wrote | The compiler says |
| --- | --- |
| `migrate s = s` in `Upgrade StateV1 StateV2` | `type mismatch` between `StateV1` and `StateV2` |
| Additive view across a retyped field | `incompatible field change` |
| `MockReplace` wrapper in `cinch build` | `E-META-MOCK-IN-PROD` |
| `Around` wrapper on verified `machine` or `#[rewrite]` without `#[allow-wrap]` | `E-META-WRAP-VERIFIED` |
| Unbounded `#[liveness]` claim on `countdown` | `an unbounded eventual claim` |
| `refSet m 9` under `loop-inv` (`< 5`) | `is falsified by the step` |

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
