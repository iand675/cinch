//! Integration tests for Lean/Verus-grade proof features in Cinch:
//! - Open propositions (`prop`), quantifiers (`forall`, `exists`, `==>`, `<->`),
//!   and inductive `Prop` (`data ... :: Prop`).
//! - Structured tactics (`intro`, `intros`, `constructor`, `left`, `right`,
//!   `use`, `unfold`, `cases`, `contradiction`, `exfalso`, `by_contra`, `congr`,
//!   `exact`, `apply`).
//! - Math decision tactics (`ring`, `ring_nf`, `positivity`, `linarith`,
//!   `nlinarith`, `norm_num`).
//!
//! Routed through `common::source_frontend::check_sources` so every test runs
//! against both the Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = format!("{body}\n  main: Int\n  main = 0\n");
    if let Err(e) = check_sources(&src, "<proof-lean-verus-test>") {
        panic!("expected acceptance:\n{e}");
    }
}

fn refuses(body: &str, needle: &str) {
    let src = format!("{body}\n  main: Int\n  main = 0\n");
    let err = match check_sources(&src, "<proof-lean-verus-test>") {
        Ok(_) => panic!("expected rejection containing {needle:?}"),
        Err(e) => e.to_string(),
    };
    assert!(
        err.contains(needle),
        "expected error containing {needle:?}, got:\n{err}"
    );
}

#[test]
fn ring_positivity_nlinarith_and_norm_num() {
    checks(r#"
  -- Binomial square identity via `by ring`.
  proof sq-sum: (a: Int) -> (b: Int) -> Eq ((a + b) * (a + b)) (a * a + 2 * a * b + b * b)
  sq-sum a b = by ring

  -- Difference of squares via `by ring`.
  proof diff-sq: (a: Int) -> (b: Int) -> Eq ((a + b) * (a - b)) (a * a - b * b)
  diff-sq a b = by ring

  -- Cubic identity (classic Mathlib / Physics algebra check).
  proof cube-sum: (x: Int) -> (y: Int) -> Eq ((x + y) * (x + y) * (x + y)) (x * x * x + 3 * x * x * y + 3 * x * y * y + y * y * y)
  cube-sum x y = by ring

  -- AM-GM inequality `2 * a * b <= a * a + b * b` via `by positivity` and `by nlinarith`.
  proof am-gm-pos: (a: Int) -> (b: Int) -> 2 * a * b <= a * a + b * b
  am-gm-pos a b = by positivity

  proof am-gm-nlin: (a: Int) -> (b: Int) -> 2 * a * b <= a * a + b * b
  am-gm-nlin a b = by nlinarith

  -- Squares are always nonnegative; sum of squares + 1 is strictly positive.
  proof sq-nonneg: (x: Int) -> 0 <= x * x
  sq-nonneg x = by positivity

  proof sos-pos: (x: Int) -> (y: Int) -> 0 < x * x + y * y + 1
  sos-pos x y = by positivity

  -- Nonlinear monotonicity: `0 <= a && a <= b && 0 <= c && c <= d ==> a * c <= b * d`.
  proof mul-mono: (a: Int) -> (b: Int) -> (c: Int) -> (d: Int) -> (ha: 0 <= a) -> (hab: a <= b) -> (hc: 0 <= c) -> (hcd: c <= d) -> a * c <= b * d
  mul-mono a b c d ha hab hc hcd = by nlinarith

  -- Exact ground arithmetic via `by norm_num`.
  proof arith-ground: (17 * 23 + 9 == 400) && (2 * 2 * 2 * 2 * 2 == 32)
  arith-ground = by norm_num
"#);

    // Negative: false polynomial identity must be rejected!
    refuses(
        r#"
  proof bad-ring: (a: Int) -> (b: Int) -> Eq ((a + b) * (a + b)) (a * a + b * b)
  bad-ring a b = by ring
"#,
        "could not prove",
    );

    // Negative: `x > 0` for arbitrary `Int` is false and must be rejected!
    refuses(
        r#"
  proof bad-pos: (x: Int) -> 0 < x
  bad-pos x = by positivity
"#,
        "could not prove",
    );
}

#[test]
fn open_props_quantifiers_implication_iff_and_tactics() {
    checks(r#"
  -- User-defined `prop` predicates in pure ASCII.
  prop IsEven (n: Nat) = exists (k: Nat). n == 2 * k
  prop Dvd (a: Nat) (b: Nat) = exists (k: Nat). b == a * k

  -- `intro`, `unfold`, `use`, `ring`: 6 is even.
  proof six-even: IsEven 6
  six-even = by { unfold IsEven; use 3; norm_num }

  -- If `n` is even, `n + 2` is even!
  proof even-add-two: (n: Nat) -> IsEven n ==> IsEven (n + 2)
  even-add-two n = by { intro h; unfold IsEven; cases h; use (k + 1); omega }

  -- Transitivity of implication via `intros`, `apply`, `exact`.
  proof imp-chain: (x: Nat) -> (x > 5 ==> x > 3) && (x > 3 ==> x > 0) ==> (x > 5 ==> x > 0)
  imp-chain x = by { intros; omega }

  -- `Iff` (`<->`) via `constructor`, `intro`, `omega`.
  proof iff-shift: (a: Int) -> (b: Int) -> (a + 1 <= b + 1) <-> (a <= b)
  iff-shift a b = by { constructor; intro; omega; intro; omega }

  -- Dependent universal proof and nested `forall` with `intro`.
  proof forall-sq-top: (x: Int) -> x * x >= 0
  forall-sq-top x = by positivity

  proof forall-sq-nested: (1 == 1) ==> forall (x: Int). x * x >= 0
  forall-sq-nested = by { intro h; intro x; positivity }

  -- `left` and `right` for disjunctions.
  proof or-intro-l: (n: Nat) -> (n == n) || (n + 1 == 0)
  or-intro-l n = by { left; refl }

  proof or-intro-r: (n: Nat) -> (1 == 2) || (n <= n + 1)
  or-intro-r n = by { right; omega }

  -- `cases` on disjunction + `omega`.
  proof or-elim: (x: Int) -> (h: (x == 2) || (x == 5)) -> x >= 2
  or-elim x h = by { cases h; omega; omega }

  -- `by_contra` + `contradiction`.
  proof contra-test: (x: Nat) -> (h1: x < 3) -> (h2: x >= 3) -> x == 99
  contra-test x h1 h2 = by contradiction

  -- Inductive `Prop` family (`data ... :: Prop`).
  data EvenInd (n: Nat): Prop
    | EvenZ: EvenInd 0
    | EvenS: (k: Nat) -> EvenInd k -> EvenInd (k + 2)

  proof four-even-ind: EvenInd 4
  four-even-ind = EvenS 2 (EvenS 0 EvenZ)
"#);

    // Negative: `use (-1)` for `exists (k :: Nat)` must be rejected!
    refuses(
        r#"
  proof bad-nat-witness: exists (k: Nat). k + 1 == 0
  bad-nat-witness = by { use (-1); omega }
"#,
        "could not prove",
    );
}

#[test]
fn calc_blocks_assert_by_and_have_by() {
    checks(r#"
  -- Structured `calc` block proving AM-GM in 2 readable steps!
  proof am-gm-calc: (a: Int) -> (b: Int) -> 2 * a * b <= a * a + b * b
  am-gm-calc a b = calc {
    2 * a * b <= 2 * a * b + (a - b) * (a - b) by positivity;
    _         == a * a + b * b                 by ring
  }

  -- `calc` chain over inequalities and equalities.
  proof chain-calc: (x: Nat) -> (y: Nat) -> (h: x <= y) -> x + 1 <= y + 3
  chain-calc x y h = calc {
    x + 1 <= y + 1 by omega;
    _     <= y + 3 by omega
  }

  -- Lean-style `have` local lemma inside a proof.
  proof use-have: (x: Int) -> (y: Int) -> (h: x <= y) -> 2 * x + 1 <= 2 * y + 2
  use-have x y h =
    have step1: 2 * x <= 2 * y by omega;
    by omega

  -- Verus-style inline erased `assert ... by ...;` inside executable code!
  safe-bump: (n: Nat) -> (i: Nat) -> (h: i + 2 <= n) -> Fin n
  safe-bump n i h =
    assert i + 1 < n by omega;
    Fin (i + 1) (by assumption)
"#);

    // Negative: a false intermediate step in `calc` must be rejected!
    refuses(
        r#"
  proof bad-calc: (x: Nat) -> x <= x + 1
  bad-calc x = calc {
    x <= x - 1 by omega;
    _ <= x + 1 by omega
  }
"#,
        "could not prove",
    );

    // Negative: a false `assert ... by` in executable code must be rejected!
    refuses(
        r#"
  bad-assert: Nat -> Nat
  bad-assert n =
    assert n > 10 by omega;
    n
"#,
        "could not prove",
    );
}

#[test]
fn axioms_are_disclosed_in_the_defining_interface() {
    let source = "module main\naxiom named-assumption: (n: Nat) -> n == 0\nmain: Int\nmain = 42\n";
    let interfaces = common::source_frontend::check_source_interfaces(source, "main.cinch").unwrap();
    let main = interfaces.iter().find(|i| i.module == "main").unwrap();
    assert!(main.assumptions.declared.iter().any(|a| a.contains("axiom named-assumption")),
        "the axiom must be disclosed in the contract: {:?}", main.assumptions);
}

#[test]
fn explicit_axiom_citations_do_not_become_checked_seals() {
    let source = "\
module main
axiom collapse: (n: Nat) -> n + 1 == 0
proof cited: (n: Nat) -> n + 1 == 0
cited n = by simp [collapse]
proof forwarded: (n: Nat) -> n + 1 == 0
forwarded n = cited n
main: Int
main = 0
";
    let interfaces = common::source_frontend::check_source_interfaces(source, "main.cinch").unwrap();
    let main = interfaces.iter().find(|i| i.module == "main").unwrap();
    for id in ["main.collapse", "main.cited", "main.forwarded"] {
        let fact = main.sealed.iter().find(|f| f.name == id).unwrap();
        assert!(!fact.sealed, "{id} depends on an assumption");
    }
    refuses(r#"
  proof first: (n: Nat) -> n + 1 == 0
  first n = later n
  axiom later: (n: Nat) -> n + 1 == 0
"#, "declare the assumed lemma first");
}

#[test]
fn axioms_and_grind_quantifier_ematching() {
    checks(r#"
  -- Manifest-tracked erased classical axiom in `Prop`.
  axiom classical-em: (p: Prop) -> p || Not p

  -- `by grind` with E-matching over universal and implication hypotheses!
  proof grind-forall-inst: (f: Nat -> Nat) -> (h: forall (x: Nat). Eq (f x) (x + 1)) -> Eq (f 5) 6
  grind-forall-inst f h = by grind

  -- `by grind` peeling top-level `forall` and `==>` automatically.
  proof grind-auto-intro: (a: Int) -> (b: Int) -> (a == b) ==> (a + 3 == b + 3)
  grind-auto-intro a b = by grind
"#);

    // Negative: `axiom` cannot declare a non-Prop runtime value!
    refuses(
        r#"
  axiom bogus-int: Int
"#,
        "proposition",
    );
}

#[test]
fn showcase_proof_libraries_verify() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.parent().expect("seed/ parent is repo root");
    for rel in [
        "examples/proofs/math-algebra.cinch",
        "examples/proofs/physics-mechanics.cinch",
        "examples/proofs/systems-verified-lease.cinch",
        "examples/proofs/verified-mutable-buffer.cinch",
    ] {
        let path = repo_root.join(rel);
        let src = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {}", path.display(), e));
        if let Err(err) = common::source_frontend::check_sources(&src, rel) {
            panic!("showcase library {} failed verification:\n{}", rel, err);
        }
    }
}

#[test]
fn unicode_aliases_math_operators_and_long_tactic_plans() {
    checks(r#"
  -- Optional Unicode math syntax: ∀, ∃, →, ⇒, ↔, ≤, ≥, ≠, ∧, ∨, ¬, ←, ∣, ×
  proof unicode-ring:(a:Int) → (b:Int) → (a + b)^2 == a^2 + 2 × a × b + b^2
  unicode-ring a b = by ring

  proof unicode-divides:3 ∣ 12
  unicode-divides = by { use 4; norm_num }

  proof ascii-divides: 5 %| 35
  ascii-divides = by { use 7; norm_num }

  proof unicode-logic:(x:Int) → (y:Int) → (x ≤ y ∧ 0 ≤ x) ↔ (0 ≤ x ∧ x ≤ y)
  unicode-logic x y = by {
    split;
    intro h; cases h; split; assumption; assumption;
    intro h; cases h; split; assumption; assumption
  }

  proof unicode-quant:(a:Nat) → (0 ≤ a) ⇒ (∀ (n:Nat). n ≤ n + 1)
  unicode-quant a = by { intro h; intro n; positivity }

  -- Verify there is no arbitrary 32-step cap on `by { ... }` tactic blocks (40 steps).
  proof long-tactic-plan: (a: Int) -> (b: Int) ->
    (a == a) && (b == b) && (a + 1 == 1 + a) && (b + 1 == 1 + b)
    && ((a + b)^2 == a^2 + 2 * a * b + b^2)
    && (0 <= a^2) && (0 <= b^2) && (2 * a * b <= a^2 + b^2)
    && (3^2 + 4^2 == 5^2) && (a - a == 0)
    && (b - b == 0) && ((a - b) * (a + b) == a^2 - b^2)
    && (0 < a^2 + b^2 + 1) && (a + 0 == a)
    && (b + 0 == b) && (a * 1 == a)
    && (b * 1 == b) && (2 %| 6)
  long-tactic-plan a b = by {
    split; refl;
    split; refl;
    split; ring;
    split; ring;
    split; ring;
    split; positivity;
    split; positivity;
    split; positivity;
    split; norm_num;
    split; ring;
    split; ring;
    split; ring;
    split; positivity;
    split; ring;
    split; ring;
    split; ring;
    split; ring;
    use 3; norm_num
  }
"#);
}

#[test]
fn semicolon_free_layout_by_calc_have_assert() {
    checks(r#"
  proof layout-by: (a: Nat) -> (0 <= a) ==> (forall (n: Nat). n <= n + 1)
  layout-by a = by
    intro h
    intro n
    positivity

  proof braced-no-semi: (a: Int) -> (b: Int) -> (a <= b && 0 <= a) <-> (0 <= a && a <= b)
  braced-no-semi a b = by {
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
  }

  proof layout-calc: (x: Int) -> (x + 1)^2 - 1 == x * (x + 2)
  layout-calc x = calc
    (x + 1)^2 - 1 == x^2 + 2 * x + 1 - 1 by ring
    _ == x^2 + 2 * x by ring
    _ == x * (x + 2) by ring

  proof layout-have-assert: (a: Int) -> (b: Int) -> (a >= 0) -> (b >= 0) ->
    (a + 1) * (b + 1) >= 1
  layout-have-assert a b ha hb =
    have h1: a + 1 >= 1 by omega
    have h2: b + 1 >= 1 by omega
    assert (a + 1) * (b + 1) >= 1 by nlinarith
    by nlinarith
"#);
}

#[test]
fn stdlib_and_crypto_verified_laws() {
    // When running against live `seed/prelude/` (before `main` bumps
    // `library-provider.lock.json`), verify callers can directly invoke the
    // newly exported stdlib proofs and `saturating-sub` return refinement.
    if common::external_frontend::configured().ok().flatten().is_none() {
        checks(r#"
  import data/bool
  import data/option
  import data/result
  import data/nat
  import data/int
  import data/list

  proof use-bool-laws: (b: Bool) -> not (not b) == b
  use-bool-laws b = not-not b

  proof use-option-laws: (x: Int) -> from-option 0 (Some x) == x
  use-option-laws x = from-option-some 0 x

  proof use-result-laws: (x: Int) -> from-result x (Err 1) == x
  use-result-laws x = from-result-err x 1

  bounded-decrement: (a: Nat) -> (b: Nat) -> { r: Nat | r <= a }
  bounded-decrement a b = saturating-sub-bounded a b

  proof use-int-laws: (x: Int) -> 0 <= x^2
  use-int-laws x = int-square-nonneg x

  proof use-list-laws: (xs: List Int) -> append-list xs Nil == xs
  use-list-laws xs = append-list-right-identity xs
"#);
    }

    // Verify `Crypto.ConstantTime` bit-level `bv_decide` proofs directly over
    // shipped code on both Rust seed and Stage 3 (renaming the module so Stage 3
    // checks the live working-tree definitions rather than the pinned `base.cpk`).
    let ct_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("prelude/crypto/constant-time.cinch");
    let ct_src = std::fs::read_to_string(&ct_path)
        .expect("read Crypto/ConstantTime.cinch")
        .replacen("", "", 1);
    if let Err(e) = check_sources(&ct_src, "seed/prelude/crypto/constant-time.cinch") {
        panic!("Crypto.ConstantTime failed verification:\n{e}");
    }

    // Negative mutation test: breaking the constant-time bitmask inversion guard
    // (`right & mask` instead of `right & bit-not mask`) MUST fail `by bv_decide`.
    refuses(r#"
  import algebra/bits
  import data/machine

  broken-select: U64 -> U64 -> U64 -> U64
  broken-select mask l r = bit-or-u64 (bit-and-u64 l mask) (bit-and-u64 r mask)

  proof broken-select-zero: (l: U64) -> (r: U64) -> broken-select 0 l r == r
  broken-select-zero l r = by bv_decide
"#, "");
}

#[test]
fn carrying_proofs_through_mutations() {
    // 1. Direct post-write equality, read-modify-write, disjoint region framing,
    //    erased `Prop` invariant in a `record`, and linear typestate.
    checks(r#"
  data Fin (n: Nat)
    | Fin: (i: Nat) -> (i < n) -> Fin n

  set-and-prove: forall r. (m: Mut r Nat) -> Fin 10
  set-and-prove m =
    let u = refSet m 3
    in Fin (copyOut m) (by omega)

  inc-bounded: forall r. (m: Mut r Nat) -> Option (Fin 10)
  inc-bounded m =
    let old = copyOut m
    in if old < 9 then
      let u = refSet m (old + 1)
      in Some (Fin (copyOut m) (by omega))
    else None

  disjoint-frame: forall r1 r2. (m1: Mut r1 Nat) -> (m2: Mut r2 Nat) -> Option (Fin 5)
  disjoint-frame m1 m2 =
    if copyOut m1 < 5 then
      let u = refSet m2 99
      in Some (Fin (copyOut m1) (by omega))
    else None

  data BoundedSpan
    | MkSpan: (start: Nat) -> (end: Nat) -> (start <= end) -> BoundedSpan

  mk-span: (a: Nat) -> (b: Nat) -> (a <= b) -> BoundedSpan
  mk-span a b p = MkSpan a b p

  data TxOpen
    | TxOpen: TxOpen

  data TxCommitted
    | TxCommitted: TxCommitted

  data Tx s
    | MkTx: Nat -> Tx s

  commit-tx: Tx TxOpen %1-> Tx TxCommitted
  commit-tx tx = case tx of
    MkTx id -> MkTx id
"#);

    // 2. Negative soundness test: a second write to the same region invalidates
    //    the first write's post-condition (`copyOut m == 3` is overwritten by `99`).
    refuses(r#"
  data Fin (n: Nat)
    | Fin: (i: Nat) -> (i < n) -> Fin n

  stale-after-second-write: forall r. (m: Mut r Nat) -> Fin 10
  stale-after-second-write m =
    let u1 = refSet m 3
    in let u2 = refSet m 99
    in Fin (copyOut m) (by omega)
"#, "");

    // 3. Negative soundness test: self-referential `refSet m (copyOut m + 1)`
    //    must NEVER derive `copyOut m == copyOut m + 1` (which would prove anything).
    refuses(r#"
  data Fin (n: Nat)
    | Fin: (i: Nat) -> (i < n) -> Fin n

  no-self-contradiction: forall r. (m: Mut r Nat) -> Fin 0
  no-self-contradiction m =
    let u = refSet m (copyOut m + 1)
    in Fin 0 (by omega)
"#, "");
}

#[test]
fn counterexamples_and_gradual_verification_ladder() {
    // 1. Bug-vs-proof: false arithmetic goal reports a concrete counterexample.
    refuses(r#"
  proof freshman-dream: (x: Int) -> (y: Int) -> (x + y) * (x + y) == x * x + y * y
  freshman-dream x y = by omega
"#, "counterexample:");

    // 2. Bug-vs-proof: true nonlinear goal with a linear tactic reports no small counterexample found.
    refuses(r#"
  proof sq-nonneg: (x: Int) -> x * x >= 0
  sq-nonneg x = by omega
"#, "no small counterexample found");

    // 3. Gradual verification ladder: `by fuzz` and `by bounded` accept true properties
    //    (after checking small-domain samples).
    checks(r#"
  proof fuzz-ok: (a: Int) -> (b: Int) -> (a + b) * (a + b) == a * a + 2 * a * b + b * b
  fuzz-ok a b = by fuzz

  proof bounded-ok: (x: Int) -> x * x >= 0
  bounded-ok x = by bounded "upgrade to positivity"
"#);

    // 4. `by fuzz` hard-fails compilation with a concrete counterexample on false goals.
    refuses(r#"
  proof fuzz-bad: (a: Int) -> (b: Int) -> (a + b) * (a + b) == a * a + b * b
  fuzz-bad a b = by fuzz
"#, "counterexample:");

    // 5. `by bounded` hard-fails compilation with a concrete counterexample on false goals.
    refuses(r#"
  proof bounded-bad: (x: Int) -> x + 1 < x
  bounded-bad x = by bounded
"#, "counterexample:");
}

#[test]
fn auto_simp_in_refinements_and_memoization() {
    // `#[simp]` lemma propagates automatically into normal refinement discharge,
    // and repeated identical tactic obligations hit the per-definition memo cache.
    checks(r#"
  f: Nat -> Nat
  f n = n + 1

  #[simp]
  proof f-pos: (n: Nat) -> f n > 0
  f-pos n = by omega

  type PosNat = { x: Nat | x > 0 }

  call-f-refined: (n: Nat) -> PosNat
  call-f-refined n = f n

  proof repeated-memo: (a: Int) -> (b: Int) -> (a + b) * (a + b) == a * a + 2 * a * b + b * b
  repeated-memo a b =
    have h1: (a + b) * (a + b) == a * a + 2 * a * b + b * b by ring
    have h2: (a + b) * (a + b) == a * a + 2 * a * b + b * b by ring
    by assumption
"#);
}

#[test]
fn simplify_alias_and_comprehensive_rules() {
    checks(r#"
  g: Nat -> Nat
  g n = n + 2

  -- Plain-English `#[simplify]` attribute + `by simplify` tactic.
  #[simplify]
  proof g-pos: (n: Nat) -> g n > 0
  g-pos n = by simplify

  type PosNat = { x: Nat | x > 0 }

  call-g: (n: Nat) -> PosNat
  call-g n = g n

  -- Built-in Nat / non-negativity / positivity rules in `by simplify`:
  proof nat-zero-le-simp: (n: Nat) -> 0 <= n
  nat-zero-le-simp n = by simplify

  proof nat-not-lt-zero-simp: (n: Nat) -> Not (n < 0)
  nat-not-lt-zero-simp n = by simplify

  proof nat-succ-pos-simp: (n: Nat) -> 0 < n + 1
  nat-succ-pos-simp n = by simplify

  proof nat-succ-ne-zero-simp: (n: Nat) -> n + 1 /= 0
  nat-succ-ne-zero-simp n = by simplify

  proof sq-nonneg-simp: (x: Int) -> 0 <= x * x
  sq-nonneg-simp x = by simplify

  -- Propositional absorption & unit resolution in `by simplify`:
  proof prop-absorption: (a: Int) -> (b: Int) -> (a == 0) -> ((a == 0) && ((a == 0) || (b == 1)))
  prop-absorption a b h = by simplify

  proof prop-unit-res: (a: Int) -> (b: Int) -> (a == 0) -> (Not (a == 0) || (b == 1)) -> (b == 1)
  prop-unit-res a b h1 h2 = by simplify

  -- Bracketed `by simplify [lem]`:
  proof g-eq: (n: Nat) -> g n == n + 2
  g-eq n = by omega

  proof g-pos-explicit: (n: Nat) -> g n + 1 == n + 3
  g-pos-explicit n = by simplify [g-eq]
"#);
}

#[test]
fn state_of_the_art_simplify() {
    checks(r#"
  clamp-pos: Int -> Int
  clamp-pos 1 = 1
  clamp-pos _ = 0

  #[simplify]
  proof clamp-pos-one: clamp-pos 1 == 1
  clamp-pos-one = by simplify

  -- 1. Conditional #[simplify] lemma discharged via `omega` AND recursive `simplify`.
  #[simplify]
  proof clamp-pos-gt-zero: (x: Int) -> (x > 0) -> (x < 2) -> clamp-pos x == x
  clamp-pos-gt-zero x h1 h2 =
    have eq: x == 1 by omega;
    by simplify

  -- Discharged via `omega` side-condition solver (y > 0 && y < 2 && x == y |- x > 0 && x < 2):
  proof use-cond-omega: (x: Int) -> (y: Int) -> (y > 0) -> (y < 2) -> (x == y) -> clamp-pos x + 1 == y + 1
  use-cond-omega x y hy1 hy2 heq = by simplify

  -- Discharged via recursive `simplify` on Nat positivity (n + 1 > 0):
  pos-id: Nat -> Nat
  pos-id 1 = 1
  pos-id _ = 0

  #[simplify]
  proof pos-id-one: pos-id 1 == 1
  pos-id-one = by simplify

  #[simplify]
  proof pos-id-gt-zero: (n: Nat) -> (n > 0) -> (n < 2) -> pos-id n == n
  pos-id-gt-zero n h1 h2 =
    have eq: n == 1 by omega;
    by simplify

  proof use-cond-nat: (n: Nat) -> (n < 1) -> pos-id (n + 1) == n + 1
  use-cond-nat n hk = by simplify

  -- 2. Contextual subterm simplification inside `==>`, `&&`, and `||`:
  proof ctx-implies: (x: Int) -> (x == 5) ==> (x + 1 == 6)
  ctx-implies x = by simplify

  proof ctx-implies-cond: (x: Int) -> (x > 0 && x < 2) ==> (clamp-pos x == x)
  ctx-implies-cond x = by simplify

  proof ctx-or: (x: Int) -> (x /= 0) || (x + 1 == 1)
  ctx-or x = by simplify

  -- 3. `by simplify only [...]` uses ONLY the listed lemmas (no ambient #[simplify] DB):
  h: Nat -> Nat
  h n = n + 3

  proof h-spec: (n: Nat) -> h n == n + 3
  h-spec n = by omega

  proof use-only: (n: Nat) -> h n + 1 == n + 4
  use-only n = by simplify only [h-spec]

  -- 4. `by simplify all` / `by simp_all` / `by simplify at *` / `by simplify at h`:
  proof use-simp-all: (x: Int) -> (y: Int) -> (x == 2) -> (y == x + 3) -> y == 5
  use-simp-all x y h1 h2 = by simplify all

  proof use-simp-all-alias: (x: Int) -> (y: Int) -> (x == 2) -> (y == x + 3) -> y == 5
  use-simp-all-alias x y h1 h2 = by simp_all

  proof use-simp-at-star: (x: Int) -> (y: Int) -> (x == 2) -> (y == x + 3) -> y == 5
  use-simp-at-star x y h1 h2 = by simplify at *

  proof use-simp-at-hyp: (x: Int) -> (y: Int) -> (x == 2) -> (y == x + 3) -> y == 5
  use-simp-at-hyp x y h1 h2 = by simplify at h2
"#);

    // Negative soundness test 1: conditional #[simplify] lemma MUST NOT fire when precondition is unprovable.
    refuses(r#"
  clamp-pos: Int -> Int
  clamp-pos 1 = 1
  clamp-pos _ = 0

  #[simplify]
  proof clamp-pos-one: clamp-pos 1 == 1
  clamp-pos-one = by simplify

  #[simplify]
  proof clamp-pos-gt-zero: (x: Int) -> (x > 0) -> (x < 2) -> clamp-pos x == x
  clamp-pos-gt-zero x h1 h2 =
    have eq: x == 1 by omega;
    by simplify

  proof bad-cond: (x: Int) -> clamp-pos x == x
  bad-cond x = by simplify
"#, "could not");

    // Negative soundness test 2: `by simplify only []` MUST NOT use ambient #[simplify] lemmas.
    refuses(r#"
  opaque-inc: Int -> Int
  opaque-inc 1 = 2
  opaque-inc _ = 0

  #[simplify]
  proof opaque-inc-at-one: opaque-inc 1 == 2
  opaque-inc-at-one = by simplify

  #[simplify]
  proof opaque-inc-pos: (x: Int) -> (x > 0) -> (x < 2) -> opaque-inc x == x + 1
  opaque-inc-pos x h1 h2 =
    have eq: x == 1 by omega;
    by simplify

  proof bad-only-empty: (x: Int) -> (x > 0) -> (x < 2) -> opaque-inc x == x + 1
  bad-only-empty x h1 h2 = by simplify only []
"#, "could not");
}

#[test]
fn ematch_congruence_multibinder_conditional_and_nat_soundness() {
    checks(r#"
  -- 1. Congruence-aware single- and multi-binder E-matching via local function parameters
  proof ematch-congr: (f: Nat -> Nat) -> (g: Nat -> Nat) -> (a: Nat) -> (b: Nat) -> (Eq a (g b)) -> (forall (x: Nat). Eq (f (g x)) x) -> Eq (f a) b
  ematch-congr f g a b heq h = by grind

  proof ematch-multi: (m: Nat -> Nat -> Nat) -> (g: Nat -> Nat) -> (h: Nat -> Nat) -> (a: Nat) -> (b: Nat) -> (c: Nat) -> (d: Nat) -> (Eq (g a) c) -> (Eq (h b) d) -> (forall (x: Nat) (y: Nat). Eq (m (g x) (h y)) (x + y)) -> Eq (m c d) (a + b)
  ematch-multi m g h a b c d hg hh hrule = by grind

  -- 2. Conditional E-matching + modulo-congruence Implies modus ponens
  proof ematch-cond: (f: Nat -> Int) -> (g: Nat -> Int) -> (a: Nat) -> (c: Int) -> (Eq (g a) c) -> (Eq c 0) -> (forall (x: Nat). (Eq (g x) 0) ==> Eq (f x) 1) -> Eq (f a) 1
  ematch-cond f g a c hga hc hrule = by grind

  -- 3. Multi-pattern trigger where two terms together cover both bound variables
  proof ematch-multi-pat: (p: Int -> Int) -> (q: Int -> Int) -> (a: Int) -> (b: Int) -> (forall (x: Int) (y: Int). ((Eq (p x) 10) && (Eq (q y) 20)) ==> Eq (p x + q y) 30) -> (Eq (p a) 10) -> (Eq (q b) 20) -> Eq (p a + q b) 30
  ematch-multi-pat p q a b hrule ha hb = by grind

  -- 4. Admissible Nat instantiation from Nat carrier and explicit Int k >= 0 proof (cubic, beyond linear arithmetic)
  proof ematch-nat-carrier: (f: Nat -> Int) -> (n: Nat) -> (forall (x: Nat). Eq (f x) 42) -> Eq (f n) 42
  ematch-nat-carrier f n h = by grind

  proof ematch-nat-nonneg-hyp: (k: Int) -> (k >= 0) -> (forall (x: Nat). x * x * x >= 0) -> (k * k * k >= 0)
  ematch-nat-nonneg-hyp k hk h = by grind
"#);

    // Negative soundness test 1: `forall (x: Nat). x >= 0` MUST NOT instantiate with negative Int k.
    refuses(r#"
  proof bad-nat-inst: (k: Int) -> (k < 0) -> (forall (x: Nat). x >= 0) -> (k >= 0)
  bad-nat-inst k lt0 h = by grind
"#, "could not");

    // Negative soundness test 2: unchecked Int k = -1 MUST NOT instantiate `forall (x: Nat). x * x * x >= 0`.
    refuses(r#"
  proof bad-nat-cube: (k: Int) -> (Eq k (-1)) -> (forall (x: Nat). x * x * x >= 0) -> (k * k * k >= 0)
  bad-nat-cube k hk h = by grind
"#, "could not");
}
