//! Integration tests for `Engine.Runtime` (share-nothing pinned worker runtime loop):
//!
//! 1. Stdlib package manifest registration, canonical CinchDoc documentation,
//!    and clean typechecking via `common::drive_with_profile`.
//! 2. Deterministic `Engine.Sim` execution of `runtime-run-ops`: exercises all
//!    5 canonical tick phases (inbound `CoreMesh` SPSC drain, simulated TCP echo
//!    via `sim-reactor-ops`, `TimerWheel` + `CoarseClockCache` 1s RFC 9110 Date
//!    refresh, coalesced outbound SPSC + SQE flush, per-tick `BumpArena` reset)
//!    and graceful drain shutdown, proving bit-exact replay across two runs with
//!    the same 64-bit seed and `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`leaked=0`).
//! 3. Live multi-core pinned OS worker test on macOS: spawns 2 pinned workers
//!    via `runtime-spawn-workers` (`engine-spawn-pinned` + `CoreMesh` + atomic
//!    ready/shutdown flags), runs live Darwin `kqueue` loopback TCP echo across
//!    workers alongside bidirectional `CoreMesh` SPSC messaging, verifies
//!    graceful drain shutdown (`runtime-request-shutdown` + `runtime-join-all`)
//!    and `leaked=0`.
//! 4. Steady-state 20,000-tick hot loop across both `runtime-run-ops` and
//!    `runtime-run-raw` asserting `engine-thread-alloc-count == 0`,
//!    `engine-thread-atomic-rc-count == 0`, and `leaked=0`.
//!
//! Routed through `common::drive_with_profile` / `common::drive_with_profile_opts`
//! / `common::build_executable` so the exact same suite runs against both the
//! Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const ENGINE_RUNTIME: &str = include_str!("../prelude/engine/runtime.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-engine-runtime-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[cfg(target_os = "macos")]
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

fn build_and_run_leak_checked(tag: &str, src: &str, objects: &[PathBuf], expected_code: i32) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("runtime-{tag}"));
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
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(
        out.status.code(),
        Some(expected_code),
        "{tag}: expected exit {expected_code}, got {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak report (`leaked=0`), got stderr:\n{stderr}"
    );
}

// =========================================================================
// 1. Manifest registration, documentation, and typecheck verification
// =========================================================================

#[test]
fn engine_runtime_registered_documented_and_checks() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Engine.Runtime")
        .expect("Engine.Runtime listed in seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Engine/Runtime.cinch");

    common::assert_documented("Engine.Runtime", ENGINE_RUNTIME);

    let dir = fresh_dir("check-iface");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("engine_runtime", "engine_runtime_registered_documented_and_checks"),
    )
    .expect("write Main.cinch");
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("Engine.Runtime typechecks cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 2. Deterministic Engine.Sim execution of `runtime-run-ops`
//    (SPSC mesh + timers + CoarseClockCache + simulated TCP echo +
//     BumpArena reset + graceful drain; bit-exact across 2 replays)
// =========================================================================

#[test]
fn engine_runtime_sim_deterministic_replay_spsc_timers_tcp_echo_and_drain() {
    let src = common::cinch_corpus::source("engine_runtime", "engine_runtime_sim_deterministic_replay_spsc_timers_tcp_echo_and_drain");

    build_and_run_leak_checked("sim-deterministic-replay", src, &[], 0);
}

// =========================================================================
// 3. Live multi-core pinned OS worker test on macOS
//    (2 pinned OS workers communicating via CoreMesh SPSC + live Darwin
//     kqueue loopback TCP echo across workers + graceful drain shutdown)
// =========================================================================

#[cfg(target_os = "macos")]
#[test]
fn engine_runtime_live_macos_multicore_pinned_workers_kqueue_tcp_and_spsc() {
    let bridge = c_fixture(
        "engine_runtime_worker_bridge",
        r#"
#include <stdint.h>

extern int64_t rt_pinned_worker_entry(int64_t slot_addr);

typedef struct {
    uint64_t header;
    int64_t code;
    int64_t arity;
    int64_t nfilled;
} CinchStaticClosure;

/* KIND_CLOSURE = 2, bits 35..40 (`block_kinds.rs`: RC_BITS = 35); rc = 0 (RC_IMMORTAL). */
#define IMMORTAL_CLOSURE_HEADER ((uint64_t)2ULL << 35)

static int64_t stub_rt_worker(int64_t self, int64_t argc, int64_t *argv) {
    (void)self;
    (void)argc;
    return rt_pinned_worker_entry(argv[0]);
}

static CinchStaticClosure clo_rt_worker;

int64_t rt_get_worker_closure(void) {
    clo_rt_worker.header = IMMORTAL_CLOSURE_HEADER;
    clo_rt_worker.code = (int64_t)(uintptr_t)stub_rt_worker;
    clo_rt_worker.arity = 1;
    clo_rt_worker.nfilled = 0;
    return (int64_t)(uintptr_t)&clo_rt_worker.code;
}
"#,
    );

    let src = common::cinch_corpus::source("engine_runtime", "engine_runtime_live_macos_multicore_pinned_workers_kqueue_tcp_and_spsc");

    build_and_run_leak_checked("live-macos-pinned-workers", src, &[bridge], 0);
}

// =========================================================================
// 4. Steady-state 20,000-tick hot loop asserting:
//    - engine-thread-alloc-count () == 0
//    - engine-thread-atomic-rc-count () == 0
//    - CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1 (leaked=0)
//    across BOTH `runtime-run-ops` (ReactorOps + ClockOps) AND `runtime-run-raw`!
// =========================================================================

#[test]
fn engine_runtime_20000_ticks_zero_alloc_zero_atomic_rc_and_zero_leak() {
    let src = common::cinch_corpus::source("engine_runtime", "engine_runtime_20000_ticks_zero_alloc_zero_atomic_rc_and_zero_leak");

    build_and_run_leak_checked("steady-state-20k-zero-alloc", src, &[], 0);
}
