# 22. Build a small order calculator

So far, each chapter has focused on one feature at a time. Here you combine them into a small two-module program: records for order data, a refinement to forbid zero-quantity lines, a typed error for rejected orders, `<-?` for clean error propagation, and an `[IO r]` entry point that prints results and sets the exit code. Keeping the business logic pure lets you test it independently of stdout or command-line flags.

Prerequisites: [modules](08-modules.md), [options, results, and validation](06-options-results-and-validation.md), [refinements](13-refinements-and-safe-operations.md), and [effects and IO](10-effects-and-io.md).

# The requirements

An order holds a list of lines, where each line has a `price` and a `quantity` (both `Nat`). A line with quantity `0` is invalid and rejects the entire order; a valid order sums `price * quantity` across all lines.

The entry point evaluates two sample orders (one valid, one invalid), prints one line per order, and exits `1` if any order was rejected:

```text
38
rejected: a line at price 8 has quantity zero
```

The total `38` is `7 * 2 + 8 * 3`.

# The data module

Put the types, refinement, error ADT, and pure calculation in `orders.cinch`:

<!-- cinch:project group=orders file=orders.cinch -->
```cinch
export Line, Order, OrderError, ZeroQuantity, line-total, order-total

data Line = {
  price: Nat,
  quantity: Nat,
}

data Order = {
  lines: List Line,
}

type Positive = { n: Nat | n > 0 }

data OrderError
  | ZeroQuantity Nat

positive: Nat -> Option Positive
positive n = case decide (n > 0) of
  Yes witness -> Some (Positive n witness)
  No _ -> None

line-total: Line -> Result OrderError Nat
line-total line = case positive line.quantity of
  None -> Err (ZeroQuantity line.price)
  Some quantity -> Ok (line.price * unrefine quantity)

total-of: List Line -> Result OrderError Nat
total-of lines = case lines of
  Nil -> Ok 0
  Cons line rest -> do
    subtotal <-? line-total line
    remaining <-? total-of rest
    Ok (subtotal + remaining)

order-total: Order -> Result OrderError Nat
order-total order = total-of order.lines
```

The `export` list defines the module's public boundary: `Line`, `Order`, `OrderError`, `ZeroQuantity`, `line-total`, and `order-total` are exported, while `Positive`, `positive`, and `total-of` stay private to `orders.cinch`. Inside `total-of`, `<-?` short-circuits `Err` directly without nested `case` blocks or extra constraints in the signature.

# The entry point

`main.cinch` keeps I/O and exit-code policy separate from the pure calculation:

<!-- cinch:project group=orders file=main.cinch exit=1 stdout="38\nrejected: a line at price 8 has quantity zero\n" -->
```cinch
import orders

sample: orders/Order
sample = orders/Order {
  lines = [
    orders/Line { price = 7, quantity = 2 },
    orders/Line { price = 8, quantity = 3 },
  ],
}

broken: orders/Order
broken = orders/Order {
  lines = [orders/Line { price = 8, quantity = 0 }],
}

report: orders/Order -> [IO r] Bool
report order = case orders/order-total order of
  Ok total -> do
    _ <- ioWrite (string-to-bytes (nat-to-string total))
    _ <- ioWrite (string-to-bytes "\n")
    True
  Err (orders/ZeroQuantity price) -> do
    _ <- ioWrite (string-to-bytes "rejected: a line at price ")
    _ <- ioWrite (string-to-bytes (nat-to-string price))
    _ <- ioWrite (string-to-bytes " has quantity zero\n")
    False

main: [IO r] Int
main = do
  good <- report sample
  bad <- report broken
  if good && bad then 0 else 1
```

Build and run both files together as one project:

```sh
cinch build main.cinch --out example && \
  ./example
```

`cinch build` resolves `import orders` to the sibling `orders.cinch` file automatically.

# Walk through the calculation

`report` calls `orders/order-total` and matches both variants of `Result OrderError Nat`. `Ok total` prints the sum and returns `True`; `Err (orders/ZeroQuantity price)` prints the offending line's price and returns `False`. Because `OrderError` is a closed ADT, adding a new error variant causes `report` to fail compilation until you handle the new case.

`main` carries `[IO r]` as the program's host boundary, which passes authority into `report` so `ioWrite` can write UTF-8 bytes to stdout. Returning `0` only when `good && bad` is `True` turns any order failure into exit status `1`.

# What the refinement buys

`line-total` validates `line.quantity` once via `positive` and receives a `Positive` value carrying erased evidence that `quantity > 0`. There is no redundant `if quantity == 0` check inside the multiplication path, and no caller can forge a `Positive` without passing `decide (n > 0)`.

# What the compiler enforces

- Only symbols named in `export` leave `orders.cinch`; omitting a constructor keeps it opaque to callers.
- `Positive` values require witness evidence extracted from `decide (n > 0)`.
- `case` matches on `OrderError` are checked for exhaustiveness across all exported variants.
- `ioWrite` requires `[IO r]` in `report`'s signature, supplied by the host boundary `main: [IO r] Int`.
- `cinch build main.cinch` resolves `import orders` from `orders.cinch` automatically.

# Diagnostics you will meet

Four failures you will hit while extending this project:

| You wrote | The compiler says |
| --- | --- |
| `Err (orders/ZeroQuantity price)` without exporting `ZeroQuantity` | `constructor ZeroQuantity is not exported by orders` |
| `Positive 0 (decide (0 > 0))` | ``the discharge `0 > 0` is disproved: no refined value can be constructed here (a failed check must not produce evidence)`` |
| `ioWrite` in a pure signature without `[IO r]` | `effect rows do not match` |
| `total n = positive n` returning `Positive` | `type mismatch: expected Option Positive, got Positive` |

# Extend it in stages

**Exercise 1.** Add `apply-discount: Nat -> Nat` that subtracts `5` without underflowing `0`, wire it into `order-total`, and predict the output.

<details><summary>Answer</summary>

Export `apply-discount` from `orders.cinch`:

```cinch
apply-discount: Nat -> Nat
apply-discount total = if 5 <= total then total - 5 else 0

order-total: Order -> Result OrderError Nat
order-total order = do
  total <-? total-of order.lines
  Ok (apply-discount total)
```

In `apply-discount`, the `if 5 <= total` condition gives `total - 5` the branch fact it needs to prove no underflow. Because `<-?` short-circuits on `Err`, `broken` never reaches `apply-discount`. The valid order prints `33` (`38 - 5`), and the second line still prints the rejection and exits `1`.

</details>

**Exercise 2.** Reject an empty order (`lines = []`) without rejecting the empty base case of `total-of`.

<details><summary>Answer</summary>

Add `| EmptyOrder` to `OrderError`, export it, and check `order.lines` at the entry to `order-total`:

```cinch
order-total: Order -> Result OrderError Nat
order-total order = case order.lines of
  Nil -> Err EmptyOrder
  Cons _ _ -> total-of order.lines
```

Leaving `total-of`'s `Nil -> Ok 0` untouched lets the recursion terminate cleanly on non-empty orders while rejecting empty input orders once at the boundary. Add an `Err orders/EmptyOrder` arm in `report` to handle it exhaustively.

</details>

**Exercise 3.** Read line pairs from command-line arguments instead of hardcoding `sample` and `broken`.

<details><summary>Answer</summary>

Import `effect/process` and call `process-args: [IO r] Result ProcessError (List String)` inside `main`. Match `Err ProcessInvalidArgument` at the input boundary, parse each argument string into a `Nat` with a distinct parse error before calling `orders/order-total`, and run with:

```sh
cinch run main.cinch -- 7 2 8 3
```

The `--` separates compiler flags from your program's arguments.

</details>

# Where to go next

The [compiler guide](../reference/00-guide.md) states the exact rules behind each construct in this chapter. The [library index](../library/00-index.md) lists all shipped modules and signatures, and the [support matrix](../reference/16-support-and-roadmap.md) tracks current support vs. planned features.
