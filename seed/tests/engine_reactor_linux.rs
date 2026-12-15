//! Integration, formal-verification (M3 `ReactorBufMachine`), Property 1,000-trial
//! simulation, cross-target Linux x86_64/aarch64 LLVM IR + `clang -O2 -c`
//! assembly, and live host-OS DMA ring/SQE/CQE/cmsg/BPF bytecode tests for
//! `Engine.Reactor.Linux` and `Engine.Reactor.Spec`.
//!
//! Routed through `common::project`, `common::drive_with_profile`,
//! `common::drive_with_profile_opts`, and `common::build_executable` so the
//! exact same suite runs against both the Rust seed and Stage 3 compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{target_profile, DriverOptions, Mode, Package};
use std::path::Path;
use std::process::Command;

const STDLIB_PKG: &str = include_str!("../prelude/package.toml");
const ENGINE_REACTOR_SPEC: &str = include_str!("../prelude/engine/reactor/spec.cinch");
const ENGINE_REACTOR_LINUX: &str = include_str!("../prelude/engine/reactor/linux.cinch");
const ENGINE_MEM_DMA: &str = include_str!("../prelude/engine/mem/dma-pool.cinch");
const ENGINE_TYPES: &str = include_str!("../prelude/engine/types.cinch");
const PRIM_ATOMIC: &str = include_str!("../prelude/prim/atomic.cinch");
const PRIM_SYS_IO_LINUX: &str = include_str!("../prelude/prim/sys/io/linux.cinch");
const DATA_FINITE: &str = include_str!("../prelude/data/finite.cinch");
const EFFECT_TEST_PROPERTY: &str = include_str!("../prelude/effect/test/property.cinch");

fn profile_for(triple: &str) -> TargetProfile {
    target_profile(&DriverOptions {
        target: Some(triple.to_string()),
        ..DriverOptions::default()
    })
    .unwrap_or_else(|e| panic!("target profile {triple}: {e}"))
}

fn run_leak_checked(tag: &str, files: &[(&str, &str)], expected_code: i32) {
    let dir = common::project(tag, files);
    let exe = common::build_executable(&dir, "Main.cinch", &format!("reactor-linux-{tag}"))
        .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "64M")
        .output()
        .expect("run built binary");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    common::cleanup(&dir);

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
}

// =========================================================================
// 1. Stdlib package manifest registration
// =========================================================================

#[test]
fn engine_reactor_linux_and_spec_registered_in_stdlib_manifest() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, rel_path) in [
        ("Engine.Reactor.Linux", "Engine/Reactor/Linux.cinch"),
        ("Engine.Reactor.Spec", "Engine/Reactor/Spec.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, rel_path);
    }

    // Verify direct stdlib resolution through seed/prelude/package.toml (without copying modules).
    let dir = common::project(
        "reactor-linux-stdlib-resolve",
        &[(
            "Main.cinch",
            common::cinch_corpus::source("engine_reactor_linux", "engine_reactor_linux_and_spec_registered_in_stdlib_manifest"),
        )],
    );
    let mut strict_opts = DriverOptions::default();
    strict_opts.model_fail_on_capped = true;
    let code = common::drive_with_profile_opts(
        Mode::Run,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &strict_opts,
    )
    .expect("direct stdlib import of Engine.Reactor.Linux + Engine.Reactor.Spec must pass");
    common::cleanup(&dir);
    assert_eq!(code, 0);
}

// =========================================================================
// 2. Formal Model M3 (`ReactorBufMachine`): capped=false, 0 violations under
//    CINCH_MODEL_FAIL_ON_CAPPED=1
// =========================================================================

#[test]
fn formal_model_m3_reactor_buf_machine_verifies_uncapped_zero_violations() {
    let main_src = common::cinch_corpus::source("engine_reactor_linux", "formal_model_m3_reactor_buf_machine_verifies_uncapped_zero_violations");
    let dir = common::project(
        "m3-reactor-buf-spec",
        &[
            ("engine/reactor/spec.cinch", ENGINE_REACTOR_SPEC),
            ("Main.cinch", main_src),
        ],
    );

    // 1. Strict driver check (`model_fail_on_capped = true`, works on Rust seed & Stage 3).
    let mut opts = DriverOptions::default();
    opts.model_fail_on_capped = true;
    common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &opts,
    )
    .expect("M3 ReactorBufMachine must verify cleanly with model_fail_on_capped=true");

    let manifest = std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .expect("read build/Main.manifest.json");
    for needle in [
        "\"contract\":\"zeroUseAfterFree\"",
        "\"contract\":\"reactorBufDeadlockFree\"",
        "\"contract\":\"zeroKernelStuck\"",
        "\"contract\":\"zeroBufferLeaks\"",
        "refines ReactorBufMachine AbstractLinearPool",
        "measure strictly decreasing",
        "0 violations",
    ] {
        assert!(
            manifest.contains(needle),
            "expected manifest to contain {needle:?}, got:\n{manifest}"
        );
    }
    assert!(
        !manifest.contains("[CAPPED") && !manifest.contains("capped: true"),
        "M3 ReactorBufMachine must not be capped; manifest:\n{manifest}"
    );

    // 2. Direct CLI `cinch model inspect` with `CINCH_MODEL_FAIL_ON_CAPPED=1` on prelude Spec.
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let spec_path = manifest_dir.join("prelude/engine/reactor/spec.cinch");
    let spec_str = spec_path.to_string_lossy().into_owned();
    let cinch_bin = env!("CARGO_BIN_EXE_cinch");

    let inspect_out = Command::new(cinch_bin)
        .args(["model", "inspect", &spec_str, "ReactorBufMachine", "--json"])
        .env("CINCH_MODEL_FAIL_ON_CAPPED", "1")
        .output()
        .expect("run cinch model inspect ReactorBufMachine");
    let stdout = String::from_utf8_lossy(&inspect_out.stdout);
    let stderr = String::from_utf8_lossy(&inspect_out.stderr);
    assert!(
        inspect_out.status.success(),
        "M3 ReactorBufMachine failed under CINCH_MODEL_FAIL_ON_CAPPED=1:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );

    let json: serde_json::Value =
        serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("invalid JSON: {e}\n{stdout}"));
    let m3 = match json.as_array() {
        Some(arr) => arr
            .iter()
            .find(|m| m.get("name").and_then(|v| v.as_str()) == Some("ReactorBufMachine"))
            .unwrap_or_else(|| panic!("ReactorBufMachine missing from JSON:\n{stdout}")),
        None => &json,
    };

    let capped = m3.get("capped").and_then(|v| v.as_bool()).expect("capped bool");
    let states = m3.get("state_count").and_then(|v| v.as_u64()).expect("state_count");
    let edges = m3.get("edge_count").and_then(|v| v.as_u64()).expect("edge_count");
    let deadlocks = m3.get("deadlocks").and_then(|v| v.as_array()).expect("deadlocks");
    assert!(!capped, "M3 ReactorBufMachine MUST have capped=false:\n{stdout}");
    assert!(deadlocks.is_empty(), "M3 ReactorBufMachine MUST have 0 deadlocks: {deadlocks:?}");
    assert_eq!(states, 125, "3 buffers x 5 states = 125 exact reachable states:\n{stdout}");

    let contracts = m3.get("contracts").and_then(|v| v.as_array()).expect("contracts");
    assert!(contracts.len() >= 4, "expected >= 4 verified contracts, got {contracts:?}");
    for c in contracts {
        assert_eq!(
            c.get("passed").and_then(|v| v.as_bool()),
            Some(true),
            "M3 contract failed: {c:?}"
        );
    }

    let refinements = m3.get("refinements").and_then(|v| v.as_array()).expect("refinements");
    let m3_ref = refinements
        .iter()
        .find(|r| {
            r.get("concrete").and_then(|v| v.as_str()) == Some("ReactorBufMachine")
                && r.get("abstract").and_then(|v| v.as_str()) == Some("AbstractLinearPool")
        })
        .unwrap_or_else(|| panic!("missing ReactorBufMachine refines AbstractLinearPool:\n{stdout}"));
    assert_eq!(m3_ref.get("passed").and_then(|v| v.as_bool()), Some(true));
    assert_eq!(m3_ref.get("has_measure").and_then(|v| v.as_bool()), Some(true));

    eprintln!(
        "[M3 ReactorBufMachine] states={states} edges={edges} capped={capped} contracts={} refinement=PASS",
        contracts.len()
    );

    common::cleanup(&dir);
}

// =========================================================================
// 3. Effect.Test.Property 1,000-trial simulation over M3 actions (leaked=0)
// =========================================================================

#[test]
fn property_1000_trial_simulation_over_m3_reactor_buf_actions() {
    let main_src = common::cinch_corpus::source("engine_reactor_linux", "property_1000_trial_simulation_over_m3_reactor_buf_actions");

    run_leak_checked(
        "m3-prop-1000",
        &[
            ("data/finite.cinch", DATA_FINITE),
            ("effect/test/property.cinch", EFFECT_TEST_PROPERTY),
            ("engine/reactor/spec.cinch", ENGINE_REACTOR_SPEC),
            ("Main.cinch", main_src),
        ],
        0,
    );
}

// =========================================================================
// 4. Cross-target check + LLVM IR emission + `clang -O2 -c` assembly for
//    BOTH `x86_64-unknown-linux-gnu` AND `aarch64-unknown-linux-gnu`
// =========================================================================

#[test]
fn cross_target_linux_x86_64_and_aarch64_emit_ir_and_assemble_o2() {
    let linux_main = common::cinch_corpus::source("engine_reactor_linux", "cross_target_linux_x86_64_and_aarch64_emit_ir_and_assemble_o2");

    let clang = std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".to_string());

    for (triple, expected_asm, expected_setup_nr, expected_enter_nr, expected_reg_nr) in [
        (
            "x86_64-unknown-linux-gnu",
            "syscall",
            "mov rax, 425",
            "mov rax, 426",
            "mov rax, 427",
        ),
        (
            "aarch64-unknown-linux-gnu",
            "svc #0",
            "mov x8, #425",
            "mov x8, #426",
            "mov x8, #427",
        ),
    ] {
        let lp = profile_for(triple);
        let dir = common::project(
            &format!("reactor-linux-emit-{triple}"),
            &[
                ("prim/atomic.cinch", PRIM_ATOMIC),
                ("prim/sys/io/linux.cinch", PRIM_SYS_IO_LINUX),
                ("engine/types.cinch", ENGINE_TYPES),
                ("engine/mem/dma-pool.cinch", ENGINE_MEM_DMA),
                ("engine/reactor/linux.cinch", ENGINE_REACTOR_LINUX),
                ("Main.cinch", linux_main),
            ],
        );

        let ll = dir.join("reactor_linux.ll");
        common::drive_with_profile(
            Mode::EmitIr,
            StageMode::Refresh,
            &dir,
            "Main.cinch",
            Some(ll.clone()),
            &lp,
        )
        .unwrap_or_else(|e| panic!("{triple}: EmitIr failed:\n{e}"));

        let ir = std::fs::read_to_string(&ll).expect("read emitted LLVM IR");
        assert!(ir.contains(expected_asm), "{triple}: IR missing `{expected_asm}`");
        assert!(ir.contains(expected_setup_nr), "{triple}: IR missing `{expected_setup_nr}`");
        assert!(ir.contains(expected_enter_nr), "{triple}: IR missing `{expected_enter_nr}`");
        assert!(ir.contains(expected_reg_nr), "{triple}: IR missing `{expected_reg_nr}`");

        let obj = dir.join("reactor_linux.o");
        let asm = Command::new(&clang)
            .arg("-O2")
            .arg("-c")
            .arg(format!("--target={triple}"))
            .arg(&ll)
            .arg("-o")
            .arg(&obj)
            .output()
            .expect("run clang -O2 -c");
        assert!(
            asm.status.success(),
            "{triple}: clang -O2 -c failed:\n{}",
            String::from_utf8_lossy(&asm.stderr)
        );
        let obj_size = std::fs::metadata(&obj).expect("stat .o").len();
        assert!(obj_size > 1000, "{triple}: expected non-empty object file, got {obj_size} bytes");
        eprintln!("[Linux cross-assemble] target={triple} opt=-O2 obj_bytes={obj_size} PASS");

        common::cleanup(&dir);
    }
}

// =========================================================================
// 5. Live host-OS DMA verification:
//    - Exact 64B SQE & 16B CQE byte layouts (`linux-write-sqe-slot` / `linux-read-cqe-slot`)
//    - All 14 SQE prep builders + generic `linux-reactor-submit-sqe` + ring wraparound + reap
//    - UDP GSO (`UDP_SEGMENT`), `SO_TXTIME`, `UDP_GRO` cmsg + `msghdr` + `sockaddr_in` + `timespec`
//    - `linux-build-quic-cid-bpf` bytecode verification + classic BPF VM simulation
//    - Zero-alloc steady-state loop (`allocs=0`, `atomic_rc=0`) + `leaked=0`
// =========================================================================

#[test]
fn native_host_sqe_cqe_cmsg_bpf_and_zero_alloc_ring_verification() {
    let main_src = common::cinch_corpus::source("engine_reactor_linux", "native_host_sqe_cqe_cmsg_bpf_and_zero_alloc_ring_verification");

    run_leak_checked(
        "host-dma-sqe-cqe-bpf",
        &[
            ("prim/atomic.cinch", PRIM_ATOMIC),
            ("prim/sys/io/linux.cinch", PRIM_SYS_IO_LINUX),
            ("engine/types.cinch", ENGINE_TYPES),
            ("engine/mem/dma-pool.cinch", ENGINE_MEM_DMA),
            ("engine/reactor/linux.cinch", ENGINE_REACTOR_LINUX),
            ("Main.cinch", main_src),
        ],
        0,
    );
}
