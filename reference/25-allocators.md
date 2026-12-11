# Allocators and heap customization

Every compiled Cinch executable allocates memory through a single accounting wrapper (`Counting`) around the active global allocator. This layer tracks cumulative and live bytes, enforces a hard live-heap cap, reports leaks on exit, and supports reference-count debugging.

[Ownership and reclamation](10-ownership-and-memory.md) explains how values are moved, borrowed, and freed; this chapter explains where heap storage comes from, how to replace global or scoped allocators, and how to observe and bound memory use at runtime.

# Current runtime architecture

By default, Cinch pairs a per-thread slab allocator for small blocks with the operating system's allocator, and wraps both in lightweight runtime accounting.

| Aspect | Behaviour |
| --- | --- |
| Backing allocator | The `Counting` wrapper delegates to the active global allocator: by default, a per-thread small-object slab allocator (`<= 256` bytes) backed by the OS allocator, or a program-selected `#![global-allocator]` policy or custom hook set. |
| Accounting | Always active with minimal overhead: tracks cumulative blocks and bytes, live bytes, peak live bytes, and Cinch value blocks separately from runtime-internal allocations. |
| Reclamation | Automatic reference counting with in-place reuse (`#[alloc("in-place")]`), inserted by the compiler during code generation. |
| Default limits | **8 GiB** live heap cap (`CINCH_HEAP_LIMIT`) and **1 GiB** program thread stack reservation (`CINCH_STACK_SIZE`). |
| Custom and scoped allocators | Program-wide `#![global-allocator]` policies, declaration-level allocator hooks, proven-bound startup pools, region-delimited `effect/arena` scopes, and explicit `Allocator r` capabilities in `effect/allocator`. |

# Environment variables

Any **compiled Cinch executable** reads the five runtime variables below at startup (the `cinch` compiler CLI itself ignores them):

| Variable | Accepted format | Default | Effect |
| --- | --- | --- | --- |
| `CINCH_HEAP_LIMIT` | `<digits>[K\|M\|G]` (binary multiples) or `0` | `8G` (8 GiB) | Caps live bytes. `0` disables the cap; unparsable values fall back to `8G`. Exceeding the cap prints `cinch: exhausted: heap (...)` and exits **73**. |
| `CINCH_STACK_SIZE` | `<digits>[K\|M\|G]` (binary multiples) | `1G` (1 GiB) | Reserves stack for the program thread. Values below `256K` clamp up to `256K`; `0` or unparsable values keep `1G`. Overflowing into the guard band exits **73**. |
| `CINCH_ALLOC_STATS` | Exact byte `1` | off | Registers an `atexit` handler that writes one `cinch-alloc: ...` summary line to stderr. |
| `CINCH_LEAK_CHECK` | Exact byte `1` | off | After `main` returns, writes `cinch-leak: ...` to stderr and exits **74** if any mortal value blocks remain live. |
| `CINCH_RC_DEBUG` | Exact byte `1` | off | Poisons and quarantines freed blocks instead of returning them to the allocator, and checks block headers on every retain and release. |

Boolean switches require the exact value `1`; strings such as `true` or `on` have no effect.

The **compiler** reads two additional variables when building an executable:

- `CINCH_RECLAIM=0` (or the CLI flag `--no-reclaim`) skips emitting `cinch_dup` and `cinch_drop` calls during code generation so every allocation stays live until exit. Use it to measure reclamation savings; compile-time ownership checks still run.
- `CINCH_RC_TRACE` (any value, debug compiler builds only) dumps the ownership verifier's input and output to stderr before aborting on an internal verifier bug.

For compile-time allocation assertions (`#[no-alloc]` and `#[alloc("once")]`), see [safety assertions](22-safety-assertions-and-llvm.md).

# Allocation statistics (`CINCH_ALLOC_STATS`)

To measure how much memory a program allocates and frees, run the compiled binary with `CINCH_ALLOC_STATS=1`. Consider a program that builds a 1,000-element list and checks its length:

<!-- cinch:run exit=0 -->
```cinch
import data/list

build: Int -> List Int -> List Int
build n acc = case n == 0 of
  True -> acc
  False -> build (n - 1) (Cons n acc)

main: Int
main = case length (build 1000 Nil) == 1000 of
  True -> 0
  False -> 1
```

Running the compiled binary with `CINCH_ALLOC_STATS=1` prints one summary line to stderr at exit:

```text
$ CINCH_ALLOC_STATS=1 ./example
cinch-alloc: blocks=1922 bytes=48862 peak=24126 header-blocks=1916 header-bytes=48648 immortal=0 freed=1916 live=0
```

| Field | Meaning |
| --- | --- |
| `blocks`, `bytes` | Cumulative allocations and bytes across the run, including runtime internals. |
| `peak` | High-water mark of live bytes. |
| `header-blocks`, `header-bytes` | Cinch value blocks and their byte size including the 8-byte header (a subset of `blocks`). |
| `immortal` | Dynamically allocated uncounted blocks (such as interned `Symbol` cells). Static data-section blocks are never allocated and do not appear here. |
| `freed` | Header blocks released by reclamation. |
| `live` | `header-blocks - freed`. |

The difference `blocks - header-blocks` counts internal runtime allocations such as bignum limbs, backing byte buffers, and handle tables. Because the runtime installs this handler via `atexit` on the first allocation, it runs on normal exit, heap exhaustion, and panic faults, though not on stack exhaustion (which exits directly via `_exit`).

# Leak checking (`CINCH_LEAK_CHECK`)

Setting `CINCH_LEAK_CHECK=1` verifies after `main` returns that every mortal value block was reclaimed:

```text
$ CINCH_LEAK_CHECK=1 ./example
cinch-leak: live=0 immortal=0 leaked=0
```

`leaked` equals `live - immortal`. When `leaked > 0`, the runtime overrides the exit code to **74**:

```text
$ CINCH_RECLAIM=0 cinch build main.cinch -o example-no-reclaim
$ CINCH_LEAK_CHECK=1 ./example-no-reclaim
cinch-leak: live=1916 immortal=0 leaked=1916
$ echo $?
74
```

Comparing `CINCH_ALLOC_STATS=1` with and without reclamation shows the drop in peak live memory:

| Build | `peak` | `freed` | `live` |
| --- | --- | --- | --- |
| Default | 24126 | 1916 | 0 |
| `CINCH_RECLAIM=0` | 48795 | 0 | 1916 |

Exit code **74** is strictly a leak-check status, distinct from runtime faults: **70** (`BlackHole`), **71** (generic runtime fault), and **73** (`Exhausted`).

# Reference-count debugging (`CINCH_RC_DEBUG`)

When diagnosing a suspected runtime or codegen corruption bug, `CINCH_RC_DEBUG=1` turns every `cinch_free` into a poison-and-quarantine step and validates block headers on every retain and release. A valid program produces the same output and exit code, while `peak` grows because quarantined blocks are never reused:

```text
$ CINCH_RC_DEBUG=1 CINCH_ALLOC_STATS=1 ./example
cinch-alloc: blocks=1922 bytes=48862 peak=48790 header-blocks=1916 header-bytes=48648 immortal=0 freed=1916 live=0
```

A trap in this mode indicates a compiler or runtime bug (such as a use-after-free or corrupt header) and exits via the fault path. Always unset `CINCH_RC_DEBUG` and `CINCH_LEAK_CHECK` before benchmarking.

# Live heap cap (`CINCH_HEAP_LIMIT`)

`CINCH_HEAP_LIMIT` caps **live** bytes, the memory currently allocated and not yet freed. A long-running program that reclaims temporary values can allocate far more than the cap over its lifetime, whereas a program that retains every allocation stops deterministically at the limit.

The program below allocates a 1 MiB buffer per step and keeps every buffer in a list, exhausting any finite heap cap and exiting **73**:

<!-- cinch:run exit=73 -->
```cinch
import data/list

grow: Int -> List Bytes -> Int
grow n acc = grow (n + 1) (Cons (bytes-new 1048576) acc)

main: Int
main = grow 0 Nil
```

Running the compiled binary under an 8 MiB cap reports the refused allocation and optional statistics:

```text
$ CINCH_HEAP_LIMIT=8M CINCH_ALLOC_STATS=1 ./example
cinch: exhausted: heap (8389071 bytes)
cinch-alloc: blocks=30 bytes=8389207 peak=8389135 header-blocks=16 header-bytes=384 immortal=0 freed=2 live=14
$ echo $?
73
```

`8389071` is the live byte total the refused allocation would have reached. System allocation failures and size-overflowing requests take the same `Exhausted` exit path (code **73**) instead of aborting inside the OS allocator.

Setting `CINCH_HEAP_LIMIT=0` removes the cap. Unparsable values fall back to the 8 GiB default.

# Stack reservation (`CINCH_STACK_SIZE`)

Compiled executables run user code on a dedicated program thread with a **1 GiB** reserved stack by default so deep non-tail recursion has headroom. A 64 KiB inaccessible guard band protects the low end of the stack; touching it reports `Exhausted` cleanly instead of crashing:

```text
$ CINCH_STACK_SIZE=256K ./deep
cinch: exhausted: stack
$ echo $?
73
```

Values below `256K` clamp up to `256K` to preserve room for the guard band and runtime frames. Unparsable values or `0` keep the 1 GiB default. Because stack exhaustion exits directly via `_exit`, `CINCH_ALLOC_STATS` produces no output when it triggers. Memory faults outside the guard band restore default signal handling rather than reporting stack exhaustion.

# Header reference-count width and the heap cap

Every allocated value block carries an 8-byte runtime header at offset `-8` containing a 35-bit signed reference count, a 5-bit block kind, and a 24-bit self-describing layout, with no global layout table and no layout ID (see [runtime headers, constructor tags, and pointer maps](24-type-layout.md#runtime-headers-constructor-tags-and-pointer-maps) for the bit layout and negative-count atomic sharing rules).

Because the 35-bit count can represent more references than the heap cap can hold live pointer words, reference counts cannot overflow in valid programs and require no overflow branch on retain. Changing the count width alters the runtime ABI and heap-cap invariant together; changing the backing allocator does not.

# Region-delimited arenas and budgets (`effect/arena`)

Batch computations such as request parsers or AST passes often create many short-lived nodes that you want to reclaim all at once, or bound by a strict byte budget so an oversized input fails cleanly instead of terminating the process. The standard library module [`effect/arena`](../library/effect/arena.md) provides a region-delimited bump arena with `O(1)` prompt escape and an optional byte cap:

```cinch
with-arena: (forall (r: Region). ArenaToken r e -> [] a) -> Result e a
with-arena-budget: I64 -> (forall (r: Region). ArenaToken r BudgetError -> [] a) -> Result BudgetError a
arena-abort: forall (r: Region) e a. ArenaToken r e -> e -> a
```

Allocations inside the pure callback run in a dedicated bump arena scoped to the fresh region `r`. Calling `arena-abort tok err` or exceeding the byte budget in `with-arena-budget` jumps back to the prompt in `O(1)`, reclaiming every arena chunk and returning `Err err` or `Err Exhausted` instead of exiting the process with code `73`:

<!-- cinch:run exit=42 -->
```cinch
import data/result
import effect/arena

data Chain
  | End
  | Link Int Chain

alloc-many: Int -> Chain -> Int
alloc-many n acc =
  if n <= 0 then
    case acc of
      End -> 0
      Link h _ -> h
  else alloc-many (n - 1) (Link n acc)

deep-abort: forall (r: Region). ArenaToken r Int -> Int -> Int
deep-abort tok depth =
  if depth <= 0 then arena-abort tok 40
  else deep-abort tok (depth - 1) + 1

main: Int
main =
  let
    ok-small = with-arena-budget 65536 (\tok -> alloc-many 20 End)
    hit-cap  = with-arena-budget 4096 (\tok -> alloc-many 50000 End)
    escaped  = with-arena (\tok -> deep-abort tok 50)
    a = case ok-small of
      Ok v -> v
      Err Exhausted -> 0
    b = case hit-cap of
      Ok _ -> 0
      Err Exhausted -> 1
    c = case escaped of
      Ok _ -> 0
      Err code -> code
  in a + b + c
```

Four static checks keep `O(1)` escape sound without stack unwinding:

1. **Rank-2 region isolation.** The region `r` on `ArenaToken r e` is universally quantified inside the callback argument, so the token can never escape its scope or be forged outside.
2. **Escape-safe return and error types.** Both the normal return type `a` and the abort error type `e` must be arena-escape-safe (scalars such as `Bool`, `Int`, `Nat`, `Unit`, or nullary enums) so no pointer into the reclaimed arena can outlive the scope:

<!-- cinch:reject contains="cannot escape" -->
```cinch
import data/list (List, Nil, Cons)
import data/result
import effect/arena

bad: Result Int (List Int)
bad = with-arena (\tok -> Cons 1 Nil)

main: Int
main = 0
```

3. **No linear (`%1`) captures.** The compiler rejects any callback closure that captures a `%1` binding so an `O(1)` jump can never skip consuming a linear resource.
4. **Pure callback row.** The callback uses the empty effect row `[]`, forbidding `[IO r]`, `[Throw e]`, `Async`, or user effects inside the `O(1)` jump extent. For effectful or heap-returning short-circuiting, use [`effect/throw`](../library/effect/throw.md).

# Replaceable program allocators (`#[global-allocator]`)

Embedded targets, latency-sensitive services, and deterministic test binaries often need to swap out the default slab allocator without rewriting application code. Every program can select a module-level global allocator policy with `#![global-allocator(...)]` at the top of its entry file, or register custom low-level hooks on declarations. Runtime accounting and `CINCH_HEAP_LIMIT` wrap whichever policy you install.

## Module-level policies

Inner attributes (`#![...]`) sit at the top of the root module before imports and declarations:

| Attribute | Behaviour |
| --- | --- |
| `#![global-allocator("default")]` | Default per-thread small-object slab allocator (`<= 256` bytes) with OS fallback. |
| `#![global-allocator("system")]` | Bypasses the small-object slab allocator and routes every block directly to OS `malloc`/`free`. |
| `#![global-allocator("pool(N)")]` | Pre-claims one fixed-capacity `FixedPool` of `N` bytes (accepts `B`, `K`, `M`, `G` suffixes, such as `"pool(128K)"`) before `main` starts. During `main`, allocations use the pool with zero OS `malloc`/`mmap` calls; overflowing exits deterministically with code **73**. |
| `#![global-allocator("pool")]` | Proven-bound startup pool: reads `main`'s verified allocation bound (`#[no-alloc]`, `#[alloc(...)]`, or `#![profile("jpl")]`) and pre-claims a fixed-capacity pool before `main` runs. Rejected at compile time if `main` lacks a verified bound. |

## Custom allocator hooks

When a preset is not enough, attach outer `#[global-allocator(...)]` attributes to Cinch functions or `foreign import` declarations:

| Attribute | Required signature | Notes |
| --- | --- | --- |
| `#[global-allocator("alloc")]` | `U64 -> U64 -> U64` (`size -> align -> ptr`) | Required for custom global allocators. |
| `#[global-allocator("free")]` | `U64 -> U64 -> U64 -> Unit` (`ptr -> size -> align -> Unit`) | Required alongside `"alloc"`. |
| `#[global-allocator("realloc")]` | `U64 -> U64 -> U64 -> U64 -> U64` (`ptr -> old-size -> align -> new-size -> ptr`) | Optional. |

Cinch-defined hooks must carry `#[no-alloc]` (or live in a `#![profile("jpl")]` module) to prevent recursive allocator re-entrancy. Mixing custom hooks with a non-default module preset fails compilation.

# Explicit allocator capabilities (`effect/allocator`)

Sometimes different subsystems in the same program need different allocation strategies, such as a scratch bump buffer for parsing alongside a fixed pool for network frames. The `effect/allocator` module provides Zig-style explicit allocator capabilities through a region-indexed token:

```cinch
#[capability]
data Allocator (r: Region)
```

Because `r: Region` is Rank-2 universally quantified in every `with-*-allocator` combinator, an `Allocator r` handle cannot escape its scope. Functions accept `Allocator r` explicitly (`Allocator r -> ...`) or as a constraint (`Allocator r => ...`, or named `(alloc: Allocator r) => ...`).

## Scoped allocator combinators

| Combinator | Behaviour |
| --- | --- |
| `with-global-allocator` | Delegates to the ambient global allocator while recording per-capability telemetry (`used`, `peak`, `count`). |
| `with-bump-allocator` | Growable bump arena serving shaped blocks with zero per-block RC traffic, $O(1)$ `alloc-reset`, and wholesale teardown. |
| `with-fixed-buffer-allocator cap` | Non-growing fixed buffer (`cap` bytes) with $O(1)$ `alloc-reset` and `Err Exhausted` on overflow. |
| `with-pool-allocator cap` | Counted fixed-capacity `FixedPool` (`cap` bytes) that recycles freed blocks on RC drop and returns `Err Exhausted` on overflow. |
| `with-budget-allocator budget` | Wraps global allocations with a hard byte budget, returning `Err Exhausted` in $O(1)$ on overflow. |
| `with-custom-allocator alloc-fn free-fn` | Scoped allocator backed by user-supplied `alloc: U64 -> U64 -> U64` and `free: U64 -> U64 -> U64 -> Unit` closures. |

## Operations and graph evacuation

- **Explicit allocation:** `alloc-bytes`, `alloc-raw`, `free-raw`, and `in-allocator` (temporarily binds a chosen `Allocator r` as the ambient allocator for a thunk).
- **Telemetry and reset:** `alloc-used-bytes`, `alloc-peak-bytes`, `alloc-count`, and `alloc-reset`.
- **Cross-allocator evacuation:** `evacuate dst val` and `evacuate-global val` deep-copy a heap value graph into `dst` (or the global heap) while preserving DAG sharing and skipping static constants. Normal returns from scoped bump, fixed-buffer, pool, and custom allocators evacuate surviving heap values into the enclosing allocator automatically before teardown.

# Proven allocation bounds

When you put an allocation budget on a hot path or a real-time loop, you need to know how many allocations the compiler proved for each function and its callees. The compiler enforces allocation attributes during checking and records every function's analyzed allocation count and bound in the `meta/fn-allocs` relational table. Editors display those converged bounds inline as `[alloc: N]` inlay hints, and project `meta lint` or `meta rule` policies can query `meta/fn-allocs` directly to enforce module-wide budgets.

| Assertion | Status |
| --- | --- |
| `#[no-alloc]` | **Implemented.** Rejects any allocation site inside the definition. |
| `#[alloc("once")]` | **Implemented.** Bounds the definition to at most one allocation site per call. |
| `#[alloc("bounded(n)")]` | **Implemented.** Verifies that every execution path performs at most `n` allocations. |
| `#[alloc("in-place")]` | **Implemented.** Functional-in-place reuse check: requires every constructor allocation to match a destructured input cell of compatible size, and every consuming copy-on-write container update (such as `array-set` or `vector-set`) to receive a uniquely owned container, forbidding fresh allocations and unverified callees. |
| Proven-bound startup pool | **Implemented.** `#![global-allocator("pool")]` pre-claims a fixed-capacity pool sized from `main`'s verified allocation bound. |
