# 3. Functions, types, and local definitions

A function computes a result from its inputs, and its type states what arguments it takes and what it produces. This chapter builds a program with a two-argument function, partial application, a higher-order function, recursion, and a local helper. Run the examples with `main.cinch`:

```sh
cinch check main.cinch
cinch run main.cinch
```

Prerequisites: [chapter 1](01-first-program.md) and [chapter 2](02-values-and-layout.md) for module layout, signatures, and `let`.

# Read a signature

`Int -> Int -> Int` means `Int -> (Int -> Int)`. Arrows group to the right, so a two-argument function is a one-argument function that returns another function. Parentheses on the left of an arrow, such as `(Int -> Int) -> Int -> Int`, accept a function as an argument.

Type variables like `a` in `identity: a -> a` are polymorphic: the compiler generalizes unbound lowercase type variables automatically from left to right, so the caller picks `a` at each call site. Because `identity` knows nothing about `a`, it can only return the argument it received. You only need an explicit `forall` when a function takes a polymorphic argument like `(forall a. a -> a) -> Int`, or when you want to reorder type parameters for explicit `@T` application.

Every top-level definition requires a type signature. The compiler rejects a definition without one:

<!-- cinch:reject contains="missing signature for double" -->
```cinch
double n = n + n

main: Int
main = if double 21 == 42 then 0 else 1
```

The message reads `cinch: 1:1: missing signature for double (in main.cinch)`. Write the signature directly above the equation so the checker can verify the body against what you intended.

# A complete program

<!-- cinch:run exit=0 -->
```cinch
add: Int -> Int -> Int
add x y = x + y

apply-twice: (Int -> Int) -> Int -> Int
apply-twice f x = f (f x)

fact: Nat -> Nat
fact n = if n == 0 then 1 else n * fact (n - 1)

main: Int
main =
  let add-three = add 3
      shifted = apply-twice add-three 4
  in if shifted == 10 && fact 5 == 120
     then 0
     else 1
```

`add: Int -> Int -> Int` takes two `Int` arguments one at a time. `apply-twice` takes a function `f` and applies it twice to `x`. `fact: Nat -> Nat` returns `1` at `0` and otherwise multiplies `n` by `fact (n - 1)`. Inside `main`, `add-three` partially applies `add 3`, `apply-twice add-three 4` evaluates to `10`, and `fact 5` evaluates to `120`, so the program exits 0.

# Application and partial application

Function application uses a space and binds tighter than every operator. `add 3 4` parses as `(add 3) 4`: `add 3` returns a function waiting for its second `Int`, which `let add-three = add 3` names and `add-three 4` completes.

Passing too many arguments or using a partial application where a value is expected is a type error. Using `add 1` as the body of `main: Int` fails with `type mismatch: expected (Int -> Int), got Int`, and `inc 1 2` where `inc: Int -> Int` fails with `cannot apply a value of type Int`.

# Lambdas

A lambda writes an anonymous function: `\x -> x + 1` adds one, and `\x y -> x + y` takes two arguments. Wrap an applied lambda in parentheses because its body extends as far right as possible:

Fragment:

```cinch
  (\x -> x + 1) 41
```

That expression evaluates to `42`, and lambdas can capture variables from enclosing scopes (`\y -> add base y`).

# Recursion and termination

Functions in Cinch are total by default: the compiler checks that every recursive function terminates. `fact` passes automatically because its recursive call operates on the structurally smaller argument `n - 1` and stops at `n == 0`.

Notice the subtraction check inside `fact`: subtraction on `Nat` requires evidence that the result is nonnegative. Because the `else` branch runs only when `n == 0` is false, the compiler knows `n >= 1` and accepts `n - 1`.

When termination depends on a non-structural measure (such as a shrinking difference `hi - lo`), annotate the definition with `#[decreases(hi - lo)]`. When a function is intentionally non-terminating (such as a server loop), mark it with `#[diverges]`; the marker stays on that definition without changing how callers are typed.

Local recursion uses `letrec`. Every binding in a `letrec` group requires its own signature, and recursive uses must appear under a lambda or `delay`:

Fragment:

```cinch
  letrec sum-to: Nat -> Nat -> Nat
         sum-to = \n acc -> if n == 0 then acc else sum-to (n - 1) (acc + n)
  in sum-to 10 0
```

That evaluates to `55`. Calling a `letrec` binding eagerly inside its own definition is rejected:

<!-- cinch:reject contains="unguarded recursion" -->
```cinch
main: Int
main =
  letrec f: Int
         f = f + 1
  in f
```

The compiler reports ``unguarded recursion; wrap the use in `delay` or a lambda``.

# Local definitions

`where` attaches private helpers to a single function equation. Unlike top-level declarations, `where` is used exclusively for function-local blocks:

Fragment:

```cinch
total: Nat -> Nat -> Nat
total price quantity = subtotal + fee
  where
    subtotal: Nat
    subtotal = price * quantity

    fee: Nat
    fee = 3
```

`total 4 5` evaluates to `23`. Give a local `where` helper its own signature when its literals must be `Nat`: an unannotated `fee = 3` defaults to `Int`, which fails to match `Nat` in the sum:

<!-- cinch:reject contains="type mismatch: expected Int, got Nat" -->
```cinch
total: Nat -> Nat -> Nat
total price quantity = subtotal + fee
  where
    subtotal = price * quantity
    fee = 3

main: Int
main = if total 4 5 == 23 then 0 else 1
```

That reports `type mismatch: expected Int, got Nat` on `fee`. Use `where` for helpers scoped to one equation, and `let` for bindings scoped to one expression.

# What the compiler enforces

- Every top-level equation requires a type signature above it.
- Functions take one argument per arrow; supplying too many arguments fails with `cannot apply a value of type ...`.
- Function bodies must match their declared return type.
- Omitted top-level `forall` quantifiers generalize left-to-right; explicit `forall` is required for higher-rank arguments like `(forall a. a -> a) -> Int`.
- Functions are total by default; non-structural termination uses `#[decreases(...)]`, and intentional infinite loops require `#[diverges]`.
- `letrec` bindings require signatures and guarded recursive calls (under a lambda or `delay`).
- `Nat` subtraction requires branch or refinement evidence that the result is nonnegative.

# Diagnostics you will meet

| Message | What produced it |
| --- | --- |
| `cinch: 1:1: missing signature for double (in main.cinch)` | a top-level equation with no signature |
| `cinch: 5:10: type mismatch: expected (Int -> Int), got Int (in main.cinch)` | `add 1` used where an `Int` is required |
| `cinch: 5:14: cannot apply a value of type Int (in main.cinch)` | `inc 1 2` where `inc: Int -> Int` |
| `cinch: 2:12: type mismatch: expected Int, got Bool (in main.cinch)` | `double: Int -> Bool` with body `n + n` |
| ``cinch: 4:10: unguarded recursion; wrap the use in `delay` or a lambda (in main.cinch)`` | `letrec f: Int; f = f + 1` |
| `cinch: 2:35: type mismatch: expected Int, got Nat (in main.cinch)` | an unannotated `where` helper defaulting to `Int` |

# Exercises

1. Write `compose: (b -> c) -> (a -> b) -> a -> c`, and make `main` verify that composing an increment with a doubling matches applying them in order.

<details><summary>Answer</summary>

`compose f g x = f (g x)`. With `inc n = n + 1` and `twice n = n * 2`, `compose twice inc 4` is `10`, so `main = if compose twice inc 4 == 10 then 0 else 1`.

</details>

2. Write `power: Nat -> Nat -> Nat` using only `*`, `==`, and `-`, and explain why the `if` test allows the subtraction.

<details><summary>Answer</summary>

`power base exponent = if exponent == 0 then 1 else base * power base (exponent - 1)`. Because the `else` branch runs only when `exponent /= 0`, the checker knows `exponent >= 1` and accepts `exponent - 1` as a `Nat`.

</details>

For the full arrow, quantifier, and effect-row grammar, see [types and kinds](../reference/04-types-and-kinds.md).

Next: [model data and handle every case](04-data-and-matching.md).
