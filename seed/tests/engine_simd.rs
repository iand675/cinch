//! Differential, RFC 3720 / RFC 9110 / RFC 6455, DMA zero-copy, `#[no-alloc]`,
//! and leak-checked integration tests for `Engine.Simd.Scan`,
//! `Engine.Simd.Crc32c`, and `Engine.Simd.Mask`.
//!
//! Routed through `common::drive_with_profile` and `common::source_frontend` so
//! the exact same suite runs against both the Rust seed and the Stage 3
//! self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{Mode, Package};
use std::process::Command;

const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn build_and_run_leak_checked(tag: &str, main_src: &str, expected: i32) {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("Main.cinch"), main_src).expect("write Main.cinch");
    let exe = dir.path().join(tag);
    let profile = TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..TargetProfile::native()
    };
    common::drive_with_profile(
        Mode::Build,
        StageMode::Refresh,
        dir.path(),
        "Main.cinch",
        Some(exe.clone()),
        &profile,
    )
    .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));

    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "64M")
        .output()
        .expect("run built binary");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(expected),
        "{tag}: expected exit {expected}, got {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("leaked=0"),
        "{tag}: expected leaked=0 in stderr, got:\n{stderr}"
    );
}

#[test]
fn engine_simd_modules_registered_in_stdlib_package_manifest() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, path) in [
        ("Engine.Simd.Scan", "Engine/Simd/Scan.cinch"),
        ("Engine.Simd.Crc32c", "Engine/Simd/Crc32c.cinch"),
        ("Engine.Simd.Mask", "Engine/Simd/Mask.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, path);
    }
}

#[test]
fn engine_simd_interface_no_alloc_assertions() {
    let src = common::cinch_corpus::source("engine_simd", "engine_simd_interface_no_alloc_assertions");
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("Main.cinch"), src).expect("write Main.cinch");
    let ifaces = common::check_interfaces(dir.path(), "Main.cinch")
        .expect("check_interfaces");

    let assert_no_alloc = |module: &str, fn_name: &str| {
        let iface = ifaces
            .iter()
            .find(|i| i.module == module)
            .unwrap_or_else(|| panic!("missing interface for {module}"));
        let entry = iface
            .assertions
            .iter()
            .find(|a| a.name == fn_name)
            .unwrap_or_else(|| panic!("missing assertion for {module}.{fn_name}"));
        assert!(
            entry.facts.iter().any(|f| f == "no-alloc"),
            "expected no-alloc fact on {module}.{fn_name}, got {:?}",
            entry.facts
        );
    };

    for fn_name in [
        "simd-mask-eq-byte",
        "simd-mask-any-of4",
        "simd-mask-http-tchar-invalid",
        "simd-mask-field-value-invalid",
        "simd-ascii-eq-nocase16",
        "simd-scan-field-value",
        "simd-ascii-eq-nocase",
        "dma-find-byte",
        "dma-find-crlf",
        "dma-scan-http-token",
        "dma-scan-field-value",
        "dma-ascii-eq-nocase",
    ] {
        assert_no_alloc("Engine.Simd.Scan", fn_name);
    }
    for fn_name in [
        "crc32c-init",
        "crc32c-finish",
        "crc32c-update-bytes",
        "crc32c-bytes",
        "crc32c-update-dma",
        "crc32c-combine",
    ] {
        assert_no_alloc("Engine.Simd.Crc32c", fn_name);
    }
    for fn_name in [
        "ws-mask-rotate",
        "ws-mask-bytes-in-place",
        "ws-mask-bytes-in-place-at-phase",
        "ws-mask-dma-in-place",
        "ws-mask-dma-in-place-at-phase",
    ] {
        assert_no_alloc("Engine.Simd.Mask", fn_name);
    }
}

/// Exhaustive differential tests for `Engine.Simd.Scan`:
/// - `simd-mask-http-tchar-invalid` vs RFC 9110 scalar spec on ALL 256 byte values across ALL 16 lanes
/// - `simd-mask-field-value-invalid`, `simd-mask-eq-byte`, `simd-mask-any-of-4`, `simd-ascii-eq-nocase-16`
/// - `simd-find-byte` & `dma-find-byte`
/// - `simd-find-crlf` & `dma-find-crlf` across all offsets 0..15 and lengths 0..128 (straddling 16B boundaries)
/// - `simd-scan-http-token` & `dma-scan-http-token`
/// - `simd-scan-field-value` & `dma-scan-field-value` (bare `\n`, NUL, `0x7F`, HTAB, obs-text, `\r\n` straddling 16B boundaries)
/// - `simd-ascii-eq-nocase` & `dma-ascii-eq-nocase`
#[test]
fn engine_simd_scan_differential_all_256_bytes_and_boundaries() {
    let main_src = common::cinch_corpus::source("engine_simd", "engine_simd_scan_differential_all_256_bytes_and_boundaries");
    build_and_run_leak_checked("engine-simd-scan-diff", main_src, 0);
}

/// RFC 3720 CRC32C vectors, GF(2) `crc32c-combine` across arbitrary split points,
/// multi-chunk `crc32c-update-bytes`, and 4 KiB DMA `crc32c-update-dma` parity.
#[test]
fn engine_simd_crc32c_rfc3720_combine_and_dma() {
    let main_src = common::cinch_corpus::source("engine_simd", "engine_simd_crc32c_rfc3720_combine_and_dma");
    build_and_run_leak_checked("engine-simd-crc32c", main_src, 0);
}

/// WebSocket `Engine.Simd.Mask` involution, exact byte-for-byte differential check vs
/// scalar RFC 6455 masking across lengths `0..129` and alignments `0..15`, untouched
/// guard bytes, streaming phase rotation, and DMA zero-copy parity.
#[test]
fn engine_simd_ws_mask_involution_alignments_phase_and_dma() {
    let main_src = common::cinch_corpus::source("engine_simd", "engine_simd_ws_mask_involution_alignments_phase_and_dma");
    build_and_run_leak_checked("engine-simd-mask", main_src, 0);
}

/// Steady-state zero-allocation & zero-atomic-RC verification across ALL hot-path
/// `Engine.Simd.Scan`, `Engine.Simd.Crc32c`, and `Engine.Simd.Mask` kernels:
/// `engine-thread-alloc-count () == 0`, `engine-thread-atomic-rc-count () == 0`,
/// and `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`leaked=0`).
#[test]
fn engine_simd_steady_state_zero_alloc_and_zero_atomic_rc() {
    let main_src = common::cinch_corpus::source("engine_simd", "engine_simd_steady_state_zero_alloc_and_zero_atomic_rc");
    build_and_run_leak_checked("engine-simd-zero-alloc", main_src, 0);
}
