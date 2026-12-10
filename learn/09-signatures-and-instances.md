# 9. Signatures, instances, and reusable operations

A polymorphic function cannot add or compare arbitrary values unless its type states which operations those values support. In Cinch, a `signature` declares a reusable interface, an `instance` implements it for a specific type, and a `=>` constraint requires it on a function's type. This chapter writes a custom signature and instance, resolves standard library instances, and enforces explicit constraints.

Check and run each complete program with `cinch check main.cinch` and `cinch run main.cinch`.

# Before you start

You need `data` declarations and `case` from [chapter 4](04-data-and-matching.md), functions from [chapter 3](03-functions.md), and imports from [chapter 8](08-modules.md).

# Declare the vocabulary

A type-class interface is declared with `signature`, naming the interface, its type parameter, and its method types:

Fragment:

```cinch
signature Score a
  score: a -> Nat
```

The indented lines under `signature` belong to its body. `Score a` declares a dictionary of operations, not a data constructor: writing `Score 3` fails with `unknown name Score`.

In [algebra/monoid](../library/algebra/monoid.md), the library defines `signature Monoid a` with methods `mempty: Monoid a => a` and `mconcat: (Monoid a, Semigroup a) => List a -> a`.

# Write an instance

An `instance` supplies the method definitions for a concrete type:

Fragment:

```cinch
data Ticket
  | Ticket Nat

instance Score Ticket
  score t = case t of
    Ticket n -> n * 10
```

Instances are **implicit and unnamed by default**: any module importing `Score` and `Ticket` resolves `instance Score Ticket` automatically. When you want a named dictionary that does *not* participate in automatic resolution (for example, an alternate ordering or a module parameter), declare `named instance rev-int: Compare Int`.

# State the requirement in the type

List required signatures before `=>` on a function's signature:

Fragment:

```cinch
points: Score a => a -> Nat
points value = score value
```

`Score a =>` requires an instance of `Score` for whichever type `a` the caller chooses. At each call site, the compiler locates the matching `instance Score ...` and passes its method dictionary at runtime.

# A complete program

<!-- cinch:run exit=0 -->
```cinch
import algebra/monoid
import algebra/semigroup

signature Score a
  score: a -> Nat

data Ticket
  | Ticket Nat

instance Score Ticket
  score t = case t of
    Ticket n -> n * 10

points: Score a => a -> Nat
points value = score value

total: (Monoid a, Semigroup a) => List a -> a
total xs = mconcat xs

main: Int
main =
  let earned = points (Ticket 4)
  in case total (Cons (Sum earned) (Cons (Sum 2) Nil)) of
    Sum n -> if n == 42 then 0 else 1
```

`points (Ticket 4)` resolves `instance Score Ticket` automatically, returning `40`. `total` forwards both `Monoid a` and `Semigroup a` to `mconcat`, which combines `Sum 40` and `Sum 2` using `<>` into `Sum 42`, so the program exits 0.

# Resolve an instance from the library

`Nat` has two natural monoids, addition (`0`) and multiplication (`1`), so `algebra/monoid` provides `Sum` and `Product` newtypes rather than picking one on bare `Nat`. Each newtype carries its own implicit `Monoid` and `Semigroup` instances (`Monoid Sum`, `Monoid Product`, `Semigroup Sum`), so `Sum earned` resolves automatically once `algebra/monoid` is imported.

[relation/eq](../library/relation/eq.md) works the same way for equality: `signature Eq a` defines `==` and `/=`, and types implement `instance Eq ...` alongside their declarations.

# The explicit-constraint rule

Constraints do not automatically imply other constraints: `Monoid` does not automatically bring `Semigroup` into scope. Because `mconcat` requires both `Monoid a` and `Semigroup a`, omitting `Semigroup a` from `total` fails typechecking:

<!-- cinch:reject contains="no instance for Semigroup a" -->
```cinch
import algebra/monoid
import algebra/semigroup

total: Monoid a => List a -> a
total xs = mconcat xs

main: Int
main = 0
```

```text
cinch: 5:12: no instance for Semigroup a#844 (in main.cinch)
```

`#844` is a fresh internal variable suffix; the missing constraint is `Semigroup a`.

Operators also require importing the module that defines their fixity. Using `<>` after importing only `algebra/monoid` fails until you also `import algebra/semigroup`:

<!-- cinch:reject contains="no fixity declared for the operator" -->
```cinch
import algebra/monoid

combine: (Monoid a, Semigroup a) => a -> a -> a
combine x y = x <> y

main: Int
main = 0
```

```text
cinch: main.cinch: 4:17: there is no fixity declared for the operator `<>`, and there is no default for an undeclared operator
```

Adding `import algebra/semigroup` brings the operator's fixity into scope.

# What the compiler enforces

| Rule | What it rejects |
| --- | --- |
| Resolution needs a unique instance | two implicit `instance` blocks for the same signature and type |
| `named instance` opts out of auto-resolution | calling a generic function when only a `named instance` exists |
| Every used signature appears before `=>` | calling a method whose signature is missing from the constraints |
| No implicit superclass entailment | assuming `Monoid a` provides `Semigroup a` |
| Operator fixity follows its defining import | using `<>` without importing `algebra/semigroup` |

# Diagnostics you will meet

| Symptom | Message |
| --- | --- |
| signature omitted from `=>` | `cinch: 11:16: no instance for Score a#844 (in main.cinch)` |
| no instance exists for the concrete type | `cinch: 10:11: no instance for Score Ticket (in main.cinch)` |
| two implicit instances overlap | `cinch: 14:11: ambiguous instances for Score Ticket (in main.cinch)` |
| missing constraint in `=>` | `cinch: 5:12: no instance for Semigroup a#844 (in main.cinch)` |
| operator's module not imported | `cinch: main.cinch: 4:17: there is no fixity declared for the operator` |

When two signatures share a bare name across modules, diagnostics qualify them with `/` (such as `main/Score main/Ticket`).

Here two implicit instances for `Score Ticket` collide:

<!-- cinch:reject contains="ambiguous instances for Score Ticket" -->
```cinch
signature Score a
  score: a -> Nat

data Ticket
  | Ticket Nat

instance Score Ticket
  score t = 10

instance Score Ticket
  score t = 20

points: Score a => a -> Nat
points value = score value

main: Int
main = if points (Ticket 4) == 10 then 0 else 1
```

Delete one instance, target distinct types, or mark the alternate implementation as a `named instance`.

# Module parameters

When a module should depend on an explicit choice rather than automatic instance resolution, parameterize the module (`module tally (s: Stepper)` or `module (s: Stepper)` at the top of a file) and instantiate it with a `named instance` at the import site (`import tally (step-up) as up`). Two imports with different arguments create separate specialized namespaces without risking ambiguous implicit instances.

# Laws are claims with a status

A `signature` can record algebraic laws. For example, `Monoid` states left and right identity with `mempty`, and `Semigroup` states associativity of `<>`. [Laws and optimization](../reference/12-rewrites-and-optimization.md) explains how checked laws interact with compiler rewrites.

# Exercises

1. Add `data Badge | Badge` with `instance Score Badge` returning `100`. Does `points` need to change?
2. Write `combine: (Monoid a, Semigroup a) => List a -> a` for `String` using the library's `Monoid String` instance, and explain which constraint you cannot drop.

<details><summary>Answer to exercise 1</summary>

No. `points` depends only on `Score a =>`, so adding `data Badge | Badge` and `instance Score Badge` lets `points Badge` resolve the new instance immediately.

</details>

<details><summary>Answer to exercise 2</summary>

`combine xs = mconcat xs`. Both `Monoid a` and `Semigroup a` are required because `mconcat` requests both, and you must import both `algebra/monoid` (for `mconcat` and `Monoid String`) and `algebra/semigroup` (for `<>`'s fixity).

</details>

Continue with [chapter 10](10-effects-and-io.md), which adds output to a program using effect rows and host boundaries.
