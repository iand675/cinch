//! Integration tests for Wave 6 NVMe-Native LSM Storage Engine (`Store.Lsm.MemTable`,
//! `Store.Lsm.Compaction`, and `Store.Lsm.Engine`):
//!
//!   1. Stdlib package manifest registration (`seed/prelude/package.toml`),
//!      canonical documentation, and `#[no-alloc]` hot-path safety audit.
//!   2. Full LSM lifecycle test: `put` / `overwrite` / `delete` / tombstone
//!      non-resurrection across L0 -> L1 -> L2 compactions, sorted range scans
//!      spanning MemTable + multiple SSTable levels, `BlockedBloom` negative-
//!      lookup skipping, `S3FifoPool` page cache hits, and Castagnoli CRC32C
//!      tamper detection.
//!   3. **5,000-Seed Deterministic Crash + Compaction Chaos Suite**:
//!      randomized sequences of `put`, `overwrite`, `delete`, `flush`, `compact`,
//!      `crash_clean`, `crash_torn_wal_tail`, and `lsm-recover` over `Engine.Sim`
//!      -> asserts 100% exact equality against a reference linear KV model across
//!      all 5,000 seeds (zero lost committed writes, zero resurrected deleted
//!      keys, zero corruptions).
//!   4. Live macOS `F_NOCACHE` disk persistence + reopen recovery + steady-state
//!      50,000 point-lookup loop (MemTable + S3-FIFO/Bloom/SSTable cache hits)
//!      asserting p99 lookup < 250 us, `allocs == 0`, `atomic_rc == 0`, and
//!      `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`leaked=0`).
//!
//! Routed through `common::drive_with_profile` / `common::drive_with_profile_opts` /
//! `common::check_interfaces` so the exact same suite runs against both the
//! Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

const STORE_LSM_MEMTABLE: &str = include_str!("../prelude/store/lsm/mem-table.cinch");
const STORE_LSM_COMPACTION: &str = include_str!("../prelude/store/lsm/compaction.cinch");
const STORE_LSM_ENGINE: &str = include_str!("../prelude/store/lsm/engine.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-store-lsm-engine-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("lsm-engine-{tag}"));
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
        "{tag}: expected clean leak check (`leaked=0`), got stderr:\n{stderr}"
    );
    (stdout, stderr)
}

// =========================================================================
// 1. Manifest registration, documentation & #[no-alloc] hot-path audit
// =========================================================================

#[test]
fn store_lsm_engine_manifest_docs_and_no_alloc_check() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, path) in [
        ("Store.Lsm.MemTable", "Store/Lsm/MemTable.cinch"),
        ("Store.Lsm.Compaction", "Store/Lsm/Compaction.cinch"),
        ("Store.Lsm.Engine", "Store/Lsm/Engine.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, path);
    }

    common::assert_documented("Store.Lsm.MemTable", STORE_LSM_MEMTABLE);
    common::assert_documented("Store.Lsm.Compaction", STORE_LSM_COMPACTION);
    common::assert_documented("Store.Lsm.Engine", STORE_LSM_ENGINE);

    let src = common::cinch_corpus::source("store_lsm_engine", "store_lsm_engine_manifest_docs_and_no_alloc_check");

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
    .expect("Store.Lsm.{MemTable,Compaction,Engine} typecheck cleanly with #[no-alloc]");
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");
    assert!(ifaces.iter().any(|i| i.module == "Main"));
    let _ = std::fs::remove_dir_all(&dir);

    build_and_run_leak_checked("manifest-docs-no-alloc", src, 0);
}

// =========================================================================
// 2. Full LSM lifecycle: L0->L1->L2 tombstone non-resurrection, range scans,
//    Bloom negative skips, S3-FIFO cache hits, and CRC32C tamper detection
// =========================================================================

#[test]
fn store_lsm_full_lifecycle_compaction_scan_bloom_cache_and_tamper() {
    let src = common::cinch_corpus::source("store_lsm_engine", "store_lsm_full_lifecycle_compaction_scan_bloom_cache_and_tamper");

    build_and_run_leak_checked("full-lifecycle-compaction-tamper", src, 0);
}

// =========================================================================
// 3. 5,000-Seed Deterministic Crash + Compaction Chaos Suite
// =========================================================================

#[test]
fn store_lsm_5000_seed_crash_and_compaction_chaos() {
    let src = common::cinch_corpus::source("store_lsm_engine", "store_lsm_5000_seed_crash_and_compaction_chaos");

    let t0 = Instant::now();
    let (stdout, _stderr) = build_and_run_leak_checked("chaos-5000-seeds", src, 0);
    let elapsed = t0.elapsed();
    assert!(
        stdout.contains("CHAOS_SEEDS_PASSED=5000"),
        "expected CHAOS_SEEDS_PASSED=5000 in stdout:\n{stdout}"
    );
    eprintln!(
        "[Store.Lsm.Engine 5,000-seed crash+compaction chaos] 5,000/5,000 seeds passed (incl. compile+run): {:.2}s, leaked=0",
        elapsed.as_secs_f64()
    );
}

// =========================================================================
// 4. Live macOS F_NOCACHE persistence + reopen recovery + 50,000 steady-state
//    point lookups (p99 < 250 us, allocs == 0, atomic_rc == 0, leaked == 0)
// =========================================================================

#[cfg(target_os = "macos")]
#[test]
fn store_lsm_darwin_f_nocache_persistence_and_50k_zero_alloc_lookups() {
    let tmp_dir = fresh_dir("darwin-live-lsm");
    let wal_path = tmp_dir.join("lsm.wal");
    let man_path = tmp_dir.join("lsm.manifest");
    let dir_escaped = tmp_dir
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let wal_escaped = wal_path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let man_escaped = man_path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");

    let src = common::cinch_corpus::source("store_lsm_engine", "store_lsm_darwin_f_nocache_persistence_and_50k_zero_alloc_lookups")
    .replace("__LSM_DIR__", &dir_escaped)
    .replace("__WAL_PATH__", &wal_escaped)
    .replace("__MAN_PATH__", &man_escaped);

    let (stdout, _stderr) =
        build_and_run_leak_checked("darwin-f-nocache-and-50k-lookups", &src, 0);
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let parse_metric = |prefix: &str| -> u64 {
        stdout
            .lines()
            .find(|l| l.starts_with(prefix))
            .unwrap_or_else(|| panic!("missing {prefix} in stdout:\n{stdout}"))
            .trim_start_matches(prefix)
            .trim()
            .parse()
            .expect("parse metric")
    };
    let ok = parse_metric("LOOKUP_OK=");
    let p50 = parse_metric("P50_US=");
    let p99 = parse_metric("P99_US=");
    let allocs = parse_metric("ALLOCS=");
    let atomic_rc = parse_metric("ATOMIC_RC=");
    assert_eq!(ok, 50000);
    assert_eq!(allocs, 0);
    assert_eq!(atomic_rc, 0);
    assert!(p99 < 250, "expected p99 < 250 us, got p99={p99} us");
    eprintln!(
        "[Store.Lsm.Engine live macOS F_NOCACHE + 50k lookups] ok={ok}/50000 p50={p50}us p99={p99}us allocs={allocs} atomic_rc={atomic_rc} leaked=0"
    );
}
