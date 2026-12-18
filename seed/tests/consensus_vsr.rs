//! Integration tests for Wave 6 `Consensus.Vsr` (`Consensus.Vsr.Protocol`,
//! `Consensus.Vsr.Replica`, and Formal Model M12 `VsrMachine` in
//! `Consensus.Vsr.Spec`):
//!
//!   1. Stdlib manifest registration (`packages/stdlib/package.toml`), canonical
//!      documentation, exact 64-byte `VsrHeader` POD ABI layout, `#[no-alloc]`
//!      hot-path interface verification, and `#[profile("jpl")]` cleanliness
//!      check on `Consensus.Vsr.Protocol` / core replica helpers.
//!   2. Exhaustive compile-time formal verification of **M12 `VsrMachine`** and
//!      `AbstractReplicatedLog` under `CINCH_MODEL_FAIL_ON_CAPPED=1` via both
//!      `common::drive_with_profile_opts` and `cinch model inspect --json`
//!      (`capped: false`, `0 violations`, `< 5s`).
//!   3. VSR protocol unit & view-change torture suite: 3-node & 5-node normal
//!      replication, `RequestPrepare` gap repair, primary isolation triggering
//!      full view change (`StartViewChange` -> `DoViewChange` -> `StartView`),
//!      uncommitted suffix truncation/override by higher-`normal_view` log,
//!      LRAT-verified CRC32C tamper rejection, and `Store.Wal.Engine` crash
//!      recovery + cluster rejoin.
//!   4. **10,000,000-Tick Deterministic Chaos Simulation (10,000 seeds x 1,000
//!      ticks)** over 3-replica VSR clusters with asymmetric network partitions,
//!      15% packet drop, 15% packet reorder, random primary crashes, and
//!      periodic healing -> asserts 0 Agreement violations, 0 Prefix Stability
//!      violations, 0 View Monotonicity violations, 100% liveness commit
//!      recovery after heal, and `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1`
//!      (`leaked=0`).
//!   5. Steady-state 50,000 `Prepare` / `PrepareOk` / `Commit` replication
//!      cycles asserting `allocs == 0`, `atomic_rc == 0`, and `leaked=0`.
//!
//! Routed through `common::drive_with_profile` / `common::drive_with_profile_opts` /
//! `common::check_interfaces` / `common::build_executable` so the exact same
//! suite runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use cinch::lsp::{parse_json, Json};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

const VSR_PROTOCOL: &str = include_str!("../../packages/stdlib/consensus/vsr/protocol.cinch");
const VSR_REPLICA: &str = include_str!("../../packages/stdlib/consensus/vsr/replica.cinch");
const VSR_SPEC: &str = include_str!("../../packages/stdlib/consensus/vsr/spec.cinch");
const STDLIB_PKG: &str = include_str!("../../packages/stdlib/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-consensus-vsr-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = common::build_executable(&dir, "Main.cinch", &format!("consensus-vsr-{tag}"))
        .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));

    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "1024M")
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
        "{tag}: expected clean leak report (`leaked=0`), got stderr:\n{stderr}"
    );
    (stdout, stderr)
}

// =========================================================================
// 1. Manifest Registration, 64B ABI, Docs, #[no-alloc], & #[profile("jpl")]
// =========================================================================

#[test]
fn consensus_vsr_manifest_abi_no_alloc_and_jpl_cleanliness() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse packages/stdlib/package.toml");
    for (name, rel_path) in [
        ("consensus/vsr/protocol", "consensus/vsr/protocol.cinch"),
        ("consensus/vsr/replica", "consensus/vsr/replica.cinch"),
        ("consensus/vsr/spec", "consensus/vsr/spec.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from packages/stdlib/package.toml modules"));
        assert_eq!(entry.path, rel_path);
    }

    common::assert_documented("Consensus.Vsr.Protocol", VSR_PROTOCOL);
    common::assert_documented("Consensus.Vsr.Replica", VSR_REPLICA);
    common::assert_documented("Consensus.Vsr.Spec", VSR_SPEC);

    // 1. Check exact 64B VsrHeader ABI layout & #[no-alloc] facts via interfaces.
    let dir = common::project(
        "consensus-vsr-abi-no-alloc",
        &[
            ("consensus/vsr/protocol.cinch", VSR_PROTOCOL),
            ("consensus/vsr/replica.cinch", VSR_REPLICA),
            (
                "Main.cinch",
                common::cinch_corpus::source("consensus_vsr", "consensus_vsr_manifest_abi_no_alloc_and_jpl_cleanliness"),
            ),
        ],
    );

    let ifaces = common::check_interfaces(&dir, "Main.cinch")
        .expect("Consensus.Vsr.{Protocol,Replica} must pass interface & #[no-alloc] checks");

    let iface_of = |name: &str| {
        ifaces
            .iter()
            .find(|i| i.module == name)
            .unwrap_or_else(|| panic!("missing interface for {name}"))
    };
    fn layout_of<'a>(
        iface: &'a cinch::interface::Iface,
        name: &str,
    ) -> &'a cinch::interface::AbiLayout {
        iface
            .layouts
            .iter()
            .find(|l| l.name == name)
            .unwrap_or_else(|| panic!("missing layout for {name} in {}", iface.module))
    }
    let assert_no_alloc = |iface: &cinch::interface::Iface, fn_name: &str| {
        let entry = iface
            .assertions
            .iter()
            .find(|a| a.name == fn_name)
            .unwrap_or_else(|| panic!("missing assertion for {}.{}", iface.module, fn_name));
        assert!(
            entry.facts.iter().any(|f| f == "no-alloc"),
            "expected no-alloc fact on {}.{}, got {:?}",
            iface.module,
            fn_name,
            entry.facts
        );
    };

    let proto = iface_of("consensus/vsr/protocol");
    let repl = iface_of("consensus/vsr/replica");
    let main_i = iface_of("Main");

    // Exact 64-byte VsrHeader ABI layout
    assert_eq!(layout_of(proto, "VsrHeader").size, 64);

    for f in [
        "vsr-quorum-size",
        "vsr-f-size",
        "vsr-primary-for-view",
        "vsr-popcount-u32",
        "vsr-replica-bit",
        "vsr-header-make",
        "vsr-header-is-valid",
        "vsr-compute-crc-raw",
        "vsr-encode-msg-raw",
        "vsr-validate-msg-raw",
        "vsr-decode-msg-raw",
    ] {
        assert_no_alloc(proto, f);
    }

    for f in [
        "vsr-replica-reset",
        "vsr-replica-on-client-op",
        "vsr-replica-on-msg",
        "vsr-replica-on-tick",
        "vsr-replica-poll-outbox",
        "vsr-replica-view",
        "vsr-replica-commit-num",
        "vsr-replica-op-num",
    ] {
        assert_no_alloc(repl, f);
    }

    assert_no_alloc(main_i, "probe-protocol");
    assert_no_alloc(main_i, "probe-replica");
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);

    // 2. #[profile("jpl")] cleanliness check: a JPL-profiled module importing
    //    Consensus.Vsr.Protocol and Consensus.Vsr.Replica passes all 10 JPL rules
    //    (0 alloc, bounded recursion, complexity <= 10, lines <= 60, assert-min=2,
    //    no-raw-ptr, no-macros, deny-warnings).
    let jpl_dir = fresh_dir("jpl-profile");
    let jpl_src = common::cinch_corpus::source("consensus_vsr", "layout_of");
    std::fs::write(jpl_dir.join("Main.cinch"), jpl_src).expect("write JPL Main.cinch");
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &jpl_dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("Consensus.Vsr.{Protocol,Replica} must compose cleanly under #[profile(\"jpl\")]");
    let manifest =
        std::fs::read_to_string(jpl_dir.join("build/Main.manifest.json")).expect("read JPL manifest");
    assert!(
        manifest.contains("\"attribute\":\"jpl alloc=none\""),
        "expected JPL safety assertions in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("\"attribute\":\"jpl complexity<=10\""),
        "expected JPL complexity assertion in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("\"attribute\":\"jpl no-raw-ptr\""),
        "expected JPL no-raw-ptr assertion in manifest:\n{manifest}"
    );
    let _ = std::fs::remove_dir_all(&jpl_dir);
}

// =========================================================================
// 2. Formal Model M12 `VsrMachine` + `AbstractReplicatedLog` (< 5s, uncapped)
// =========================================================================

#[test]
fn vsr_machine_m12_formal_model_verifies_uncapped_with_zero_violations() {
    let main_src = common::cinch_corpus::source("consensus_vsr", "vsr_machine_m12_formal_model_verifies_uncapped_with_zero_violations");

    let dir = common::project(
        "vsr-machine-m12-check",
        &[
            ("consensus/vsr/spec.cinch", VSR_SPEC),
            ("Main.cinch", main_src),
        ],
    );

    // 1. Strict uncapped check via driver (works identically on Rust seed & Stage 3).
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
    .expect("M12 VsrMachine strict uncapped check via driver");

    let manifest = std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .expect("read build/Main.manifest.json");
    for expected in [
        "\"contract\":\"vsrSafety\"",
        "\"contract\":\"prefixStability\"",
        "\"contract\":\"viewMonotonic\"",
        "\"contract\":\"quorumNormalStable\"",
        "\"contract\":\"viewChangeConverges\"",
        "\"contract\":\"proposedOpCommits\"",
        "refines VsrMachine AbstractReplicatedLog",
        "0 violations",
    ] {
        assert!(
            manifest.contains(expected),
            "expected {expected} in manifest:\n{manifest}"
        );
    }
    assert!(
        !manifest.contains("CAPPED"),
        "M12 VsrMachine must not be capped:\n{manifest}"
    );

    // 2. CLI `cinch model inspect --json` under `CINCH_MODEL_FAIL_ON_CAPPED=1` (< 5s).
    let bin = env!("CARGO_BIN_EXE_cinch");
    let spec_path = dir.join("consensus/vsr/spec.cinch");
    let spec_str = spec_path.to_string_lossy().to_string();

    let t0 = Instant::now();
    let inspect_out = Command::new(bin)
        .args([
            "model",
            "inspect",
            &spec_str,
            "VsrMachine",
            "--json",
            "--model-fail-on-capped",
        ])
        .env("CINCH_MODEL_FAIL_ON_CAPPED", "1")
        .output()
        .expect("run cinch model inspect VsrMachine --json");
    let elapsed = t0.elapsed();
    assert!(
        inspect_out.status.success(),
        "cinch model inspect VsrMachine failed:\nstderr:\n{}",
        String::from_utf8_lossy(&inspect_out.stderr)
    );

    let json_text = String::from_utf8(inspect_out.stdout).expect("UTF-8 inspect JSON");
    let parsed = parse_json(&json_text).expect("parse VsrMachine inspect JSON");
    let report = match parsed.as_arr() {
        Some(arr) => arr
            .iter()
            .find(|m| m.get("name").and_then(Json::as_str) == Some("VsrMachine"))
            .unwrap_or_else(|| panic!("VsrMachine missing from inspect JSON: {json_text}")),
        None => &parsed,
    };
    assert_eq!(
        report.get("capped"),
        Some(&Json::Bool(false)),
        "VsrMachine must be uncapped: {json_text}"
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
        "M12 VsrMachine verified in {:.3}s: state_count={state_count}, edge_count={edge_count}, diameter={diameter}, capped=false",
        elapsed.as_secs_f64()
    );
    let budget_secs = if cfg!(debug_assertions) { 10.0 } else { 5.0 };
    assert!(
        elapsed.as_secs_f64() < budget_secs,
        "M12 VsrMachine verification exceeded {budget_secs}s budget: {:.3}s",
        elapsed.as_secs_f64()
    );
    assert!(
        state_count >= 50 && state_count < 65536,
        "unexpected VsrMachine state_count={state_count}: {json_text}"
    );
    let contracts = report
        .get("contracts")
        .and_then(Json::as_arr)
        .expect("contracts array");
    assert!(contracts.len() >= 6, "expected >= 6 contracts: {json_text}");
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
// 3. VSR Protocol Unit & View-Change Torture Suite (3-node, 5-node, Repair,
//    Isolation VC, Suffix Truncation, CRC32C Tamper, & WAL Crash Recovery)
// =========================================================================

#[test]
fn consensus_vsr_unit_view_change_torture_tamper_and_wal_recovery() {
    let src = common::cinch_corpus::source("consensus_vsr", "consensus_vsr_unit_view_change_torture_tamper_and_wal_recovery");
    build_and_run_leak_checked("unit-torture-wal", src, 0);
}

// =========================================================================
// 4. 10,000,000-Tick Deterministic Chaos Simulation (10,000 seeds x 1,000 ticks)
// =========================================================================

#[test]
fn consensus_vsr_10m_tick_deterministic_chaos_simulation() {
    let src = common::cinch_corpus::source("consensus_vsr", "consensus_vsr_10m_tick_deterministic_chaos_simulation");

    let t0 = Instant::now();
    let (stdout, _stderr) = build_and_run_leak_checked("chaos-10m-ticks", src, 0);
    let elapsed = t0.elapsed();
    eprintln!(
        "10,000,000-tick VSR chaos simulation completed in {:.2}s: {}",
        elapsed.as_secs_f64(),
        stdout.trim()
    );
    assert!(
        stdout.contains("VSR_10M_CHAOS_OK"),
        "expected VSR_10M_CHAOS_OK in stdout, got:\n{stdout}"
    );
}

// =========================================================================
// 5. Steady-State 50,000 Prepare/PrepareOk/Commit Zero-Alloc Hot Loop
// =========================================================================

#[test]
fn consensus_vsr_50000_cycle_zero_alloc_hot_loop() {
    let src = common::cinch_corpus::source("consensus_vsr", "consensus_vsr_50000_cycle_zero_alloc_hot_loop");
    build_and_run_leak_checked("50000-cycle-zero-alloc", src, 0);
}
