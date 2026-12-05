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
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    if let Err(e) = check_sources(&src, "<proof-lean-verus-test>") {
        panic!("expected acceptance:\n{e}");
    }
}

fn refuses(body: &str, needle: &str) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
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
  proof sq-sum :: (a :: Int) -> (b :: Int) -> Eq ((a + b) * (a + b)) (a * a + 2 * a * b + b * b)
  proof sq-sum a b = by ring

  -- Difference of squares via `by ring`.
  proof diff-sq :: (a :: Int) -> (b :: Int) -> Eq ((a + b) * (a - b)) (a * a - b * b)
  proof diff-sq a b = by ring

  -- Cubic identity (classic Mathlib / Physics algebra check).
  proof cube-sum :: (x :: Int) -> (y :: Int) -> Eq ((x + y) * (x + y) * (x + y)) (x * x * x + 3 * x * x * y + 3 * x * y * y + y * y * y)
  proof cube-sum x y = by ring

  -- AM-GM inequality `2 * a * b <= a * a + b * b` via `by positivity` and `by nlinarith`.
  proof am-gm-pos :: (a :: Int) -> (b :: Int) -> 2 * a * b <= a * a + b * b
  proof am-gm-pos a b = by positivity

  proof am-gm-nlin :: (a :: Int) -> (b :: Int) -> 2 * a * b <= a * a + b * b
  proof am-gm-nlin a b = by nlinarith

  -- Squares are always nonnegative; sum of squares + 1 is strictly positive.
  proof sq-nonneg :: (x :: Int) -> 0 <= x * x
  proof sq-nonneg x = by positivity

  proof sos-pos :: (x :: Int) -> (y :: Int) -> 0 < x * x + y * y + 1
  proof sos-pos x y = by positivity

  -- Nonlinear monotonicity: `0 <= a && a <= b && 0 <= c && c <= d ==> a * c <= b * d`.
  proof mul-mono :: (a :: Int) -> (b :: Int) -> (c :: Int) -> (d :: Int) -> (ha :: 0 <= a) -> (hab :: a <= b) -> (hc :: 0 <= c) -> (hcd :: c <= d) -> a * c <= b * d
  proof mul-mono a b c d ha hab hc hcd = by nlinarith

  -- Exact ground arithmetic via `by norm_num`.
  proof arith-ground :: (17 * 23 + 9 == 400) && (2 * 2 * 2 * 2 * 2 == 32)
  proof arith-ground = by norm_num
"#);

    // Negative: false polynomial identity must be rejected!
    refuses(
        r#"
  proof bad-ring :: (a :: Int) -> (b :: Int) -> Eq ((a + b) * (a + b)) (a * a + b * b)
  proof bad-ring a b = by ring
"#,
        "could not prove",
    );

    // Negative: `x > 0` for arbitrary `Int` is false and must be rejected!
    refuses(
        r#"
  proof bad-pos :: (x :: Int) -> 0 < x
  proof bad-pos x = by positivity
"#,
        "could not prove",
    );
}

#[test]
fn open_props_quantifiers_implication_iff_and_tactics() {
    checks(r#"
  -- User-defined `prop` predicates in pure ASCII.
  prop IsEven (n :: Nat) = exists (k :: Nat). n == 2 * k
  prop Dvd (a :: Nat) (b :: Nat) = exists (k :: Nat). b == a * k

  -- `intro`, `unfold`, `use`, `ring`: 6 is even.
  proof six-even :: IsEven 6
  proof six-even = by { unfold IsEven; use 3; norm_num }

  -- If `n` is even, `n + 2` is even!
  proof even-add-two :: (n :: Nat) -> IsEven n ==> IsEven (n + 2)
  proof even-add-two n = by { intro h; unfold IsEven; cases h; use (k + 1); omega }

  -- Transitivity of implication via `intros`, `apply`, `exact`.
  proof imp-chain :: (x :: Nat) -> (x > 5 ==> x > 3) && (x > 3 ==> x > 0) ==> (x > 5 ==> x > 0)
  proof imp-chain x = by { intros; omega }

  -- `Iff` (`<->`) via `constructor`, `intro`, `omega`.
  proof iff-shift :: (a :: Int) -> (b :: Int) -> (a + 1 <= b + 1) <-> (a <= b)
  proof iff-shift a b = by { constructor; intro; omega; intro; omega }

  -- Dependent universal proof and nested `forall` with `intro`.
  proof forall-sq-top :: (x :: Int) -> x * x >= 0
  proof forall-sq-top x = by positivity

  proof forall-sq-nested :: (1 == 1) ==> forall (x :: Int). x * x >= 0
  proof forall-sq-nested = by { intro h; intro x; positivity }

  -- `left` and `right` for disjunctions.
  proof or-intro-l :: (n :: Nat) -> (n == n) || (n + 1 == 0)
  proof or-intro-l n = by { left; refl }

  proof or-intro-r :: (n :: Nat) -> (1 == 2) || (n <= n + 1)
  proof or-intro-r n = by { right; omega }

  -- `cases` on disjunction + `omega`.
  proof or-elim :: (x :: Int) -> (h :: (x == 2) || (x == 5)) -> x >= 2
  proof or-elim x h = by { cases h; omega; omega }

  -- `by_contra` + `contradiction`.
  proof contra-test :: (x :: Nat) -> (h1 :: x < 3) -> (h2 :: x >= 3) -> x == 99
  proof contra-test x h1 h2 = by contradiction

  -- Inductive `Prop` family (`data ... :: Prop`).
  data EvenInd (n :: Nat) :: Prop where
    EvenZ :: EvenInd 0
    EvenS :: (k :: Nat) -> EvenInd k -> EvenInd (k + 2)

  proof four-even-ind :: EvenInd 4
  proof four-even-ind = EvenS 2 (EvenS 0 EvenZ)
"#);

    // Negative: `use (-1)` for `exists (k :: Nat)` must be rejected!
    refuses(
        r#"
  proof bad-nat-witness :: exists (k :: Nat). k + 1 == 0
  proof bad-nat-witness = by { use (-1); omega }
"#,
        "could not prove",
    );
}

#[test]
fn calc_blocks_assert_by_and_have_by() {
    checks(r#"
  -- Structured `calc` block proving AM-GM in 2 readable steps!
  proof am-gm-calc :: (a :: Int) -> (b :: Int) -> 2 * a * b <= a * a + b * b
  proof am-gm-calc a b = calc {
    2 * a * b <= 2 * a * b + (a - b) * (a - b) by positivity;
    _         == a * a + b * b                 by ring
  }

  -- `calc` chain over inequalities and equalities.
  proof chain-calc :: (x :: Nat) -> (y :: Nat) -> (h :: x <= y) -> x + 1 <= y + 3
  proof chain-calc x y h = calc {
    x + 1 <= y + 1 by omega;
    _     <= y + 3 by omega
  }

  -- Lean-style `have` local lemma inside a proof.
  proof use-have :: (x :: Int) -> (y :: Int) -> (h :: x <= y) -> 2 * x + 1 <= 2 * y + 2
  proof use-have x y h =
    have step1 :: 2 * x <= 2 * y by omega;
    by omega

  -- Verus-style inline erased `assert ... by ...;` inside executable code!
  safe-bump :: (n :: Nat) -> (i :: Nat) -> (h :: i + 2 <= n) -> Fin n
  safe-bump n i h =
    assert i + 1 < n by omega;
    Fin (i + 1) (by assumption)
"#);

    // Negative: a false intermediate step in `calc` must be rejected!
    refuses(
        r#"
  proof bad-calc :: (x :: Nat) -> x <= x + 1
  proof bad-calc x = calc {
    x <= x - 1 by omega;
    _ <= x + 1 by omega
  }
"#,
        "could not prove",
    );

    // Negative: a false `assert ... by` in executable code must be rejected!
    refuses(
        r#"
  bad-assert :: Nat -> Nat
  bad-assert n =
    assert n > 10 by omega;
    n
"#,
        "could not prove",
    );
}

#[test]
fn axioms_and_grind_quantifier_ematching() {
    checks(r#"
  -- Manifest-tracked erased classical axiom in `Prop`.
  axiom classical-em :: (p :: Prop) -> p || Not p

  -- `by grind` with E-matching over universal and implication hypotheses!
  proof grind-forall-inst :: (f :: Nat -> Nat) -> (h :: forall (x :: Nat). Eq (f x) (x + 1)) -> Eq (f 5) 6
  proof grind-forall-inst f h = by grind

  -- `by grind` peeling top-level `forall` and `==>` automatically.
  proof grind-auto-intro :: (a :: Int) -> (b :: Int) -> (a == b) ==> (a + 3 == b + 3)
  proof grind-auto-intro a b = by grind
"#);

    // Negative: `axiom` cannot declare a non-Prop runtime value!
    refuses(
        r#"
  axiom bogus-int :: Int
"#,
        "proposition",
    );
}

#[test]
fn showcase_proof_libraries_verify() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.parent().expect("seed/ parent is repo root");
    for rel in [
        "examples/proofs/MathAlgebra.cinch",
        "examples/proofs/PhysicsMechanics.cinch",
        "examples/proofs/SystemsVerifiedLease.cinch",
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
  proof unicode-ring :: (a :: Int) → (b :: Int) → (a + b)^2 == a^2 + 2 × a × b + b^2
  proof unicode-ring a b = by ring

  proof unicode-divides :: 3 ∣ 12
  proof unicode-divides = by { use 4; norm_num }

  proof ascii-divides :: 5 %| 35
  proof ascii-divides = by { use 7; norm_num }

  proof unicode-logic :: (x :: Int) → (y :: Int) → (x ≤ y ∧ 0 ≤ x) ↔ (0 ≤ x ∧ x ≤ y)
  proof unicode-logic x y = by {
    split;
    intro h; cases h; split; assumption; assumption;
    intro h; cases h; split; assumption; assumption
  }

  proof unicode-quant :: (a :: Nat) → (0 ≤ a) ⇒ (∀ (n :: Nat). n ≤ n + 1)
  proof unicode-quant a = by { intro h; intro n; positivity }

  -- Verify there is no arbitrary 32-step cap on `by { ... }` tactic blocks (40 steps).
  proof long-tactic-plan :: (a :: Int) -> (b :: Int) ->
    (a == a) && (b == b) && (a + 1 == 1 + a) && (b + 1 == 1 + b)
    && ((a + b)^2 == a^2 + 2 * a * b + b^2)
    && (0 <= a^2) && (0 <= b^2) && (2 * a * b <= a^2 + b^2)
    && (3^2 + 4^2 == 5^2) && (a - a == 0)
    && (b - b == 0) && ((a - b) * (a + b) == a^2 - b^2)
    && (0 < a^2 + b^2 + 1) && (a + 0 == a)
    && (b + 0 == b) && (a * 1 == a)
    && (b * 1 == b) && (2 %| 6)
  proof long-tactic-plan a b = by {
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
  proof layout-by :: (a :: Nat) -> (0 <= a) ==> (forall (n :: Nat). n <= n + 1)
  proof layout-by a = by
    intro h
    intro n
    positivity

  proof braced-no-semi :: (a :: Int) -> (b :: Int) -> (a <= b && 0 <= a) <-> (0 <= a && a <= b)
  proof braced-no-semi a b = by {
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

  proof layout-calc :: (x :: Int) -> (x + 1)^2 - 1 == x * (x + 2)
  proof layout-calc x = calc
    (x + 1)^2 - 1 == x^2 + 2 * x + 1 - 1 by ring
    _ == x^2 + 2 * x by ring
    _ == x * (x + 2) by ring

  proof layout-have-assert :: (a :: Int) -> (b :: Int) -> (a >= 0) -> (b >= 0) ->
    (a + 1) * (b + 1) >= 1
  proof layout-have-assert a b ha hb =
    have h1 :: a + 1 >= 1 by omega
    have h2 :: b + 1 >= 1 by omega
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
  import Data.Bool
  import Data.Option
  import Data.Result
  import Data.Nat
  import Data.Int
  import Data.List

  proof use-bool-laws :: (b :: Bool) -> not (not b) == b
  proof use-bool-laws b = not-not b

  proof use-option-laws :: (x :: Int) -> from-option 0 (Some x) == x
  proof use-option-laws x = from-option-some 0 x

  proof use-result-laws :: (x :: Int) -> from-result x (Err 1) == x
  proof use-result-laws x = from-result-err x 1

  bounded-decrement :: (a :: Nat) -> (b :: Nat) -> refined (r <= a) Nat
  bounded-decrement a b = saturating-sub a b

  proof use-int-laws :: (x :: Int) -> 0 <= x^2
  proof use-int-laws x = int-square-nonneg x

  proof use-list-laws :: (xs :: List Int) -> append-list xs Nil == xs
  proof use-list-laws xs = append-list-right-identity xs
"#);
    }

    // Verify `Crypto.ConstantTime` bit-level `bv_decide` proofs directly over
    // shipped code on both Rust seed and Stage 3 (renaming the module so Stage 3
    // checks the live working-tree definitions rather than the pinned `base.cpk`).
    let ct_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("prelude/Crypto/ConstantTime.cinch");
    let ct_src = std::fs::read_to_string(&ct_path)
        .expect("read Crypto/ConstantTime.cinch")
        .replacen("module Crypto.ConstantTime where", "module Crypto.ConstantTimeCheck where", 1);
    if let Err(e) = check_sources(&ct_src, "seed/prelude/Crypto/ConstantTime.cinch") {
        panic!("Crypto.ConstantTime failed verification:\n{e}");
    }

    // Negative mutation test: breaking the constant-time bitmask inversion guard
    // (`right & mask` instead of `right & bit-not mask`) MUST fail `by bv_decide`.
    refuses(r#"
  import Algebra.Bits
  import Data.Machine

  broken-select :: U64 -> U64 -> U64 -> U64
  broken-select mask l r = bit-or-u64 (bit-and-u64 l mask) (bit-and-u64 r mask)

  proof broken-select-zero :: (l :: U64) -> (r :: U64) -> broken-select 0 l r == r
  proof broken-select-zero l r = by bv_decide
"#, "");
}
