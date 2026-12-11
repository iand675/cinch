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
    let src = r#"
import data/wide

#[inline(never)]
probe: U64 -> U128 -> U128
probe denom num = let d128 = u64-to-u128 denom in if d128 /= 0 then div-u128 num d128 else 0

main: Int
main =
  if eq-u128 (probe 7 100) 14 then
    (if eq-u128 (probe 0 100) 0 then
      (if eq-u128 (probe 3 340282366920938463463374607431768211455) 113427455640312821154458202477256070485 then 0 else 3)
    else 2)
  else 1
"#;
    match run_source(src) {
        Ok(code) => assert_eq!(code, 0, "the guarded division returned the wrong value (exit {code})"),
        Err(e) => panic!("the `d128 /= 0` guard must discharge `div-u128`'s divisor: {e}"),
    }
}

#[test]
fn a_u128_equality_guard_discharges_its_else_branch() {
    expect_checks("u128-eq-else", r#"
import data/wide

probe: U64 -> U128 -> U128
probe denom num = let d128 = u64-to-u128 denom in if d128 == 0 then 0 else div-u128 num d128

main: Int
main = 0
"#);
}

#[test]
fn a_u128_guard_on_another_value_does_not_discharge_a_divisor() {
    expect_refused("u128-ne-one", r#"
import data/wide

probe: U64 -> U128 -> U128
probe denom num = let d128 = u64-to-u128 denom in if d128 /= 1 then div-u128 num d128 else 0

main: Int
main = 0
"#, NO_BRANCH_FACT);
    // The equality's then branch knows `d128 == 1`, its else branch nothing
    // about zero.
    expect_refused("u128-eq-one-else", r#"
import data/wide

probe: U128 -> U128 -> U128
probe d128 num = if d128 == 1 then 0 else div-u128 num d128

main: Int
main = 0
"#, NO_BRANCH_FACT);
}

#[test]
fn a_u128_order_guard_states_no_range_fact() {
    // `x < y` makes `y` nonzero, which the guard does establish.
    expect_checks("u128-lt-nonzero", r#"
import data/wide

probe: U128 -> U128 -> U128
probe x y = if x < y then div-u128 x y else 0

main: Int
main = 0
"#);
    // It says nothing about `x`, and gives `U128` no `i128` range: `y`
    // may exceed `I128`'s maximum.
    expect_refused("u128-lt-left", r#"
import data/wide

probe: U128 -> U128 -> U128
probe x y = if x < y then div-u128 y x else 0

main: Int
main = 0
"#, NO_BRANCH_FACT);
    expect_refused("u128-lt-i128-range", r#"
import data/wide

probe: U128 -> U128 -> { r: U128 | r <= 170141183460469231731687303715884105727 }
probe x y = if x < y then y else 0

main: Int
main = 0
"#, NO_BRANCH_FACT);
}
