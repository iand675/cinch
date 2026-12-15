//! Round 3 Core Fundamental Types Performance + Linear-Type Safety Verification Suite.
//! Covers:
//!   1. Data.Bytes / Data.String: wyhash/rapidhash determinism, single-byte avalanche,
//!      length classes 0..129 & 64KB, String/Bytes hash agreement, and O(1)-stack
//!      `%1`-linear `bytes-from-list` / `bytes-from-u8s`.
//!   2. Text.Scan: SIMD Muła substring filter (`string-index-of` / `string-contains`),
//!      SIMD `string-char-index-of`, O(1)-alloc `string-starts-with` / `string-ends-with`,
//!      scalar-index UTF-8 parity, direct slicing (`split-on`, `lines`, `words`, `take`,
//!      `drop`, `strip`, `chomp`, `chop`), and `%1`-linear transforms (`upcase`, `downcase`,
//!      `capitalize`, `normalize-newlines`, `pad-left`, `pad-right`, `center`).
//!   3. Data.HashMap: unboxed `I64` heights + `I64` digest keys + `SBin1`/`SBinMany`
//!      promotion/demotion, 20k `hash-map-from-pairs` stack safety & earlier-pair-wins,
//!      full collision buckets, bignum `Hash` (> 2^63-1) modular fold, delete-to-empty,
//!      and `union` / `union-with` / `map` / `filter` / `fold`.
//!   4. Static `%1` linear-type rejection checks + `CINCH_LEAK_CHECK=1` (`leaked=0`).
mod common;

use cinch::driver::{DriverOptions, Mode};

fn build_and_run_leak_checked(tag: &str, files: &[(&str, &str)], stack_size: &str) {
    let dir = common::project(tag, files);
    let exe = dir.join("runner");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        ..cinch::core::TargetProfile::native()
    };
    common::drive_with_profile_opts(
        Mode::Build,
        cinch::check::StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(exe.clone()),
        &profile,
        &DriverOptions {
            opt_level: Some(2),
            ..Default::default()
        },
    )
    .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));

    let output = std::process::Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "2G")
        .env("CINCH_STACK_SIZE", stack_size)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{tag}: nonzero exit {:?}, stderr:\n{stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("leaked=0"),
        "{tag}: expected leaked=0 in stderr, got:\n{stderr}"
    );
    common::cleanup(&dir);
}

#[test]
fn r3_bytes_wyhash_and_linear_builders() {
    let main = common::cinch_corpus::source("r3_coretypes_perf", "r3_bytes_wyhash_and_linear_builders");
    build_and_run_leak_checked("r3_bytes_wyhash", &[("Main.cinch", main)], "8M");
}

#[test]
fn r3_text_scan_simd_and_linear_transforms() {
    let main = common::cinch_corpus::source("r3_coretypes_perf", "r3_text_scan_simd_and_linear_transforms");
    build_and_run_leak_checked("r3_text_scan", &[("Main.cinch", main)], "8M");
}

#[test]
fn r3_hashmap_unboxed_and_collision_semantics() {
    let main = common::cinch_corpus::source("r3_coretypes_perf", "r3_hashmap_unboxed_and_collision_semantics");
    build_and_run_leak_checked("r3_hashmap", &[("Main.cinch", main)], "8M");
}

#[test]
fn r3_coretypes_linear_type_safety_static_checks() {
    // 1. Duplicating a `%1`-linear Bytes buffer must be rejected statically.
    let dup_dir = common::project(
        "r3_lin_dup",
        &[(
            "Main.cinch",
            common::cinch_corpus::source("r3_coretypes_perf", "r3_coretypes_linear_type_safety_static_checks"),
        )],
    );
    let dup_err = common::drive(Mode::Check, &dup_dir, "Main.cinch", None)
        .expect_err("duplicating a %1 Bytes buffer must fail static linearity checking");
    assert!(
        dup_err.contains("multiplicity %1") && dup_err.contains("used 2 time(s)"),
        "unexpected linearity error: {dup_err}"
    );
    common::cleanup(&dup_dir);

    // 2. Dropping a `%1`-linear Bytes buffer on a branch must be rejected statically.
    let drop_dir = common::project(
        "r3_lin_drop",
        &[(
            "Main.cinch",
            common::cinch_corpus::source("r3_coretypes_perf", "r3_coretypes_linear_type_safety_static_checks_2"),
        )],
    );
    let drop_err = common::drive(Mode::Check, &drop_dir, "Main.cinch", None)
        .expect_err("dropping a %1 Bytes buffer on an alternate branch must fail static linearity checking");
    assert!(
        drop_err.contains("multiplicity %1")
            && (drop_err.contains("unused on some path")
                || drop_err.contains("used 0 to 1 time(s)")),
        "unexpected linearity error: {drop_err}"
    );
    common::cleanup(&drop_dir);
}
