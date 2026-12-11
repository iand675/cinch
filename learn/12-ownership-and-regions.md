# 12. Ownership, borrowing, and regions

An effect row states what a computation may do; a multiplicity states how many times it may use a value. This prevents protocol mistakes such as joining a task twice, dropping an open resource, or aliasing a mutable buffer. This chapter reads multiplicity annotations, consumes linear resources exactly once, borrows safely with `Ref` and `Mut`, and explains how reference counting reclaims memory.

Check and run each complete program with `cinch check main.cinch` and `cinch run main.cinch`.

# Before you start

You need function arrows from [chapter 3](03-functions.md), `case` and records from [chapter 4](04-data-and-matching.md), effect rows from [chapter 10](10-effects-and-io.md), and handlers from [chapter 11](11-handlers-and-sequencing.md).

# Read the usage annotation

Multiplicity sits between the parameter type and the arrow: `Int %1 -> Int` must consume its argument once on every execution path.

| Arrow | Meaning | Common use |
| --- | --- | --- |
| `a %0 -> b` | erased; body may not use it at runtime | phantom or proof witness |
| `a %1 -> b` | consumed exactly once on every path | linear resource or token |
| `a %aff -> b` | consumed at most once | resumption `k`, optional close |
| `a %many -> b` | used any number of times | ordinary data (default) |

Unannotated arrows default to `%many`. A `%1` parameter checks every reachable path, enforcing a static usage protocol rather than counting source text appearances.

# Exactly once on every path

Two mutually exclusive `if` branches that each use a `%1` argument once satisfy `%1`:

<!-- cinch:run exit=0 -->
```cinch
choose: Bool -> Int %1 -> Int
choose flag value = if flag then value else value

main: Int
main = if choose False 42 == 42 then 0 else 1
```

If one branch drops `value`, the checker reports `used 0 to 1 time(s) (unused on some path)`.

Disjoint record fields count as separate parts of one linear record, so `increment c = Counter { ..c, base = c.base + c.delta }` reads `base` and `delta` once each to build the updated record. Reading the *same* field twice fails:

<!-- cinch:reject contains="but is used 2 time(s)" -->
```cinch
data Counter = { base: Int, delta: Int }

twice: Counter %1 -> Int
twice c = c.base + c.base

main: Int
main = 0
```

```text
cinch: 4:11: multiplicity %1: c must be used exactly once on every path, but is used 2 time(s) (in main.cinch)
```

# A linear value consumed once

Combining a private constructor with a `%1` parameter creates an unforgeable resource protocol:

Fragment:

```cinch
data Permit
  | Permit Int

release: Permit %1 -> Int
release p = case p of
  Permit budget -> budget
```

Every caller holding a `Permit` must pass it to `release` (or another `%1` consumer) once. Hiding the `Permit` constructor behind a module's `export` list ([chapter 8](08-modules.md)) prevents callers from constructing or bypassing it.

# A duplicated or dropped linear value

Using a `%1` value twice fails immediately:

<!-- cinch:reject contains="but is used 2 time(s)" -->
```cinch
duplicate: Int %1 -> Int
duplicate n = n + n

main: Int
main = 0
```

```text
cinch: 2:15: multiplicity %1: n must be used exactly once on every path, but is used 2 time(s) (in main.cinch)
```

Dropping a `%1` value reports `but is never used`. `%aff` allows zero or one use, and `%0` forbids any runtime use. Never work around a protocol error by changing `%1` to `%many`; keep the type honest.

# Copy is controlled by the compiler

`Copy` is a compiler-derived structural signature (`Copy is a compiler-known class with structural instances; it has no user instances`). `copyOut` copies an owned value out of a borrow when its type is `Copy`, and cannot be called on a `%1` value directly because copying counts as a second use:

<!-- cinch:reject contains="cannot be duplicated" -->
```cinch
steal: Int %1 -> Int
steal x = copyOut x

main: Int
main = 0
```

```text
cinch: 2:19: multiplicity %1: copyOut would copy x, but a value bound %1 cannot be duplicated (copying needs a %many binder or a borrow) (in main.cinch)
```

# Borrow when you only need to read

`Ref region a` is a shared read-only borrow, and `Mut region a` is an exclusive mutable borrow. Reading through a borrow does not consume the owner:

<!-- cinch:run exit=0 -->
```cinch
peek: Ref region Int -> Int
peek value = copyOut value + 1

main: Int
main = if peek (borrow 41) == 42 then 0 else 1
```

`borrow e` creates a `Ref` valid within `region`, and `copyOut value` reads an `Int` copy out of it. Because `region` is auto-generalized as a type parameter on `peek`, callers know the borrow cannot outlive the call.

Create an exclusive borrow with `mutBorrow` and update it with `refSet`:

<!-- cinch:run exit=0 -->
```cinch
wrote: Mut region Int -> Int
wrote cell = let written = refSet cell 42 in copyOut cell

main: Int
main =
  let observed = wrote (mutBorrow 41)
  in if observed == 42 then 0 else 1
```

Two live `Mut` borrows of the same region, or a `Ref` and `Mut` of the same region in one signature, are rejected because a shared read and an exclusive write cannot coexist.

# A borrow must not outlive its region

The region checker ensures no borrow escapes the scope that owns its backing storage. In the example below, `~y` creates a local lazy cell whose result is borrowed by `demand y`:

<!-- cinch:reject contains="region escape" -->
```cinch
ignore: a -> Int
ignore x = 1

main: Int
main = ignore (let ~y = 2 in demand y)
```

```text
cinch: 5:16: region escape: a borrow, memo cell or Eval effect of region r#13 leaves its scope in Ref r#13 Int (in main.cinch)
```

Passing `demand y` out of the `let ~y` scope would leave a dangling borrow after the cell is reclaimed, so the compiler rejects it (and similarly rejects closures capturing a borrow across its region). Laziness and memo cells are covered in [chapter 16](16-explicit-laziness.md).

# What reclamation does at runtime

Cinch reclaims memory through reference counting rather than a tracing garbage collector. Every heap object carries a count incremented on alias (`cinch_dup`) and decremented on drop (`cinch_drop`), freeing the block as soon as its count hits zero.

Static literals and interned `Symbol` cells carry an immortal count (`0`) and are never freed. Objects shared across concurrent tasks switch to atomic reference counting before the task starts so the last thread to drop frees the memory safely.

Running out of heap, stack, or thread budget exits cleanly with status `73`:

```text
cinch: exhausted: heap (100010 bytes)
```

`CINCH_HEAP_LIMIT` caps live heap bytes for testing, keeping runtime exhaustion distinct from application exit codes.

# A program with one handler and one linear resource

<!-- cinch:run exit=0 stdout="42 7\n" -->
```cinch
effect Ask
  ask: [Ask] Int

data Permit
  | Permit Int

release: Permit %1 -> Int
release p = case p of
  Permit budget -> budget

line: Int -> Int -> String
line a b = string-concat-all [int-to-string a, " ", int-to-string b, "\n"]

main: [IO r] Int
main = do
  let total = handle ask + 2 with Ask
        ask resume k -> k 40
      granted = release (Permit 7)
  written <- ioWrite (string-to-bytes (line total granted))
  0
```

This prints `42 7` and exits `0`: `handle ask + 2 with Ask` resumes with `40` to compute `42`, `release (Permit 7)` consumes the linear `Permit` once, and `ioWrite` prints the formatted line using `main`'s `[IO r]` authority.

# What the compiler enforces

| Rule | Diagnostic family |
| --- | --- |
| `%1` consumed once on every path | `multiplicity %1: ... must be used exactly once on every path` |
| `%aff` consumed at most once | `multiplicity %aff: ... must be used at most once` |
| `%0` never used at runtime | `multiplicity %0: ... is erased and must never be used` |
| `copyOut` cannot duplicate `%1` | `copyOut would copy ... but a value bound %1 cannot be duplicated` |
| `Copy` has no user instances | `Copy is a compiler-known class with structural instances` |
| `Mut` borrows are unique per region | `exclusive borrows are unique; ... would alias another live borrow` |
| Borrows stay within their region | `region escape: ... leaves its scope` |
| Heap limits exit cleanly | `cinch: exhausted: heap (<n> bytes)` (exit `73`) |

# Diagnostics you will meet

| You wrote | Message |
| --- | --- |
| duplicated `%1` use | `cinch: 2:15: multiplicity %1: n must be used exactly once on every path, but is used 2 time(s) (in main.cinch)` |
| dropped `%1` use | `cinch: 2:11: multiplicity %1: n must be used exactly once on every path, but is never used (in main.cinch)` |
| used `%0` parameter | `cinch: 2:9: multiplicity %0: n is erased and must never be used, but is used 1 time(s) (in main.cinch)` |
| `%aff` used twice | `cinch: 2:16: multiplicity %aff: n must be used at most once, but is used 2 time(s) (in main.cinch)` |
| `copyOut` on `%1` | `cinch: 2:19: multiplicity %1: copyOut would copy x, but a value bound %1 cannot be duplicated ... (in main.cinch)` |
| aliased `Mut` borrow | `cinch: 2:10: region region#844: exclusive borrows are unique; b would alias another live borrow ... (in main.cinch)` |
| escaping borrow | `cinch: 5:16: region escape: a borrow, memo cell or Eval effect of region r#13 leaves its scope in Ref r#13 Int (in main.cinch)` |

# Exercises

1. `consume: Int %1 -> Int` defined as `consume x = if True then x else 0` is rejected. Explain why a constant `True` condition does not satisfy `%1`.
2. Write `describe: Permit %1 -> String` returning `"permit <budget>"` while consuming the permit, and explain what a caller cannot do afterward.

<details><summary>Answer to exercise 1</summary>

Multiplicity checking inspects all syntactic branches regardless of constant conditions. Because the `else` branch returns `0` without consuming `x`, the checker rejects the function as `used 0 to 1 time(s) (unused on some path)`.

</details>

<details><summary>Answer to exercise 2</summary>

`describe p = case p of Permit budget -> string-concat "permit " (int-to-string budget)`. Because `describe` takes `Permit %1`, the permit is consumed when `describe` is called, and the compiler prevents the caller from passing that same `Permit` to `release` afterward.

</details>

Continue with [chapter 13](13-refinements-and-safe-operations.md), where types carry logical predicates that arithmetic and bounds checks rely on.
