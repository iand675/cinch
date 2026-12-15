//! Integration, Maglev minimal-disruption proof, DST circuit-breaker / EWMA /
//! backpressure tests, Linux io_uring SPLICE descriptor verification, live
//! macOS loopback L7 reverse proxy & L4 bidirectional DMA relay tests, and
//! 50,000-iteration zero-allocation hot-loop tests for
//! `Net.Http.Proxy.{Maglev,Pool,Forward}`.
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
        "cinch-net-http-proxy-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("http-proxy-{tag}"));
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
// 1. Manifest registration & #[no-alloc] safety check
// =========================================================================

#[test]
fn net_http_proxy_manifest_registration_and_no_alloc_check() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, rel_path) in [
        ("Net.Http.Proxy.Maglev", "Net/Http/Proxy/Maglev.cinch"),
        ("Net.Http.Proxy.Pool", "Net/Http/Proxy/Pool.cinch"),
        ("Net.Http.Proxy.Forward", "Net/Http/Proxy/Forward.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, rel_path);
    }

    // Compile-time #[no-alloc] audit across all hot-path Maglev, Pool & Forward functions
    let dir = fresh_dir("no-alloc-check");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_http_proxy", "net_http_proxy_manifest_registration_and_no_alloc_check"),
    )
    .expect("write Main.cinch");

    let opts = DriverOptions::default();
    common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &opts,
    )
    .expect("Net.Http.Proxy.{Maglev,Pool,Forward} #[no-alloc] audit must check cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 2. Maglev Balance (< 3% deviation) & Minimal-Disruption Proof (< 10% remap
//    on 1-of-16 backend removal) + Weights + Epoch Swap + Unhealthy Failover
// =========================================================================

#[test]
fn maglev_balance_minimal_disruption_epoch_swap_and_unhealthy_failover() {
    let src = common::cinch_corpus::source("net_http_proxy", "maglev_balance_minimal_disruption_epoch_swap_and_unhealthy_failover");
    let (stdout, _stderr) = build_and_run_leak_checked("maglev-proof", src, 0);
    assert!(
        stdout.contains("MAGLEV_STATS"),
        "expected MAGLEV_STATS in stdout, got:\n{stdout}"
    );
    eprintln!("[Maglev proof] {}", stdout.trim());
}

// =========================================================================
// 3. Circuit Breaker, EWMA, P2C Failover, L7 Hop-by-Hop Rewriting,
//    Backpressure Hysteresis & Linux io_uring SPLICE Descriptor DST Tests
// =========================================================================

#[test]
fn circuit_breaker_ewma_backpressure_l7_rewrite_and_splice_dst_tests() {
    let src = common::cinch_corpus::source("net_http_proxy", "circuit_breaker_ewma_backpressure_l7_rewrite_and_splice_dst_tests");
    build_and_run_leak_checked("dst-cb-ewma-bp-l7-splice", src, 0);
}

// =========================================================================
// 4. Live macOS Loopback L7 Reverse Proxy + L4 Bidirectional DMA Relay +
//    50,000-Iteration Zero-Alloc Steady-State Hot Loop (allocs==0, atomic_rc==0)
// =========================================================================

#[cfg(target_os = "macos")]
#[test]
fn live_macos_loopback_l7_proxy_l4_relay_and_50000_iter_zero_alloc() {
    let src = common::cinch_corpus::source("net_http_proxy", "live_macos_loopback_l7_proxy_l4_relay_and_50000_iter_zero_alloc");
    build_and_run_leak_checked("live-l7-l4-and-50000-hot", src, 0);
}
