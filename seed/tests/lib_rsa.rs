//! RSA signatures, encryption, PKCS#1 DER key serialization, validation and key generation
//! verified against independent Go 1.24 `crypto/rsa` and `crypto/x509` reference vectors
//! (`tooling/rsa_vectors.go` -> `seed/tests/fixtures/rsa-vectors.json`).
mod common;

use serde_json::Value;

/// Compile and run one batch of fixture rows; exit code 200 means all rows passed, otherwise the failing row index.
fn run_batch(rows: &[String]) {
    let dir = common::project("rsa", &[
        ("crypto/rsa.cinch", include_str!("../prelude/crypto/rsa.cinch")),
        ("crypto/constant-time.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/asn1.cinch", include_str!("../prelude/text/asn1.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("text/md5.cinch", include_str!("../prelude/text/md5.cinch")),
        ("text/sha1.cinch", include_str!("../prelude/text/sha1.cinch")),
        ("text/sha256.cinch", include_str!("../prelude/text/sha256.cinch")),
        ("text/sha512.cinch", include_str!("../prelude/text/sha512.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &common::cinch_corpus::fill(&common::cinch_corpus::source("lib_rsa", "run_batch"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_p0", &(rows.join(",\n    ")).to_string())])),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/rsa-vectors.json")).unwrap()
}

fn s(v: &Value, k: &str) -> String {
    format!("{:?}", v[k].as_str().unwrap())
}

fn hash_ctor(name: &str) -> &'static str {
    match name {
        "none" => "RsaNoHash",
        "md5" => "RsaMd5",
        "sha1" => "RsaSha1",
        "sha224" => "RsaSha224",
        "sha256" => "RsaSha256",
        "sha384" => "RsaSha384",
        "sha512" => "RsaSha512",
        "sha512_224" => "RsaSha512t224",
        "sha512_256" => "RsaSha512t256",
        other => panic!("unexpected hash name: {other}"),
    }
}

fn key_der<'a>(f: &'a Value, name: &str) -> (&'a str, &'a str) {
    let k = f["keys"].as_array().unwrap().iter().find(|k| k["name"].as_str().unwrap() == name).unwrap();
    (k["pkcs1_public_der"].as_str().unwrap(), k["pkcs1_private_der"].as_str().unwrap())
}

/// 1024-bit and 2048-bit key construction, validation, PKCS#1 DER roundtrips and malformed DER rejection.
#[test]
fn rsa_keys_and_pkcs1_der_roundtrip() {
    let f = fixture();
    let mut rows = Vec::new();
    for k in f["keys"].as_array().unwrap() {
        rows.push(format!(
            "check-key {} {} {} {} {} {} {} {} {} {} {} {}",
            k["bits"].as_u64().unwrap(),
            k["size"].as_u64().unwrap(),
            s(k, "n"),
            k["e"].as_u64().unwrap(),
            s(k, "d"),
            s(k, "p"),
            s(k, "q"),
            s(k, "dp"),
            s(k, "dq"),
            s(k, "qinv"),
            s(k, "pkcs1_public_der"),
            s(k, "pkcs1_private_der"),
        ));
    }
    for bad in f["bad_public_ders"].as_array().unwrap() {
        rows.push(format!("bad-pub-der {:?}", bad.as_str().unwrap()));
    }
    for bad in f["bad_private_ders"].as_array().unwrap() {
        rows.push(format!("bad-priv-der {:?}", bad.as_str().unwrap()));
    }
    rows.push("check-error-messages".to_string());
    run_batch(&rows);
}

/// All 18 PKCS#1 v1.5 signature vectors across 1024-bit and 2048-bit keys and all supported hashes.
#[test]
fn rsa_pkcs1v15_signatures_match_go() {
    let f = fixture();
    let mut rows = Vec::new();
    for v in f["pkcs1v15_signs"].as_array().unwrap() {
        let (_, priv_der) = key_der(&f, v["key"].as_str().unwrap());
        rows.push(format!(
            "check-pkcs1v15-sig {:?} {} {} {}",
            priv_der,
            hash_ctor(v["hash"].as_str().unwrap()),
            s(v, "digest"),
            s(v, "sig"),
        ));
    }
    let (_, priv1024) = key_der(&f, "rsa1024");
    rows.push(format!("check-pkcs1v15-edges {:?}", priv1024));
    run_batch(&rows);
}

/// All 15 RSASSA-PSS vectors across 1024-bit and 2048-bit keys, SHA-1/224/256/384/512, and all salt policies.
#[test]
fn rsa_pss_signatures_match_go() {
    let f = fixture();
    let mut rows = Vec::new();
    for v in f["pss_signs"].as_array().unwrap() {
        let (_, priv_der) = key_der(&f, v["key"].as_str().unwrap());
        let policy = match v["salt_policy"].as_str().unwrap() {
            "auto" => "PssSaltAuto".to_string(),
            "equals_hash" => "PssSaltEqualsHash".to_string(),
            "exact" => format!("(PssSaltExact {})", v["salt_len"].as_u64().unwrap()),
            other => panic!("unknown policy: {other}"),
        };
        rows.push(format!(
            "check-pss-sig {:?} {} {} {} {} {}",
            priv_der,
            hash_ctor(v["hash"].as_str().unwrap()),
            s(v, "digest"),
            policy,
            s(v, "salt"),
            s(v, "sig"),
        ));
    }
    let (_, priv1024) = key_der(&f, "rsa1024");
    rows.push(format!("check-pss-edges {:?}", priv1024));
    run_batch(&rows);
}

/// All 10 OAEP vectors and 6 PKCS#1 v1.5 encryption vectors across 1024-bit and 2048-bit keys.
#[test]
fn rsa_oaep_and_pkcs1v15_encryption_match_go() {
    let f = fixture();
    let mut rows = Vec::new();
    for v in f["oaep_encs"].as_array().unwrap() {
        let (_, priv_der) = key_der(&f, v["key"].as_str().unwrap());
        rows.push(format!(
            "check-oaep {:?} {} {} {} {} {}",
            priv_der,
            hash_ctor(v["hash"].as_str().unwrap()),
            s(v, "label"),
            s(v, "message"),
            s(v, "seed"),
            s(v, "ciphertext"),
        ));
    }
    for v in f["pkcs1v15_encs"].as_array().unwrap() {
        let (_, priv_der) = key_der(&f, v["key"].as_str().unwrap());
        rows.push(format!(
            "check-pkcs1v15-enc {:?} {} {} {}",
            priv_der,
            s(v, "message"),
            s(v, "pad"),
            s(v, "ciphertext"),
        ));
    }
    let (_, priv1024) = key_der(&f, "rsa1024");
    let (_, priv2048) = key_der(&f, "rsa2048");
    rows.push(format!("check-enc-edges {:?} {:?}", priv1024, priv2048));
    run_batch(&rows);
}

/// All 11 tampered/invalid signatures and 12 tampered/invalid ciphertexts are rejected.
#[test]
fn rsa_tampered_signatures_and_ciphertexts_rejected() {
    let f = fixture();
    let mut rows = Vec::new();
    for v in f["bad_sigs"].as_array().unwrap() {
        let (pub_der, _) = key_der(&f, v["key"].as_str().unwrap());
        let fn_name = match v["kind"].as_str().unwrap() {
            "pkcs1v15" => "bad-pkcs1v15-sig",
            "pss" => "bad-pss-sig",
            other => panic!("unknown sig kind: {other}"),
        };
        rows.push(format!(
            "{} {:?} {} {} {}",
            fn_name,
            pub_der,
            hash_ctor(v["hash"].as_str().unwrap()),
            s(v, "digest"),
            s(v, "sig"),
        ));
    }
    for v in f["bad_encs"].as_array().unwrap() {
        let (_, priv_der) = key_der(&f, v["key"].as_str().unwrap());
        match v["kind"].as_str().unwrap() {
            "oaep" => rows.push(format!(
                "bad-oaep-ct {:?} {} {} {}",
                priv_der,
                hash_ctor(v["hash"].as_str().unwrap()),
                s(v, "label"),
                s(v, "ciphertext"),
            )),
            "pkcs1v15" => rows.push(format!(
                "bad-pkcs1v15-ct {:?} {}",
                priv_der,
                s(v, "ciphertext"),
            )),
            other => panic!("unknown enc kind: {other}"),
        }
    }
    run_batch(&rows);
}

/// Deterministic seeded RSA key generation produces valid 1024-bit keys that pass all operations.
#[test]
fn rsa_seeded_key_generation() {
    run_batch(&["check-keygen".to_string()]);
}

/// Every public and private declaration in Crypto.Rsa has canonical documentation.
#[test]
fn rsa_declarations_have_canonical_documentation() {
    common::assert_documented("Crypto.Rsa", include_str!("../prelude/crypto/rsa.cinch"));
}

fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_rsa", "helpers")
}
