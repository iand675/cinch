# Modules, signatures, instances, and packages

In Cinch, a file's path relative to the package source root defines its module name (`data/list.cinch` is `data/list`), so ordinary files start directly with imports and declarations. The module checker enforces unambiguous name resolution, global type-class coherence, and checked binary interfaces across module and package boundaries.

Build artifacts and incremental rechecking are covered in [artifacts and incremental compilation](18-artifacts-and-incremental.md); manifests, lockfiles, and registry workflows are in [packages, manifests, and the registry](29-package-management.md).

# Module headers

Non-parameterized source files omit a `module` header and place top-level declarations at column 1 (or wrap the file in explicit `{ decl ; decl }` braces). File-level inner attributes (`#![...]`, such as `#![safe]`) sit at the very top of the file before imports and declarations.

Nested modules use `module name` followed by an indented block (or `{ ... }`), creating `parent/child` namespaces to arbitrary depth. Nested modules inherit the enclosing module's imports, types, values, instances, and fixities, while keeping their own definitions hidden from the parent until qualified (`math/clamp`), imported (`import math`), or re-exported (`export module math`):

<!-- cinch:run exit=0 -->
```cinch
base: Int
base = 40

module helpers
  export doubled

  doubled: Int -> Int
  doubled x = x + x

  hidden-add: Int -> Int
  hidden-add x = x + base

main: Int
main = if helpers/doubled 21 == 42 then 0 else 1
```

Declaring a nested `module word` inside `bytes.cinch` alongside a sibling file `bytes/word.cinch` is a compile error because both map to the same canonical module path.

## Module parameters

A module may declare parameters in its header so callers can instantiate it with different dictionaries or configuration values. A parameterized root file writes `module (S: Stepper)` at the top of the file (keeping its file-derived module name); a nested module writes `module tally (S: Stepper)`.

Instantiation occurs at the `import` site, passing arguments in parentheses before `as`:

<!-- cinch:project group=modules-params file=main.cinch exit=0 stdout="20" -->
```cinch
import api
import tally (step-up) as up
import tally (step-down) as down

main: [IO r] Int
main = do
  ioWrite (string-to-bytes (string-concat (int-to-string (up/bump 1)) (int-to-string (down/bump 1))))
  0
```

<!-- cinch:project group=modules-params file=api.cinch -->
```cinch
signature Stepper
  step: Int -> Int

named instance step-up: Stepper
  step x = x + 1

named instance step-down: Stepper
  step x = x - 1
```

<!-- cinch:project group=modules-params file=tally.cinch -->
```cinch
module (S: Stepper)
import api

bump: Int -> Int
bump x = step x
```

`up` and `down` are distinct instantiations of `tally`, each closed over a different `Stepper` dictionary. Value parameters work the same way: `module (k: Int)` can be instantiated with a literal (`import add-k (1) as by-lit`) or an in-scope binding (`import add-k (base) as by-name`). Parameter signatures are recorded in the module's checked interface. Entry modules declaring `main` cannot take module parameters.

# Import forms

| Form | Effect |
| --- | --- |
| `import mod` | Loads `mod` and brings all exported names into scope unqualified. |
| `import mod (a, b)` | Loads `mod` and brings only `a` and `b` into scope unqualified. |
| `import mod (a as b)` | Loads `mod` and binds `a` locally under the name `b`. |
| `import mod hiding (a, b)` | Loads `mod` and brings all exported names into scope except `a` and `b` (excluded both bare and as `mod/a`). |
| `import mod as m` | Loads `mod` for qualified access only (`m/a`). |
| `import mod (arg) as m` | Instantiates parameterized module `mod` locally under `m`. |
| `use meta mod [(args)]` | Imports compile-time `meta` rules and tables; see [relational metaprogramming](14-staging-and-macros.md). |
| `#[when(...)] import mod` | Conditionally includes the import for matching targets; see [conditional imports and declarations](#conditional-imports-and-declarations). |

Every unconditional `import` loads the target module; selection and `hiding` clauses only control which names enter unqualified scope. An import may either select or hide, never both. Hiding a name that `mod` does not export fails (`` `mod` has no member `missing` to hide ``), catching typos early. Hiding an operator also excludes its fixity declaration.

Selective, qualified, and renaming imports:

<!-- cinch:project group=modules-two file=main.cinch exit=0 stdout="hello, world" -->
```cinch
import greeting (greet)

main: [IO r] Int
main = do
  ioWrite (string-to-bytes (greet "world"))
  0
```

<!-- cinch:project group=modules-two file=greeting.cinch -->
```cinch
export greet

greet: String -> String
greet name = string-concat "hello, " name
```

<!-- cinch:project group=modules-qualified file=main.cinch exit=0 -->
```cinch
import greeting as g

main: Int
main = if g/greet "x" == "hello, x" then 0 else 1
```

<!-- cinch:project group=modules-qualified file=greeting.cinch -->
```cinch
export greet

greet: String -> String
greet name = string-concat "hello, " name
```

<!-- cinch:project group=modules-rename file=main.cinch exit=0 -->
```cinch
import greeting (greet as hail)

main: Int
main = if hail "x" == "hello, x" then 0 else 1
```

<!-- cinch:project group=modules-rename file=greeting.cinch -->
```cinch
export greet

greet: String -> String
greet name = string-concat "hello, " name
```

## Module resolution

When resolving `import path/to/mod`, the loader searches in order and stops at the first match:

1. A nested `module` already in scope in the current file.
2. A relative `.cinch` file under the package source root (`path/to/mod.cinch`).
3. A dependency package installed under `vendor/` (matching its `.cinchpkg` manifest).
4. The toolchain's `cinch/stdlib` package (overridable via `CINCH_STDLIB`), resolved on demand with its transitive interface closure.

Missing and ambiguous modules produce distinct errors:

```text
cinch: module thing is imported, but thing.cinch does not exist in this package or dependencies
cinch: module data/bytes/word is defined both in data/bytes/word.cinch and as a nested module in data/bytes.cinch
```

# Conditional imports and declarations

Target conditions use `#[when(...)]` attributes before imports and declarations. Both evaluate against the active `--target` profile using the same condition atoms as `prim` bodies (such as `os`, `arch`, and boolean combinators; see [target conditions](15-ffi-layout-and-attributes.md#target-conditions)). Multiple `#[when(...)]` attributes on one item form a conjunction.

```cinch
#[when(os = "darwin")]
import prim/sys/darwin

#[when(os = "linux")]
import prim/sys/linux

#[when(arch = "aarch64", not(os = "windows"))]
import data/machine
```

On a declaration, attach `#[when(...)]` directly above the signature and equation:

```cinch
#[when(os = "darwin")]
sys-errno: I64
#[when(os = "darwin")]
sys-errno = 2
```

## Inactive items

When a `#[when(...)]` attribute evaluates to false for the active target, the annotated item is completely absent:

- An inactive import introduces no names, adds no module dependency, triggers no file lookup, and is omitted from the checked interface. Referencing one of its names fails with an ordinary unknown-name error.
- An inactive declaration is omitted from exports, checked interfaces, and code generation.

When the condition holds, the item behaves identically to its unconditional form. Checked interfaces record only the active target's surface.

## Conditional re-exports

`export module a` and `export a/name` inherit the condition of the import they reference. If the underlying import is inactive on the current target, the re-export drops silently rather than failing as an unimported module. Platform facades such as `prim/sys` use this pattern to expose a uniform surface across targets:

<!-- cinch:project group=modules-conditional file=main.cinch exit=0 -->
```cinch
import platform (word)

main: Int
main = if 0 < word then 0 else 1
```

<!-- cinch:project group=modules-conditional file=platform.cinch -->
```cinch
#[when(os = "darwin")]
import darwin

#[when(os = "linux")]
import linux

export module darwin
export module linux
```

<!-- cinch:project group=modules-conditional file=darwin.cinch -->
```cinch
export word

word: I64
word = 2
```

<!-- cinch:project group=modules-conditional file=linux.cinch -->
```cinch
export word

word: I64
word = 3
```

## Disjoint conditional definitions

A module may define the same name more than once only when their `#[when(...)]` conditions are provably disjoint, meaning no target profile can satisfy both (`os = "darwin"` vs. `os = "linux"`, or `os = "windows"` vs. `not(os = "windows")`).

Overlap checking is purely syntactic and rejects overlapping conditions (or mixing conditional and unconditional definitions) on every target:

```text
cinch: 7:3: two definitions of `word` can apply to one target profile: `os = "darwin"` and `os = "darwin", arch = "aarch64"` overlap
```

With disjoint conditions, exactly one definition applies per target:

<!-- cinch:project group=modules-conditional-name file=main.cinch exit=0 -->
```cinch
import word (word)

main: Int
main = if 0 < word then 0 else 1
```

<!-- cinch:project group=modules-conditional-name file=word.cinch -->
```cinch
export word

#[when(not(os = "windows"))]
word: I64
#[when(not(os = "windows"))]
word = 2

#[when(os = "windows")]
word: I64
#[when(os = "windows")]
word = 3
```

# Export forms

A module with no `export` declaration exports every declaration it defines. Adding one or more `export` declarations replaces that default with exactly the listed items. Imported names and nested modules stay private unless explicitly re-exported (or when omitted from an explicit `export` list).

| Form | Meaning |
| --- | --- |
| `export name` | Exports a local declaration or an unqualified imported name. |
| `export a/name` | Re-exports one member of an imported or nested module `a`. |
| `export module a` | Re-exports the entire exported surface of `a`. |

Both re-export forms combine cleanly in a single facade:

<!-- cinch:project group=modules-reexport file=main.cinch exit=0 -->
```cinch
import facade (value, other)

main: Int
main = if value + other == 16 then 0 else 1
```

<!-- cinch:project group=modules-reexport file=facade.cinch -->
```cinch
import inner

export module inner
export inner/other
```

<!-- cinch:project group=modules-reexport file=inner.cinch -->
```cinch
export value, other

value: Int
value = 7

other: Int
other = 9
```

`export` items do not support `as` renaming (rename at the `import` site instead). Naming an out-of-scope identifier in an export list fails with `` `<name>` is not a name in scope to export ``. Compile-time rules may also hide specific symbols from a restricted module's scope and IDE completion via `compiler/HideSymbol` (for example in `#![safe]` modules).

# Surface and coherence errors

The module checker enforces unambiguous names and checked boundaries across files and packages:

- **Missing or private member.** Importing a name that does not exist or is not exported fails at the import site:

<!-- cinch:reject contains="has no member `farewell` to import" -->
```cinch
module greeting
  export greet

  greet: String -> String
  greet name = string-concat "hello, " name

import greeting (greet, farewell)

main: Int
main = if greet "x" == farewell "x" then 0 else 1
```

- **Ambiguous unqualified import.** Importing the same unqualified name from two modules is always an error: import order never shadows an earlier import:

<!-- cinch:reject contains="is imported from both a and b" -->
```cinch
module a
  export shared
  shared: Int
  shared = 1

module b
  export shared
  shared: Int
  shared = 2

import a (shared)
import b (shared)

main: Int
main = shared
```

Resolve the collision by renaming one member (`import b (shared as b-shared)`), qualifying one module (`import b as b`), or hiding the duplicate from a whole-module import:

<!-- cinch:run exit=0 -->
```cinch
module a
  export shared, other
  shared: Int
  shared = 1
  other: Int
  other = 10

module b
  export shared
  shared: Int
  shared = 2

import a hiding (shared)
import b

main: Int
main = if shared + other == 12 then 0 else 1
```

- **Mutually recursive modules.** Real projects often split closely coupled definitions across files, such as `user.cinch` referencing `Order` while `order.cinch` references `User`, or `even.cinch` and `odd.cinch` calling one another. Within a single package, modules may import each other cyclically without maintaining separate forward-declaration header files. The compiler groups any import cycle into a strongly connected component (`SCC`) and typechecks those modules' interfaces together; import cycles across separate packages remain forbidden.

<!-- cinch:project group=modules-scc file=main.cinch exit=0 -->
```cinch
import even (is-even)

main: Int
main = if is-even 4 then 0 else 1
```

<!-- cinch:project group=modules-scc file=even.cinch -->
```cinch
import odd (is-odd)
export is-even

is-even: Nat -> Bool
is-even n = if n == 0 then True else is-odd (n - 1)
```

<!-- cinch:project group=modules-scc file=odd.cinch -->
```cinch
import even (is-even)
export is-odd

is-odd: Nat -> Bool
is-odd n = if n == 0 then False else is-even (n - 1)
```

- **Duplicate declarations.** Repeating a signature for the same binding in one module fails immediately:

<!-- cinch:reject contains="duplicate signature for count" -->
```cinch
count: Int
count: Int
count = 1

main: Int
main = count
```

# Signatures and instances

A `signature` declares a type class with its method signatures and optional default bodies. An `instance` defines an unnamed dictionary that participates in automatic resolution by default; prefixing `named instance name:` opts into an explicit named dictionary excluded from automatic resolution.

An equation immediately beneath a method's signature provides its default body. Instances omitting that method inherit the default, checked at the instance's types; instances supplying an equation override it:

<!-- cinch:project group=modules-default file=main.cinch exit=0 stdout="10" -->
```cinch
import api (Label, label, level)
import inst (Box)
import data/nat

main: [IO r] Int
main = do
  ioWrite (string-to-bytes (nat-to-string (level (Box 5))))
  0
```

<!-- cinch:project group=modules-default file=api.cinch -->
```cinch
import data/nat

export Label, label, level

signature Label a
  label: a -> Nat
  level: a -> Nat
  level x = label x + label x
```

<!-- cinch:project group=modules-default file=inst.cinch -->
```cinch
import api (Label, label, level)
import data/nat

export Box

data Box
  | Box Nat

instance Label Box
  label b = case b of
    Box n -> n
```

Here `instance Label Box` defines only `label`; `level (Box 5)` evaluates through the default `label x + label x` to `10`.

## Resolution rules

- **Default method checks.** Default bodies are checked once at the `signature` declaration. Because defaults serialize into module interfaces, they must stay within the first-order interface expression subset. Omitting a method without a default fails at the `instance` declaration.
- **Global coherence and orphan rules.** Unnamed implicit `instance` declarations must live in the module defining either the signature or the target type (preventing conflicting orphan instances across packages) and are checked globally across dependencies. `named instance` declarations are exempt from the orphan rule because they are passed explicitly rather than resolved implicitly.
- **Transitive implicit collection.** Implicit instances gather across the entire loaded import closure. Importing a module (or importing one that transitively imports it) makes its exported `instance` declarations reachable.
- **Missing and ambiguous instances.** Resolution checks for a unique reachable implicit instance at each use site, reporting `no instance for <Class> <Type>` or `ambiguous instances for <Class> <Type>`. When multiple implementations of one class exist for the same type, declare them as `named instance` and pass the chosen dictionary through a module parameter (`import tally (step-up) as up`).
- **Constraints.** List required signatures before `=>`:

```cinch
explicit: Label a => a -> Nat
explicit x = level x
```

`=>` constraints for ordinary signatures discharge via implicit instance resolution; calling `explicit (Box 5)` resolves `Label Box` automatically. Call-site `@{...}` syntax supplies named type, index, row, region, or capability arguments.

<a id="stage-and-data-imports"></a>
# Meta modules, snapshots, and open data

Three module-level declarations let packages share compile-time rules, external build inputs, and extensible variant types without breaking separate compilation:

- **Activate compile-time rules (`use meta mod [(args)] [as alias]`):** When a module wants compile-time lints, derivers, or code generators from another module to run during compilation, `use meta` enables those `meta` tables and rules in the importing scope (see [relational metaprogramming and quotations](14-staging-and-macros.md)).
- **Pin external compile-time data (`snapshot`):** Because builds must remain reproducible, compile-time rules cannot perform arbitrary filesystem or network I/O. Instead, `snapshot` records external files or schemas into compile-time tables with deterministic digests so the build cache invalidates cleanly when inputs change.
- **Extend sum types across modules (`open data` and `extend`):** Ordinary `data` types fix all constructors in one file, preventing downstream plugins or modules from adding variants. Declaring `open data Name (scope = package | world)` lets modules contribute constructors with `extend`, sealing the full set once at package build or final link time.

# Packages

A package pairs a `.cinchpkg` manifest with module sources, compiled object code (`package.o`), and binary `.cpk` (`CINCHPK1`) interfaces so downstream builds typecheck without re-parsing source files.

Manifest entries omit `"name"` whenever it matches the relative file path (such as `data/list.cinch`), and compile-time plugins or wrappers require per-module capability grants under `"meta_plugins"` (for example `diagnostics` or `derive`).

The standard library ships as the `cinch/stdlib` package (inspectable via `cinch pkg info cinch/stdlib`); third-party packages install into `vendor/` with `cinch pkg install`. The implicit `prelude` re-exports core definitions rather than the entire standard library. For manifests, lockfiles, and registry publishing, see [packages, manifests, and the registry](29-package-management.md).

# Current boundaries

- <span class="support-tag support-tag--planned">Coming soon</span> **General parameterized-module composition.** Only signature-typed and value-typed module parameters are currently accepted. Passing parameterized instances as module arguments, nested parameterized instantiations, and dependent index references through parameterized functions are rejected. `IO r` capabilities remain lexical and `Copy` remains structural; neither can be abstracted as an arbitrary module parameter.
- <span class="support-tag support-tag--planned">Coming soon</span> **Richer dependent module interfaces.** Signature blocks currently admit `opaque type`, `data` records, and associated `type` declarations (used, for example, by `Compose` in `optic`) alongside methods. Full dependent module signatures packaging semantic models, laws, and applicative/generative functor identity rules are planned:

```text
signature Filtering (c: Type -> Type)
  type Output: (a -> Bool) -> c a -> Type
  filter: (p: a -> Bool) -> (xs: c a) -> Output p xs
```
