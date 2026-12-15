//! Comprehensive integration, POD ABI layout, `#[no-alloc]` audit, adversarial
//! L4/L7 DoS simulation suite, live unified `Net.Http.Server` DoS defense test,
//! and 100,000-cycle zero-allocation / zero-atomic-RC / leak-checked benchmark
//! for `Engine.Security.Dos` (Wave 7C `w7c-dos-shield`).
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
        "cinch-engine-security-dos-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("dos-{tag}"));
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
// 1. Manifest Registration, POD ABI Layouts (`DosPolicy`, `ConnDosState`,
//    `DosTelemetry`), and Compile-Time `#[no-alloc]` Hot-Path Interface Audit
// =========================================================================

#[test]
fn engine_security_dos_manifest_pod_layouts_and_no_alloc_audit() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Engine.Security.Dos")
        .expect("Engine.Security.Dos missing from seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Engine/Security/Dos.cinch");

    // Compile-time #[no-alloc] audit across EVERY hot-path guard function & builder
    let dir = fresh_dir("no-alloc-audit");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("engine_security_dos", "engine_security_dos_manifest_pod_layouts_and_no_alloc_audit"),
    )
    .expect("write Main.cinch");

    let ifaces = common::check_interfaces(&dir, "Main.cinch")
        .expect("Engine.Security.Dos #[no-alloc] audit must check cleanly");
    let main_iface = ifaces
        .iter()
        .find(|i| i.module == "Main")
        .expect("Main interface present");
    let entry = main_iface
        .assertions
        .iter()
        .find(|a| a.name == "audit-dos-all-hot")
        .expect("missing assertion for audit-dos-all-hot");
    assert!(
        entry.facts.iter().any(|f| f == "no-alloc"),
        "expected no-alloc fact on audit-dos-all-hot, got {:?}",
        entry.facts
    );
    let _ = std::fs::remove_dir_all(&dir);

    // Runtime POD layout + preset & DMA round-trip verification
    let pod_src = common::cinch_corpus::source("engine_security_dos", "engine_security_dos_manifest_pod_layouts_and_no_alloc_audit_2");
    build_and_run_leak_checked("pod-layouts", pod_src, 0);
}

// =========================================================================
// 2. Complete Adversarial DoS Attack Simulation Suite (Virtual Clock)
//    Slowloris, Slow POST / RUDY, Slow Read / CVE-2019-9511, Idle Keep-Alive,
//    Max Requests/Conn, Per-IP Cap + GCRA Rate Flood + IPv6 /64 + 10,000
//    Spoofed IPs, HTTP/2 Rapid Reset / Ctrl / CONTINUATION / Empty / Bomb,
//    QUIC Initial Flood -> Auto Stateless Retry, WS Fragment Bomb, Adaptive
//    90% Overload Shedding, Rejection Wire Format, & HashDoS Seed Divergence
// =========================================================================

#[test]
fn engine_security_dos_adversarial_attack_simulation_suite() {
    let src = common::cinch_corpus::source("engine_security_dos", "engine_security_dos_adversarial_attack_simulation_suite");
    build_and_run_leak_checked("adversarial-suite", src, 0);
}

// =========================================================================
// 3. Live Unified `Net.Http.Server` DoS Protection Test
//    Slowloris -> 408 Request Timeout + Close
//    Oversized Header Bomb -> 431 Request Header Fields Too Large + Close
//    Legitimate Fast Client -> 200 OK ("Hello, World!")
//    Accurate `http-server-dos-telemetry` counters!
// =========================================================================

#[test]
fn engine_security_dos_live_unified_server_protection() {
    let src = common::cinch_corpus::source("engine_security_dos", "engine_security_dos_live_unified_server_protection");
    build_and_run_leak_checked("live-server", src, 0);
}

// =========================================================================
// 4. Steady-State 100,000-Check Hot Loop:
//    `dos-on-accept` + `dos-on-header-bytes` + `dos-on-request-start` +
//    `dos-on-body-bytes` + `dos-on-write-progress` + `dos-on-close`
//    Asserting allocs == 0, atomic_rc == 0, and CINCH_LEAK_CHECK=1 (leaked=0)
// =========================================================================

#[test]
fn engine_security_dos_100000_hot_checks_zero_alloc_zero_atomic_rc() {
    let src = common::cinch_corpus::source("engine_security_dos", "engine_security_dos_100000_hot_checks_zero_alloc_zero_atomic_rc");
    build_and_run_leak_checked("100k-zero-alloc", src, 0);
}
