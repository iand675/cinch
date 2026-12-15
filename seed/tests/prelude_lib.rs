//! Prelude library tests: the `Bits` class and the `String` reference
//! semantics (the pure UTF-8 rules the runtime's SIMD paths accelerate).

mod common;

use common::source_frontend::{check_sources, run_source};

fn expect_ok(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_err(name: &str, src: &str, needle: &str) {
    match check_sources(src, "<test>") {
        Ok(_) => panic!("{name}: expected an error containing {needle:?}"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

#[test]
fn bits_class_machine_operations() {
    expect_ok(
        "bits-ops",
        common::cinch_corpus::source("prelude_lib", "bits_class_machine_operations"),
        0,
    );
}

#[test]
fn bits_class_is_generic() {
    // One definition, used at two instances through dictionary passing.
    expect_ok(
        "bits-generic",
        common::cinch_corpus::source("prelude_lib", "bits_class_is_generic"),
        0,
    );
}

#[test]
fn bits_shift_and_complement_laws() {
    expect_ok(
        "bits-laws",
        common::cinch_corpus::source("prelude_lib", "bits_shift_and_complement_laws"),
        0,
    );
}

#[test]
fn string_from_bytes_validates_utf8() {
    expect_ok(
        "string-valid",
        common::cinch_corpus::source("prelude_lib", "string_from_bytes_validates_utf8"),
        0,
    );
}

#[test]
fn string_rejects_malformed_utf8() {
    expect_ok(
        "string-invalid",
        common::cinch_corpus::source("prelude_lib", "string_rejects_malformed_utf8"),
        0,
    );
}

#[test]
fn string_char_at_sees_code_points() {
    expect_ok(
        "string-charat",
        common::cinch_corpus::source("prelude_lib", "string_char_at_sees_code_points"),
        0,
    );
}

#[test]
fn string_concat_slice_and_order() {
    expect_ok(
        "string-ops",
        common::cinch_corpus::source("prelude_lib", "string_concat_slice_and_order"),
        0,
    );
}

#[test]
fn string_nat_and_int_formatting() {
    expect_ok(
        "string-format",
        common::cinch_corpus::source("prelude_lib", "string_nat_and_int_formatting"),
        0,
    );
}

#[test]
fn string_equality_instance() {
    expect_ok(
        "string-eq",
        common::cinch_corpus::source("prelude_lib", "string_equality_instance"),
        0,
    );
}

#[test]
fn bitwise_operators_and_rust_precedence() {
    // Rust order: * / % bind tighter than + -, which bind tighter than
    // << >>, then &, ^, |, then comparisons. Arithmetic and bitwise
    // operators are checked in their own type families (machine
    // integers have no arithmetic operator instances by design, spec
    // section 8): `1 + 7 % 4` = `1 + (7 % 4)` = 4 at Nat; `^` is XOR, so
    // `1 | 2 ^ 3` = `1 | (2 xor 3)` = 1 (wrong precedence would give
    // `(1 | 2) xor 3` = 0), `5 << 1 & 3` = `(5 << 1) & 3` = 2, and
    // `6 & 3 == 2` = `(6 & 3) == 2` at U32.
    expect_ok(
        "ops-precedence",
        common::cinch_corpus::source("prelude_lib", "bitwise_operators_and_rust_precedence"),
        0,
    );
}

#[test]
fn bitwise_operators_on_machine_ints() {
    expect_ok(
        "ops-machine",
        common::cinch_corpus::source("prelude_lib", "bitwise_operators_on_machine_ints"),
        0,
    );
}

#[test]
fn modulo_and_division_on_math_types() {
    // Nat subtraction faults below zero, so the checks stay in Nat-safe
    // territory; a zero divisor is a compile error (the divisor is a
    // `NonZero`), tested in tests/safe_division.rs.
    expect_ok(
        "ops-moddiv",
        common::cinch_corpus::source("prelude_lib", "modulo_and_division_on_math_types"),
        0,
    );
}

#[test]
fn string_library_type_errors_rejected() {
    expect_err(
        "string-type-error",
        common::cinch_corpus::source("prelude_lib", "string_library_type_errors_rejected"),
        "expected",
    );
}
