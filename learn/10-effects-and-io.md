# 10. Effects, capabilities, and a program that prints

Pure functions compute values from their arguments without touching files, clocks, or stdout. To perform I/O, a Cinch function declares what effect it performs in square brackets before its return type (`[IO r] Int`). Effect labels like `IO r` carry runtime authority directly from the program's entry point, while pure read-only configuration can travel through lexical capabilities without adding any effects at all.

Check and run each complete program with `cinch check main.cinch` and `cinch run main.cinch`.

# Before you start

You need function types from [chapter 3](03-functions.md), `case` and `List` from [chapters 4](04-data-and-matching.md) and [5](05-recursion-and-collections.md), and imports from [chapter 8](08-modules.md). You also need `clang` on `PATH` for `run`.

# Three pieces, kept distinct

| Piece | Where it appears | What it grants | Example |
| --- | --- | --- | --- |
| Effect row | prefix `[...]` before a result type | permission and evidence to run an effect | `[IO r] Int` |
| Host boundary | entry point (`main`, tests, FFI exports) | root authority to run I/O | `main: [IO r] Int` |
| Lexical capability | `=>` constraint + `with` | read-only environment without effects | `Read Settings => ...` |

Effect rows sit directly in front of the return type: `Int -> [IO r] Unit` takes an `Int`, may perform `IO` in region `r`, and returns `Unit`. A function with no `[...]` prefix is pure. Rows may list multiple effects or end with a tail variable (`[IO r, ..e] a`) so higher-order functions can forward a callback's effects.

Only program boundaries such as `main: [IO r] Int`, `#[test]` functions, and foreign exports introduce root `IO` authority. Helper functions simply declare `[IO r]` in their return type and receive that authority from their caller.

# The two operations this chapter uses

`ioWrite` writes raw UTF-8 bytes to stdout and has the signature `Bytes -> [IO r] Unit`. It is built into the prelude, so no import is needed.

`ioWrite` takes `Bytes` rather than `String` because text and byte streams are distinct: `string-to-bytes` encodes a `String` as UTF-8 without adding a trailing newline, so include `"\n"` explicitly when you want a line break.

# A program that prints

<!-- cinch:run exit=0 stdout="total 12\n" -->
```cinch
total: List Int -> Int
total xs = case xs of
  Nil -> 0
  Cons x rest -> x + total rest

report: Int -> [IO r] Unit
report n = ioWrite (string-to-bytes (string-concat-all ["total ", int-to-string n, "\n"]))

main: [IO r] Int
main = do
  let values = Cons 3 (Cons 4 (Cons 5 Nil))
      sum = total values
  written <- report sum
  0
```

This prints `total 12` followed by a newline and exits `0`.

Notice three things:
- `main: [IO r] Int` is a suspended computation of type `[IO r] Int` rather than a `Unit -> ...` function; the runtime invokes it with host `IO` authority.
- `report: Int -> [IO r] Unit` declares `[IO r]` so it can call `ioWrite`, while `total: List Int -> Int` stays pure.
- `main` ends directly with `0`, which becomes the process exit code.

# Sequence steps with do

A `do` block executes statements in source order and passes each result forward:

| Form | Meaning |
| --- | --- |
| `x <- action` | run `action`, bind its result to `x` |
| `let x = expression` | bind a pure expression without sequencing effects |
| `expression` (final line) | value returned by the `do` block |

Plain `do` adds no wrapper type: statements evaluate directly in order, and the block's effect row is the union of the effects performed inside it. ([Chapter 11](11-handlers-and-sequencing.md) shows how `<-?` and `do (Result)` short-circuit error containers.)

# Exit statuses are the returned number

`main`'s returned `Int` becomes the exit code, truncated to the low eight bits: `0` succeeds, `3` exits `3`, and `300` wraps to `44`. Keep `main: Int` when a program performs no I/O, and use `main: [IO r] Int` when it prints or reads arguments.

Read command-line arguments with `process-args` from [effect/process](../library/effect/process.md), which carries `[IO r]` just like `ioWrite` (`cinch run main.cinch arg1 arg2` forwards extra arguments after the filename). Running out of heap exits separately with status `73` and a runtime diagnostic on stderr.

# When one piece is missing

Calling an effectful operation under a pure signature fails because the empty effect row `[]` does not admit `IO`:

<!-- cinch:reject contains="effect rows do not match" -->
```cinch
shout: String -> Unit
shout text = ioWrite (string-to-bytes text)

main: [IO r] Int
main = do
  written <- shout "hi"
  0
```

```text
cinch: 2:1: effect rows do not match: [] vs [IO r#845, ..?r894] (in main.cinch)
```

Calling an `[IO r]` helper from a pure `main: Int` fails for the exact same reason: the caller's row lacks `IO r`:

<!-- cinch:reject contains="effect rows do not match" -->
```cinch
shout: String -> [IO r] Unit
shout text = ioWrite (string-to-bytes text)

main: Int
main = do
  written <- shout "hi"
  0
```

Changing `main: Int` to `main: [IO r] Int` grants the host `IO` authority needed to run `shout`.

Pure lexical capabilities follow a similar scoping rule. Requiring `Read Settings =>` without providing `with (Read ...)` in scope fails with a missing-capability error:

<!-- cinch:reject contains="Read" -->
```cinch
import effect/reader

data Settings = { scale: Int, offset: Int }

adjust: (cfg: Read Settings) => Int -> Int
adjust x =
  let s = asks (\c -> c.scale)
      b = asks (\c -> c.offset)
  in x * s + b

main: Int
main = if adjust 4 == 18 then 0 else 1
```

Wrapping the call in `run-reader` (or `with (Read ...)` directly) supplies the capability.

# Pass a capability where you need it

Lexical capabilities are ordinary values passed implicitly via `=>`. Naming the capability parameter `(cfg: Read Settings) =>` on `adjust` lets you override it at a call site with `@{cfg = Read custom}` instead of reading from an enclosing scope:

```cinch
apply-custom: Settings -> Int -> Int
apply-custom custom n = adjust @{cfg = Read custom} n
```

Nested `with` blocks shadow earlier capabilities of the same type within their scope and restore the outer binding afterward.

# Lexical environments without effects (`effect/reader`)

Any `data` type marked `#[capability]` can pass read-only configuration lexically through `=>` without polluting effect rows. The standard module [effect/reader](../library/effect/reader.md) provides `Read a` and `TaggedRead tag a` so pure functions can read shared settings cleanly:

<!-- cinch:run exit=42 -->
```cinch
import effect/reader

data Settings = { scale: Int, offset: Int }

adjust: (cfg: Read Settings) => Int -> Int
adjust x =
  let s = asks (\c -> c.scale)
      b = asks (\c -> c.offset)
  in x * s + b

main: Int
main = run-reader (Settings { scale = 3, offset = 6 }) do
  let outer = adjust 4
      inner = local (\c -> Settings { ..c, offset = c.offset + 10 }) (adjust 2)
  outer + inner + 2
```

Because `run-reader` expects a delayed computation, Cinch auto-thunks the `do` block and the `adjust 2` argument without extra `\` wrappers. `adjust` keeps an empty effect row (no `[IO r]`), `local` temporarily updates `Settings` using `Settings { ..c, ... }`, and `main` exits `42`.

# What the compiler enforces

| Rule | Result |
| --- | --- |
| A body performing `IO r` needs `[IO r]` in its signature | `effect rows do not match` |
| Only host boundaries introduce root `IO` | pure `main: Int` cannot call `[IO r]` helpers |
| `string-to-bytes` encodes UTF-8 without adding a newline | add `"\n"` explicitly |
| Lexical capabilities (`Read a =>`) stay pure | missing capability fails unless supplied by `run-reader` or `with` |

An effect row states permission, not execution history: `[IO r]` does not prove a function printed anything, only that it was allowed to.

# Diagnostics you will meet

Performing `IO r` inside a pure function reports the row mismatch:

```text
cinch: 2:1: effect rows do not match: [] vs [IO r#845, ..?r894] (in main.cinch)
```

Using a `Read` capability without `run-reader` or `with` reports the missing capability constraint in scope.

# Exercises

1. Update `report` in the printing program to print `total 12` with no trailing newline, then print it twice on one line separated by a space. Keep exit status `0`.
2. Write `banner: String -> [IO r] Unit` that prints the string between two dashed lines (`-----`), and call it from `main: [IO r] Int`.

<details><summary>Answer to exercise 1</summary>

Drop `"\n"` for the first version (`string-concat "total " (int-to-string n)`), and for the second join both occurrences with `" "` and a single trailing `"\n"`: `string-concat-all ["total ", int-to-string n, " total ", int-to-string n, "\n"]`. `main` still ends with `0`.

</details>

<details><summary>Answer to exercise 2</summary>

```cinch
banner: String -> [IO r] Unit
banner text = do
  opened <- ioWrite (string-to-bytes "-----\n")
  body <- ioWrite (string-to-bytes (string-concat text "\n"))
  closed <- ioWrite (string-to-bytes "-----\n")
  ()
```

Each write runs in order inside `do`, and `main: [IO r] Int` calls `banner` before returning `0`.

</details>

Continue with [chapter 11](11-handlers-and-sequencing.md), which defines custom effects, writes inline handlers, and short-circuits error containers.
