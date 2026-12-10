# 1. Build and run your first program

Cinch is a strict functional language: every top-level declaration carries an explicit type, and the compiler verifies types before generating machine code. In this chapter you build the compiler, write a small program in `main.cinch`, and run the commands the rest of the book uses:

```sh
cargo build --manifest-path seed/Cargo.toml && \
  cinch check main.cinch && \
  cinch run main.cinch && \
  cinch build main.cinch -o answer
```

Prerequisites: a terminal, a checkout of the Cinch repository, Rust with Cargo to build the compiler, and `clang` on `PATH` to link native executables. Every chapter after this one assumes `cinch` is on `PATH`.

# Build the compiler

From the repository root, build `cinch` and add it to `PATH`:

```sh
cargo build --manifest-path seed/Cargo.toml && \
  export PATH="$PWD/seed/target/debug:$PATH" && \
  cinch --help
```

`cinch --help` prints the available commands. This tutorial relies on `check` (typechecks without linking), `run` (compiles and executes in one step), `build` (writes an executable you start yourself), and `emit-ir` (prints the generated LLVM IR).

`clang` must be on `PATH` for `build` and `run`, because Cinch emits LLVM IR and links it against the runtime. `check` never invokes the linker. If `clang` is missing or broken, `check` still succeeds while `build` reports:

```
cinch: failed to run /nonexistent/clang: No such file or directory (os error 2)
```

Set `CINCH_CLANG` when you want to point the compiler at a specific `clang` binary.

# A complete program

Create an empty directory, save this as `main.cinch`, and run every command in that directory:

<!-- cinch:run exit=0 -->
```cinch
double: Int -> Int
double n = n + n

main: Int
main = if double 21 == 42 then 0 else 1
```

# Check, run, and build

```sh
cinch check main.cinch
cinch run main.cinch
cinch build main.cinch -o answer
./answer
```

`check` prints nothing and exits 0. `run` runs the compiled program and exits with its status. `build` writes the executable to the `-o` path (`answer`), and `./answer` exits 0.

This program prints nothing because it has no I/O permission yet. Until [chapter 10](10-effects-and-io.md) introduces effects, programs report their outcome through their exit status.

Without `-o`, `build` names the executable after the entry file (`./main`, with `main.ll` beside it). The `build/` directory next to the source holds the packed binary interface archive (`main.cpk`), a build manifest, and any compile-time snapshots. See [using the compiler](../reference/01-using-the-compiler.md) for the full command surface and artifacts.

# Read the program in source order

A Cinch file gets its module name from its file path (`main.cinch` defines module `main`), so top-level declarations start at column 1 with no `module` header.

`double: Int -> Int` is a type signature. The tight colon `:` attaches to the name being typed (`double:`) and states that `double` takes one `Int` and returns an `Int`. The next line, `double n = n + n`, binds the parameter `n` and evaluates `n + n`.

`main: Int` declares the entry point. Its body applies `double` to `21` (function application uses a space, not parentheses) and compares the result with `==`. An `if` expression requires a `Bool` condition and two matching branches, returning `0` here because `double 21` equals `42`.

# Entry points

Two signatures are accepted for `main`:

| Declaration | Meaning |
| --- | --- |
| `main: Int` | Pure entry point. Its integer value becomes the process exit status. |
| `main: [IO r] Int` | Effectful entry point with host I/O authority, returning the exit status. |

We use `main: Int` until effects appear in chapter 10, then switch to `main: [IO r] Int`. A file defines one root module (and may nest sub-modules inside it), and only the entry module defines `main`.

# Exit statuses

The exit status is one byte. The compiler converts the returned `Int` to a machine integer and the operating system keeps the low eight bits, so values outside 0 to 255 wrap:

| `main` returns | Status |
| --- | --- |
| `0` | 0 |
| `3` | 3 |
| `255` | 255 |
| `256` | 0 |
| `300` | 44 |
| `-1` | 255 |

Return `0` for success and small positive integers for distinct failure cases. Values above 255 wrap silently, so `300` and `44` look identical to a caller.

# What the compiler enforces

- Top-level declarations start at column 1; the file path supplies the module name.
- Every top-level value requires a type signature with `:`.
- `main` has type `Int` or `[IO r] Int`, and only the entry module defines it.
- Every expression has one static type. Passing too many arguments to a function is a compile error.
- Branches of `if` must agree on their type, and the condition must have type `Bool`.

# Diagnostics you will meet

Messages follow the shape `cinch: LINE:COL: message (in FILE)`:

| Message | What produced it |
| --- | --- |
| `cinch: 2:8: type mismatch: expected Bool, got Int (in main.cinch)` | `main: Int` with the body `True` |
| `cinch: 5:15: type mismatch: expected Bool, got Int (in main.cinch)` | `double True` where `double: Int -> Int` |
| `cinch: main must have type Int or [IO r] Int, got Nat` | `main: Nat` |
| ``cinch: this program has no `main`; `emit-ir`, `build`, and `run` need `main: Int` in the entry module`` | `build` or `run` on a file with no `main` |

# A type error and a failed check

A type error stops compilation before any binary exists, whereas a failed runtime check compiles and exits nonzero.

Here the type checker rejects `main = True` because `True` is a `Bool` where `main` promises an `Int`:

<!-- cinch:reject contains="type mismatch: expected Bool, got Int" -->
```cinch
main: Int
main = True
```

By contrast, this program is well typed, builds, and exits 1 because `double 20` is `40`, not `42`:

<!-- cinch:run exit=1 -->
```cinch
double: Int -> Int
double n = n + n

main: Int
main = if double 20 == 42 then 0 else 1
```

The type checker verifies types, not business logic: a program that passes `check` can still take the `else` branch and exit 1.

# Exercises

1. Add `triple: Int -> Int` with its definition, and make `main` succeed only when `triple 14 == 42`.

<details><summary>Answer</summary>

Write `triple: Int -> Int` above `triple n = n + n + n` (or `triple n = n * 3`) at column 1, and set `main = if triple 14 == 42 then 0 else 1`.

</details>

2. Make the program exit with status `3` when `double 5 == 10`, and `0` otherwise. Then change `3` to `259` and explain the status you observe.

<details><summary>Answer</summary>

`main = if double 5 == 10 then 3 else 0` exits 3. Changing `3` to `259` still exits 3, because the operating system keeps only the low eight bits of the result (`259 - 256 = 3`).

</details>

Next: [values, expressions, and layout](02-values-and-layout.md).
