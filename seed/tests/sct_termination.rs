//! Size-Change Termination (SCT) integration tests routed through
//! `common::source_frontend` so they run identically against both the Rust
//! seed and the Stage 3 self-hosted compiler.
//!
//! Tests cover Lee-Jones-Ben-Amram (POPL 2001) & Abel-Altenkirch (JFP 2002)
//! multi-parameter lexicographic descent, constructor reconstruction, argument
//! permutation, mutually recursive `spec` SCCs, and sound rejection of
//! non-terminating / higher-order escapes.

mod common;
use common::source_frontend::{check_sources, run_source};

#[track_caller]
fn refuses_all(label: &str, source: &str, expected_substrs: &[&str]) {
    let err = check_sources(source, "sct-test.cinch")
        .err()
        .unwrap_or_else(|| panic!("{label}: expected failure, but program checked"));
    let msg = err.to_string();
    for expected in expected_substrs {
        assert!(
            msg.contains(expected),
            "{label}: expected error containing {expected:?}, got: {msg}"
        );
    }
}

#[track_caller]
fn refuses(label: &str, source: &str, expected_substr: &str) {
    refuses_all(label, source, &[expected_substr]);
}

#[test]
fn ackermann_spec_passes_sct() {
    let source = r#"module Main where
  data Count where
    Z :: Count
    S :: Count -> Count

  spec ack :: Count -> Count -> Count
  ack Z n = S n
  ack (S m) Z = ack m (S Z)
  ack (S m) (S n) = ack m (ack (S m) n)

  main :: Int
  main = 42
"#;
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn lexicographic_list_merge_passes_sct() {
    let source = r#"module Main where
  spec merge-lists :: List Nat -> List Nat -> List Nat
  merge-lists [] ys = ys
  merge-lists xs [] = xs
  merge-lists (x : xs) (y : ys) =
    if x <= y then x : merge-lists xs (y : ys)
    else y : merge-lists (x : xs) ys

  main :: Int
  main = 42
"#;
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn swapped_arguments_with_strict_descent_pass_sct() {
    let source = r#"module Main where
  data Count where
    Z :: Count
    S :: Count -> Count

  spec rot :: Count -> Count -> Count
  rot Z y = y
  rot (S x) y = rot y x

  main :: Int
  main = 42
"#;
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn mutually_recursive_even_odd_specs_pass_sct() {
    let source = r#"module Main where
  data Count where
    Z :: Count
    S :: Count -> Count

  spec even-c :: Count -> Bool
  even-c Z = True
  even-c (S n) = odd-c n

  spec odd-c :: Count -> Bool
  odd-c Z = False
  odd-c (S n) = even-c n

  main :: Int
  main = 42
"#;
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn guarded_nat_arithmetic_ackermann_gcd_and_halving_pass_sct() {
    let source = r#"module Main where
  spec countdown :: Nat -> Nat
  countdown n = if n == 0 then 0 else countdown (n - 1)

  spec nat-ack :: Nat -> Nat -> Nat
  nat-ack m n =
    if m == 0 then n + 1
    else if n == 0 then nat-ack (m - 1) 1
    else nat-ack (m - 1) (nat-ack m (n - 1))

  spec gcd :: Nat -> Nat -> Nat
  gcd a b = if b == 0 then a else gcd b (a % b)

  spec log2-nat :: Nat -> Nat
  log2-nat n = if n <= 1 then 0 else 1 + log2-nat (n / 2)

  main :: Int
  main = 42
"#;
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn higher_order_map_and_foldr_structural_descent_pass_sct() {
    let source = r#"module Main where
  data Tree where
    Node :: Nat -> List Tree -> Tree

  spec sum-nats :: List Nat -> Nat
  sum-nats xs = case xs of
    [] -> 0
    x : rest -> x + sum-nats rest

  spec tree-sum :: Tree -> Nat
  tree-sum (Node x children) = x + sum-nats (map (\c -> tree-sum c) children)

  spec tree-sum-eta :: Tree -> Nat
  tree-sum-eta (Node x children) = x + sum-nats (map tree-sum-eta children)

  spec tree-count :: Tree -> Nat
  tree-count (Node _ children) = 1 + foldr (\c acc -> tree-count c + acc) 0 children

  main :: Int
  main = 42
"#;
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn multi_clause_and_mutual_proofs_pass_sct() {
    let source = r#"module Main where
  data Count where
    Z :: Count
    S :: Count -> Count

  proof multi-clause-proof :: (m :: Count) -> (n :: Count) -> Eq 1 1
  multi-clause-proof Z n = refl
  multi-clause-proof (S m) Z = multi-clause-proof m (S Z)
  multi-clause-proof (S m) (S n) = multi-clause-proof (S m) n

  proof even-p :: (n :: Count) -> Eq 1 1
  even-p Z = refl
  even-p (S n) = odd-p n

  proof odd-p :: (n :: Count) -> Eq 1 1
  odd-p Z = refl
  odd-p (S n) = even-p n

  main :: Int
  main = 42
"#;
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn non_terminating_multi_arg_and_swapped_and_mutual_cycles_are_rejected() {
    refuses(
        "reset-without-decrease",
        r#"module Main where
  data Count where
    Z :: Count
    S :: Count -> Count

  spec loop2 :: Count -> Count -> Count
  loop2 m n = loop2 m Z

  main :: Int
  main = 0
"#,
        "must terminate",
    );

    refuses_all(
        "swapped-without-strict-step",
        r#"module Main where
  data Count where
    Z :: Count
    S :: Count -> Count

  spec spin-swap :: Count -> Count -> Count
  spin-swap x y = spin-swap y x

  main :: Int
  main = 0
"#,
        &["must terminate", "idempotent call cycle", "param#0 -> param#0 (<=)"],
    );

    refuses(
        "one-good-call-does-not-excuse-non-decreasing-call",
        r#"module Main where
  data Count where
    Z :: Count
    S :: Count -> Count

  spec bad :: Count -> Nat
  bad Z = 0
  bad (S u) = bad u + bad (S u)

  main :: Int
  main = 0
"#,
        "must terminate",
    );

    refuses_all(
        "mutual-non-decreasing-specs",
        r#"module Main where
  data Count where
    Z :: Count
    S :: Count -> Count

  spec ping :: Count -> Count -> Count
  ping x y = pong y x

  spec pong :: Count -> Count -> Count
  pong x y = ping y x

  main :: Int
  main = 0
"#,
        &["mutually recursive", "idempotent call cycle"],
    );

    refuses(
        "higher-order-escape-in-spec",
        r#"module Main where
  data Count where
    Z :: Count
    S :: Count -> Count

  spec hidden :: Count -> Count
  hidden Z = Z
  hidden (S n) = let f = hidden in f n

  main :: Int
  main = 0
"#,
        "must terminate",
    );

    refuses_all(
        "swapped-proof-cycle-is-rejected",
        r#"module Main where
  data Count where
    Z :: Count
    S :: Count -> Count

  proof bad-proof :: (m :: Count) -> (n :: Count) -> Eq 1 1
  bad-proof m n = bad-proof n m

  main :: Int
  main = 0
"#,
        &["must terminate", "idempotent call cycle", "param#0 -> param#0 (<=)"],
    );

    refuses_all(
        "unguarded-nat-div-is-rejected",
        r#"module Main where
  spec bad-div :: Nat -> Nat
  bad-div n = bad-div (n / 2)

  main :: Int
  main = 0
"#,
        &["must terminate", "idempotent call cycle"],
    );

    refuses_all(
        "signed-int-subtraction-is-rejected",
        r#"module Main where
  spec bad-int :: Int -> Int
  bad-int n = if n == 0 then 0 else bad-int (n - 1)

  main :: Int
  main = 0
"#,
        &["must terminate", "idempotent call cycle"],
    );

    refuses_all(
        "mutual-non-decreasing-proofs-are-rejected",
        r#"module Main where
  data Count where
    Z :: Count
    S :: Count -> Count

  proof bad-p1 :: (n :: Count) -> Eq 1 1
  bad-p1 n = bad-p2 n

  proof bad-p2 :: (n :: Count) -> Eq 1 1
  bad-p2 n = bad-p1 n

  main :: Int
  main = 0
"#,
        &["mutually recursive", "idempotent call cycle"],
    );
}

#[test]
fn temporal_recurrence_accepts_lexicographic_permuted_and_nat_sct() {
    let source = r#"
module Main where
  -- Lexicographic descent across two lists: first call shrinks `ys` with `xs = Nil`,
  -- second call shrinks `xs` while holding `ys` constant.
  merge-walk :: forall region. Mut region Nat -> List Nat -> List Nat -> Nat
  merge-walk m xs ys = case xs of
    Nil -> case ys of
      Nil -> copyOut m
      Cons _ yrest ->
        let u = refSet m 3 in
        merge-walk m Nil yrest
    Cons _ xrest ->
      let u = refSet m 3 in
      merge-walk m xrest ys

  contract recurrence mergeRec for merge-walk where
    recur = (copyOut m < 5)

  -- Argument-swapping descent: `rot-walk m xs ys` calls `rot-walk m ys xrest`.
  rot-walk :: forall region. Mut region Nat -> List Nat -> List Nat -> Nat
  rot-walk m xs ys = case xs of
    Nil -> copyOut m
    Cons _ xrest ->
      let u = refSet m 2 in
      rot-walk m ys xrest

  contract recurrence rotRec for rot-walk where
    recur = (copyOut m < 5)

  -- Guarded Nat subtraction descent.
  nat-walk :: forall region. Mut region Nat -> Nat -> Nat
  nat-walk m n =
    if n == 0 then copyOut m
    else
      let u = refSet m 1 in
      nat-walk m (n - 1)

  contract recurrence natRec for nat-walk where
    recur = (copyOut m < 5)

  main :: Int
  main = 0
"#;
    check_sources(source, "sct-temporal-recurrence-ok.cinch")
        .unwrap_or_else(|e| panic!("expected SCT temporal recurrence to check, got: {e}"));
}

#[test]
fn temporal_recurrence_rejects_oscillating_and_swapped_non_terminating_cycles() {
    // Oscillating two-parameter recursion: Call 1 shrinks `xs` while growing `ys`,
    // Call 2 shrinks `ys` while growing `xs`. Each call individually shrinks some
    // argument, yet the composed cycle is non-terminating.
    refuses_all(
        "sct-temporal-recurrence-ping-bad",
        r#"
module Main where
  ping-walk :: forall region. Mut region Nat -> List Nat -> List Nat -> Nat
  ping-walk m xs ys = case xs of
    Cons _ xrest ->
      let u = refSet m 3 in
      ping-walk m xrest (Cons 0 (Cons 0 ys))
    Nil -> case ys of
      Cons _ yrest ->
        let u = refSet m 3 in
        ping-walk m (Cons 0 (Cons 0 xs)) yrest
      Nil -> copyOut m

  contract recurrence pingRec for ping-walk where
    recur = (copyOut m < 5)

  main :: Int
  main = 0
"#,
        &["temporal recurrence", "has no structural depth bound", "refused, never trusted"],
    );

    // Pure argument swap with no strict decrease anywhere.
    refuses_all(
        "sct-temporal-recurrence-swap-bad",
        r#"
module Main where
  spin-walk :: forall region. Mut region Nat -> List Nat -> List Nat -> Nat
  spin-walk m xs ys =
    let u = refSet m 3 in
    spin-walk m ys xs

  contract recurrence spinRec for spin-walk where
    recur = (copyOut m < 5)

  main :: Int
  main = 0
"#,
        &["temporal recurrence", "has no structural depth bound", "refused, never trusted"],
    );
}

#[test]
fn jpl_profile_accepts_permuted_and_guarded_nat_sct_recursion() {
    let source = r#"
#[profile("jpl")]
module Main where
  export main

  -- Argument-swapping structural descent (no single column strictly decreases).
  rot :: List Nat -> List Nat -> Nat
  rot xs ys = case xs of
    Nil -> case ys of
      Nil -> 0
      Cons _ _ -> 1
    Cons _ xrest -> rot ys xrest

  -- Guarded Nat Ackermann-style lexicographic descent (zero allocation).
  nat-lex :: Nat -> Nat -> Nat
  nat-lex m n =
    if m == 0 then n
    else if n == 0 then nat-lex (m - 1) 1
    else nat-lex (m - 1) (nat-lex m (n - 1))

  main :: Int
  main = case 2 + 2 of
    n -> case decide (n < 5) of
      Yes _ -> case decide (n < 3) of
        Yes _ -> 1
        No _ -> 2
      No _ -> 3
"#;
    check_sources(source, "sct-jpl-positive.cinch")
        .unwrap_or_else(|e| panic!("expected JPL SCT recursion to check, got: {e}"));
}
