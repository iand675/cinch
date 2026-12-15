//! Integration, conformance, end-to-end 4-mode streaming RPC (Unary,
//! Server-Streaming, Client-Streaming, Bidirectional-Streaming) + Trailers-Only
//! over real `Net.Http.V2.Conn` wire frames, and 50,000-cycle zero-allocation /
//! zero-atomic-RC / leak-checked tests for `Net.Http.Grpc`.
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
        "cinch-net-http-grpc-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("grpc-{tag}"));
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
// 1. Manifest registration, POD ABI layout, and #[no-alloc] safety check
// =========================================================================

#[test]
fn net_http_grpc_manifest_registration_pod_abi_and_no_alloc_check() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Net.Http.Grpc")
        .expect("Net.Http.Grpc missing from seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Net/Http/Grpc.cinch");

    // Compile-time #[no-alloc] audit across all hot-path Net.Http.Grpc entry points
    let dir = fresh_dir("no-alloc-audit");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_http_grpc", "net_http_grpc_manifest_registration_pod_abi_and_no_alloc_check"),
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
    .expect("Net.Http.Grpc #[no-alloc] audit must check cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 2. Framing, status codes, grpc-timeout (all 6 units + overflow/invalid),
//    grpc-message percent-encoding/decoding, content-type & path validation
// =========================================================================

#[test]
fn net_http_grpc_framing_timeout_percent_codec_and_validation_conformance() {
    let src = common::cinch_corpus::source("net_http_grpc", "net_http_grpc_framing_timeout_percent_codec_and_validation_conformance");
    build_and_run_leak_checked("conformance", src, 0);
}

// =========================================================================
// 3. Full client-server ALL 4 RPC streaming modes (Unary, Server-Streaming,
//    Client-Streaming, Bidi-Streaming) + Trailers-Only immediate errors
//    (`Unimplemented`, `DeadlineExceeded`) over real `Net.Http.V2.Conn` wire frames!
// =========================================================================

#[test]
fn net_http_grpc_end_to_end_all_4_rpc_modes_and_trailers_only_over_h2_conn() {
    let src = common::cinch_corpus::source("net_http_grpc", "net_http_grpc_end_to_end_all_4_rpc_modes_and_trailers_only_over_h2_conn");
    build_and_run_leak_checked("e2e-4-modes-trailers-only", src, 0);
}

// =========================================================================
// 4. Steady-state 50,000 gRPC frame encode/decode + timeout parse +
//    response/trailer cycle: allocs == 0, atomic_rc == 0, leaked == 0
// =========================================================================

#[test]
fn steady_state_50000_grpc_cycles_zero_alloc_zero_atomic_rc() {
    let src = common::cinch_corpus::source("net_http_grpc", "steady_state_50000_grpc_cycles_zero_alloc_zero_atomic_rc");
    build_and_run_leak_checked("steady-50000-zero-alloc", src, 0);
}
