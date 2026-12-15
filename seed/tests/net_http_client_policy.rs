//! Integration, security-policy, RFC 9110 redirect, SSRF IPv4/IPv6 CIDR,
//! retry/timeout/zip-bomb guard, and zero-allocation / zero-atomic-RC /
//! leak-checked HTTP/2 client-to-server in-memory exchange tests for
//! `Net.Http.Client.Policy` and `Net.Http.V2.Conn` (client role).
//!
//! Routed through `common::drive_with_profile_opts` so the exact same suite
//! runs against both the Rust seed and the Stage 3 self-hosted compiler.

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
        "cinch-net-http-client-policy-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("hc-policy-{tag}"));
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
// 1. Manifest registration & compile-time #[no-alloc] audit
// =========================================================================

#[test]
fn net_http_client_policy_manifest_and_no_alloc_audit() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Net.Http.Client.Policy")
        .expect("Net.Http.Client.Policy missing from seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Net/Http/Client/Policy.cinch");

    let dir = fresh_dir("no-alloc-audit");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_http_client_policy", "net_http_client_policy_manifest_and_no_alloc_audit"),
    )
    .expect("write Main.cinch");

    let opts = DriverOptions::default();
    let res = common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &opts,
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(res.is_ok(), "no-alloc audit failed: {:?}", res.err());
}

// =========================================================================
// 2. Redirect Policy (RFC 9110 §15.4), URL Resolution & Origin Security
// =========================================================================

#[test]
fn redirect_policy_rfc9110_origin_resolution_and_security() {
    let src = common::cinch_corpus::source("net_http_client_policy", "redirect_policy_rfc9110_origin_resolution_and_security");
    build_and_run_leak_checked("redirect-policy", src, 0);
}

// =========================================================================
// 3. SSRF IPv4, IPv6, IPv4-Mapped Bypass & Host Guard
// =========================================================================

#[test]
fn ssrf_ipv4_ipv6_and_host_guard() {
    let src = common::cinch_corpus::source("net_http_client_policy", "ssrf_ipv4_ipv6_and_host_guard");
    build_and_run_leak_checked("ssrf-guard", src, 0);
}

// =========================================================================
// 4. Retry Policy, Timeout Budget Clamping & Zip-Bomb Decompression Guard
// =========================================================================

#[test]
fn retry_timeouts_and_decompress_bounds() {
    let src = common::cinch_corpus::source("net_http_client_policy", "retry_timeouts_and_decompress_bounds");
    build_and_run_leak_checked("retry-timeout-decomp", src, 0);
}

// =========================================================================
// 5. Full In-Memory HTTP/2 Client <-> Server Exchange (Zero-Alloc, Zero-RC)
// =========================================================================

#[test]
fn h2_client_server_in_memory_exchange_zero_alloc_zero_atomic_rc() {
    let src = common::cinch_corpus::source("net_http_client_policy", "h2_client_server_in_memory_exchange_zero_alloc_zero_atomic_rc");
    build_and_run_leak_checked("h2-client-server-zero-alloc", src, 0);
}
