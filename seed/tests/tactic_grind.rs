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

  -- Deep 7-hop alternating LA <-> CC ping-pong chain (exceeds the old 4-round cap).
  proof nelson-oppen-deep-ping-pong
    :: (x0 :: Nat) -> (y0 :: Nat)
    -> (x1 :: Nat) -> (y1 :: Nat)
    -> (x2 :: Nat) -> (y2 :: Nat)
    -> (x3 :: Nat) -> (y3 :: Nat)
    -> (x4 :: Nat) -> (y4 :: Nat)
    -> (x5 :: Nat) -> (y5 :: Nat)
    -> (x6 :: Nat) -> (y6 :: Nat)
    -> (h0 :: x0 <= y0 && y0 <= x0)
    -> (h1 :: x1 <= f x0 && f y0 <= x1 && y1 <= f y0 && f x0 <= y1)
    -> (h2 :: x2 <= f x1 && f y1 <= x2 && y2 <= f y1 && f x1 <= y2)
    -> (h3 :: x3 <= f x2 && f y2 <= x3 && y3 <= f y2 && f x2 <= y3)
    -> (h4 :: x4 <= f x3 && f y3 <= x4 && y4 <= f y3 && f x3 <= y4)
    -> (h5 :: x5 <= f x4 && f y4 <= x5 && y5 <= f y4 && f x4 <= y5)
    -> (h6 :: x6 <= f x5 && f y5 <= x6 && y6 <= f y5 && f x5 <= y6)
    -> f x6 == f y6
  proof nelson-oppen-deep-ping-pong x0 y0 x1 y1 x2 y2 x3 y3 x4 y4 x5 y5 x6 y6 h0 h1 h2 h3 h4 h5 h6 = by grind

  -- Wide context with many unrelated linear variables plus a 3-variable general
  -- linear equality at the end: difference-constraint SCCs alone cannot find it
  -- and blind pairwise probing would exceed the old 48-probe cap, so MBTC
  -- (Simplex model bucketing) must prune the unrelated variables and find it.
  proof nelson-oppen-wide-mbtc
    :: (u0 :: Nat) -> (u1 :: Nat) -> (u2 :: Nat) -> (u3 :: Nat)
    -> (u4 :: Nat) -> (u5 :: Nat) -> (u6 :: Nat) -> (u7 :: Nat)
    -> (u8 :: Nat) -> (u9 :: Nat) -> (u10 :: Nat) -> (u11 :: Nat)
    -> (u12 :: Nat) -> (u13 :: Nat) -> (u14 :: Nat) -> (u15 :: Nat)
    -> (a :: Nat) -> (b :: Nat) -> (c :: Nat)
    -> (hu0 :: f u0 <= u0 + 100 && f u1 <= u1 + 101 && f u2 <= u2 + 102 && f u3 <= u3 + 103)
    -> (hu1 :: f u4 <= u4 + 104 && f u5 <= u5 + 105 && f u6 <= u6 + 106 && f u7 <= u7 + 107)
    -> (hu2 :: f u8 <= u8 + 108 && f u9 <= u9 + 109 && f u10 <= u10 + 110 && f u11 <= u11 + 111)
    -> (hu3 :: f u12 <= u12 + 112 && f u13 <= u13 + 113 && f u14 <= u14 + 114 && f u15 <= u15 + 115)
    -> (hsum :: a + b <= 2 * c)
    -> (ha :: c <= a)
    -> (hb :: c <= b)
    -> f a == f b && g a == g c
  proof nelson-oppen-wide-mbtc u0 u1 u2 u3 u4 u5 u6 u7 u8 u9 u10 u11 u12 u13 u14 u15 a b c hu0 hu1 hu2 hu3 hsum ha hb = by grind

  -- Integer-tight equality from scaled inequality (fractional rational Simplex model).
  proof mbtc-fractional-integer-tight :: (x :: Nat) -> (h :: 2 * x <= 1) -> f x == f 0
  proof mbtc-fractional-integer-tight x h = by grind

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

    // 4b. Wide context with slack of 1 must NOT spuriously equate variables.
    refuses(
        &format!(
            r#"{HELPERS}
  proof bad-wide-slack
    :: (u0 :: Nat) -> (u1 :: Nat) -> (u2 :: Nat) -> (u3 :: Nat)
    -> (a :: Nat) -> (b :: Nat) -> (c :: Nat)
    -> (hu :: f u0 <= u0 + 10 && f u1 <= u1 + 11 && f u2 <= u2 + 12 && f u3 <= u3 + 13)
    -> (hsum :: a + b <= 2 * c + 1)
    -> (ha :: c <= a)
    -> (hb :: c <= b)
    -> f a == f b
  proof bad-wide-slack u0 u1 u2 u3 a b c hu hsum ha hb = by grind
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

#[test]
fn algebraic_constructor_injectivity_noconfusion_and_acyclicity() {
    checks(
        r#"
  data Tag where
    MkA :: Nat -> Tag
    MkB :: Nat -> Tag
    Empty :: Tag

  data Pair a b where
    MkPair :: a -> b -> Pair a b

  data Box where
    MkBox :: Box -> Box

  data Flip where
    FlipA :: Flip -> Flip
    FlipB :: Flip -> Flip

  proof inj-tag :: (x :: Nat) -> (y :: Nat) -> (h :: Eq (MkA x) (MkA y)) -> x == y
  proof inj-tag x y h = by grind

  proof inj-opt-arith :: (x :: Nat) -> (y :: Nat) -> (h :: Eq (Some (x + 1)) (Some (y + 2))) -> y + 1 == x
  proof inj-opt-arith x y h = by grind

  proof inj-pair-no :: (x :: Nat) -> (y :: Nat) -> (h :: Eq (MkPair x (y + 1)) (MkPair 5 (x + 2))) -> x == 5 && y == 6
  proof inj-pair-no x y h = by grind

  proof noconfusion-tag :: (x :: Nat) -> (y :: Nat) -> (h :: Eq (MkA x) (MkB y)) -> 1 == 2
  proof noconfusion-tag x y h = by grind

  proof noconfusion-nullary :: (t :: Tag) -> (x :: Nat) -> (h1 :: Eq t (MkA x)) -> (h2 :: Eq t Empty) -> 1 == 2
  proof noconfusion-nullary t x h1 h2 = by grind

  proof noconfusion-opt :: (opt :: Option Nat) -> (x :: Nat) -> (h1 :: Eq opt (Some x)) -> (h2 :: Eq opt None) -> 1 == 2
  proof noconfusion-opt opt x h1 h2 = by grind

  proof cycle-self :: (x :: Box) -> (h :: Eq x (MkBox x)) -> 1 == 2
  proof cycle-self x h = by grind

  proof cycle-mutual :: (x :: Flip) -> (y :: Flip) -> (h1 :: Eq x (FlipA y)) -> (h2 :: Eq y (FlipB x)) -> 1 == 2
  proof cycle-mutual x y h1 h2 = by grind

  bounded-pair :: (a :: Nat) -> (b :: Nat) -> (h :: Eq (MkPair a (b + 1)) (MkPair 15 (a + 7))) -> Fin 22
  bounded-pair a b h = Fin b (by grind)
"#,
    );
}

#[test]
fn constructor_soundness_negative_and_stale_cases() {
    refuses(
        r#"
  data Tag where
    MkA :: Nat -> Tag
    MkB :: Nat -> Tag

  proof bad-inj :: (x :: Nat) -> (y :: Nat) -> (h :: Eq (MkA x) (MkA y)) -> x == y + 1
  proof bad-inj x y h = by grind
"#,
        "could not prove",
    );

    refuses(
        r#"
  data Pair a b where
    MkPair :: a -> b -> Pair a b

  proof bad-pair :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h :: Eq (MkPair a b) (MkPair a c)) -> a == c
  proof bad-pair a b c h = by grind
"#,
        "could not prove",
    );

    refuses(
        r#"
  data Tag where
    MkA :: Nat -> Tag
    MkB :: Nat -> Tag

  unsafe-ctor-stale :: forall region. Mut region Nat -> (a :: Nat) -> (h :: Eq (MkA a) (MkA 3)) -> Option (Fin 5)
  unsafe-ctor-stale m a h = case decide (copyOut m == a) of
    Yes eq -> let u = refSet m 9 in Some (Fin (copyOut m) (by grind))
    No _ -> None
"#,
        "stale evidence",
    );
}

#[test]
fn polynomial_ring_congruence_and_stale_evidence() {
    checks(&format!(
        r#"{HELPERS}
  fi :: Int -> Int
  fi x = case x of
    0 -> 1
    n -> n + 1

  proof ring-distrib-congr :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> f ((a + b) * c) == f (a * c + b * c)
  proof ring-distrib-congr a b c = by grind

  proof ring-diff-squares :: (a :: Int) -> (b :: Int) -> fi ((a - b) * (a + b)) == fi (a * a - b * b)
  proof ring-diff-squares a b = by grind

  proof ring-subst-factor :: (x :: Nat) -> (y :: Nat) -> (z :: Nat) -> (a :: Nat) -> (b :: Nat) -> (h :: x + y == z) -> f (x * (a + b) + y * (a + b)) == f (z * a + z * b)
  proof ring-subst-factor x y z a b h = by grind

  proof ring-quadratic-subst :: (a :: Nat) -> (b :: Nat) -> (h :: a == b + 1) -> f (a * a) == f (b * b + 2 * b + 1)
  proof ring-quadratic-subst a b h = by grind

  proof ring-to-la-bridge :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h :: a * (b + c) <= 10) -> a * b + a * c <= 11
  proof ring-to-la-bridge a b c h = by grind

  proof ring-cancel-contra :: (a :: Int) -> (b :: Int) -> (c :: Int) -> (h :: (a + b) * c - a * c - b * c == 1) -> 1 == 2
  proof ring-cancel-contra a b c h = by grind

  -- Runtime Fin witness using ring congruence + LA.
  stride-fin :: (rows :: Nat) -> (cols :: Nat) -> (i :: Nat) -> (h :: i < rows * cols + cols) -> Fin ((rows + 1) * cols)
  stride-fin rows cols i h = Fin i (by grind)
"#
    ));

    refuses(
        &format!(
            r#"{HELPERS}
  proof bad-ring-distrib :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> f (a * (b + c)) == f (a * b + c)
  proof bad-ring-distrib a b c = by grind
"#
        ),
        "could not prove",
    );

    refuses(
        r#"
  bump :: Nat -> Nat
  bump x = x + 1

  unsafe-ring-stale :: forall region. Mut region Nat -> (b :: Nat) -> Option (Fin 5)
  unsafe-ring-stale m b = case decide (copyOut m == b + 1) of
    Yes eq -> case decide (bump (b * b + 2 * b + 1) < 5) of
      Yes lt -> let u = refSet m 9 in Some (Fin (bump (copyOut m * copyOut m)) (by grind))
      No _ -> None
    No _ -> None
"#,
        "stale evidence",
    );
}

#[test]
fn gcd_deglex_monotonicity_and_int_promoted_parity() {
    checks(&format!(
        r#"{HELPERS}
  fi-inline :: Int -> Int
  fi-inline x = x + 1

  proof ring-int-inline :: (a :: Int) -> (b :: Int) -> fi-inline ((a - b) * (a + b)) == fi-inline (a * a - b * b)
  proof ring-int-inline a b = by grind

  proof ring-gcd-scale :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h :: 2 * a + 2 * b == 2 * c) -> f (a + b) == f c
  proof ring-gcd-scale a b c h = by grind

  proof ring-gcd-contra :: (a :: Int) -> (b :: Int) -> (h :: 2 * a + 2 * b == 1) -> 1 == 2
  proof ring-gcd-contra a b h = by grind

  proof ring-deglex-mul :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (d :: Nat) -> (e :: Nat) -> (h :: a * b == c * d) -> f (a * b * e) == f (c * d * e)
  proof ring-deglex-mul a b c d e h = by grind

  grid-fin :: (rows :: Nat) -> (cols :: Nat) -> (i :: Nat) -> (j :: Nat) -> (hi :: i < rows) -> (hj :: j < cols) -> Fin (rows * cols)
  grid-fin rows cols i j hi hj = Fin (i * cols + j) (by grind)

  proof mono-pos-mul :: (a :: Int) -> (b :: Int) -> (ha :: a > 0) -> (hb :: b > 0) -> a * b > 0
  proof mono-pos-mul a b ha hb = by grind
"#
    ));

    refuses(
        r#"
  proof bad-mono-signed :: (a :: Int) -> (b :: Int) -> (c :: Int) -> (h :: a <= b) -> a * c <= b * c
  proof bad-mono-signed a b c h = by grind
"#,
        "could not prove",
    );

    refuses(
        r#"
  unsafe-mono-stale :: forall region. Mut region Nat -> (rows :: Nat) -> (cols :: Nat) -> (j :: Nat) -> Option (Fin (rows * cols))
  unsafe-mono-stale m rows cols j = case decide (copyOut m < rows) of
    Yes hi -> case decide (j < cols) of
      Yes hj -> let u = refSet m 9 in Some (Fin (copyOut m * cols + j) (by grind))
      No _ -> None
    No _ -> None
"#,
        "stale evidence",
    );
}

#[test]
fn groebner_spoly_cancellation_and_signed_nonlinear_parity() {
    checks(&format!(
        r#"{HELPERS}
  proof spoly-chain :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h1 :: a * b == 1) -> (h2 :: b * c == 1) -> f a == f c
  proof spoly-chain a b c h1 h2 = by grind

  proof lin-backsub-mono :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (d :: Nat) -> (e :: Nat) -> (h1 :: a * b == c * d) -> (h2 :: a == e) -> f (e * b) == f (c * d)
  proof lin-backsub-mono a b c d e h1 h2 = by grind

  proof cancel-nz-factor :: (a :: Int) -> (x :: Int) -> (y :: Int) -> (h1 :: a * x == a * y) -> (h2 :: a /= 0) -> x == y
  proof cancel-nz-factor a x y h1 h2 = by grind

  proof cancel-zero-prod :: (a :: Int) -> (b :: Int) -> (h1 :: a * b == 0) -> (h2 :: a /= 0) -> b == 0
  proof cancel-zero-prod a b h1 h2 = by grind

  proof sq-nonneg :: (x :: Int) -> x * x >= 0
  proof sq-nonneg x = by grind

  proof sq-nz-pos :: (x :: Int) -> (h :: x /= 0) -> x * x >= 1
  proof sq-nz-pos x h = by grind

  proof amgm-two :: (a :: Int) -> (b :: Int) -> 2 * (a * b) <= a * a + b * b
  proof amgm-two a b = by grind

  proof mono-neg-flip :: (a :: Int) -> (b :: Int) -> (c :: Int) -> (hc :: c <= 0) -> (hab :: a <= b) -> b * c <= a * c
  proof mono-neg-flip a b c hc hab = by grind

  proof mono-opp-signs :: (a :: Int) -> (b :: Int) -> (ha :: a > 0) -> (hb :: b < 0) -> a * b < 0
  proof mono-opp-signs a b ha hb = by grind

  proof mono-bilinear-m3 :: (a :: Int) -> (b :: Int) -> (c :: Int) -> (d :: Int) -> (ha0 :: 0 <= a) -> (hac :: a <= c) -> (hb0 :: 0 <= b) -> (hbd :: b <= d) -> a * b <= c * d
  proof mono-bilinear-m3 a b c d ha0 hac hb0 hbd = by grind

  stride-trans-fin :: (rows :: Nat) -> (cols :: Nat) -> (i :: Nat) -> (k :: Nat) -> (j :: Nat) -> (h1 :: i + 1 <= k) -> (h2 :: k <= rows) -> (h3 :: j < cols) -> Fin (rows * cols)
  stride-trans-fin rows cols i k j h1 h2 h3 = Fin (i * cols + j) (by grind)
"#
    ));

    refuses(
        r#"
  proof bad-cancel-no-nz :: (a :: Int) -> (x :: Int) -> (y :: Int) -> (h :: a * x == a * y) -> x == y
  proof bad-cancel-no-nz a x y h = by grind
"#,
        "could not prove",
    );

    refuses(
        r#"
  unsafe-cancel-stale :: forall region. Mut region Nat -> (x :: Nat) -> (y :: Nat) -> Option (Fin 5)
  unsafe-cancel-stale m x y = case decide (x /= 0) of
    Yes hnz -> case decide (x * copyOut m == x * y) of
      Yes hxy -> case decide (y < 5) of
        Yes hlt -> let u = refSet m 9 in Some (Fin (copyOut m) (by grind))
        No _ -> None
      No _ -> None
    No _ -> None
"#,
        "stale evidence",
    );
}

#[test]
fn nonmonic_spoly_scaled_amgm_and_multibinding_stale_parity() {
    checks(&format!(
        r#"{HELPERS}
  proof amgm-unparen :: (a :: Int) -> (b :: Int) -> 2 * a * b <= a * a + b * b
  proof amgm-unparen a b = by grind

  proof neg-peel-m2 :: (a :: Int) -> (b :: Int) -> (ha :: 0 <= a) -> (hb :: 0 <= b) -> (0 - a) * b <= 0
  proof neg-peel-m2 a b ha hb = by grind

  proof scaled-m1 :: (i :: Int) -> (rows :: Int) -> (cols :: Int) -> (h :: i <= rows) -> (hc :: 0 <= cols) -> 2 * i * cols <= 2 * rows * cols
  proof scaled-m1 i rows cols h hc = by grind

  proof spoly-nonmonic :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h1 :: 2 * a * b == 1) -> (h2 :: 3 * b * c == 1) -> f (2 * a) == f (3 * c)
  proof spoly-nonmonic a b c h1 h2 = by grind

  proof lin-nonunit-chain :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (h1 :: 2 * a == 3 * b) -> (h2 :: 3 * b == 2 * c) -> f a == f c
  proof lin-nonunit-chain a b c h1 h2 = by grind

  proof lin-nonunit-sum :: (a :: Int) -> (b :: Int) -> (c :: Int) -> (h1 :: 2 * a == 3 * b) -> (h2 :: 2 * a + 3 * c == 6) -> b + c == 2
  proof lin-nonunit-sum a b c h1 h2 = by grind
"#
    ));

    refuses(
        r#"
  unsafe-multistale :: forall region. Mut region Nat -> (k :: Nat) -> (x :: Nat) -> (y :: Nat) -> Option (Fin 5)
  unsafe-multistale m k x y = case decide (k == copyOut m) of
    Yes eq -> case decide (k * x == k * y) of
      Yes hxy -> case decide (copyOut m /= 0) of
        Yes hnz -> case decide (x < 5) of
          Yes hlt -> let u = refSet m 0 in Some (Fin y (by grind))
          No _ -> None
        No _ -> None
      No _ -> None
    No _ -> None
"#,
        "stale evidence",
    );
}

#[test]
fn symbolic_promoted_unfolding_in_grind_parity() {
    checks(&format!(
        r#"{HELPERS}
  double :: Nat -> Nat
  double x = x + x

  sq :: Nat -> Nat
  sq x = x * x

  affine-mix :: Int -> Int -> Int
  affine-mix a b = 2 * a + b

  proof double-add :: (a :: Nat) -> (b :: Nat) -> double (a + b) == double a + double b
  proof double-add a b = by grind

  proof sq-binom :: (a :: Nat) -> (b :: Nat) -> sq (a + b) == sq a + 2 * a * b + sq b
  proof sq-binom a b = by grind

  proof congruence-over-unfold :: (a :: Nat) -> (b :: Nat) -> (h :: a == b) -> f (double a) == f (b + b)
  proof congruence-over-unfold a b h = by grind

  proof affine-combo :: (a :: Int) -> (b :: Int) -> affine-mix (a + 1) (2 * b) == 2 * (a + b) + 2
  proof affine-combo a b = by grind
"#
    ));

    refuses(
        r#"
  double :: Nat -> Nat
  double x = x + x

  unsafe-sym-unfold-stale :: forall region. Mut region Nat -> Option (Fin 5)
  unsafe-sym-unfold-stale m = case decide (double (copyOut m) < 10) of
    Yes h -> let u = refSet m 9 in Some (Fin (copyOut m) (by grind))
    No _ -> None
"#,
        "stale evidence",
    );
}
