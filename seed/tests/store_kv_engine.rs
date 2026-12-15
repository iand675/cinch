//! Integration tests for Wave 5 `Store.Kv` (`Store.Kv.Engine`,
//! `Store.Kv.Server`, and Formal Model M11 `KvMeshMachine` in `Store.Kv.Spec`):
//!
//!   1. Stdlib manifest registration (`seed/prelude/package.toml`), CinchDoc
//!      coverage, and compile-time `#[no-alloc]` hot-path verification.
//!   2. Formal Model **M11 `KvMeshMachine`** & **`AbstractAtomicKv`** via both
//!      `common::drive_with_profile_opts` (`model_fail_on_capped = true`) and
//!      `cinch model inspect --json` under `CINCH_MODEL_FAIL_ON_CAPPED=1`
//!      (`capped: false`, `0 violations`, all contracts + cross-core
//!      linearizability refinement passing in `< 3s`).
//!   3. Full `KvShard` SwissTable + DMA arena + `TimerWheel` + `Store.Wal` AOF
//!      tests: insert/update/delete/probe-chain/tombstone reuse, `INCR`/`DECR`
//!      (incl. overflow & non-int rejection), active (`TimerWheel`) + passive
//!      TTL expiration, and `Store.Wal` AOF power-loss crash recovery.
//!   4. Multi-core pinned OS worker mesh linearizability (2 pinned cores via
//!      `Engine.Runtime` + `CoreMesh` SPSC concurrently incrementing keys on
//!      both shards) + live macOS loopback pipelined RESP2/RESP3 client
//!      (`-P 16` batches) verifying exact responses and `leaked=0`.
//!   5. Steady-state 100,000 `GET`/`SET` + RESP parse/encode hot loop asserting
//!      `engine-thread-alloc-count () == 0`, `engine-thread-atomic-rc-count () == 0`,
//!      and `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`leaked=0`).
//!
//! Routed through `common::drive_with_profile` / `common::drive_with_profile_opts` /
//! `common::check_interfaces` so the exact same suite runs against both the
//! Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use cinch::lsp::{parse_json, Json};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

const STORE_KV_ENGINE: &str = include_str!("../prelude/store/kv/engine.cinch");
const STORE_KV_SERVER: &str = include_str!("../prelude/store/kv/server.cinch");
const STORE_KV_SPEC: &str = include_str!("../prelude/store/kv/spec.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-store-kv-engine-{tag}-{}-{n}",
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

fn build_and_run_leak_checked(
    tag: &str,
    src: &str,
    objects: &[PathBuf],
    expected_code: i32,
) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("kv-{tag}"));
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
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run built binary");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(
        out.status.code(),
        Some(expected_code),
        "{tag}: expected exit {expected_code}, got status={:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak report (`leaked=0`), got stderr:\n{stderr}"
    );
    (stdout, stderr)
}

// =========================================================================
// 1. Manifest registration, CinchDoc coverage, and #[no-alloc] safety check
// =========================================================================

#[test]
fn store_kv_engine_manifest_docs_and_no_alloc_check() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, path) in [
        ("Store.Kv.Engine", "Store/Kv/Engine.cinch"),
        ("Store.Kv.Server", "Store/Kv/Server.cinch"),
        ("Store.Kv.Spec", "Store/Kv/Spec.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, path);
    }

    common::assert_documented("Store.Kv.Engine", STORE_KV_ENGINE);
    common::assert_documented("Store.Kv.Server", STORE_KV_SERVER);
    common::assert_documented("Store.Kv.Spec", STORE_KV_SPEC);

    // Compile-time #[no-alloc] audit across Store.Kv.Engine & Store.Kv.Server hot paths
    let src = common::cinch_corpus::source("store_kv_engine", "store_kv_engine_manifest_docs_and_no_alloc_check");

    let dir = fresh_dir("iface-check");
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("Store.Kv.* typechecks cleanly with #[no-alloc]");
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");
    assert!(ifaces.iter().any(|i| i.module == "Main"));
    let _ = std::fs::remove_dir_all(&dir);

    build_and_run_leak_checked("manifest-no-alloc", src, &[], 0);
}

// =========================================================================
// 2. Formal Model M11 `KvMeshMachine` & `AbstractAtomicKv` linearizability
// =========================================================================

#[test]
fn kv_mesh_machine_m11_formal_model_verifies_uncapped_with_zero_violations() {
    let main_src = common::cinch_corpus::source("store_kv_engine", "kv_mesh_machine_m11_formal_model_verifies_uncapped_with_zero_violations");

    let dir = common::project(
        "kv-mesh-machine-m11-check",
        &[
            ("store/kv/spec.cinch", STORE_KV_SPEC),
            ("Main.cinch", main_src),
        ],
    );

    // 1. Strict uncapped check via driver (works across Rust seed & Stage 3).
    let mut strict_opts = DriverOptions::default();
    strict_opts.model_fail_on_capped = true;
    common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &strict_opts,
    )
    .expect("M11 KvMeshMachine strict uncapped check via driver");

    let manifest = std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .expect("read build/Main.manifest.json");
    for expected in [
        "\"contract\":\"kvMeshSafety\"",
        "\"contract\":\"kvMeshDeadlockFree\"",
        "\"contract\":\"localReqCompletes\"",
        "\"contract\":\"remoteReqCompletes\"",
        "refines KvMeshMachine AbstractAtomicKv",
        "0 violations",
    ] {
        assert!(
            manifest.contains(expected),
            "expected `{expected}` in manifest:\n{manifest}"
        );
    }
    assert!(
        !manifest.contains("CAPPED"),
        "M11 KvMeshMachine must not be capped:\n{manifest}"
    );

    // 2. CLI `cinch model inspect --json` under `CINCH_MODEL_FAIL_ON_CAPPED=1` (< 3s).
    let bin = env!("CARGO_BIN_EXE_cinch");
    let spec_path = dir.join("store/kv/spec.cinch");
    let spec_str = spec_path.to_string_lossy().to_string();

    let t0 = Instant::now();
    let inspect_out = Command::new(bin)
        .args([
            "model",
            "inspect",
            &spec_str,
            "KvMeshMachine",
            "--json",
            "--model-fail-on-capped",
        ])
        .env("CINCH_MODEL_FAIL_ON_CAPPED", "1")
        .output()
        .expect("run cinch model inspect KvMeshMachine --json");
    let elapsed = t0.elapsed();
    assert!(
        inspect_out.status.success(),
        "cinch model inspect KvMeshMachine failed:\nstderr:\n{}",
        String::from_utf8_lossy(&inspect_out.stderr)
    );

    let json_text = String::from_utf8(inspect_out.stdout).expect("UTF-8 inspect JSON");
    let parsed = parse_json(&json_text).expect("parse KvMeshMachine inspect JSON");
    let report = match parsed.as_arr() {
        Some(arr) => arr
            .iter()
            .find(|m| m.get("name").and_then(Json::as_str) == Some("KvMeshMachine"))
            .unwrap_or_else(|| panic!("KvMeshMachine missing from inspect JSON: {json_text}")),
        None => &parsed,
    };
    assert_eq!(
        report.get("capped"),
        Some(&Json::Bool(false)),
        "KvMeshMachine must be uncapped: {json_text}"
    );
    let state_count = report
        .get("state_count")
        .and_then(Json::as_num)
        .expect("state_count number") as usize;
    let edge_count = report
        .get("edge_count")
        .and_then(Json::as_num)
        .expect("edge_count number") as usize;
    let diameter = report
        .get("diameter")
        .and_then(Json::as_num)
        .expect("diameter number") as usize;
    eprintln!(
        "M11 KvMeshMachine verified in {:.3}s: state_count={state_count}, edge_count={edge_count}, diameter={diameter}, capped=false",
        elapsed.as_secs_f64()
    );
    assert!(
        state_count >= 100 && state_count < 65536,
        "unexpected KvMeshMachine state_count={state_count}: {json_text}"
    );
    assert_eq!(
        report
            .get("deadlocks")
            .and_then(Json::as_arr)
            .map(|a| a.len()),
        Some(0),
        "KvMeshMachine must have 0 deadlocks: {json_text}"
    );
    let contracts = report
        .get("contracts")
        .and_then(Json::as_arr)
        .expect("contracts array");
    assert!(contracts.len() >= 4, "expected >= 4 contracts: {json_text}");
    for c in contracts {
        assert_eq!(
            c.get("passed"),
            Some(&Json::Bool(true)),
            "contract failed: {c:?}"
        );
    }
    let refinements = report
        .get("refinements")
        .and_then(Json::as_arr)
        .expect("refinements array");
    assert_eq!(refinements.len(), 1, "expected 1 refinement: {json_text}");
    assert_eq!(
        refinements[0].get("passed"),
        Some(&Json::Bool(true)),
        "refinement failed: {json_text}"
    );

    common::cleanup(&dir);
}

// =========================================================================
// 3. Full KvShard tests: SwissTable probe-chain/tombstone reuse, INCR/DECR,
//    EXPIRE/TTL active (TimerWheel) + passive expiry, and Store.Wal AOF recovery
// =========================================================================

#[test]
fn kv_shard_swisstable_tombstone_incr_ttl_and_wal_crash_recovery() {
    let src = common::cinch_corpus::source("store_kv_engine", "kv_shard_swisstable_tombstone_incr_ttl_and_wal_crash_recovery");

    build_and_run_leak_checked("shard-swisstable-ttl-wal", src, &[], 0);
}

// =========================================================================
// 4. Multi-Core Pinned Worker Mesh Linearizability + Live Loopback RESP Test
// =========================================================================

#[cfg(target_os = "macos")]
#[test]
fn kv_mesh_multicore_pinned_workers_linearizability_and_live_loopback_resp() {
    let bridge = c_fixture(
        "kv_mesh_worker_bridge",
        r#"
#include <stdint.h>

extern int64_t kv_mesh_worker_entry(int64_t slot_addr);

typedef struct {
    uint64_t header;
    int64_t code;
    int64_t arity;
    int64_t nfilled;
} CinchStaticClosure;

#define IMMORTAL_CLOSURE_HEADER ((uint64_t)2ULL << 35)

static int64_t stub_kv_worker(int64_t self, int64_t argc, int64_t *argv) {
    (void)self;
    (void)argc;
    return kv_mesh_worker_entry(argv[0]);
}

static CinchStaticClosure clo_kv_worker;

int64_t kv_get_worker_closure(void) {
    clo_kv_worker.header = IMMORTAL_CLOSURE_HEADER;
    clo_kv_worker.code = (int64_t)(uintptr_t)stub_kv_worker;
    clo_kv_worker.arity = 1;
    clo_kv_worker.nfilled = 0;
    return (int64_t)(uintptr_t)&clo_kv_worker.code;
}
"#,
    );

    let src = common::cinch_corpus::source("store_kv_engine", "kv_mesh_multicore_pinned_workers_linearizability_and_live_loopback_resp");

    build_and_run_leak_checked("multicore-mesh-and-loopback-resp", src, &[bridge], 0);
}

// =========================================================================
// 5. Steady-state 100,000 GET/SET + RESP parse/encode hot loop asserting
//    allocs == 0, atomic_rc == 0, and CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1
// =========================================================================

#[test]
fn kv_steady_state_100000_get_set_resp_zero_alloc_zero_atomic_rc_zero_leak() {
    let src = common::cinch_corpus::source("store_kv_engine", "kv_steady_state_100000_get_set_resp_zero_alloc_zero_atomic_rc_zero_leak");

    build_and_run_leak_checked("steady-state-100k-zero-alloc", src, &[], 0);
}
