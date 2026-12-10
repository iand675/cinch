# 11. Handle effects and select sequencing

An effect row names what a computation may perform. An `effect` declaration defines the operations, and a `handle ... with` expression supplies their implementation. Unlike a read-only capability, a handler receives each operation's arguments plus a resumption representing the rest of the computation, so it can resume normally, resume with a modified value, or abort early. This chapter defines custom effects, writes inline handlers, and covers short-circuiting with `<-?` and local `do (...)`.

Check and run each complete program with `cinch check main.cinch` and `cinch run main.cinch`.

# Before you start

You need effect rows and `do` from [chapter 10](10-effects-and-io.md), `=>` constraints from [chapter 9](09-signatures-and-instances.md), and `Option`/`Result` from [chapter 6](06-options-results-and-validation.md).

# Declare an effect and its operations

Fragment:

```cinch
effect Ask
  ask: [Ask] Int
  hint: Int -> [Ask] Int
```

`effect Ask` opens an indented block of operations (with no `where`). Every operation carries `[Ask]` in its return type so it cannot masquerade as a pure value:

<!-- cinch:reject contains="must perform its effect's label" -->
```cinch
effect Ask
  ask: Int

main: Int
main = 0
```

```text
cinch: 2:3: effect operation ask must perform its effect's label [Ask] (in main.cinch)
```

Nullary operations such as `ask: [Ask] Int` are first-class suspended computations: referencing `ask` inside an expression forces it automatically, with no `Unit ->` parameter needed.

| Piece | Declared with | Supplies | Scope |
| --- | --- | --- | --- |
| Effect | `effect Ask` | operation names and types | module |
| Host authority | `main: [IO r] Int` | runtime I/O evidence | entry boundary |
| Handler | `handle e with Ask` | interpretation of each operation | expression |

# Write a handler

`handle expr with EffectName` interprets `EffectName` inline:

Fragment:

```cinch
answer: [Ask] Int
answer = ask

handled: Int
handled = handle answer with Ask
  ask resume k -> k 20
```

Each operation clause lists its operation arguments (none here for `ask`), followed by `resume k`, where `k` is the rest of the computation. `k 20` resumes `answer` with `20`. An optional `return v -> v` clause transforms the final normal result when no operation aborted; when you want to return the normal value unchanged, omit `return` completely.

Because `handle ... with Ask` discharges `Ask`, `handled` has type `Int` with an empty effect row.

# A complete program

<!-- cinch:run exit=0 stdout="42 7\n" -->
```cinch
effect Ask
  ask: [Ask] Int

twice: Int
twice = handle ask * 2 with Ask
  ask resume k -> k 21

once: Int
once = handle ask * 2 with Ask
  ask resume k -> 7

line: Int -> Int -> String
line a b = string-concat-all [int-to-string a, " ", int-to-string b, "\n"]

main: [IO r] Int
main = do
  let resumed = twice
      skipped = once
  written <- ioWrite (string-to-bytes (line resumed skipped))
  0
```

The program prints `42 7` and exits `0`. `twice` resumes `ask * 2` with `21` (producing `42`), while `once` returns `7` directly without calling `k`, so `* 2` never executes. Because `twice` and `once` are already pure `Int` values after handling `Ask`, `main` binds them with `let`.

# A resumption is used at most once

A resumption `k` has multiplicity `%aff` (at most once on each execution path). Calling `k` twice duplicates the continuation and is rejected:

<!-- cinch:reject contains="multiplicity %aff: k must be used at most once" -->
```cinch
effect Ask
  ask: [Ask] Int

main: Int
main = handle ask with Ask
  ask resume k -> k 20 + k 22
```

```text
cinch: 6:19: multiplicity %aff: k must be used at most once, but is used 2 time(s) (in main.cinch)
```

Dropping `k` (never calling it) is always valid and is how aborting handlers skip the rest of a computation.

# A handler clause can perform effects

Handler clauses can perform outer effects such as `IO r`:

<!-- cinch:run exit=41 stdout="served\n" -->
```cinch
effect Ask
  ask: [Ask] Int

main: [IO r] Int
main = handle ask with Ask
  ask resume k -> do
    wrote <- ioWrite (string-to-bytes "served\n")
    k 41
```

This prints `served` and exits `41`. Handling `Ask` removes only `Ask`; any `IO r` performed by the clauses stays in `main`'s effect row.

# The three sequencing providers

Plain `do` always executes statements directly (`x <- expr` or `let x = expr`). To short-circuit `Result` or `Option` without cluttering function signatures with extra constraints, Cinch gives you two tools from [effect/sequencing](../library/effect/sequencing.md):

1. **`<-?` inside any `do` block:** `value <-? positive n` unwraps `Ok`/`Some` and immediately returns `Err`/`None` to the enclosing function, compiling to flat `case` branches with zero closures.
2. **Local `do (Provider)` blocks:** `do (Result)`, `do (Option)`, or `do (Stm)` locally uses `Result`, `Option`, or STM sequencing for every `<-` inside that block, without leaking into the function signature.

<!-- cinch:run exit=0 -->
```cinch
data Problem
  | BadCount

positive: Int -> Result Problem Int
positive n = if n > 0 then Ok n else Err BadCount

compute: Int -> Result Problem Int
compute n = do
  value <-? positive n
  Ok (value + 1)

main: Int
main = case compute 4 of
  Ok n -> case compute 0 of
    Ok _ -> 2
    Err BadCount -> if n == 5 then 0 else 1
  Err _ -> 3
```

`compute 4` returns `Ok 5` and `compute 0` returns `Err BadCount`, exiting `0`. Notice `compute`'s signature stays `Int -> Result Problem Int` with no sequencing constraint.

# One provider per definition

Inside a `do (Result)` block, every `<-` expects a `Result` with the same error type; mixing an `Option` with `<-` inside `do (Result)` fails immediately as a type mismatch:

<!-- cinch:reject contains="type mismatch" -->
```cinch
compute: Int -> Result Int Int
compute n = do (Result)
  a <- Ok n
  b <- Some (a + 1)
  Ok b

main: Int
main = 0
```

When a function combines `Result` and `Option` steps, convert explicitly (with `option-to-result` from `data/result`) or use `<-?` on compatible steps. Generic container code uses type classes from `category/*` instead of `do`.

# Cross-call handlers and `effect/throw`

Handlers whose clauses either tail-resume (`k expr`) or abort without calling `k` dispatch across arbitrary helper calls, recursion, and higher-order functions like `map`. Pure functions pay zero runtime overhead, and aborting cleans up live heap values along unwound frames automatically.

[effect/throw](../library/effect/throw.md) packages typed early returns on top of `effect Throw (e: Type)`:

<!-- cinch:run exit=42 -->
```cinch
import data/result
import effect/throw

check-positive: Int -> [Throw Int] Int
check-positive n =
  if n <= 0 then throw 42 else n * 2

pipeline: Int -> [Throw Int] Int
pipeline n =
  let a = check-positive n
  in a + 1

main: Int
main = case catch (pipeline 0) of
  Ok v -> v
  Err code -> code
```

`catch` accepts `[Throw Int] Int` directly (auto-thunking `pipeline 0`), catches `throw 42` from inside `check-positive`, and returns `Err 42`. Use `try-throw` to lift a `Result` into `Throw e`, or [effect/arena](../library/effect/arena.md) for `O(1)` prompt escape and byte budgets inside pure sub-computations ([allocators and arenas](../reference/25-allocators.md#region-delimited-arenas-and-budgets-effectarena)).

# The current handler boundary

Inline `handle ... with Eff` blocks work across called helper functions even when a clause computes after resuming (`k 20 + 1`):

<!-- cinch:run exit=21 -->
```cinch
effect Shift
  shift: [Shift] Int

helper: [Shift] Int
helper = shift

main: Int
main = handle helper with Shift
  shift resume k -> k 20 + 1
```

<span class="support-tag support-tag--planned">Coming soon</span> **First-class handler values across called computations.** Binding a `handler Eff` to a variable (`let h = handler Shift ...`) currently handles operations performed directly inside the `handle` expression, and rejects operations invoked through another function:

<!-- cinch:reject contains="is performed through a called computation" -->
```cinch
effect Shift
  shift: [Shift] Int

helper: [Shift] Int
helper = shift

main: Int
main =
  let h = handler Shift
        shift resume k -> k 20 + 1
  in handle helper with h
```

```text
cinch: 11:25: the handled effect [Shift] is performed through a called computation; ... (in main.cinch)
```

Handling an effect removes only that effect's label; other effects such as `IO r` or `Throw e` remain in the row until handled or returned to the host.

# What the compiler enforces

| Rule | Diagnostic |
| --- | --- |
| Every effect operation carries its label | `effect operation ask must perform its effect's label [Ask]` |
| Clauses take args, `resume`, and continuation `k` | renaming `resume` fails parsing |
| `k` is used at most once | `multiplicity %aff: k must be used at most once` |
| `do (Provider)` requires matching container types | `type mismatch` on mixed `Result`/`Option` binds |
| First-class `handler` values stay direct inside `handle` | `is performed through a called computation` |

# Diagnostics you will meet

| You wrote | Message |
| --- | --- |
| an operation without its label | `cinch: 2:3: effect operation ask must perform its effect's label [Ask] (in main.cinch)` |
| two resumptions | `cinch: 6:19: multiplicity %aff: k must be used at most once, but is used 2 time(s) (in main.cinch)` |
| a first-class handler behind a call | `cinch: 11:25: the handled effect [Shift] is performed through a called computation; ... (in main.cinch)` |
| mixing `Option` into `do (Result)` | `cinch: 4:8: type mismatch: ...` |

# Exercises

1. Change the `once` handler in the first complete program to resume with `21`. What changes in the printed output?
2. Declare `effect Count` with `tick: [Count] Int`, and explain why a handler clause that returns a number without calling `k` only ever observes the first tick.

<details><summary>Answer to exercise 1</summary>

Both `twice` and `once` return `42`, so the program prints `42 42` instead of `42 7`. Both handlers now resume into `* 2`.

</details>

<details><summary>Answer to exercise 2</summary>

Calling `k n` passes `n` back to the computation so execution continues to subsequent ticks. Returning a value without calling `k` aborts the handled block immediately, so no later `tick` ever runs.

</details>

Continue with [chapter 12](12-ownership-and-regions.md), where the at-most-once rule on resumptions generalizes to linear ownership and borrows.
