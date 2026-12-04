//! Integration tests for Congruence Closure + Integer Presburger Arithmetic
//! (`grind` with `omega` Nelson-Oppen combination).
//!
//! Routed through `common::source_frontend::check_sources` so every test runs
//! against both the Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    if let Err(e) = check_sources(&src, "<grind-omega-test>") {
        panic!("expected acceptance: {e}");
    }
}

fn refuses_any(body: &str, needles: &[&str]) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    let err = match check_sources(&src, "<grind-omega-test>") {
        Ok(_) => panic!("expected rejection containing one of {needles:?}"),
        Err(e) => e.to_string(),
    };
    assert!(
        needles.iter().any(|n| err.contains(n)),
        "expected one of {needles:?}, got {err}"
    );
}

/// Recursive total helpers so symbolic calls `f x`, `g x`, `h x`, `fi x` stay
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

  h :: Nat -> Nat
  h x = case x of
    0 -> 5
    n -> h (n - 1) + 3

  fi :: Int -> Int
  fi x = if x <= 0 then 1 else fi (x - 1) + 2
"#;

#[test]
fn presburger_gcd_cuts_feed_congruence_closure() {
    checks(&format!(
        r#"{HELPERS}
  -- Basic GCD cut tightening feeding congruence: 2*x <= 3 => x <= 1, with 2*x >= 2 => x == 1.
  proof gcd-to-cc-one :: (x :: Nat) -> (h1 :: 2 * x <= 3) -> (h2 :: 2 * x >= 2) -> f x == f 1
  proof gcd-to-cc-one x h1 h2 = by grind

  -- Mixed divisors: 2*x <= 5 => x <= 2, 3*x >= 6 => x >= 2 => x == 2.
  proof gcd-to-cc-two :: (x :: Nat) -> (h1 :: 2 * x <= 5) -> (h2 :: 3 * x >= 6) -> f x == f 2
  proof gcd-to-cc-two x h1 h2 = by grind

  -- Neither side divides evenly: 5/3 <= x <= 5/2 => x == 2.
  proof gcd-to-cc-both-tight :: (x :: Nat) -> (h1 :: 2 * x <= 5) -> (h2 :: 3 * x >= 5) -> f x == f 2
  proof gcd-to-cc-both-tight x h1 h2 = by grind

  -- Negative Int GCD cut feeding congruence: -2 <= 2*x <= -1 => x == -1.
  proof gcd-to-cc-neg-int :: (x :: Int) -> (h1 :: 2 * x <= -1) -> (h2 :: 2 * x >= -2) -> fi x == fi (-1)
  proof gcd-to-cc-neg-int x h1 h2 = by grind

  -- Difference-form GCD tightening: 2*x <= 2*y + 1 && 2*y <= 2*x + 1 => x == y => f x == f y.
  proof gcd-diff-to-cc :: (x :: Nat) -> (y :: Nat) -> (h1 :: 2 * x <= 2 * y + 1) -> (h2 :: 2 * y <= 2 * x + 1) -> f x == f y
  proof gcd-diff-to-cc x y h1 h2 = by grind

  -- Multi-variable GCD cut via Simplex MBTC `< 1` window:
  -- 2*x + 2*y <= 5 => x + y <= 2; with x >= 1, y >= 1 => x == 1 and y == 1.
  proof gcd-multivar-mbtc :: (x :: Nat) -> (y :: Nat) -> (h1 :: 2 * x + 2 * y <= 5) -> (h2 :: x >= 1) -> (h3 :: y >= 1) -> f x == f 1 && g y == g 1
  proof gcd-multivar-mbtc x y h1 h2 h3 = by grind

  -- Chained Presburger + Congruence: x == 1 => f x == f 1 == 2*y, y == 2 => f x == 4 => g (f x) == g 4.
  proof gcd-chain-nested :: (x :: Nat) -> (y :: Nat) -> (h1 :: 2 * x <= 3 && 2 * x >= 2) -> (h2 :: f 1 == 2 * y) -> (h3 :: 2 * y <= 5 && 2 * y >= 4) -> g (f x) == g 4 && h y == h 2
  proof gcd-chain-nested x y h1 h2 h3 = by grind
"#
    ));
}

#[test]
fn congruence_closure_feeds_presburger_and_ex_falso() {
    checks(&format!(
        r#"{HELPERS}
  -- Parity contradiction ex falso discharging arbitrary congruence goal.
  proof parity-ex-falso :: (x :: Int) -> (a :: Nat) -> (b :: Nat) -> (h :: 2 * x == 1) -> f a == f b
  proof parity-ex-falso x a b h = by grind

  proof even-odd-ex-falso :: (x :: Int) -> (y :: Int) -> (a :: Nat) -> (b :: Nat) -> (h :: 2 * x == 2 * y + 1) -> f a == f b
  proof even-odd-ex-falso x y a b h = by grind

  -- CC -> Presburger parity contradiction.
  proof cc-to-parity-false :: (a :: Nat) -> (b :: Nat) -> (h1 :: a == b) -> (h2 :: 2 * f a == 1) -> False
  proof cc-to-parity-false a b h1 h2 = by grind

  proof cc-to-parity-ex-falso :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (d :: Nat) -> (h1 :: a == b) -> (h2 :: f a == f b && 2 * f b == 1) -> g c == g d
  proof cc-to-parity-ex-falso a b c d h1 h2 = by grind

  -- CC -> Presburger GCD bound tightening.
  proof cc-to-gcd-upper :: (a :: Nat) -> (b :: Nat) -> (h1 :: a == b) -> (h2 :: 2 * f a <= 5) -> f b <= 2
  proof cc-to-gcd-upper a b h1 h2 = by grind

  proof cc-to-gcd-lower :: (a :: Nat) -> (b :: Nat) -> (h1 :: a == b) -> (h2 :: 2 * f a >= 3) -> f b >= 2
  proof cc-to-gcd-lower a b h1 h2 = by grind

  -- CC merges f a ~ f b so 2 * f a + 2 * f b becomes 4 * f a == 2 -> parity contradiction!
  proof cc-combines-for-parity :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (d :: Nat) -> (h1 :: a == b) -> (h2 :: f a + f b == 1) -> g c == g d
  proof cc-combines-for-parity a b c d h1 h2 = by grind
"#
    ));
}

#[test]
fn multi_hop_presburger_and_congruence_ping_pong() {
    checks(&format!(
        r#"{HELPERS}
  -- 3-hop alternating Presburger GCD <-> Congruence Closure ping-pong:
  -- Hop 1 (Presburger -> CC): 2*x <= 3 && 2*x >= 2 => x == 1 => f x == f 1
  -- Hop 2 (CC -> Presburger -> CC): 2*y <= 2*f 1 + 1 && 2*y >= 2*f x => y == f 1 => g y == g (f 1)
  -- Hop 3 (CC -> Presburger -> CC): 2*z <= 2*g y + 1 && 2*z >= 2*g (f 1) => z == g (f 1) => h z == h (g (f x))
  proof ping-pong-three-hops
    :: (x :: Nat) -> (y :: Nat) -> (z :: Nat)
    -> (h1 :: 2 * x <= 3 && 2 * x >= 2)
    -> (h2 :: 2 * y <= 2 * f 1 + 1 && 2 * y >= 2 * f x)
    -> (h3 :: 2 * z <= 2 * g y + 1 && 2 * z >= 2 * g (f 1))
    -> h z == h (g (f x))
  proof ping-pong-three-hops x y z h1 h2 h3 = by grind

  -- 4-hop ping-pong ending with a Presburger upper-bound goal on the final congruent term.
  proof ping-pong-four-hops-bound
    :: (x :: Nat) -> (y :: Nat) -> (z :: Nat) -> (w :: Nat)
    -> (h1 :: 2 * x <= 3 && 2 * x >= 2)
    -> (h2 :: 2 * y <= 2 * f 1 + 1 && 2 * y >= 2 * f x)
    -> (h3 :: 2 * z <= 2 * g y + 1 && 2 * z >= 2 * g (f 1))
    -> (h4 :: 2 * w <= 2 * h z + 1 && 2 * w >= 2 * h (g (f 1)))
    -> (h5 :: 2 * f w <= 7)
    -> f (h (g (f x))) <= 3
  proof ping-pong-four-hops-bound x y z w h1 h2 h3 h4 h5 = by grind
"#
    ));
}

#[test]
fn presburger_exchange_saturates_beyond_four_rounds() {
    let mut body = String::from(HELPERS);
    body.push_str("\n  proof deep-exchange :: (a :: Nat) -> (b :: Nat)");
    for i in 0..9 {
        body.push_str(&format!(" -> (x{i} :: Nat)"));
    }
    body.push_str(" -> (h0 :: 2 * x0 <= 2 * a + 1 && 2 * x0 >= 2 * a)");
    for i in 1..9 {
        body.push_str(&format!(
            " -> (h{i} :: 2 * x{i} <= 2 * f x{} + 1 && 2 * x{i} >= 2 * f x{})",
            i - 1, i - 1
        ));
    }
    body.push_str(" -> (heq :: a == b) -> f x8 == ");
    for _ in 0..9 {
        body.push_str("(f ");
    }
    body.push('b');
    body.extend(std::iter::repeat_n(')', 9));
    body.push('\n');
    body.push_str("  proof deep-exchange a b");
    for i in 0..9 {
        body.push_str(&format!(" x{i}"));
    }
    for i in 0..9 {
        body.push_str(&format!(" h{i}"));
    }
    body.push_str(" heq = by grind\n");
    checks(&body);
}

#[test]
fn gray_shadow_and_int_split_with_congruence_closure() {
    checks(&format!(
        r#"{HELPERS}
  -- Gap in (4/3, 3/2) has no integer solution -> ex falso discharges f a == f b.
  proof gap-no-int-cc :: (x :: Int) -> (a :: Nat) -> (b :: Nat) -> (h1 :: 2 * x <= 3) -> (h2 :: 3 * x >= 4) -> f a == f b
  proof gap-no-int-cc x a b h1 h2 = by grind

  -- 4-corner-cut unit square requires IntSplit + GcdCut -> ex falso discharges f a == f b.
  proof unit-square-int-split-cc
    :: (x :: Int) -> (y :: Int) -> (a :: Nat) -> (b :: Nat)
    -> (h1 :: 3 * x + 2 * y >= 1)
    -> (h2 :: 2 * x + 3 * y <= 4)
    -> (h3 :: 3 * x - 2 * y <= 2)
    -> (h4 :: 2 * y - 3 * x <= 1)
    -> (hx0 :: 0 <= x) -> (hx1 :: x <= 1)
    -> (hy0 :: 0 <= y) -> (hy1 :: y <= 1)
    -> f a == f b
  proof unit-square-int-split-cc x y a b h1 h2 h3 h4 hx0 hx1 hy0 hy1 = by grind

  -- CC rewrites f b -> f a, exposing Frobenius impossibility 3 * f a + 5 * g a == 7 over Nat (IntSplit).
  proof cc-frobenius-int-split
    :: (a :: Nat) -> (b :: Nat) -> (c :: Nat) -> (d :: Nat)
    -> (h1 :: a == b)
    -> (h2 :: 3 * f a + 5 * g b == 7)
    -> h c == h d
  proof cc-frobenius-int-split a b c d h1 h2 = by grind
"#
    ));
}

#[test]
fn soundness_negative_cases_and_stale_mutable_evidence() {
    // 1. Satisfiable Presburger + CC goals MUST be rejected.
    refuses_any(
        &format!(
            r#"{HELPERS}
  -- x = 2 satisfies 2*x <= 4 && 2*x >= 2, so f x == f 1 does NOT hold.
  proof bad-sat-interval :: (x :: Nat) -> (h1 :: 2 * x <= 4) -> (h2 :: 2 * x >= 2) -> f x == f 1
  proof bad-sat-interval x h1 h2 = by grind
"#
        ),
        &["could not prove"],
    );

    refuses_any(
        &format!(
            r#"{HELPERS}
  -- f a = 2 satisfies 2 * f a <= 4, so f b <= 1 does NOT hold.
  proof bad-cc-gcd :: (a :: Nat) -> (b :: Nat) -> (h1 :: a == b) -> (h2 :: 2 * f a <= 4) -> f b <= 1
  proof bad-cc-gcd a b h1 h2 = by grind
"#
        ),
        &["could not prove"],
    );

    refuses_any(
        &format!(
            r#"{HELPERS}
  -- x = y + 1 satisfies 2*x <= 2*y + 2 && 2*y <= 2*x + 2, so f x == f y does NOT hold.
  proof bad-diff-slack :: (x :: Nat) -> (y :: Nat) -> (h1 :: 2 * x <= 2 * y + 2) -> (h2 :: 2 * y <= 2 * x + 2) -> f x == f y
  proof bad-diff-slack x y h1 h2 = by grind
"#
        ),
        &["could not prove"],
    );

    // 2. Int MUST NEVER be assumed >= 0.
    refuses_any(
        &format!(
            r#"{HELPERS}
  -- For Int, 2*x <= 1 allows x = -1, so fi x == fi 0 MUST be rejected.
  proof bad-int-nonneg-cc :: (x :: Int) -> (h :: 2 * x <= 1) -> fi x == fi 0
  proof bad-int-nonneg-cc x h = by grind
"#
        ),
        &["could not prove"],
    );

    refuses_any(
        r#"
  proof bad-int-ge-zero :: (x :: Int) -> x >= 0
  proof bad-int-ge-zero x = by grind
"#,
        &["could not prove"],
    );

    // 3. Wrapping machine integers (U64) MUST stay opaque (never linearized).
    refuses_any(
        r#"
  import Data.Machine

  need-u64-gt :: (x :: U64) -> (y :: U64) -> (h :: y > x) -> Int
  need-u64-gt x y h = 0

  bad-u64-wrap-grind :: (x :: U64) -> Int
  bad-u64-wrap-grind x = let y = wrapping-add-u64 x 1 in need-u64-gt x y (by grind)
"#,
        &["could not prove"],
    );

    // 4. Stale mutable evidence (`refSet m 9`) MUST ALWAYS be rejected with "stale evidence",
    //    even when `grind` discharges the goal via Presburger GCD cuts + CC!
    refuses_any(
        r#"
  unsafe-grind-gcd :: forall region. Mut region Nat -> Option (Fin 3)
  unsafe-grind-gcd m = case decide (2 * copyOut m <= 5) of
    Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (by grind))
    No _ -> None
"#,
        &["stale evidence"],
    );

    refuses_any(
        r#"
  unsafe-grind-cc-gcd :: forall region. Mut region Nat -> (a :: Nat) -> Option (Fin 3)
  unsafe-grind-cc-gcd m a = case decide (copyOut m == a) of
    Yes eq -> case decide (2 * a <= 5) of
      Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (by grind))
      No _ -> None
    No _ -> None
"#,
        &["stale evidence"],
    );

    refuses_any(
        &format!(
            r#"{HELPERS}
  need-eq :: (x :: Nat) -> (y :: Nat) -> (h :: f x == f y) -> Int
  need-eq x y h = 0

  unsafe-grind-gcd-to-cc :: forall region. Mut region Nat -> Int
  unsafe-grind-gcd-to-cc m = case decide (2 * copyOut m <= 3) of
    Yes hi -> case decide (2 * copyOut m >= 2) of
      Yes lo -> let u = refSet m 9 in need-eq (copyOut m) 1 (by grind)
      No _ -> 0
    No _ -> 0
"#
        ),
        &["stale evidence"],
    );
}
