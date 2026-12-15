//! Function.Combinators / Relation.Ord / Data.Bool consumer semantics.
//!
//! Each test compiles and runs a real program through the CLI pipeline
//! (`cinch::driver::{driver, Mode}`); the prelude is embedded, so the
//! project is a single `Main.cinch` that reaches the names through the
//! implicit surface (all three homes are re-exported by the facade).
//! Observed behaviour is the process exit code: each `main` returns 0
//! on success and a bitmask of the failed checks otherwise (check k
//! contributes bit 2^(k-1)), the pattern the sibling library tests use.
//! Every numeric literal is annotated where its type is not fixed by a
//! neighbouring operand, so no check rides on literal defaulting.
//!
//! Covered:
//!   Function.Combinators: `flip` reversing a non-commutative function,
//!     `on` comparing through a projection (and combining through one),
//!     the `apply-to` reverse-application pipe, `apply-n-times` at 0 and
//!     at n, `both` fan-out, and the pair projections `fst`/`snd`/
//!     `swap`/`curry`/`uncurry` with their round trips.
//!   Relation.Ord: `comparing` sorting a list of pairs by a key (with a
//!     local insertion sort consuming the `Ordering` comparator) and
//!     `Down` reversing an order, including through `comparing`.
//!   Data.Bool: `bool` on both branches.

mod common;

use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_funcord_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("Main.cinch"), main_src).expect("write Main.cinch");
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_main(name, main_src);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

#[test]
fn flip_reverses_a_non_commutative_function() {
    expect_ok(
        "flip",
        common::cinch_corpus::source("lib_function_ord", "flip_reverses_a_non_commutative_function"),
    );
}

#[test]
fn on_compares_through_a_projection() {
    expect_ok(
        "on",
        common::cinch_corpus::source("lib_function_ord", "on_compares_through_a_projection"),
    );
}

#[test]
fn apply_to_is_reverse_application() {
    expect_ok(
        "apply-to",
        common::cinch_corpus::source("lib_function_ord", "apply_to_is_reverse_application"),
    );
}

#[test]
fn pipeline_operator_chains_left_associatively() {
    expect_ok(
        "pipeline-op",
        common::cinch_corpus::source("lib_function_ord", "pipeline_operator_chains_left_associatively"),
    );
}

#[test]
fn apply_n_times_at_zero_and_at_n() {
    expect_ok(
        "apply-n-times",
        common::cinch_corpus::source("lib_function_ord", "apply_n_times_at_zero_and_at_n"),
    );
}

#[test]
fn both_fans_out() {
    expect_ok(
        "both",
        common::cinch_corpus::source("lib_function_ord", "both_fans_out"),
    );
}

#[test]
fn tuple_projections_and_round_trips() {
    expect_ok(
        "tuples",
        common::cinch_corpus::source("lib_function_ord", "tuple_projections_and_round_trips"),
    );
}

#[test]
fn comparing_sorts_by_key() {
    expect_ok(
        "comparing",
        common::cinch_corpus::source("lib_function_ord", "comparing_sorts_by_key"),
    );
}

#[test]
fn down_reverses_an_order() {
    expect_ok(
        "down",
        common::cinch_corpus::source("lib_function_ord", "down_reverses_an_order"),
    );
}

#[test]
fn bool_folds_both_branches() {
    expect_ok(
        "bool",
        common::cinch_corpus::source("lib_function_ord", "bool_folds_both_branches"),
    );
}
