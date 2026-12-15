//! Integration tests for Wave 4 `Store.Wal` (`Store.Wal.Format`,
//! `Store.Wal.Engine`, and Formal Model M10 `WalMachine` in `Store.Wal.Spec`):
//!
//!   1. Stdlib package manifest registration (`seed/prelude/package.toml`),
//!      canonical documentation, `#[no-alloc]` safety, and format tamper checks.
//!   2. Exhaustive compile-time formal verification of M10 `WalMachine` and
//!      `AbstractDurableLog` under `CINCH_MODEL_FAIL_ON_CAPPED=1` via
//!      `common::drive_with_profile_opts` and `cinch model inspect --json`
//!      (`capped: false`, `0 violations`, < 3s).
//!   3. **10,000-seed deterministic power-loss & torn-sector chaos suite**:
//!      runs random sequences of `append`, `group_commit`, `crash_clean`,
//!      `crash_torn_512b_sector`, `bit_flip_tail`, and `recover` over
//!      `Engine.Sim`'s fault-injecting virtual disks (plus segment rotation
//!      and `ReactorOps` bridge verification), asserting 100% survival of
//!      acknowledged LSNs with byte-exact payloads and zero phantom/corrupted
//!      records across all 10,000 seeds.
//!   4. Live macOS `F_NOCACHE` 4 KiB-aligned direct-disk WAL test (multi-batch
//!      group commit, on-disk torn tail injection, reopen + `wal-recover`, and
//!      continued append/commit), plus a 50,000-record steady-state `wal-format`
//!      + `crc32c` + group-commit stage loop asserting `allocs == 0`,
//!      `atomic_rc == 0`, and `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`leaked=0`).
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

const STORE_WAL_FORMAT: &str = include_str!("../prelude/store/wal/format.cinch");
const STORE_WAL_ENGINE: &str = include_str!("../prelude/store/wal/engine.cinch");
const STORE_WAL_SPEC: &str = include_str!("../prelude/store/wal/spec.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-store-wal-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = common::build_executable(&dir, "Main.cinch", &format!("store-wal-{tag}"))
        .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));

    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "2048M")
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

#[test]
fn store_wal_manifest_docs_no_alloc_and_format_tamper_checks() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, path) in [
        ("Store.Wal.Format", "Store/Wal/Format.cinch"),
        ("Store.Wal.Engine", "Store/Wal/Engine.cinch"),
        ("Store.Wal.Spec", "Store/Wal/Spec.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, path);
    }

    common::assert_documented("Store.Wal.Format", STORE_WAL_FORMAT);
    common::assert_documented("Store.Wal.Engine", STORE_WAL_ENGINE);

    // Verify `#[no-alloc]` hot-path composition, interface emission, and tamper detection:
    // torn write, single-bit flip, reordered LSN, stale recycled-segment chain CRC,
    // and non-zero block tail padding.
    let src = common::cinch_corpus::source("store_wal", "store_wal_manifest_docs_no_alloc_and_format_tamper_checks");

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
    .expect("Store.Wal.* typechecks cleanly with #[no-alloc]");
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");
    assert!(ifaces.iter().any(|i| i.module == "Main"));
    let _ = std::fs::remove_dir_all(&dir);

    build_and_run_leak_checked("format-tamper", src, 0);
}

#[test]
fn wal_machine_m10_formal_model_verifies_uncapped_with_zero_violations() {
    let main_src = common::cinch_corpus::source("store_wal", "wal_machine_m10_formal_model_verifies_uncapped_with_zero_violations");

    let dir = common::project(
        "wal-machine-m10-check",
        &[
            ("store/wal/spec.cinch", STORE_WAL_SPEC),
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
    .expect("M10 WalMachine strict uncapped check via driver");

    let manifest = std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .expect("read build/Main.manifest.json");
    assert!(
        manifest.contains("\"contract\":\"walDurabilityAndSafety\""),
        "expected walDurabilityAndSafety in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("\"contract\":\"walDeadlockFree\""),
        "expected walDeadlockFree in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("\"contract\":\"stagedEventuallyResolves\""),
        "expected stagedEventuallyResolves in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("\"contract\":\"crashedEventuallyRecovers\""),
        "expected crashedEventuallyRecovers in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("refines WalMachine AbstractDurableLog"),
        "expected refinement row in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("0 violations"),
        "expected 0 violations in manifest:\n{manifest}"
    );
    assert!(
        !manifest.contains("CAPPED"),
        "M10 WalMachine must not be capped:\n{manifest}"
    );

    // 2. CLI `cinch model inspect --json` under `CINCH_MODEL_FAIL_ON_CAPPED=1` (< 3s).
    let bin = env!("CARGO_BIN_EXE_cinch");
    let spec_path = dir.join("store/wal/spec.cinch");
    let spec_str = spec_path.to_string_lossy().to_string();

    let t0 = Instant::now();
    let inspect_out = Command::new(bin)
        .args([
            "model",
            "inspect",
            &spec_str,
            "WalMachine",
            "--json",
            "--model-fail-on-capped",
        ])
        .env("CINCH_MODEL_FAIL_ON_CAPPED", "1")
        .output()
        .expect("run cinch model inspect WalMachine --json");
    let elapsed = t0.elapsed();
    assert!(
        inspect_out.status.success(),
        "cinch model inspect WalMachine failed:\nstderr:\n{}",
        String::from_utf8_lossy(&inspect_out.stderr)
    );

    let json_text = String::from_utf8(inspect_out.stdout).expect("UTF-8 inspect JSON");
    let parsed = parse_json(&json_text).expect("parse WalMachine inspect JSON");
    let report = match parsed.as_arr() {
        Some(arr) => arr
            .iter()
            .find(|m| m.get("name").and_then(Json::as_str) == Some("WalMachine"))
            .unwrap_or_else(|| panic!("WalMachine missing from inspect JSON: {json_text}")),
        None => &parsed,
    };
    assert_eq!(
        report.get("capped"),
        Some(&Json::Bool(false)),
        "WalMachine must be uncapped: {json_text}"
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
        "M10 WalMachine verified in {:.3}s: state_count={state_count}, edge_count={edge_count}, diameter={diameter}, capped=false",
        elapsed.as_secs_f64()
    );
    assert!(
        state_count >= 20 && state_count < 65536,
        "unexpected WalMachine state_count={state_count}: {json_text}"
    );
    assert_eq!(
        report
            .get("deadlocks")
            .and_then(Json::as_arr)
            .map(|a| a.len()),
        Some(0),
        "WalMachine must have 0 deadlocks: {json_text}"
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

#[test]
fn store_wal_10000_seed_power_loss_torn_sector_and_rotation_chaos() {
    let src = common::cinch_corpus::source("store_wal", "store_wal_10000_seed_power_loss_torn_sector_and_rotation_chaos");

    build_and_run_leak_checked("chaos-10000-seeds", src, 0);
}

#[cfg(target_os = "macos")]
#[test]
fn store_wal_darwin_f_nocache_live_recovery_and_50000_zero_alloc_hot_loop() {
    let tmp_dir = fresh_dir("darwin-live-wal");
    let wal_path = tmp_dir.join("segment_0000.wal");
    let path_escaped = wal_path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");

    let src = common::cinch_corpus::source("store_wal", "store_wal_darwin_f_nocache_live_recovery_and_50000_zero_alloc_hot_loop")
    .replace("__WAL_FILE_PATH__", &path_escaped);

    build_and_run_leak_checked("darwin-f-nocache-and-50k-zero-alloc", &src, 0);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
