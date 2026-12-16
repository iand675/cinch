//! Data.Matrix consumer semantics: the dense `F64` matrix family's
//! laws and named refusals, as the Ruby `Matrix` behaviours the parity
//! note pins (design/stdlib-parity-ruby.md).
//!
//! Every test compiles the real module source
//! (seed/prelude/data/matrix.cinch) beside a `Main` through the
//! CLI pipeline (`driver`, Mode::Run): the module plus the embedded
//! prelude family (`Data.List`, `Data.Machine`, ...) and the program's
//! `Main`. The programs exercise only consumer-visible semantics:
//!   identity:    `identity n * m == m` and `m * identity n == m`;
//!   transpose:   involution `transpose . transpose == id` and the
//!                anti-distributivity identity
//!                `(a * b).transpose == b.transpose * a.transpose`;
//!   determinant: a hand-computed 3x3, `det (identity n) == 1`, and a
//!                singular matrix's determinant 0 within tolerance;
//!   refusals:    ragged input, dimension mismatch (`add`/`sub`, `mul`),
//!                an out-of-range `at`, a non-square `determinant`, and
//!                a `mul-vector` width mismatch, each observed as its
//!                named error.
//!
//! Each check contributes bit 2^(k-1) and `main` sums the bits, so a
//! nonzero exit code is a bitmask naming the failed checks (the repo's
//! convention). Checks are top-level functions because a `case` in a
//! `let` binder's right-hand side must indent past the binder's column
//! under the layout rules.

mod common;

use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const MATRIX: &str = include_str!("../prelude/data/matrix.cinch");

/// Helpers shared by the programs: the `F64` readback (`ff`, from a
/// decimal string, since float literals have no AST node), the matrix
/// unwrapper for well-formed inputs, the `Result`/`MatrixError`
/// observers, and list/row builders.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_matrix", "helpers")
}

fn run_main(name: &str, body: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_matrix_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_matrix", "n"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_n_body", &(body).to_string())]);
    std::fs::write(dir.join("Matrix.cinch"), MATRIX).expect("write Matrix.cinch");
    std::fs::write(dir.join("Main.cinch"), main_src).expect("write Main.cinch");
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, body: &str) {
    let code = run_main(name, body);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}


#[test]
fn identity_laws() {
    expect_ok(
        "identity",
        common::cinch_corpus::source("lib_matrix", "identity_laws"),
    );
}

#[test]
fn transpose_involution_and_anti_distributivity() {
    expect_ok(
        "transpose",
        common::cinch_corpus::source("lib_matrix", "transpose_involution_and_anti_distributivity"),
    );
}

#[test]
fn determinant_hand_computed_identity_and_singular() {
    expect_ok(
        "determinant",
        common::cinch_corpus::source("lib_matrix", "determinant_hand_computed_identity_and_singular"),
    );
}

#[test]
fn ragged_input_is_rejected_at_construction() {
    expect_ok(
        "ragged",
        common::cinch_corpus::source("lib_matrix", "ragged_input_is_rejected_at_construction"),
    );
}

#[test]
fn dimension_mismatches_are_named_errors() {
    expect_ok(
        "dims",
        common::cinch_corpus::source("lib_matrix", "dimension_mismatches_are_named_errors"),
    );
}

#[test]
fn surface_operations_scale_within_and_tostring() {
    expect_ok(
        "surface",
        common::cinch_corpus::source("lib_matrix", "surface_operations_scale_within_and_tostring"),
    );
}
