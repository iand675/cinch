# 19. Laws, rewrites, and performance

An optimization is a claim about meaning: the faster program must compute the same result, in the same effect order, with the same ownership guarantees. Cinch makes that claim explicit. A `signature` states an algebraic law, a `#[rewrite]` lemma proves an equation the optimizer may substitute, and the build manifest records per site whether each rule fired or hit a barrier. You verify optimizations from the emitted IR and build manifest rather than guessing.

Prerequisites: [signatures and instances](09-signatures-and-instances.md) for typeclasses and laws, [recursion and collections](05-recursion-and-collections.md) for `List`, and [modules](08-modules.md) for imports. Run complete examples with `cinch run main.cinch` or `cinch build main.cinch --out example`.

# A law is an equation you can cite

A `signature` can declare algebraic laws alongside its methods. Each law returns an `Eq` proposition, giving instances an obligation to satisfy and giving rewrite rules a verified equation to cite:

```text
map-l: (a -> b) -> List a -> List b
map-l f xs = case xs of
  Nil -> Nil
  Cons x rest -> Cons (f x) (map-l f rest)

map-lc: (b -> c) -> (a -> b) -> List a -> List c
map-lc f g xs = map-l (\x -> f (g x)) xs

signature MapLaws
  map-pair: (f: b -> c) -> (g: a -> b) -> (xs: List a) ->
    Eq (map-l f (map-l g xs)) (map-lc f g xs)
```

`map-lc` performs one list traversal instead of two by composing `f` and `g` upfront. The compiler checks library laws against instances on finite samples and records the status in the manifest (for example, `checked (27 samples)` for `data/ordering/Semigroup_Ordering`), distinguishing finite checks from universal proofs.

# Write the rule

Instead of a separate unchecked syntax, you attach `#[rewrite]` directly to a kernel-checked equality `proof` concluding in `Eq lhs rhs` (optionally adding `target = ...` for target-specific rules):

```text
#[rewrite]
proof map-map: MapLaws => (f: U32 -> U32) -> (g: U32 -> U32) -> (xs: List U32) ->
  Eq (map-l f (map-l g xs)) (map-lc f g xs)
map-map f g xs = map-pair f g xs
```

Tagging a lemma with `#[rewrite]` inserts it into the compiler's `compiler/RewriteRule` table.

| Requirement | Why it matters |
| --- | --- |
| Headed `lhs` (`map-l ...`) | A bare variable LHS would match every expression of its type. |
| Matching runtime types | `lhs` and `rhs` must keep the same runtime type and respect `%1`/`%aff` linearity. |
| Bound variables only | `rhs` may reference only binders bound in `lhs` or in constraints. |
| Pure or effect-justified | Pure `Eq` does not allow reordering observable side effects. |
| Erased `%0` side conditions | Optional `%0` preconditions discharge at candidate sites from branch guards or range facts. |

A standard prelude rule also harvests verified equality laws directly from `signature` declarations when the replacement is smaller or cheaper, feeding both `by simp` proofs and Core optimization without duplicating manual `#[rewrite]` lemmas.

# A program with the rule in scope

Here is the complete program fusing two `map-l` passes over a list of `U32` values:

<!-- cinch:run exit=0 -->
```cinch
map-l: (a -> b) -> List a -> List b
map-l f xs = case xs of
  Nil -> Nil
  Cons x rest -> Cons (f x) (map-l f rest)

map-lc: (b -> c) -> (a -> b) -> List a -> List c
map-lc f g xs = map-l (\x -> f (g x)) xs

signature MapLaws
  map-pair: (f: b -> c) -> (g: a -> b) -> (xs: List a) ->
    Eq (map-l f (map-l g xs)) (map-lc f g xs)

#[rewrite]
proof map-map: MapLaws => (f: U32 -> U32) -> (g: U32 -> U32) -> (xs: List U32) ->
  Eq (map-l f (map-l g xs)) (map-lc f g xs)
map-map f g xs = map-pair f g xs

double: U32 -> U32
double x = wrapping-add-u32 x x

incr: U32 -> U32
incr x = wrapping-add-u32 x 1

sum-l: List U32 -> U32
sum-l xs = case xs of
  Nil -> 0
  Cons x rest -> wrapping-add-u32 x (sum-l rest)

main: Int
main =
  let xs = [1, 2]
  in if sum-l (map-l double (map-l incr xs)) == 10 then 0 else 1
```

Because rewrites preserve semantics, the program exits `0` either way. To confirm the fusion happened, inspect the generated IR and manifest.

# Read the difference in the emitted IR

Emit LLVM IR and check the calls inside `main`:

```sh
cinch emit-ir main.cinch --out main.ll && \
  grep 'call i64 @"main/map-l' main.ll
```

Without `#[rewrite]`, the IR shows two separate `map-l` calls. With `#[rewrite]` in scope, those two calls disappear and a single fused call to `main/map-lc` takes their place, walking the list once instead of allocating an intermediate list.

# Confirm it in the manifest

Every build writes `build/main.manifest.json` beside the source. Its `specialization.sites` array lists every rewrite attempt and any barrier that stopped it:

```sh
jq '[.specialization.sites[] | select(.kind | startswith("rewrite"))]' build/main.manifest.json
```

When `map-map` fires, the manifest records `{"kind": "rewrite:map-map", "stop": null, "unit": "main/main"}`, and `assumptions.declared` records `["main/map-pair"]` because no concrete `MapLaws` instance was provided. Without `#[rewrite]`, both entries are absent.

# How to tell the optimizer did not fire

Pure `Eq` rules respect effect order. If a callback mutates a byte buffer, interleaving two traversals would change the order of writes, so the optimizer refuses to fuse them:

<!-- cinch:run exit=0 -->
```cinch
map-l: (a -> b) -> List a -> List b
map-l f xs = case xs of
  Nil -> Nil
  Cons x rest -> Cons (f x) (map-l f rest)

map-lc: (b -> c) -> (a -> b) -> List a -> List c
map-lc f g xs = map-l (\x -> f (g x)) xs

signature MapLaws
  map-pair: (f: b -> c) -> (g: a -> b) -> (xs: List a) ->
    Eq (map-l f (map-l g xs)) (map-lc f g xs)

#[rewrite]
proof map-map: MapLaws => (f: U32 -> U32) -> (g: U32 -> U32) -> (xs: List U32) ->
  Eq (map-l f (map-l g xs)) (map-lc f g xs)
map-map f g xs = map-pair f g xs

trace-run: Nat
trace-run =
  let log = bytes-new 1
      bump m = bytes-set log 0 (nat-rem (nat-add (nat-mul (bytes-get log 0) 4) m) 256)
      g x = let _ = bump 1 in wrapping-add-u32 x 2
      f x = let _ = bump 2 in wrapping-add-u32 x 1
      _ = map-l f (map-l g [1, 2])
  in bytes-get log 0

main: Int
main = if trace-run == 90 then 0 else 1
```

Running `g` to completion before `f` leaves `90` in `log[0]`, whereas fusing them would interleave the writes and change the result. The program exits `0`, and `build/main.manifest.json` explains why the rewrite stayed out:

```json
{"kind": "rewrite:map-map", "stop": "effect barrier: the callback's purity is unknown (an effectful argument would change effect order)", "unit": "main/trace-run"}
```

# Hints do not replace the contract

Attributes such as `#[inline(always)]` and `#[unlikely]` guide code generation without weakening safety: an `#[unlikely]` branch is still fully checked for types, effects, coverage, and ownership. See [attributes and pragmas](../reference/23-attributes-and-pragmas.md) for the full list of optimizer hints.

# Measure, do not assume

Always verify output and exit status before timing, and pass dynamic inputs so constant folding cannot skip the work you meant to measure. Two runtime switches show exact heap behavior:

```sh
cinch build main.cinch --out example && \
  CINCH_ALLOC_STATS=1 ./example
```

```text
cinch-alloc: blocks=13 bytes=394 peak=210 header-blocks=7 header-bytes=176 immortal=0 freed=7 live=0
```

Passing `--no-reclaim` (or setting `CINCH_RECLAIM=0`) builds the leak-everything baseline (`freed=0 live=7`) so you can measure reference-counting overhead directly, while `CINCH_HEAP_LIMIT` and `CINCH_STACK_SIZE` cap budgets during allocation tests.

<span class="support-tag support-tag--planned">Coming soon</span> **automatic representation selection.** Conditional `#[rewrite]` rules and `signature` law harvesting run today within bounded rewrite steps, and the compiler typechecks every optimized function again before emitting code; broader automatic data-representation selection remains planned.

# What the compiler enforces

- A `#[rewrite]` lemma must conclude in `Eq lhs rhs`, with `lhs` headed by a defined function, constructor, or primitive.
- `rhs` may reference only binders bound by `lhs` or in constraints, and must preserve runtime types and `%1`/`%aff` linearity.
- `#[rewrite]` never extends definitional equality (`refl` still checks conversion without applying rewrite rules).
- Effects and linear values act as optimization barriers so rewrites never reorder side effects or duplicate/drop linear handles.
- Every optimization attempt is recorded in `build/<entry>.manifest.json`, and every optimized function body is rechecked before emission.

# Diagnostics you will meet

| You wrote | The compiler says |
| --- | --- |
| `#[rewrite]` on a function not returning `Eq` | `must conclude in an Eq` |
| `#[rewrite]` with a bare variable `lhs` | `must be headed by a defined function` |
| A proof whose `Eq` does not match the signature | `type mismatch` comparing the proved and declared equations |
| An effectful pattern without effect equivalence | `an effectful rewrite rule needs an observational-equivalence justification` |

# Exercises

**Exercise 1.** Add a `#[rewrite]` rule that turns `map-l identity xs` into `xs`, justified by a law you declare. What must the law's type be, and what does the manifest show when it fires?

<details><summary>Answer</summary>

Import `function/combinators` for `identity` and declare the law and rule:

```cinch
import function/combinators

signature IdentityLaws
  map-identity: (xs: List a) -> Eq (map-l identity xs) xs

#[rewrite]
proof map-id: IdentityLaws => (xs: List U32) -> Eq (map-l identity xs) xs
map-id xs = map-identity xs
```

`identity` is a defined function, so the LHS is valid. When a reachable call like `sum-l (map-l identity [1, 2])` rewrites, `build/main.manifest.json` records `{"kind": "rewrite:map-id", "stop": null, "unit": "main/main"}` and `assumptions.declared` lists `main/map-identity`.

</details>

**Exercise 2.** A rule is in scope and its pattern appears in your source, yet `specialization.sites` has no `rewrite:<name>` row. What happened, and how does the IR confirm it?

<details><summary>Answer</summary>

Either the term was already inlined, folded, or dead-code eliminated before the rewrite pass ran, or the rule belonged to an unimported module. Checking the emitted IR confirms the rule did not silently fire: if it had fired, the replacement term would appear in the IR and the manifest would carry a `rewrite:<name>` row.

</details>

Next: [foreign code, layouts, and target profiles](20-foreign-code-and-targets.md).
