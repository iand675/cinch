# Types, kinds, declarations, and inference

Cinch shares one term grammar across values, types, and kinds, so length-indexed types such as `Vec (n + 1) a` and dependent functions work without a separate type-level language. Use this chapter to look up how Cinch checks function arrows, polymorphic signatures, data and alias declarations, and bidirectional type inference.

# Function arrows, effects, and multiplicities

When you read or write a function signature, you need to know whether an argument is consumed once or shared, what side effects the call can perform, and whether work runs eagerly or stays suspended. Cinch puts all three directly on function arrows (`->`) and prefix effect rows (`[...]`):

| Syntax | Meaning |
| --- | --- |
| `A -> B` | Pure function (unrestricted argument, empty effect row). |
| `A -> [] B` | Explicit empty effect row on the result computation. |
| `A -> [Poke] B` | Function returning a computation with effect `Poke`. |
| `A -> [IO r, ..e] B` | Open effect row: explicit labels followed by `..` and one row variable. |
| `[E] T` | First-class suspended computation producing `T` with effects `E`. |
| `A %0 -> B` | Erased argument: usable only in types and proofs; absent at runtime. |
| `A %1 -> B` | Linear argument: consumed exactly once on every execution path. |
| `A %aff -> B` | Affine argument: consumed at most once on every execution path. |
| `A %many -> B` | Unrestricted argument (default). |

Function arrows associate to the right (`A -> B -> C` means `A -> (B -> C)`), and effects attach to the arrow whose application runs them: `Int -> Int -> [Poke] Int` is pure when given one argument and performs `Poke` on the second. Suspended computations `[E] T` auto-thunk arguments passed to `[E] T` parameters and force automatically in value positions. Functions are total by default; opt into non-termination with `#[diverges]` rather than an effect label. See [effects and capabilities](09-effects-and-capabilities.md) for row properties and [ownership and memory](10-ownership-and-memory.md) for linearity and borrows.

<!-- cinch:run exit=0 -->
```cinch
keep: a %1 -> a
keep x = x

drop': a %0 -> Nat
drop' x = 0

affine: a %aff -> Nat
affine x = 1

many: a %many -> (a, a)
many x = (x, x)

main: Int
main = case many (keep 1) of
  (a, b) -> if a == b then 0 else 1
```

Violating a `%1` or `%0` multiplicity fails at compile time with the binder name and usage count:

<!-- cinch:reject contains="must be used exactly once on every path" -->
```cinch
consume: a %1 -> Unit
consume x = ()

main: Int
main = 0
```

<!-- cinch:reject contains="is erased and must never be used" -->
```cinch
oops: a %0 -> Nat
oops x = case x of
  y -> 0

main: Int
main = 0
```

# Type application, tuples, and variables

Type constructors apply left-to-right by juxtaposition (for example `List a` or `Result ConfigError Bytes`). Where a saturated type of kind `Type` is required, under-applying or over-applying a constructor fails:

```text
cinch: 6:10: type main/Pair must be fully applied (expects 1 arguments)
cinch: 6:10: type main/Pair expects at most 1 arguments, got 2
```

Tuples are structural n-ary products: `()` is `Unit`, `(a, b)` is a 2-tuple, and so on. Tuples unify componentwise and require matching arities. Use a `data` declaration when you want named fields or nominal identity.

Cinch distinguishes declaration parameters from quantified type variables:

| Construct | Role |
| --- | --- |
| Declaration parameter (`data Pair (a: Type)`) | Fixed part of the type constructor's signature and arity. |
| Quantified type variable (`a -> a` or `forall a. a -> a`) | Bound by a signature or constructor quantifier; instantiated fresh at each use. |

Leading `forall` is optional on top-level, constructor, and method signatures. When you omit `forall`, the compiler auto-generalizes every free lowercase identifier in left-to-right order of appearance. When you write an explicit leading `forall`, auto-generalization turns off so every quantified variable must be listed, letting you control positional `@T` type application order or mark `{a}` parameters as inferred.

# Kinds and universe levels

To keep type-level logic sound against self-referential paradoxes, Cinch stratifies types into universe levels and separates kinds for propositions, indices, effect rows, and regions:

- `Type 0` (written `Type`) is the universe of ordinary value types; `Type 1` classifies `Type 0`, and so on. `Type : Type` is never admitted.
- `Prop` is the universe of compile-time propositions, erased before code generation (see [dependent types and proofs](08-dependent-types-and-proofs.md)).
- `Nat` is the kind of compile-time numeric indices (such as `Vec n a`).
- `Row` is the kind of effect rows (`[IO r]`, `[..e]`).
- `Region` tags each mutable resource or I/O capability with a compile-time scope identity so handles from separate arenas or runtimes cannot mix. Quantifying `{r: Region}` under `Runtime r =>` lets a pure factory return a region-scoped handle that never unifies with another region.

Type declarations may also take higher-kinded parameters. For example, `Wrap` taking a unary type constructor has kind `(Type -> Type) -> Type -> Type`, visible in the REPL:

```text
Pair : Type -> Type
Tagged : Nat -> Type
Wrap : (Type -> Type) -> Type -> Type
Handle : Type
```

Passing a universe where a `Type 0` argument is expected violates stratification:

<!-- cinch:reject contains="`Type : Type` is not admitted" -->
```cinch
data Box (a: Type)
  | Box: a -> Box a

f: Box Type -> Nat
f b = 0

main: Int
main = 0
```

Common kind diagnostics:

| Error | Diagnostic |
| --- | --- |
| Universe passed as `Type 0` | ``the universe `Type 0` has kind `Type 1`: `Type : Type` is not admitted`` |
| Numeral in type position | ``a numeral is an index value, not a type; index values appear as arguments of an indexed family (as in `Vec 0 a`)`` |
| Variable used as both type and index | `` `a` is used both as a type and as an index value; annotate it `` |
| Type name in index position | `unknown name Bool in index position` |
| Unapplied constructor in type position | `type main/Pair must be fully applied (expects 1 arguments)` |

# Quantifiers, dependent binders, and contexts

`forall` introduces implicit type, index, row, or region parameters; dependent arrows `(x: T) -> U` introduce explicit parameters that later types may reference; `=>` introduces type class dictionaries, capabilities, or proof obligations.

| Form | Meaning |
| --- | --- |
| `forall a. ...` | Implicit specified type variable (bound by positional `@T`). |
| `forall {a}. ...` | Implicit inferred variable (skipped by positional `@T`, set via `@{a = T}`). |
| `forall (n: Nat). ...` | Implicit index variable usable in types and dependent binders. |
| `forall (e: Row). ...` | Implicit effect-row variable. |
| `forall (p: Prop). ...` | Implicit proposition variable. |
| `forall (r: Region). ...` | Implicit region identity variable. |
| `(n: Nat) -> Vec n a` | Dependent function whose return type mentions `n`. |
| `Sigma (n: Nat). Vec n a` | Dependent pair pairing a witness `n` with a `Vec n a`. |
| `Eq a => ...` | Type class constraint resolved from instances. |
| `Read a => ...` | Lexical capability requirement supplied via `with` or `@{...}`. |
| `(i < n) => ...` | Proof obligation discharged at each call site. |

At call sites, `@T` and `@_` supply positional `Specified` type arguments, while `@{x = T}` supplies named type, index, row, region, or capability arguments in any order. Lexical capabilities are introduced over a block with `with (Read val) in body`; class dictionaries resolve automatically from in-scope instances.

<!-- cinch:run exit=0 -->
```cinch
pair: forall (n: Nat). Vec n Int -> Sigma (m: Nat). Vec m Int
pair xs = (n, xs)

main: Int
main = case pair (Cons 1 (Cons 2 Nil)) of
  (m, v) -> if m == 2 then 0 else 1
```

A proof obligation before `=>` is checked at every call site with the instantiated arguments:

<!-- cinch:reject contains="of this call is false" -->
```cinch
at: (i < n) => (i: Nat) -> (n: Nat) -> Nat
at i n = i

main: Int
main = at 5 3
```

# Polymorphic arguments and results

Placing `forall` inside a parameter type, constructor field, or return type gives higher-rank polymorphism: the callee chooses the instantiation types rather than the caller.

<!-- cinch:run exit=0 -->
```cinch
both: (forall a. a -> a) -> (I64, String) -> (I64, String)
both f p = case p of (n, s) -> (f n, f s)

main: Int
main = case both (\x -> x) (7, "seven") of
  (n, s) -> if n == 7 && string-length s == 5 then 0 else 1
```

| Form | Meaning |
| --- | --- |
| `(forall a. a -> a) -> Int` | Rank-2 argument usable at multiple types inside the body. |
| `((forall a. a -> a) -> Int) -> Int` | Rank-3 argument taking a rank-2 function. |
| `(Read a => [..e] b) -> [..e] b` | Higher-rank capability callback (introduced by `with` inside the callee). |
| `Church: (forall a. (a -> a) -> a -> a) -> Church` | Constructor field holding a polymorphic function. |
| `Bool -> (forall a. a -> a -> a)` | Polymorphic result instantiated where applied. |
| `(forall f. f I64 -> f I64) -> ...` | Higher-kinded, row, or region nested quantifier. |

Higher-rank checking is predicative, meaning type variables cannot be instantiated with `forall` types:

- Checking a term against a `forall` type introduces fresh rigid type variables (skolems), which cannot unify with concrete types or escape into outer scopes.
- Constructing a polymorphic value performs no effects.
- Impredicative instantiation (such as passing `both` to `id`) is rejected.
- Higher-rank `=>` constraints work in argument positions for lexical capabilities (such as `effect/reader`'s `local` and `with-reader`); nested `forall` blocks themselves do not carry class-dictionary `=>` constraints.
- Two polymorphic types are equal up to alpha-renaming of their bound variables.

Passing a monomorphic function where a polymorphic argument is expected is rejected:

<!-- cinch:reject contains="type mismatch: expected I64, got a" -->
```cinch
run: (forall a. a -> a) -> I64
run f = f 1

inc: I64 -> I64
inc n = n

main: Int
main = int-from-i64 (run inc)
```

At runtime, a first-class polymorphic value compiles to a pointer to closures specialized for each word representation its uses reach, so passing one costs one pointer and calling it costs one indirect call.

# Declaration forms

## Data declarations

Algebraic data types use `data` with `|`-prefixed constructors. Simple variants list positional argument types, while GADT constructors write an explicit `:` return signature:

<!-- cinch:run exit=0 -->
```cinch
data Shape
  | Circle Nat
  | Rect Nat Nat

area: Shape -> Nat
area s = case s of
  Circle r -> 3 * r * r
  Rect w h -> w * h

main: Int
main = case area (Rect 2 3) of
  0 -> 1
  _ -> 0
```

Empty types omit constructors (`data Empty`), unit-like types use `data Marker = {}` or `data Marker | Marker`, and coinductive streams use `codata Stream a = { head: a, tail: Stream a }`. Attach `deriving (Eq, Show)` either on the header or after the body.

## Indexed families

A parameter of kind `Nat` defines an indexed data family. Each GADT constructor writes its exact target index after `:` and auto-generalizes any constructor-local index variables:

<!-- cinch:run exit=0 -->
```cinch
data Nat2 (n: Nat)
  | Z: Nat2 0
  | S: Nat2 k -> Nat2 (k + 1)

two: Nat2 2
two = S (S Z)

depth: Nat2 2 -> Nat
depth v = case v of
  S (S Z) -> 2
  _ -> 0

main: Int
main = case depth two of
  2 -> 0
  _ -> 1
```

Index equations solve on numerals and definitionally equal terms. Matching a constructor whose index constrains an abstract (rigid) index variable does not refine that rigid index inside the branch; reshape the type or branch through `decide` (see [dependent types and proofs](08-dependent-types-and-proofs.md)).

## Record declarations

Record types use `data Name = { field: Type, ... }` (or `data Name = Ctor { ... }` for an explicit constructor name). Construct values with `Name { field = value, ... }` or punning `Name { field, ... }`, project fields with `value.field`, and update fields functionally with `Name { ..base, field = value }`.

<!-- cinch:run exit=0 -->
```cinch
data Point = { x: Int, y: Int }

origin: Point
origin = Point { x = 0, y = 3 }

shift: Int -> Point -> Point
shift d p = Point { ..p, x = p.x + d }

main: Int
main = case shift 2 origin of
  Point { x = 2, y = 3 } -> 0
  _ -> 1
```

## Refinement and opaque type declarations

`type` declares a transparent type alias (`type Pairs a = List (a, a)`). Refinement types constrain a carrier with a decidable predicate using `{ x: T | P }` (see [refinements](06-refinements.md)):

<!-- cinch:run exit=0 -->
```cinch
type Positive = { n: Nat | 0 < n }

name: Positive -> Nat
name p = unrefine p

main: Int
main = case name 4 of
  4 -> 0
  _ -> 1
```

Type aliases are expanded during name resolution and cannot form cycles without passing through a nominal `data` type:

<!-- cinch:reject contains="cyclic type alias" -->
```cinch
type Loop = List Loop

main: Int
main = 0
```

`opaque type Name: Type` declares a parameterless abstract type whose values originate across a foreign boundary (see [FFI, representation, and inline primitives](15-ffi-layout-and-attributes.md)).

# Type inference and its limits

Typechecking is bidirectional: the compiler synthesizes types bottom-up where unambiguous and pushes expected types top-down from signatures and annotations. Unification enforces occurs checks and structural effect-row constraints within these deliberate boundaries:

- **Top-level signatures are required.** Every top-level value binding carries an explicit `:` signature; the compiler never guesses unannotated top-level definitions.
- **Value restriction on local bindings.** Syntactic values bound with `let` (such as lambdas) generalize across call sites; non-value applications stay monomorphic.

<!-- cinch:run exit=0 -->
```cinch
main: Int
main =
  let id' = \x -> x
  in if id' True then
       case id' (5: I32) of
         n -> if n == 5 then 0 else 1
     else 2
```

- **No silent defaulting of ambiguous types.** Unconstrained type variables and ambiguous integer literals are rejected rather than defaulted; add a type annotation to disambiguate:

<!-- cinch:reject contains="no instance for Eq (List ?m" -->
```cinch
main: Int
main = if Nil == Nil then 0 else 1
```

- **Occurs check rejects infinite types.** Self-application (`\x -> x x`) fails rather than synthesizing an infinite type.
- **Pattern coverage is enforced.** Every reachable constructor or domain requires an unguarded row; guarded rows contribute zero coverage.
- **Effect rows must agree.** Performing an effect omitted from a function's `[...]` row fails with `effect rows do not match`.
- **Local recursion requires `letrec`.** Plain `let` is strictly sequential (`let f x = f x in ...` fails with `unknown name f`). Use `letrec` for recursive local bindings (see [expressions and patterns](03-expressions-and-patterns.md)), or lift the binding to top level.

# Proposition variables and decisions

Signatures may quantify over `Prop` variables, and `decide` returns a builtin `Dec p` (`Yes` or `No`) whose evidence field is erased at runtime. See [compiler-provided vocabulary](20-compiler-vocabulary.md) for the builtin schemes.

<!-- cinch:run exit=0 -->
```cinch
pick: forall (p: Prop). Dec p -> Bool
pick d = case d of
  Yes h -> True
  No h -> False

main: Int
main = case pick (decide (1 < 2)) of
  True -> 0
  False -> 1
```

# Module interface contracts

To typecheck downstream modules separately without re-parsing source files, the compiler saves each module's public contract in a binary `.cpk` interface (`CINCHPK1`). That file caches exported type schemes (preserving `@T` quantifier order), nominal type identities, and effect or totality summaries. Because nominal identity is qualified by module path, declaring a local type with the same short name as a private imported type never aliases or exposes it.
