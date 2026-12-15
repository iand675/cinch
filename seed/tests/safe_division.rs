//! Division is total by construction (`design/no-faults.md` section 3):
//! `nat-div`/`nat-rem`/`int-div`/`int-rem` and the `Div`/`Rem` operators
//! take a `NonZero` divisor. A numeral divisor decides its predicate at
//! compile time with nothing written, a variable divisor needs evidence
//! (a `decide` or a threaded `NonZero`), and `checked-div`/`checked-rem`
//! answer `None` for a zero divisor. Every program here runs through the
//! real driver.

mod common;

use common::source_frontend::{check_sources, run_source};

fn expect_run(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_err(name: &str, src: &str, needles: &[&str]) {
    match check_sources(src, name) {
        Ok(_) => panic!("{name}: expected an error, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            for n in needles {
                assert!(msg.contains(n), "{name}: error {msg:?} does not contain {n:?}");
            }
        }
    }
}

#[test]
fn literal_divisors_compile_unchanged_and_compute() {
    // Each failed check sets its own bit, so the exit code names it.
    expect_run(
        "literals",
        common::cinch_corpus::source("safe_division", "literal_divisors_compile_unchanged_and_compute"),
        0,
    );
}

#[test]
fn a_zero_literal_divisor_is_refused() {
    expect_err(
        "zero-literal",
        common::cinch_corpus::source("safe_division", "a_zero_literal_divisor_is_refused"),
        &["integer literal 0 is not a NonZero Nat", "NonZero"],
    );
}

#[test]
fn an_unrefined_variable_divisor_is_refused_naming_the_evidence() {
    expect_err(
        "unrefined-variable",
        common::cinch_corpus::source("safe_division", "an_unrefined_variable_divisor_is_refused_naming_the_evidence"),
        &["NonZero"],
    );
}

#[test]
fn the_carrier_must_be_a_number() {
    expect_err(
        "non-numeric-carrier",
        common::cinch_corpus::source("safe_division", "the_carrier_must_be_a_number"),
        &["`NonZero` decides", "Bool"],
    );
}

#[test]
fn a_decided_divisor_runs_both_branches() {
    expect_run(
        "decided",
        common::cinch_corpus::source("safe_division", "a_decided_divisor_runs_both_branches"),
        0,
    );
}

#[test]
fn a_threaded_divisor_needs_no_check_at_its_use() {
    expect_run(
        "threaded",
        common::cinch_corpus::source("safe_division", "a_threaded_divisor_needs_no_check_at_its_use"),
        0,
    );
}

#[test]
fn checked_division_is_none_on_zero() {
    expect_run(
        "checked",
        common::cinch_corpus::source("safe_division", "checked_division_is_none_on_zero"),
        0,
    );
}
