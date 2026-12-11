# 7. Numbers, text, and bytes

Three number families and three text types cover most values that cross a program boundary, and choosing the right one prevents silent overflow, broken characters, and rejected conversions. This chapter explains each type's overflow policy, checked conversions, UTF-8 encoding, and decimal formatting. Run the examples in `main.cinch`:

```sh
cinch check main.cinch
cinch run main.cinch
```

**Prerequisites.** [Chapter 5](05-recursion-and-collections.md) for `Nat` and `Dec` obligations, and [chapter 6](06-options-results-and-validation.md) for `Option`, since narrowing or decoding conversions return `Option`.

# Three number families

| Family | Types | Width | Overflow |
| --- | --- | --- | --- |
| Mathematical | `Nat`, `Int` | grows with the value | none, bounded by process memory |
| Machine integer | `U8`, `U16`, `U32`, `U64`, `I8`, `I16`, `I32`, `I64` | fixed per type | never implicit; chosen by function name |
| Target-sized | `Usize`, `Isize` | target pointer width | never implicit; chosen by function name |

`Nat` and `Int` are arbitrary-precision integers, so `Nat` subtraction requires `b <= a` evidence while `Int` subtraction needs none. Fixed-width machine types expose their bounds in `data/machine`:

| Type | `min-bound-` | `max-bound-` |
| --- | --- | --- |
| `U8`, `U16` | `0` | `255`, `65535` |
| `U32`, `U64` | `0` | `4294967295`, `18446744073709551615` |
| `I8`, `I16` | `-128`, `-32768` | `127`, `32767` |
| `I32`, `I64` | `-2147483648`, `-9223372036854775808` | `2147483647`, `9223372036854775807` |

Constants such as `min-bound-u8` and `max-bound-i64` carry refined values in their types, so `nat-from-i64 max-bound-i64` satisfies its range check automatically.

# Overflow policy is in the operation name

Machine integers have no `Add` instance because a single `+` operator cannot state whether overflow should wrap, clamp, or fail. Instead, every arithmetic operation names its policy explicitly:

Fragment:

```cinch
wrapped: U8
wrapped = wrapping-add-u8 255 1

clamped: U8
clamped = saturating-add-u8 255 1

checked: Option U8
checked = checked-add-u8 255 1
```

`checked-add-u8: U8 -> U8 -> Option U8` returns `None` on overflow. `wrapping-add-u8 255 1` wraps to `0`, and `saturating-add-u8 255 1` clamps at `255`. The same `checked-`, `saturating-`, and `wrapping-` prefixes exist across addition, subtraction, multiplication, division, remainder, and shifts (`checked-add-i32`, `saturating-mul-u16`, `wrapping-sub-u64`).

# Conversions have names, and each states what it needs

Conversions between `Nat`, `Int`, and machine widths either require preconditions with `=>` or return `Option`. Result refinements such as `{ x: Int | x == n }` attach a compile-time equality or range fact directly to the returned value:

| Name | Signature | Note |
| --- | --- | --- |
| `nat-to-int` | `(n: Nat) -> { x: Int \| x == n }` | every `Nat` fits in `Int` |
| `nat-from-int` | `(0 <= x) => (x: Int) -> { n: Nat \| n == x }` | requires non-negativity |
| `nat-to-i64` | `(n <= 9223372036854775807) => (n: Nat) -> { x: I64 \| x == n }` | requires `I64` max bound |
| `nat-from-i64` | `(0 <= x) => (x: I64) -> { n: Nat \| n == x }` | requires non-negativity |
| `int-to-i64` | `(-9223372036854775808 <= x, x <= 9223372036854775807) => (x: Int) -> { r: I64 \| r == x }` | requires both `I64` bounds |
| `int-from-i64` | `(x: I64) -> { r: Int \| r == x }` | always succeeds |
| `checked-nat-to-i64`, `checked-nat-from-i64`, `checked-int-to-i64` | `Option` result | `None` outside the range |

Between machine widths, widening conversions preserve value and range. For example `u8-to-i64: (x: U8) -> { r: I64 | InRange 0 255 r && r == x }`. Narrowing conversions offer `checked-`, `saturating-`, and `wrapping-` variants, such as `checked-i64-to-u8: I64 -> Option U8`.

A type annotation is not a conversion: `(x: U8)` asserts that `x` already has type `U8`, whereas `checked-i64-to-u8 x` tests whether an `I64` fits.

# Text is String, bytes are Bytes, names are Symbol

`String` holds valid Unicode scalar text, `Bytes` holds arbitrary raw bytes, and `Symbol` holds interned identifiers compared by pointer equality and ordered lexicographically:

| Name | Module | Signature |
| --- | --- | --- |
| `string-to-bytes` | `data/string` | `String -> Bytes` |
| `string-from-bytes` | `data/string` | `Bytes -> Option String` |
| `string-length`, `string-byte-length` | `data/string` | character count, UTF-8 byte count |
| `string-char-at`, `string-slice` | `data/string` | `Option Char` at index, substring |
| `string-concat`, `string-concat-all` | `data/string` | join pair or list of strings |
| `string-repeat`, `pack`, `unpack` | `data/string` | repetition, `List Char` conversions |
| `string-compare` | `data/string` | `String -> String -> I64` |
| `intern`, `sym-name` | `data/symbol` | `String -> Symbol`, `Symbol -> String` |

`string-from-bytes` returns `Option String` because arbitrary byte buffers are not guaranteed to be valid UTF-8. `string-length` counts characters while `string-byte-length` counts UTF-8 bytes.

A `Symbol` literal starts with a single apostrophe and no closing quote (`'answer`), whereas a `Char` literal closes its quote (`'a'`). Because equal symbols share one interned cell, `'answer == intern "answer"` evaluates to `True`.

# Construct bytes and index them with their refinements

Byte indexing operations require bounds proofs in their types, and `bytes-new` supplies a length refinement (`{ out: Bytes | bytes-len out == n }`) on the buffer it allocates:

| Name | Signature |
| --- | --- |
| `bytes-new` | `(n: Nat) -> { out: Bytes \| bytes-len out == n }` |
| `bytes-len` | `Bytes -> InRange 0 9223372036854775807 Nat` |
| `bytes-get` | `(i < bytes-len b) => (b: Bytes) -> (i: Nat) -> InRange 0 255 Nat` |
| `bytes-set` | `(i < bytes-len b) => (b: Bytes) -> (i: Nat) -> InRange 0 255 Nat -> Unit` |
| `bytes-from-list`, `bytes-from-u8s` | `List (InRange 0 255 Nat) -> Bytes`, `List U8 -> Bytes` |
| `bytes-copy-range` | `(di + n <= bytes-len dst, si + n <= bytes-len src) => ... -> Unit` |
| `bytes-compare`, `sha256-bytes` | raw byte comparison, SHA-256 digest |

`bytes-get` returns a byte refined to `0..255`, and `bytes-set` requires the same refinement:

<!-- cinch:run exit=0 -->
```cinch
text: String
text = "Cinch"

encoded: Bytes
encoded = string-to-bytes text

built: Bytes
built = bytes-from-list [67, 105, 110, 99, 104]

first-byte: Option Nat
first-byte = case decide (0 < bytes-len encoded) of
  Yes evidence -> Some (bytes-get encoded 0)
  No _ -> None

pair: Bytes
pair =
  let buf = bytes-new 2
      first = bytes-set buf 0 65
      second = bytes-set buf 1 66
  in buf

symbol: Symbol
symbol = intern text

renamed: String
renamed = sym-name symbol

main: Int
main =
  if string-length text == 5
    && string-byte-length text == 5
    && bytes-len encoded == 5
    && encoded == built
    && bytes-len pair == 2
    && renamed == "Cinch"
    then case first-byte of
      None -> 1
      Some value -> if value == 67 then 0 else 2
    else 3
```

`first-byte` proves `0 < bytes-len encoded` using `decide`. `pair` needs no extra check because `bytes-new 2` guarantees `bytes-len buf == 2`, which covers indices `0` and `1`.

# Decimal formatting

`text/show` defines decimal formatting and the `Show` signature, while `prelude` re-exports concrete formatters such as `nat-to-string: Nat -> String`, `int-to-string: Int -> String`, and `char-string: Char -> String`.

Import `text/show` when you want the generic `show: Show a => a -> String` method (plus helpers like `nat-digit-count`, `pow10`, and `nat-digits-into`). `int-to-string` formats arbitrarily large `Int` values without `I64` overflow, and `show 'answer` prints `"'answer"`.

# The complete program

<!-- cinch:run exit=0 -->
```cinch
import text/show

price: Nat
price = 1234

wide: Int
wide = nat-to-int price

narrowed: Option I64
narrowed = checked-nat-to-i64 price

underflowed: Option Nat
underflowed = checked-sub price 5000

applied: Option U8
applied = checked-add-u8 200 100

clamped: U8
clamped = saturating-add-u8 200 100

rendered: String
rendered = nat-to-string price

encoded: Bytes
encoded = string-to-bytes rendered

decoded: Option String
decoded = string-from-bytes encoded

label: Symbol
label = intern rendered

main: Int
main =
  if wide == 1234
    && clamped == 255
    && is-none applied
    && is-none underflowed
    && from-option 0 narrowed == 1234
    && from-option "" decoded == rendered
    && int-to-string wide == rendered
    && sym-name label == rendered
    && string-length rendered == 4
    && bytes-len encoded == 4
    then 0
    else 1
```

`wide` widens `price` without a precondition, `narrowed` checks whether `price` fits in `I64`, `underflowed` and `applied` return `None` instead of wrapping, `clamped` saturates to `255`, and `main` verifies every round trip.

# What the compiler enforces

- **Explicit machine overflow policies.** Machine types have no `Add` instance; call `checked-`, `saturating-`, or `wrapping-` operations directly.
- **Preconditions on lossy or indexed operations.** `nat-from-int x` requires `0 <= x`, `int-to-i64 x` requires both `I64` bounds, and `bytes-get b i` requires `i < bytes-len b`.
- **Range-checked literals.** `bytes-set b 0 300` fails at compile time because `300` is outside `0..255`.
- **Fallible UTF-8 decoding.** `string-from-bytes` returns `Option String` so invalid byte sequences cannot be treated as text silently.
- **Pointer-equality `Symbol`.** Equal symbols share a single interned cell.

# Diagnostics you will meet

Converting `Int` to `Nat` without proving non-negativity prints the missing obligation:

```text
cinch: 2:12: the obligation `0 <= x` needs `Dec` evidence or a branch fact at this use ...: no evidence for `0 <= x` is in scope here (in main.cinch)
```

Indexing `Bytes` without bounds evidence names `data/bytes/bytes-len`:

```text
cinch: 2:16: the obligation `0 < (data/bytes/bytes-len b)` needs `Dec` evidence or a branch fact at this use ...: no evidence for `0 < (data/bytes/bytes-len b)` is in scope here (in main.cinch)
```

Passing an out-of-range byte literal fails directly on the predicate:

```text
cinch: 2:29: integer literal 300 is not a InRange 0 255 Nat: its predicate `(0 <= 300 && 300 <= 255)` is false (a refined value needs its predicate to hold) (in main.cinch)
```

A known out-of-range literal in a conversion fails the obligation (`99999999999999999999 <= 9223372036854775807`), and using `string-from-bytes` without matching reports `type mismatch: expected Option String, got String`.

# Exercises

### Exercise 1

Write `byte-at: Bytes -> Nat -> Option Nat` returning `None` when the index is out of bounds, and `first-letter: Bytes -> Option Char` returning the first decoded character.

<details><summary>Answer</summary>

```cinch
byte-at: Bytes -> Nat -> Option Nat
byte-at b i =
  if i < bytes-len b then Some (bytes-get b i) else None

first-letter: Bytes -> Option Char
first-letter b = case string-from-bytes b of
  None -> None
  Some text -> string-char-at text 0
```

`if i < bytes-len b` discharges the bounds check for `bytes-get`, and `string-from-bytes` validates UTF-8 before `string-char-at text 0` reads the first scalar value.

</details>

### Exercise 2

Write `count-to: Nat -> Option String` that returns the decimal text of a `U8`-sized value or `None` when it does not fit, and `sum-bytes: List U8 -> Option U8` that adds bytes using checked overflow.

<details><summary>Answer</summary>

```cinch
count-to: Nat -> Option String
count-to n = case checked-nat-to-i64 n of
  None -> None
  Some value -> case checked-i64-to-u8 value of
    None -> None
    Some byte -> Some (nat-to-string (nat-from-i64 (u8-to-i64 byte)))

sum-bytes: List U8 -> Option U8
sum-bytes xs = case xs of
  Nil -> Some 0
  Cons first rest -> add-rest first rest

add-rest: U8 -> List U8 -> Option U8
add-rest acc rest = case rest of
  Nil -> Some acc
  Cons y ys -> case checked-add-u8 acc y of
    None -> None
    Some sum -> add-rest sum ys
```

`u8-to-i64` preserves the `0..255` range refinement so `nat-from-i64` checks cleanly, and `sum-bytes` returns `None` on the first overflow.

</details>

[Chapter 8](08-modules.md) splits a program across files: path-derived module names, export lists, imports, and standard library resolution.
