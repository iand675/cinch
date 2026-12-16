//! DER encoding and decoding against independent reference vectors from `tooling/asn1_vectors.go`:
//! every valid value encodes to the reference bytes and those bytes decode back to the same
//! encoding; DER violations are rejected; times convert to Unix seconds.
mod common;

use serde_json::Value;

/// Compile and run checks; the exit status is the first failing check, 200 if none.
fn run(checks: &[String]) {
    let dir = common::project("asn1", &[
        ("text/asn1.cinch", include_str!("../prelude/text/asn1.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_asn1", "run"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_p0", &(checks.join(",\n    ")).to_string())])),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing check; 200 means every check passed");
    common::cleanup(&dir);
}

/// Valid encodings, invalid encodings and time conversions in one run.
#[test]
fn asn1_matches_reference_der() {
    let f: Value = serde_json::from_str(include_str!("fixtures/asn1-vectors.json")).unwrap();
    let mut checks = f["valid"].as_array().unwrap().iter()
        .map(|r| format!("valid-case {:?} ({})", r["der"].as_str().unwrap(), r["expr"].as_str().unwrap()))
        .collect::<Vec<_>>();
    checks.extend(f["invalid"].as_array().unwrap().iter().map(|d| format!("invalid-case {:?}", d.as_str().unwrap())));
    checks.extend(f["times"].as_array().unwrap().iter().map(|t| format!("time-case {:?} {}", t[0].as_str().unwrap(), t[1])));
    run(&checks);
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn asn1_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Asn1", include_str!("../prelude/text/asn1.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_asn1", "helpers")
}
