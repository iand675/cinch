# Rewrites, laws, specialization, and optimizer reports

Abstractions such as wrapper types, algebraic laws, and stream pipelines stay clean in source code, yet naive compilation would pay intermediate allocations for every abstraction boundary. Cinch eliminates that overhead on Core IR after type, effect, and ownership checking and before LLVM code generation using two mechanisms:

1. **Proof-guided rewrites (`#[rewrite]` and `compiler/RewriteRule`)**: kernel-checked equality lemmas and harvested `signature` laws that rewrite expressions safely.
2. **Automatic driving, fusion, and specialization**: unfolding, constructor folding, dictionary specialization, `data/producer` stream fusion, and optimization hints (`compiler/OptHint`).

Optimization never alters a program's types, effect rows, or public interface contract. Every residual definition passes a full post-optimization recheck before installation; any candidate that fails rechecking is discarded in favor of the generic definition.

The driver's fuel and measure bounds come from `--target` (see [Chapter 01](01-using-the-compiler.md#targets-and-cross-compilation)). You steer optimization with `#[rewrite]`, inline or weight hints, `compiler/OptHint` rules, and the Core simplifier flags in [Chapter 01](01-using-the-compiler.md#core-simplifier-and-lowering-controls).

# Proof-guided rewrites (`#[rewrite]` and `compiler/RewriteRule`)

Instead of an unchecked syntactic pattern rule, Cinch attaches `#[rewrite]` directly to a kernel-checked equality proof concluding in `Eq lhs rhs`. For example, tagging a proof lets the optimizer reassociate `<>` wherever a `Semigroup U32` instance is available:

<!-- cinch:run exit=0 -->
```cinch
import algebra/semigroup

#[rewrite]
proof reassociate: Semigroup U32 => (x: U32) -> (y: U32) -> (z: U32) -> Eq ((x <> y) <> z) (x <> (y <> z))
reassociate x y z = semigroup/assoc x y z

main: Int
main = 0
```

Constraint heads (`Semigroup U32 =>`) declare instances the rule may use without requiring an instance inside the defining module, and `%0` erased parameters on a lemma become conditional side conditions (such as `is-sorted xs`) that the optimizer discharges from dominating branch checks or refinement types at each rewrite site. Use `#[rewrite(target = Arm64Neon)]` to restrict a rule to a specific target profile.

Each `#[rewrite]` declaration registers a row in `compiler/RewriteRule`. Rules are indexed by prefix structure so lookup cost scales with pattern depth rather than total library size:

| Field | Role |
| --- | --- |
| `name`, `lemma` | Rule identifier and the kernel-checked `proof` justifying it. |
| `lhs`, `rhs` | Pattern and replacement expressions (must share the same runtime type). |
| `side_conditions` | `%0` preconditions or purity/effect guards checked before firing. |
| `direction`, `cost_delta` | Rewrite orientation (`LeftToRight`, `Bidirectional`) and cost change. |
| `target`, `consumers` | Optional target gate and whether the rule feeds `by simp`, the optimizer, or both. |

## Static checks

Before installing a `#[rewrite]` rule into `compiler/RewriteRule`, the checker validates its shape and purity:

| Rule | Why it matters |
| --- | --- |
| `lhs` must be headed by a defined function, constructor, or primitive | A bare variable LHS would match every expression of its type. |
| `lhs` and `rhs` must have matching runtime types | Rewrites cannot alter types or resurrect `%0` erased proof terms. |
| `rhs` may reference only binders bound by `lhs` or constraints | Prevents unbound variables in residual Core. |
| `lhs` and `rhs` must be pure (unless an effect equivalence justifies them) | Pure `Eq` does not authorize reordering side effects. |
| Linear (`%1`) and affine (`%aff`) binders respect multiplicity in `rhs` | A rewrite cannot duplicate or drop linear values. |
| `%0` side conditions must be checkable propositions | Optimizer discharges them from guards or lattice facts before firing. |

A bare-variable LHS is rejected:

<!-- cinch:reject contains="must be headed by a defined function" -->
```cinch
#[rewrite]
proof bad-var: (x: Nat) -> Eq x x
bad-var _ = refl

main: Int
main = 0
```

Rewriting over erased proof evidence is rejected because erasure removes proof terms before runtime:

<!-- cinch:reject contains="a rewrite over erased evidence" -->
```cinch
#[rewrite]
proof over-proof: (x: Nat) -> (h: Eq x x) -> Eq h h
over-proof _ _ = refl

main: Int
main = 0
```

Effectful patterns fail unless justified by an observational effect equivalence:

<!-- cinch:reject contains="an effectful rewrite rule needs an observational-equivalence justification" -->
```cinch
shout: Nat -> [IO r] Nat
shout n = do
  ioWrite (string-to-bytes (nat-to-string n))
  n

#[rewrite]
proof shout-echo: (n: Nat) -> Eq (shout n) (shout n)
shout-echo _ = refl

main: Int
main = 0
```

Attaching `#[rewrite]` to a declaration that does not conclude in an `Eq lhs rhs` proposition is also rejected:

<!-- cinch:reject contains="must conclude in an Eq" -->
```cinch
#[rewrite]
not-an-eq: Nat -> Nat
not-an-eq n = n

main: Int
main = 0
```

# Justifications: definitional equality and law harvesting

Every `#[rewrite]` rule relies on a kernel-checked equality proof:

- **Definitional equality (`refl`).** Holds when `lhs` and `rhs` normalize to the same term by computation alone; adds nothing to `assumptions.declared`.
- **Law citation or lemma proof.** Cites or proves a `signature` law unifying with `Eq lhs rhs`. Uninstantiated signature axioms record their identity in `assumptions.declared`.

**Automatic `signature` law harvesting.** A standard prelude rule scans verified signature laws whose replacement reduces term size or runtime cost and registers them in `compiler/RewriteRule` automatically. Both the `by simp` tactic and the Core optimizer share that single rule table, so optic fusion and monoid identities fire without duplicating manual `#[rewrite]` declarations.

This `#[rewrite]` rule holds by `refl` and leaves `assumptions.declared` empty:

<!-- cinch:run exit=0 -->
```cinch
ident: Nat -> Nat
ident n = n

#[rewrite]
proof ident-drop: (n: Nat) -> Eq (ident n) n
ident-drop _ = refl

main: Int
main = if nat-to-int (ident 41) == 41 then 0 else 1
```

Rewrite rules never extend the typechecker's definitional equality. Even with a `#[rewrite]` rule in scope, proving the same equation with `refl` fails:

<!-- cinch:reject contains="`refl` is evidence of" -->
```cinch
map-l: (a -> b) -> List a -> List b
map-l f xs = case xs of
  Nil -> Nil
  Cons x rest -> Cons (f x) (map-l f rest)

map-lc: (b -> c) -> (a -> b) -> List a -> List c
map-lc f g xs = map-l (\x -> f (g x)) xs

signature OptLaws
  map-pair: (f: b -> c) -> (g: a -> b) -> (xs: List a) -> Eq (map-l f (map-l g xs)) (map-lc f g xs)

#[rewrite]
proof map-map: OptLaws => (f: U32 -> U32) -> (g: U32 -> U32) -> (xs: List U32) -> Eq (map-l f (map-l g xs)) (map-lc f g xs)
map-map f g xs = map-pair f g xs

bogus: (f: U32 -> U32) -> (g: U32 -> U32) -> (xs: List U32) -> Eq (map-l f (map-l g xs)) (map-lc f g xs)
bogus _ _ _ = refl

main: Int
main = 0
```

A proof body whose equation fails to unify with the lemma signature is rejected as a type mismatch:

<!-- cinch:reject contains="type mismatch" -->
```cinch
import algebra/semigroup

#[rewrite]
proof wrong-rule: Semigroup U32 => (x: U32) -> (y: U32) -> Eq ((x <> y) <> y) (x <> y)
wrong-rule x y = semigroup/assoc x y y

main: Int
main = 0
```

# Observing a rewrite

The rule below equates `count-down` with `tick` via `Loop/same`, rewriting calls inside both functions and `main`:

<!-- cinch:run exit=0 -->
```cinch
count-down: Nat -> Nat
count-down n = case n of
  0 -> 0
  _ -> count-down (nat-sub n 1)

tick: Nat -> Nat
tick n = case n of
  0 -> 0
  _ -> tick (nat-sub n 1)

signature Loop
  same: (n: Nat) -> Eq (count-down n) (tick n)

#[rewrite]
proof count-to-tick: Loop => (n: Nat) -> Eq (count-down n) (tick n)
count-to-tick n = same n

main: Int
main = if nat-to-int (count-down 5) == 0 then 0 else 1
```

Inspecting the emitted LLVM IR confirms that `main/main` calls `main/tick` directly:

```sh
cinch emit-ir main.cinch | sed -n '/define i64 @"main\/main"()/,/^}/p' | grep 'call i64 @"main'
#   %t0 = call i64 @"main/tick"(i64 11)
```

In `build/main.manifest.json`, `specialization.sites` records completed firings of `rewrite:count-to-tick` (`stop: null`), while `assumptions.declared` lists the cited signature law.

# Reading the optimizer report

Every compilation command (such as `check`, `build`, or `run`) writes `build/<entry>.manifest.json` summarizing what fired and what stopped:

| Key | Contents |
| --- | --- |
| `specialization.ran` | Whether the optimization driver ran for this artifact. |
| `specialization.fuel`, `measure` | Active unfolding and size bounds (`8` and `8` on built-in native and `wasm32` profiles). |
| `specialization.whistle` | Termination check (`repetition-or-measure`). |
| `specialization.sites[]` | Per-site trace records: `{ unit, kind, stop }`. |
| `specialization.fused[]` | Descriptions of `data/producer` fusion steps applied. |
| `specialization.discarded[]` | Residual candidates rejected by post-optimization rechecking. |
| `specialization.representation_versions[]` | Representation-specialized clones emitted (`unit@classes`). |
| `assumptions.declared` | Law identities cited by active rewrites and declared interface assumptions. |
| `target.conditions[]` | Target-gated `#[rewrite(target = ...)]` preconditions and discharge status. |
| `trust` | Trust level (`2`, `full-recheck`) and list of rechecked units. |
| `lowering` | Boundary split between `checked` invariants and `trusted` codegen/runtime layers. |

Each `specialization.sites[]` entry records what kind of transformation ran and whether a barrier stopped it (`stop: null` means it completed):

| `kind` | Transformation |
| --- | --- |
| `unfold` | Inlines a total call within the active `fuel` and `measure` budget. |
| `case-fold`, `const-fold` | Eliminates a `case` over a known constructor or constant expression. |
| `case-merge`, `case-push`, `dead-alternative` | Simplifies nested branches and removes unreachable arms. |
| `dictionary-specialize`, `effect-static` | Lowers static type-class dictionaries and known effect handlers to direct calls. |
| `rewrite:<name>`, `fusion` | Fires a named `#[rewrite]` rule or fuses a `data/producer` pipeline. |

| `stop` | Why optimization stopped |
| --- | --- |
| `null` | Transformation completed. |
| `fuel-exhausted`, `whistle: ...` | Unfolding reached the `fuel`/`measure` limit or the repetition whistle. |
| `effect barrier: ...`, `allocation barrier: ...` | Reordering would change effect order or move a memo allocation relative to its demand. |
| `linear value: ...` | Transformation would duplicate or drop a `%1` / `%aff` binding. |
| `opaque boundary: ...`, `capability scope: ...`, `inline(never): ...` | Blocked by a `foreign` call, missing capability scope, or `#[inline(never)]`. |

Query the manifest with `jq` rather than reading it raw:

```sh
jq '{
  rewrites: [.specialization.sites[] | select(.kind | startswith("rewrite"))],
  fused: .specialization.fused,
  assumptions: .assumptions.declared,
  target_conditions: .target.conditions
}' build/main.manifest.json
```

To inspect post-optimization Core directly without reading LLVM IR, run `cinch core emit main.cinch` or `--dump-core=lowered` (see [Chapter 01](01-using-the-compiler.md#core-output)).

# Barriers and suppressed optimizations

When a candidate rewrite or fusion step stops, the manifest records a non-null `stop` reason.

**Effect barrier.** Pure `Eq` laws do not authorize reordering callbacks whose purity is unknown. In `trace-run` below, the callbacks mutate a byte buffer, so `rewrite:map-map` stops with `effect barrier: the callback's purity is unknown` and preserves the original call order:

<!-- cinch:run exit=0 -->
```cinch
map-l: (a -> b) -> List a -> List b
map-l f xs = case xs of
  Nil -> Nil
  Cons x rest -> Cons (f x) (map-l f rest)

map-lc: (b -> c) -> (a -> b) -> List a -> List c
map-lc f g xs = map-l (\x -> f (g x)) xs

signature OptLaws
  map-pair: (f: b -> c) -> (g: a -> b) -> (xs: List a) -> Eq (map-l f (map-l g xs)) (map-lc f g xs)

#[rewrite]
proof map-map: OptLaws => (f: U32 -> U32) -> (g: U32 -> U32) -> (xs: List U32) -> Eq (map-l f (map-l g xs)) (map-lc f g xs)
map-map f g xs = map-pair f g xs

trace-run: Nat
trace-run =
  let log = bytes-new 1
      bump m = bytes-set log 0 (nat-rem (nat-add (nat-mul (bytes-get log 0) 4) m) 256)
      g x = let _q = bump 1 in wrapping-add-u32 x 2
      f x = let _p = bump 2 in wrapping-add-u32 x 1
      _v = map-l f (map-l g (Cons 1 (Cons 2 Nil)))
  in bytes-get log 0

main: Int
main = if trace-run == 90 then 0 else 1
```

**Allocation barrier.** Stream fusion stops if a callback allocates a memo cell whose creation would reorder relative to its demand (`allocation barrier: the callback allocates a memo cell, which fusion would reorder relative to its demand`):

<!-- cinch:run exit=0 -->
```cinch
import data/producer

step3: Nat -> Step Nat Nat
step3 k = case k of
  0 -> Yield 3 1
  1 -> Yield 5 2
  _ -> Done

mem: Nat -> Nat
mem x = let ~y = nat-add x x in copyOut (demand y)

main: Int
main =
  let s = Producer step3 0
  in if prod-fold 0 nat-add (prod-map mem (prod-map mem s)) == 32 then 0 else 1
```

# Producer fusion, optimization hints, and CPR/CSR

Pipelines over `data/producer` (such as `prod-map` and `prod-fold`) fuse into a single state machine, eliminating intermediate `Step` allocations while preserving pull boundaries and callback order:

<!-- cinch:run exit=0 -->
```cinch
import data/producer

step3: Nat -> Step Nat Nat
step3 k = case k of
  0 -> Yield 3 1
  1 -> Yield 5 2
  _ -> Done

src-p: Producer Nat Nat
src-p = Producer step3 0

double-n: Nat -> Nat
double-n x = nat-add x x

triple-n: Nat -> Nat
triple-n x = nat-add x (nat-add x x)

main: Int
main =
  let total = prod-fold 0 nat-add (prod-map double-n (prod-map triple-n src-p))
  in if total == 48 then 0 else 1
```

Inlining hints (such as `#[inline]` and `#[unroll]`) emit the corresponding LLVM hints without changing semantics; `#[inline(never)]` (also spelled `#[noinline]`) blocks both driver unfolding and Core inlining.

Compile-time `meta rule` passes can also insert programmatic advisories (such as `Inline` or `Specialize`) into `compiler/OptHint` for the optimizer (see [Chapter 14](14-staging-and-macros.md)).

## Constructed product and sum results

Alongside stream fusion, code generation removes short-lived constructor boxes across return boundaries:

- **Constructed Product Results (CPR):** functions whose tail leaves build the same 1 to 3 word single-constructor product return fields directly in registers when the caller immediately destructures the result.
- **Constructed Sum Results (CSR):** functions returning an eligible two-variant sum with 0 to 2 uniform-word payloads (`Option`, `Result`, and user two-constructor types) return unboxed in a `{ i8, i64 }` or `{ i8, i64, i64 }` register aggregate with exact Perceus reference counting, keeping a standard boxed wrapper for escaping or higher-order uses (see [type layout](24-type-layout.md#constructed-sum-results-csr)).

## Target-gated and capability-gated rewrites

Attach `#[rewrite(target = ...)]` or constrain a capability head on a `#[rewrite]` lemma so the transformation fires only when the active `--target` profile or call-site capability matches (`meta/target`):

<!-- cinch:run exit=0 -->
```cinch
scalar: Ref region (Vec n U32) -> U32
scalar _ = 0

simd-sum: VecU32Target t w => Ref region (Vec n U32) -> U32
simd-sum _ = 0

signature SumProofs
  scalar-to-simd: (vectors: VecU32Target t w) => (xs: Ref region (Vec n U32)) -> Eq (scalar xs) (simd-sum @{vectors = vectors} xs)

#[rewrite(target = Arm64Neon)]
proof sum-wrap32-vector: (vectors: VecU32Target t w) => (xs: Ref region (Vec n U32)) -> Eq (scalar xs) (simd-sum @{vectors = vectors} xs)
sum-wrap32-vector xs = scalar-to-simd xs

in-scope: VecU32Target t w => Ref region (Vec n U32) -> U32
in-scope xs = scalar xs

no-scope: Ref region (Vec n U32) -> U32
no-scope xs = scalar xs

main: Int
main = 0
```

When the rule fires, `target.conditions` records `discharged: true` and `assumptions.declared` records `main/scalar-to-simd`.

# Guarantees, bounds, and current limits

| Transformation | Bound / safety invariant |
| --- | --- |
| Call unfolding | Bounded by profile `fuel` and `measure` plus the termination whistle. |
| Known-constructor `case` folding | Dead arms drop cleanly; surviving branch weights keep their proportions. |
| Dictionary specialization | Static dictionaries lower to direct calls while preserving effect and capability rules. |
| Pure primitive folding | Constant-folded faults stay faults; nothing is dropped silently. |
| `data/producer` fusion | Preserves effect ordering and pull boundaries. |
| `#[rewrite]` / `compiler/RewriteRule` | Respects all barriers and passes post-optimization residual rechecking. |

Driving stops immediately at seven safety barriers:

- A non-empty effect row whose result is inspected.
- An opaque `foreign` boundary.
- A `%1` or `%aff` value that unfolding would duplicate or drop.
- A memo cell or thunk whose allocation would reorder relative to its demand.
- A `corec` value whose `delay` guard would be stripped.
- `%0` erased proof evidence.
- An unproved refinement obligation.

Every optimized residual passes a full recheck (`trust.level = 2`, `full-recheck`), leaving dependent modules' compiled interfaces unchanged. The default fuel and measure bounds (8 and 8) apply across all five primary macOS, Linux, and WebAssembly CLI targets.

<span class="support-tag support-tag--planned">Coming soon</span> **Handler-vtable specialization and step certificates.** Specializing statically known `handle` clauses across `do` and task boundaries, as well as independently checkable per-step certificates above `trust.level = 2`, remain planned.

For a guided walkthrough, see the [rewrites and performance tutorial](../learn/19-rewrites-and-performance.md).
