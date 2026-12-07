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
}
