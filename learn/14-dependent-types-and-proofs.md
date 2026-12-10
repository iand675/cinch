# 14. Dependent types, finite indices, and proofs

Plain collection types drop lengths and bounds at compile time, letting off-by-one indices and mismatched sizes reach runtime. A **dependent type** lets a result type mention an input value directly: `Fin n` represents an index strictly below `n`, `Vec n a` is a vector whose length `n` lives in its type, and `Sigma (m: Nat). Vec m a` pairs a runtime length with a vector of that length. The compiler tracks these indices across constructors, pattern matches, and conversion, and erases proof terms and indices before code generation.

Prerequisites: [refine values and make unsafe cases explicit](13-refinements-and-safe-operations.md) for `decide` and refinements, and [data and matching](04-data-and-matching.md) for constructors and coverage. The full account of universes, positivity, and obligation statuses is in [dependent types, the logical fragment, and evidence](../reference/08-dependent-types-and-proofs.md).

# A result type that mentions an argument

A binder written `(n: Nat)` before `->` gives the parameter a name that later parts of the signature can reference. Below, `checked-index` validates an arbitrary index `i` against `n` and returns `Option (Fin n)`:

<!-- cinch:run exit=0 -->
```cinch
import data/nat

checked-index: (n: Nat) -> Nat -> Option (Fin n)
checked-index n i = case decide (i < n) of
  Yes bound -> Some (Fin i bound)
  No _ -> None

index-value: (n: Nat) -> Fin n -> Nat
index-value n f = case f of
  Fin i bound -> i

main: Int
main = case checked-index 3 1 of
  None -> 1
  Some f -> if index-value 3 f == 1 then 0 else 2
```

- `(n: Nat) -> Option (Fin n)` is a dependent function arrow: the return type mentions `n`.
- `Fin n` is the built-in type of natural numbers below `n`. Its constructor `Fin i bound` takes the index `i` and erased proof evidence `bound` of `i < n`.
- `checked-index` obtains that evidence by branching on `decide (i < n)`, returning `None` when `i >= n`.
- `index-value` pattern-matches `Fin i bound` to read `i`; the proof `bound` is erased at runtime.

Asking for index `3` under bound `3` returns `None`, and constructing `Fin 3 refl` statically fails compilation because `3 < 3` is false.

# Vectors carry their length

`Vec n a` tracks its length `n` in its type: `Nil` builds `Vec 0 a`, and `Cons` prepends one element to `Vec k a` to produce `Vec (k + 1) a`. Because the compiler enforces constructor indices during pattern matching, matching `Vec 0 Int` only needs a `Nil` arm.

<!-- cinch:run exit=0 -->
```cinch
import data/nat
import algebra/arithmetic

three: Vec (2 + 1) Int
three = Cons 10 (Cons 20 (Cons 30 Nil))

sum3: Vec 3 Int -> Int
sum3 v = case v of
  Cons x rest -> x + sum2 rest

sum2: Vec 2 Int -> Int
sum2 v = case v of
  Cons x rest -> x + sum1 rest

sum1: Vec 1 Int -> Int
sum1 v = case v of
  Cons x rest -> x

only-empty: Vec 0 Int -> Int
only-empty v = case v of
  Nil -> 0

pack: forall (n: Nat). Vec n Int -> Sigma (m: Nat). Vec m Int
pack xs = (n, xs)

packed-length: (Sigma (m: Nat). Vec m Int) -> Nat
packed-length p = case p of
  (m, v) -> m

main: Int
main =
  if sum3 three == 60
     && only-empty Nil == 0
     && packed-length (pack @1 (Cons 7 Nil)) == 1
  then 0 else 1
```

- `three` has index `2 + 1`, and `sum3` expects `Vec 3 Int`. Conversion reduces concrete integer arithmetic, so `2 + 1` and `3` are definitionally equal.
- `only-empty` covers `Vec 0 Int` with `Nil` alone because `Cons` cannot produce length `0`.
- Most signatures omit `forall` and let the compiler auto-generalize free type variables left to right. Writing `forall (n: Nat).` explicitly on `pack` brings `n` into scope inside the body and fixes its order for visible type application (`pack @1` in `main`).
- `Sigma (m: Nat). Vec m Int` is a dependent pair tying a runtime length `m` to a vector of that exact length.

# Index arithmetic is structural

Conversion evaluates concrete numeral arithmetic, so `2 + 1` matches `3` when checking `three` against `sum3`. In constructor positions, however, `Cons` produces `Vec (k + 1) a`, so an unreduced expression written as `1 + 2` does not match `k + 1` structurally unless normalized to a numeral or `+ 1` shape:

<!-- cinch:reject contains="index mismatch" -->
```cinch
wrong: Vec (1 + 2) Int
wrong = Cons 1 (Cons 2 (Cons 3 Nil))

main: Int
main = 0
```

The checker reports `constructor Cons cannot build this value: index mismatch: 1 vs 2` because `1 + 2` ends in `+ 2` rather than `+ 1`. Use `Vec 3 Int` when you know the concrete size.

# Proofs: refl, congr, and total definitions

Cinch separates computation from proof terms in `Prop`, the universe of erased logical propositions. Two core primitives build equality proofs (`Eq a b`): `refl` proves `Eq x x` when both sides are definitionally equal, and `congr f e` lifts an equality `e: Eq a b` through a constructor or index function `f` to `Eq (f a) (f b)`.

<!-- cinch:run exit=0 -->
```cinch
data Count
  | Z
  | S Count

same: (value: Count) -> Eq value value
same value = case value of
  Z -> refl
  S Z -> refl
  S (S tail) -> congr S (congr S (same tail))

main: Int
main = 0
```

- `same` proves `Eq value value` by structural induction: `refl` closes base cases, and `congr S` lifts the recursive proof for `tail`.
- Calling `refl` on `Eq 3 4` fails immediately with ``obligation disproved: `Eq 3 4` is false, so no evidence for it can exist here``.
- `congr` accepts index-level functions like constructors (`S`), while rejecting unverified runtime arithmetic lambdas (`congr (\x -> x + 1) refl`).
- Every `proof` and `spec` (erased specification function) must terminate structurally on an inductive argument so no non-terminating loop can fabricate false evidence.

# Proofs are erased

Values in `Prop`, `%0` arguments, and `erased` record fields exist only during typechecking and occupy zero bytes at runtime.

<!-- cinch:run exit=0 -->
```cinch
data Pair = { left: Nat, right: Nat }

data Tagged = { erased ok: Eq 3 3, val: Nat }

get: Tagged -> Nat
get t = t.val

main: Int
main = if get (Tagged { val = 4, ok = refl }) == 4 then 0 else 1
```

Inspecting the emitted LLVM IR with `cinch emit-ir main.cinch --out out.ll` shows two parameters on `Pair` and one on `Tagged`:

```text
define i64 @"main/Pair"(i64 %p0, i64 %p1) #3 {
define i64 @"main/Tagged"(i64 %p0) #3 {
```

The `ok` field is verified at construction and erased completely before code generation, leaving `t.val` at offset zero.

# The rigidity limit

Matching a GADT whose index is concrete (like `Signal 1`) or refining a rigid index across GADT constructor branches (`Signal n` matching `Mono` and `Stereo`) works directly when each branch fixes the index. Symbolic index arithmetic such as `n + m` on `Vec` still hits conversion boundaries, because addition on two type variables does not automatically reduce `0 + m` to `m` or `(k + 1) + m` to `(k + m) + 1`:

<!-- cinch:reject contains="index" -->
```cinch
append: forall (n: Nat) (m: Nat). Vec n Int -> Vec m Int -> Vec (n + m) Int
append xs ys = case xs of
  Nil -> ys
  Cons x rest -> Cons x (append rest ys)

main: Int
main = 0
```

When an index involves symbolic arithmetic like `n + m`, either pass concrete lengths, return an existential length via `Sigma (k: Nat). Vec k Int` (as `pack` does above), or use `Fin` bounds validated with `decide`.

# What the compiler enforces

- Type universes are stratified (`Type 0 : Type 1 : ...`), so `Type : Type` is rejected.
- Pattern coverage uses constructor index equations to omit impossible arms and reject arms that contradict the scrutinee's index.
- `Fin n` can only be built with valid evidence of `i < n`.
- Definitional equality reduces beta applications and concrete integer arithmetic, while keeping user functions and optimizer rewrites out of conversion.
- Inductive `data` types must be strictly positive, and `spec` / `proof` definitions must terminate structurally.
- `Prop` terms and `erased` fields are erased before code generation, and any two proofs of the same proposition are interchangeable.

# Diagnostics you will meet

| You wrote | The compiler says |
| --- | --- |
| `Fin 7 refl` at type `Fin 3` | ``obligation disproved: `7 < 3` is false, so no evidence for it can exist here`` |
| A `Cons` arm at `Vec 0 Int` | `impossible arm: constructor Cons cannot build Vec 0 Int (the indices refute it), so this arm can never match` |
| `proof lie: 3 < 2` proved by `refl` | ``obligation disproved: `3 < 2` is false, so no evidence for it can exist here`` |
| `spec spin t = spin t` | ``spin is a `spec`/`proof` definition and must terminate: no argument decreases structurally`` |
| `data Bad \| BadC: (Bad -> Bad) -> Bad` | ``Bad occurs negatively in field `$f0` of constructor BadC`` |
| `(n : Nat) -> ...` (spaced `:`) | `:` preceded by whitespace parses as the list cons operator instead of a typing colon; write tight `n: Nat` |

The `impossible arm` diagnostic fires when index unification proves a branch unreachable, while symbolic index mismatches occur when an expression like `0 + m` does not unify syntactically with `m` without an explicit proof.

# Exercises

**Exercise 1.** `checked-index 0 0` returns `None`, and `Fin 0` cannot be constructed at all. Explain why both depend on the same rule.

<details><summary>Answer</summary>

`Fin i bound` requires evidence of `i < n`, and no natural number is strictly less than `0`. Calling `decide (0 < 0)` at runtime returns `No _`, so `checked-index 0 0` returns `None`. Attempting to build `Fin 0 refl` statically fails with `obligation disproved` because `0 < 0` is false.

</details>

**Exercise 2.** Add a fourth element to `three`, which has type `Vec (2 + 1) Int`. Predict the compiler error before running it.

<details><summary>Answer</summary>

Three `Cons` constructors consume the `2 + 1` count down to `0`, leaving `-1` for the final `Nil`. The compiler rejects the innermost `Nil` with `constructor Nil cannot build this value: index mismatch: 0 vs -1`. Declaring `Vec 4 Int` accepts the four-element vector.

</details>

Next: [productive streams and partial producers](15-streams-and-producers.md).
