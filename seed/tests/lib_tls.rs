//! TLS 1.3 (`Crypto.Tls` and `Effect.Tls`) verification suite:
//! 1. Canonical documentation check (`common::assert_documented`) on both modules.
//! 2. RFC 8446 / RFC 8448 key schedule, Finished MAC, KeyUpdate, TLS-Exporter, and AEAD record
//!    seal/open vectors generated independently by Go 1.24 (`tooling/tls_vectors.go`).
//! 3. Pure in-memory Cinch Client <-> Cinch Server handshake matrix across all 3 RFC 8446 cipher
//!    suites, X25519 + P-256 + HelloRetryRequest, all 3 certificate signature families
//!    (Ed25519, ECDSA-P256 3-cert chain, RSA-PSS-SHA256), ALPN, SNI, KeyUpdate, large
//!    multi-record payloads, 1-byte fragmented delivery, close_notify, and security rejections.
//! 4. Real live loopback TCP interop (`Effect.Net` + `Effect.Tls` + `Effect.Random` + `Effect.Clock`)
//!    against Go 1.24 `crypto/tls` in BOTH directions (Cinch Client <-> Go Server AND
//!    Go Client <-> Cinch Server).
mod common;

use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// All non-embedded source-distributed prelude modules transitively required by `Crypto.Tls` and `Effect.Tls`.
const DEPS: &[(&str, &str)] = &[
    ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
    ("data/bytes/utf8.cinch", include_str!("../prelude/data/bytes/utf8.cinch")),
    ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
    ("data/unicode/tables.cinch", include_str!("../prelude/data/unicode/tables.cinch")),
    ("data/unicode/kernel.cinch", include_str!("../prelude/data/unicode/kernel.cinch")),
    ("data/ip-addr.cinch", include_str!("../prelude/data/ip-addr.cinch")),
    ("data/net-ip.cinch", include_str!("../prelude/data/net-ip.cinch")),
    ("effect/stream.cinch", include_str!("../prelude/effect/stream.cinch")),
    ("effect/net.cinch", include_str!("../prelude/effect/net.cinch")),
    ("effect/random.cinch", include_str!("../prelude/effect/random.cinch")),
    ("text/asn1.cinch", include_str!("../prelude/text/asn1.cinch")),
    ("text/base64/encoding.cinch", include_str!("../prelude/text/base64/encoding.cinch")),
    ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
    ("text/digest.cinch", include_str!("../prelude/text/digest.cinch")),
    ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
    ("text/md5.cinch", include_str!("../prelude/text/md5.cinch")),
    ("text/pem.cinch", include_str!("../prelude/text/pem.cinch")),
    ("text/sha1.cinch", include_str!("../prelude/text/sha1.cinch")),
    ("text/sha256.cinch", include_str!("../prelude/text/sha256.cinch")),
    ("text/sha512.cinch", include_str!("../prelude/text/sha512.cinch")),
    ("text/sha3.cinch", include_str!("../prelude/text/sha3.cinch")),
    ("crypto/constant-time.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
    ("crypto/hmac.cinch", include_str!("../prelude/crypto/hmac.cinch")),
    ("crypto/kdf.cinch", include_str!("../prelude/crypto/kdf.cinch")),
    ("crypto/cipher.cinch", include_str!("../prelude/crypto/cipher.cinch")),
    ("crypto/aes.cinch", include_str!("../prelude/crypto/aes.cinch")),
    ("crypto/chacha20-poly1305.cinch", include_str!("../prelude/crypto/chacha20-poly1305.cinch")),
    ("crypto/p256.cinch", include_str!("../prelude/crypto/p256.cinch")),
    ("crypto/p384.cinch", include_str!("../prelude/crypto/p384.cinch")),
    ("crypto/ecdsa.cinch", include_str!("../prelude/crypto/ecdsa.cinch")),
    ("crypto/field25519.cinch", include_str!("../prelude/crypto/field25519.cinch")),
    ("crypto/ed25519.cinch", include_str!("../prelude/crypto/ed25519.cinch")),
    ("crypto/x25519.cinch", include_str!("../prelude/crypto/x25519.cinch")),
    ("crypto/ml-kem.cinch", include_str!("../prelude/crypto/ml-kem.cinch")),
    ("crypto/ml-dsa.cinch", include_str!("../prelude/crypto/ml-dsa.cinch")),
    ("crypto/rsa.cinch", include_str!("../prelude/crypto/rsa.cinch")),
    ("crypto/pkix.cinch", include_str!("../prelude/crypto/pkix.cinch")),
    ("crypto/x509.cinch", include_str!("../prelude/crypto/x509.cinch")),
    ("crypto/tls.cinch", include_str!("../prelude/crypto/tls.cinch")),
    ("effect/tls.cinch", include_str!("../prelude/effect/tls.cinch")),
];

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/tls-vectors.json")).unwrap()
}

fn lit(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn suite_ctor(name: &str) -> &'static str {
    match name {
        "TLS_AES_128_GCM_SHA256" => "TlsAes128GcmSha256",
        "TLS_AES_256_GCM_SHA384" => "TlsAes256GcmSha384",
        "TLS_CHACHA20_POLY1305_SHA256" => "TlsChacha20Poly1305Sha256",
        other => panic!("unknown suite: {other}"),
    }
}

fn run_cinch(tag: &str, main_src: &str) -> i32 {
    let mut files: Vec<(&str, &str)> = DEPS.to_vec();
    files.push(("Main.cinch", main_src));
    let dir = common::project(tag, &files);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    code
}

/// 1. Every declaration in `Crypto.Tls` and `Effect.Tls` carries canonical documentation.
#[test]
fn tls_modules_have_canonical_documentation() {
    common::assert_documented("Crypto.Tls", include_str!("../prelude/crypto/tls.cinch"));
    common::assert_documented("Effect.Tls", include_str!("../prelude/effect/tls.cinch"));
}

/// 2. Verify RFC 8446 / RFC 8448 §3 key schedule (SHA-256 & SHA-384), Finished MAC,
/// KeyUpdate, TLS-Exporter, and AEAD record seal/open + tamper rejection against Go 1.24 vectors.
#[test]
fn tls_rfc8446_key_schedule_and_records_match_vectors() {
    let f = fixture();
    let mut rows: Vec<String> = Vec::new();

    for ks in f["key_schedules"].as_array().unwrap() {
        let suite = suite_ctor(ks["suite"].as_str().unwrap());
        rows.push(format!(
            "check-key-schedule {suite} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
            lit(ks["shared_secret_hex"].as_str().unwrap()),
            lit(ks["ch_sh_hash_hex"].as_str().unwrap()),
            lit(ks["ch_sf_hash_hex"].as_str().unwrap()),
            lit(ks["ch_cf_hash_hex"].as_str().unwrap()),
            lit(ks["early_secret_hex"].as_str().unwrap()),
            lit(ks["derived_early_hex"].as_str().unwrap()),
            lit(ks["handshake_secret_hex"].as_str().unwrap()),
            lit(ks["client_hs_traffic_hex"].as_str().unwrap()),
            lit(ks["server_hs_traffic_hex"].as_str().unwrap()),
            lit(ks["client_hs_key_hex"].as_str().unwrap()),
            lit(ks["client_hs_iv_hex"].as_str().unwrap()),
            lit(ks["server_hs_key_hex"].as_str().unwrap()),
            lit(ks["server_hs_iv_hex"].as_str().unwrap()),
            lit(ks["server_verify_data_hex"].as_str().unwrap()),
            lit(ks["derived_hs_hex"].as_str().unwrap()),
            lit(ks["master_secret_hex"].as_str().unwrap()),
            lit(ks["client_ap_traffic_hex"].as_str().unwrap()),
            lit(ks["server_ap_traffic_hex"].as_str().unwrap()),
            lit(ks["client_ap_key_hex"].as_str().unwrap()),
            lit(ks["client_ap_iv_hex"].as_str().unwrap()),
            lit(ks["client_ap_traffic_next_hex"].as_str().unwrap()),
            lit(ks["exporter_master_hex"].as_str().unwrap()),
            lit(ks["exported_material_hex"].as_str().unwrap()),
            lit(ks["resumption_master_hex"].as_str().unwrap()),
        ));
    }

    for rv in f["records"].as_array().unwrap() {
        let suite = suite_ctor(rv["suite"].as_str().unwrap());
        let seq = rv["seq"].as_u64().unwrap();
        let ctype = rv["content_type"].as_u64().unwrap();
        let pad = rv["pad_zeros"].as_u64().unwrap();
        rows.push(format!(
            "check-record {suite} {} {} {seq} {} {ctype} {} {pad} {}",
            lit(rv["key_hex"].as_str().unwrap()),
            lit(rv["iv_hex"].as_str().unwrap()),
            lit(rv["nonce_hex"].as_str().unwrap()),
            lit(rv["plaintext_hex"].as_str().unwrap()),
            lit(rv["wire_hex"].as_str().unwrap()),
        ));
    }

    rows.push("check-chacha-record-roundtrip".to_string());
    rows.push("check-identifiers-and-alerts".to_string());

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_tls", "tls_rfc8446_key_schedule_and_records_match_vectors"), &[("_p0", &(rows.join(",\n    ")).to_string())]);

    let code = run_cinch("tls_vectors", &main_src);
    assert_eq!(
        code, 200,
        "tls_vectors: exit status {code} is first failing row (200 = all {} rows passed)",
        rows.len()
    );
}

/// 3. Pure in-memory Cinch Client <-> Cinch Server handshake matrix across all 3 cipher suites,
/// X25519 + P-256 + HelloRetryRequest, all 3 cert signature families (Ed25519, ECDSA-P256 3-cert
/// chain, RSA-PSS-SHA256), ALPN, SNI, KeyUpdate, large multi-record transfer, 1-byte fragmented
/// delivery, close_notify, and security rejections.
#[test]
fn tls_in_memory_handshake_matrix_and_security_rejections() {
    let f = fixture();
    let certs = f["certs"].as_array().unwrap();
    let ed = &certs[0];
    let ec = &certs[1];
    let rsa = &certs[2];

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_tls", "tls_in_memory_handshake_matrix_and_security_rejections"), &[("ed_root", &(lit(ed["root_pem"].as_str().unwrap())).to_string()), ("ed_chain", &(lit(ed["chain_pem"].as_str().unwrap())).to_string()), ("ed_key", &(lit(ed["key_pem"].as_str().unwrap())).to_string()), ("ec_root", &(lit(ec["root_pem"].as_str().unwrap())).to_string()), ("ec_chain", &(lit(ec["chain_pem"].as_str().unwrap())).to_string()), ("ec_key", &(lit(ec["key_pem"].as_str().unwrap())).to_string()), ("rsa_root", &(lit(rsa["root_pem"].as_str().unwrap())).to_string()), ("rsa_chain", &(lit(rsa["chain_pem"].as_str().unwrap())).to_string()), ("rsa_key", &(lit(rsa["key_pem"].as_str().unwrap())).to_string())]);

    let code = run_cinch("tls_matrix", &main_src);
    assert_eq!(
        code, 200,
        "tls_matrix: exit status {code} is first failing scenario (200 = all 9 passed)"
    );
}

/// Build `tooling/tls_vectors.go` once into a temporary executable for fast live loopback interop.
fn build_go_tls_helper() -> (PathBuf, PathBuf) {
    let tmp_dir = std::env::temp_dir().join(format!("cinch-tls-go-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp_dir);
    let bin = tmp_dir.join("tls_vectors");
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let status = Command::new("go")
        .arg("build")
        .arg("-o")
        .arg(&bin)
        .arg("tooling/tls_vectors.go")
        .current_dir(&repo_root)
        .env("GOCACHE", "/tmp/go-cache")
        .env("GOTELEMETRY", "off")
        .status()
        .expect("go build tooling/tls_vectors.go");
    assert!(status.success(), "go build tooling/tls_vectors.go failed");
    (tmp_dir, bin)
}

/// Spawn Go live TLS peer (`--mode=server` or `--mode=client`), wait for `PORT=<n>`, return `(child, port)`.
fn spawn_go_peer(bin: &PathBuf, args: &[&str]) -> (std::process::Child, u16, BufReader<std::process::ChildStdout>) {
    let mut child = Command::new(bin)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn go tls peer");
    let stdout = child.stdout.take().expect("child stdout");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    reader.read_line(&mut line).expect("read PORT line from go peer");
    let port: u16 = line
        .trim()
        .strip_prefix("PORT=")
        .unwrap_or_else(|| panic!("expected PORT=<n>, got {line:?}"))
        .parse()
        .expect("parse port");
    (child, port, reader)
}

/// 4. Real live loopback TCP interop (`Effect.Net` + `Effect.Tls` + `Effect.Random` + `Effect.Clock`)
/// against Go 1.24 `crypto/tls` in BOTH directions:
///   A. Cinch `Effect.Tls` Client (`tls-dial`) <-> Go 1.24 `crypto/tls` Server (Ed25519+AES128+X25519,
///      ECDSA-P256-chain+AES256+P256, RSA-PSS+ChaCha20+X25519)
///   B. Go 1.24 `crypto/tls` Client <-> Cinch `Effect.Tls` Server (`tls-server` / `tls-accept`)
///      (Ed25519+default Go MLKEM/X25519, ECDSA-P256-chain+P256+AES256, RSA-PSS+ChaCha20)
#[test]
fn tls_live_loopback_interop_with_go_124() {
    let (tmp_dir, go_bin) = build_go_tls_helper();

    // --- Direction A: Cinch Effect.Tls Client -> Go 1.24 crypto/tls Server (3 live peers) ---
    let ca1 = tmp_dir.join("srv1_ca.pem");
    let ca2 = tmp_dir.join("srv2_ca.pem");
    let ca3 = tmp_dir.join("srv3_ca.pem");
    let ca4 = tmp_dir.join("srv4_ca.pem");
    let ca5 = tmp_dir.join("srv5_ca.pem");

    let (mut srv1, p1, _) = spawn_go_peer(
        &go_bin,
        &["-mode=server", "-cert-type=ed25519", "-alpn=h2,http/1.1", "-ca-out", ca1.to_str().unwrap()],
    );
    let (mut srv2, p2, _) = spawn_go_peer(
        &go_bin,
        &["-mode=server", "-cert-type=ecdsa", "-alpn=http/1.1", "-ca-out", ca2.to_str().unwrap()],
    );
    let (mut srv3, p3, _) = spawn_go_peer(
        &go_bin,
        &["-mode=server", "-cert-type=rsa", "-ca-out", ca3.to_str().unwrap()],
    );
    let (mut srv4, p4, _) = spawn_go_peer(
        &go_bin,
        &["-mode=server", "-cert-type=p384", "-curve=x25519mlkem768", "-alpn=h2", "-ca-out", ca4.to_str().unwrap()],
    );
    let (mut srv5, p5, _) = spawn_go_peer(
        &go_bin,
        &["-mode=server", "-cert-type=p384", "-curve=p384", "-alpn=http/1.1", "-ca-out", ca5.to_str().unwrap()],
    );

    let ca1_pem = std::fs::read_to_string(&ca1).unwrap();
    let ca2_pem = std::fs::read_to_string(&ca2).unwrap();
    let ca3_pem = std::fs::read_to_string(&ca3).unwrap();
    let ca4_pem = std::fs::read_to_string(&ca4).unwrap();
    let ca5_pem = std::fs::read_to_string(&ca5).unwrap();

    // --- Direction B: Go 1.24 crypto/tls Client -> Cinch Effect.Tls Server (4 live peers) ---
    let c1_chain = tmp_dir.join("cli1_chain.pem");
    let c1_key = tmp_dir.join("cli1_key.pem");
    let c2_chain = tmp_dir.join("cli2_chain.pem");
    let c2_key = tmp_dir.join("cli2_key.pem");
    let c3_chain = tmp_dir.join("cli3_chain.pem");
    let c3_key = tmp_dir.join("cli3_key.pem");
    let c4_chain = tmp_dir.join("cli4_chain.pem");
    let c4_key = tmp_dir.join("cli4_key.pem");

    let (mut cli1, cp1, mut r1) = spawn_go_peer(
        &go_bin,
        &[
            "-mode=client", "-cert-type=ed25519", "-sni=server.test", "-alpn=h2,http/1.1",
            "-chain-out", c1_chain.to_str().unwrap(), "-key-out", c1_key.to_str().unwrap(),
        ],
    );
    let (mut cli2, cp2, mut r2) = spawn_go_peer(
        &go_bin,
        &[
            "-mode=client", "-cert-type=ecdsa", "-sni=ecdsa.live.test", "-alpn=http/1.1", "-curve=p256",
            "-chain-out", c2_chain.to_str().unwrap(), "-key-out", c2_key.to_str().unwrap(),
        ],
    );
    let (mut cli3, cp3, mut r3) = spawn_go_peer(
        &go_bin,
        &[
            "-mode=client", "-cert-type=rsa", "-sni=rsa.live.test", "-curve=x25519",
            "-chain-out", c3_chain.to_str().unwrap(), "-key-out", c3_key.to_str().unwrap(),
        ],
    );
    let (mut cli4, cp4, mut r4) = spawn_go_peer(
        &go_bin,
        &[
            "-mode=client", "-cert-type=p384", "-sni=pqc.live.test", "-alpn=h2", "-curve=x25519mlkem768",
            "-chain-out", c4_chain.to_str().unwrap(), "-key-out", c4_key.to_str().unwrap(),
        ],
    );

    let c1_chain_pem = std::fs::read_to_string(&c1_chain).unwrap();
    let c1_key_pem = std::fs::read_to_string(&c1_key).unwrap();
    let c2_chain_pem = std::fs::read_to_string(&c2_chain).unwrap();
    let c2_key_pem = std::fs::read_to_string(&c2_key).unwrap();
    let c3_chain_pem = std::fs::read_to_string(&c3_chain).unwrap();
    let c3_key_pem = std::fs::read_to_string(&c3_key).unwrap();
    let c4_chain_pem = std::fs::read_to_string(&c4_chain).unwrap();
    let c4_key_pem = std::fs::read_to_string(&c4_key).unwrap();

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_tls", "tls_live_loopback_interop_with_go_124"), &[("p1", &(p1).to_string()), ("ca1_pem", &(lit(&ca1_pem)).to_string()), ("p2", &(p2).to_string()), ("ca2_pem", &(lit(&ca2_pem)).to_string()), ("p3", &(p3).to_string()), ("ca3_pem", &(lit(&ca3_pem)).to_string()), ("cp1", &(cp1).to_string()), ("c1_chain_pem", &(lit(&c1_chain_pem)).to_string()), ("c1_key_pem", &(lit(&c1_key_pem)).to_string()), ("cp2", &(cp2).to_string()), ("c2_chain_pem", &(lit(&c2_chain_pem)).to_string()), ("c2_key_pem", &(lit(&c2_key_pem)).to_string()), ("cp3", &(cp3).to_string()), ("c3_chain_pem", &(lit(&c3_chain_pem)).to_string()), ("c3_key_pem", &(lit(&c3_key_pem)).to_string()), ("p4", &(p4).to_string()), ("ca4_pem", &(lit(&ca4_pem)).to_string()), ("p5", &(p5).to_string()), ("ca5_pem", &(lit(&ca5_pem)).to_string()), ("cp4", &(cp4).to_string()), ("c4_chain_pem", &(lit(&c4_chain_pem)).to_string()), ("c4_key_pem", &(lit(&c4_key_pem)).to_string())]);

    let code = run_cinch("tls_live_go_interop", &main_src);

    let s1 = srv1.wait().expect("wait go srv1");
    let s2 = srv2.wait().expect("wait go srv2");
    let s3 = srv3.wait().expect("wait go srv3");
    let s4 = srv4.wait().expect("wait go srv4");
    let s5 = srv5.wait().expect("wait go srv5");

    let mut out1 = String::new();
    let _ = r1.read_line(&mut out1);
    let mut out2 = String::new();
    let _ = r2.read_line(&mut out2);
    let mut out3 = String::new();
    let _ = r3.read_line(&mut out3);
    let mut out4 = String::new();
    let _ = r4.read_line(&mut out4);

    let g1 = cli1.wait().expect("wait go cli1");
    let g2 = cli2.wait().expect("wait go cli2");
    let g3 = cli3.wait().expect("wait go cli3");
    let g4 = cli4.wait().expect("wait go cli4");

    let _ = std::fs::remove_dir_all(&tmp_dir);

    assert_eq!(code, 200, "Cinch live interop exit status {code} (200 = all 9 passed)");
    assert!(s1.success(), "Go server 1 (Ed25519/AES128/X25519) failed");
    assert!(s2.success(), "Go server 2 (ECDSA-P256-chain/AES256/P256) failed");
    assert!(s3.success(), "Go server 3 (RSA-PSS/ChaCha20/X25519) failed");
    assert!(s4.success(), "Go server 4 (P384-chain/AES256/X25519MLKEM768) failed");
    assert!(s5.success(), "Go server 5 (P384-chain/AES256/P384) failed");
    assert!(g1.success(), "Go client 1 (Ed25519/default MLKEM+X25519) failed: {out1:?}");
    assert!(g2.success(), "Go client 2 (ECDSA-P256-chain/P256/AES256) failed: {out2:?}");
    assert!(g3.success(), "Go client 3 (RSA-PSS/ChaCha20/X25519) failed: {out3:?}");
    assert!(g4.success(), "Go client 4 (P384-chain/X25519MLKEM768/AES256) failed: {out4:?}");
    assert!(out1.contains("alpn=h2|suite=TLS_AES_128_GCM_SHA256"), "unexpected cli1 output: {out1:?}");
    assert!(out2.contains("alpn=http/1.1|suite=TLS_AES_256_GCM_SHA384"), "unexpected cli2 output: {out2:?}");
    assert!(out3.contains("suite=TLS_CHACHA20_POLY1305_SHA256"), "unexpected cli3 output: {out3:?}");
    assert!(out4.contains("alpn=h2|suite=TLS_AES_256_GCM_SHA384"), "unexpected cli4 output: {out4:?}");
}

/// 5. Pure in-memory TLS 1.3 post-quantum & NSA Advisory matrix:
///    - X25519MLKEM768 (0x11EC), SecP384r1MLKEM1024 (0x11ED), pure ML-KEM-768 (0x0201),
///      pure ML-KEM-1024 (0x0202), P-384 (0x0018), and HRR fallback to SecP384r1MLKEM1024.
///    - ML-DSA-44/65/87 and P-384 X.509 certificate chains in TLS 1.3.
///    - `tls-config-strict`, `tls-config-pqc`, and `tls-config-disable-ecc256` / `FeatureEcc256` enforcement.
#[test]
fn tls_pqc_mldsa_p384_and_nsa_advisory_policies() {
    let f = fixture();
    let certs = f["certs"].as_array().unwrap();
    let ed = certs.iter().find(|c| c["name"] == "ed25519").unwrap();

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_tls", "tls_pqc_mldsa_p384_and_nsa_advisory_policies"), &[("ed_root", &(lit(ed["root_pem"].as_str().unwrap())).to_string()), ("ed_chain", &(lit(ed["chain_pem"].as_str().unwrap())).to_string()), ("ed_key", &(lit(ed["key_pem"].as_str().unwrap())).to_string())]);

    let code = run_cinch("tls_pqc_nsa_policy", &main_src);
    assert_eq!(
        code, 200,
        "tls_pqc_nsa_policy: exit status {code} is first failing check (200 = all 10 passed)"
    );
}

