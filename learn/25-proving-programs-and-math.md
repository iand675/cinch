# 25. Proving Programs and Mathematics

> **No prerequisites beyond basic algebra and functions.** Everything in this chapter uses **100% plain ASCII** — no special Unicode math symbols, no LaTeX keyboard shortcuts, and no prior experience with Lean, Coq, or Verus required.

If a unit test checks that your function works on *one* input (say, `x = 5`), a **proof** checks that your property holds for *every possible input* — all `Int`s, all `Nat`s, all valid buffer lengths — **before your program ever runs**, with **zero runtime cost**. Every proof is erased during compilation.

This chapter takes you from a one-line arithmetic proof to verifying real systems invariants (like lease managers and bounds-checked buffers) and porting mathematics or physics libraries from Lean 4 or Verus.

---

## 1. Logical Vocabulary (Pure ASCII + Optional Unicode)

Cinch never requires Unicode symbols — every proof can be written in **100% pure ASCII** — and also accepts standard Unicode math aliases whenever you prefer them (or are pasting directly from Lean 4 / Mathlib):

| Concept | Pure ASCII (primary) | Optional Unicode | Read aloud as |
| --- | --- | --- | --- |
| Equality | `a == b` (or `Eq a b`) | `a == b` | "`a` equals `b`" |
| Inequality | `a /= b`, `a <= b`, `a < b`, `a >= b`, `a > b` | `≠`, `≤`, `<`, `≥`, `>` | "not equal", "at most", ... |
| Power (exponent) | `x^2`, `(a + b)^3` | `x^2` | "`x` squared", "`(a + b)` cubed" |
| Divisibility | `d %\| n` | `d ∣ n` | "`d` divides `n`" |
| Multiplication | `a * b` | `a × b` | "`a` times `b`" |
| Logical AND | `p && q` | `p ∧ q` | "`p` and `q`" |
| Logical OR | `p \|\| q` | `p ∨ q` | "`p` or `q`" |
| Logical NOT | `Not p` | `¬p` | "not `p`" |
| Function / arrow | `A -> B` | `A → B` | "`A` to `B`" |
| Implication | `p ==> q` | `p ⇒ q` | "if `p`, then `q`" |
| Equivalence (iff) | `p <-> q` | `p ↔ q` | "`p` if and only if `q`" |
| Universal quantifier | `forall (x :: T). p` | `∀ (x :: T). p` | "for every `x` of type `T`, `p` holds" |
| Existential quantifier | `exists (x :: T). p` | `∃ (x :: T). p` | "there exists some `x` of type `T` such that `p` holds" |
| Reverse rewrite | `<- h` | `← h` | "rewrite right-to-left using `h`" |

---

## 2. Your First Proofs: `norm_num`, `omega`, and `ring`

A theorem in Cinch is declared with `proof`. Its type states the mathematical claim, and its body supplies a proof using `by <tactic>`:

```cinch
module FirstProofs where

  -- 1. Concrete arithmetic facts: `norm_num` evaluates ground expressions exactly.
  proof pythagorean-triple :: 3^2 + 4^2 == 5^2
  proof pythagorean-triple = by norm_num

  -- 2. Linear integer/natural arithmetic: `omega` solves linear inequalities & equalities.
  proof triangle-step :: (x :: Nat) -> (y :: Nat) -> (h :: x <= y) -> x + 1 <= y + 2
  proof triangle-step x y h = by omega

  -- 3. Polynomial algebra: `ring` normalizes any expression built from +, -, *, ^.
  proof binomial-square :: (a :: Int) -> (b :: Int) ->
    (a + b)^2 == a^2 + 2 * a * b + b^2
  proof binomial-square a b = by ring
```

### Which arithmetic tactic should I reach for first?

| Goal shape | Tactic | Example |
| --- | --- | --- |
| Concrete numbers (`3*3 + 4*4 == 5*5`) | `by norm_num` | Ground arithmetic & booleans |
| Linear inequalities / `Nat` bounds | `by omega` | `x <= y ==> 2 * x + 1 <= 2 * y + 2` |
| Polynomial identity (`+`, `-`, `*`) | `by ring` | `(a - b) * (a + b) == a * a - b * b` |
| Sign / non-negativity / sum of squares | `by positivity` | `0 < x * x + y * y + 1`, `2 * a * b <= a * a + b * b` |
| Linear arithmetic + polynomial cleanup | `by linarith` | Combines `ring_nf` with linear solving |
| Nonlinear inequalities with hypotheses | `by nlinarith` | `0 <= a && 0 <= b ==> 0 <= a * b` |

If a claim is **false** (for instance, `Eq ((a + b) * (a + b)) (a * a + b * b)`), the compiler rejects it — no tactic can ever prove a false statement.

---

## 3. Readable Step-by-Step Proofs: `calc`, `have`, and `assert ... by`

When a proof takes more than one mental jump, write it the way you would on a whiteboard.

### Equational and inequality chains with `calc`

A `calc` block chains steps where each line justifies one hop and `_` repeats the previous right-hand side:

```cinch
  -- Torricelli's kinematics identity: v^2 - v0^2 = 2 * a * dx (scaled by 2)
  proof torricelli :: (v0 :: Int) -> (a :: Int) -> (t :: Int) ->
    (v0 + a * t)^2 - v0^2 == a * (2 * v0 * t + a * t^2)
  proof torricelli v0 a t = calc
    (v0 + a * t)^2 - v0^2 == v0^2 + 2 * v0 * a * t + a^2 * t^2 - v0^2 by ring
    _ == 2 * v0 * a * t + a^2 * t^2 by ring
    _ == a * (2 * v0 * t + a * t^2) by ring
```

`calc` works with `==`, `<=`, `<`, `>=`, and `>`, and automatically combines transitive relations (for example, `a <= b` followed by `b < c` proves `a < c`).

### Local helper facts with `have ... by`

Use `have name :: Prop by tactic` on its own line to introduce an intermediate lemma in scope for the rest of the proof:

```cinch
  -- 2D Cauchy-Schwarz inequality: (a*c + b*d)^2 <= (a^2 + b^2)*(c^2 + d^2)
  proof cauchy-schwarz-dim2 :: (a :: Int) -> (b :: Int) -> (c :: Int) -> (d :: Int) ->
    (a * c + b * d)^2 <= (a^2 + b^2) * (c^2 + d^2)
  proof cauchy-schwarz-dim2 a b c d =
    have lagrange :: (a^2 + b^2) * (c^2 + d^2) - (a * c + b * d)^2 == (a * d - b * c)^2 by ring
    have sq-nonneg :: 0 <= (a * d - b * c)^2 by positivity
    by nlinarith
```

### Verus-style inline `assert ... by` inside executable code

Inside ordinary runtime functions, `assert Prop by tactic` checks a fact at compile time, puts it into scope for subsequent refinement checks (like `Fin` array bounds), and **erases completely at runtime**:

```cinch
  -- Verified lease helper: prove the remaining lease budget is strictly positive.
  type PosNat = refine (rem :: Nat) with 0 < rem

  safe-remaining-budget :: (now :: Nat) -> (expires-at :: Nat) -> (margin :: Nat) ->
    Option PosNat
  safe-remaining-budget now expires-at margin =
    if now + margin < expires-at then
      assert 0 < expires-at - now by omega
      Some (expires-at - now)
    else
      None
```

No semicolons or `in` keywords needed — just write the next line underneath (like Lean 4 or ordinary Cinch layout).

---

## 4. Structured Logic Tactics (`by` blocks)

When a goal involves `==>`, `<->`, `&&`, `||`, `forall`, `exists`, or `Not`, put each step on its own indented line after `by` (no braces or semicolons needed):

| Step | What it does |
| --- | --- |
| `intro` / `intro h` | Moves the left side of `p ==> q` or binder of `forall (x :: T). p` into your assumptions |
| `intros` | Introduces all leading `==>` and `forall` binders at once |
| `split` / `constructor` | Splits `p && q` into two subgoals `p` and `q`, or `p <-> q` into `p ==> q` and `q ==> p` |
| `left` / `right` | Chooses the left or right branch of `p || q` |
| `use e` / `witness e` | Supplies the witness `e` for `exists (x :: T). p` (checking `e >= 0` automatically when `T` is `Nat`) |
| `cases h` | Destructs a hypothesis `h`: splits `p || q` into two cases, unpacks `p && q`, `p <-> q`, or `exists (x :: T). p` |
| `unfold Name` | Expands a user-defined `prop Name` in the goal and hypotheses |
| `rw [h]` / `rw [<- h]` | Rewrites using equality `h` left-to-right or right-to-left |
| `simp` / `simp [l1, <- l2]` | Simplifies using algebra rules and `#[simp]` lemmas |
| `assumption` | Closes the goal if it already matches a hypothesis |
| `contradiction` | Closes any goal if hypotheses are contradictory (e.g., `p` and `Not p`, or `False`) |
| `exfalso` | Changes any goal to `False` |
| `by_contra` | Proof by contradiction: assumes `Not goal` and changes goal to `False` |

### Example: proving a logical equivalence (`<->`)

```cinch
  proof and-comm-iff :: (a :: Int) -> (b :: Int) ->
    (a <= b && 0 <= a) <-> (0 <= a && a <= b)
  proof and-comm-iff a b = by
    split
    intro h
    cases h
    split
    assumption
    assumption
    intro h
    cases h
    split
    assumption
    assumption
```

---

## 5. Defining Your Own Predicates: `prop` and `data ... :: Prop`

### Named predicates with `prop`

Use `prop` to name reusable mathematical definitions (or use built-in infix `%|` / `∣` for divisibility):

```cinch
  prop IsEven (n :: Int) = exists (k :: Int). n == 2 * k

  proof six-is-even :: IsEven 6
  proof six-is-even = by
    unfold IsEven
    use 3
    norm_num

  proof three-divides-twelve :: 3 %| 12
  proof three-divides-twelve = by
    use 4
    norm_num
```

### Inductive propositions with `data ... :: Prop`

When a property is defined inductively by inference rules (just like Lean's `inductive Even : Nat -> Prop`), annotate a `data` declaration with `:: Prop`. Its constructors are erased proof terms:

```cinch
  data EvenInd (n :: Nat) :: Prop where
    EvenZero :: EvenInd 0
    EvenStep :: (k :: Nat) -> EvenInd k -> EvenInd (k + 2)

  proof four-is-even-ind :: EvenInd 4
  proof four-is-even-ind = EvenStep 2 (EvenStep 0 EvenZero)
```

---

## 6. High-Powered Automation: `#[simplify]` / `#[simp]`, `grind`, and `bv_decide`

- **`#[simplify]` (or `#[simp]`) lemmas**: Mark a verified `proof` with `#[simplify]` to add it to the module's head-indexed automatic rewrite database so `by simplify` (or `by simp`), `by { simplify; omega }`, and normal refinement checks apply it automatically.
  - **Conditional rewriting with `omega` + recursive `simplify` discharge**: A `#[simplify]` lemma may have `Prop` preconditions (e.g. `(x > 0) -> clamp-pos x == x`). Whenever its left-hand side matches, Cinch automatically discharges each precondition using bounded recursive `simplify` **or** `omega` against the current hypothesis context.
  - **Contextual subterm simplification**: Inside `P ==> Q`, `P && Q`, and `P || Q`, Cinch assumes `P` (or `Not P` for `||`) while simplifying `Q`.
  - **Targeted simplification**:
    - `by simplify [lem1, <- lem2]` — simplify with extra lemmas in addition to the ambient `#[simplify]` database.
    - `by simplify only [lem1, lem2]` — simplify using **only** the listed lemmas (ignoring ambient `#[simplify]` rules for fast, deterministic proofs).
    - `by simplify all` / `by simp_all` / `by simplify at *` — inter-reduce all hypotheses and the goal to a fixpoint.
    - `by simplify at h` — simplify hypothesis `h` using the other hypotheses and rewrite rules.

```cinch
  #[simplify]
  proof clamp-pos-gt-zero :: (x :: Int) -> (x > 0) -> clamp-pos x == x
  proof clamp-pos-gt-zero x h = by omega

  proof ctx-demo :: (x :: Int) -> (x > 3) ==> (clamp-pos x == x)
  proof ctx-demo x = by simplify

  proof all-demo :: (x :: Int) -> (y :: Int) -> (x == 2) -> (y == x + 3) -> y == 5
  proof all-demo x y h1 h2 = by simplify all
```

- **`by grind`**: Combines congruence closure, linear arithmetic, automatic peeling of top-level `forall`/`==>`, and bounded E-matching over universal hypotheses:

```cinch
  proof grind-forall-inst :: (f :: Nat -> Nat) ->
    (h :: forall (x :: Nat). Eq (f x) (x + 1)) ->
    Eq (f 5) 6
  proof grind-forall-inst f h = by grind
```

- **`by bv_decide`**: Bit-blasts fixed-width machine-integer (`U8`/`U32`/`U64`/`I32`/`I64`) identities and bitwise arithmetic to a verified SAT/LRAT proof certificate.

---

## 7. Gradual Verification and Trust Boundaries: `by todo` and `axiom`

Real projects are built incrementally. Cinch gives you two explicit, **100% auditable** escape hatches, both restricted strictly to erased `Prop` positions (they can never fabricate a runtime value):

1. **`by todo "reason"`** — Defer an unfinished proof while sketching your design. Emits a compiler warning, records the exact obligation in `.manifest.json`, and is rejected under `--deny-todo` or `--jpl`.
2. **`axiom name :: Prop`** — Postulate a foundational axiom (such as classical excluded middle or quotient soundness). Erased at runtime and recorded in the build's trust manifest so reviewers can audit every axiom a binary depends on:

```cinch
  axiom classical-em :: (p :: Prop) -> p || Not p
```

---

## 8. Interactive Proof Inspection (`cinch proof-state`)

Both humans and AI coding agents work fastest when they can inspect the live proof goal state at any line of a file without running a full IDE. Use the `cinch proof-state` CLI command:

```bash
# Human-readable Lean-style goal view for every proof site in a file
cinch proof-state examples/proofs/MathAlgebra.cinch

# Filter to a specific line number
cinch proof-state examples/proofs/MathAlgebra.cinch --line 49

# Structured JSON output for editors and AI agents
cinch proof-state examples/proofs/MathAlgebra.cinch --json
```

If you use an editor connected to `cinch lsp`, hovering over any `by ...`, `by todo`, or failed proof site shows the exact same live hypotheses, goal proposition, and tactic step outcomes.

---

## 9. Rosetta Stone: Porting from Lean 4 and Verus to Cinch

If you (or an AI assistant) are porting a library from **Lean 4** (Mathlib, physics, CS) or **Verus** (verified systems Rust), use this direct mapping:

| Lean 4 | Verus (Rust) | Cinch (Pure ASCII) |
| --- | --- | --- |
| `theorem f (a b : Int) : P := by ...` | `proof fn f(a: int, b: int) ensures P { ... }` | `proof f :: (a :: Int) -> (b :: Int) -> P` / `proof f a b = by ...` |
| `∀ x : T, P` | `forall\|x: T\| P` | `forall (x :: T). P` |
| `∃ x : T, P` | `exists\|x: T\| P` | `exists (x :: T). P` |
| `P → Q` | `P ==> Q` | `P ==> Q` |
| `P ↔ Q` | `P <==> Q` | `P <-> Q` |
| `P ∧ Q` / `P ∨ Q` / `¬P` | `P && Q` / `P \|\| Q` / `!P` | `P && Q` / `P \|\| Q` / `Not P` |
| `def IsEven (n : Int) : Prop := ...` | `spec fn is_even(n: int) -> bool` | `prop IsEven (n :: Int) = ...` |
| `inductive Even : Nat → Prop` | *(encoded via spec predicates)* | `data Even (n :: Nat) :: Prop where ...` |
| `axiom em : ∀ p, p ∨ ¬p` | `#[verifier::external_body]` | `axiom em :: (p :: Prop) -> p \|\| Not p` |
| `have h : P := by t` | `assert(P) by { ... };` | `have h :: P by t` / `assert P by t` |
| `calc a = b := by t1; _ = c := by t2` | `calc! { (==) a; == { ... } b; == { ... } c; }` | `calc` (indented steps, no semicolons) |
| `by ring` / `by positivity` / `by norm_num` | `by (nonlinear_arith)` / `by (compute)` | `by ring` / `by positivity` / `by norm_num` |
| `by omega` / `by linarith` / `by nlinarith` | `by (linear_arith)` / `by (nonlinear_arith)` | `by omega` / `by linarith` / `by nlinarith` |
| `by grind` / `by bv_decide` | `by (bit_vector)` | `by grind` / `by bv_decide` |
| `by simp [h]` / `by rw [← h]` | `reveal(...)` / `broadcast use ...` | `by simp [h]` / `by rw [<- h]` |
| `sorry` | `assume(false)` | `by todo "reason"` |
| `@[simp]` | `broadcast proof fn` | `#[simp]` |

### Worked Porting Walkthrough (Lean 4 -> Cinch)

Suppose you have this Lean 4 theorem:

```lean
theorem brahmagupta_fibonacci (a b c d : Int) :
    (a^2 + b^2) * (c^2 + d^2) = (a*c - b*d)^2 + (a*d + b*c)^2 := by
  ring
```

Porting it to Cinch is nearly 1-to-1:

```cinch
  proof brahmagupta-fibonacci :: (a :: Int) -> (b :: Int) -> (c :: Int) -> (d :: Int) ->
    (a^2 + b^2) * (c^2 + d^2) == (a * c - b * d)^2 + (a * d + b * c)^2
  proof brahmagupta-fibonacci a b c d = by ring
```

See the complete runnable showcase libraries in the repository:
- [`examples/proofs/MathAlgebra.cinch`](../examples/proofs/MathAlgebra.cinch) — polynomial identities, AM-GM, Cauchy-Schwarz, `prop Dvd`, `data ... :: Prop`, `axiom`.
- [`examples/proofs/PhysicsMechanics.cinch`](../examples/proofs/PhysicsMechanics.cinch) — Torricelli kinematics, kinetic/spring energy non-negativity, Koenig's two-body theorem.
- [`examples/proofs/SystemsVerifiedLease.cinch`](../examples/proofs/SystemsVerifiedLease.cinch) — Verus-style verified lease kernel with `assert ... by`, `have ... by`, and refinement types.
- [`examples/proofs/VerifiedMutableBuffer.cinch`](../examples/proofs/VerifiedMutableBuffer.cinch) — carrying proofs through `refSet` mutations, disjoint region framing, erased invariants, linear typestate, and auto-`#[simp]` refinements.

---

## 9a. Carrying Proofs Through Mutations

Mutable cells (`Mut r Nat`) work seamlessly with Cinch's proof engine:

- **Post-write facts**: `refSet m v` automatically establishes the fresh fact `copyOut m == v` at the post-write epoch, while invalidating any stale pre-write facts about `m`'s region `r`.
- **Read-modify-write**: bind `let old = copyOut m` before writing `refSet m (old + 1)` — facts about the immutable local `old` survive the write, and combine with the fresh `copyOut m == old + 1`.
- **Disjoint region framing**: writing to `m2 :: Mut r2 Nat` preserves every live fact about `m1 :: Mut r1 Nat`.
- **Soundness**: a subsequent write to the same region invalidates earlier post-write facts, and self-referential writes like `refSet m (copyOut m + 1)` never fabricate `copyOut m == copyOut m + 1`.

```cinch
  advance-cursor :: forall r. (cursor :: Mut r Nat) -> Option (Fin 16)
  advance-cursor cursor =
    let old = copyOut cursor
    in if old < 15 then
      let u = refSet cursor (old + 1)
      in Some (Fin (copyOut cursor) (by omega))
    else None
```

---

## 9b. Bug vs. Proof: Counterexamples & the Gradual Ladder

When an arithmetic or logic tactic fails, Cinch runs a fast bounded small-domain evaluator over the goal and live hypotheses:
- If a small assignment falsifies the goal, the compiler prints **`counterexample: x = 1, y = 1 falsifies the goal`** — immediately telling you the statement (or code) has a real bug.
- If no small counterexample exists, it tells you **`no small counterexample found in N samples`** and suggests stronger tactics (`by ring`, `by nlinarith`, `by positivity`, `by simp`).

While prototyping, you can also climb the **gradual verification ladder**:
- `by fuzz` and `by bounded` evaluate the property over a small domain at compile time. If any sample falsifies the goal, **compilation fails immediately with the concrete counterexample**. If all samples pass, Cinch records an honest gradual-verification entry in the build manifest (and refuses under `--deny-todo` or `#[profile "jpl"]` so tested properties are never confused with universal proofs).
- Marking a lemma `#[simplify]` (or its Lean-compatible shorthand `#[simp]`) registers it as an automatic rewrite rule for `by simplify` / `by simp` **and** propagates it automatically into normal refinement-type obligations (`refine (x :: Nat) with ...`), so everyday callers inherit your proven invariants without writing explicit `by` blocks. Built-in `simplify` rules cover arithmetic/algebraic cancellation, `Nat` non-negativity & positivity (`0 <= n`, `0 < n + 1`, `n + 1 /= 0`, `n <= 0 -> n == 0`), squares (`0 <= x * x`), propositional logic (De Morgan, absorption, unit resolution), and one-point quantifier elimination (`forall x. x == e ==> P x`, `exists x. x == e && P x`).

---

## 10. Exercises

1. **Algebra (`ring`)**: Prove the difference-of-cubes identity for all `a, b :: Int`:
   `a^3 - b^3 == (a - b) * (a^2 + a * b + b^2)`.
2. **Inequality (`positivity`)**: Prove `0 < (x - y)^2 + 1` for all `x, y :: Int`.
3. **Divisibility (`%|` + `use`)**: Prove `5 %| 35`.
4. **Executable assertion (`assert ... by`)**: Write `clamp-above :: (x :: Nat) -> (y :: Nat) -> (h :: x <= y) -> Nat` that asserts `0 <= y - x by omega` and returns `y - x`.

<details>
<summary>Answers</summary>

```cinch
module Exercises25 where

  proof diff-of-cubes :: (a :: Int) -> (b :: Int) ->
    a^3 - b^3 == (a - b) * (a^2 + a * b + b^2)
  proof diff-of-cubes a b = by ring

  proof shifted-diff-sq :: (x :: Int) -> (y :: Int) -> 0 < (x - y)^2 + 1
  proof shifted-diff-sq x y = by positivity

  proof thirty-five-mult-5 :: 5 %| 35
  proof thirty-five-mult-5 = by
    use 7
    norm_num

  clamp-above :: (x :: Nat) -> (y :: Nat) -> (h :: x <= y) -> Nat
  clamp-above x y h =
    assert 0 <= y - x by omega
    y - x
```

</details>
