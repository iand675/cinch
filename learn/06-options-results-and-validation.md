# 6. Missing values, errors, and validation

A map lookup can miss, a count can be out of range, and a divisor can be zero. None of those is a reason to crash, and none can be caught by types alone. This chapter uses `Option a` for values that may be absent and `Result e a` for operations that fail with an error value of type `e`, then validates inputs at the boundary. Run the examples in `main.cinch`:

```sh
cinch check main.cinch
cinch run main.cinch
```

**Prerequisites.** [Chapter 4](04-data-and-matching.md) for `data` and `case`, and [chapter 5](05-recursion-and-collections.md) for `List`, `nth`, and `Nat`. `Option` and `Result` are in the implicit `prelude`.

# Option says a value might be absent

`Option` is declared in `data/core` and re-exported by `data/option`:

```cinch
data Option a
  | None
  | Some a
```

Callers must match both constructors:

<!-- cinch:run exit=0 -->
```cinch
prices: List Nat
prices = [7, 12, 5]

main: Int
main = case nth 1 prices of
  None -> 1
  Some price -> if price == 12 && is-some (nth 0 prices) then 0 else 2
```

`nth` returns `Option a` rather than panicking on an out-of-bounds index. Match the result with `case` or supply a fallback with `from-option` from `data/option`:

| Name | Signature | Result |
| --- | --- | --- |
| `maybe` | `b -> (a -> b) -> Option a -> b` | default, or apply a function |
| `from-option` | `a -> Option a -> a` | default, or the present value |
| `is-some`, `is-none` | `Option a -> Bool` | tag test |
| `map-option` | `(a -> b) -> Option a -> Option b` | transform the present value |
| `or-else` | `Option a -> Option a -> Option a` | first present value |
| `list-to-option` | `List a -> Option a` | first element, if any |

Neither `Option a` nor `Result e a` implements `Eq`, so `found == Some 1` is rejected: matching forces you to handle the absent or failing branch explicitly.

# Result says a computation can fail with a reason

`Result` adds an error type `e` to explain why a step failed:

```cinch
data Result e a
  | Err e
  | Ok a
```

Declare your own error type with one constructor per failure reason so callers can distinguish cases and the exhaustiveness checker flags unhandled reasons when you add a new one:

Fragment:

```cinch
data OrderError
  | EmptyOrder
  | TooMany Nat

validate-count: Nat -> Result OrderError Nat
validate-count n =
  if n == 0 then Err EmptyOrder
  else if 12 < n then Err (TooMany n)
  else Ok n

total-of: Nat -> Nat -> Result OrderError Nat
total-of price count = case validate-count count of
  Err error -> Err error
  Ok valid -> Ok (price * valid)
```

`data/result` provides helpers mirroring `data/option`, with the error type first:

| Name | Signature | Result |
| --- | --- | --- |
| `either` | `(e -> b) -> (a -> b) -> Result e a -> b` | collapse both branches |
| `is-ok`, `is-err` | `Result e a -> Bool` | tag test |
| `map-result`, `map-err` | transform one branch | value or error mapped |
| `from-result` | `a -> Result e a -> a` | default, discarding the error |
| `results`, `errors` | `List (Result e a) -> List _` | extract one side |
| `partition-results` | `List (Result e a) -> (List e, List a)` | split errors and values |
| `result-to-option` | `Result e a -> Option a` | drop error |
| `option-to-result` | `e -> Option a -> Result e a` | supply an error for `None` |

# Propagate a failure instead of guessing

Chaining several `Result`-returning steps with nested `case` expressions quickly drifts rightward. Inside a `do` block, `<-?` unwraps an `Ok` or `Some` value and short-circuits immediately on `Err` or `None`, compiling straight to flat `case` branches with zero closures and no extra constraints in your function signature. For blocks where every step shares the same container, local `do (Result)` or `do (Option)` selects that sequencing locally without changing the signature (see [chapter 11](11-handlers-and-sequencing.md)).

Short-circuiting reports the *first* failure and stops, which fits dependent pipelines where step two needs step one's output. When validating independent form fields and collecting *all* errors, evaluate each check separately and combine the results yourself.

The compiler returns `Option` and `Result` unboxed in registers when callers match them immediately. For deep pipelines that unwind across many calls without threading `Result` through every signature, [effect/throw](../library/effect/throw.md) ([chapter 11](11-handlers-and-sequencing.md#cross-call-handlers-and-effectthrow)) offers typed error effects, and [effect/arena](../library/effect/arena.md) offers `O(1)` prompt escape for pure sub-computations.

# Validate at the boundary and refine the result

Refinement types attach a logical predicate directly to a type (`{ x: T | P }`), such as `{ d: Nat | d /= 0 }`, so downstream functions do not re-check validated invariants. Two common refinements ship ready-made constructors that return `Option`:

| Name | Module | Signature |
| --- | --- | --- |
| `non-zero` | `data/non-zero` | `Int -> Option (NonZero Int)` |
| `non-zero-nat` | `data/non-zero` | `Nat -> Option (NonZero Nat)` |
| `non-empty` | `data/non-empty` | `List a -> Option (NonEmpty a)` |

Both modules require explicit `import`s because `prelude` does not re-export them. `nat-div` requires a `NonZero Nat` divisor, while literals like `nat-div 8 2` check at compile time. `NonEmpty a` is a `List a` whose non-emptiness proof is erased at runtime, adding zero memory overhead.

# A validation error is not a type error

| | Validation error | Type error |
| --- | --- | --- |
| When it exists | at run time, as a value | never; compilation rejects it |
| Where it appears | inside a `Result e a` | in compiler diagnostics |
| Who handles it | the caller, matching `Err` | the author, fixing the code |
| How it is tested | run the program | run `cinch check` |
| Example | `TooMany 20` | `cinch: 5:13: type mismatch: ...` |

Rejected input, missing files, and parse failures belong in `Option` or `Result`. Unproven `Nat` subtractions, unvalidated divisors, and mismatched branch types are compile errors.

# The complete program

<!-- cinch:run exit=0 -->
```cinch
import data/non-zero
import data/non-empty

data OrderError
  | EmptyOrder
  | TooMany Nat

data Line = { price: Nat, quantity: Nat }

validate-count: Nat -> Result OrderError Nat
validate-count n =
  if n == 0 then Err EmptyOrder
  else if 12 < n then Err (TooMany n)
  else Ok n

line-total: Line -> Result OrderError Nat
line-total line = do
  valid <-? validate-count line.quantity
  Ok (line.price * valid)

lines-total: List Line -> Result OrderError Nat
lines-total lines = case lines of
  Nil -> Ok 0
  Cons line rest -> do
    subtotal <-? line-total line
    remaining <-? lines-total rest
    Ok (subtotal + remaining)

sample: List Line
sample = [Line { price = 7, quantity = 2 }, Line { price = 8, quantity = 3 }]

broken: List Line
broken = [Line { price = 7, quantity = 0 }]

per-line: Nat -> Nat -> Option Nat
per-line amount lines = case non-zero-nat lines of
  None -> None
  Some divisor -> Some (nat-div amount divisor)

at-least-one: List Line -> Option (NonEmpty Line)
at-least-one lines = non-empty lines

main: Int
main =
  case lines-total sample of
    Err _ -> 1
    Ok total -> case lines-total broken of
      Ok _ -> 2
      Err error -> case error of
        TooMany _ -> 3
        EmptyOrder -> case per-line total 2 of
          None -> 4
          Some each -> case at-least-one sample of
            None -> 5
            Some group -> if each == 19 then 0 else 6
```

`line-total` and `lines-total` use `<-?` inside `do` to short-circuit on the first `Err` while keeping plain signatures. `per-line` validates the divisor with `non-zero-nat` before calling `nat-div`, `at-least-one` checks `non-empty`, and `main` exits 0 when every check passes.

# What the compiler enforces

- **Exhaustive handling of `Option` and `Result`.** Omitting `None` or `Err` fails exhaustiveness checking.
- **Error types are checked statically.** Every `Err` branch in a function must match its declared `e` type.
- **No `Eq` or `Ord` on `Option` or `Result`.** Comparisons must use `case` so absent or failed cases cannot be skipped.
- **Refined values require proof.** Only `non-zero`, `non-zero-nat`, `non-empty`, or a compile-time check on a literal produces a refined value.
- **Plain `Nat` divisors are rejected by `nat-div`.** Supply a refined value or `decide` witness.

# Diagnostics you will meet

Omitting `None` reports `non-exhaustive patterns: constructor None is not covered`. Comparing `Option` values with `==` reports `no instance for Eq (Option Nat)`. Returning a `Result` payload directly without `Ok` reports `type mismatch: expected Nat, got Result OrderError Nat`. Dividing by an unvalidated `Nat` prints the missing `NonZero` obligation:

```text
cinch: 2:36: the obligation `NonZero parts` needs `Dec` evidence or a branch fact at this use ...: no evidence for `NonZero parts` is in scope here (in main.cinch)
```

# Exercises

### Exercise 1

Write `first-positive: List Nat -> Option Nat` returning the first element above zero, and `describe: Option Nat -> String` returning `"none"` or the decimal text.

<details><summary>Answer</summary>

`find` from `data/list` returns `Option`:

```cinch
first-positive: List Nat -> Option Nat
first-positive xs = find (\x -> 0 < x) xs

describe: Option Nat -> String
describe found = maybe "none" (\value -> nat-to-string value) found
```

</details>

### Exercise 2

A payment of `amount` is split across `parts` shares. Write `split: Nat -> Nat -> Result SplitError Nat` that rejects a zero amount, rejects a zero or excessive share count (`> 1000`), and otherwise returns the integer share.

<details><summary>Answer</summary>

```cinch
import data/non-zero

data SplitError
  | NoAmount
  | NoParts
  | TooManyParts Nat

split: Nat -> Nat -> Result SplitError Nat
split amount parts =
  if amount == 0 then Err NoAmount
  else if parts == 0 then Err NoParts
  else if 1000 < parts then Err (TooManyParts parts)
  else case non-zero-nat parts of
    None -> Err NoParts
    Some divisor -> Ok (nat-div amount divisor)
```

Testing `parts == 0` lets `split` return a distinct `NoParts` reason while `non-zero-nat` provides the `NonZero Nat` evidence for `nat-div`.

</details>

[Chapter 7](07-numbers-text-and-bytes.md) covers numeric families, machine overflow policies, Unicode text, and byte buffers.
