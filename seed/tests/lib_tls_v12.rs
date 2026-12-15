//! Safe-subset TLS 1.2, futureproof version/algorithm/feature policy, RFC 8446 §4.1.3
//! MITM downgrade refutation, and hardware `Net.Tls.Fast` TLS 1.2 record parity test suite.
//!
//! Routed through `common::drive_with_profile_opts` with `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1`
//! (`leaked=0`) so every test runs identically on both the Rust seed and the Stage 3 compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode};
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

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

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-lib-tls-v12-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("tls12-{tag}"));
    let opts = DriverOptions::default();
    let build_res = common::drive_with_profile_opts(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(exe.clone()),
        &TargetProfile::native(),
        &opts,
    );
    if let Err(e) = build_res {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("{tag}: build failed:\n{e}");
    }

    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "128M")
        .output()
        .expect("run built binary");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(
        out.status.code(),
        Some(expected_code),
        "{tag}: expected exit {expected_code}, got {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak check (`leaked=0`), got stderr:\n{stderr}"
    );
}

fn cert_preamble() -> String {
    let f = fixture();
    let certs = f["certs"].as_array().unwrap();
    let ed = &certs[0];
    let ec = &certs[1];
    let rsa = &certs[2];
    common::cinch_corpus::fill(&common::cinch_corpus::source("lib_tls_v12", "cert_preamble"), &[("ed_root", &(lit(ed["root_pem"].as_str().unwrap())).to_string()), ("ed_chain", &(lit(ed["chain_pem"].as_str().unwrap())).to_string()), ("ed_key", &(lit(ed["key_pem"].as_str().unwrap())).to_string()), ("ec_root", &(lit(ec["root_pem"].as_str().unwrap())).to_string()), ("ec_chain", &(lit(ec["chain_pem"].as_str().unwrap())).to_string()), ("ec_key", &(lit(ec["key_pem"].as_str().unwrap())).to_string()), ("rsa_root", &(lit(rsa["root_pem"].as_str().unwrap())).to_string()), ("rsa_chain", &(lit(rsa["chain_pem"].as_str().unwrap())).to_string()), ("rsa_key", &(lit(rsa["key_pem"].as_str().unwrap())).to_string())])
}

/// 1. Role defaults (`tls-config-client-default`, `tls-config-server-default`, `Net.Http.Server`),
///    TLS 1.3 preference, safe-subset TLS 1.2 fallback matrix across all 3 AEAD cipher families,
///    both curves (X25519, P-256), ECDSA/RSA/Ed25519 certs, multi-record data, and DOWNGRD\x01 canary emission.
#[test]
fn tls12_role_defaults_and_handshake_matrix() {
    let preamble = cert_preamble();
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_tls_v12", "tls12_role_defaults_and_handshake_matrix"), &[("preamble", &(preamble).to_string())]);
    build_and_run_leak_checked("matrix", &src, 200);
}

/// 2. RFC 8446 §4.1.3 MITM downgrade attack refutation (`DOWNGRD\x01` & `DOWNGRD\x00`),
///    futureproof subtractive kill-switches, fail-closed startup validation, missing EMS/reneg_info,
///    min-RSA-bits enforcement, and mid-session TLS 1.2 HelloRequest renegotiation rejection.
#[test]
fn tls12_downgrade_refutation_kill_switches_and_fail_closed_policies() {
    let preamble = cert_preamble();
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_tls_v12", "tls12_downgrade_refutation_kill_switches_and_fail_closed_policies"), &[("preamble", &(preamble).to_string())]);
    build_and_run_leak_checked("security-policy", &src, 200);
}

/// 3. Hardware `Net.Tls.Fast` TLS 1.2 Record Parity:
///    byte-for-byte differential parity between `Crypto.Tls.tls12-record-{seal,open}` and
///    `Net.Tls.Fast.tls-fast-record-{seal,open}-in-place-tls12` across AES-128-GCM, AES-256-GCM,
///    and ChaCha20-Poly1305, plus live `Crypto.Tls` <-> `Net.Tls.Fast` TLS 1.2 handoff & tamper rejection.
#[test]
fn tls12_fast_hardware_offload_parity_and_handoff() {
    let preamble = cert_preamble();
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_tls_v12", "tls12_fast_hardware_offload_parity_and_handoff"), &[("preamble", &(preamble).to_string())]);
    build_and_run_leak_checked("fast-parity", &src, 200);
}
