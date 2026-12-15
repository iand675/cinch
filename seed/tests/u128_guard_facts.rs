//! Branch facts from `if` guards over `U128`. `Eq U128` and `Ord U128`
//! route to inline-LLVM `prim`s (`ne-u128` and friends) whose plans are
//! validated after every body, so the guard's selected method is read as a
//! forward body: its comparison is an obligation checked against the
//! validated plan before the program is accepted. An ordering guard must
//! still give `U128` no range fact it cannot have.

mod common;

use common::source_frontend::{check_sources, run_source};

fn expect_checks(name: &str, src: &str) {
    if let Err(e) = check_sources(src, name) {
        panic!("{name}: must check: {e}");
    }
}

fn expect_refused(name: &str, src: &str, needle: &str) {
    match check_sources(src, name) {
        Ok(()) => panic!("{name}: must be refused"),
        Err(e) => assert!(e.contains(needle), "{name}: unexpected refusal: {e}"),
    }
}

const NO_BRANCH_FACT: &str = "needs `Dec` evidence or a branch fact";

#[test]
fn a_u128_disequality_guard_discharges_a_divisor() {
    let src = common::cinch_corpus::source("u128_guard_facts", "a_u128_disequality_guard_discharges_a_divisor");
    match run_source(src) {
        Ok(code) => assert_eq!(code, 0, "the guarded division returned the wrong value (exit {code})"),
        Err(e) => panic!("the `d128 /= 0` guard must discharge `div-u128`'s divisor: {e}"),
    }
}

#[test]
fn a_u128_equality_guard_discharges_its_else_branch() {
    expect_checks("u128-eq-else", common::cinch_corpus::source("u128_guard_facts", "a_u128_equality_guard_discharges_its_else_branch"));
}

#[test]
fn a_u128_guard_on_another_value_does_not_discharge_a_divisor() {
    expect_refused("u128-ne-one", common::cinch_corpus::source("u128_guard_facts", "a_u128_guard_on_another_value_does_not_discharge_a_divisor"), NO_BRANCH_FACT);
    // The equality's then branch knows `d128 == 1`, its else branch nothing
    // about zero.
    expect_refused("u128-eq-one-else", common::cinch_corpus::source("u128_guard_facts", "a_u128_guard_on_another_value_does_not_discharge_a_divisor_2"), NO_BRANCH_FACT);
}

#[test]
fn a_u128_order_guard_states_no_range_fact() {
    // `x < y` makes `y` nonzero, which the guard does establish.
    expect_checks("u128-lt-nonzero", common::cinch_corpus::source("u128_guard_facts", "a_u128_order_guard_states_no_range_fact"));
    // It says nothing about `x`, and gives `U128` no `i128` range: `y`
    // may exceed `I128`'s maximum.
    expect_refused("u128-lt-left", common::cinch_corpus::source("u128_guard_facts", "a_u128_order_guard_states_no_range_fact_2"), NO_BRANCH_FACT);
    expect_refused("u128-lt-i128-range", common::cinch_corpus::source("u128_guard_facts", "a_u128_order_guard_states_no_range_fact_3"), NO_BRANCH_FACT);
}
