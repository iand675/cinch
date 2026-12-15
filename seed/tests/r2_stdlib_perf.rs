//! Round 2 Stdlib & Data Structures Performance + Linear-Type Safety Verification Suite.
//! Covers:
//!   1. Text.Base64: O(1) stack on 150KB inputs, SIMD encode/decode/lenient parity, UTF-8 error edge cases.
//!   2. Text.Bzip2: all 48 libbzip2 reference vectors (multi-block, multi-stream, RLE, long Huffman codes) + errors.
//!   3. Text.Crc64: 4-way CLMUL ISO/ECMA & custom polynomial bit-for-bit parity across lengths 0..256 and 64KB.
//!   4. Text.Lzw: all 270 reference vectors (LSB & MSB, widths 2..8, >4096 dictionary resets) + bounded/errors.
//!   5. Data.Array.Search: exhaustive parity of EytzingerIndex and 16-way STreeI64 against binary search.
//!   6. Static `%1` linear-type rejection checks + `CINCH_LEAK_CHECK=1` (`leaked=0`) across all runtime tests.
mod common;

use cinch::driver::{DriverOptions, Mode};
use serde_json::Value;
use std::path::PathBuf;

fn build_and_run_leak_checked(tag: &str, files: &[(&str, &str)], stack_size: &str) {
    let dir = common::project(tag, files);
    let exe = dir.join("runner");
    let entry = dir.join("Main.cinch");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        ..cinch::core::TargetProfile::native()
    };
    let (e_clone, o_clone, p_clone) = (entry.clone(), exe.clone(), profile.clone());
    std::thread::Builder::new()
        .stack_size(128 * 1024 * 1024)
        .spawn(move || {
            cinch::driver::driver_with_profile_opts(
                Mode::Build,
                cinch::check::StageMode::Refresh,
                &e_clone,
                Some(&o_clone),
                &p_clone,
                &DriverOptions {
                    opt_level: Some(2),
                    ..Default::default()
                },
            )
        })
        .unwrap()
        .join()
        .unwrap()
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
fn r2_base64_large_stack_safety_and_edge_cases() {
    let main = common::cinch_corpus::source("r2_stdlib_perf", "r2_base64_large_stack_safety_and_edge_cases");
    build_and_run_leak_checked(
        "r2_base64",
        &[
            ("text/base64.cinch", include_str!("../prelude/text/base64.cinch")),
            ("Main.cinch", main),
        ],
        "4M",
    );
}

#[test]
fn r2_bzip2_all_48_reference_vectors_and_errors() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/bzip2-vectors.json")).unwrap();
    let rows = fixture["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 48);

    for (bi, chunk) in rows.chunks(24).enumerate() {
        let checks: Vec<String> = chunk
            .iter()
            .map(|r| {
                format!(
                    "decodes {} {} {:?} {:?}",
                    r["kind"],
                    r["size"],
                    r["packed"].as_str().unwrap(),
                    r["digest"].as_str().unwrap()
                )
            })
            .collect();
        let main = common::cinch_corpus::fill(&common::cinch_corpus::source("r2_stdlib_perf", "r2_bzip2_all_48_reference_vectors_and_errors"), &[("_p0", &(checks.join(",\n    ")).to_string())]);
        build_and_run_leak_checked(
            &format!("r2_bzip2_b{bi}"),
            &[
                ("text/bzip2.cinch", include_str!("../prelude/text/bzip2.cinch")),
                ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
                ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
                ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
                ("Main.cinch", &main),
            ],
            "8M",
        );
    }
}

#[test]
fn r2_crc64_clmul_iso_ecma_and_custom_parity() {
    let main = common::cinch_corpus::source("r2_stdlib_perf", "r2_crc64_clmul_iso_ecma_and_custom_parity");
    build_and_run_leak_checked(
        "r2_crc64",
        &[
            ("text/crc64.cinch", include_str!("../prelude/text/crc64.cinch")),
            ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
            ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
            ("Main.cinch", main),
        ],
        "8M",
    );
}

#[test]
fn r2_lzw_all_270_reference_vectors_and_bounded() {
    let rows: Value = serde_json::from_str(include_str!("fixtures/lzw-vectors.json")).unwrap();
    let arr = rows.as_array().unwrap();
    assert_eq!(arr.len(), 270);

    for (bi, chunk) in arr.chunks(90).enumerate() {
        let checks: Vec<String> = chunk
            .iter()
            .map(|r| {
                format!(
                    "lzw-case {} {} {} {} {:?} {:?} {}",
                    r["order"],
                    r["width"],
                    r["kind"],
                    r["size"],
                    r["encoded"].as_str().unwrap(),
                    r["digest"].as_str().unwrap(),
                    r["length"]
                )
            })
            .collect();
        let main = common::cinch_corpus::fill(&common::cinch_corpus::source("r2_stdlib_perf", "r2_lzw_all_270_reference_vectors_and_bounded"), &[("_p0", &(checks.join(",\n    ")).to_string())]);
        build_and_run_leak_checked(
            &format!("r2_lzw_b{bi}"),
            &[
                ("text/lzw.cinch", include_str!("../prelude/text/lzw.cinch")),
                ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
                ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
                ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
                ("Main.cinch", &main),
            ],
            "8M",
        );
    }
}

#[test]
fn r2_array_search_eytzinger_and_stree_exhaustive_parity() {
    let main = common::cinch_corpus::source("r2_stdlib_perf", "r2_array_search_eytzinger_and_stree_exhaustive_parity");
    build_and_run_leak_checked(
        "r2_search",
        &[
            ("data/search.cinch", include_str!("../prelude/data/search.cinch")),
            ("data/array.cinch", include_str!("../prelude/data/array.cinch")),
            ("data/array/search.cinch", include_str!("../prelude/data/array/search.cinch")),
            ("data/compare.cinch", include_str!("../prelude/data/compare.cinch")),
            ("Main.cinch", main),
        ],
        "8M",
    );
}

#[test]
fn r2_linear_type_safety_static_rejection_and_docs() {
    // 1. Canonical docs on Bzip2, Crc64, Lzw
    common::assert_documented("Text.Bzip2", include_str!("../prelude/text/bzip2.cinch"));
    common::assert_documented("Text.Crc64", include_str!("../prelude/text/crc64.cinch"));
    common::assert_documented("Text.Lzw", include_str!("../prelude/text/lzw.cinch"));

    // 2. Verify static `%1` linearity rejects duplicating a linearly-owned Bytes buffer
    let dup_dir = common::project(
        "r2_lin_dup",
        &[(
            "Main.cinch",
            common::cinch_corpus::source("r2_stdlib_perf", "r2_linear_type_safety_static_rejection_and_docs"),
        )],
    );
    let dup_err = common::drive(Mode::Check, &dup_dir, "Main.cinch", None)
        .expect_err("duplicating a %1 Bytes buffer must fail static linearity checking");
    assert!(
        dup_err.contains("multiplicity %1") && dup_err.contains("used 2 time(s)"),
        "unexpected linearity error: {dup_err}"
    );
    common::cleanup(&dup_dir);

    // 3. Verify static `%1` linearity rejects dropping a linearly-owned Bytes buffer on an error path
    let drop_dir = common::project(
        "r2_lin_drop",
        &[(
            "Main.cinch",
            common::cinch_corpus::source("r2_stdlib_perf", "r2_linear_type_safety_static_rejection_and_docs_2"),
        )],
    );
    let drop_err = common::drive(Mode::Check, &drop_dir, "Main.cinch", None)
        .expect_err("dropping a %1 Bytes buffer on an error path must fail static linearity checking");
    assert!(
        drop_err.contains("multiplicity %1")
            && (drop_err.contains("unused on some path")
                || drop_err.contains("used 0 to 1 time(s)")),
        "unexpected linearity error: {drop_err}"
    );
    common::cleanup(&drop_dir);
    let _ = PathBuf::new();
}
