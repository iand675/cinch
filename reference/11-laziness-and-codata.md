# Explicit laziness, memoization, and codata

Cinch is **strict and call-by-value**, evaluating arguments left to right. Deferred computation is always explicit in the type so you can see where work is delayed, cached, or infinite. Choose among three distinct mechanisms based on lifetime and sharing:

| Mechanism | Type | Evaluation & sharing | Lifetime |
| --- | --- | --- | --- |
| Auto-thunked or explicit thunk | `[] a`, `[E] a`, `Thunk [E] a` | Deferred; unshared; forcing consumes the value unless `%many` | Freed on force or drop |
| Memo binding (`~name = term`) | `Lazy [E] r a` | Evaluated at most once per memo group | Released when the owning block exits |
| Codata observation | `Later a`, `Later k a` | Guarded pure observation (`k: Region` optional); unshared | Guards one productive step |

These three type formers are distinct and never unify with one another.

# Deferred computations and thunks

When a function takes a computation type `[E] a` (or `[] a` when pure), Cinch **automatically suspends** the argument at the call site and forces it wherever a value is expected.

For explicit thunk handles, `delay` wraps a computation into `Thunk [e] a` and `force` runs it with effect row `[..e]`:

```text
Thunk: Row -> Type -> Type
delay: ([] a) -> Thunk [] a
force: Thunk [..e] a -> [..e] a
```

Because the effect row sits on the computation type, deferred effects remain visible in the type and cannot hide inside a pure signature:

<!-- cinch:run exit=0 -->
```cinch
expensive: Nat -> Nat
expensive n = nat-mul n n

main: Int
main =
  let t = delay (expensive 6)
  in if force t == 36 then 0 else 1
```

## Multiplicity: affine by default, recomputing at `%many`

An unannotated deferred computation (`[] a`) or `Thunk` defaults to **affine (`%aff`)**: it can run at most once or be dropped unused (which reclaims its captured environment automatically). Annotate `%1` when every path must force it. Forcing an affine thunk twice fails checking:

<!-- cinch:reject contains="at most once" -->
```cinch
main: Int
main =
  let t = delay (nat-add 1 1)
  in nat-to-int (nat-add (force t) (force t))
```

Annotating a `Thunk` parameter as `%many` allows forcing it multiple times, **re-evaluating the body on every force**. The compiler never turns a repeatable thunk into a cached cell silently, because caching needs an explicit region lifetime. Below, `twice` runs the log increment twice:

<!-- cinch:run exit=0 -->
```cinch
twice: Thunk [] Nat %many -> Nat
twice t = nat-add (force t) (force t)

main: Int
main =
  let log = bytes-new 1
      bump m = bytes-set log 0 (nat-rem (nat-add (bytes-get log 0) m) 256)
      _v = twice (delay (let _b = bump 1 in nat-add 20 1))
  in if nat-to-int (bytes-get log 0) == 2 then 0 else 1
```

A `#[diverges]` function can still be wrapped inside a deferred computation without polluting the thunk's effect row:

<!-- cinch:run exit=0 -->
```cinch
#[diverges]
spin: a -> a
spin x = spin x

deferred: a -> [] a
deferred x = spin x

main: Int
main = 0
```

# Memo bindings (`~name = term`)

A `~name = term` binding inside a `let` or `where` block creates a **memoized cell** scoped to that block. Every memo binding in the same block shares one **memo group** with a fresh region and effect label `Eval r`. Cells stay unevaluated on block entry, run at most once on first demand, and cache their result until the block exits:

<!-- cinch:run exit=0 -->
```cinch
tally: Nat -> Nat -> Nat -> Nat
tally a b c = nat-add a (nat-add k k)
  where ~k = nat-add b c

main: Int
main = if tally 1 2 3 == 11 then 0 else 1
```

Referring to `k` directly elaborates to `copyOut (demand k)`: forcing performs `Eval r`, evaluates the cell if uninitialized, and copies out a borrowed result using `Copy` evidence. Reading the memo cell multiple times evaluates its body once:

<!-- cinch:run exit=0 -->
```cinch
main: Int
main =
  let log = bytes-new 1
      bump m = bytes-set log 0 (nat-rem (nat-add (bytes-get log 0) m) 256)
      ~k = let _b = bump 1 in nat-add 20 1
      _v = nat-add k k
  in if nat-to-int (bytes-get log 0) == 1 then 0 else 1
```

You can also invoke `demand` and `copyOut` explicitly:

<!-- cinch:run exit=0 -->
```cinch
main: Int
main =
  let ~v = nat-add 20 1
  in if copyOut (demand v) == 21 then 0 else 1
```

# Memo regions and `Eval r`

Every memo group introduces a region `r` and an effect `Eval r` that discharges when the block exits. A cell's own body cannot contain `Eval r` for its own group, preventing self-referential black holes at compile time:

<!-- cinch:reject contains="cannot demand its own group" -->
```cinch
loop: Int -> Int
loop _ = x
  where ~x = x + 1

main: Int
main = loop 0
```

Because this rule applies to the whole group, one `~` binding cannot demand a sibling `~` binding in the same block. Place dependent memo bindings in nested `let` blocks so each gets its own region:

<!-- cinch:run exit=0 -->
```cinch
main: Int
main =
  let ~a = 5 * 2
  in let ~b = a + 1
  in if a + b == 21 then 0 else 1
```

## Region confinement and `Copy` requirements

Memo cells obey two additional static rules:

- **No region escape.** A memo cell cannot be captured inside a thunk or closure that can outlive its owning block:

<!-- cinch:reject contains="region escape" -->
```cinch
bad: Int -> Thunk [] Int
bad n = delay y
  where ~y = n * 2

main: Int
main = force (bad 3)
```

- **Cached values must be `Copy`.** Because reading a memo cell copies out of a borrow, non-`Copy` types such as `codata` streams cannot be memoized:

<!-- cinch:reject contains="no Copy evidence" -->
```cinch
codata Stream a = {
  head: a,
  tail: Later (Stream a),
}

corec from: Int -> Stream Int
from n = Stream { head = n, tail = delay (from (n + 1)) }

peek: Int -> Int
peek n = s.head
  where ~s = from n

main: Int
main = peek 0
```

## Known memo limitations

- **First-class `Lazy [e] r a` values.** Although this type is valid in signatures (requiring `Eval r` on arrows that `demand` it), naming a `~` binding in an expression demands its value rather than passing the cell handle. Write helpers over the demanded value instead.
- **Strict sibling reading a memo cell in the same block.** A strict binding in the same `let` or `where` block cannot read a sibling `~` cell directly:

```text
-- Not supported in a single block:
let ~k = 1 + 1
    s = k + 1
in s
```

  Move the strict binding into a nested `let` block (`let ~k = 1 + 1 in let s = k + 1 in s`), or demand `k` in the body. As defense in depth, re-entering an actively evaluating cell triggers a runtime `BlackHole` fault (exit status `70`).

# Codata: observations and `Later`

When modeling infinite streams, state machines, or demand-driven protocols, enumerating all constructors upfront is awkward because consumers only inspect one step at a time. A `codata` declaration defines a coinductive type by its **observations** (projections), constructed with `TypeName { field = expr, ... }` and inspected with `.field`:

<!-- cinch:run exit=0 -->
```cinch
codata Stream a = {
  head: a,
  tail: Later (Stream a),
}

corec from: Nat -> Stream Nat
from n = Stream { head = n, tail = delay (from (n + 1)) }

main: Int
main =
  let s = from 10
  in if s.head == 10 && (force s.tail).head == 11 then 0 else 1
```

Codata values can only be observed via `.field`. Pattern matching and positional constructor application fail checking:

<!-- cinch:reject contains="observed, not destructured" -->
```cinch
codata Stream a = {
  head: a,
  tail: Later (Stream a),
}

peek: Stream Int -> Int
peek s = case s of
  Stream { head = h } -> h

main: Int
main = 0
```

## The `Later` modality

`Later a` guards one recursive observation step in a productive codata definition. Unlike `Thunk [e] a`:

- `Later` takes **one type argument and no effect row** (`Later [IO r] Int` is rejected).
- `Later` is **strictly affine**: annotating a `Later` parameter `%many` or forcing a `Later` twice fails checking.
- `Later` and `Thunk` never unify.
- A `delay` producing a `Later` **must be pure and total**; placing an effect or `#[diverges]` computation inside `Later` fails checking:

<!-- cinch:reject contains="must be pure" -->
```cinch
effect Ping
  ping: [Ping] Int

f: Int -> Later Int
f _ = delay ping

main: Int
main = 0
```

# Productive corecursion (`corec`)

Marking a definition `corec` promises **productivity**: every finite prefix of observations terminates in finite time. The checker enforces two syntactic rules on every `corec` body:

1. **Guarded recursive calls.** Every recursive call in the recursion group must sit directly inside `delay` populating a `Later`-typed observation.
2. **Explicit observation layer.** Every step of the `corec` body must construct the codata value directly (`TypeName { ... }`) rather than delegating to an unguarded helper.

An unguarded self-call violates rule 1:

<!-- cinch:reject contains="unguarded recursive call to `loop`" -->
```cinch
codata Stream a = {
  head: a,
  tail: Later (Stream a),
}

corec loop: Stream Int
loop = loop

main: Int
main = 0
```

Delegating construction to a helper violates rule 2:

<!-- cinch:reject contains="must build its codata type at every step" -->
```cinch
codata Stream a = {
  head: a,
  tail: Later (Stream a),
}

mk: Int -> Stream Int
mk n = Stream { head = n, tail = delay (mk n) }

corec build: Int -> Stream Int
build n = mk n

main: Int
main = 0
```

When each step produces one observation layer and places the recursive call under `delay` in `tail: Later (Stream b)`, `corec` accepts the definition:

<!-- cinch:run exit=0 -->
```cinch
codata Stream a = {
  head: a,
  tail: Later (Stream a),
}

corec from: Nat -> Stream Nat
from n = Stream { head = n, tail = delay (from (n + 1)) }

corec map: (a -> b) -> Stream a -> Stream b
map f xs = Stream { head = f xs.head, tail = delay (map f (force xs.tail)) }

main: Int
main =
  let s = map (\x -> x * 10) (from 1)
      s1 = force s.tail
      s2 = force s1.tail
  in if s.head == 10 && s1.head == 20 && s2.head == 30 then 0 else 1
```

# Clocked `Later k` and compositional guarded recursion

Plain `Later` requires recursive calls directly inside `delay` in a `corec` body. To write reusable stream combinators across functions, use **clocked `Later k a`** indexed by a region clock:

Four built-in combinators operate on `Later k`:

```text
laterPure:  forall (k: Region) a. a -> Later k a
laterAp:    forall (k: Region) a b. Later k (a -> b) -> Later k a -> Later k b
laterFix:   forall (k: Region) a. (Later k a -> a) -> a
forceClock: forall a. (forall (k: Region). Later k a) -> a
```

- `laterFix` provides Löb induction: a definition receives its own delayed continuation `self: Later k a` without `corec`.
- `laterPure` and `laterAp` give clocked `Later k` applicative composition locked to the same clock `k`.
- `forceClock` eliminates a clock safely once its argument is polymorphic in `k` (`forall (k: Region). Later k a`), ensuring the clock cannot escape into the result.

<!-- cinch:run exit=0 -->
```cinch
codata CStream (k: Region) a = {
  head: a,
  tail: Later k (CStream k a),
}

ones: Unit -> CStream k Nat
ones _ = laterFix (\self -> CStream { head = 1, tail = self })

add-later: Later k Nat -> Later k Nat -> Later k Nat
add-later x y = laterAp (laterAp (laterPure (\a b -> a + b)) x) y

run-closed: (forall (k: Region). Later k Nat) -> Nat
run-closed lx = forceClock lx

main: Int
main =
  let s = ones ()
      v = run-closed (laterPure (40 + s.head))
  in if v == 41 then 0 else 1
```

Combining values from distinct clocks `k1` and `k2` in `laterAp` fails checking:

<!-- cinch:reject contains="regions do not match" -->
```cinch
bad-mix: Later k1 (Nat -> Nat) -> Later k2 Nat -> Later k1 Nat
bad-mix lf lx = laterAp lf lx

main: Int
main = 0
```

Calling `forceClock` on a `Later k a` whose clock `k` is bound in an outer scope also fails checking:

<!-- cinch:reject contains="forceClock requires a clock-polymorphic" -->
```cinch
bad-force: Later k Nat -> Nat
bad-force lx = forceClock lx

main: Int
main = 0
```

# Unproductive operations and partial streams

Filtering an arbitrary predicate over an infinite stream can loop forever if no element matches. The checker rejects an unguarded stream filter unless the declaration marks potential non-termination:

<!-- cinch:reject contains="not productive, so its type must reflect the loss of productivity" -->
```cinch
codata Stream a = {
  head: a,
  tail: Later (Stream a),
}

filter: (Int -> Bool) -> Stream Int -> Stream Int
filter p xs = if p xs.head
  then Stream { head = xs.head, tail = delay (filter p (force xs.tail)) }
  else filter p (force xs.tail)

main: Int
main = 0
```

To express a potentially diverging stream, replace `Later` with a deferred computation `[] (PStream a)` in the codata type and mark `filter` with `#[diverges]`:

<!-- cinch:run exit=0 -->
```cinch
codata Stream a = {
  head: a,
  tail: Later (Stream a),
}

codata PStream a = {
  head: a,
  tail: [] (PStream a),
}

corec from: Int -> Stream Int
from n = Stream { head = n, tail = delay (from (n + 1)) }

#[diverges]
filter: (Int -> Bool) -> Stream Int -> PStream Int
filter p xs = if p xs.head
  then PStream { head = xs.head, tail = filter p (force xs.tail) }
  else filter p (force xs.tail)

main: Int
main = 0
```

Because `filter` is marked `#[diverges]`, `Later` refuses to wrap it, while `[] (PStream Int)` suspends each step cleanly and stays opaque to the totality kernel.

For finite or bounded stream pipelines, prefer `data/producer` (`Done`, `Skip state`, `Yield value state`), which avoids productivity obligations altogether; see [streams and producers](../learn/15-streams-and-producers.md).

# Coinductive equality (`Bisim`) and `corec proof`

`Bisim a b: Prop` is a propositional coinductive equality relation over any `codata` carrier. It erases completely at runtime, stays distinct from `Eq`, and never enters definitional conversion (`refl` proves propositional equality, not bisimilarity).

## Built-in combinators

```text
bisim-refl:  (x: a) -> Bisim x x
bisim-sym:   (x: a) -> (y: a) -> Bisim x y -> Bisim y x
bisim-trans: (x: a) -> (y: a) -> (z: a) -> Bisim x y -> Bisim y z -> Bisim x z
eq-to-bisim: (x: a) -> (y: a) -> Eq x y -> Bisim x y
```

`Bisim` requires a `codata` carrier (`Bisim 1 1` fails checking).

## Introduction and observation elimination

A `Bisim` proof is built with `Bisim { obs = ..., ... }`, supplying a proof for each declared observation of the codata type:

- **Ordinary observation** (`head: a`): requires `Eq lhs.obs rhs.obs`.
- **`Later`-typed codata observation** (`tail: Later (Stream a)`): requires `delay (...)` proving `Bisim (force lhs.obs) (force rhs.obs)`.
- **`Later`-typed non-codata observation** (`next: Later a`): requires `delay (...)` proving `Eq (force lhs.obs) (force rhs.obs)`.
- **Parameterized pure-function observation** (`step: i -> Later (Moore i o)`): requires `\x -> ...` proving the observation at rigid argument `x`.

Conversely, a `Bisim lhs rhs` hypothesis `h` eliminates by projection: `h.head: Eq lhs.head rhs.head` and `force h.tail: Bisim (force lhs.tail) (force rhs.tail)`.

<!-- cinch:run exit=0 -->
```cinch
codata Stream a = {
  head: a,
  tail: Later (Stream a),
}

corec from: Nat -> Stream Nat
from n = Stream { head = n, tail = delay (from (n + 1)) }

corec map: (a -> b) -> Stream a -> Stream b
map f xs = Stream { head = f xs.head, tail = delay (map f (force xs.tail)) }

corec proof map-id: (xs: Stream a) -> Bisim (map (\x -> x) xs) xs
map-id xs = Bisim {
  head = refl,
  tail = delay (map-id (force xs.tail)),
}

proof second-eq: (xs: Stream a) -> (ys: Stream a) -> Bisim xs ys -> Eq (force xs.tail).head (force ys.tail).head
second-eq _ _ h = (force h.tail).head

main: Int
main = 0
```

## Guardedness rules for `corec proof`

1. **Coinductive conclusion:** Every `corec proof` signature must conclude with a `Bisim` proposition.
2. **Observation layer per step:** Every recursive `corec proof` body must directly construct `Bisim { ... }` at each step.
3. **Strict guardedness:** Every recursive call in the proof group must sit directly inside `delay` in a `Later`-typed observation of `Bisim { ... }` (optionally composed under symmetry or transitivity combinators). Recursive calls in eager observations, under eliminators, or inside helper functions are rejected.
4. **No mixed cycles:** A `corec proof` may be mutually recursive only with other `corec proof` declarations, never with an inductive `proof`.

<!-- cinch:reject contains="guarded" -->
```cinch
codata Stream a = {
  head: a,
  tail: Later (Stream a),
}

corec alt-zero-one: Stream Nat
alt-zero-one = Stream { head = 0, tail = delay (Stream { head = 1, tail = delay alt-zero-one }) }

corec alt-zero-two: Stream Nat
alt-zero-two = Stream { head = 0, tail = delay (Stream { head = 2, tail = delay alt-zero-two }) }

corec proof bogus: Bisim alt-zero-one alt-zero-two
bogus = Bisim {
  head = refl,
  tail = delay (force bogus.tail),
}

main: Int
main = 0
```

# Current boundaries

| Construct | Status |
| --- | --- |
| Irrefutable `~pattern` function parameters | Not supported. |
| Implicitly lazy data fields (without `[] a` / `Lazy [e] r a`) | Not supported; all record and constructor fields are strict. |
| `%many` or an effect row on `Later` | Rejected; use `[] a` or `Thunk [e] a` for effectful or repeatable deferral. |
| First-class `Lazy [e] r a` cell values | Signature accepted, but bare names always demand; pass demanded values instead. |
| Strict sibling binding reading a `~` cell in the same block | Not supported in one block; move the strict binding into a nested `let`. |
| Memoizing a non-`Copy` or codata value | Rejected (`no Copy evidence`). |
| Explicit `destroy` primitive for thunks | Not provided; unforced affine thunks release automatically on drop. |
| `Bisim` in definitional conversion | `Bisim` is an erased propositional relation proved via `corec proof`; it never enters definitional conversion. |

For guided walkthroughs, see [productive streams and partial producers](../learn/15-streams-and-producers.md) and [explicit laziness](../learn/16-explicit-laziness.md).
