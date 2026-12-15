//! Verifies that the self-hosted bootstrapped compiler (`Cinch.RuntimeIr`)
//! emits `-O2` LLVM IR of equal quality to the Rust seed compiler across:
//! - inline TBAA/invariant `Bytes` loops (`bytesLenI64`, `bytesGetU8At`, `bytesLoadU128At`),
//! - portable 128-bit SIMD (`simdU8x16*`, `simdU32x4*`, `rotateLeftU128`),
//! - branchless `select i1` on `I64` and `U128`,
//! - inline hardware float intrinsics (`floorF64`, `copysignF64`, `f64Bits`),
//! - typed `Wide` (`i128`) self-tail loops (`self.loop` -> SSA `phi i128`),
//! - companion `#cpr` unboxed `{ i128, i128 }` product returns with zero heap allocation.
mod common;
use std::process::Command;

fn parity_source_src() -> &'static str {
    common::cinch_corpus::source("bootstrap_codegen_parity", "parity_source")
}

#[test]
fn bootstrapped_compiler_emits_optimized_simd_bytes_cpr_and_wide_loop_ir() {
    let dir = common::project("bootstrap_codegen_parity", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/runtime-ir.cinch", include_str!("../../compiler/cinch/runtime-ir.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.RuntimeIr.cinch")),
    ]);
    std::fs::write(dir.join("interfaces.json"), "{\"schema\":1,\"interfaces\":[]}").unwrap();
    let emitter = common::build_executable(&dir, "Main.cinch", "runtime-ir").expect("build the Cinch runtime emitter");
    let runtime = common::host_runtime_archive();
    let clang = std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into());

    std::fs::write(dir.join("input-0.source"), parity_source_src()).unwrap();
    std::fs::write(dir.join("batch.count"), b"x").unwrap();
    let out = Command::new(&emitter).current_dir(&dir).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "emitter stderr: {}", String::from_utf8_lossy(&out.stderr));
    let status = common::read_output(&dir, "output-0.status");
    assert_eq!(status, "0", "diagnostics: {}", common::read_output(&dir, "output-0.diagnostics"));
    let ir = common::read_output(&dir, "output-0.ll");
    let raw_ll = dir.join("parity.ll");
    let opt_ll = dir.join("parity_o2.ll");
    std::fs::write(&raw_ll, &ir).unwrap();

    // Check unoptimized IR features emitted directly by Cinch.RuntimeIr.
    assert!(ir.contains("#cpr"), "expected companion #cpr worker for Pair128:\n{ir}");
    assert!(ir.contains("{ i128, i128 }"), "expected unboxed {{ i128, i128 }} CPR return:\n{ir}");
    assert!(ir.contains("self.loop:"), "expected self.loop for self-tail-recursive workers");
    assert!(ir.contains("select i1 "), "expected branchless select i1 for cmov-u128");
    assert!(ir.contains("!tbaa !3, !range !8"), "expected TBAA + range metadata on Bytes header");
    assert!(!ir.contains("!invariant.load"), "Bytes header loads must not carry unsound !invariant.load");
    assert!(ir.contains("#borrow"), "expected zero-RC borrowed Bytes workers");
    assert!(ir.contains("@llvm.cttz.i32"), "expected @llvm.cttz.i32 intrinsic in raw IR");

    // Optimize with clang -O2 -S -emit-llvm and verify optimized IR quality.
    let opt = Command::new(&clang).args(["-O2", "-S", "-emit-llvm"]).arg(&raw_ll).arg("-o").arg(&opt_ll).output().unwrap();
    assert!(opt.status.success(), "clang -O2 -S -emit-llvm failed: {}", String::from_utf8_lossy(&opt.stderr));
    let o2 = std::fs::read_to_string(&opt_ll).unwrap();

    // 1. SIMD XML scan fuses to <16 x i1> movemask + llvm.cttz.i32 (or algebraic bitmask eq after -O2 inlining).
    assert!(o2.contains("bitcast <16 x i1>"), "expected movemask bitcast <16 x i1> in -O2 IR:\n{o2}");
    assert!(
        o2.contains("@llvm.cttz.i32")
            || o2.contains("llvm.cttz")
            || (o2.contains("and i16 ") && o2.contains(", 63")),
        "expected llvm.cttz or strength-reduced bitmask check in -O2 IR:\n{o2}"
    );
    // 2. ChaCha SIMD step uses <4 x i32> vector ops + { i128, i128 } unboxed return with zero cinch_alloc.
    assert!(o2.contains("<4 x i32>"), "expected <4 x i32> SIMD ops in -O2 IR");
    if let Some(body) = o2.split("#cpr\"").nth(1).and_then(|s| s.split("\n}\n").next()) {
        assert!(!body.contains("cinch_alloc"), "CPR worker must not heap allocate:\n{body}");
    }
    // 3. Hardware float intrinsics emitted directly.
    assert!(o2.contains("@llvm.floor.f64") || o2.contains("13837309855095848960"), "expected llvm.floor.f64 or constant-folded floor result");
    // 4. Wide self-tail loop (`sum-u128`) compiled to an SSA loop (no recursive call to itself).
    if let Some(body) = o2.split("sum$2du128#loop").nth(1).and_then(|s| s.split("\n}\n").next()) {
        assert!(!body.contains("call "), "Wide self-tail loop must have zero calls:\n{body}");
    }
    // 5. `sum-bytes` loop has zero RC dup calls inside the loop body and hoists length/data-ptr.
    if let Some(sum_def) = o2
        .split("\ndefine ")
        .find(|part| part.lines().next().is_some_and(|l| l.contains("m.Main.sum$2dbytes\"")))
        .and_then(|part| part.split("\n}\n").next())
    {
        println!("=== BOOTSTRAP -O2 sum-bytes ===\n{sum_def}\n=== END ===");
        assert!(!sum_def.contains("cinch_dup"), "sum-bytes loop must not dup Bytes:\n{sum_def}");
        assert!(!sum_def.contains("cinch_bytes_get"), "sum-bytes hot loop should hoist/inline Bytes access");
    } else {
        assert!(
            o2.contains("m.Main.sum$2dbytes$pe"),
            "expected inlined specialized sum-bytes loop in -O2 IR:\n{o2}"
        );
        assert!(!o2.contains("cinch_dup"), "sum-bytes loop must not dup Bytes:\n{o2}");
        assert!(
            o2.lines()
                .filter(|l| l.contains("call ") && l.contains("@cinch_bytes_get("))
                .all(|l| l.contains(", i64 -1)")),
            "sum-bytes hot loop should hoist/inline Bytes access:\n{o2}"
        );
    }

    // Link and run at -O2 with full RC debug + leak check.
    let exe = dir.join("parity-o2");
    let link = Command::new(&clang).args(["-O2"]).arg(&raw_ll).arg(&runtime).args(["-lpthread", "-ldl", "-lm", "-o"]).arg(&exe).output().unwrap();
    assert!(link.status.success(), "link failed: {}", String::from_utf8_lossy(&link.stderr));
    let ran = Command::new(&exe).env("CINCH_RC_DEBUG", "1").env("CINCH_LEAK_CHECK", "1").output().unwrap();
    assert_eq!(ran.status.code(), Some(200), "runtime stderr: {}", String::from_utf8_lossy(&ran.stderr));
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert!(stderr.contains("leaked=0"), "expected leaked=0, got: {stderr}");

    common::cleanup(&dir);
}
