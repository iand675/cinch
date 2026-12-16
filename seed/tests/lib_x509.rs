//! PKIX (`Crypto.Pkix`) and X.509 (`Crypto.X509`) tests verified against
//! independent Go 1.24 `crypto/x509/pkix` and `crypto/x509` reference vectors
//! (`tooling/x509_vectors.go` -> `seed/tests/fixtures/x509-vectors.json`).
mod common;

use serde_json::Value;
use std::collections::HashMap;

/// All non-embedded, non-toolkit prelude modules transitively required by Crypto.Pkix and Crypto.X509.
const DEPS: &[(&str, &str)] = &[
    ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
    ("data/bytes/utf8.cinch", include_str!("../prelude/data/bytes/utf8.cinch")),
    ("data/unicode/tables.cinch", include_str!("../prelude/data/unicode/tables.cinch")),
    ("data/unicode/kernel.cinch", include_str!("../prelude/data/unicode/kernel.cinch")),
    ("data/ip-addr.cinch", include_str!("../prelude/data/ip-addr.cinch")),
    ("data/net-ip.cinch", include_str!("../prelude/data/net-ip.cinch")),
    ("effect/stream.cinch", include_str!("../prelude/effect/stream.cinch")),
    ("text/asn1.cinch", include_str!("../prelude/text/asn1.cinch")),
    ("text/base64/encoding.cinch", include_str!("../prelude/text/base64/encoding.cinch")),
    ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
    ("text/digest.cinch", include_str!("../prelude/text/digest.cinch")),
    ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
    ("text/md5.cinch", include_str!("../prelude/text/md5.cinch")),
    ("text/pem.cinch", include_str!("../prelude/text/pem.cinch")),
    ("text/sha1.cinch", include_str!("../prelude/text/sha1.cinch")),
    ("text/sha256.cinch", include_str!("../prelude/text/sha256.cinch")),
    ("text/sha3.cinch", include_str!("../prelude/text/sha3.cinch")),
    ("text/sha512.cinch", include_str!("../prelude/text/sha512.cinch")),
    ("crypto/constant-time.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
    ("crypto/hmac.cinch", include_str!("../prelude/crypto/hmac.cinch")),
    ("crypto/p256.cinch", include_str!("../prelude/crypto/p256.cinch")),
    ("crypto/p384.cinch", include_str!("../prelude/crypto/p384.cinch")),
    ("crypto/ecdsa.cinch", include_str!("../prelude/crypto/ecdsa.cinch")),
    ("crypto/field25519.cinch", include_str!("../prelude/crypto/field25519.cinch")),
    ("crypto/ed25519.cinch", include_str!("../prelude/crypto/ed25519.cinch")),
    ("crypto/x25519.cinch", include_str!("../prelude/crypto/x25519.cinch")),
    ("crypto/ml-dsa.cinch", include_str!("../prelude/crypto/ml-dsa.cinch")),
    ("crypto/rsa.cinch", include_str!("../prelude/crypto/rsa.cinch")),
    ("crypto/pkix.cinch", include_str!("../prelude/crypto/pkix.cinch")),
    ("crypto/x509.cinch", include_str!("../prelude/crypto/x509.cinch")),
];

/// Compile and run one batch of test rows; exit code 200 means all rows passed,
/// otherwise the 0-based index of the first failing row.
fn run_batch(tag: &str, extra_defs: &str, rows: &[String]) {
    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_x509", "run_batch"), &[("_n_HELPERS", &(helpers_src()).to_string()), ("_n_extra_defs", &(extra_defs).to_string()), ("_p0", &(rows.join(",\n    ")).to_string())]);
    let mut files: Vec<(&str, &str)> = DEPS.to_vec();
    files.push(("Main.cinch", &main_src));
    let dir = common::project(tag, &files);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(
        code, 200,
        "batch {tag}: exit status {code} is the 0-based index of the first failing row (200 = all {} rows passed)",
        rows.len()
    );
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/x509-vectors.json")).unwrap()
}

fn q(s: &str) -> String {
    format!("{:?}", s)
}

fn s(v: &Value, k: &str) -> String {
    q(v[k].as_str().unwrap())
}

fn str_list(v: &Value, k: &str) -> String {
    let items: Vec<String> = v[k]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| q(x.as_str().unwrap()))
        .collect();
    format!("[{}]", items.join(", "))
}

fn cinch_bool(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

fn sig_alg_ctor(name: &str) -> &'static str {
    match name {
        "sha1_rsa" => "SigSha1WithRsa",
        "sha256_rsa" => "SigSha256WithRsa",
        "sha384_rsa" => "SigSha384WithRsa",
        "sha512_rsa" => "SigSha512WithRsa",
        "sha256_rsapss" => "SigSha256WithRsaPss",
        "sha384_rsapss" => "SigSha384WithRsaPss",
        "sha512_rsapss" => "SigSha512WithRsaPss",
        "ecdsa_sha256" => "SigEcdsaWithSha256",
        "ecdsa_sha384" => "SigEcdsaWithSha384",
        "ecdsa_sha512" => "SigEcdsaWithSha512",
        "ed25519" => "SigPureEd25519",
        other => panic!("unexpected sig_alg: {other}"),
    }
}

fn eku_ctor(name: &str) -> &'static str {
    match name {
        "any" => "ExtKeyUsageAny",
        "server_auth" => "ExtKeyUsageServerAuth",
        "client_auth" => "ExtKeyUsageClientAuth",
        "code_signing" => "ExtKeyUsageCodeSigning",
        "email_protection" => "ExtKeyUsageEmailProtection",
        "ipsec_end_system" => "ExtKeyUsageIpsecEndSystem",
        "ipsec_tunnel" => "ExtKeyUsageIpsecTunnel",
        "ipsec_user" => "ExtKeyUsageIpsecUser",
        "time_stamping" => "ExtKeyUsageTimeStamping",
        "ocsp_signing" => "ExtKeyUsageOcspSigning",
        other => panic!("unexpected eku: {other}"),
    }
}

fn eku_list(v: &Value, k: &str) -> String {
    let items: Vec<&str> = v[k]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| eku_ctor(x.as_str().unwrap()))
        .collect();
    format!("[{}]", items.join(", "))
}

fn cert_der_map(f: &Value) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for c in f["certs"].as_array().unwrap() {
        m.insert(
            c["name"].as_str().unwrap().to_string(),
            c["der"].as_str().unwrap().to_string(),
        );
    }
    m
}

/// Every public and private declaration in Crypto.Pkix has canonical documentation.
#[test]
fn pkix_declarations_have_canonical_documentation() {
    common::assert_documented("Crypto.Pkix", include_str!("../prelude/crypto/pkix.cinch"));
}

/// Every public and private declaration in Crypto.X509 has canonical documentation.
#[test]
fn x509_declarations_have_canonical_documentation() {
    common::assert_documented("Crypto.X509", include_str!("../prelude/crypto/x509.cinch"));
}

/// All 5 PKIX Name vectors, OID parsing/formatting, UTCTime/GeneralizedTime codecs,
/// AlgorithmIdentifier/Extension roundtrips, and all 3 CRL vectors + signature checks.
#[test]
fn pkix_names_oids_times_and_crls_match_go() {
    let f = fixture();
    let certs = cert_der_map(&f);
    let mut rows = Vec::new();

    for n in f["pkix_names"].as_array().unwrap() {
        rows.push(format!(
            "check-pkix-name {} {} {} {} {} {} {} {} {} {} {}",
            s(n, "der"),
            s(n, "string"),
            s(n, "common_name"),
            s(n, "serial_number"),
            str_list(n, "country"),
            str_list(n, "organization"),
            str_list(n, "organizational_unit"),
            str_list(n, "locality"),
            str_list(n, "province"),
            str_list(n, "street_address"),
            str_list(n, "postal_code"),
        ));
    }

    rows.push("check-pkix-oids-times-and-helpers".to_string());

    for crl in f["crls"].as_array().unwrap() {
        let issuer_der = &certs[crl["issuer_cert"].as_str().unwrap()];
        let rev_entries: Vec<String> = crl["revoked"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                format!(
                    "({}, {}, {})",
                    r["serial"].as_str().unwrap(),
                    r["revocation_time"].as_i64().unwrap(),
                    r["ext_count"].as_u64().unwrap()
                )
            })
            .collect();
        rows.push(format!(
            "check-crl {} {} {} {} {} [{}] {}",
            s(crl, "der"),
            q(issuer_der),
            s(crl, "issuer"),
            crl["this_update"].as_i64().unwrap(),
            crl["next_update"].as_i64().unwrap(),
            rev_entries.join(", "),
            cinch_bool(crl["valid_sig"].as_bool().unwrap()),
        ));
    }

    run_batch("x509_pkix", "", &rows);
}

/// All 4 key codecs (RSA-2048, P-256, Ed25519, X25519) across PKIX, PKCS#8, SEC 1,
/// and PKCS#1 exact DER roundtrips plus all 4 malformed key DER rejections.
#[test]
fn x509_key_codecs_match_go() {
    let f = fixture();
    let mut rows = Vec::new();

    for k in f["keys"].as_array().unwrap() {
        rows.push(format!(
            "check-key-codec {} {} {} {} {} {} {} {}",
            s(k, "kind"),
            s(k, "pkix_public_der"),
            s(k, "pkcs8_private_der"),
            q(k.get("sec1_private_der").and_then(|v| v.as_str()).unwrap_or("")),
            q(k.get("pkcs1_public_der").and_then(|v| v.as_str()).unwrap_or("")),
            q(k.get("pkcs1_private_der").and_then(|v| v.as_str()).unwrap_or("")),
            q(k.get("raw_public").and_then(|v| v.as_str()).unwrap_or("")),
            q(k.get("raw_private").and_then(|v| v.as_str()).unwrap_or("")),
        ));
    }

    for bad in f["bad_key_ders"].as_array().unwrap() {
        rows.push(format!("check-bad-key-der {}", q(bad.as_str().unwrap())));
    }

    run_batch("x509_keys", "", &rows);
}

/// All 25 X.509 v3 certificate vectors (full field/extension/TBS/signature/key verification),
/// multi-DER `parse-certificates`, PEM bundle parsing & `CertPool`, and RSA/PSS/ECDSA/Ed25519
/// `check-signature-from` positive and negative checks.
#[test]
fn x509_certificates_parsing_pem_and_signatures_match_go() {
    let f = fixture();
    let certs = cert_der_map(&f);
    let mut defs = String::new();
    let mut rows = Vec::new();

    for (idx, c) in f["certs"].as_array().unwrap().iter().enumerate() {
        let mpl_expr = {
            let mpl = c["max_path_len"].as_i64().unwrap();
            let mpl0 = c["max_path_len_zero"].as_bool().unwrap();
            if mpl > 0 || (mpl == 0 && mpl0) {
                format!("(Some {})", mpl)
            } else {
                "None".to_string()
            }
        };
        let fn_name = format!("cert-row{idx}");
        defs.push_str(&format!(
            "  -- | Verify parsed fields of cert vector {}.\n  {fn_name} :: Bool\n  {fn_name} =\n    check-cert-core {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}\n      && check-cert-ext {} {} {} {} {} {} {} {} {} {} {}\n\n",
            c["name"].as_str().unwrap(),
            s(c, "der"),
            c["version"].as_u64().unwrap(),
            c["serial"].as_str().unwrap(),
            sig_alg_ctor(c["sig_alg"].as_str().unwrap()),
            s(c, "issuer"),
            s(c, "subject"),
            c["not_before"].as_i64().unwrap(),
            c["not_after"].as_i64().unwrap(),
            cinch_bool(c["is_ca"].as_bool().unwrap()),
            cinch_bool(c["basic_constraints_valid"].as_bool().unwrap()),
            mpl_expr,
            c["key_usage"].as_u64().unwrap(),
            eku_list(c, "ext_key_usages"),
            s(c, "raw_tbs"),
            s(c, "signature"),
            s(c, "public_key_kind"),
            s(c, "der"),
            str_list(c, "dns_names"),
            str_list(c, "email_addresses"),
            str_list(c, "ip_addresses"),
            str_list(c, "uris"),
            s(c, "subject_key_id"),
            s(c, "authority_key_id"),
            str_list(c, "permitted_dns"),
            str_list(c, "excluded_dns"),
            str_list(c, "permitted_ip_ranges"),
            str_list(c, "excluded_ip_ranges"),
        ));
        rows.push(fn_name);
    }

    // Multi-DER parse-certificates + PEM bundle parse-certificates-pem & cert-pool-append-pem.
    rows.push(format!(
        "check-multi-and-pem {} {} {} {} {}",
        q(&certs["leaf_p256"]),
        q(&certs["inter_p256"]),
        q(&certs["root_rsa"]),
        q(f["pem_bundle"].as_str().unwrap()),
        f["pem_cert_count"].as_u64().unwrap(),
    ));

    // Direct cryptographic signature verification across every signature algorithm in the fixture.
    let valid_sig_pairs = [
        ("root_rsa", "root_rsa"),
        ("inter_p256", "root_rsa"),
        ("leaf_p256", "inter_p256"),
        ("root_ed25519", "root_ed25519"),
        ("leaf_ed25519", "root_ed25519"),
        ("leaf_rsapss_sha256", "root_rsa"),
        ("leaf_rsa_sha384", "root_rsa"),
        ("leaf_rsa_sha512", "root_rsa"),
        ("leaf_rsapss_sha384", "root_rsa"),
        ("leaf_ecdsa_sha384", "inter_p256"),
        ("leaf_ecdsa_sha512", "inter_p256"),
    ];
    for (child, parent) in valid_sig_pairs {
        rows.push(format!(
            "check-sig-from-ok {} {}",
            q(&certs[child]),
            q(&certs[parent])
        ));
    }

    // Negative signature checks: tampered signature & non-CA issuer.
    rows.push(format!(
        "check-sig-from-err {} {} \"signature\"",
        q(&certs["leaf_tampered_sig"]),
        q(&certs["inter_p256"])
    ));
    rows.push(format!(
        "check-sig-from-err {} {} \"not_ca\"",
        q(&certs["leaf_by_non_ca"]),
        q(&certs["inter_non_ca"])
    ));

    run_batch("x509_certs", &defs, &rows);
}

/// All 18 RFC 6125 DNS and IP hostname verification cases cross-checked against Go.
#[test]
fn x509_hostname_verification_matches_go() {
    let f = fixture();
    let certs = cert_der_map(&f);
    let mut rows = Vec::new();

    for hc in f["hostname_cases"].as_array().unwrap() {
        let cert_der = &certs[hc["cert"].as_str().unwrap()];
        rows.push(format!(
            "check-hostname {} {} {}",
            q(cert_der),
            s(hc, "host"),
            cinch_bool(hc["valid"].as_bool().unwrap()),
        ));
    }

    run_batch("x509_hostnames", "", &rows);
}

/// All 19 CertPool chain verification cases (3-cert RSA/P-256, Ed25519, RSA-PSS, expiry,
/// tampered signature, missing intermediate, untrusted root, non-CA, MaxPathLen, DNS/IP
/// NameConstraints, EKU, and unhandled critical extension).
#[test]
fn x509_chain_verification_matches_go() {
    let f = fixture();
    let certs = cert_der_map(&f);
    let mut rows = Vec::new();

    for vc in f["verify_cases"].as_array().unwrap() {
        let leaf_der = &certs[vc["leaf"].as_str().unwrap()];
        let inter_ders: Vec<String> = vc["intermediates"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| q(&certs[n.as_str().unwrap()]))
            .collect();
        let root_ders: Vec<String> = vc["roots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| q(&certs[n.as_str().unwrap()]))
            .collect();
        rows.push(format!(
            "check-verify {} [{}] [{}] {} {} {} {} {} {}",
            q(leaf_der),
            inter_ders.join(", "),
            root_ders.join(", "),
            s(vc, "dns_name"),
            vc["current_time"].as_i64().unwrap(),
            eku_list(vc, "key_usages"),
            cinch_bool(vc["expect_ok"].as_bool().unwrap()),
            s(vc, "expect_reason"),
            vc["chain_len"].as_u64().unwrap(),
        ));
    }

    run_batch("x509_verify", "", &rows);
}

/// All 4 PKCS#10 CSR vectors plus end-to-end `create-certificate`, `create-certificate-request`,
/// `create-revocation-list`, error message coverage, and malformed DER rejections.
#[test]
fn x509_csrs_creation_and_error_rejections() {
    let f = fixture();
    let mut rows = Vec::new();

    for csr in f["csrs"].as_array().unwrap() {
        rows.push(format!(
            "check-csr {} {} {} {} {} {} {} {}",
            s(csr, "der"),
            s(csr, "subject"),
            sig_alg_ctor(csr["sig_alg"].as_str().unwrap()),
            str_list(csr, "dns_names"),
            str_list(csr, "email_addresses"),
            str_list(csr, "ip_addresses"),
            str_list(csr, "uris"),
            cinch_bool(csr["valid_sig"].as_bool().unwrap()),
        ));
    }

    // Grab the RSA-2048, P-256, and Ed25519 PKCS#8 private keys from the fixture for creation roundtrips.
    let key_pkcs8 = |name: &str| -> String {
        f["keys"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["name"].as_str().unwrap() == name)
            .unwrap()["pkcs8_private_der"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let rsa_k = key_pkcs8("rsa2048");
    let p256_k = key_pkcs8("p256");
    let ed_k = key_pkcs8("ed25519");

    rows.push(format!(
        "check-create-cert-chain {} {} {}",
        q(&ed_k),
        q(&p256_k),
        q(&rsa_k)
    ));
    rows.push(format!("check-create-rsa-certs {}", q(&rsa_k)));
    rows.push(format!(
        "check-create-csrs {} {} {}",
        q(&rsa_k),
        q(&p256_k),
        q(&ed_k)
    ));
    rows.push(format!("check-create-crls {} {}", q(&rsa_k), q(&ed_k)));
    rows.push("check-x509-errors-and-bad-ders".to_string());

    run_batch("x509_create", "", &rows);
}

/// ML-DSA-44/65/87 (RFC 9881) & P-384 SPKI/PKCS#8/SEC1 codecs, X.509 certificate chains,
/// CSRs, CRLs, and NSA Advisory chain cryptographic policy enforcement across leaf,
/// intermediates, and trust anchors (including cross-signed root selection).
#[test]
fn x509_mldsa_p384_and_nsa_advisory_policy() {
    let f = fixture();
    let key_pkcs8 = |name: &str| -> String {
        f["keys"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["name"].as_str().unwrap() == name)
            .unwrap()["pkcs8_private_der"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let rsa_k = key_pkcs8("rsa2048");
    let p256_k = key_pkcs8("p256");
    let ed_k = key_pkcs8("ed25519");

    let rows = vec![
        "check-mldsa-codecs".to_string(),
        "check-p384-codecs".to_string(),
        "check-mldsa-chain-csr-crl".to_string(),
        format!(
            "check-nsa-policy-enforcement {} {} {}",
            q(&rsa_k),
            q(&p256_k),
            q(&ed_k)
        ),
    ];

    run_batch("x509_pqc_policy", "", &rows);
}

fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_x509", "helpers")
}
