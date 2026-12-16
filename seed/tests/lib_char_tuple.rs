//! `Data.Char` consumer semantics: the ASCII character classes and the
//! ASCII case fold, observed through real programs.
//!
//! Covers every name this slice adds (`is-ascii-alpha`,
//! `is-ascii-alpha-numeric`, `is-ascii-space`, `is-ascii-upper`,
//! `is-ascii-lower`, `to-upper-ascii`, `to-lower-ascii`) at the
//! boundaries a caller hits: the class edges, the digit and non-ASCII
//! scalars that must NOT match, and the `to-lower (to-upper c)` round
//! trip on a letter.
//!
//! Each test compiles and runs the real prelude sources plus a `Main`
//! module through the same driver the CLI uses (`run_source`). Checks
//! are top-level `check-*` functions returning `Bool`; `main` sums their
//! bits so a nonzero exit code names the failed check (check k
//! contributes bit 2^(k-1)). The non-ASCII scalars are built with
//! `char-from-code` (there is no ASCII-only way to spell them);
//! `233` is LATIN SMALL LETTER E WITH ACUTE, `160` is NO-BREAK SPACE.

mod common;

use common::source_frontend::run_source;

/// The `Main` module header: the shared imports and the two non-ASCII
/// scalar helpers. A `case` in a `let` binder's right-hand side must
/// indent past the binder's column under the layout rules, so the
/// helpers are top-level.
const HEADER: &str = "non-ascii-lower: Char\nnon-ascii-lower = case char-from-code 233 of\n  Some c -> c\n  None -> '?'\nnon-ascii-nbsp: Char\nnon-ascii-nbsp = case char-from-code 160 of\n  Some c -> c\n  None -> '?'\n";

fn main_module(body: &str) -> String {
    let mut src = String::from(HEADER);
    src.push_str(body);
    src.push('\n');
    src
}

/// Compile and run a `Main` body, asserting the exit code.
fn expect_ok(name: &str, body: &str, expected: i32) {
    match run_source(&main_module(body)) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

/// The class edges: `is-alpha` accepts an ASCII lowercase and uppercase
/// letter, refuses `0`, a space and a non-ASCII letter; the upper and
/// lower tests split the two case ranges and refuse the digit.
#[test]
fn ascii_alpha_upper_lower_boundaries() {
    expect_ok(
        "alpha-upper-lower",
        common::cinch_corpus::source("lib_char_tuple", "ascii_alpha_upper_lower_boundaries"),
        0,
    );
}

/// `is-ascii-alpha-numeric` is exactly the letters plus the ASCII
/// digits; a space, a punctuation scalar and a non-ASCII letter are
/// refused. `is-ascii-space` accepts the ASCII whitespace scalars and
/// refuses a letter, a digit and NO-BREAK SPACE (non-ASCII).
#[test]
fn alpha_numeric_and_space_boundaries() {
    expect_ok(
        "alnum-space",
        common::cinch_corpus::source("lib_char_tuple", "alpha_numeric_and_space_boundaries"),
        0,
    );
}

/// The case folds: a letter maps to the opposite case, a digit and a
/// non-ASCII scalar and a punctuation scalar are unchanged, and the
/// boundaries `z`/`Z` move correctly.
#[test]
fn case_folds_on_letter_digit_and_non_ascii() {
    expect_ok(
        "case-folds",
        common::cinch_corpus::source("lib_char_tuple", "case_folds_on_letter_digit_and_non_ascii"),
        0,
    );
}

/// The two composed folds on a letter: `to-lower (to-upper c)` normalizes
/// to lower case (the identity on an originally-lowercase letter, the
/// lowercase form of an originally-uppercase one), and `to-upper
/// (to-lower c)` normalizes to upper case. Each fold's result is always
/// its own case, so the composite is not the identity on the opposite
/// case.
#[test]
fn case_fold_round_trip_on_letter() {
    expect_ok(
        "round-trip",
        common::cinch_corpus::source("lib_char_tuple", "case_fold_round_trip_on_letter"),
        0,
    );
}
