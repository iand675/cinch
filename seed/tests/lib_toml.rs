//! TOML family tests: `text/toml` (full TOML 1.0/1.1 `TomlValue` decoder and
//! encoder ported from `wireform-toml`, plus the `Json` bridge).
//!
//! Each check is a top-level `check-*` function returning 0 or its bit;
//! `main` sums them, so a nonzero exit code is a bitmask naming the
//! failed checks (check k contributes bit 2^(k-1)).

mod common;

use std::path::PathBuf;

const TOML_SRC: &str = include_str!("../prelude/text/toml.cinch");

/// The Draft 0.3 `main.cinch` header: imports, structural `Json` and
/// `TomlValue` equality (NaN equals NaN for round-trip checks), builders,
/// and expectation helpers.
fn header_src() -> &'static str {
    common::cinch_corpus::source("lib_toml", "header")
}

fn run_main(name: &str, body: &str) -> i32 {
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_tomltest_{}_{}",
        std::process::id(),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("text")).expect("temp project dir");
    let src = format!("{HEADER}\n{body}", HEADER = header_src());
    std::fs::write(dir.join("text").join("toml.cinch"), TOML_SRC).expect("write text/toml");
    std::fs::write(dir.join("main.cinch"), src).expect("write main");
    common::run_executable(&dir, "main.cinch")
        .unwrap_or_else(|e| panic!("{name}: compilation failed: {e}"))
}

fn expect_ok(name: &str, body: &str) {
    let code = run_main(name, body);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

#[test]
fn parse_scalar_forms() {
    expect_ok(
        "scalars",
        common::cinch_corpus::source("lib_toml", "parse_scalar_forms"),
    );
}

#[test]
fn parse_container_forms() {
    expect_ok(
        "containers",
        common::cinch_corpus::source("lib_toml", "parse_container_forms"),
    );
}

#[test]
fn parse_string_escape_forms_and_toml_1_1() {
    expect_ok(
        "escapes",
        common::cinch_corpus::source("lib_toml", "parse_string_escape_forms_and_toml_1_1"),
    );
}

#[test]
fn decode_datetime_forms_and_roundtrip() {
    expect_ok(
        "datetime",
        common::cinch_corpus::source("lib_toml", "decode_datetime_forms_and_roundtrip"),
    );
}

#[test]
fn round_trip_and_emission_order() {
    expect_ok(
        "roundtrip",
        common::cinch_corpus::source("lib_toml", "round_trip_and_emission_order"),
    );
}

#[test]
fn named_error_variants_and_conflicts() {
    expect_ok(
        "errors",
        common::cinch_corpus::source("lib_toml", "named_error_variants_and_conflicts"),
    );
}
