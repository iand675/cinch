# Allocators and heap customization

Every compiled Cinch program allocates through a single accounting layer (`Counting`) wrapping the operating system's allocator. This layer tracks cumulative and live bytes, enforces a hard live-heap cap, reports allocation statistics and leaks on exit, and supports reference-count debugging.

[Ownership and reclamation](10-ownership-and-memory.md) defines value usage and when blocks are freed; this chapter covers where storage comes from, how to customize global and scoped allocators, and how to bound and observe memory usage at runtime.

# Current runtime architecture

| Aspect | Behaviour |
| --- | --- |
| Backing allocator | A `Counting` accounting layer wrapping the active global allocator: by default the in-house per-thread small-object slab allocator (`<= 256` bytes) + OS system allocator, or a program-selected `#[global-allocator]` (`"system"`, `"pool"`, `"pool(N)"`, or custom `alloc`/`free`/`realloc` hooks). |
| Accounting | Always active with negligible overhead: tracks cumulative blocks/bytes, live bytes, peak live bytes, and Cinch value blocks separately from internal runtime allocations. |
| Reclamation | Automatic reference counting with in-place reuse (`#[alloc("in-place")]`), inserted during code generation. |
| Default limits | **8 GiB** live heap cap (`CINCH_HEAP_LIMIT`) and **1 GiB** program thread stack reservation (`CINCH_STACK_SIZE`). |
| Custom & scoped allocators | Program-wide `#[global-allocator]` policies and hooks, proven-bound startup pools, region-delimited `Effect.Arena`, and Zig-style explicit `Allocator r` capabilities in `Effect.Allocator`. |

# Environment variables

The five runtime variables below are read by any **compiled Cinch executable** at startup (not by the `cinch` compiler CLI itself):

| Variable | Accepted format | Default | Effect |
| --- | --- | --- | --- |
| `CINCH_HEAP_LIMIT` | `<digits>[K\|M\|G]` (binary multiples) or `0` | `8G` (8 GiB) | Caps live bytes. `0` disables the cap; unparsable values fall back to `8G`. Exceeding the cap prints `cinch: exhausted: heap (...)` and exits **73**. |
| `CINCH_STACK_SIZE` | `<digits>[K\|M\|G]` (binary multiples) | `1G` (1 GiB) | Reserved stack for the program thread. Values below `256K` are clamped up to `256K`; `0` or unparsable values keep `1G`. Overflowing into the guard band exits **73**. |
| `CINCH_ALLOC_STATS` | Exact byte `1` | off | Registers an `atexit` handler that writes a single `cinch-alloc: ...` summary line to stderr. |
| `CINCH_LEAK_CHECK` | Exact byte `1` | off | After `main` returns, writes `cinch-leak: ...` to stderr and exits **74** if any mortal value blocks remain live. |
| `CINCH_RC_DEBUG` | Exact byte `1` | off | Poisons and quarantines freed blocks (never returning them to the system allocator) and validates block headers on every reference-count operation. |

Boolean switches require the exact value `1`; strings such as `true` or `on` have no effect.

Two additional environment variables are read by the **compiler** rather than the generated binary:

- `CINCH_RECLAIM=0` (or the CLI flag `--no-reclaim`): disables emitting `cinch_dup`/`cinch_drop` calls during code generation so every allocation stays live until exit. Useful for reclamation baselines; does not relax compile-time ownership checks.
- `CINCH_RC_TRACE` (any value, debug compiler builds only): dumps the ownership verifier's input and output to stderr before aborting on an internal ownership-verifier bug.

For compile-time allocation assertions (`#[no-alloc]` and `#[alloc("once")]`), see [safety assertions](22-safety-assertions-and-llvm.md).

# Allocation statistics (`CINCH_ALLOC_STATS`)

Consider a program that allocates a 1,000-element list and measures its length:

<!-- cinch:run exit=0 -->
```cinch
module Main where
  import Data.List

  build :: Int -> List Int -> List Int
  build n acc = case n == 0 of
    True -> acc
    False -> build (n - 1) (Cons n acc)

  main :: Unit -> Int
  main u = case length (build 1000 Nil) == 1000 of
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
| `blocks`, `bytes` | Cumulative allocations and bytes across the entire run (including runtime internals). |
| `peak` | High-water mark of live bytes. |
| `header-blocks`, `header-bytes` | Cinch value blocks and their bytes including the 8-byte header (a subset of `blocks`). |
| `immortal` | Dynamically allocated uncounted blocks (such as interned `Sym` cells). Static data-section blocks are never allocated and do not appear here. |
| `freed` | Header blocks released by reclamation. |
| `live` | `header-blocks - freed`. |

The difference `blocks - header-blocks` represents internal runtime allocations (bignum limbs, backing byte buffers, handle tables). Because the handler is installed via `atexit` on the first allocation, it runs on normal exit, heap exhaustion, and panic faults, but **not** on stack exhaustion (which terminates directly via `_exit`).

# Leak checking (`CINCH_LEAK_CHECK`)

`CINCH_LEAK_CHECK=1` reports surviving blocks after `main` returns:

```text
$ CINCH_LEAK_CHECK=1 ./example
cinch-leak: live=0 immortal=0 leaked=0
```

`leaked` is `live - immortal`. When `leaked > 0`, the runtime overrides the process exit code to **74**:

```text
$ CINCH_RECLAIM=0 cinch build Main.cinch -o example-no-reclaim
$ CINCH_LEAK_CHECK=1 ./example-no-reclaim
cinch-leak: live=1916 immortal=0 leaked=1916
$ echo $?
74
```

Comparing `CINCH_ALLOC_STATS=1` with and without reclamation shows the effect on peak memory:

| Build | `peak` | `freed` | `live` |
| --- | --- | --- | --- |
| Default | 24126 | 1916 | 0 |
| `CINCH_RECLAIM=0` | 48795 | 0 | 1916 |

Exit code **74** is strictly a leak-check diagnostic status, distinct from runtime program faults: **70** (`BlackHole`), **71** (generic runtime fault), and **73** (`Exhausted`).

# Reference-count debugging (`CINCH_RC_DEBUG`)

`CINCH_RC_DEBUG=1` turns every `cinch_free` into a poison-and-quarantine operation and checks block header invariants on every retain and release. A valid program produces the same output and exit code, while `peak` grows because quarantined blocks are never reused:

```text
$ CINCH_RC_DEBUG=1 CINCH_ALLOC_STATS=1 ./example
cinch-alloc: blocks=1922 bytes=48862 peak=48790 header-blocks=1916 header-bytes=48648 immortal=0 freed=1916 live=0
```

Traps triggered in this mode indicate a compiler or runtime bug (such as a use-after-free or corrupt header) and immediately take the fault exit path. Always benchmark with `CINCH_RC_DEBUG` and `CINCH_LEAK_CHECK` unset.

# Live heap cap (`CINCH_HEAP_LIMIT`)

`CINCH_HEAP_LIMIT` bounds **live** bytes—memory currently allocated and not yet freed. A long-running program that reclaims temporary values can allocate far more than the cap over its lifetime; a program that retains every allocation stops deterministically at the limit.

The following program allocates a 1 MiB buffer per step and retains all of them in a list, exhausting any finite heap cap and exiting **73**:

<!-- cinch:run exit=73 -->
```cinch
module Main where
  import Data.List

  grow :: Int -> List Bytes -> Int
  grow n acc = grow (n + 1) (Cons (bytes-new 1048576) acc)

  main :: Unit -> Int
  main u = grow 0 Nil
```

Running the compiled binary with an 8 MiB cap shows the exact refusal and optional statistics:

```text
$ CINCH_HEAP_LIMIT=8M CINCH_ALLOC_STATS=1 ./example
cinch: exhausted: heap (8389071 bytes)
cinch-alloc: blocks=30 bytes=8389207 peak=8389135 header-blocks=16 header-bytes=384 immortal=0 freed=2 live=14
$ echo $?
73
```

`8389071` is the live byte total the refused allocation would have produced (one buffer past 8 MiB). System allocation failures and size-overflowing requests take the same `Exhausted` exit path (code **73**) rather than aborting inside the OS allocator.

Setting `CINCH_HEAP_LIMIT=0` disables the cap completely. An unparsable value falls back safely to the 8 GiB default.

# Stack reservation (`CINCH_STACK_SIZE`)

Generated executables run user code on a dedicated program thread with a **1 GiB** reserved stack by default so deep non-tail recursion has headroom. The low end of the stack is protected by a 64 KiB inaccessible guard band; touching it reports `Exhausted` cleanly instead of crashing:

```text
$ CINCH_STACK_SIZE=256K ./deep
cinch: exhausted: stack
$ echo $?
73
```

Values below `256K` are clamped up to `256K` to leave room for the 64 KiB guard band and runtime frames. Unparsable values or `0` preserve the 1 GiB default. Because stack exhaustion terminates via `_exit`, `CINCH_ALLOC_STATS` does not print after it. Memory faults outside the guard band restore the default signal disposition rather than masquerading as stack exhaustion.

# Header reference-count width and the heap cap

Every allocated value block carries an 8-byte runtime header at offset `-8` with a 40-bit signed reference count, an 8-bit block kind, and a 16-bit layout ID (see [runtime headers, constructor tags, and pointer maps](24-type-layout.md#runtime-headers-constructor-tags-and-pointer-maps) for the exact bit layout and negative-count atomic sharing rules).

Because the 40-bit count can represent more references than the heap cap can hold live pointer words, reference counts cannot saturate or overflow in valid programs and require no overflow branch on retain. Changing the count width would change the runtime ABI and heap-cap invariant together; swapping the backing allocator policy does not.

# Region-delimited arenas and budgets (`Effect.Arena`)

The standard library module [Effect.Arena](../library/Effect.Arena.md) provides a region-delimited bump arena with `O(1)` prompt escape and an optional per-scope byte budget:

```cinch
with-arena        :: forall e a. (forall (r :: Region). ArenaToken r e -> a) -> Result e a
with-arena-budget :: forall a. I64 -> (forall (r :: Region). ArenaToken r BudgetError -> a) -> Result BudgetError a
arena-abort       :: forall (r :: Region) e a. ArenaToken r e -> e -> a
```

Inside `with-arena` or `with-arena-budget`, allocations inside the pure callback run in a dedicated bump arena scoped to the fresh region `r`. Calling `arena-abort tok err`—or exceeding `budget-bytes` in `with-arena-budget`—jumps straight back to the prompt in `O(1)`, reclaiming every arena chunk and tracked allocation without leaking (`Err err` or `Err Exhausted`) instead of terminating the process with exit code `73`:

<!-- cinch:run exit=42 -->
```cinch
module Main where
  import Data.Result
  import Effect.Arena

  data Chain where
    End :: Chain
    Link :: Int -> Chain -> Chain

  alloc-many :: Int -> Chain -> Int
  alloc-many n acc =
    if n <= 0 then
      case acc of
        End -> 0
        Link h _ -> h
    else alloc-many (n - 1) (Link n acc)

  deep-abort :: forall (r :: Region). ArenaToken r Int -> Int -> Int
  deep-abort tok depth =
    if depth <= 0 then arena-abort tok 40
    else deep-abort tok (depth - 1) + 1

  main :: Int
  main =
    let ok-small = with-arena-budget 65536 (\tok -> alloc-many 20 End) in
    let hit-cap = with-arena-budget 4096 (\tok -> alloc-many 50000 End) in
    let escaped = with-arena (\tok -> deep-abort tok 50) in
    let a = case ok-small of { Ok v -> v; Err Exhausted -> 0 } in
    let b = case hit-cap of { Ok _ -> 0; Err Exhausted -> 1 } in
    let c = case escaped of { Ok _ -> 0; Err code -> code } in
    a + b + c
```

Four static invariants make `O(1)` escape sound without frame-by-frame unwinding:

1. **Rank-2 region isolation.** The region `r` on `ArenaToken r e` is universally quantified inside the callback argument, so a token cannot escape its arena scope or be forged from outside.
2. **Escape-safe result and error types.** Both the normal return type `a` and the abort error type `e` must be arena-escape-safe (machine scalars, `Bool`, `Unit`, `Int`, `Nat`, or nullary enums) so no pointer into the reclaimed arena can outlive the scope:

<!-- cinch:reject contains="cannot escape" -->
```cinch
module Main where
  import Data.List (List, Nil, Cons)
  import Data.Result
  import Effect.Arena

  bad :: Result Int (List Int)
  bad = with-arena (\tok -> Cons 1 Nil)

  main :: Int
  main = 0
```

3. **No linear (`%1`) captures.** Capturing a `%1` binder inside the callback closure is rejected statically so an `O(1)` jump can never skip consuming a linear resource.
4. **Pure callback row.** The callback arrow is closed pure (`->{}`), forbidding `IO`, `Async`, `Spawn`, or user effects inside the `O(1)` jump extent. For effectful or heap-returning short-circuiting, use [Effect.Throw](../library/Effect.Throw.md).

# Replaceable program allocators (`#[global-allocator]`)

Every program can select its ambient global allocator policy at module level or install custom low-level allocator hooks on declarations. Accounting (`CINCH_ALLOC_STATS`, `CINCH_LEAK_CHECK`, `CINCH_RC_DEBUG`) and `CINCH_HEAP_LIMIT` wrap whichever policy is installed.

## Module-level policies

| Attribute | Behaviour |
| --- | --- |
| `#[global-allocator("default")]` | Default per-thread small-object slab allocator (`<= 256` bytes) with OS system fallback. |
| `#[global-allocator("system")]` | Bypass the small-object slab allocator and route every block directly to the OS system allocator (`malloc`/`free`). |
| `#[global-allocator("pool(N)")]` | Pre-claim a single fixed-capacity `FixedPool` of `N` bytes (supports `B`, `K`, `M`, `G` suffixes, e.g. `"pool(128K)"`) before `main` starts. During `main`, all allocations come from the pool with zero OS `malloc`/`mmap` calls; overflowing the pool exits deterministically with code **73**. |
| `#[global-allocator("pool")]` | Proven-bound startup pool: reads `main`'s verified allocation bound (`#[no-alloc]`, `#[alloc("in-place")]`, `#[alloc("once")]`, `#[alloc("bounded(n)")]`, or `#[profile("jpl")]`) and pre-claims a fixed-capacity startup pool before `main` runs. Rejected at compile time if `main` has no verified allocation bound. |

## Custom allocator hooks

Instead of a preset, a program may attach declaration-level hooks to Cinch functions or `foreign import` declarations:

| Attribute | Required signature | Notes |
| --- | --- | --- |
| `#[global-allocator("alloc")]` | `U64 -> U64 -> U64` (`size -> align -> ptr`) | Required for custom global allocators. |
| `#[global-allocator("free")]` | `U64 -> U64 -> U64 -> Unit` (`ptr -> size -> align -> Unit`) | Required alongside `"alloc"`. |
| `#[global-allocator("realloc")]` | `U64 -> U64 -> U64 -> U64 -> U64` (`ptr -> old-size -> align -> new-size -> ptr`) | Optional. |

Cinch-defined hooks must carry `#[no-alloc]` (or live in a `#[profile("jpl")]` module) to prevent recursive allocator re-entrancy. Mixing custom hooks with a non-default module preset is rejected at compile time.

# Explicit allocator capabilities (`Effect.Allocator`)

`Effect.Allocator` provides Zig-style explicit allocator capabilities via the unforgeable, region-indexed capability type:

```cinch
#[capability]
data Allocator (r :: Region)
```

Because `r :: Region` is Rank-2 universally quantified in every `with-*-allocator` combinator, an `Allocator r` handle can never escape its defining scope. Functions can take `Allocator r` explicitly (`Allocator r -> ...`) or as a lexical capability (`using (alloc :: Allocator r) => ...`).

## Scoped allocator combinators

| Combinator | Behaviour |
| --- | --- |
| `with-global-allocator` | Delegates to the ambient global allocator while tracking per-capability telemetry (`used`, `peak`, `count`). |
| `with-bump-allocator` | Growable bump arena serving shaped blocks with zero per-block RC traffic, $O(1)$ `alloc-reset`, and wholesale teardown. |
| `with-fixed-buffer-allocator cap` | Zig-style non-growing fixed buffer (`cap` bytes) with $O(1)$ `alloc-reset` and $O(1)$ `Err Exhausted` on overflow. |
| `with-pool-allocator cap` | Counted fixed-capacity `FixedPool` (`cap` bytes) that recycles freed blocks individually on RC drop and returns `Err Exhausted` on overflow. |
| `with-budget-allocator budget` | Wraps global allocations with a hard byte budget, returning `Err Exhausted` in $O(1)$ on overflow. |
| `with-custom-allocator alloc-fn free-fn` | Scoped allocator backed by user-supplied Cinch `alloc :: U64 -> U64 -> U64` and `free :: U64 -> U64 -> U64 -> Unit` closures. |

## Operations and graph evacuation

- **Explicit allocation:** `alloc-bytes`, `alloc-raw`, `free-raw`, `in-allocator` (temporarily binds a chosen `Allocator r` as the ambient allocator for a thunk).
- **Telemetry & reset:** `alloc-used-bytes`, `alloc-peak-bytes`, `alloc-count`, `alloc-reset`.
- **Cross-allocator evacuation:** `evacuate dst val` and `evacuate-global val` deep-copy any heap value graph into `dst` (or the global heap) while preserving DAG sharing and skipping static constants. Normal returns from `with-bump-allocator`, `with-fixed-buffer-allocator`, `with-pool-allocator`, and `with-custom-allocator` automatically evacuate surviving heap values into the enclosing allocator before teardown.

# Proven allocation bounds

| Assertion | Status |
| --- | --- |
| `#[no-alloc]` | **Implemented.** Rejects any allocation site inside the definition. |
| `#[alloc("once")]` | **Implemented.** Bounds the definition to at most one allocation site per call. |
| `#[alloc("bounded(n)")]` | **Implemented.** Verifies that every execution path performs at most `n` allocations. |
| `#[alloc("in-place")]` | **Implemented.** Functional-in-place reuse verification: requires every constructor allocation to be matched by a destructured input cell of compatible size and every consuming copy-on-write container update (`array-set`, `array-update-at`, `arraylist-set`, `vector-set`, etc.) to receive a uniquely owned (non-aliased) container, forbidding fresh allocations and unverified callees. |
| Proven-bound startup pool | **Implemented.** `#[global-allocator("pool")]` pre-claims a fixed-capacity pool sized from `main`'s verified allocation bound. |
