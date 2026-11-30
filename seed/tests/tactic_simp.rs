//! Comprehensive tests for the `simp` tactic (`by simp` / `Proof.search "simp"`),
//! routed through `common::source_frontend` so every test runs on both the
//! Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    if let Err(e) = check_sources(&src, "<tactic-simp-test>") {
        panic!("expected acceptance:\n{e}");
    }
}

fn refuses(body: &str, needle: &str) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    let err = match check_sources(&src, "<tactic-simp-test>") {
        Ok(_) => panic!("expected rejection containing {needle:?}"),
        Err(e) => e.to_string(),
    };
    assert!(
        err.contains(needle),
        "expected error containing {needle:?}, got:\n{err}"
    );
}

#[test]
fn algebraic_identities_cancellation_and_ac_normalization() {
    checks(r#"
  proof add-zero-r :: (x :: Nat) -> Eq (x + 0) x
  proof add-zero-r x = by simp

  proof add-zero-l :: (x :: Nat) -> Eq (0 + x) x
  proof add-zero-l x = by simp

  proof sub-zero :: (x :: Int) -> Eq (x - 0) x
  proof sub-zero x = by simp

  proof sub-self :: (x :: Int) -> Eq (x - x) 0
  proof sub-self x = by simp

  proof add-sub-cancel-r :: (x :: Int) -> (y :: Int) -> Eq ((x + y) - y) x
  proof add-sub-cancel-r x y = by simp

  proof add-sub-cancel-l :: (x :: Int) -> (y :: Int) -> Eq ((y + x) - y) x
  proof add-sub-cancel-l x y = by simp

  proof sub-add-cancel :: (x :: Int) -> (y :: Int) -> Eq ((x - y) + y) x
  proof sub-add-cancel x y = by simp

  proof mul-one-r :: (x :: Nat) -> Eq (x * 1) x
  proof mul-one-r x = by simp

  proof mul-one-l :: (x :: Nat) -> Eq (1 * x) x
  proof mul-one-l x = by simp

  proof mul-zero-r :: (x :: Nat) -> Eq (x * 0) 0
  proof mul-zero-r x = by simp

  proof mul-zero-l :: (x :: Nat) -> Eq (0 * x) 0
  proof mul-zero-l x = by simp

  proof const-fold-add :: (x :: Nat) -> Eq ((x + 2) + 3) (x + 5)
  proof const-fold-add x = by simp

  proof add-comm :: (x :: Nat) -> (y :: Nat) -> Eq (x + y) (y + x)
  proof add-comm x y = by simp

  proof add-assoc :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> Eq (a + (b + c)) ((a + b) + c)
  proof add-assoc a b c = by simp

  proof distrib-const :: (x :: Nat) -> Eq (2 * (x + 1)) (2 * x + 2)
  proof distrib-const x = by simp

  proof mul-comm :: (x :: Nat) -> (y :: Nat) -> Eq (x * y) (y * x)
  proof mul-comm x y = by simp

  proof mul-assoc :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> Eq (a * (b * c)) ((a * b) * c)
  proof mul-assoc a b c = by simp

  proof double-as-add :: (x :: Nat) -> Eq (x + x) (2 * x)
  proof double-as-add x = by simp

  proof ground-cmp :: (2 + 3 <= 6) && (3 * 4 > 11) && (10 - 4 == 6)
  proof ground-cmp = by simp

  proof offset-cmp :: (x :: Nat) -> x + 2 < x + 5
  proof offset-cmp x = by simp
"#);
}

#[test]
fn boolean_propositional_comparison_and_demorgan_laws() {
    checks(r#"
  proof not-false :: Not False
  proof not-false = by simp

  proof not-not-true :: Not (Not True)
  proof not-not-true = by simp

  proof double-neg :: forall (p :: Prop). (hp :: p) -> Not (Not p)
  proof double-neg hp = by simp

  proof and-true-l :: forall (p :: Prop). (hp :: p) -> True && p
  proof and-true-l hp = by simp

  proof and-true-r :: forall (p :: Prop). (hp :: p) -> p && True
  proof and-true-r hp = by simp

  proof and-idem :: forall (p :: Prop). (hp :: p) -> p && p
  proof and-idem hp = by simp

  proof or-true-l :: forall (p :: Prop). True || p
  proof or-true-l = by simp

  proof or-true-r :: forall (p :: Prop). p || True
  proof or-true-r = by simp

  proof or-false-l :: forall (p :: Prop). (hp :: p) -> False || p
  proof or-false-l hp = by simp

  proof or-false-r :: forall (p :: Prop). (hp :: p) -> p || False
  proof or-false-r hp = by simp

  proof or-idem :: forall (p :: Prop). (hp :: p) -> p || p
  proof or-idem hp = by simp

  proof cmp-refl :: (a :: Nat) -> (a == a) && (a <= a) && (a >= a) && Not (a /= a) && Not (a < a) && Not (a > a)
  proof cmp-refl a = by simp

  proof neg-eq :: (a :: Nat) -> (b :: Nat) -> (h :: a /= b) -> Not (a == b)
  proof neg-eq a b h = by simp

  proof neg-ne :: (a :: Nat) -> (b :: Nat) -> (h :: a == b) -> Not (a /= b)
  proof neg-ne a b h = by simp

  proof neg-lt :: (a :: Nat) -> (b :: Nat) -> (h :: b <= a) -> Not (a < b)
  proof neg-lt a b h = by simp

  proof neg-le :: (a :: Nat) -> (b :: Nat) -> (h :: b < a) -> Not (a <= b)
  proof neg-le a b h = by simp

  proof neg-gt :: (a :: Nat) -> (b :: Nat) -> (h :: a <= b) -> Not (a > b)
  proof neg-gt a b h = by simp

  proof neg-ge :: (a :: Nat) -> (b :: Nat) -> (h :: a < b) -> Not (a >= b)
  proof neg-ge a b h = by simp

  proof neg-lt-to-ge :: (a :: Nat) -> (b :: Nat) -> (h :: Not (a < b)) -> b <= a
  proof neg-lt-to-ge a b h = by simp

  proof neg-ge-to-lt :: (a :: Nat) -> (b :: Nat) -> (h :: Not (a >= b)) -> a < b
  proof neg-ge-to-lt a b h = by simp

  proof demorgan-and :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (d :: Nat) -> (h :: a /= b) -> Not (a == b && c == d)
  proof demorgan-and a b c d h = by simp

  proof demorgan-or :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (d :: Nat) -> (h1 :: b <= a) -> (h2 :: d <= c) -> Not (a < b || c < d)
  proof demorgan-or a b c d h1 h2 = by simp

  proof demorgan-prop :: forall (p :: Prop) (q :: Prop). (h :: Not (Not p || Not q)) -> p && q
  proof demorgan-prop h = by simp

  proof nonzero-ground :: NonZero 5 && NonZero (2 + 3) && Not (NonZero 0)
  proof nonzero-ground = by simp

  proof nonzero-cancel :: (x :: Nat) -> Not (NonZero (x * 0))
  proof nonzero-cancel x = by simp

  proof nonzero-from-ne :: (x :: Nat) -> (h :: x /= 0) -> NonZero x
  proof nonzero-from-ne x h = by simp
"#);
}

#[test]
fn bidirectional_oriented_equality_transitivity_and_congruence() {
    checks(r#"
  -- Both equality directions work inside runtime `Fin` proofs!
  fin-forward :: (a :: Nat) -> (b :: Nat) -> (n :: Nat) -> Option (Fin n)
  fin-forward a b n = if a == b && b < n then Some (Fin a (by simp)) else None

  fin-backward :: (a :: Nat) -> (b :: Nat) -> (n :: Nat) -> Option (Fin n)
  fin-backward a b n = if b == a && b < n then Some (Fin a (by simp)) else None

  fin-backward-target :: (a :: Nat) -> (b :: Nat) -> (n :: Nat) -> Option (Fin n)
  fin-backward-target a b n = if b == a && a < n then Some (Fin b (by simp)) else None

  fin-forward-target :: (a :: Nat) -> (b :: Nat) -> (n :: Nat) -> Option (Fin n)
  fin-forward-target a b n = if a == b && a < n then Some (Fin b (by simp)) else None

  fin-chain :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (n :: Nat) -> Option (Fin n)
  fin-chain a b c n = if b == a && c == b && c < n then Some (Fin a (by simp)) else None

  fin-diamond :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (n :: Nat) -> Option (Fin n)
  fin-diamond a b c n = if c == a && c == b && b < n then Some (Fin a (by simp)) else None

  proof trans-fwd :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (hab :: Eq a b) -> (hbc :: Eq b c) -> Eq a c
  proof trans-fwd a b c hab hbc = by simp

  proof trans-rev :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (hab :: Eq a b) -> (hbc :: Eq b c) -> Eq c a
  proof trans-rev a b c hab hbc = by simp

  proof diamond-eq :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (hca :: Eq c a) -> (hcb :: Eq c b) -> Eq a b
  proof diamond-eq a b c hca hcb = by simp

  proof cycle-terminates :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (n :: Nat) -> (h1 :: a == b) -> (h2 :: b == c) -> (h3 :: c == a) -> (h4 :: a < n) -> c < n
  proof cycle-terminates a b c n h1 h2 h3 h4 = by simp

  proof congr-nonlinear :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h :: b == a) -> Eq (a * c) (b * c)
  proof congr-nonlinear a b c h = by simp

  proof congr-poly :: (a :: Nat) -> (b :: Nat) -> (h :: b == a) -> Eq ((a + 1) * (a + 1)) ((b + 1) * (b + 1))
  proof congr-poly a b h = by simp

  proof congr-sum-rule :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (n :: Nat) -> (h1 :: a + b == c) -> (h2 :: c < n) -> (b + a) + 0 < n
  proof congr-sum-rule a b c n h1 h2 = by simp

  proof subgoal-conj :: (a :: Nat) -> (b :: Nat) -> (n :: Nat) -> (h1 :: b == a) -> (h2 :: b < n) -> (a < n) && (Eq a b)
  proof subgoal-conj a b n h1 h2 = by simp

  proof subgoal-disj-l :: (a :: Nat) -> (n :: Nat) -> (h :: a < n) -> (a < n) || (a == 0)
  proof subgoal-disj-l a n h = by simp

  proof subgoal-disj-r :: (a :: Nat) -> (n :: Nat) -> (h :: a < n) -> (a == 0) || (a < n)
  proof subgoal-disj-r a n h = by simp

  proof generic-eq-chain :: forall a. (x :: a) -> (y :: a) -> (z :: a) -> (hxy :: Eq x y) -> (hyz :: Eq y z) -> Eq z x
  proof generic-eq-chain x y z hxy hyz = by simp
"#);
}

#[test]
fn ex_falso_and_contradictory_hypotheses() {
    checks(r#"
  proof absurd-ne-self :: (a :: Nat) -> (b :: Nat) -> (h :: a /= a) -> a == b
  proof absurd-ne-self a b h = by simp

  proof absurd-ground-lt :: (a :: Nat) -> (b :: Nat) -> (h :: 5 < 3) -> a == b
  proof absurd-ground-lt a b h = by simp

  proof absurd-nonzero-zero :: (a :: Nat) -> (b :: Nat) -> (h :: NonZero 0) -> a == b
  proof absurd-nonzero-zero a b h = by simp

  proof absurd-false :: forall (q :: Prop). (h :: False) -> q
  proof absurd-false h = by simp

  proof absurd-pair-eq :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (d :: Nat) -> (h1 :: a == b) -> (h2 :: b /= a) -> c == d
  proof absurd-pair-eq a b c d h1 h2 = by simp

  proof absurd-pair-lt :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (d :: Nat) -> (h1 :: a < b) -> (h2 :: b <= a) -> c == d
  proof absurd-pair-lt a b c d h1 h2 = by simp

  proof absurd-pair-prop :: forall (p :: Prop) (q :: Prop). (hp :: p) -> (hnp :: Not p) -> q
  proof absurd-pair-prop hp hnp = by simp

  proof absurd-derived-const :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (d :: Nat) -> (h1 :: a == 1) -> (h2 :: b == 2) -> (h3 :: a == b) -> c == d
  proof absurd-derived-const a b c d h1 h2 h3 = by simp
"#);
}

#[test]
fn pure_helper_unfolding_interleaved_with_simp() {
    checks(r#"
  double :: Nat -> Nat
  double n = n + n

  bump :: Nat -> Nat
  bump n = n + 1

  is-zero :: Nat -> Nat
  is-zero 0 = 1
  is-zero n = 0

  proof unfold-double-zero :: (x :: Nat) -> Eq (double (x + 0)) (2 * x)
  proof unfold-double-zero x = by simp

  proof unfold-double-eq :: (x :: Nat) -> (y :: Nat) -> (h :: y == x) -> Eq (double (x + 0)) (double y)
  proof unfold-double-eq x y h = by simp

  proof unfold-bump-eq :: (x :: Nat) -> (h :: x == 4) -> Eq (bump (x + 0)) 5
  proof unfold-bump-eq x h = by simp

  proof unfold-is-zero-fwd :: (x :: Nat) -> (h :: x == 0) -> Eq (is-zero (x + 0)) 1
  proof unfold-is-zero-fwd x h = by simp

  proof unfold-is-zero-rev :: (x :: Nat) -> (h :: 0 == x) -> Eq (is-zero x) 1
  proof unfold-is-zero-rev x h = by simp
"#);
}

#[test]
fn soundness_negative_cases_and_stale_mutable_evidence() {
    // False algebraic equalities must be rejected.
    for goal in [
        "Eq (x + 1) x",
        "Eq (x * 2) x",
        "Eq (2 + 2) 5",
        "Eq (x + y) (x * y)",
        "Eq (x - y) (y - x)",
    ] {
        refuses(
            &format!(
                r#"
  proof bad :: (x :: Int) -> (y :: Int) -> {goal}
  proof bad x y = by simp
"#
            ),
            "",
        );
    }

    // Wrong directions and non-matching hypotheses must be rejected.
    refuses(
        r#"
  proof bad :: (a :: Nat) -> (b :: Nat) -> (h :: a < b) -> b < a
  proof bad a b h = by simp
"#,
        "could not prove",
    );
    refuses(
        r#"
  proof bad :: (a :: Nat) -> (b :: Nat) -> (h :: a <= b) -> a < b
  proof bad a b h = by simp
"#,
        "could not prove",
    );
    refuses(
        r#"
  proof bad :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (n :: Nat) -> (h1 :: a == b) -> (h2 :: c < n) -> a < n
  proof bad a b c n h1 h2 = by simp
"#,
        "could not prove",
    );
    refuses(
        r#"
  proof bad :: forall (p :: Prop) (q :: Prop). (h :: p || q) -> p
  proof bad h = by simp
"#,
        "could not prove",
    );
    refuses(
        r#"
  proof bad :: (x :: Nat) -> NonZero x
  proof bad x = by simp
"#,
        "could not prove",
    );
    refuses(
        r#"
  proof bad :: NonZero 0
  proof bad = by simp
"#,
        "",
    );

    // Stale mutable evidence must ALWAYS be rejected (direct, forward eq, backward eq, ex falso).
    refuses(
        r#"
  unsafe :: forall region. Mut region Nat -> Option (Fin 5)
  unsafe m = case decide (copyOut m < 5) of
    Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (by simp))
    No _ -> None
"#,
        "stale evidence",
    );
    refuses(
        r#"
  unsafe :: forall region. Mut region Nat -> (a :: Nat) -> Option (Fin 5)
  unsafe m a = case decide (copyOut m == a) of
    Yes eq -> case decide (a < 5) of
      Yes lt -> let u = refSet m 9 in Some (Fin (copyOut m) (by simp))
      No _ -> None
    No _ -> None
"#,
        "stale evidence",
    );
    refuses(
        r#"
  unsafe :: forall region. Mut region Nat -> (a :: Nat) -> Option (Fin 5)
  unsafe m a = case decide (a == copyOut m) of
    Yes eq -> case decide (a < 5) of
      Yes lt -> let u = refSet m 9 in Some (Fin (copyOut m) (by simp))
      No _ -> None
    No _ -> None
"#,
        "stale evidence",
    );

    // Unrelated stale mutable fact must NOT pollute a valid live proof.
    checks(r#"
  safe :: forall region. Mut region Nat -> (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  safe m i n = case decide (copyOut m < 5) of
    Yes stale -> let u = refSet m 9 in
      case decide (i < n) of
        Yes live -> Some (Fin i (by simp))
        No _ -> None
    No _ -> None
"#);

    // Wrapping machine arithmetic must NOT be unsoundly simplified as mathematical arithmetic
    // (rejected by both the Rust seed and the Stage 3 self-hosted compiler).
    refuses(
        r#"
  import Data.Machine
  proof bad-wrap :: (x :: U8) -> Eq (wrapping-add-u8 x 1) x
  proof bad-wrap x = by simp
"#,
        "",
    );
}
