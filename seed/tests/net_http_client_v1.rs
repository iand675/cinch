//! Integration, RFC 9112 response anti-smuggling, request-injection hardening,
//! incremental client connection state machine (`H1ClientConn`), keep-alive reuse
//! safety, and zero-allocation hot-loop tests for HTTP/1.1 client support in
//! `Net.Http.V1.{Parser,Conn}`.
//!
//! Routed through `common::drive_with_profile_opts` so the exact same suite
//! runs against both the Rust seed and the Stage 3 self-hosted compiler.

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
        "cinch-net-http-client-v1-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("http1-client-{tag}"));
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
// 1. Compile-time #[no-alloc] audit across all client V1 hot-path exports
// =========================================================================

#[test]
fn net_http_client_v1_no_alloc_audit() {
    let dir = fresh_dir("no-alloc-audit");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_http_client_v1", "net_http_client_v1_no_alloc_audit"),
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
    .expect("Net.Http.V1 client #[no-alloc] hot-path audit must check cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 2. Response parser: fast-path, RFC 9112 framing, & 30+ smuggling attacks
// =========================================================================

#[test]
fn response_parser_rfc9112_conformance_and_smuggling_corpus() {
    let src = common::cinch_corpus::source("net_http_client_v1", "response_parser_rfc9112_conformance_and_smuggling_corpus");
    build_and_run_leak_checked("resp-parser-smuggling", src, 0);
}

// =========================================================================
// 3. Request serializer injection-hardening + round-trip & iovec test
// =========================================================================

#[test]
fn request_serializer_injection_hardening_and_roundtrip() {
    let src = common::cinch_corpus::source("net_http_client_v1", "request_serializer_injection_hardening_and_roundtrip");
    build_and_run_leak_checked("req-serializer-injection", src, 0);
}

// =========================================================================
// 4. H1ClientConn state machine: 1xx chains, DoS cap, 101, byte-by-byte
//    fixed/chunked+trailers/EOF, max-body-bytes, & keep-alive reuse safety
// =========================================================================

#[test]
fn client_conn_state_machine_incremental_and_reuse_safety() {
    let src = common::cinch_corpus::source("net_http_client_v1", "client_conn_state_machine_incremental_and_reuse_safety");
    build_and_run_leak_checked("client-conn-state-machine", src, 0);
}

// =========================================================================
// 5. 20,000-iteration zero-alloc / zero-atomic-RC hot-loop verification
// =========================================================================

#[test]
fn client_v1_zero_alloc_and_zero_atomic_rc_hot_loop() {
    let src = common::cinch_corpus::source("net_http_client_v1", "client_v1_zero_alloc_and_zero_atomic_rc_hot_loop");
    build_and_run_leak_checked("zero-alloc-hot-loop", src, 0);
}
