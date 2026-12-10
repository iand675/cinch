# 5. Recursion, lists, and maps

A list is either empty (`Nil`) or an element followed by a shorter list (`Cons`), so recursive functions mirror that structure directly. This chapter moves from explicit list recursion to tail accumulators and library folds, introduces core collection helpers and `Nat` subtraction bounds, and covers ordered `Map` values. Run the examples in `main.cinch` with:

```sh
cinch check main.cinch
cinch run main.cinch
```

**Prerequisites.** [Chapter 4](04-data-and-matching.md) for `data` and `case`, and [chapter 3](03-functions.md) for lambdas and totality.

# Take a list apart

`List` lives in `data/core` and is re-exported by `data/list` and the implicit `prelude`:

```cinch
data List a
  | Nil
  | Cons a (List a)
```

Matching both constructors handles every list:

<!-- cinch:run exit=0 -->
```cinch
total: List Nat -> Nat
total xs = case xs of
  Nil -> 0
  Cons x rest -> x + total rest

main: Int
main = if total [3, 4, 5] == 12 then 0 else 1
```

`total` returns `0` on `Nil` and `x + total rest` on `Cons x rest`, terminating automatically because `rest` is structurally smaller than `xs`. List literals like `[3, 4, 5]` desugar through `FromList` into `Cons 3 (Cons 4 (Cons 5 Nil))`.

# Carry an accumulator

`total` keeps additions pending across each recursive call. Passing a running accumulator makes the recursive call the final step:

Fragment:

```cinch
walk: List Nat -> Nat -> Nat
walk rest acc = case rest of
  Nil -> acc
  Cons y ys -> walk ys (acc + y)

total-acc: List Nat -> Nat
total-acc xs = walk xs 0
```

Local recursive helpers use `letrec`, where each binding carries a signature and recursive calls appear under a lambda or `delay`: `letrec sum-to: Nat -> Nat -> Nat; sum-to = \n acc -> if n == 0 then acc else sum-to (n - 1) (acc + n) in sum-to 10 0`.

# Replace the walk with a fold

`foldr` captures the recursion pattern once: supply the empty-list value and the step function. `total-fold xs = foldr (\x acc -> x + acc) 0 xs` computes the same sum as `total`.

`data/list` (re-exported by `prelude`) provides list-specific `foldr` and `map`, while `category/foldable` and `category/functor` provide generic versions across containers:

| Name | Signature | Result |
| --- | --- | --- |
| `foldr`, `foldl` | `(a -> b -> b) -> b -> t a -> b` | fold from a seed |
| `to-list`, `null` | `t a -> List a`, `t a -> Bool` | contents, emptiness |
| `sum`, `product` | `(Foldable t, Semiring a) => t a -> a` | `zero` or `one` when empty |
| `maximum`, `minimum`, `fold-left1`, `fold-right1` | `Option a` result | extreme or element-seeded fold |

Partial operations return `Option` rather than crashing on an empty container. `data/list` also provides `sum-list: Add a => a -> List a -> a`, so `sum-list 0 xs` sums a list with an explicit zero seed and only an `Add` constraint.

If you call a generic `category/foldable` combinator directly on an inline list literal, bind the literal to a typed name first (`xs: List Nat; xs = [3, 4, 5]`) so the literal's type is settled before resolution.

# The collection helpers that exist

The standard library ([data/list](../library/data/list.md)) provides everyday list operations with two design rules in mind:

- **Keep both sides and handle missing elements explicitly:** `partition` splits a list into `(matching, remaining)` instead of discarding values, and lookups such as `nth` return `Option` rather than crashing.
- **Total generation:** Builders such as `iterate` and `cycle` take a `Nat` bound so every list helper terminates.

For nested collections, `optic` provides `.[]` to traverse every element of a list or map and `.[k]` to access a specific index or key (for example `.items.[].price` or `.[2]`).

For nonnegative arithmetic, [data/nat](../library/data/nat.md) provides `checked-sub` (returning `Option Nat`) and `saturating-sub` (clamping at zero) alongside exact `Nat` operations.

# Nat subtraction asks for evidence

Subtracting `a - b` on `Nat` requires `b <= a` so the result cannot go below zero. An `if used <= limit` branch supplies that fact automatically inside its `then` branch, or you can bind a named witness with `case decide (used <= limit) of Yes evidence -> ...`.

When underflow is a valid runtime outcome rather than a bug, use `checked-sub limit used` (returns `Option Nat`) or `saturating-sub limit used` (clamps at `0`). Match the choice to your contract: prove the bound when underflow is impossible, use `checked-sub` when callers handle absence, and use `saturating-sub` when clamping is intended.

# Maps keyed by order

`Map k v` is an ordered binary search tree over `Ord k` from `data/map`, and lookups return `Option v`:

<!-- cinch:run exit=0 -->
```cinch
prices: Map Nat Nat
prices = {1 => 7, 2 => 12}

main: Int
main = case map-lookup 2 prices of
  None -> 1
  Some price -> if price == 12 then 0 else 2
```

Unlike a record's fixed fields, `{1 => 7, 2 => 12}` builds an ordered `Map` whose keys are values checked through `FromMap`. See [data/map](../library/data/map.md) for operations such as `map-insert` (adding or updating a key) and `map-to-list` (converting entries to sorted pairs).

# The complete program

<!-- cinch:run exit=0 -->
```cinch
import category/foldable

total: List Nat -> Nat
total xs = case xs of
  Nil -> 0
  Cons x rest -> x + total rest

walk: List Nat -> Nat -> Nat
walk rest acc = case rest of
  Nil -> acc
  Cons y ys -> walk ys (acc + y)

total-acc: List Nat -> Nat
total-acc xs = walk xs 0

total-fold: List Nat -> Nat
total-fold xs = foldr (\x acc -> x + acc) 0 xs

total-generic: List Nat -> Nat
total-generic xs = sum xs

doubled: List Nat -> List Nat
doubled xs = map (\x -> x * 2) xs

top: List Nat -> Option Nat
top xs = maximum xs

margin: Nat -> Nat -> Option Nat
margin limit used = if used <= limit then Some (limit - used) else None

sample: List Nat
sample = [3, 4, 5]

main: Int
main =
  if total sample == 12
    && total-acc sample == 12
    && total-fold sample == 12
    && total-generic sample == 12
    && sum-list 0 (doubled [1, 2]) == 6
    && sum-list 0 (case partition (\x -> 3 < x) sample of
      (yes, _) -> yes) == 9
    && sum-list 0 (sort [3, 1, 2]) == 6
    && list-length sample == 3
    then case top sample of
      None -> 1
      Some largest -> case margin largest 0 of
        None -> 2
        Some free -> case margin 3 4 of
          Some _ -> 3
          None -> if free == 5 then 0 else 4
    else 5
```

`import category/foldable` brings `sum` and `maximum` into scope. `total`, `total-acc`, `total-fold`, and `total-generic` all compute `12` on `sample`. `margin` checks `used <= limit` before subtracting `limit - used`, and `main` exits 0 when every check agrees.

# What the compiler enforces

- **Exhaustive branches and matching return types.** Every `case` on `List` covers `Nil` and `Cons`.
- **`Nat` subtraction requires `b <= a`.** Supply it via a branch condition, a named `Dec` witness, or a refined parameter.
- **`letrec` requires a guard.** Recursive calls inside `letrec` must sit under a lambda, memo cell, or `delay`.
- **List literals require a known element type.** `[3, 4, 5]` resolves through `FromList`.
- **Functions are total by default.** Structural recursion on `Cons x rest` passes automatically; non-structural terminating recursion uses `#[decreases(...)]`, and intentional non-termination requires `#[diverges]`.

# Diagnostics you will meet

Missing a `List` branch reports `non-exhaustive patterns: constructor Cons is not covered`. An unguarded `letrec` reports ``unguarded recursion; wrap the use in `delay` or a lambda``.

Subtracting `Nat` without evidence prints the missing obligation:

```text
cinch: 2:25: the obligation `used <= limit` needs `Dec` evidence or a branch fact at this use ...: no evidence for `used <= limit` is in scope here (in main.cinch)
```

# Exercises

### Exercise 1

Write `count: List a -> Nat` returning the element count without inspecting elements, and `all-over: Nat -> List Nat -> Bool` returning whether every element exceeds a bound.

<details><summary>Answer</summary>

```cinch
count: List a -> Nat
count xs = case xs of
  Nil -> 0
  Cons _ rest -> 1 + count rest

all-over: Nat -> List Nat -> Bool
all-over bound xs = case xs of
  Nil -> True
  Cons y rest -> if bound < y then all-over bound rest else False
```

In the standard library, `list-length` computes `count` and `all (\y -> bound < y) xs` computes `all-over`.

</details>

### Exercise 2

Write `deliver: Nat -> List Nat -> Option Nat` subtracting each claimed amount from a budget and returning `None` if claims exceed the budget. Keep the subtraction total with an accumulator.

<details><summary>Answer</summary>

```cinch
deliver: Nat -> List Nat -> Option Nat
deliver budget claims = spend claims budget

spend: List Nat -> Nat -> Option Nat
spend rest left = case rest of
  Nil -> Some left
  Cons amount later ->
    if amount <= left then spend later (left - amount) else None
```

`if amount <= left` supplies the proof needed for `left - amount` before recursing.

</details>

[Chapter 6](06-options-results-and-validation.md) replaces exit codes with explicit values: `Option` for absence and `Result` for failures with reasons.
