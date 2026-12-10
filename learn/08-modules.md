# 8. Split a program into modules

Modules group related declarations behind a public interface so you can change internal helpers without breaking callers. In Cinch, a file's path *is* its module name, so splitting code across files requires no boilerplate header. This chapter builds a three-file project, covers exports, imports, and nested modules, and shows how the compiler resolves libraries. Work in one directory with `main.cinch` as the entry file:

```sh
cinch check main.cinch
cinch run main.cinch
```

**Prerequisites.** [Chapter 3](03-functions.md) for signatures and application, and [chapter 5](05-recursion-and-collections.md) for `List` and `main: Int`.

# A module is a name and a surface

A file's module name comes from its path relative to the package root, with `.cinch` removed (`money.cinch` defines module `money`, and `data/bytes.cinch` defines `data/bytes`). Top-level declarations start at column 1, and an optional `export` list chooses which names other modules may see.

This three-file project lives in one directory. `money.cinch` exports two bindings while keeping `round-up` private:

<!-- cinch:project group=pricing file=money.cinch -->
```cinch
export zero, add-cents

zero: Nat
zero = 0

add-cents: Nat -> Nat -> Nat
add-cents a b = a + b

round-up: Nat -> Nat
round-up cents = add-cents cents 99
```

`orders.cinch` imports `money` and exports only `order-total`:

<!-- cinch:project group=pricing file=orders.cinch -->
```cinch
import money

export order-total

line-total: Nat -> Nat -> Nat
line-total price count = add-cents zero (price * count)

order-total: List (Nat, Nat) -> Nat
order-total lines = case lines of
  Nil -> zero
  Cons pair rest -> case pair of
    (price, count) -> add-cents (line-total price count) (order-total rest)
```

`main.cinch` imports both and qualifies calls with tight `/`:

<!-- cinch:project group=pricing file=main.cinch exit=0 -->
```cinch
import orders
import money as m

main: Int
main = if orders/order-total [(7, 2), (8, 3)] == 38 && m/zero == 0 then 0 else 1
```

`cinch run main.cinch` loads `orders.cinch` and `money.cinch` automatically from their imports and exits 0. You never pass helper filenames on the command line.

# Export lists

`export zero, add-cents` in `money.cinch` defines the module's public surface, leaving `round-up` private. `orders.cinch` exports only `order-total`, hiding `line-total` from external callers.

| Form | Effect |
| --- | --- |
| No `export` declaration | every declaration in the module is public |
| `export name, other` | only those names are public |
| `export module other` | re-exports the imported module `other`'s public names |
| `export name` plus private helpers | helpers stay callable locally and invisible outside |

# Imports

An `import` brings another module's public names into scope using four forms:

| Spelling | Names in scope |
| --- | --- |
| `import money` | `zero`, `add-cents`, and qualified `money/zero`, `money/add-cents` |
| `import money as m` | `m/zero`, `m/add-cents` only |
| `import money (zero)` | `zero` and `money/zero` only |
| `import money (zero as nothing)` | `nothing` (renaming the imported item locally) |

Tight `/` attaches on both sides with no spaces (`orders/order-total`, `m/zero`), keeping division (`a / b`) unambiguous.

Importing two modules that export the same bare name fails immediately at the import:

```text
cinch: the name `value` is imported from both alpha and beta: rename one (a selection like `import beta (value as ...)`) (in main.cinch)
```

Alias one module (`import beta as b`) or rename the colliding item (`import beta (value as beta-value)`). Import order never silently shadows a name.

# Where the compiler looks for a module

`import data/bytes` resolves straight to `data/bytes.cinch` relative to your source root or installed packages:

1. A nested `module` declared inside the current file (checked before external files).
2. A file at `<module-path>.cinch` relative to the package or entry directory.
3. Installed packages in `vendor/` and the standard library package.

The compiler skips `.git`, `target`, `build`, and `node_modules` when scanning source directories.

Modules inside the *same* package may import each other mutually: two sibling modules can refer to each other's types and functions without separate interface stub files. Cycles *across different packages* are rejected because each package builds against sealed dependencies.

# One file, several modules

You can nest sub-modules inside a file using `module name` followed by an indented block (with no `where`). A nested module inherits the enclosing scope, while the outer module reaches its exports with `helper/doubled` or `import helper`:

<!-- cinch:run exit=0 -->
```cinch
module helper
  export doubled

  doubled: Nat -> Nat
  doubled n = n * 2

import helper

main: Int
main = if helper/doubled 21 == 42 then 0 else 1
```

Without `import helper`, `helper/doubled` still works directly while bare `doubled` stays encapsulated inside `helper`. Nested modules work well for grouping helpers before splitting them into separate files such as `helper.cinch`.

# The implicit prelude and explicit libraries

Every module sees `prelude` automatically, which is why `Nat`, `List`, `main`, and `string-to-bytes` work without imports. Other standard modules stay explicit so names stay predictable: `category/foldable`, `data/non-zero`, `data/non-empty`, and `text/show` all require an `import` when you use their signatures or constructors.

Standard library modules ship in the toolchain's `cinch/stdlib` package and resolve offline on demand (for example `import data/rational`, `import text/json`, or `import crypto/aes`), checked against their compiled `.cpk` interface archives. Browse all modules in the [stdlib reference](../library/00-index.md).

# What the compiler enforces

- **The export list is the surface.** Unexported names behave as unknown names to importers.
- **Module names match file paths.** `data/bytes.cinch` is `data/bytes`, and nested modules cannot collide with sibling filenames.
- **Imports must resolve uniquely.** Conflicting bare names from two imports require an alias or rename.
- **Cross-package cycles are rejected.** Mutually recursive imports work inside a single package, not across package boundaries.
- **Entry point type is fixed.** `main: Int` returns an exit code, and `main: [IO r] Int` grants host I/O ([chapter 10](10-effects-and-io.md)).

# Diagnostics you will meet

Importing a file that does not exist reports the missing path:

<!-- cinch:reject contains="missing.cinch" -->
```cinch
import missing

main: Int
main = 0
```

Calling a private binding from outside its module reports an unknown qualified name:

<!-- cinch:reject contains="unknown name pricing/internal-fee" -->
```cinch
module pricing
  export subtotal

  subtotal: Nat -> Nat -> Nat
  subtotal price count = price * count

  internal-fee: Nat
  internal-fee = 2

import pricing

main: Int
main = if pricing/internal-fee == 2 then 0 else 1
```

Both an unexported name and a misspelled name produce `unknown name`: add the symbol to `export`, fix the import, or check the spelling.

# Exercises

### Exercise 1

`money.cinch` exports `zero` and `add-cents`. Add `with-fee`, which adds a two-cent fee, without exposing the fee constant.

<details><summary>Answer</summary>

Add `with-fee` to `export` while keeping `fee` private at column 1 of `money.cinch`:

```cinch
export zero, add-cents, with-fee

zero: Nat
zero = 0

add-cents: Nat -> Nat -> Nat
add-cents a b = a + b

fee: Nat
fee = 2

with-fee: Nat -> Nat
with-fee amount = add-cents amount fee
```

Callers can invoke `money/with-fee` while `money/fee` remains an unknown name outside `money.cinch`.

</details>

### Exercise 2

`orders.cinch` exports only `order-total`, and a caller needs the subtotal for a single `(price, count)` line. Decide whether to export `line-total` directly or add a new public wrapper, and write your chosen surface.

<details><summary>Answer</summary>

Exporting `line-total` locks callers onto a two-argument internal helper that might later need tax or discount inputs. Adding a dedicated wrapper keeps `line-total` private:

```cinch
export order-total, line-summary

line-summary: (Nat, Nat) -> Nat
line-summary pair = case pair of
  (price, count) -> line-total price count
```

Keeping `line-total` unexported lets you refactor `orders.cinch` freely without breaking callers.

</details>

[Chapter 9](09-signatures-and-instances.md) builds reusable interfaces across types using `signature`, `instance`, and parameterized modules.
