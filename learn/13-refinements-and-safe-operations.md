# 13. Refine values and make unsafe cases explicit

Unchecked divisors, out-of-bounds buffer reads, and duplicated validation checks at every internal helper cause avoidable runtime failures. In Cinch, a **refinement type** `{ x: T | P }` pairs an ordinary carrier value `T` with a compile-time predicate `P` about that value. The compiler checks the predicate at the boundary and erases the evidence before code generation, so a refined `Nat` compiles to a bare `Nat` with no wrapper and no allocation while guaranteeing that operations like division by a nonzero divisor or bounded indexing cannot fail.

Prerequisites: [options and validation](06-options-results-and-validation.md) for `Option` and `case`, and [numbers, text, and bytes](07-numbers-text-and-bytes.md) for `Nat` and `I64`. The full predicate vocabulary is in [refinements, narrowing, and proof obligations](../reference/06-refinements.md).

# Checking a value and proving a fact are different

You can ask two questions about any predicate: whether it holds mathematically, and whether the compiler has enough evidence to prove it here. The compiler acts only on the second.

| Predicate | What the checker knows | What you may write |
| --- | --- | --- |
| `3 < 5` over literals | Decided while checking | `Small 3 (decide (3 < 5))`, with no comparison at runtime |
| `k < 5` for a parameter `k` | Nothing until you branch on `decide` | The refined construction inside the `Yes` branch that received evidence |
| `k < 5` for an untested parameter | Nothing | Nothing that requires the evidence |

`decide proposition` bridges runtime data to compile-time evidence. It evaluates `proposition` at runtime and returns `Dec proposition` with two outcomes: `Yes witness` carries proof that the proposition holds inside that branch, and `No _` carries the negative case.

# Declare a refinement

A `type` alias names a refinement `{ binder: Carrier | predicate }`. The binder names the value inside the predicate, and you can also write `{ x: T | P }` inline on any parameter or return type.

<!-- cinch:run exit=0 -->
```cinch
type Small = { n: Nat | n < 5 }

main: Int
main =
  let small = Small 3 (decide (3 < 5))
  in if unrefine small == 3 then 0 else 1
```

`type Small = { n: Nat | n < 5 }` defines `Small` as a `Nat` strictly below five, without declaring a wrapper struct. `Small 3 (decide (3 < 5))` builds the refined value from the carrier `3` and a discharge that the checker settles at compile time, so the runtime value is just `3`. `unrefine small` projects the underlying carrier back out, while converting a plain `Nat` into `Small` requires evidence rather than an unchecked cast.

# Evidence from a decision at runtime

When a value comes from a caller or external input, the compiler learns its predicate only after the program inspects it with `decide` (or a branch condition) and enters the matching branch.

<!-- cinch:run exit=0 -->
```cinch
type Small = { n: Nat | n < 5 }

small-or-none: Nat -> Option Small
small-or-none k = case decide (k < 5) of
  Yes witness -> Some (Small k witness)
  No _ -> None

main: Int
main = case small-or-none 3 of
  None -> 1
  Some s -> if unrefine s == 3 then 0 else 2
```

`Small k witness` typechecks inside the `Yes` branch because only that branch holds evidence of `k < 5`. The `No _` arm forces `small-or-none` to handle out-of-range inputs explicitly. That runtime branch separates checking a variable input from proving a literal bound.

# Division needs a nonzero divisor

`nat-div: Nat -> NonZero Nat -> Nat` requires a divisor carrying evidence that it is not zero, where `NonZero a` is `{ n: a | NonZero n }`. Callers either pass an already-refined divisor or validate a runtime `Nat` once with `decide`:

<!-- cinch:run exit=0 -->
```cinch
import data/nat

quotient: Nat -> Nat -> Option Nat
quotient n d = case decide (NonZero d) of
  Yes witness -> Some (nat-div n (NonZero d witness))
  No _ -> None

main: Int
main = case quotient 100 4 of
  None -> 1
  Some n -> if n == 25 then 0 else 2
```

Numeral divisors need no extra annotation because the compiler checks `NonZero 2` and `NonZero 10` during compilation.

<!-- cinch:run exit=0 -->
```cinch
import data/nat
import algebra/arithmetic

halve: Nat -> Nat
halve n = nat-div n 2

tenth: Nat -> Nat
tenth n = n / 10

main: Int
main = if halve 100 == 50 then (if tenth 250 == 25 then 0 else 1) else 2
```

`n / 10` calls the `Div Nat` method, which also expects a `NonZero Nat`. Both functions stay total, and a zero literal fails immediately at compile time:

<!-- cinch:reject contains="integer literal 0 is not a NonZero Nat" -->
```cinch
import data/nat
import algebra/arithmetic

bad: Nat -> Nat
bad n = n / 0

main: Int
main = 0
```

# The obligation you cannot establish

Calling `nat-div` with an unvalidated `Nat` fails with a diagnostic naming the missing obligation, the call site, and the accepted ways to supply evidence.

<!-- cinch:reject contains="the obligation `NonZero d` needs `Dec` evidence or a branch fact at this use" -->
```cinch
import data/nat

quotient: Nat -> Nat -> Nat
quotient n d = nat-div n d

main: Int
main = 0
```

Subtraction follows the same rule. `nat-sub` carries a `(b <= a) =>` constraint, so `nat-sub a b` requires evidence that `b` does not exceed `a`. Writing `if b <= a then Some (nat-sub a b) else None` satisfies that constraint from the `if` condition. Constructing a refinement directly with an undecided `decide` expression also fails, because the constructor requires the extracted witness rather than an unexamined `Dec` value:

<!-- cinch:reject contains="is not decided at this construction" -->
```cinch
type Small = { n: Nat | n < 5 }

bad: Nat -> Small
bad k = Small k (decide (k < 5))

main: Int
main = 0
```

Passing `decide (k < 5)` does not test the result or handle the `No` branch. Extract the witness inside `case decide (k < 5) of Yes witness -> ...`, as `small-or-none` does above.

# Subscripts need a bounded index

`bytes-get` constrains its index with `(i < bytes-len b) =>`, and returns `InRange 0 255 Nat` so callers know the byte fits in eight bits without re-checking it.

<!-- cinch:run exit=0 -->
```cinch
import data/nat
import data/bytes
import algebra/arithmetic

as-nat: I64 -> Option Nat
as-nat x = if 0 <= x then Some (nat-from-i64 x) else None

byte-at: Nat -> Bytes -> Option (InRange 0 255 Nat)
byte-at i b = if i < bytes-len b then Some (bytes-get b i) else None

main: Int
main = case as-nat 42 of
  None -> 1
  Some n -> case byte-at 1 (bytes-from-list [65, 66]) of
    None -> 2
    Some v -> if n == 42 && unrefine v == 66 then 0 else 3
```

`as-nat` relies on the same mechanism: `nat-from-i64` requires `0 <= x`, which the `if` guard establishes. Omitting the guard on `bytes-get b 0` fails with the obligation `0 < (data/bytes/bytes-len b)`.

Refinements like `{ i: Nat | i < bytes-len b }` and `Fin n` (covered alongside `Vec n a` in [chapter 14](14-dependent-types-and-proofs.md)) guarantee at compile time that an index is in bounds before the access runs. When an access is inherently optional instead of precondition-guarded, Cinch also offers first-class optics from `optic` (such as `.field`, `.Ctor`, and `.[k]`): calling `preview .[k] xs` returns `Option` cleanly without requiring a prior proof.

# Ranges the checker can compute

`InRange lo hi a` is `{ x: a | lo <= x && x <= hi }`. When you combine values with arithmetic, the compiler's difference-logic solver tracks linear bounds of the form `x - y <= c` across `let` bindings and branch facts, so compound expressions like UTF-8 byte prefixes discharge automatically:

<!-- cinch:run exit=0 -->
```cinch
import data/nat
import algebra/arithmetic

lead: Nat -> InRange 0 255 Nat
lead n = 192 + nat-rem n 32

main: Int
main = if unrefine (lead 70000) == 208 then 0 else 1
```

`nat-rem n 32` returns `{ r: Nat | r < 32 }`. Adding `192` keeps the sum within `0` to `255`, so the checker discharges `InRange 0 255 Nat` at compile time. Shift the offset outside `255` and the obligation fails immediately:

<!-- cinch:reject contains="needs `Dec` evidence or a branch fact at this use" -->
```cinch
import data/nat
import algebra/arithmetic

wide: Nat -> InRange 0 255 Nat
wide n = 900 + nat-rem n 32

main: Int
main = 0
```

The diagnostic prints the exact conjunct it could not prove, showing which arithmetic bound failed.

# Refinements the library ships

| Type | Carrier | Total constructor | Transparent constructor |
| --- | --- | --- | --- |
| `NonEmpty` | `List a` | `non-empty` | `NonEmpty xs witness` |
| `NonZero` | `Int`, `Nat`, machine integers | `non-zero`, `non-zero-nat` | `NonZero n witness` |
| `Sorted` | `List Nat` | `to-sorted` | `Sorted xs witness` |
| `Ascii` | `String` | `to-ascii` | `Ascii text witness` |

Each total constructor returns `Option` so you can validate untrusted input once at a module boundary and pass the refined value downstream without further checks:

<!-- cinch:run exit=0 -->
```cinch
import data/nat
import data/non-zero
import algebra/arithmetic

ratio: Nat -> Nat -> Option Nat
ratio n d = case non-zero-nat d of
  None -> None
  Some divisor -> Some (nat-div n divisor)

main: Int
main = case ratio 100 4 of
  None -> 1
  Some q -> case ratio 100 0 of
    Some _ -> 2
    None -> if q == 25 then 0 else 3
```

Refined types inherit carrier instances only when the operations preserve the predicate. Multiplication preserves `NonZero`, so `NonZero Int` supports multiplication; `NonEmpty a` cannot implement `Monoid`, because `mempty` is the empty list, so the checker rejects that instance for breaking the preservation law.

# What the compiler enforces

- A refinement predicate must decide over its carrier type and mention the bound variable; `{ xs: List Nat | NonZero xs }` is rejected because `NonZero` decides numeric values.
- A refined value never coerces implicitly to or from its carrier: use `unrefine` to project the carrier, and `decide` or `narrow` to strengthen a type.
- Evidence is valid only inside the `Yes` or `if` branch that established it, and only until any referenced mutable region is modified. A failed check produces no evidence.
- Constraints written with `=>`, parameter refinements like `{ d: Nat | d /= 0 }`, and refined return types create proof obligations at every use site, discharged by carried values, branch facts, or compile-time arithmetic.
- Transferred typeclass instances must preserve the refinement predicate, verified against the signature's preservation laws.

# Diagnostics you will meet

| You wrote | The compiler says |
| --- | --- |
| `nat-div n d` with two `Nat` parameters | ``the obligation `NonZero d` needs `Dec` evidence or a branch fact at this use`` |
| `Small k (decide (k < 5))` | ``the discharge `k < 5` is not decided at this construction`` |
| `Small 9 (decide (9 < 5))` | ``the discharge `9 < 5` is disproved: no refined value can be constructed here`` |
| `n / 0` | ``integer literal 0 is not a NonZero Nat: its predicate `NonZero 0` is false`` |
| `decide (Not (x < 5))` | ``obligation status: unsupported: `decide` has no decision procedure for a negated proposition`` |
| `Monoid` instance at `NonEmpty a` | `breaks preservation law` naming the violated preservation law |

The `disproved` error means the predicate is statically false, whereas `not decided` means the predicate is still unknown because you passed `decide (...)` directly instead of matching on `Yes` first.

# Exercises

**Exercise 1.** Write a function that divides `100` by a runtime `Nat`, returning `None` when the divisor is zero, using the divisor's evidence rather than a second check.

<details><summary>Answer</summary>

Three forms satisfy the checker:

- `case non-zero-nat d of None -> None; Some divisor -> Some (nat-div 100 divisor)` uses the library constructor from `data/non-zero`.
- `case decide (NonZero d) of Yes witness -> Some (nat-div 100 (NonZero d witness)); No _ -> None` constructs the witness directly with no extra import.
- `if d == 0 then None else Some (nat-div 100 d)` uses the branch fact `d /= 0` in the `else` branch.

Passing `d` without any test fails with ``the obligation `NonZero d` needs `Dec` evidence or a branch fact at this use``.

</details>

**Exercise 2.** `clamp-byte: Nat -> InRange 0 255 Nat` returns `n` when `n < 256` and `0` otherwise. Explain which obligation each branch discharges.

<details><summary>Answer</summary>

Write `clamp-byte n = if n < 256 then n else 0`. In the `then` branch, the checker verifies `0 <= n && n <= 255`: `0 <= n` holds because `n` is a `Nat`, and `n <= 255` follows from `n < 256`. In the `else` branch, the literal `0` satisfies both bounds directly at compile time.

</details>

Next: [dependent types, finite indices, and proofs](14-dependent-types-and-proofs.md).
