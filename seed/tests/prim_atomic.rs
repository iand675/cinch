//! Integration, `mem_contract` audit, TCB allowlist, and multi-threaded pinned-worker
//! stress tests for `Prim.Atomic` (`seed/prelude/prim/atomic.cinch`).

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode};
use cinch::prim_verify::mem_contract::audit_file_contracts;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Compile a small C fixture to an object file and return its path.
fn c_fixture(name: &str, src: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cinch-prim-atomic-{}-{}", name, std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let c_path = dir.join(format!("{name}.c"));
    let o_path = dir.join(format!("{name}.o"));
    std::fs::write(&c_path, src).expect("write fixture");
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

fn run_project(name: &str, src: &str, objects: &[PathBuf], expected: i32) {
    let dir = std::env::temp_dir().join(format!("cinch-prim-atomic-run-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create project dir");
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let mut opts = DriverOptions::default();
    opts.native_objects = objects.to_vec();
    let res = common::drive_with_profile_opts(
        Mode::Run,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &opts,
    );
    let _ = std::fs::remove_dir_all(&dir);
    match res {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation/run failed: {e}"),
    }
}

#[test]
fn prim_atomic_mem_contract_audit_and_tcb_allowlist_pass() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.parent().expect("repo root");
    let atomic_path = manifest_dir.join("prelude/prim/atomic.cinch");

    // 1. Direct Rust `mem_contract` audit: 0 violations, covering all atomics/fences/raw ops/asm.
    let report = audit_file_contracts(&atomic_path).expect("audit Prim/Atomic.cinch");
    assert!(
        report.violations.is_empty(),
        "Prim.Atomic must have 0 mem_contract violations, got: {:?}",
        report.violations
    );
    assert!(
        report.atomic_ops_checked >= 14,
        "expected >= 14 atomic/fence ops checked, got {}",
        report.atomic_ops_checked
    );
    assert!(
        report.memory_ops_checked >= 10,
        "expected >= 10 raw memory ops checked, got {}",
        report.memory_ops_checked
    );
    assert!(
        report.inline_asm_checked >= 6,
        "expected >= 6 inline asm hints (pause/yield/prefetch) checked, got {}",
        report.inline_asm_checked
    );

    // 2. CLI `cinch verify-prims --audit-unsafe seed/prelude/prim/atomic.cinch` exits 0.
    let cinch_bin = env!("CARGO_BIN_EXE_cinch");
    let cli_out = Command::new(cinch_bin)
        .arg("verify-prims")
        .arg("--audit-unsafe")
        .arg(&atomic_path)
        .output()
        .expect("run cinch verify-prims --audit-unsafe");
    assert!(
        cli_out.status.success(),
        "cinch verify-prims --audit-unsafe failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&cli_out.stdout),
        String::from_utf8_lossy(&cli_out.stderr)
    );

    // 3. Check a real build manifest's `Prim.Atomic` prim entries against `tcb_allowlist.json`.
    let tmp = std::env::temp_dir().join(format!("cinch_prim_atomic_tcb_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("create temp project");
    std::fs::write(
        tmp.join("Main.cinch"),
        common::cinch_corpus::source("prim_atomic", "prim_atomic_mem_contract_audit_and_tcb_allowlist_pass"),
    )
    .expect("write Main.cinch");

    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &tmp,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("check program importing Prim.Atomic");

    let manifest_path = tmp.join("build/Main.manifest.json");
    let manifest_val: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&manifest_path).expect("read Main.manifest.json"),
    )
    .expect("parse Main.manifest.json");
    let atomic_prims: Vec<serde_json::Value> = manifest_val
        .get("prims")
        .and_then(|v| v.as_array())
        .expect("manifest prims array")
        .iter()
        .filter(|p| p.get("module").and_then(|m| m.as_str()) == Some("Prim.Atomic"))
        .cloned()
        .collect();
    assert!(
        atomic_prims.len() >= 25,
        "expected >= 25 Prim.Atomic prims in manifest, got {}",
        atomic_prims.len()
    );
    let filtered_manifest = tmp.join("PrimAtomic.manifest.json");
    std::fs::write(
        &filtered_manifest,
        serde_json::to_string_pretty(&serde_json::json!({
            "entry": "Main",
            "prims": atomic_prims,
        }))
        .unwrap(),
    )
    .expect("write PrimAtomic.manifest.json");

    let allowlist_bin = {
        let bin = repo_root.join("tools/cinch-gates-bench/target/release/cinch-tcb-allowlist");
        if !bin.is_file() {
            let st = Command::new("cargo")
                .args(["build", "--release", "--offline", "--quiet", "--manifest-path"])
                .arg(repo_root.join("tools/cinch-gates-bench/Cargo.toml"))
                .args(["--bin", "cinch-tcb-allowlist"])
                .status()
                .expect("build cinch-tcb-allowlist");
            assert!(st.success(), "failed to build cinch-tcb-allowlist");
        }
        bin
    };
    let tcb_out = Command::new(&allowlist_bin)
        .arg("--strict-jpl")
        .arg(&filtered_manifest)
        .output()
        .expect("run cinch-tcb-allowlist");
    assert!(
        tcb_out.status.success(),
        "tcb_allowlist check failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&tcb_out.stdout),
        String::from_utf8_lossy(&tcb_out.stderr)
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn prim_atomic_dma_scalar_ops_fences_raw_access_and_u64_wrappers() {
    let src = common::cinch_corpus::source("prim_atomic", "prim_atomic_dma_scalar_ops_fences_raw_access_and_u64_wrappers");
    run_project("dma-scalar-and-raw", src, &[], 0);
}

#[test]
fn prim_atomic_pinned_workers_fetch_add_and_spsc_ping_pong() {
    // Static immortal closure bridge for `cinch_engine_spawn_pinned`, matching
    // `seed/tests/engine_rt_worker.rs` and `seed/runtime/src/task.rs`.
    let bridge = c_fixture(
        "prim_atomic_worker_bridge",
        r#"
#include <stdint.h>

extern int64_t worker_inc_counter(int64_t dma_page);
extern int64_t worker_spsc_producer(int64_t dma_page);
extern int64_t worker_spsc_consumer(int64_t dma_page);

typedef struct {
    uint64_t header;
    int64_t code;
    int64_t arity;
    int64_t nfilled;
} CinchStaticClosure;

/* KIND_CLOSURE = 2, bits 35..40 (`block_kinds.rs`: RC_BITS = 35); rc = 0 (RC_IMMORTAL). */
#define IMMORTAL_CLOSURE_HEADER ((uint64_t)2ULL << 35)

static int64_t stub_inc_counter(int64_t self, int64_t argc, int64_t *argv) {
    (void)self;
    (void)argc;
    return worker_inc_counter(argv[0]);
}

static int64_t stub_spsc_producer(int64_t self, int64_t argc, int64_t *argv) {
    (void)self;
    (void)argc;
    return worker_spsc_producer(argv[0]);
}

static int64_t stub_spsc_consumer(int64_t self, int64_t argc, int64_t *argv) {
    (void)self;
    (void)argc;
    return worker_spsc_consumer(argv[0]);
}

static CinchStaticClosure clo_inc;
static CinchStaticClosure clo_prod;
static CinchStaticClosure clo_cons;

int64_t atomic_get_inc_closure(void) {
    clo_inc.header = IMMORTAL_CLOSURE_HEADER;
    clo_inc.code = (int64_t)(uintptr_t)stub_inc_counter;
    clo_inc.arity = 1;
    clo_inc.nfilled = 0;
    return (int64_t)(uintptr_t)&clo_inc.code;
}

int64_t atomic_get_prod_closure(void) {
    clo_prod.header = IMMORTAL_CLOSURE_HEADER;
    clo_prod.code = (int64_t)(uintptr_t)stub_spsc_producer;
    clo_prod.arity = 1;
    clo_prod.nfilled = 0;
    return (int64_t)(uintptr_t)&clo_prod.code;
}

int64_t atomic_get_cons_closure(void) {
    clo_cons.header = IMMORTAL_CLOSURE_HEADER;
    clo_cons.code = (int64_t)(uintptr_t)stub_spsc_consumer;
    clo_cons.arity = 1;
    clo_cons.nfilled = 0;
    return (int64_t)(uintptr_t)&clo_cons.code;
}
"#,
    );

    let src = common::cinch_corpus::source("prim_atomic", "prim_atomic_pinned_workers_fetch_add_and_spsc_ping_pong");
    run_project("pinned-workers", src, &[bridge], 0);
}
