//! LZW compression and decompression against independent reference encodings from
//! `tooling/lzw_vectors.go`: both bit orders, literal widths 2 to 8, three corpus shapes and
//! sizes through 20000 bytes (several dictionary resets). Small encodings are compared byte for
//! byte; large ones by SHA-256 digest and length. Malformed streams report precise errors.
mod common;

use serde_json::Value;

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("lzw", &[
        ("text/lzw.cinch", include_str!("../prelude/text/lzw.cinch")),
        ("text/sha256.cinch", include_str!("../prelude/text/sha256.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_lzw", "run_batch"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_p0", &(rows.join(",\n    ")).to_string())])),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// Every reference encoding is reproduced exactly and decodes back to its corpus.
#[test]
fn lzw_matches_reference_encodings_in_both_bit_orders_and_widths() {
    let rows: Value = serde_json::from_str(include_str!("fixtures/lzw-vectors.json")).unwrap();
    let checks = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            format!(
                "lzw-case {} {} {} {} {:?} {:?} {}",
                row["order"], row["width"], row["kind"], row["size"],
                row["encoded"].as_str().unwrap(), row["digest"].as_str().unwrap(), row["length"]
            )
        })
        .collect::<Vec<_>>();
    for batch in checks.chunks(45) {
        run_batch(batch);
    }
}

/// Invalid widths, oversized literals, undefined codes and truncated streams are rejected precisely.
#[test]
fn lzw_rejects_invalid_parameters_and_malformed_streams() {
    run_batch(&["errors ()".to_string()]);
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn lzw_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Lzw", include_str!("../prelude/text/lzw.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_lzw", "helpers")
}
