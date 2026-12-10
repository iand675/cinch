# 2. Values, expressions, and layout

This chapter expands our one-line program to use multiple named values, arithmetic, comparisons, conditionals, and local `let` bindings. You also learn the indentation rule that decides where blocks begin and end. Run the commands in the same directory as `main.cinch`:

```sh
cinch check main.cinch
cinch run main.cinch
```

Prerequisites: [chapter 1](01-first-program.md) and `cinch` on `PATH`.

# Values have types

Every expression has one static type, and the expected type decides how a number literal is read. `42` is an `Int` where an `Int` is expected and a `Nat` where a `Nat` is expected. Both are arbitrary-precision mathematical integers, not fixed-width machine words, so values never overflow silently.

| Type | Values | Written as |
| --- | --- | --- |
| `Int` | signed integers | `42`, `0x1F`, `1_000`, `-7` |
| `Nat` | nonnegative integers | `42`, `(7: Nat)` |
| `Bool` | truth values | `True`, `False` |
| `Unit` | single empty value | `()` |
| `String` | UTF-8 text | `"hello"` |
| `Char` | one character | `'x'` |
| `(A, B)` | pair of `A` and `B` | `(True, 7)` |

A type annotation states the type of an expression without converting anything: `(7: Nat)` fixes `7` as a `Nat`. Explicit numeric conversions are functions covered in [chapter 7](07-numbers-text-and-bytes.md).

# Number literals

Decimal digits are the default. `0x` introduces hexadecimal, `_` separates digits for readability, and leading zeros change nothing:

| Literal | Value |
| --- | --- |
| `0x1F` | 31 |
| `1_000` | 1000 |
| `007` | 7 |

A leading `-` creates a negative literal such as `-7`. On `Int`, `/` truncates toward zero and `%` gives the remainder, so `100 / 7` is `14`, `100 % 7` is `2`, and `(-7) / 2` is `-3`.

Subtraction on `Nat` works differently. Because a `Nat` cannot be negative, the compiler requires proof that the result is nonnegative and rejects arguments that violate it:

```
cinch: 2:12: the obligation `1 <= 0` of this call is false: its arguments are known here and do not satisfy it (in main.cinch)
```

An `if` test or guard supplies that evidence, as [chapter 13](13-refinements-and-safe-operations.md) explains.

# Text literals

Double quotes delimit a `String`, and single quotes delimit a `Char`. String literals accept `\n` (newline), `\t` (tab), `\\` (backslash), `\"` (quote), and `\u{41}` (Unicode scalar by hex code point). `"a\nb"` has length 3, and `"\u{41}"` equals `"A"`.

These standard functions convert and measure text:

| Function | Type |
| --- | --- |
| `int-to-string` | `Int -> String` |
| `nat-to-string` | `Nat -> String` |
| `char-string` | `Char -> String` |
| `string-length` | `String -> Nat` |
| `string-concat` | `String -> String -> String` |

`int-to-string 42` returns `"42"`, `int-to-string (-42)` returns `"-42"`, and `string-length (int-to-string 1234)` is `4`. Formatting is always explicit, and `==` compares two values of the exact same type.

# A complete program

<!-- cinch:run exit=0 -->
```cinch
answer: Int
answer = 6 * 7

digits: String
digits = int-to-string answer

main: Int
main =
  let base = 40
      result = base + 2
      count = string-length digits
  in if result == answer && count == 2
     then 0
     else 1
```

`answer: Int` evaluates to `42`, and `digits: String` formats it as `"42"`. Inside `main: Int`, the `let` expression binds `base`, `result`, and `count` in order, then checks `result == answer && count == 2` and exits 0.

# Operators and fixity

Operators have declared precedence and associativity. Higher precedence binds tighter, and function application binds tighter than any operator.

| Precedence | Operators | Associativity |
| --- | --- | --- |
| 9 | `*`, `/`, `%` | left |
| 8 | `+`, `-` | left |
| 3 | `==`, `/=`, `<`, `<=`, `>`, `>=` | none |
| 2 | `&&` | right |
| 1 | `\|\|` | right |

Left associativity groups `10 - 3 - 2` as `(10 - 3) - 2`, or `5`. Precedence groups `2 + 3 * 4` as `2 + (3 * 4)`, or `14`. Function application binds tighter than operators, so `f 3 + 1` means `(f 3) + 1`.

Comparison operators are non-associative, so chaining them is a compile error:

<!-- cinch:reject contains="the non-associative operator `==` cannot be chained at precedence 3; add parentheses" -->
```cinch
main: Int
main = if 1 == 1 == True then 0 else 1
```

Write `1 == 1 && True` when you want two tests. Infix `&&` and `||` short-circuit (`False && x` and `True || x` skip `x`). If `spin` never returns, `if True || (spin 1 == 0) then 7 else 8` evaluates to `7`. By contrast, the prefix functions `(&&)` and `(||)` from `data/bool` are strict and evaluate both arguments.

Cinch also applies a tight punctuation rule to `-`, `/`, `:`, and `.`:
- `read-config` and `x-y` (tight `-`) are single kebab-case identifiers; put spaces around subtraction (`x - y`).
- `x: T` (tight `:` on the left) is a type annotation; spaced `x : xs` is list cons.
- `data/bool` (tight `/`) is module qualification; spaced `a / b` is division.
- `p.x` (tight `.` on the left) projects a record field; leading `.x` is a first-class lens.

See [lexical structure](../reference/02-lexical-structure.md) for the exact lexing rules.

# Conditionals

`if` requires a `Bool` condition and two branches of the same type. Writing `if 1 then 0 else 1` fails with `cinch: 2:11: integer literal cannot have type Bool (in main.cinch)`. Nest another `if` inside an `else` branch to chain conditions.

# let and in

`let` introduces immutable local bindings, and `in` begins the body that uses them. `=` binds a name rather than mutating a variable.

Fragment, in the body of `main`:

```cinch
  let base = 40
      result = base + 2
  in result
```

Each binding can refer to earlier bindings in the same group, while referring forward to a later binding fails with `unknown name`. Semicolons join bindings on one line (`let a = 3; b = a + 4 in b`), and an inner `let` may shadow an outer name within its body:

Fragment:

```cinch
  let x = 1 in let x = 2 in x
```

That evaluates to `2`, leaving the outer `x` untouched once the inner scope ends.

# Layout

Indentation is syntax. Top-level declarations start at column 1. Inside a function or expression, `let`, `letrec`, `of`, `do`, and local `where` open indented blocks whose column is set by their first item. Another item in the same column continues the block, and moving left ends it.

In the complete program above, the three `let` bindings align in the same column, so all three belong to that `let`. A continued expression sits further to the right:

Fragment:

```cinch
  if result == answer
     && count == 2
  then 0
  else 1
```

Misaligning items inside a block breaks the layout. Here `result` is indented fewer spaces than `base`, which closes the `let` block early before `in` appears:

<!-- cinch:reject contains="expected `in`" -->
```cinch
main: Int
main =
  let base = 40
    result = base + 2
  in if result == 42 then 0 else 1
```

The compiler rejects tab characters anywhere in indentation (`tabs are rejected in indentation`). Use spaces.

Comments start with `--` to the end of the line, or wrap nested regions with `{- ... -}` (`{- outer {- inner -} still a comment -}`).

# What the compiler enforces

- Every expression has one type, and literals adopt the expected type.
- `if` requires a `Bool` condition and matching branch types.
- `==` compares two values of the same type with no implicit coercions.
- Non-associative comparison operators cannot be chained without parentheses.
- A `let` binding cannot refer to a binding defined later in the same group.
- Indentation is significant, and tabs are rejected.

# Diagnostics you will meet

| Message | What produced it |
| --- | --- |
| `cinch: 2:11: integer literal cannot have type Bool (in main.cinch)` | `if 1 then 0 else 1` |
| ``cinch: 2:12: the obligation `1 <= 0` of this call is false: its arguments are known here and do not satisfy it (in main.cinch)`` | `(0: Nat) - 1` |
| ``cinch: main.cinch: 2:18: the non-associative operator `==` cannot be chained at precedence 3; add parentheses`` | `1 == 1 == True` |
| `cinch: main.cinch: 2:1: tabs are rejected in indentation` | a declaration indented with a tab |
| ``cinch: main.cinch: 4:4: expected `in` ...`` | a `let` binding indented left of the first binding |

# Exercises

1. Evaluate `let x = 5; y = x * 2 in y + x` by hand, then make `main` succeed only when the value is 15.

<details><summary>Answer</summary>

`y` is `10`, so `y + x` is `15`. Write `main = if (let x = 5; y = x * 2 in y + x) == 15 then 0 else 1`. Parentheses are required around the `let` expression because `==` binds looser than `let`.

</details>

2. Write a program that exits 0 only when `int-to-string 42` has two characters and `"a\nb"` has three.

<details><summary>Answer</summary>

`main = if string-length (int-to-string 42) == 2 && string-length "a\nb" == 3 then 0 else 1`. `string-length` counts characters, so `\n` counts as one character.

</details>

Next: [functions, types, and local definitions](03-functions.md).
