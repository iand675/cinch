//! BigDecimal consumer semantics: the exact decimal over the bignum
//! `Int`, its canonical form, and its named rounding modes.
//!
//! Every test compiles a real project: the prelude module under test
//! (`Data/BigDecimal.cinch`, written beside `Main.cinch` because the
//! family is not embedded in the prelude) plus a `Main` module, driven
//! through the CLI pipeline exactly as lib_foldable.rs does. The checks
//! assert consumer-visible semantics only:
//!   exactness: `add`/`mul` over 0.1/0.2/0.3 land on the decimal digits
//!     (unscaled 3 for `0.1 + 0.2`, never the binary float's
//!     0.30000000000000004), the `0.1 + 0.2 == 0.3` law holds under the
//!     `Eq` instance, and a 30-digit product is exact.
//!   canonical form: `0.1 == 0.10` (equal fields), trailing zeros
//!     stripped through the units, zero spelled `unscaled 0` with
//!     exponent 0, and the sign laws (`neg`/`abs`, `x + -x` landing on
//!     canonical zero).
//!   rounding: every named mode at the units place and at a fractional
//!     precision, including the half-way cases in both directions (2.5
//!     and -2.5 under HALF_UP, HALF_DOWN, HALF_EVEN) and the carry out
//!     of the digit run (9.999 at 2 digits is 10).
//!   division: the precision and the mode are the caller's (1/3 at 10
//!     digits half-up is 0.3333333333), bignum quotients survive, and a
//!     zero divisor is `None` rather than an infinity (division is total
//!     by construction).
//!   order: `cmp` is the sign of `sub` over all pairs of the sample set,
//!     antisymmetric, and the `Eq`/`Ord` instances are that same
//!     relation.
//!   text: `from-string (to-string x)` has the same value for every
//!     sample literal, the rendering is the plain decimal (never
//!     exponent notation), and a malformed literal is `MalformedLiteral`
//!     carrying its text, never a silent zero.
//!   to-f64: the correctly rounded conversion of the exact decimal
//!     (`0.1 + 0.2` converts to the same double as 3/10, which the naive
//!     binary sum does not).
//!
//! Each check is a top-level `cN` binding contributing 2^(n-1) to
//! `main`'s sum, so a nonzero exit code is a bitmask naming the failed
//! checks, and every failure mode of one check shares its bit.

mod common;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const BIGDECIMAL: &str = include_str!("../prelude/data/big-decimal.cinch");

/// The `Main` module's shared prologue: the module under test, the
/// machine-scalar helpers `to-f64`'s checks need, the `Result`
/// unwrapper, and the comparison helpers the order checks run over the
/// sample set.
fn prefix_src() -> &'static str {
    common::cinch_corpus::source("lib_bigdecimal", "prefix")
}

fn program(body: &str) -> String {
    format!("{PREFIX}\n{body}\n", PREFIX = prefix_src())
}

fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_bdtest_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [("BigDecimal.cinch", BIGDECIMAL), ("Main.cinch", main_src)] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    let compiled = common::run_executable(&dir, "Main.cinch");
    match compiled {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

/// One check bitmask that must come out zero.
fn expect_ok(name: &str, body: &str) {
    let code = run_main(name, &program(body));
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

/// `0.1` and `0.2` are not binary floats, so the exactness of `add` and
/// `mul` is visible in the fields: the sum is unscaled 3 at exponent -1
/// (3 * 10^-1), not the double sum's 0.30000000000000004, and the
/// 30-digit product of a long decimal by 2 is exact.
#[test]
fn exact_add_and_mul_over_values_binary_floats_cannot_represent() {
    expect_ok(
        "exact-add-mul",
        common::cinch_corpus::source("lib_bigdecimal", "exact_add_and_mul_over_values_binary_floats_cannot_represent"),
    );
}

/// The canonical form is the equality law: `0.1` and `0.10` have the same
/// fields, trailing zeros strip through the units, zero is `unscaled 0`
/// with exponent 0 however it was built, and the sign laws (`neg`/`abs`,
/// `x + -x`) land on that canonical zero.
#[test]
fn normalisation_makes_equal_values_equal() {
    expect_ok(
        "normalisation",
        common::cinch_corpus::source("lib_bigdecimal", "normalisation_makes_equal_values_equal"),
    );
}

/// Every named mode with 0 fractional digits, over both signs: the
/// half-way cases break away from zero (HALF_UP), toward zero (HALF_DOWN)
/// and to the even magnitude (HALF_EVEN), the directed modes read as their
/// names say on each side of zero, an exact value is unchanged, and a
/// half-way case carries out of the digit run (9.5 half-up is 10).
#[test]
fn rounding_modes_at_the_units_place() {
    expect_ok(
        "round-units",
        common::cinch_corpus::source("lib_bigdecimal", "rounding_modes_at_the_units_place"),
    );
}

/// The same modes with fractional digits: `1.25` at one digit half-up is
/// `1.3` and half-even is `1.2`, ties break on the magnitude so the sign
/// does not enter, and rounding an already exact value invents no digits.
#[test]
fn rounding_modes_at_fractional_precision() {
    expect_ok(
        "round-precision",
        common::cinch_corpus::source("lib_bigdecimal", "rounding_modes_at_fractional_precision"),
    );
}

/// `div` names its precision and its mode: 1/3 at 10 digits half-up is the
/// brief's `0.3333333333`, 2/3 rounds up at the same precision, 1/7 at 30
/// digits is exact to the digit, a 20-digit quotient is a bignum quotient
/// (no float could hold it), the rounded result is normalised (`div 5
/// RoundDown 1 2` is `0.5`, not `0.50000`), and rounding carries into the
/// units.
#[test]
fn division_takes_an_explicit_precision_and_carries() {
    expect_ok(
        "division",
        common::cinch_corpus::source("lib_bigdecimal", "division_takes_an_explicit_precision_and_carries"),
    );
}

/// The order `sub` induces, over every ordered pair of a 9-value sample
/// set: `cmp`'s three-way result matches the sign of `sub`, `cmp` is
/// antisymmetric, equal values in different spellings compare EQ, the
/// sample set sorts ascending (so the order is numeric, not lexicographic
/// on the fields), and the `Eq`/`Ord` instances are the same relation as
/// the function.
#[test]
fn cmp_agrees_with_the_sign_of_subtraction() {
    expect_ok(
        "cmp-sign",
        common::cinch_corpus::source("lib_bigdecimal", "cmp_agrees_with_the_sign_of_subtraction"),
    );
}

/// `from-string (to-string x)` is `x` for every sample literal (including
/// a 22-digit one and a leading-point literal), and the rendering is the
/// plain decimal: no exponent notation for a positive exponent, a leading
/// `0.` when the fraction is wider than the digit run, and normalised
/// spellings (`.5` is `0.5`, `-0.10` is `-0.1`, `10.0` is `10`).
#[test]
fn text_round_trip_and_plain_decimal_rendering() {
    expect_ok(
        "text",
        common::cinch_corpus::source("lib_bigdecimal", "text_round_trip_and_plain_decimal_rendering"),
    );
}

/// The refusals: the empty string, a lone sign, a lone or trailing point,
/// an exponent part, trailing junk, embedded whitespace, repeated signs,
/// and Ruby's `NaN`/`Infinity` spellings all come back as `Err`, so no
/// malformed literal is silently zero. The reader is not vacuous (leading
/// zeros and signed zeros read as their values), and the error names the
/// offending text in its rendering.
#[test]
fn malformed_literals_are_named_errors_never_a_silent_zero() {
    expect_ok(
        "malformed",
        common::cinch_corpus::source("lib_bigdecimal", "malformed_literals_are_named_errors_never_a_silent_zero"),
    );
}

/// The one conversion out of the decimal world: exact decimals that are
/// binary-representable (`0.5`, `0.125`, -0.25) convert exactly, `0.1 +
/// 0.2` converts to the same double as 3/10, and the naive binary sum does
/// not (that difference is why the family exists).
#[test]
fn to_f64_is_the_correctly_rounded_conversion() {
    expect_ok(
        "to-f64",
        common::cinch_corpus::source("lib_bigdecimal", "to_f64_is_the_correctly_rounded_conversion"),
    );
}

/// The named refusal behind the missing `Infinity`: a zero divisor has no
/// quotient, so `div` answers `None` (division is total by construction).
#[test]
fn division_by_zero_is_none() {
    expect_ok(
        "division-by-zero",
        common::cinch_corpus::source("lib_bigdecimal", "division_by_zero_is_none"),
    );
}
