//! Integration tests for the `grind` tactic: Congruence Closure (E-graph with
//! proof-forest explanations), bounded propositional case-splitting, and
//! Nelson-Oppen theory combination with linear integer arithmetic.
//!
//! Routed through `common::source_frontend::check_sources` so every test runs
//! against both the Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    if let Err(e) = check_sources(&src, "<tactic-grind-test>") {
        panic!("expected acceptance: {e}");
    }
}

fn refuses(body: &str, needle: &str) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    let err = match check_sources(&src, "<tactic-grind-test>") {
        Ok(_) => panic!("expected rejection containing {needle:?}"),
        Err(e) => e.to_string(),
    };
    assert!(err.contains(needle), "expected {needle:?}, got {err}");
}

/// Shared recursive pure helpers so symbolic calls `f a`, `g a`, `h a b` stay
/// opaque during normalization and genuinely exercise congruence closure.
const HELPERS: &str = r#"
  f :: Nat -> Nat
  f x = case x of
    0 -> 1
    n -> f (n - 1) + 2

  g :: Nat -> Nat
  g x = case x of
    0 -> 3
    n -> g (n - 1) + 1

  h :: Nat -> Nat -> Nat
  h x y = case x of
    0 -> y
    n -> h (n - 1) (y + 1)
"#;

#[test]
fn congruence_closure_symmetry_transitivity_nested_and_multi_arg() {
    checks(&format!(
        r#"{HELPERS}
  proof eq-chain :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (hab :: a == b) -> (hbc :: b == c) -> c == a
  proof eq-chain a b c hab hbc = by grind

  proof eq-prop-chain :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h :: Eq a b && Eq b c) -> Eq c a
  proof eq-prop-chain a b c h = by grind

  proof unary-congr :: (a :: Nat) -> (b :: Nat) -> (hab :: a == b) -> f a == f b
  proof unary-congr a b hab = by grind

  proof nested-congr :: (a :: Nat) -> (b :: Nat) -> (hab :: a == b) -> f (g a) == f (g b)
  proof nested-congr a b hab = by grind

  proof nested-congr-chain :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h :: a == b && g b == c) -> f (g a) == f c
  proof nested-congr-chain a b c h = by grind

  proof multi-arg-congr :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (d :: Nat) -> (hac :: a == c) -> (hbd :: b == d) -> h a b == h c d
  proof multi-arg-congr a b c d hac hbd = by grind

  proof const-arith-congr :: (a :: Nat) -> (b :: Nat) -> (ha :: a == 2) -> (hb :: b == 3) -> f (a + b) == f 5
  proof const-arith-congr a b ha hb = by grind

  proof zero-id-congr :: (a :: Nat) -> (b :: Nat) -> (hab :: a == b) -> f (a + 0) == f b
  proof zero-id-congr a b hab = by grind

  proof same-const-congr :: (a :: Nat) -> (b :: Nat) -> (ha :: a == 3) -> (hb :: b == 3) -> f a == f b
  proof same-const-congr a b ha hb = Proof.search "grind"

  proof str-len-congr :: (s1 :: String) -> (s2 :: String) -> (heq :: Eq s1 s2) -> string-length s1 == string-length s2
  proof str-len-congr s1 s2 heq = by grind
"#
    ));
}

#[test]
fn cc_and_linear_arithmetic_theory_combination() {
    checks(&format!(
        r#"{HELPERS}
  -- CC -> Linear: rewrite through congruence before linear arithmetic.
  proof cc-to-la-lt :: (a :: Nat) -> (b :: Nat) -> (n :: Nat) -> (h :: a == b && f b + 1 <= n) -> f a < n
  proof cc-to-la-lt a b n h = by grind

  proof cc-to-la-squeeze :: (a :: Nat) -> (b :: Nat) -> (h1 :: a == b) -> (h2 :: g (f a) <= 5) -> (h3 :: 5 <= g (f b) + 0) -> g (f a) == 5
  proof cc-to-la-squeeze a b h1 h2 h3 = by grind

  -- Linear -> CC: inequalities and affine equalities imply equality, triggering congruence.
  proof la-to-cc-antisym :: (x :: Nat) -> (y :: Nat) -> (h1 :: x <= y) -> (h2 :: y <= x) -> f x == f y
  proof la-to-cc-antisym x y h1 h2 = by grind

  proof la-to-cc-shift :: (x :: Nat) -> (y :: Nat) -> (h :: x + 1 == y + 1) -> f x == f y
  proof la-to-cc-shift x y h = by grind

  proof la-to-cc-scaled :: (x :: Nat) -> (y :: Nat) -> (h :: 2 * x == 2 * y) -> f x == f y
  proof la-to-cc-scaled x y h = by grind

  proof la-to-cc-int-diff :: (x :: Int) -> (y :: Int) -> (h :: x - y == 0) -> x + 3 == y + 3
  proof la-to-cc-int-diff x y h = by grind

  -- Multi-round Nelson-Oppen: CC -> LA -> CC.
  proof nelson-oppen-two-rounds :: (a :: Nat) -> (b :: Nat) -> (x :: Nat) -> (h1 :: a == b) -> (h2 :: f b <= x) -> (h3 :: x <= f a) -> g x == g (f a)
  proof nelson-oppen-two-rounds a b x h1 h2 h3 = by grind

  -- Runtime Fin witness using CC + LA (independently re-checked by Core typing!).
  safe-fin :: (a :: String) -> (b :: String) -> (i :: Nat) -> (heq :: Eq a b) -> Option (Fin (string-length a))
  safe-fin a b i heq = if i + 1 <= string-length b then Some (Fin i (by grind)) else None
"#
    ));
}

#[test]
fn distinctness_contradictions_and_ex_falso() {
    checks(&format!(
        r#"{HELPERS}
  proof distinct-numerals :: (a :: Nat) -> (b :: Nat) -> (x :: Nat) -> (y :: Nat) -> (h1 :: a == 0) -> (h2 :: b == 1) -> (h3 :: a == b) -> x < y
  proof distinct-numerals a b x y h1 h2 h3 = by grind

  proof diseq-congr-contra :: (a :: Nat) -> (b :: Nat) -> (x :: Nat) -> (y :: Nat) -> (h1 :: a == b) -> (h2 :: f a /= f b) -> x < y
  proof diseq-congr-contra a b x y h1 h2 = by grind

  proof congr-contrapositive :: (a :: Nat) -> (b :: Nat) -> (h :: f a /= f b) -> a /= b
  proof congr-contrapositive a b h = by grind

  proof bool-distinct-direct :: (x :: Nat) -> (y :: Nat) -> (h :: Eq True False) -> x < y
  proof bool-distinct-direct x y h = by grind

  proof bool-distinct :: (b :: Bool) -> (x :: Nat) -> (y :: Nat) -> (h1 :: Eq b True) -> (h2 :: Eq b False) -> x < y
  proof bool-distinct b x y h1 h2 = by grind

  proof false-ex-falso :: forall (q :: Prop). (hf :: False) -> q
  proof false-ex-falso hf = by grind

  proof prop-contradict :: forall (p :: Prop) (q :: Prop). (hp :: p) -> (hnp :: Not p) -> q
  proof prop-contradict hp hnp = by grind
"#
    ));
}

#[test]
fn propositional_decomposition_and_bounded_case_splitting() {
    checks(&format!(
        r#"{HELPERS}
  proof conj-hyp-and-goal :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h :: (a == b && b == c) && c < 10) -> f a == f c && a < 10
  proof conj-hyp-and-goal a b c h = by grind

  proof disj-goal :: (a :: Nat) -> (b :: Nat) -> (h :: a == b) -> f a == f b || a == 999
  proof disj-goal a b h = by grind

  proof disj-hyp-split :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h :: a == b || a == c) -> (h1 :: f b == 10) -> (h2 :: f c == 10) -> f a == 10
  proof disj-hyp-split a b c h h1 h2 = by grind

  proof demorgan-split :: (a :: Nat) -> (h1 :: f a == 0) -> (h2 :: Not (a == 1 && f a == 0)) -> a /= 1
  proof demorgan-split a h1 h2 = by grind

  proof diseq-lt-split :: (a :: Nat) -> (b :: Nat) -> (h1 :: a /= b) -> (h2 :: a <= b) -> a < b
  proof diseq-lt-split a b h1 h2 = by grind

  proof prop-disj-elim :: forall (p :: Prop) (q :: Prop). (h :: p || q) -> (hnp :: Not p) -> q
  proof prop-disj-elim h hnp = by grind

  proof disj-preserves-or-goal :: (a :: Nat) -> (h :: a == 0 || a == 1) -> f a == f 0 || f a == f 1
  proof disj-preserves-or-goal a h = by grind
"#
    ));
}

#[test]
fn soundness_negative_cases_and_stale_mutable_evidence() {
    // 1. Non-congruent functions: a == b must NOT prove f a == g b.
    refuses(
        &format!(
            r#"{HELPERS}
  proof bad-non-congr :: (a :: Nat) -> (b :: Nat) -> (h :: a == b) -> f a == g b
  proof bad-non-congr a b h = by grind
"#
        ),
        "could not prove",
    );

    // 2. Partial congruence: a == c alone must NOT prove h a b == h c d.
    refuses(
        &format!(
            r#"{HELPERS}
  proof bad-partial-congr :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (d :: Nat) -> (hac :: a == c) -> h a b == h c d
  proof bad-partial-congr a b c d hac = by grind
"#
        ),
        "could not prove",
    );

    // 3. Case split where one branch fails must be rejected.
    refuses(
        &format!(
            r#"{HELPERS}
  proof bad-split-one-branch :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h :: a == b || a == c) -> (h1 :: f b == 10) -> f a == 10
  proof bad-split-one-branch a b c h h1 = by grind
"#
        ),
        "could not prove",
    );

    // 4. One-sided inequality must NOT imply equality for congruence.
    refuses(
        &format!(
            r#"{HELPERS}
  proof bad-one-sided :: (a :: Nat) -> (b :: Nat) -> (h :: a <= b) -> f a == f b
  proof bad-one-sided a b h = by grind
"#
        ),
        "could not prove",
    );

    // 5. Stale mutable evidence: direct stale bound invalidated by refSet.
    refuses(
        r#"
  unsafe-direct :: forall region. Mut region Nat -> Option (Fin 5)
  unsafe-direct m = case decide (copyOut m < 5) of
    Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (by grind))
    No _ -> None
"#,
        "stale evidence",
    );

    // 6. Stale mutable evidence: stale equality used through transitivity + LA.
    refuses(
        r#"
  bump :: Nat -> Nat
  bump x = x + 1

  unsafe-congr :: forall region. Mut region Nat -> (a :: Nat) -> Option (Fin 5)
  unsafe-congr m a = case decide (copyOut m == a) of
    Yes eq -> case decide (bump a < 5) of
      Yes lt -> let u = refSet m 9 in Some (Fin (bump (copyOut m)) (by grind))
      No _ -> None
    No _ -> None
"#,
        "stale evidence",
    );

    // 7. Stale mutable evidence: stale equality used in equality/arith combination.
    refuses(
        r#"
  unsafe-eq-arith :: forall region. Mut region Nat -> Option (Fin 5)
  unsafe-eq-arith m = case decide (copyOut m == 3) of
    Yes eq -> let u = refSet m 9 in Some (Fin (copyOut m) (by grind))
    No _ -> None
"#,
        "stale evidence",
    );
}
