//! Integration, RFC 6455 / RFC 8441 handshake & Autobahn conformance corpus,
//! 4-core pinned OS worker SPSC Pub/Sub broadcast (`WsHub` + `CoreMesh`), and
//! 50,000-frame steady-state zero-allocation hot-loop tests for
//! `Net.Http.WebSocket.{Frame,Hub}`.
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
        "cinch-net-http-ws-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn c_fixture(name: &str, src: &str) -> PathBuf {
    let dir = fresh_dir(&format!("cfix-{name}"));
    let c_path = dir.join(format!("{name}.c"));
    let o_path = dir.join(format!("{name}.o"));
    std::fs::write(&c_path, src).expect("write C fixture");
    let clang = std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".to_string());
    let status = Command::new(&clang)
        .arg("-O2")
        .arg("-c")
        .arg(&c_path)
        .arg("-o")
        .arg(&o_path)
        .status()
        .expect("run clang");
    assert!(status.success(), "{name}: clang failed to compile C fixture");
    o_path
}

fn build_and_run_leak_checked(
    tag: &str,
    src: &str,
    objects: &[PathBuf],
    expected_code: i32,
) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("ws-{tag}"));
    let mut opts = DriverOptions::default();
    opts.native_objects = objects.to_vec();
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
// 1. Manifest registration & #[no-alloc] safety assertions check
// =========================================================================

#[test]
fn net_http_ws_manifest_registration_and_no_alloc_check() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, rel_path) in [
        ("Net.Http.WebSocket.Frame", "Net/Http/WebSocket/Frame.cinch"),
        ("Net.Http.WebSocket.Hub", "Net/Http/WebSocket/Hub.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, rel_path);
    }

    // Compile-time #[no-alloc] audit across all hot-path Frame & Hub entry points
    let dir = fresh_dir("no-alloc-check");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_http_ws", "net_http_ws_manifest_registration_and_no_alloc_check"),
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
    .expect("Net.Http.WebSocket.{Frame,Hub} #[no-alloc] hot-path audit must check cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 2. RFC 6455 Handshake, RFC 8441 Extended CONNECT & Autobahn Conformance
// =========================================================================

#[test]
fn rfc6455_handshake_and_autobahn_conformance_suite() {
    let src = common::cinch_corpus::source("net_http_ws", "rfc6455_handshake_and_autobahn_conformance_suite");
    build_and_run_leak_checked("rfc6455-autobahn", src, &[], 0);
}

// =========================================================================
// 3. Multi-Core 4-Pinned-Worker SPSC Pub/Sub Broadcast Test
//    (4,096 virtual WebSocket subscribers across 4 OS cores, 100% delivery,
//     sub-5ms broadcast latency, 0 leaks, 0 hot-loop allocs)
// =========================================================================

#[test]
fn multicore_4_pinned_workers_spsc_pubsub_broadcast() {
    let bridge = c_fixture(
        "ws_hub_worker_bridge",
        r#"
#include <stdint.h>
#include <stdio.h>
#include <time.h>

extern int64_t ws_pubsub_worker_entry(int64_t arg);

typedef struct {
    uint64_t header;
    int64_t code;
    int64_t arity;
    int64_t nfilled;
} CinchStaticClosure;

/* KIND_CLOSURE = 2, bits 35..40 (`block_kinds.rs`: RC_BITS = 35); rc = 0 (RC_IMMORTAL). */
#define IMMORTAL_CLOSURE_HEADER ((uint64_t)2ULL << 35)

static int64_t stub_ws_worker(int64_t self, int64_t argc, int64_t *argv) {
    (void)self;
    (void)argc;
    return ws_pubsub_worker_entry(argv[0]);
}

static CinchStaticClosure clo_ws_worker;

int64_t ws_get_worker_closure(void) {
    clo_ws_worker.header = IMMORTAL_CLOSURE_HEADER;
    clo_ws_worker.code = (int64_t)(uintptr_t)stub_ws_worker;
    clo_ws_worker.arity = 1;
    clo_ws_worker.nfilled = 0;
    return (int64_t)(uintptr_t)&clo_ws_worker.code;
}

uint64_t ws_mono_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

int64_t ws_print_pubsub_summary(uint64_t deliveries, uint64_t subscribers, uint64_t envelopes, uint64_t elapsed_us) {
    printf("PUBSUB_OK deliveries=%llu subscribers=%llu envelopes=%llu elapsed_us=%llu\n",
           (unsigned long long)deliveries,
           (unsigned long long)subscribers,
           (unsigned long long)envelopes,
           (unsigned long long)elapsed_us);
    fflush(stdout);
    return 0;
}
"#,
    );

    let src = common::cinch_corpus::source("net_http_ws", "multicore_4_pinned_workers_spsc_pubsub_broadcast");
    let (stdout, _stderr) =
        build_and_run_leak_checked("4core-spsc-pubsub", src, &[bridge], 0);
    assert!(
        stdout.contains("PUBSUB_OK deliveries=16384 subscribers=4096 envelopes=192"),
        "expected full 4-core broadcast summary in stdout, got:\n{stdout}"
    );
    eprintln!("[W4-http-ws 4-core PubSub] {}", stdout.trim());
}

// =========================================================================
// 4. Steady-State 50,000-Frame Parse + SIMD Unmask + UTF-8 + Encode Loop
//    asserting allocs == 0, atomic_rc == 0, and CINCH_LEAK_CHECK leaked=0
// =========================================================================

#[test]
fn steady_state_50000_frame_parse_unmask_utf8_encode_zero_alloc() {
    let src = common::cinch_corpus::source("net_http_ws", "steady_state_50000_frame_parse_unmask_utf8_encode_zero_alloc");
    build_and_run_leak_checked("steady-50000-zero-alloc", src, &[], 0);
}
