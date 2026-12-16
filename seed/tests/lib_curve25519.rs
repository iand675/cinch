//! X25519 key agreement and Ed25519 signatures against RFC 7748 and RFC 8032 vectors and
//! independent exchanges and signatures from `tooling/curve25519_vectors.py` (OpenSSL through
//! the Python cryptography package), plus constructed rejections.
mod common;

use serde_json::Value;

/// Compile and run checks; the exit status is the first failing check, 200 if none.
fn run(checks: &[String]) {
    let dir = common::project("curve25519", &[
        ("crypto/x25519.cinch", include_str!("../prelude/crypto/x25519.cinch")),
        ("crypto/ed25519.cinch", include_str!("../prelude/crypto/ed25519.cinch")),
        ("crypto/field25519.cinch", include_str!("../prelude/crypto/field25519.cinch")),
        ("text/sha512.cinch", include_str!("../prelude/text/sha512.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_curve25519", "run"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_p0", &(checks.join(",\n    ")).to_string())])),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing check; 200 means every check passed");
    common::cleanup(&dir);
}

/// Read the fixture.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/curve25519-vectors.json")).unwrap()
}

/// Exchanges, public keys, non-canonical peer coordinates, low-order rejection and the iterated RFC test.
#[test]
fn x25519_matches_rfc_and_independent_exchanges() {
    let f = fixture();
    let mut checks = f["exchanges"].as_array().unwrap().iter()
        .map(|r| format!("exchange {:?} {:?} {:?}", r["scalar"].as_str().unwrap(), r["point"].as_str().unwrap(), r["shared"].as_str().unwrap()))
        .collect::<Vec<_>>();
    checks.extend(f["keys"].as_array().unwrap().iter().map(|r| format!("key-case {:?} {:?}", r["secret"].as_str().unwrap(), r["public"].as_str().unwrap())));
    let u = &f["unreduced"];
    checks.push(format!("exchange {:?} {:?} {:?}", u["scalar"].as_str().unwrap(), u["point"].as_str().unwrap(), u["shared"].as_str().unwrap()));
    checks.extend(f["low_order"].as_array().unwrap().iter().map(|p| format!("low-order {:?}", p.as_str().unwrap())));
    checks.push("iterate 1 (input \"0900000000000000000000000000000000000000000000000000000000000000\") (input \"0900000000000000000000000000000000000000000000000000000000000000\") == \"422c8e7a6227d7bca1350b3e2bb7279f7897b87bb6854b783c60e80311ae3079\"".into());
    checks.push("iterate 1000 (input \"0900000000000000000000000000000000000000000000000000000000000000\") (input \"0900000000000000000000000000000000000000000000000000000000000000\") == \"684cf59ba83309552800ef566f2f4d3c1c3887c49360e3875f2eb94d99532c51\"".into());
    checks.push("x25519-errors ()".into());
    run(&checks);
}

/// Public keys and deterministic signatures match, signatures verify, and tampering or malformed input is rejected.
#[test]
fn ed25519_matches_rfc_and_independent_signatures_and_rejects_forgeries() {
    let f = fixture();
    let mut checks = f["signatures"].as_array().unwrap().iter()
        .map(|r| format!("sign-case {:?} {:?} {:?} {:?}", r["seed"].as_str().unwrap(), r["message"].as_str().unwrap(), r["public"].as_str().unwrap(), r["signature"].as_str().unwrap()))
        .collect::<Vec<_>>();
    checks.extend(f["rejects"].as_array().unwrap().iter().map(|r| format!("not (ed25519-verify (input {:?}) (input {:?}) (input {:?}))", r["public"].as_str().unwrap(), r["message"].as_str().unwrap(), r["signature"].as_str().unwrap())));
    checks.push("(case ed25519-private-key (bytes-new 31) of Err (InvalidEd25519SeedSize 31) -> True; other -> False)".into());
    run(&checks);
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn curve25519_declarations_have_canonical_documentation() {
    common::assert_documented("Crypto.Field25519", include_str!("../prelude/crypto/field25519.cinch"));
    common::assert_documented("Crypto.X25519", include_str!("../prelude/crypto/x25519.cinch"));
    common::assert_documented("Crypto.Ed25519", include_str!("../prelude/crypto/ed25519.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_curve25519", "helpers")
}
