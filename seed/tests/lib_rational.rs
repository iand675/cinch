//! `Data.Rational` consumer semantics: the exact rational over the
//! bignum `Int`.
//!
//! Every program is the real `seed/prelude/data/rational.cinch`
//! source written beside a `Main.cinch` in a fresh temp project, then
//! compiled and run through the same driver the CLI uses. A check
//! returns 0 or its bit and `main` sums them, so a nonzero exit code is
//! a bitmask naming the failed check (check k contributes bit 2^(k-1)).
//! The checks are top-level functions, because a `case` in a `let`
//! binder's right-hand side must indent past the binder's column under
//! the layout rules.
//!
//! Coverage: the normalisation invariant and its idempotence, `Eq`
//! agreement with reduction, the sign-on-the-numerator rule, the
//! `add`/`mul` associativity and commutativity laws, the multiplicative
//! inverse for non-zero values, the cross-multiplication order and its
//! `Ord` operators, the `to-f64` boundary, and the two named refusals
//! (`ZeroDenominator`, `DivideByZero`) observed as their own
//! constructors.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const RATIONAL: &str = include_str!("../prelude/data/rational.cinch");

fn run_project(name: &str, module_src: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_rational_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("Rational.cinch"), module_src).expect("write Rational");
    std::fs::write(dir.join("Main.cinch"), main_src).expect("write Main");
    match common::drive_with_profile(
        Mode::Run,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    ) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn run_main(name: &str, main_src: &str) -> i32 {
    run_project(name, RATIONAL, main_src)
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_main(name, main_src);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

// The sample set shared by the programs: positive, negative, whole,
// zero, and non-reduced spellings, so every law is exercised across
// sign and reduction. `sample` cannot fail on these pairs (every
// denominator is non-zero); `check1` proves the fallback is unused.
fn samples_src() -> &'static str {
    common::cinch_corpus::source("lib_rational", "samples")
}

// ----------------------------------------------------- construction

#[test]
fn reduction_and_remainders_across_integer_boundaries() {
    expect_ok("word-boundaries", include_str!("fixtures/rational_gcd.cinch"));
}

#[test]
fn construction_reduction_and_sign() {
    expect_ok(
        "construct",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_rational", "construction_reduction_and_sign"), &[("_n_SAMPLES", &(samples_src()).to_string())]),
    );
}

// -------------------------------------------------------- arithmetic

fn pairs_src() -> &'static str {
    common::cinch_corpus::source("lib_rational", "pairs")
}

#[test]
fn arithmetic_laws() {
    expect_ok(
        "arith",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_rational", "arithmetic_laws"), &[("_n_SAMPLES", &(samples_src()).to_string()), ("_n_PAIRS", &(pairs_src()).to_string())]),
    );
}

// ------------------------------------------- order, float, refusals

#[test]
fn order_float_and_named_refusals() {
    expect_ok("order", &order_main());
}

#[test]
fn refusal_bit_names_the_construction_failure() {
    // Non-vacuity: with the construction guard disabled, `rational 1 0`
    // builds a value instead of refusing, so the order program's check 7
    // (bit 64) fires and the exit code names itself. Every other check
    // is unaffected (the sample denominators are non-zero), so the code
    // is exactly that bit.
    let mutated = RATIONAL.replace(
        "if eq-i64 (int-cmp d 0) 0 then Err ZeroDenominator",
        "if False then Err ZeroDenominator",
    );
    assert_ne!(mutated, RATIONAL, "the mutation must apply to the module source");
    let code = run_project("refuse-bit", &mutated, &order_main());
    assert_eq!(
        code, 64,
        "the disabled construction guard must trip bit 64 only (got {code})"
    );
}

fn order_main() -> String {
    common::cinch_corpus::fill(&common::cinch_corpus::source("lib_rational", "order_main"), &[("_n_SAMPLES", &(samples_src()).to_string()), ("_n_PAIRS", &(pairs_src()).to_string())])
}
