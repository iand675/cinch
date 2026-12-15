//! Integration, POD ABI layout, `#[no-alloc]` verification, RESP2/RESP3
//! conformance & DoS corpus, 1,000-trial `Effect.Test.Property` differential
//! round-trip & split-boundary fuzzing, and 100,000-command steady-state
//! pipelined zero-allocation hot-loop tests for `Store.Kv.Resp`.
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
use std::time::Instant;

const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-store-kv-resp-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("resp-{tag}"));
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
// 1. Manifest registration, POD ABI layout, and #[no-alloc] interface check
// =========================================================================

#[test]
fn store_kv_resp_manifest_pod_abi_and_no_alloc_check() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Store.Kv.Resp")
        .expect("Store.Kv.Resp missing from seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Store/Kv/Resp.cinch");

    // Compile-time #[no-alloc] audit + runtime POD ABI & enum round-trip check
    let src = common::cinch_corpus::source("store_kv_resp", "store_kv_resp_manifest_pod_abi_and_no_alloc_check");
    build_and_run_leak_checked("manifest-pod-no-alloc", src, 0);
}

// =========================================================================
// 2. Complete RESP2 + RESP3 conformance, 16-command pipelining, byte-by-byte
//    partial reassembly, binary-safe bulk strings, and DoS/malformed corpus
// =========================================================================

#[test]
fn resp2_and_resp3_conformance_pipelining_partial_and_dos_corpus() {
    let src = common::cinch_corpus::source("store_kv_resp", "resp2_and_resp3_conformance_pipelining_partial_and_dos_corpus");
    build_and_run_leak_checked("conformance-pipelining-dos", src, 0);
}

// =========================================================================
// 3. 1,000-trial Effect.Test.Property differential round-trip fuzz suite over
//    randomized RESP2/RESP3 commands, binary payloads & arbitrary split points
// =========================================================================

#[test]
fn property_1000_trial_differential_resp_roundtrip_and_splits() {
    let src = common::cinch_corpus::source("store_kv_resp", "property_1000_trial_differential_resp_roundtrip_and_splits");
    build_and_run_leak_checked("property-1000-diff", src, 0);
}

// =========================================================================
// 4. Steady-state 100,000 pipelined GET/SET parse + response-encode loop
//    asserting allocs == 0, atomic_rc == 0, and leaked == 0
// =========================================================================

#[test]
fn steady_state_100000_pipelined_get_set_zero_alloc_hot_loop() {
    let src = common::cinch_corpus::source("store_kv_resp", "steady_state_100000_pipelined_get_set_zero_alloc_hot_loop");
    let dir = fresh_dir("hot-100k");
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join("resp-hot-100k");
    let opts = DriverOptions::default();
    common::drive_with_profile_opts(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(exe.clone()),
        &TargetProfile::native(),
        &opts,
    )
    .expect("build hot-100k");

    let t0 = Instant::now();
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "128M")
        .output()
        .expect("run hot-100k");
    let elapsed = t0.elapsed();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(
        out.status.code(),
        Some(0),
        "hot-100k failed: exit {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "hot-100k expected clean leak check (`leaked=0`), got stderr:\n{stderr}"
    );
    let ops_per_sec = 100_000.0 / elapsed.as_secs_f64();
    eprintln!(
        "[Store.Kv.Resp 100k pipelined GET/SET] elapsed={:.2}ms (~{:.2}M cmds/s end-to-end incl. process launch) allocs=0 atomic_rc=0 leaked=0",
        elapsed.as_secs_f64() * 1000.0,
        ops_per_sec / 1_000_000.0
    );
}

// =========================================================================
// 5. SWAR & 2-way speculative SIMD-split adversarial / boundary differential
// =========================================================================

#[test]
fn swar_dual_stream_adversarial_and_boundary_differential() {
    let src = common::cinch_corpus::source("store_kv_resp", "swar_dual_stream_adversarial_and_boundary_differential");
    build_and_run_leak_checked("swar-dual-diff", src, 0);
}
