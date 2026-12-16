//! HPKE (RFC 9180) against an independent implementation (`tooling/hpke_vectors.py`, pyhpke): for
//! DHKEM(X25519) and DHKEM(P-256) with each KDF, AEAD and mode, derived key pairs, encapsulated keys, three
//! sequential seals and two exports match; recipient contexts open the seals, refuse tampered ones and
//! export the same secrets; export-only suites refuse to seal; mismatched and malformed inputs are refused.
mod common;

use serde_json::Value;

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("hpke", &[
        ("crypto/hpke.cinch", include_str!("../prelude/crypto/hpke.cinch")),
        ("crypto/chacha20-poly1305.cinch", include_str!("../prelude/crypto/chacha20-poly1305.cinch")),
        ("crypto/aes.cinch", include_str!("../prelude/crypto/aes.cinch")),
        ("crypto/cipher.cinch", include_str!("../prelude/crypto/cipher.cinch")),
        ("crypto/constant-time.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
        ("crypto/field25519.cinch", include_str!("../prelude/crypto/field25519.cinch")),
        ("crypto/hmac.cinch", include_str!("../prelude/crypto/hmac.cinch")),
        ("crypto/kdf.cinch", include_str!("../prelude/crypto/kdf.cinch")),
        ("crypto/ml-kem.cinch", include_str!("../prelude/crypto/ml-kem.cinch")),
        ("crypto/p256.cinch", include_str!("../prelude/crypto/p256.cinch")),
        ("crypto/p384.cinch", include_str!("../prelude/crypto/p384.cinch")),
        ("crypto/x25519.cinch", include_str!("../prelude/crypto/x25519.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("text/digest.cinch", include_str!("../prelude/text/digest.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("text/sha3.cinch", include_str!("../prelude/text/sha3.cinch")),
        ("text/sha512.cinch", include_str!("../prelude/text/sha512.cinch")),
        ("Main.cinch", &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_hpke", "run_batch"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_p0", &(rows.join(",\n    ")).to_string())])),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// A string field as a Cinch literal.
fn s(v: &Value, k: &str) -> String {
    format!("{:?}", v[k].as_str().unwrap())
}

/// Every suite and mode matches the reference end to end.
#[test]
fn hpke_suites_and_modes_match_reference() {
    let rows: Value = serde_json::from_str(include_str!("fixtures/hpke-vectors.json")).unwrap();
    let mut calls = rows.as_array().unwrap().iter().map(|r| {
        let messages = r["messages"].as_array().unwrap().iter().map(|m| format!("({}, {}, {})", s(m, "aad"), s(m, "plaintext"), s(m, "sealed"))).collect::<Vec<_>>().join(", ");
        let exports = r["exports"].as_array().unwrap().iter().map(|m| format!("({}, {}, {})", s(m, "context"), m["length"], s(m, "value"))).collect::<Vec<_>>().join(", ");
        format!("hpke-row (Names {} {} {} {}) (Inputs {} {} {} {} {} {}) (Keys {} {} {} {} {} {}) [{}] [{}]",
            s(r, "kem"), s(r, "kdf"), s(r, "aead"), s(r, "mode"), s(r, "info"), s(r, "psk"), s(r, "psk_id"), s(r, "ikm_r"), s(r, "ikm_s"), s(r, "ikm_e"),
            s(r, "sk_r"), s(r, "pk_r"), s(r, "sk_s"), s(r, "pk_s"), s(r, "sk_e"), s(r, "enc"), messages, exports)
    }).collect::<Vec<_>>();
    calls.push("refusals".into());
    calls.push("pqc-and-p384-checks".into());
    for batch in calls.chunks(30) {
        run_batch(batch);
    }
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn hpke_declarations_have_canonical_documentation() {
    common::assert_documented("Crypto.Hpke", include_str!("../prelude/crypto/hpke.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_hpke", "helpers")
}
