# 4. Model data and handle every case

A `data` declaration introduces a new type: either a sum of distinct variants or a record with named fields. `case` inspects a value and forces you to handle every variant. This chapter builds a small pricing program with records, variants, nested patterns, functional updates, and exhaustive checks:

```sh
cinch check main.cinch
cinch run main.cinch
```

Prerequisites: [chapter 1](01-first-program.md), [chapter 2](02-values-and-layout.md), and [chapter 3](03-functions.md).

# A complete program

<!-- cinch:run exit=0 -->
```cinch
data Item = { price: Nat, quantity: Nat }

data Delivery
  | Collect
  | Ship Nat
  | Express Nat

fee: Delivery -> Nat
fee method = case method of
  Collect -> 0
  Ship distance -> distance * 2
  Express distance -> 5 + distance * 3

total: Item -> Delivery -> Nat
total item method = item.price * item.quantity + fee method

main: Int
main =
  if total (Item { price = 7, quantity = 3 }) (Express 2) == 32
  then 0
  else 1
```

`data Item = { price: Nat, quantity: Nat }` declares a record type with two `Nat` fields. `data Delivery` declares three constructors: `Collect`, `Ship Nat`, and `Express Nat`. `fee` matches on `Delivery`, `total` projects `item.price` and `item.quantity` and adds `fee method`, and `main` exits 0 because `7 * 3 + (5 + 2 * 3)` equals `32`.

# data declarations

A variant `data` declaration lists each constructor after `|`:

| Line | Meaning |
| --- | --- |
| `data Delivery` | opens the declaration and names the type |
| `\| Collect` | a constructor with no fields |
| `\| Ship Nat` | a constructor holding one `Nat` |
| `\| Express Nat` | a second constructor holding one `Nat` |

Constructors start with an uppercase letter and apply like functions: `Ship 4` builds a `Delivery`. A constructor can hold multiple positional fields, such as `data Span | Line Nat Nat`, which builds a `Span` from two `Nat` values.

# case and patterns

`case` inspects a value and runs the matching branch:

Fragment, from `fee` above:

```cinch
  case method of
    Collect -> 0
    Ship distance -> distance * 2
    Express distance -> 5 + distance * 3
```

All branches align in the same column under `of` and must return the same type. Indenting one branch further than the others causes the parser to read it as a continuation of the previous branch (`expected ';' or '}' in the alternative block`).

Patterns also destructure pairs in `case` (`case pair of (left, right) -> left + right`) and in `let` (`let (flag, count) = (True, 7) in count`).

# Records

A `data Name = { ... }` declaration defines a record whose implicit constructor shares the type name (or write `data Span = MkSpan { line: Nat, col: Nat }` to choose a different constructor name).

Construction names every field in any order, and the compiler rejects missing or unknown fields:

| Message | What produced it |
| --- | --- |
| `cinch: 6:12: record construction is missing field quantity (in main.cinch)` | `Item { price = 7 }` |
| `cinch: 5:30: unknown record field tax on Item (in main.cinch)` | a field name the record does not declare |

Read a field directly with dot projection: `item.price`.

Record patterns support field punning (`Item { price, quantity }`) and wildcard matching (`..`) when you only care about specific fields:

Fragment:

```cinch
  case item of
    Item { quantity = 0, .. } -> True
    Item { quantity = _, .. } -> False
```

Omitting fields *without* `..` is still rejected so you never forget a field unintentionally.

To update fields without mutating anything, spread an existing value with `..`:

Fragment:

```cinch
reprice: Item -> Nat -> Item
reprice item newprice = Item { ..item, price = newprice }
```

This shorthand also supports nested paths (`Order { ..order, customer.address.city = "Portland" }`). When you want to pass a field accessor as a value, a leading dot like `.price` builds a first-class lens from the `optic` module usable with `get`, `set`, and `over`.

# Nested patterns

Patterns nest directly inside constructors without extra `case` expressions:

<!-- cinch:run exit=0 -->
```cinch
data Box
  | Empty
  | Held Box

weight: Box -> Nat
weight box = case box of
  Empty -> 1
  Held Empty -> 11
  Held (Held inner) -> 21

main: Int
main = if weight (Held (Held Empty)) == 21 then 0 else 1
```

`Held Empty` matches a `Held` wrapping `Empty`, and `Held (Held inner)` matches two layers deep. Record patterns nest the same way (`Held (Item { price = 0, .. })`).

# Coverage

The compiler requires every constructor to be covered. Dropping `Collect` from `fee` fails compilation:

<!-- cinch:reject contains="non-exhaustive patterns: constructor Collect is not covered" -->
```cinch
data Delivery
  | Collect
  | Ship Nat

fee: Delivery -> Nat
fee method = case method of
  Ship distance -> distance * 2

main: Int
main = if fee (Ship 4) == 8 then 0 else 1
```

Adding a constructor to a `data` declaration immediately flags every `case` in your codebase that forgets to handle it.

Guarded branches (`| cond`) do not count toward coverage because their guard can evaluate to `False`. Always follow a guarded branch with an unguarded fallback:

<!-- cinch:reject contains="non-exhaustive patterns: constructor Small is not covered by an unguarded row" -->
```cinch
data Size
  | Small Nat
  | Huge

band: Size -> Nat
band size = case size of
  Small n | n > 100 -> 3
  Huge -> 2

main: Int
main = if band (Small 5) == 1 then 0 else 1
```

Adding `Small _ -> 1` before `Huge -> 2` covers the remaining `Small` values.

# Order, wildcards, and equations

Branches are tested top to bottom, and the first match wins. Putting `_ -> 1` before `Collect -> 0` makes `Collect` unreachable, so always put catch-all `_` patterns last.

Use `whole@pattern` to bind both the whole value and its inner fields (`whole@(Ship distance) -> ...`). Functions can also match directly in top-level equations instead of writing `case`:

Fragment:

```cinch
delivery-cost: Delivery -> Nat
delivery-cost Collect = 0
delivery-cost (Ship distance) = distance * 2
delivery-cost (Express distance) = 5 + distance * 3
```

Wrap multi-word constructor patterns in parentheses (`(Ship distance)`). Each variable may appear only once per pattern (`(n, n)` is rejected), and constructor patterns must supply the exact number of fields (`Ship a b` is rejected).

# What the compiler enforces

- `case` and pattern equations cover every constructor with at least one unguarded branch.
- Every branch returns the same type, matching the function signature.
- Record construction and record patterns without `..` name every declared field.
- Patterns bind each variable once and match each constructor's arity.
- Branches execute in source order, with earlier branches shadowing later ones.

# Diagnostics you will meet

| Message | What produced it |
| --- | --- |
| `cinch: 6:14: non-exhaustive patterns: constructor Collect is not covered (in main.cinch)` | a `case` on `Delivery` missing `Collect` |
| ``cinch: 6:13: non-exhaustive patterns: constructor Small is not covered by an unguarded row ... (in main.cinch)`` | a guarded `Small n` branch with no unguarded fallback |
| `cinch: 6:12: record construction is missing field quantity (in main.cinch)` | `Item { price = 7 }` |
| `cinch: 7:3: record pattern is missing field price (in main.cinch)` | `Item { quantity = n }` without `..` |
| `cinch: 5:30: unknown record field tax on Item (in main.cinch)` | naming an undeclared record field |
| `cinch: 3:9: variable n is bound twice in the same pattern (in main.cinch)` | `(n, n)` |
| `cinch: 8:3: constructor Ship expects 1 field patterns, got 2 (in main.cinch)` | `Ship a b` for one-field `Ship` |

# Exercises

1. Add `| Drone Nat` to `Delivery`, charge `9 + distance * 4` for it, and explain what `cinch check` reports if you add the constructor without updating `fee`.

<details><summary>Answer</summary>

Add `| Drone Nat` to `data Delivery` and `Drone distance -> 9 + distance * 4` to `fee`. Without the new branch, `cinch check` reports `non-exhaustive patterns: constructor Drone is not covered`, catching the missing case at compile time.

</details>

2. Rewrite `total` using a `case` pattern `Item { price = p, quantity = q }`, and explain why the body no longer references `item`.

<details><summary>Answer</summary>

`total item method = case item of Item { price = p, quantity = q } -> p * q + fee method`. The pattern binds `p` and `q` directly, so `item` is only inspected once at the `case` header.

</details>

Next: [recursion, lists, and maps](05-recursion-and-collections.md).
