//! Stage 0 + Stage 3 integration tests for O(1) clz `digits10`, 4-digit SWAR
//! decimal formatting (`Data.BytesBuilder`, `Data.String`, `Text.Show`), and
//! zero-copy SWAR 8-digit decimal parsing (`Text.Strconv`).
mod common;

fn run_program(tag: &str, main_src: &str) {
    let dir = common::project(
        tag,
        &[
            ("data/float.cinch", include_str!("../prelude/data/float.cinch")),
            (
                "data/unicode/tables.cinch",
                include_str!("../prelude/data/unicode/tables.cinch"),
            ),
            (
                "data/unicode/kernel.cinch",
                include_str!("../prelude/data/unicode/kernel.cinch"),
            ),
            (
                "text/strconv.cinch",
                include_str!("../prelude/text/strconv.cinch"),
            ),
            ("Main.cinch", main_src),
        ],
    );
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 0, "{tag}: failed with exit code {code}");
}

#[test]
fn digits10_pow10_and_pow2_boundaries_and_4digit_swar_formatting() {
    let src = common::cinch_corpus::source("int_swar_format_parse", "digits10_pow10_and_pow2_boundaries_and_4digit_swar_formatting");
    run_program("int_swar_boundaries", src);
}

#[test]
fn show_bignum_and_padded_digits_contracts() {
    let src = common::cinch_corpus::source("int_swar_format_parse", "show_bignum_and_padded_digits_contracts");
    run_program("int_swar_show_bignum", src);
}

#[test]
fn swar_eight_digit_parse_edge_cases_and_prng_roundtrip() {
    let src = common::cinch_corpus::source("int_swar_format_parse", "swar_eight_digit_parse_edge_cases_and_prng_roundtrip");
    run_program("int_swar_parse_roundtrip", src);
}

#[test]
fn show_arbitrary_precision_decimal_in_fresh_sealed_strings() {
    // Includes both tagged and boxed values, both sides of the 64-bit
    // boundary, internal zero chunks, and the recursive conversion path.
    let wide = "12340000000000000007".repeat(200);
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("int_swar_format_parse", "show_arbitrary_precision_decimal_in_fresh_sealed_strings"), &[("wide", &(wide).to_string())]);
    run_program("wide_decimal_show", &src);
}
