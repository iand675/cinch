# 16. Delay work and memoize deliberately

Cinch evaluates strictly from left to right. A function body runs when called, `case` evaluates its scrutinee first, and strict `let` or `where` bindings evaluate on entry to their block. When you want to skip work on unused branches or avoid computing an expensive expression twice, Cinch gives you three explicit constructs whose types state how often the body runs and how long its result lives:

| Construct | Written as | Body runs | Result lives until |
| --- | --- | --- | --- |
| Suspended computation | `[E] T` (or `[] T` when pure) | once per demand/force | the force returns |
| Affine thunk | `delay expr`, consumed by `force` | at most once (`%aff`) | the `force` that consumes it |
| Memo cell | `~name = expr` in `let` or `where` | at most once per block entry | the owning block exits |

Prerequisites: [effects and IO](10-effects-and-io.md) for `[IO r]` effect rows, [ownership and regions](12-ownership-and-regions.md) for `%aff` and `%1` multiplicities and `copyOut`, and [productive streams](15-streams-and-producers.md) for `Later`. The normative rules are in [explicit laziness, memoization, and codata](../reference/11-laziness-and-codata.md).

# A thunk delays a function body

`delay` wraps an expression into a `Thunk`, and `force` runs it. Building the thunk executes nothing:

<!-- cinch:run exit=0 -->
```cinch
main: Int
main =
  let pending = delay (20 + 22)
  in if force pending == 42 then 0 else 1
```

- `delay (20 + 22)` has type `Thunk [] Int`. The empty brackets `[]` mean the body performs no effects.
- `force pending` runs the suspended body and consumes `pending`.
- A `Thunk` binding defaults to affine (`%aff`), so forcing `pending` a second time fails checking rather than silently recomputing or caching.

Effects inside a delayed computation stay visible in its type. A thunk that writes to stdout has type `Thunk [IO r] Int`, so forcing it requires `[IO r]` in the enclosing signature:

<!-- cinch:run exit=0 stdout="A" -->
```cinch
one-byte: InRange 0 255 Nat -> Bytes
one-byte v =
  let b = bytes-new 1
      _ = bytes-set b 0 v
  in b

mark: InRange 0 255 Nat -> [IO r] Nat
mark v = do
  _ <- ioWrite (one-byte v)
  1

once: [IO r] Int
once =
  let pending = delay (mark 65)
  in if force pending == 1 then 0 else 1

main: [IO r] Int
main = once
```

Constructing `pending` costs only a closure and performs no I/O; `force pending` performs `[IO r]`. Removing `[IO r]` from `once` fails with `effect rows do not match`. Delaying an effect moves when it runs without hiding it from the type.

Because `Thunk` is affine by default, forcing the same thunk twice fails as a usage error:

<!-- cinch:reject contains="multiplicity %aff: pending must be used at most once" -->
```cinch
main: Int
main =
  let pending = delay (20 + 22)
      a = force pending
      b = force pending
  in if a + b == 84 then 0 else 1
```

If you want the body to evaluate once and share its result across multiple reads, use a memo cell from the next section.

# A memo binding shares a result inside a block

Prefixing a `let` or `where` binding with `~` (`~name = expr`) creates a **memo cell** scoped to that block. Its body stays unevaluated until first read, then caches the value for subsequent reads inside the same block:

<!-- cinch:run exit=0 -->
```cinch
square: Nat -> Nat
square n = n * n

probe: Nat -> Nat
probe k = copyOut (demand result)
  where
    ~result = square k

report: Nat -> Int
report k = if result == 9 then 0 else 1
  where
    ~result = square k

main: Int
main = if probe 7 == 49 then report 3 else 2
```

- `~result = square k` binds `result` with type `Lazy [] r Nat`, where `r` is the block's memo region.
- `demand result` performs `Eval r` and returns a shared borrow `Ref r Nat`. `copyOut` copies an owned `Nat` out of that borrow using `Copy` evidence.
- Referring to `result` directly, as in `report`, expands to `copyOut (demand result)`.
- All `~` bindings in a single block share one memo group, one region `r`, and one `Eval r` effect that discharges automatically when the block returns.

Each entry into the block allocates a fresh memo group, so two separate calls evaluate the cell once each:

<!-- cinch:run exit=0 stdout="XX" -->
```cinch
one-byte: InRange 0 255 Nat -> Bytes
one-byte v =
  let b = bytes-new 1
      _ = bytes-set b 0 v
  in b

mark: InRange 0 255 Nat -> [IO r] Nat
mark v = do
  _ <- ioWrite (one-byte v)
  1

probe: [IO r] Nat
probe = cell + cell
  where ~cell = mark 88

main: [IO r] Int
main = if probe + probe == 4 then 0 else 1
```

Each call to `probe` prints `X` once because `cell + cell` evaluates `~cell` once and reuses the cached `1` for the second read. Effects inside a memo cell propagate to the enclosing block (`[IO r]`), and the compiler rejects any thunk or borrow that lets a memo cell escape its owning region (`region escape`).

# The cost model you can reason about

First-class `[E] T` computation types (`[] T` when pure), `delay` thunks, and `~` memo cells differ predictably in how many times they run a body. The program below writes a byte whenever `mark` runs:

<!-- cinch:run exit=0 stdout="AAB" -->
```cinch
one-byte: InRange 0 255 Nat -> Bytes
one-byte v =
  let b = bytes-new 1
      _ = bytes-set b 0 v
  in b

mark: InRange 0 255 Nat -> [IO r] Nat
mark v = do
  _ <- ioWrite (one-byte v)
  1

called-twice: [IO r] Nat
called-twice = body + body
  where
    body: [IO r] Nat
    body = mark 65

demanded-twice: [IO r] Nat
demanded-twice = cell + cell
  where ~cell = mark 66

never-demanded: [IO r] Int
never-demanded = 0
  where ~spare = mark 67

main: [IO r] Int
main = do
  a <- called-twice
  b <- demanded-twice
  if a == 2 then (if b == 2 then never-demanded else 1) else 2
```

Running this prints `AAB`: two `A`s from `called-twice`, one `B` from `demanded-twice`, and nothing from `never-demanded`.

| Definition | Mechanism | `mark` runs | Output |
| --- | --- | --- | --- |
| `called-twice` | Suspended `[IO r] Nat` computation used twice | once per demand | `AA` |
| `demanded-twice` | Memo cell demanded twice | once | `B` |
| `never-demanded` | Memo cell never demanded | zero | *(none)* |

Use a plain `[E] T` computation or `%many` thunk for small expressions you may rerun or skip, an affine `Thunk [e] a` for one-shot deferred work, and a `~` memo cell when an expensive `Copy` calculation is read several times inside one call. Long-lived caches across requests need an explicit data structure rather than a block-scoped memo cell.

# Regions, dependencies, and the black hole

Every `~` binding in the same `let` or `where` block shares one region, so one cell cannot demand a sibling cell in the same block:

<!-- cinch:reject contains="this memo binding demands its own memo group" -->
```cinch
probe: Nat -> Nat
probe k = copyOut (demand a)
  where
    ~a = b + 1
    ~b = k

main: Int
main = if probe 1 == 2 then 0 else 1
```

Because `a` and `b` belong to the same memo group, `a` would perform its own group's `Eval` effect. Fix this by placing the outer cell in its own nested `let` block so each cell gets a separate region:

<!-- cinch:run exit=0 -->
```cinch
step: Nat -> Nat
step k =
  let ~outer = inner + 1
  in copyOut (demand outer)
  where
    ~inner = k + 1

main: Int
main = if step 1 == 3 then 0 else 1
```

Here `inner` lives in the `where` block's memo group and `outer` lives in the `let` block's group, so `outer` can safely demand `inner`. If trusted or generated code ever re-enters an actively evaluating cell at runtime, Cinch exits with status `70` (`BlackHole`) instead of hanging. Memo cells and `Thunk` values are also disallowed in compile-time `meta` data tables and rules, which operate only on pure inspectable data.

<a id="this-is-not-a-haskell-irrefutable-pattern"></a>
# Memo bindings are not Haskell irrefutable patterns

In Cinch, `~` marks a memoized variable binding (`~name = expr` inside `let` or `where`) rather than an irrefutable pattern. Writing `f ~x = x` or `~x` in a pattern position is a syntax error.

<span class="support-tag support-tag--planned">Coming soon</span> **Open design question.** Whether `~` should also support irrefutable patterns in function arguments (desugaring fields into thunks) remains an open design decision rather than a committed feature.

# What the compiler enforces

- Default multiplicities match the type: `%aff` for `Thunk` and `[E] T` computations, `%1` for `Task`, and `%many` otherwise.
- `force` executes the thunk's effect row and accepts only `Thunk` or `Later`.
- `demand` performs `Eval r` for the cell's block and returns `Ref r a`; reading an owned value requires `copyOut` and `Copy` evidence.
- `Eval r` discharges when its owning block exits, and a cell body may not perform its own group's `Eval r` label.
- Memo cells cannot escape their owning region (`region escape`), and compile-time `meta` rules reject runtime laziness (`Thunk`, `Lazy`, `[e] a`).

# Diagnostics you will meet

| You wrote | The compiler says |
| --- | --- |
| `force pending` twice on one thunk | `multiplicity %aff: pending must be used at most once, but is used 2 time(s)` |
| `force 42` | ``type mismatch: expected Int, got Thunk [?r895] ?m2014 (force expects a Thunk or a Later)`` |
| `probe k = demand result` returning `Nat` | `type mismatch: expected Ref r#13 Nat, got Nat` |
| Bare use of a memo cell caching `Bytes` | ``no Copy evidence for Bytes (copying needs a Copy type or a `Copy a =>` constraint)`` |
| A `where` memo cell doing IO without `[IO r]` | `effect rows do not match: [] vs [IO r#847, ..?r899]` |
| `~a = b + 1` and `~b = k` in one block | ``effect row must not contain Eval r#13 (a memo cell cannot demand its own group): this memo binding demands its own memo group`` |
| `delay y` where `~y` is local to `bad` | `region escape` |

Region tags such as `r#13` and row variables such as `?r899` vary per compile, while the surrounding message names the rule.

# Exercises

**Exercise 1.** Explain why `probe` below fails to typecheck, and fix it without evaluating `square k` twice.

```cinch
probe: Nat -> Nat
probe k = demand result
  where
    ~result = square k
```

<details><summary>Answer</summary>

`demand result` returns `Ref r Nat`, whereas `probe` promises `Nat`. Wrap the call in `copyOut (demand result)` or write `result` directly (which expands to `copyOut (demand result)`). Both evaluate `square k` at most once per call to `probe` and copy the `Nat` word out of the cell.

</details>

**Exercise 2.** You have a pure `summary: List Nat -> String` read three times in one function, and an `audit: Request -> [IO r] Result LoadError String` that sends a network request and must run at most once. Which construct fits each, and why?

<details><summary>Answer</summary>

Use a memo cell (`~s = summary xs`) for `summary`. Its type is `Lazy [] r String`; `String` is `Copy`, so the cell evaluates at most once on the first read and reuses the result across all three reads.

Use an affine thunk (`pending = delay (audit req)`) for `audit`. Its type is `Thunk [IO r] (Result LoadError String)`, which carries the `[IO r]` effect to `force pending` and enforces `%aff` so a second `force` fails at compile time rather than firing a duplicate network request.

</details>

Next: [structured tasks and cancellation](17-structured-concurrency.md).
