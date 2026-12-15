//! Unified integration, `#[no-alloc]` audit, live loopback interop against
//! `Net.Http.Server` (HTTP/1.1 200-request keep-alive pooling with 199 pool
//! hits / 1 pool miss + Alt-Svc discovery, HTTP/2 H2C multiplexing, HTTP/3
//! over QUIC + RFC 9297 H3 Datagrams, RFC 6455 WebSocket handshake + SIMD
//! masked frame roundtrip), and `Engine.Sim` security/chaos tests for
//! `Net.Http.Client`.
//!
//! Routed through `common::drive_with_profile_opts` / `common::check_interfaces`
//! so the exact same suite runs against both the Rust seed and Stage 3.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-net-http-client-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("hc-unified-{tag}"));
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
// 1. Manifest Registration & Compile-Time #[no-alloc] Audit of Net.Http.Client
// =========================================================================

#[test]
fn net_http_client_manifest_and_no_alloc_audit() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Net.Http.Client")
        .expect("Net.Http.Client missing from seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Net/Http/Client.cinch");

    // Compile-time #[no-alloc] verification across every Tier-1 hot-path API in Net.Http.Client
    let dir = fresh_dir("no-alloc-audit");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_http_client_unified", "net_http_client_manifest_and_no_alloc_audit"),
    )
    .expect("write Main.cinch");

    let ifaces = common::check_interfaces(&dir, "Main.cinch")
        .expect("Net.Http.Client #[no-alloc] audit must check cleanly");
    let main_iface = ifaces
        .iter()
        .find(|i| i.module == "Main")
        .expect("Main interface present");
    let assert_entry = main_iface
        .assertions
        .iter()
        .find(|a| a.name == "audit-client-tier1-hot")
        .expect("missing assertion for audit-client-tier1-hot");
    assert!(
        assert_entry.facts.iter().any(|f| f == "no-alloc"),
        "expected no-alloc fact on audit-client-tier1-hot, got {:?}",
        assert_entry.facts
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 2. Live Loopback HTTP/1.1 Keep-Alive against Net.Http.Server
//    (200 requests -> 199 pool hits / 1 pool miss, Alt-Svc discovery,
//     and 2,000-cycle steady-state 0 allocs / 0 atomic RC audit)
// =========================================================================

#[test]
fn net_http_client_live_h1_keepalive_200_requests_alt_svc_and_zero_alloc() {
    let src = common::cinch_corpus::source("net_http_client_unified", "net_http_client_live_h1_keepalive_200_requests_alt_svc_and_zero_alloc");
    build_and_run_leak_checked("live-h1-keepalive-200", src, 0);
}

// =========================================================================
// 3. Live Loopback HTTP/2 Prior-Knowledge H2C Multiplexing against Net.Http.Server
// =========================================================================

#[test]
fn net_http_client_live_h2c_multiplexing_against_server() {
    let src = common::cinch_corpus::source("net_http_client_unified", "net_http_client_live_h2c_multiplexing_against_server");
    build_and_run_leak_checked("live-h2c-multiplex", src, 0);
}

// =========================================================================
// 4. End-to-End HTTP/3 over QUIC (`h3-conn-drive-quic`) + RFC 9297 H3 Datagrams
//    AND Live UDP Loopback HTTP/3 against Net.Http.Server
// =========================================================================

#[test]
fn net_http_client_h3_over_quic_and_rfc9297_datagrams() {
    let src = common::cinch_corpus::source("net_http_client_unified", "net_http_client_h3_over_quic_and_rfc9297_datagrams");
    build_and_run_leak_checked("h3-quic-and-datagrams", src, 0);
}

// =========================================================================
// 5. WebSocket RFC 6455 Client Handshake + Sec-WebSocket-Accept + SIMD Masked Frame
// =========================================================================

#[test]
fn net_http_client_ws_handshake_verify_accept_and_simd_masked_roundtrip() {
    let src = common::cinch_corpus::source("net_http_client_unified", "net_http_client_ws_handshake_verify_accept_and_simd_masked_roundtrip");
    build_and_run_leak_checked("ws-handshake-and-simd-mask", src, 0);
}

// =========================================================================
// 6. Security & Chaos under Engine.Sim:
//    - Redirect chain with cross-origin Authorization/Cookie stripping
//    - https -> http downgrade rejection
//    - SSRF block on initial target AND on redirect target (169.254.169.254)
//    - Non-idempotent POST NOT retried on 503 after write; GET IS retried
//    - Smuggling TE+CL response closes socket without pool poisoning
//    - Circuit breaker trips on consecutive upstream failures
// =========================================================================

#[test]
fn net_http_client_security_and_chaos_under_engine_sim() {
    let src = common::cinch_corpus::source("net_http_client_unified", "net_http_client_security_and_chaos_under_engine_sim");
    build_and_run_leak_checked("security-and-chaos-sim", src, 0);
}
