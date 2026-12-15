//! Formal LRAT verification (`TrustTier::KernelCert`), containment, cross-target codegen,
//! and end-to-end native execution tests for `Prim.SimdExt` and `Data.Bytes.Word` 128-bit loads/stores.
mod common;

use cinch::driver::Mode;
use cinch::prim_verify::prelude_bridge::extract_file_obligations;
use cinch::prim_verify::{Policy, TrustTier, VerificationStatus, VerifierEngine};
use std::path::Path;
use std::process::Command;

/// `cinch verify-prims --policy=jpl seed/prelude/prim/simd-ext.cinch` must discharge
/// 100% of obligations to LRAT-certified `TrustTier::KernelCert` with 0 Disproved and 0 Assumed.
#[test]
fn prim_simd_ext_verify_prims_jpl_100_percent_kernel_cert() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let simd_ext_path = manifest_dir.join("prelude/prim/simd-ext.cinch");

    // 1. Run the `cinch verify-prims --policy=jpl --json` CLI and assert zero skips/failures.
    let output = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .args(["verify-prims", "--policy=jpl", "--json"])
        .arg(&simd_ext_path)
        .output()
        .expect("run cinch verify-prims");
    assert!(
        output.status.success(),
        "verify-prims --policy=jpl failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let summary: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "invalid JSON from verify-prims: {e}\nstdout={}",
            String::from_utf8_lossy(&output.stdout)
        )
    });
    assert_eq!(summary["policy"].as_str(), Some("jpl"));
    assert_eq!(summary["skipped_unsafe"].as_u64(), Some(0), "expected 0 Assumed/unsafe bodies: {summary}");
    assert_eq!(summary["skipped_unsupported"].as_u64(), Some(0), "expected 0 unsupported bodies: {summary}");
    assert_eq!(summary["disproved"].as_u64(), Some(0), "expected 0 disproved obligations: {summary}");
    assert_eq!(summary["rejected_by_policy"].as_u64(), Some(0), "expected 0 policy-rejected obligations: {summary}");
    assert_eq!(summary["unverified"].as_u64(), Some(0), "expected 0 open/unverified obligations: {summary}");
    let total = summary["obligations_total"].as_u64().unwrap();
    let verified = summary["verified"].as_u64().unwrap();
    assert!(total >= 20, "expected >= 20 obligations (well-defined + cross-target), got {total}");
    assert_eq!(verified, total, "every obligation must verify: {summary}");

    // 2. Independently verify every obligation via `VerifierEngine(Policy::jpl_strict())`
    //    and assert every single receipt reaches `TrustTier::KernelCert` (LRAT).
    let mut engine = VerifierEngine::default_engine(Policy::jpl_strict());
    let sems = engine.semantics_refs();
    let extracted = extract_file_obligations(&simd_ext_path, &sems).expect("extract Prim.SimdExt");
    let mut cert_count = 0usize;
    for body in &extracted {
        assert!(!body.is_unsafe, "{}.{} must not be unsafe", body.module, body.prim_name);
        assert!(
            body.skip_reason.is_none(),
            "{}.{} ({}) unexpectedly skipped: {:?}",
            body.module,
            body.prim_name,
            body.when_desc,
            body.skip_reason
        );
        for ob in &body.obligations {
            match &engine.verify(ob).status {
                VerificationStatus::Verified { receipt, .. } => {
                    assert_eq!(
                        receipt.tier,
                        TrustTier::KernelCert,
                        "obligation {} must reach KernelCert, got {:?}",
                        ob.name,
                        receipt.tier
                    );
                    cert_count += 1;
                }
                other => panic!("obligation {} failed under JPL strict: {other:?}", ob.name),
            }
        }
    }
    assert_eq!(cert_count as u64, total);
}

/// End-to-end native execution tests routed through `common::drive_with_profile`:
/// - `Data.Bytes.Word.bytes-read-le128` / `bytes-write-le128` across alignments `0..15`
/// - `Prim.SimdExt.simd-u8x16-shuffle` on ASCII/HTTP LUT lookup + OOB indices `16..127` & `128..255` -> `0`
/// - `Prim.SimdExt.simd-u8x16-xor` / `or` / `not`
/// - `Prim.SimdExt.hw-crc32c-u8`, `hw-crc32c-u32`, `hw-crc32c-u64` against RFC 3720 `"123456789"` == `0xE3069283`
#[test]
fn prim_simd_ext_and_bytes_word_le128_native_execution() {
    let dir = tempfile::tempdir().unwrap();
    let main_src = common::cinch_corpus::source("prim_simd_ext", "prim_simd_ext_and_bytes_word_le128_native_execution");
    std::fs::write(dir.path().join("Main.cinch"), main_src).unwrap();
    let exe = dir.path().join("prim_simd_ext_consumer");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    common::drive_with_profile(
        Mode::Build,
        cinch::check::StageMode::Refresh,
        dir.path(),
        "Main.cinch",
        Some(exe.clone()),
        &profile,
    )
    .expect("build Prim.SimdExt native consumer");

    let output = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "32M")
        .output()
        .expect("run native consumer");
    assert_eq!(
        output.status.code(),
        Some(0),
        "native execution failed with code {:?}:\nstdout={}\nstderr={}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("leaked=0"),
        "expected leaked=0, got: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Cross-target compilation: `Prim.SimdExt` must emit valid LLVM IR that `clang` assembles
/// cleanly on `x86_64-unknown-linux-gnu` (masked `pshufb`, `crc32b/l/q`),
/// `aarch64-unknown-linux-gnu` (NEON `tbl`, `crc32cb/w/x`), and `wasm32-unknown-unknown` (portable baseline).
#[test]
fn prim_simd_ext_compiles_for_x86_aarch64_and_wasm32() {
    let dir = tempfile::tempdir().unwrap();
    let src = format!(
        "{}\n  import data/machine\n  import data/wide\n  import prim/simd-ext\n\n  main: Int\n  main =\n    let s = simd-u8x16-shuffle 0x0F0E0D0C0B0A09080706050403020100 0x000102030405060708090A0B0C0D0E0F in\n    let x = simd-u8x16-not (simd-u8x16-or (simd-u8x16-xor s 1) 2) in\n    let c = hw-crc32c-u64 (hw-crc32c-u32 (hw-crc32c-u8 0xFFFFFFFF 49) 0x35343332) 0x3938373635343332 in\n    if eq-u128 x 0 && eq-u32 c 0 then 1 else 0\n",
        include_str!("../prelude/prim/simd-ext.cinch")
    );
    for (triple, arch) in [
        ("x86_64-unknown-linux-gnu", "x86_64"),
        ("aarch64-unknown-linux-gnu", "aarch64"),
        ("wasm32-unknown-unknown", "wasm32"),
    ] {
        let profile = cinch::driver::target_profile(&cinch::driver::DriverOptions {
            target: Some(triple.into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(profile.arch, arch);
        let src_owned = src.to_string();
        let ir = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || common::source_frontend::emit_ir_profile(&src_owned, &profile))
            .unwrap()
            .join()
            .unwrap()
            .unwrap_or_else(|e| panic!("{triple} emit_ir_profile failed: {e}"));
        let ll_path = dir.path().join(format!("{arch}.ll"));
        std::fs::write(&ll_path, ir).unwrap();
        let out = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
            .args(["-target", triple, "-O2", "-c", "-x", "ir"])
            .arg(&ll_path)
            .arg("-o")
            .arg(ll_path.with_extension("o"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{triple} clang failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// Containment negative tests: non-`unsafe` inline `asm` is strictly rejected unless ALL three
/// invariants hold (body has `justify verify`, no `sideeffect`/`~{memory}`, whitelisted register-only op).
#[test]
fn prim_verified_register_asm_containment_rejects_unjustified_sideeffect_and_unknown_ops() {
    let cases = [
        (
            "missing-justify-verify",
            common::cinch_corpus::source("prim_simd_ext", "prim_verified_register_asm_containment_rejects_unjustified_sideeffect_and_unknown_ops"),
        ),
        (
            "sideeffect-asm",
            common::cinch_corpus::source("prim_simd_ext", "prim_verified_register_asm_containment_rejects_unjustified_sideeffect_and_unknown_ops_2"),
        ),
        (
            "memory-clobber",
            common::cinch_corpus::source("prim_simd_ext", "prim_verified_register_asm_containment_rejects_unjustified_sideeffect_and_unknown_ops_3"),
        ),
        (
            "unmodeled-instruction",
            common::cinch_corpus::source("prim_simd_ext", "prim_verified_register_asm_containment_rejects_unjustified_sideeffect_and_unknown_ops_4"),
        ),
    ];

    for (label, src) in cases {
        let src_owned = src.to_string();
        let label_owned = label.to_string();
        let res = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || common::source_frontend::check_sources(&src_owned, &format!("{label_owned}.cinch")))
            .unwrap()
            .join()
            .unwrap();
        let err = res.expect_err(&format!("{label} MUST be rejected by containment"));
        assert!(
            err.contains("containment") || err.contains("unsafe"),
            "{label}: unexpected error: {err}"
        );
    }
}
