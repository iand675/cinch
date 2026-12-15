//! Coverage recorder tests: `Effect.Coverage`, the recorder half of
//! Ruby's `Coverage` (design/stdlib-parity-ruby.md, Tooling).
//!
//! Each test compiles a real multi-file project: the module under test
//! (`Effect/Coverage.cinch`) is written beside `Main.cinch` in a fresh
//! temp project directory and imported explicitly (`import
//! Effect.Coverage`), driven through the CLI pipeline like modules.rs.
//! `Effect.Coverage` is a new family module, so it is NOT in the
//! embedded prelude: the source is written out here, and the modules it
//! builds on (`Data.Map`'s tree, `Text.Show`'s formatting) resolve to
//! the embedded prelude. The sources exercise only consumer-visible
//! semantics:
//!   accumulation: repeated `coverage-hit` calls at one site count up,
//!                a fresh site starts at one, and other sites are
//!                untouched;
//!   order:        `coverage-counts` is ascending by label no matter
//!                what order the hits arrived in, and the report text
//!                follows it;
//!   merge:        identity on both sides, associativity over sample
//!                recorders, keywise addition at an overlapping label,
//!                and commutativity;
//!   total:        `coverage-total` equals the sum of the counts
//!                `coverage-counts` reports;
//!   empty:        the empty recorder reports an empty counts list, a
//!                zero total, and a well-formed total-only report.
//!
//! Each check is a top-level `let` in `main` returning 0 or its bit;
//! `main` sums them, so a nonzero exit code is a bitmask naming the
//! failed checks (check k contributes bit 2^(k-1)) and any failure mode
//! of one check shares that bit, keeping the total inside the 8-bit
//! exit status. The helpers are top-level because a `case` in a `let`
//! binder's right-hand side must indent past the binder's column under
//! the layout rules.

mod common;
use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const COVERAGE: &str = include_str!("../prelude/effect/coverage.cinch");

/// Helpers shared by the check programs: structural equality on
/// `List (String, Nat)` (there is no tuple `Eq` instance, and the
/// element pair is `String` and `Nat`), and the counts sum the total
/// agreement check compares against.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_coverage", "helpers")
}

/// The `Main` module of a check program: the explicit import of the
/// module under test, the shared helpers, then the program body.
fn main_module(body: &str) -> String {
    let mut src = String::from("\nimport data/machine (wrapping-add-u64)\nimport effect/coverage\n\n");
    src.push_str(helpers_src());
    src.push('\n');
    src.push_str(body);
    src.push('\n');
    src
}

/// Write the module under test and `Main.cinch` into a fresh temp
/// project directory and run it through the real driver.
fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_covtest_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [("Coverage.cinch", COVERAGE), ("Main.cinch", main_src)] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_exit(name: &str, body: &str, expected: i32) {
    let code = run_main(name, &main_module(body));
    assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}");
}

// ------------------------------------------------------------ accumulation

#[test]
fn hit_accumulation_counts_up_and_orders_by_label() {
    // Hits arrive out of label order ("b" before "a") and "a" repeats;
    // the counts list is ascending anyway, the report follows it, and a
    // fresh site starts at one.
    expect_exit(
        "coverage-hits",
        common::cinch_corpus::source("lib_coverage", "hit_accumulation_counts_up_and_orders_by_label"),
        0,
    );
}

// ------------------------------------------------------------------ merge

#[test]
fn merge_identity_associativity_and_keywise_sum() {
    // p = {a:1, b:1}, q = {b:2, c:1}, r = {a:1}. The identity is the
    // empty recorder, the operation is associative, equal labels add
    // (b is 1 + 2), and it is commutative.
    expect_exit(
        "coverage-merge",
        common::cinch_corpus::source("lib_coverage", "merge_identity_associativity_and_keywise_sum"),
        0,
    );
}

// ------------------------------------------------------------------ total

#[test]
fn total_agrees_with_the_sum_of_the_counts() {
    // For the empty recorder, a fresh hit, a repeated hit, and a merge,
    // `coverage-total` equals the sum of the counts the list reports.
    expect_exit(
        "coverage-total",
        common::cinch_corpus::source("lib_coverage", "total_agrees_with_the_sum_of_the_counts"),
        0,
    );
}

// ------------------------------------------------------------------ empty

#[test]
fn empty_recorder_reports_are_well_formed() {
    // The empty recorder has no sites and a zero total; its report is
    // the total line alone. A one-site recorder's report is the site
    // line then the total line.
    expect_exit(
        "coverage-empty",
        common::cinch_corpus::source("lib_coverage", "empty_recorder_reports_are_well_formed"),
        0,
    );
}
