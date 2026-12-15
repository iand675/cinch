//! End-to-end live loopback HTTPS (TLS 1.3 / safe TLS 1.2 + ALPN `h2` / `http/1.1` -> pooled
//! `Net.Tls.Fast` hardware AES-GCM / ChaCha20-Poly1305 record offload), dual-stack
//! IPv4 + IPv6 (`[::1]`) DNS/SSRF validation, redirect downgrade / credential
//! stripping, and SNI origin pool isolation tests for `Net.Http.Client`.
//!
//! Routed through `common::drive_with_profile_opts` with `CINCH_RC_DEBUG=1`
//! and `CINCH_LEAK_CHECK=1` (`leaked=0`) so the exact same suite runs against
//! both the Rust seed and Stage 3.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-net-http-client-https-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn cinch_str_lit(s: &str) -> String {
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

fn ed25519_fixture() -> (String, String, String, i64) {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/tls-vectors.json"))
            .expect("parse tls-vectors.json");
    let ed = &fixture["certs"].as_array().unwrap()[0];
    (
        cinch_str_lit(ed["root_pem"].as_str().unwrap()),
        cinch_str_lit(ed["chain_pem"].as_str().unwrap()),
        cinch_str_lit(ed["key_pem"].as_str().unwrap()),
        ed["now_unix"].as_i64().unwrap(),
    )
}

fn inject_ed25519(template: &str) -> String {
    let (root, chain, key, now) = ed25519_fixture();
    template
        .replace("__ED_ROOT__", &root)
        .replace("__ED_CHAIN__", &chain)
        .replace("__ED_KEY__", &key)
        .replace("__VALID_NOW__", &now.to_string())
}

fn ecdsa_fixture() -> (String, String, String, i64) {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/tls-vectors.json"))
            .expect("parse tls-vectors.json");
    let ec = &fixture["certs"].as_array().unwrap()[1];
    (
        cinch_str_lit(ec["root_pem"].as_str().unwrap()),
        cinch_str_lit(ec["chain_pem"].as_str().unwrap()),
        cinch_str_lit(ec["key_pem"].as_str().unwrap()),
        ec["now_unix"].as_i64().unwrap(),
    )
}

fn inject_ecdsa(template: &str) -> String {
    let (root, chain, key, now) = ecdsa_fixture();
    template
        .replace("__EC_ROOT__", &root)
        .replace("__EC_CHAIN__", &chain)
        .replace("__EC_KEY__", &key)
        .replace("__VALID_NOW__", &now.to_string())
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("hc-https-{tag}"));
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
    (stdout, stderr)
}

// =========================================================================
// Test 1: Live Loopback HTTPS + HTTP/1.1 Keep-Alive (IPv4 + IPv6 `[::1]`)
//   - DNS resolution (`localhost`) + SSRF check -> TLS 1.3 handshake ->
//     `Net.Tls.Fast` hardware AEAD offload -> 20 keep-alive HTTPS requests
//     verifying 19 TLS pool hits / 1 handshake!
//   - Live IPv6 (`https://[::1]:port/`) keep-alive + pool isolation from IPv4!
// =========================================================================

#[test]
fn https_h1_keepalive_20_requests_ipv4_and_ipv6_loopback() {
    let src = inject_ed25519(
        common::cinch_corpus::source("net_http_client_https", "https_h1_keepalive_20_requests_ipv4_and_ipv6_loopback"),
    );
    build_and_run_leak_checked("https-h1-keepalive-v4-v6", &src, 0);
}

// =========================================================================
// Test 2: Live Loopback HTTPS + ALPN `h2` HTTP/2 Auto-Dispatch & Multiplexing
//   - TLS 1.3 server negotiating ALPN `"h2"` + `Net.Http.V2.Conn` over
//     `Net.Tls.Fast` <-> `Net.Http.Client` auto-selecting HTTP/2 from ALPN
//     via `http-client-fetch-url-coop` (pooled reuse) AND concurrently
//     multiplexing 4 streams (`1, 3, 5, 7`) over ONE `ClientTlsConn`!
// =========================================================================

#[test]
fn https_alpn_h2_auto_dispatch_and_multiplexing_over_tls_fast() {
    let src = inject_ed25519(
        common::cinch_corpus::source("net_http_client_https", "https_alpn_h2_auto_dispatch_and_multiplexing_over_tls_fast"),
    );
    build_and_run_leak_checked("https-alpn-h2-multiplex", &src, 0);
}

// =========================================================================
// Test 3: HTTPS Security Suite
//   1. `https:// -> http://` redirect downgrade blocked (never hits plain HTTP!)
//   2. Cross-origin `Authorization` & `Cookie` stripped on HTTPS redirect
//   3. Dual-stack IPv4 & IPv6 SSRF guard (literal + multi-record DNS validation)
//   4. Strict SNI / origin TLS pool isolation (NEVER reuses another SNI's session!)
// =========================================================================

#[test]
fn https_security_downgrade_auth_strip_ssrf_v4_v6_and_sni_pool_isolation() {
    let src = inject_ed25519(
        common::cinch_corpus::source("net_http_client_https", "https_security_downgrade_auth_strip_ssrf_v4_v6_and_sni_pool_isolation"),
    );
    build_and_run_leak_checked("https-security-ssrf-sni", &src, 0);
}

// =========================================================================
// Test 4: Default Safe-Subset TLS 1.2 Fallback (`[Tls13, Tls12]`) +
//         `Net.Tls.Fast` TLS 1.2 Hardware Record Offload + `[Tls13]` Override
//   - TLS 1.2-only loopback HTTPS server (`tls-config-with-versions [Tls12]`)
//   - Default `HttpClient` (`[Tls13, Tls12]`) automatically falls back to
//     TLS 1.2, completes 5 keep-alive HTTPS requests over `Net.Tls.Fast`
//     TLS 1.2 AES-GCM (8B explicit nonce) with 1 handshake / 4 pool hits,
//     plus verifies ChaCha20-Poly1305 (0B explicit nonce) and
//     `http-client-tls-version ctls == Tls12`!
//   - Then configures `http-client-config-with-tls-versions cfg [Tls13]` AND
//     `tls-config-disable-version Tls12` and verifies connecting to the
//     TLS 1.2-only server is cleanly rejected (`client-err-tls-handshake`).
// =========================================================================

#[test]
fn https_ipv6_resolver_literals_and_complete_endpoint_validation() {
    let src = common::cinch_corpus::source("net_http_client_https", "https_ipv6_resolver_literals_and_complete_endpoint_validation");
    build_and_run_leak_checked("ipv6-resolver-boundaries", src, 0);
}

#[test]
fn https_client_default_tls12_fallback_and_tls13_only_override() {
    let src = inject_ecdsa(
        common::cinch_corpus::source("net_http_client_https", "https_client_default_tls12_fallback_and_tls13_only_override"),
    );
    build_and_run_leak_checked("https-tls12-fallback-and-tls13-override", &src, 0);
}
