# Ownership, regions, and memory reclamation

Memory leaks, double-frees, use-after-free bugs, and data races share a common root cause: unclear ownership over when a value is copied, borrowed, moved, or destroyed. Cinch prevents all four bugs statically without a tracing garbage collector by splitting memory safety into two layers:

1. **Static usage and region checking (type checking).** Before code runs, the compiler verifies that every binding obeys its multiplicity (erased, linear, affine, or unrestricted), that borrows stay within their region, that exclusive borrows never alias, and that writes invalidate stale facts.
2. **Automatic reference-counted reclamation (code generation).** After type checking and optimization, the compiler inserts retain and release operations (Perceus-style reuse) to free heap storage deterministically when its last reference drops.

Keeping these layers separate ensures reference counting never weakens static linearity: a `%1` value cannot be duplicated just because its heap block carries a reference count, and a program that passes ownership checking remains valid even when built with `--no-reclaim` for benchmarking.

# Multiplicities

Parameter multiplicities sit between the argument type and the arrow (`name: T %1 -> U`):

| Annotation | Name | Rule |
| --- | --- | --- |
| `%0` | Erased | Never used computationally; occupies no runtime storage. |
| `%1` | Linear | Used exactly once along every control-flow path. |
| `%aff` | Affine | Used at most once along every path; may be dropped. |
| `%many` | Unrestricted | Used zero, one, or many times (default for ordinary parameters). |

Unannotated parameters default to `%many`, except deferred computations (`[E] a`) and `Thunk` parameters, which default to `%aff` because forcing consumes them.

<!-- cinch:run exit=0 -->
```cinch
erased-use: Nat %0 -> Nat
erased-use _ = 7

once: Nat %1 -> Nat
once x = x + 1

at-most-once: Bool -> Nat %aff -> Nat
at-most-once b x = if b then x else 0

freely: Nat %many -> Nat
freely x = x + x

main: Int
main =
  if erased-use 1 == 7 && once 2 == 3 && at-most-once False 4 == 0 && freely 5 == 10
  then 0 else 1
```

Violating any multiplicity, directly or through `let` aliases, fails checking immediately:

- **Duplicating a `%1` parameter directly:**

<!-- cinch:reject contains="is used 2 time(s)" -->
```cinch
dup: Nat %1 -> Nat
dup x = x + x

main: Int
main = 0
```

- **Duplicating a `%1` parameter through `let` aliases:**

<!-- cinch:reject contains="is used 2 time(s)" -->
```cinch
duplicate: Nat %1 -> Nat
duplicate value =
  let temporary = value
      alias = temporary
  in alias + alias

main: Int
main = 0
```

- **Dropping a `%1` parameter unused:**

<!-- cinch:reject contains="is never used" -->
```cinch
discard: Nat %1 -> Nat
discard _ = 0

main: Int
main = 0
```

- **Using a `%0` erased parameter in runtime code:**

<!-- cinch:reject contains="is erased and must never be used" -->
```cinch
erase: Nat %0 -> Nat
erase x = x

main: Int
main = 0
```

- **Using an `%aff` parameter twice:**

<!-- cinch:reject contains="is used 2 time(s)" -->
```cinch
twice: Nat %aff -> Nat
twice x = x + x

main: Int
main = 0
```

# Path-sensitive usage and place projections

Usage is tracked **per control-flow path**, never summed across mutually exclusive branches. Consuming a `%1` value once in each `if` branch or once per `case` arm satisfies linearity:

<!-- cinch:run exit=0 -->
```cinch
pick-if: Bool -> Nat %1 -> Nat
pick-if b x = if b then x else x

pick-case: Bool -> Nat %1 -> Nat
pick-case b x = case b of
  True -> x
  False -> x

main: Int
main = if pick-if True 3 == 3 && pick-case False 4 == 4 then 0 else 1
```

Consuming a `%1` value on one branch while dropping it on another leaves an unconsumed path and is rejected:

<!-- cinch:reject contains="unused on some path" -->
```cinch
drop-one: Bool -> Nat %1 -> Nat
drop-one b x = if b then x else 0

main: Int
main = 0
```

Usage is also tracked **per field place**, not merely per variable. Reading disjoint fields of a `%1` record consumes the record once, enabling linear functional updates:

<!-- cinch:run exit=0 -->
```cinch
data Counter = { base: Nat, delta: Nat }

increment: Counter %1 -> Counter
increment c = Counter { base = c.base, delta = c.delta + 1 }

main: Int
main =
  let r = increment (Counter { base = 1, delta = 2 })
  in if r.base == 1 && r.delta == 3 then 0 else 1
```

Reading the same field place twice violates `%1`:

<!-- cinch:reject contains="is used 2 time(s)" -->
```cinch
data Counter = { base: Nat, delta: Nat }

twice: Counter %1 -> Nat
twice c = c.base + c.base

main: Int
main = 0
```

# Captures: lambdas, thunks, tasks, and resumptions

Every construct that defers or moves execution respects the multiplicities of captured bindings.

## Lambdas and deferred computations

An ordinary closure may be called zero or many times, so it cannot capture a `%1` value from an enclosing scope, nor may a `%1`-annotated lambda drop its parameter:

<!-- cinch:reject contains="used under a lambda or thunk body" -->
```cinch
data Token | Token Int

main: Int
main = ((\token -> (\_ -> case token of { Token value -> value }) ()): Token %1 -> Int) (Token 42)
```

<!-- cinch:reject contains="is never used" -->
```cinch
data Token | Token Int

main: Int
main = ((\_ -> 0): Token %1 -> Int) (Token 42)
```

A lambda whose own parameter is `%1` may consume it once inside its body:

<!-- cinch:run exit=0 -->
```cinch
data Token | Token Int

main: Int
main =
  let a = ((\token -> case token of { Token value -> value }): Token %1 -> Int) (Token 40)
      b = ((\(Token value) -> value): Token %1 -> Int) (Token 1)
  in if a + b == 41 then 0 else 1
```

A deferred computation `[] T` (or `Thunk [] T`) annotated `%1` must be forced exactly once on every path, whereas an unannotated deferred computation defaults to `%aff`:

<!-- cinch:reject contains="is used 2 time(s)" -->
```cinch
force-twice: [] Nat %1 -> Nat
force-twice t = t + t

main: Int
main = 0
```

<!-- cinch:run exit=0 -->
```cinch
force-branch: Bool -> [] Nat %1 -> Nat
force-branch b t = if b then t else t

main: Int
main = if force-branch True 5 == 5 then 0 else 1
```

## Task boundaries

Spawning a structured task transfers a `%1` value once into the child task:

<!-- cinch:run exit=0 -->
```cinch
consume: Bytes %1 -> [IO r] Nat
consume b = bytes-len b

work: Bytes %1 -> [Async r, IO r, Cancel r] Result LoadError Nat
work x = withScope (\s -> do
  h <- spawn s (Ok (consume x))
  joinAllOrCancel s h)

main: [Async r, IO r, Cancel r] Int
main = case work (bytes-new 3) of
  Ok n -> if n == 3 then 0 else 1
  Err _ -> 2
```

Every capture crossing a task boundary must be a `Copy` value, a shared `Ref`, or a `%1` value moved into one task. Capturing a linear value in two tasks, sending an exclusive `Mut` borrow across tasks, or sharing a mutable buffer without shareable evidence fails checking:

<!-- cinch:reject contains="used 2 time(s)" -->
```cinch
consume: Bytes %1 -> [IO r] Nat
consume b = bytes-len b

work: Bytes %1 -> [Async r, IO r, Cancel r] Result LoadError (Nat, Nat)
work x = withScope (\s -> do
  h <- spawn s (Ok (consume x))
  h2 <- spawn s (Ok (consume x))
  joinAllOrCancel s h h2)
```

<!-- cinch:reject contains="exclusive `Mut` borrow cannot cross a task boundary" -->
```cinch
read-mut: Mut g Nat -> Nat
read-mut m = copyOut m

bad: Mut g Nat -> [Async r, Cancel r] Result LoadError Nat
bad m = withScope (\s -> do
  h <- spawn s (Ok (read-mut m))
  joinAllOrCancel s h)
```

<!-- cinch:reject contains="without shareable evidence" -->
```cinch
bad: Bytes -> [Async r, Cancel r] Result LoadError Nat
bad b = withScope (\s -> do
  h <- spawn s (Ok (bytes-len b))
  joinAllOrCancel s h)
```

## Effect resumptions

A handler continuation `k` is one-shot by construction: `%aff` by default, and promoted to `%1` whenever the handled computation captures a `%1` value. Resuming once consumes a linear capture cleanly; resuming twice fails checking in both cases:

<!-- cinch:run exit=0 -->
```cinch
effect Poke
  poke: [Poke] Int

consume: Int %1 -> Int
consume x = x

run: Int %1 -> Int
run lin = handle poke + consume lin with Poke
  poke resume k -> k 1

main: Int
main = if run 5 == 6 then 0 else 1
```

<!-- cinch:reject contains="must be used exactly once" -->
```cinch
effect Poke
  poke: [Poke] Int

consume: Int %1 -> Int
consume x = x

run: Int %1 -> Int
run lin = handle poke + consume lin with Poke
  poke resume k -> k 1 + k 2

main: Int
main = 0
```

<!-- cinch:reject contains="must be used at most once" -->
```cinch
effect Poke
  poke: [Poke] Int

main: Int
main = handle poke with Poke
  poke resume k -> k 1 + k 2
```

Similarly, a `%1` binding cannot stay live across an aborting effect (such as `effect/throw/throw`) or enter a region-delimited arena callback (`effect/arena/with-arena`), because unwinding or a prompt jump skips consuming the linear value.

In contrast, `Observe` wrappers in compile-time aspect instrumentation ([Chapter 14](14-staging-and-macros.md)) receive a read-only `BorrowedArgs` view of `%1` arguments, inspecting them without consuming ownership.

# `Copy` and `copyOut`

`Copy` is a compiler-known structural property satisfied by machine scalars and immutable aggregates whose fields are all `Copy`. User code cannot declare or override `Copy`:

<!-- cinch:reject contains="compiler-known class" -->
```cinch
signature Copy a
  copy: a -> a

main: Int
main = 0
```

`copyOut` produces an owned copy from a borrow or copyable place. In generic code, copying a type parameter `a` requires a `Copy a =>` constraint:

<!-- cinch:reject contains="no Copy evidence" -->
```cinch
cache-id: a -> a
cache-id x = let ~y = x in y

main: Int
main = 0
```

With `Copy a` in scope, a function can walk a borrowed structure and copy out matching elements:

<!-- cinch:run exit=0 -->
```cinch
data Chain a | Empty | Item a (Chain a)

filter-chain: Copy a => (a -> Bool) -> Ref region (Chain a) -> Chain a
filter-chain pred xs = case xs of
  Empty -> Empty
  Item x rest ->
    let keep = pred (copyOut x)
    in if keep then Item (copyOut x) (filter-chain pred rest)
       else filter-chain pred rest

main: Int
main = case filter-chain (\x -> x == 2) (borrow (Item 1 (Item 2 (Item 2 Empty)))) of
  Item a (Item b Empty) -> if a == 2 && b == 2 then 0 else 1
  Empty -> 2
  Item _ Empty -> 3
  Item _ (Item _ (Item _ _)) -> 4
```

`copyOut` never bypasses linearity: applying `copyOut` to a `%1` binder fails checking because duplicating a linear value violates `%1`:

<!-- cinch:reject contains="cannot be duplicated" -->
```cinch
steal: Nat %1 -> Nat
steal x = copyOut x

main: Int
main = 0
```

# Shared and exclusive borrows

Borrows carry a static region parameter `r`:

- **`Ref r a`**: shared, read-only borrow of `a` in region `r`, introduced by `borrow`.
- **`Mut r a`**: exclusive, mutable borrow in region `r`, introduced by `mutBorrow` and updated via `refSet`.

`copyOut` reads a `Copy` value out of either borrow form, and matching a borrowed aggregate binds borrows of its fields in the same region:

<!-- cinch:run exit=0 -->
```cinch
peek: Ref region Nat -> Nat
peek b = copyOut b + 1

main: Int
main = if peek (borrow 41) == 42 then 0 else 1
```

<!-- cinch:run exit=0 -->
```cinch
data Chain a | Empty | Item a (Chain a)

first-or: Ref region a -> Ref region (Chain a) -> Ref region a
first-or d xs = case xs of
  Empty -> d
  Item x _ -> x

main: Int
main = if copyOut (first-or (borrow 0) (borrow (Item 5 Empty))) == 5 then 0 else 1
```

## Region confinement, uniqueness, and evidence invalidation

Three static rules protect every borrow:

1. **No region escape.** A borrow cannot return from the scope that owns its region or escape inside a closure or thunk that outlives it:

<!-- cinch:reject contains="region escape" -->
```cinch
ignore-val: a -> Int
ignore-val _ = 1

main: Int
main = ignore-val (let ~y = 2 in demand y)
```

<!-- cinch:reject contains="may outlive region" -->
```cinch
ignore-val: a -> Int
ignore-val _ = 1

main: Int
main = ignore-val (let ~y = 2 in delay (\_ -> copyOut (demand y)))
```

2. **Exclusive uniqueness.** At most one `Mut` borrow may be live for a given region at once, and no `Ref` in the same region may coexist with it (`Mut region Nat -> Ref region Nat -> Nat` fails with the same aliasing error):

<!-- cinch:reject contains="exclusive borrows are unique" -->
```cinch
use-two: Mut region Nat -> Mut region Nat -> Nat
use-two a _ = copyOut a

main: Int
main = 0
```

3. **Write-driven evidence invalidation.** Writing through a `Mut` borrow with `refSet` invalidates any proof or refinement facts derived about that cell before the write. Reusing pre-write evidence is rejected as stale:

<!-- cinch:reject contains="stale evidence" -->
```cinch
update-cell: Mut region Nat -> Option (Fin 5)
update-cell m =
  case decide (copyOut m < 5) of
    Yes bound ->
      let _ = refSet m 9
      in Some (Fin (copyOut m) bound)
    No _ -> None

main: Int
main = 0
```

Re-checking the predicate after the write establishes fresh evidence over the updated value:

<!-- cinch:run exit=0 -->
```cinch
update-cell: Mut region Nat -> Int
update-cell m =
  case decide (copyOut m < 5) of
    Yes _ ->
      let _ = refSet m 9
      in case decide (copyOut m < 5) of
        Yes _ -> 1
        No _ -> 0
    No _ -> 0

main: Int
main = update-cell (mutBorrow 3)
```

# Automatic reference-counted reclamation

After type checking and optimization, code generation inserts Perceus-style reference-counting operations automatically:

- **Minimal retains and in-place reuse.** An owned binding with `n` owned uses along a path gets `n - 1` retains; a dead binding releases at the start of its path. Pattern matching borrows fields without retaining them unless a field leaves as owned. Native optic updates (`over .field` with `s %1 -> ... -> t`) reuse unique record allocations in place.
- **Fast local paths and safe cross-task sharing.** Thread-local heap blocks use non-atomic count updates; blocks published across tasks switch to atomic counting so the last task drops them safely; static immortal blocks skip counting entirely.
- **Immediate unboxed integers.** Small `Nat` (`0 ..= 2^63 - 1`) and `Int` (`-2^62 ..= 2^62 - 1`) values fit in tagged machine words with zero heap allocation.
- **Constant-stack teardown.** Heap blocks carry pointer maps so cascading releases run iteratively in `O(1)` stack space even on million-element lists.

## Comparing against un-reclaimed builds

Passing `--no-reclaim` (or `CINCH_RECLAIM=0`) skips retain/release insertion during code generation without changing static ownership checks:

```text
$ cinch build main.cinch -o example
$ CINCH_LEAK_CHECK=1 ./example
cinch-leak: live=0 immortal=0 leaked=0
$ CINCH_RECLAIM=0 cinch build main.cinch -o example-no-reclaim
$ CINCH_LEAK_CHECK=1 ./example-no-reclaim
cinch-leak: live=1916 immortal=0 leaked=1916
$ echo $?
74
```

## Runtime diagnostics and limits

Compiled binaries honor environment variables for allocation accounting (`CINCH_ALLOC_STATS`), leak detection (`CINCH_LEAK_CHECK`, exiting 74 if mortal blocks remain), and heap or stack caps (`CINCH_HEAP_LIMIT` and `CINCH_STACK_SIZE`). Exhausting heap or stack exits with status 73.

See [allocators and heap customization](25-allocators.md#environment-variables) for exact variable formats and caveats.

# Copy-on-write sequences and scoped mutation

Perceus reference counting lets pure value-semantic sequences mutate backing storage in place when uniquely owned (`rc == 1`) and copy safely when shared (`rc > 1`):

- **`data/array-list`** is a contiguous copy-on-write dynamic array offering `O(1)` slicing, move-growth when unique, counted-hole nested updates (`arraylist-update-at`), and zero-copy Rank-2 mutation (`arraylist-with-mut`).
- **`data/vector`** is a reference-counted 32-way persistent RRB-Vector with `#[repr(niche)]` nullable front/back buffers: empty vectors allocate 0 bytes, small leaves (1 to 32 elements) fit in one flat slab, and larger trees keep unused buffers null while allocating 280-byte branch nodes from small slabs.
- **`data/mutable/run-mut`** (`forall a. (forall (r: Region). [Mut r] a) -> a`) confines local `Mut r` updates inside a pure value in O(1), preventing region escape and powering zero-copy thaw/freeze helpers (such as `arraylist-with-mut`).

| Operation | `data/list` | `data/array` | `data/array-list` (Unique / Shared) | `data/vector` (Unique / Shared) |
| --- | --- | --- | --- | --- |
| `length` | `O(n)` | `O(1)` | `O(1)` / `O(1)` | `O(1)` / `O(1)` |
| `get` | `O(i)` | `O(1)` | `O(1)` / `O(1)` | `O(1)` ends & `<= 32`; `O(log_32 n)` |
| `set` / `update-at` | `O(i)` | `O(1)` / `O(n)` | `O(1)` / `O(n)` | `O(1)` ends; `O(log_32 n)` in-place / path-copy |
| Back `push` / `pop` | `O(n)` | `O(n)` | Amort. `O(1)` / `O(n)` | Amort. `O(1)` / Amort. `O(1)` + `O(log_32 n)` flush |
| Front `prepend` / `pop-front` | `O(1)` | `O(n)` | `O(n)` | Amort. `O(1)` / Amort. `O(1)` + `O(log_32 n)` flush |
| `slice` / `take` / `drop` | `O(k)` | `O(k)` | `O(1)` zero-copy | `O(log_32 n)` |
| `append` (`<>`) | `O(n)` | `O(n + m)` | `O(m)` amort. / `O(n + m)` | `O(log_32 min(n, m))` |
| `foldl` / `foldr` | `O(n)` | `O(n)` | `O(n)` contiguous | `O(n)` 32-elem chunks |
| `map-in-place` / `reverse` | `O(n)` | `O(n)` | `O(n)`, `O(1)` extra / `O(n)` | `O(n)`, `O(1)` extra / `O(n)` |
| `sort` | `O(n log n)` | not applicable | `O(n log n)` in-place / `O(n)` copy | not applicable |
| `with-mut` | not applicable | not applicable | `O(1)` thaw+freeze / `O(n)` entry | not applicable |

Inside `#[alloc("in-place")]` functions, consuming container updates (`array-set`, `arraylist-set`, `vector-set`) verify statically that their container argument is unaliased so updates cannot fall back to copying.

# Allocators and proven allocation bounds

Region-delimited bump arenas (`effect/arena`), Zig-style `Allocator r` capabilities (`effect/allocator`), replaceable `#![global-allocator]` policies, startup pools, in-place reuse checks, and static allocation bounds live in [allocators](25-allocators.md). For representation attributes and safety assertions, see [type layout](24-type-layout.md) and [safety assertions](22-safety-assertions-and-llvm.md).
