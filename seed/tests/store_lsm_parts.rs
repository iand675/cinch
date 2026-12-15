//! Integration tests for Wave 5 `Store.Lsm` building blocks
//! (`Store.Lsm.Bloom` and `Store.Lsm.BufferPool`):
//!
//!   1. Stdlib package manifest registration (`seed/prelude/package.toml`),
//!      canonical documentation, POD ABI layout, and `#[no-alloc]` audit.
//!   2. **512-bit Cache-Line-Aligned Blocked Bloom Filter (`Store.Lsm.Bloom`)**:
//!      10,000 keys inserted -> 0 false negatives, empirical false-positive
//!      rate over 10,000 disjoint absent keys (< 2.5% at 10 bits/key), 64B
//!      cache-line alignment, and CRC32C serialize/attach round-trip + tamper
//!      rejection.
//!   3. **S3-FIFO `O_DIRECT` Buffer Pool (`Store.Lsm.BufferPool`)**:
//!      Zipfian hot working set + large one-hit sequential scan proving
//!      scan resistance (> 85% hot-set hit rate vs pure FIFO thrashing),
//!      strict `pin-count > 0` eviction immunity, Ghost queue `G` promotion
//!      into `M`, dirty-victim tracking, and clean `pool-evict-one`.
//!   4. **Prefix-Compressed SSTable 4 KiB Block Codec (`Store.Lsm.BufferPool`)**:
//!      packs 200 sorted keys (with shared prefixes, MVCC seq-nos, and
//!      tombstones) into a single 4 KiB DMA block -> verifies CRC32C
//!      integrity + 1-bit tamper rejection across data/restarts/footer/CRC,
//!      exact binary-search lookup of all 200 present keys, and absent
//!      boundary keys.
//!   5. **Steady-State Zero-Allocation Hot Loop**:
//!      100,000 Bloom probes + 50,000 S3-FIFO cache hits + 25,000 SSTable
//!      block binary searches asserting `allocs == 0`, `atomic_rc == 0`, and
//!      `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`leaked=0`).
//!
//! Routed through `common::drive_with_profile_opts` / `common::check_interfaces`
//! so the exact same suite runs against both the Rust seed and Stage 3.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

const STORE_LSM_BLOOM: &str = include_str!("../prelude/store/lsm/bloom.cinch");
const STORE_LSM_BUFFER_POOL: &str = include_str!("../prelude/store/lsm/buffer-pool.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-store-lsm-parts-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("lsm-parts-{tag}"));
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
        .env("CINCH_HEAP_LIMIT", "256M")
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
// 1. Manifest registration, documentation, POD ABI & #[no-alloc] audit
// =========================================================================

#[test]
fn store_lsm_parts_manifest_pod_abi_and_no_alloc_check() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, path) in [
        ("Store.Lsm.Bloom", "Store/Lsm/Bloom.cinch"),
        ("Store.Lsm.BufferPool", "Store/Lsm/BufferPool.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, path);
    }

    common::assert_documented("Store.Lsm.Bloom", STORE_LSM_BLOOM);
    common::assert_documented("Store.Lsm.BufferPool", STORE_LSM_BUFFER_POOL);

    let src = common::cinch_corpus::source("store_lsm_parts", "store_lsm_parts_manifest_pod_abi_and_no_alloc_check");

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
    .expect("Store.Lsm.* typechecks cleanly with #[no-alloc]");
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");
    assert!(ifaces.iter().any(|i| i.module == "Main"));
    let _ = std::fs::remove_dir_all(&dir);

    build_and_run_leak_checked("manifest-pod-no-alloc", src, 0);
}

// =========================================================================
// 2. Blocked Bloom Filter: 10,000 keys -> 0% FN, < 2.5% FP, 64B align, CRC32C
// =========================================================================

#[test]
fn blocked_bloom_10k_keys_zero_fn_empirical_fp_and_crc32c_roundtrip() {
    let src = common::cinch_corpus::source("store_lsm_parts", "blocked_bloom_10k_keys_zero_fn_empirical_fp_and_crc32c_roundtrip");

    let (stdout, _stderr) = build_and_run_leak_checked("bloom-10k", src, 0);
    let fp_line = stdout
        .lines()
        .find(|l| l.starts_with("BLOOM_FP="))
        .unwrap_or_else(|| panic!("missing BLOOM_FP= in stdout:\n{stdout}"));
    let fp_count: u32 = fp_line
        .trim_start_matches("BLOOM_FP=")
        .trim()
        .parse()
        .expect("parse BLOOM_FP");
    let fp_pct = (fp_count as f64) / 100.0;
    assert!(
        fp_count < 250,
        "expected Bloom FP < 2.5% (250/10000), got {fp_count}/10000 ({fp_pct:.2}%)"
    );
    eprintln!(
        "[Store.Lsm.Bloom 10k keys @ 10 bits/key] blocks=196 (64B aligned) FN=0/10000 FP={fp_count}/10000 ({fp_pct:.2}%)"
    );
}

// =========================================================================
// 3. S3-FIFO Scan Resistance, Pin Safety, Ghost Queue G Promotion & Eviction
// =========================================================================

#[test]
fn s3fifo_scan_resistance_ghost_promotion_and_pin_safety() {
    let src = common::cinch_corpus::source("store_lsm_parts", "s3fifo_scan_resistance_ghost_promotion_and_pin_safety");

    let (stdout, _stderr) = build_and_run_leak_checked("s3fifo-scan", src, 0);
    let hot_hits: u32 = stdout
        .lines()
        .find(|l| l.starts_with("S3FIFO_HOT_HITS="))
        .unwrap_or_else(|| panic!("missing S3FIFO_HOT_HITS= in stdout:\n{stdout}"))
        .trim_start_matches("S3FIFO_HOT_HITS=")
        .trim()
        .parse()
        .expect("parse S3FIFO_HOT_HITS");
    let post_burst: u32 = stdout
        .lines()
        .find(|l| l.starts_with("S3FIFO_POST_BURST="))
        .unwrap_or_else(|| panic!("missing S3FIFO_POST_BURST= in stdout:\n{stdout}"))
        .trim_start_matches("S3FIFO_POST_BURST=")
        .trim()
        .parse()
        .expect("parse S3FIFO_POST_BURST");
    let hot_pct = (hot_hits as f64) / 10.0;
    let burst_pct = (post_burst as f64) * 100.0 / 70.0;
    assert!(hot_pct > 85.0, "expected hot hit rate > 85%, got {hot_pct:.1}%");
    assert!(
        burst_pct > 85.0,
        "expected post-scan-burst retention > 85%, got {burst_pct:.1}%"
    );
    eprintln!(
        "[Store.Lsm.BufferPool S3-FIFO] cap=100 (S=10,M=90,G=90) interleaved_hot_hit_rate={hot_pct:.1}% ({hot_hits}/1000 vs 1000-page scan) post_500p_scan_burst_retention={burst_pct:.1}% ({post_burst}/70 vs 0% pure FIFO)"
    );
}

// =========================================================================
// 4. Prefix-Compressed SSTable 4 KiB Block Codec (200 sorted keys + CRC32C)
// =========================================================================

#[test]
fn sst_block_200_sorted_keys_prefix_compression_crc32c_and_bsearch() {
    let src = common::cinch_corpus::source("store_lsm_parts", "sst_block_200_sorted_keys_prefix_compression_crc32c_and_bsearch");

    let (stdout, _stderr) = build_and_run_leak_checked("sst-block-200", src, 0);
    let used: u32 = stdout
        .lines()
        .find(|l| l.starts_with("SST_USED="))
        .unwrap_or_else(|| panic!("missing SST_USED= in stdout:\n{stdout}"))
        .trim_start_matches("SST_USED=")
        .trim()
        .parse()
        .expect("parse SST_USED");
    // Uncompressed 200 * 24B keys + 180 * 8B values = 6,240 bytes; prefix compression packs into < 3,800B!
    assert!(
        used < 4000,
        "expected prefix-compressed 200 entries to fit cleanly in 4 KiB, got used={used}"
    );
    eprintln!(
        "[Store.Lsm.BufferPool SST 4KiB block] 200 sorted keys (20B shared prefix, 20 tombstones, 13 restarts) compressed_bytes={used}/4096 (vs 6240B raw) CRC32C=verified"
    );
}

// =========================================================================
// 5. Steady-State Zero-Allocation Hot Loop:
//    100,000 Bloom probes + 50,000 S3-FIFO hits + 25,000 SST binary searches
//    asserting allocs == 0, atomic_rc == 0, and leaked == 0
// =========================================================================

#[test]
fn steady_state_bloom_s3fifo_sst_zero_alloc_hot_loop() {
    let src = common::cinch_corpus::source("store_lsm_parts", "steady_state_bloom_s3fifo_sst_zero_alloc_hot_loop");

    let t0 = Instant::now();
    let _ = build_and_run_leak_checked("steady-state-hot-loop", src, 0);
    let elapsed = t0.elapsed();
    eprintln!(
        "[Store.Lsm steady-state zero-alloc] 100k Bloom + 50k S3-FIFO hits + 25k SST bsearch (incl. compile+run): {:.2}s, allocs=0, atomic_rc=0, leaked=0",
        elapsed.as_secs_f64()
    );
}
