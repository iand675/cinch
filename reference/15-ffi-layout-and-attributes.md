# Foreign code, representation attributes, and inline primitives

A `foreign` declaration or inline `prim` body crosses Cinch's trust boundary. The compiler enforces everything visible at that boundary (calling convention, C-compatible layouts, effect rows, ownership roles, and inline IR containment) while recording LLVM codegen and the runtime under `lowering.trusted` in `build/<entry>.manifest.json` rather than claiming a proof over external code.

# Foreign declarations

```text
foreign import ccall "symbol" local-name: Type
foreign export ccall "symbol" local-name: Type
```

The grammar reserves `ccall` and `component`. Use `ccall` directly on `foreign` declarations; WebAssembly Component Model boundaries use generated WIT adapters (see [Chapter 19](19-targets-and-components.md)).

## Effects at the boundary

Every `foreign import` must declare at least one boundary effect such as `[Foreign <Boundary>]` or `[IO r]`. Add modifier labels when a C call requires extra scheduler or safety tracking:

| Modifier label | When to attach |
| --- | --- |
| `[Blocking]` | The C call may block an OS thread (must be discharged inside concurrent scopes). |
| `[Fail]` | The foreign call can raise a C-level failure condition. |
| `[Global]`, `[Reentrant]`, `[ThreadAffine]` | The foreign call touches shared global state, re-enters Cinch, or must stay on one OS thread. |

Mark calls that may never return with `#[diverges]`:

<!-- cinch:reject contains="a foreign import must declare its effects" -->
```cinch
foreign import ccall "cinch_clock_wall_ns" wall-ns: () -> U64

main: Int
main = 0
```

The tag after `Foreign` (such as `Lib`, `Component`, or any domain name) tracks through the effect row up to `main: [..e] Int`.

When a foreign call carries `[Blocking]`, host boundaries (`main` and `foreign export`) admit it directly, while concurrent task scopes require discharging it via `run-blocking` or its cancellable counterparts (see [Chapter 13](13-concurrency-and-runtime.md)).

## Marshaled types

Only types with a defined C ABI layout may cross a `ccall` boundary:

| Status | Types |
| --- | --- |
| **Admitted** | Fixed-width integers and floats (`I8` to `I64`, `U8` to `U64`, `Isize`, `Usize`, `F32`, `F64`), `Unit` (`()`), `Bytes`, `RawPtr t`, `opaque type`, and `#[repr(C)]` / `#[repr(packed)]` / `#[repr(transparent)]` aggregates. |
| **Rejected** | Arbitrary-precision `Int` and `Nat`, closures, dictionaries, vectors, dependent pairs, erased proofs, and unannotated `data` records or sums. |

## Preconditions and trusted postconditions (`#[trust-contract]`)

`foreign import` signatures accept ordinary refinements on parameters (such as `{ x: I64 | x > 0 }` or `NonZero I64`) and constraint preconditions (`=>`) at **zero trust cost**: the compiler checks them at every Cinch call site and erases them at the C ABI boundary.

Because external C return guarantees cannot be checked statically, refined return types on non-runtime `foreign import` declarations require `#[trust-contract]` (optionally carrying an audit note such as `#[trust-contract("POSIX read returns -1..=count")]`).

Every `#[trust-contract]` binding records transitively under `assumptions.declared` in compiled `.cpk` interfaces and build manifests, and is forbidden under `#![profile("jpl")]`.

Conversely, `foreign export` may return a refined type at zero trust cost (Cinch proved the postcondition), while refined parameters or `=>` preconditions on `foreign export` are rejected because C callers are unchecked.

## Linking a foreign import

`cinch build` and `cinch run` automatically link the Cinch runtime archive (`libcinchruntime.a`), resolving runtime symbols such as `cinch_clock_wall_ns` with no extra flags:

<!-- cinch:run exit=0 -->
```cinch
#[diverges]
foreign import ccall "cinch_clock_wall_ns" wall-ns: () -> [Foreign Lib] U64

main: [Foreign Lib] Int
main = if eq-u64 (wall-ns ()) 0 then 1 else 0
```

In `cinch emit-ir`, the compiler emits the external C declaration plus a wrapper that passes the result through LLVM `freeze` so uninitialized bits from foreign code cannot taint downstream optimizations:

```llvm
declare i64 @"cinch_clock_wall_ns"()

define i64 @"main/wall-ns"(i64 %p0) #0 {
entry:
  %t0 = call i64 @"cinch_clock_wall_ns"()
  %t1 = freeze i64 %t0
  ret i64 %t1
}
```

## Passing byte buffers to C

`Bytes` values are reference-counted handles, not raw pointers. `bytes-data` extracts the payload's base address as a machine word for C functions taking `const char *` or `void *`:

<!-- cinch:run exit=0 -->
```cinch
#[diverges]
foreign import ccall "strlen" c-strlen: I64 -> [Foreign Lib] I64

main: [Foreign Lib] Int
main =
  let raw = string-to-bytes "note.txt"
      n = bytes-len raw
      path = bytes-new (n + 1)
      _ = bytes-copy-range path raw 0 0 n
      _ = bytes-set path n 0
  in if eq-i64 (c-strlen (bytes-data path)) 8 then 0 else 1
```

Three rules govern `bytes-data`: the buffer payload never moves while live (`Bytes` is pinned), the caller retains ownership across the foreign call, and the buffer is not NUL-terminated (allocate `n + 1` bytes and write `0`, as above).

## Calling OS libraries directly

Because `ccall` links against the platform C library, OS interfaces bind directly in Cinch. Under `prim/sys`, the standard library dispatches low-level filesystem bindings to target-specific modules (`prim/sys/darwin`, `prim/sys/linux`, and a portable fallback).

On macOS (`darwin`), a create, write, seek, read, and unlink round trip uses `prim/sys/darwin` directly:

<!-- cinch:run exit=0 -->
```cinch
import data/bytes
import data/nat
import data/result
import data/string
import prim/sys/darwin

main: [IO r] Int
main = case sys-create "doc-fs-probe.txt" of
  Err _ -> 1
  Ok fd -> case sys-write fd (string-to-bytes "hello") 0 5 of
    Err _ -> 2
    Ok n -> case n == 5 of
      False -> 3
      True -> case sys-close fd of
        Err _ -> 4
        Ok _ -> case sys-open-read "doc-fs-probe.txt" of
          Err _ -> 5
          Ok rd -> case sys-lseek rd 0 sys-seek-end of
            Err _ -> 6
            Ok size -> case size == 5 of
              False -> 7
              True -> case sys-lseek rd 0 sys-seek-set of
                Err _ -> 8
                Ok _ ->
                  let buf = bytes-new 5
                  in case sys-read rd buf 0 5 of
                    Err _ -> 9
                    Ok got -> case got == 5 of
                      False -> 10
                      True -> case sys-close rd of
                        Err _ -> 11
                        Ok _ -> case string-from-bytes buf of
                          None -> 12
                          Some text -> case text == "hello" of
                            False -> 13
                            True -> case sys-unlink "doc-fs-probe.txt" of
                              Err _ -> 14
                              Ok _ -> 0
```

# Linking native objects, libraries, and C++

Pass compiled C, C++, or Rust objects and archives with `--native-object` (repeatable), or emit native libraries directly:

- `cinch build main.cinch --native-object helper.o --native-object libfoo.a -o prog` links additional native objects into an executable (`cinch run` accepts `--native-object` too).
- `cinch build lib.cinch --shared -o libfoo.so` (or `.dylib`) produces a shared library without requiring `main`.
- `cinch emit-object lib.cinch -o libfoo.o` emits a native object plus its `.abi.json` manifest.
- `cinch cxx <bindings.json> --out-dir <dir>` and `cinch cxx build ...` generate C++17 bindings and build native C++ exports or Godot GDExtensions.

Package-level native link inputs (such as `link` and `pkg-config`) live in [Chapter 01](01-using-the-compiler.md#output-linking-and-optimization) and [Chapter 29](29-package-management.md). Unresolved `foreign import` symbols fail at link time when `clang` links the binary:

```text
$ cinch build main.cinch -o prog
cinch: clang failed to link prog.ll: undefined reference to `docs_no_such_symbol'
clang: error: linker command failed with exit code 1 (use -v to see invocation)
```

# Foreign exports

`foreign export ccall` exposes an already-declared Cinch function under a C symbol name (the Cinch signature must precede the export):

<!-- cinch:run exit=0 -->
```cinch
answer: I64 -> I64
answer x = wrapping-add-i64 x 1

foreign export ccall "cinch_docs_answer" answer: I64 -> I64

main: Int
main = if answer 41 == 42 then 0 else 1
```

A `foreign export ccall` acts as a host boundary introducing root `[IO r]` authority on entry from C, and requires its effect row to satisfy `Direct` (tail-resumptive only, because an aborting or suspending effect cannot unwind across a C ABI stack frame). The backend freezes incoming machine words before entering the Cinch function:

```llvm
define i64 @"cinch_docs_answer"(i64 %c0) {
entry:
  %t0 = freeze i64 %c0
  %t1 = call i64 @"main/answer"(i64 %t0)
  ret i64 %t1
}
```

# Aggregate crossings: `#[byval]` and `#[sret]`

Aggregates crossing a C boundary must declare an explicit layout (`#[repr(C)]`, `#[repr(packed)]`, or `#[repr(transparent)]`); unannotated `data` records are rejected.

By default, aggregate parameters pass as pointers to call-scoped stack copies, and aggregate return values are rejected unless marked. Attach `#[byval]` or `#[sret]` to `foreign` declarations for by-value parameter passing and by-value aggregate returns:

<!-- cinch:check -->
```cinch
#[repr(C)]
data Big = {
  a: I64,
  b: I64,
  c: I64,
}

#[diverges]
#[byval]
foreign import ccall "sum_big" sum-big: Big -> [Foreign Lib] I64

#[diverges]
#[sret]
foreign import ccall "mk_big" mk-big: I64 -> [Foreign Lib] Big

main: [Foreign Lib] Int
main = if sum-big (mk-big 5) == 18 then 0 else 1
```

Cinch lowers `#[byval]` and `#[sret]` directly for the active target's C ABI:

| Target ABI | `#[byval]` parameter | `#[sret]` result |
| --- | --- | --- |
| **System V x86-64** (Linux, macOS) | Up to 16 bytes in registers (`i64` / `double` / `<2 x float>` / `float`); larger or misaligned structs via `byval` stack copy. | Up to 16 bytes in registers; larger via `sret` buffer (`void` return). |
| **AAPCS64** (ARM64 Linux, macOS) | HFA of 1 to 4 `float`/`double` as array; up to 16 bytes as `i64` / `[2 x i64]`; larger as `ptr nonnull align N`. | Same register rules; larger via `sret` buffer. |
| **Microsoft x64** | 1, 2, 4, or 8-byte struct as integer; otherwise caller-copy pointer. | Same integer rule; larger via `sret` buffer. |
| **wasm32** | Single-scalar struct as scalar; otherwise `byval`. | Same scalar rule; larger via `sret` buffer. |

For the 24-byte `Big` above, x86-64 emits `ptr byval(%__sl_layout_0) align 8` and ARM64 emits `ptr nonnull align 8` for the parameter, while both emit `ptr sret(%__sl_layout_0) align 8` for the result. Aggregates containing 16-byte scalars or targeting an unsupported ABI fail checking rather than guessing.

The checker rejects invalid placements and mismatches: `#[byval]` with no aggregate parameter, `#[sret]` without an aggregate result, an aggregate foreign result without `#[sret]`, or either attribute placed on an ordinary Cinch function.

# Representation and function attributes

Every attribute outside `#[meta(...)]` must be compiler-owned or declared with `meta attr name (...) on ...` ([Chapter 14](14-staging-and-macros.md)); unrecognized names fail checking.

- **Layout (`#[repr(...)]`):** `#[repr(C)]`, `#[repr(packed)]`, `#[repr(transparent)]`, alignment, and discriminant-width attributes fix byte layouts and interface ABI identity. See [Chapter 24](24-type-layout.md) and [Chapter 23](23-attributes-and-pragmas.md#repr-every-current-variant).
- **Function and module hints:**

| Attribute | Placement | Effect |
| --- | --- | --- |
| `#[inline]`, `#[inline(always)]`, `#[inline(never)]`, `#[noinline]` | Function declaration | Inlining hint (`#[inline(never)]` / `#[noinline]` blocks both driver unfolding and Core inlining). |
| `#[cold]` | Function or branch | Marks the function cold or sets branch weight `0`. |
| `#[unroll(N)]`, `#[unroll(0)]`, `#[unroll(disable)]` | Function declaration | Advisory loop-unroll hint (`llvm.loop.unroll.*`); counts above `2147483647` fail checking. |
| `#[weight(n)]`, `#[likely]`, `#[unlikely]` | Clause, `case` arm, guard, `if` | Decision-point branch weights. |
| `#[meta(...)]` | Any declaration, field, ctor, branch | Opaque metadata with no semantic or runtime effect. |
| `#![profile("jpl")]`, `#![deny-warnings]` | Top of file or nested `module` | Module-wide safety profile or warning escalation. |

`#[meta(...)]` attaches arbitrary non-semantic metadata anywhere attributes are allowed:

<!-- cinch:run exit=0 -->
```cinch
#[meta(owner = "docs")]
answer: Int
answer = 1

main: Int
main = if answer == 1 then 0 else 1
```

For the full attribute grammar and safety assertions (`#[no-alloc]`, `#[recursion(...)]`, `#[no-instrument]`), see [Chapter 23](23-attributes-and-pragmas.md) and [Chapter 22](22-safety-assertions-and-llvm.md).

# Inline primitives

A `prim` declaration pairs a Cinch signature with one or more inline target-IR bodies. Raw target-IR capture begins immediately after `:` on the indented body block (no `where` keyword):

<!-- cinch:run exit=0 -->
```cinch
prim add-word: U32 -> U32 -> U32
  llvm {
    %sum = add i32 %0, %1
    ret i32 %sum
  }

main: Int
main = if add-word 40 2 == 42 then 0 else 1
```

Today `llvm`, `wasm`, and admitted `asm` bodies lower to target code, while reserved families such as `clr` are rejected by name.

`prim` bodies accept trailing clauses:

- `when <atom>`: target-profile predicate selecting when the body applies.
- `justify <term>`: soundness evidence for a representation choice.
- `uses (name: type), ...`: external callee vocabulary the body may call.
- `immarg 0, 1`: marks parameters that must lower as immediate constants.
- Leading `unsafe`: opts out of containment checking for that body while trusting its effect row.

## Target conditions

Each `when` clause evaluates against the **compile target profile** (never the build host), and any atom may be negated with `not (<atom>)`:

| Atom | Holds when |
| --- | --- |
| `Available <capability>` | The target profile supplies capability evidence for `<capability>`. |
| `arch <name>` | Target architecture matches `x86_64`, `aarch64`, or `wasm32`. |
| `os <name>` | Target OS matches `darwin`, `linux`, or `windows`. |
| `libc <name>` | Target C library matches `glibc`, `musl`, `libSystem`, or `none`. |
| `endian <little\|big>` | Target byte order matches. |
| `word-size <bits>` | Target `Usize`/`Isize` bit width is `32` or `64`. |
| `target <triple>` | Full target triple matches verbatim. |

Multiple `when` clauses on one `prim` body form a conjunction (`when os linux when arch aarch64`). For conditional imports and top-level declarations, use `#[when(...)]` over Step-1 `meta/target` facts (see [Chapter 07](07-modules-and-packages.md#conditional-imports-and-declarations) and [Chapter 14](14-staging-and-macros.md)).

A matching conditional body takes precedence over an unguarded fallback; if no body matches the active target, checking fails with the failing atom and actual target values:

<!-- cinch:run exit=0 -->
```cinch
prim pick: U32 -> U32
  llvm {
    %s = add i32 1, %0
    ret i32 %s
  } when not (os windows)
  llvm {
    %s = add i32 %0, 1
    ret i32 %s
  }

main: Int
main = if pick 1 == 2 then 0 else 1
```

## Containment rules

Non-`unsafe` inline bodies are validated before codegen so inline IR cannot bypass Cinch's safety guarantees:

| Disallowed IR construct | Containment refusal |
| --- | --- |
| Direct I/O calls (`call i32 @puts(...)`) | `containment (no I/O): '@puts' is I/O (a body performs no I/O)` |
| Fault paths (`unreachable`) | `containment (no fault paths): 'unreachable' is a fault path beyond a declared failure mode` |
| Unwinding (`invoke`, `resume`, `landingpad`, `catchswitch`) | `containment (no-unwind): ... may raise or unwind out of the body` |
| Control-flow escape (`br`, `switch`, `indirectbr`) | `containment (no-escape): ... is a jump` |

Body selection decisions record in `build/<entry>.manifest.json`. See [attributes and pragmas](23-attributes-and-pragmas.md), [type layout](24-type-layout.md), [safety assertions](22-safety-assertions-and-llvm.md), and the [foreign code tutorial](../learn/20-foreign-code-and-targets.md).
