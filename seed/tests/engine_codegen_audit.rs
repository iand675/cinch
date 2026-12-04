//! Pure-Cinch LLVM IR hot-loop, cold-path `.shared` outlining, and native
//! Mach-O/ELF machine-code register-spill audit integration test suite for
//! `Engine.Audit`.
//!
//! Routed through `common::drive_with_profile_opts` so the exact same suite
//! runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const STDLIB_PKG: &str = include_str!("../prelude/.cinchpkg");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-engine-codegen-audit-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(
    dir: &Path,
    tag: &str,
    main_src: &str,
    opt_level: Option<u8>,
    expected_code: i32,
) -> (String, String) {
    let entry_name = format!("{tag}.cinch");
    std::fs::write(dir.join(&entry_name), main_src).expect("write audit test source");
    let exe = dir.join(format!("runner-{tag}"));
    let profile = TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..TargetProfile::native()
    };
    let opts = DriverOptions {
        opt_level,
        ..DriverOptions::default()
    };
    common::drive_with_profile_opts(
        Mode::Build,
        StageMode::Refresh,
        dir,
        &entry_name,
        Some(exe.clone()),
        &profile,
        &opts,
    )
    .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));

    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "512M")
        .output()
        .expect("run built audit binary");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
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

fn cinch_escape_path(p: &Path) -> String {
    p.to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
}

// =========================================================================
// 0. Stdlib package registration check
// =========================================================================

#[test]
fn engine_audit_module_registered_in_stdlib_package_manifest() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/.cinchpkg");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Engine.Audit")
        .expect("Engine.Audit missing from seed/prelude/.cinchpkg modules");
    assert_eq!(entry.path, "Engine/Audit.cinch");

    let pos = |name: &str| {
        pkg.order
            .iter()
            .position(|m| m == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/.cinchpkg order"))
    };
    let audit_pos = pos("Engine.Audit");
    assert!(audit_pos > pos("Data.MachO"), "Engine.Audit must appear after Data.MachO");
    assert!(audit_pos > pos("Data.Elf"), "Engine.Audit must appear after Data.Elf");
    assert!(audit_pos > pos("Effect.Test"), "Engine.Audit must appear after Effect.Test");
}

// =========================================================================
// 1. ARM64 Mach-O & x86_64 ELF decoders + negative spill / .shared / alloc tests
// =========================================================================

#[test]
fn engine_audit_arm64_and_x86_64_decoders_and_negative_spill_detection() {
    let dir = fresh_dir("decoders-and-negatives");

    // Assemble a real ARM64 Mach-O object file containing:
    //   - _clean_leaf_arm64: 0 vec spills, 0 GP spills, 2 FP/LR frame ops, 0 BL calls
    //     (includes non-SP Q/D loads/stores to prove zero false positives)
    //   - _spilling_arm64: 4 vec spills (Q/D single + pair), 2 GP spills, 2 FP ops, 1 BL
    //   - _MyMod.hot-fn.shared0: cold-path .shared stub symbol
    let arm_s = dir.join("arm64_fixture.s");
    let arm_o = dir.join("arm64_fixture.o");
    std::fs::write(
        &arm_s,
        r#"
.text
.p2align 2
.globl _clean_leaf_arm64
_clean_leaf_arm64:
    stp x29, x30, [sp, #-16]!
    str q0, [x0, #16]
    ldr q1, [x1, #32]
    stp q2, q3, [x2, #32]
    ldp d4, d5, [x3, #16]
    add x0, x0, x1
    ldp x29, x30, [sp], #16
    ret

.p2align 2
.globl _spilling_arm64
_spilling_arm64:
    stp x29, x30, [sp, #-64]!
    str q0, [sp, #16]
    stp q8, q9, [sp, #32]
    str d8, [sp, #8]
    ldp d8, d9, [sp, #16]
    str x19, [sp, #8]
    ldr x20, [sp, #16]
    bl _clean_leaf_arm64
    ldp x29, x30, [sp], #64
    ret

.p2align 2
.globl "_MyMod.hot-fn.shared0"
"_MyMod.hot-fn.shared0":
    ret
"#,
    )
    .expect("write arm64_fixture.s");

    let arm_cc = Command::new("clang")
        .args(["-target", "arm64-apple-darwin", "-c"])
        .arg(&arm_s)
        .arg("-o")
        .arg(&arm_o)
        .output()
        .expect("assemble arm64 Mach-O fixture");
    assert!(
        arm_cc.status.success(),
        "clang arm64 failed:\n{}",
        String::from_utf8_lossy(&arm_cc.stderr)
    );

    // Assemble a real x86_64 ELF64 object file containing:
    //   - clean_leaf_x86: 0 vec spills, 0 GP spills, 2 FP ops (push/pop rbp), 0 CALLs
    //     (includes non-RSP xmm/ymm moves to prove zero false positives)
    //   - spilling_x86: 3 vec spills (SSE movaps, AVX vmovdqu ymm, AVX-512 vmovdqu64 zmm),
    //     2 GP spills (mov [rsp+8], rax / mov rbx, [rsp+16]), 0 FP ops, 1 direct CALL
    let x86_s = dir.join("x86_64_fixture.s");
    let x86_o = dir.join("x86_64_fixture.o");
    std::fs::write(
        &x86_s,
        r#"
.intel_syntax noprefix
.text
.globl clean_leaf_x86
.type clean_leaf_x86, @function
clean_leaf_x86:
    push rbp
    movaps [rdi+16], xmm0
    vmovdqu [rsi+32], ymm0
    vmovdqu [rbp-32], ymm1
    add rax, rdi
    pop rbp
    ret
.size clean_leaf_x86, .-clean_leaf_x86

.globl spilling_x86
.type spilling_x86, @function
spilling_x86:
    movaps [rsp+16], xmm0
    vmovdqu [rsp+32], ymm0
    vmovdqu64 [rsp+64], zmm0
    mov [rsp+8], rax
    mov rbx, [rsp+16]
    call clean_leaf_x86
    ret
.size spilling_x86, .-spilling_x86
"#,
    )
    .expect("write x86_64_fixture.s");

    let x86_cc = Command::new("clang")
        .args(["-target", "x86_64-unknown-linux-gnu", "-mavx2", "-mavx512f", "-c"])
        .arg(&x86_s)
        .arg("-o")
        .arg(&x86_o)
        .output()
        .expect("assemble x86_64 ELF fixture");
    assert!(
        x86_cc.status.success(),
        "clang x86_64 failed:\n{}",
        String::from_utf8_lossy(&x86_cc.stderr)
    );

    let arm_path = cinch_escape_path(&arm_o);
    let x86_path = cinch_escape_path(&x86_o);

    let cinch_src = format!(
        r#"
module Main where

  import Data.Bool
  import Data.Bytes
  import Data.Int
  import Data.List
  import Data.Nat
  import Data.Option
  import Data.Path
  import Data.Result
  import Data.String
  import Effect.Fs
  import Effect.Test
  import Engine.Audit
  import Relation.Eq
  import Text.Show

  find-fn :: List BinaryFnAudit -> String -> Option BinaryFnAudit
  find-fn fns sym = case fns of
    Nil -> None
    Cons f rest ->
      if bin-fn-symbol f == sym then Some f
      else find-fn rest sym

  is-macho-arm64 :: BinaryAuditReport -> Bool
  is-macho-arm64 rep =
    let f-ok = (case bin-report-format rep of
      FormatMachO -> True
      FormatElf -> False) in
    let a-ok = (case bin-report-arch rep of
      ArchArm64 -> True
      _ -> False) in
    f-ok && a-ok

  is-elf-x8664 :: BinaryAuditReport -> Bool
  is-elf-x8664 rep =
    let f-ok = (case bin-report-format rep of
      FormatElf -> True
      FormatMachO -> False) in
    let a-ok = (case bin-report-arch rep of
      ArchX8664 -> True
      _ -> False) in
    f-ok && a-ok

  -- Minimal synthetic LLVM IR with all 4 HW primitives + 1 hot module
  hw-ir-prelude :: String
  hw-ir-prelude = string-concat-all (
    Cons "define i32 @\"Prim.SimdExt.hw-crc32c-u64.llvm\"(i32 %a, i64 %b) {{\n  %r = call i32 asm \"crc32cx $0, $1, $2\", \"=r,r,r\"(i32 %a, i64 %b)\n  ret i32 %r\n}}\n" (
    Cons "define i128 @\"Prim.SimdExt.simd-u8x16-shuffle.llvm\"(i128 %a, i128 %b) {{\n  %r = call i128 asm \"tbl $0.16b, {{$1.16b}}, $2.16b\", \"=w,w,w\"(i128 %a, i128 %b)\n  ret i128 %r\n}}\n" (
    Cons "define i128 @\"Prim.Wide.simd-1.llvm\"(i128 %x) {{\n  %v = bitcast i128 %x to <16 x i8>\n  ret i128 %x\n}}\n" (
    Cons "define i128 @\"Prim.Wide.simd-2.llvm\"(i128 %x) {{\n  %v = bitcast i128 %x to <4 x i32>\n  ret i128 %x\n}}\n" (
    Cons "define i128 @\"Prim.Wide.simd-3.llvm\"(i128 %x) {{\n  %v = bitcast i128 %x to <2 x i64>\n  ret i128 %x\n}}\n" (
    Cons "define i128 @\"Prim.Wide.simd-4.llvm\"(i128 %x) {{\n  %v = shufflevector <16 x i8> zeroinitializer, <16 x i8> zeroinitializer, <16 x i32> zeroinitializer\n  ret i128 %x\n}}\n" (
    Cons "define i128 @\"Prim.Wide.simd-5.llvm\"(i128 %x) {{\n  %r = xor i128 %x, %x\n  ret i128 %r\n}}\n" (
    Cons "define i128 @\"Prim.Wide.simd-6.llvm\"(i128 %x) {{\n  %r = or i128 %x, %x\n  ret i128 %r\n}}\n" (
    Cons "define i128 @\"Prim.Wide.aes-enc-round.llvm\"(i128 %s, i128 %k) {{\n  %v = bitcast i128 %s to <16 x i8>\n  %a = call <16 x i8> @llvm.aarch64.crypto.aese(<16 x i8> %v, <16 x i8> zeroinitializer)\n  %m = call <16 x i8> @llvm.aarch64.crypto.aesmc(<16 x i8> %a)\n  %r = bitcast <16 x i8> %m to i128\n  ret i128 %r\n}}\n" Nil)))))))))

  synthetic-targets :: List IrAuditTarget
  synthetic-targets =
    Cons (IrAuditTarget "TestMod" "primary" ["hot-loop"] True True) Nil

  test-arm64-macho-decoder :: Bytes -> List Check
  test-arm64-macho-decoder arm-bytes =
    let budgets = (
      Cons (BinarySpillBudget "" "clean_leaf_arm64" 0 0 0 True)
      (Cons (BinarySpillBudget "" "spilling_arm64" 4 2 1 True) Nil)) in
    case audit-native-binary arm-bytes budgets of
      Err e -> Cons (Fail "arm64 Mach-O parse" (binary-audit-error-message e)) Nil
      Ok rep ->
        let base-checks = (
          Cons (assert "arm64 format+arch auto-detected" (is-macho-arm64 rep))
          (Cons (assert "arm64 matching budgets pass" (bin-report-passed rep))
          (Cons (assert-eq "arm64 audited fn count" (2 :: Nat) (bin-report-audited-fns rep)) Nil))) in
        let clean-checks = (case find-fn (bin-report-fns rep) "clean_leaf_arm64" of
          None -> Cons (Fail "clean_leaf_arm64 found" "missing") Nil
          Some f ->
            let st = bin-fn-stats f in
            Cons (assert-eq "clean_leaf_arm64 vec spills == 0" (0 :: Nat) (spill-vec-ops st))
            (Cons (assert-eq "clean_leaf_arm64 gp spills == 0" (0 :: Nat) (spill-gp-ops st))
            (Cons (assert-eq "clean_leaf_arm64 frame ops == 2" (2 :: Nat) (spill-frame-ops st))
            (Cons (assert-eq "clean_leaf_arm64 bl calls == 0" (0 :: Nat) (spill-bl-calls st)) Nil)))) in
        let spill-checks = (case find-fn (bin-report-fns rep) "spilling_arm64" of
          None -> Cons (Fail "spilling_arm64 found" "missing") Nil
          Some f ->
            let st = bin-fn-stats f in
            Cons (assert-eq "spilling_arm64 vec spills == 4" (4 :: Nat) (spill-vec-ops st))
            (Cons (assert-eq "spilling_arm64 gp spills == 2" (2 :: Nat) (spill-gp-ops st))
            (Cons (assert-eq "spilling_arm64 frame ops == 2" (2 :: Nat) (spill-frame-ops st))
            (Cons (assert-eq "spilling_arm64 bl calls == 1" (1 :: Nat) (spill-bl-calls st)) Nil)))) in
        -- Negative test 1: zero-vec-spill budget on spilling_arm64 MUST FAIL
        let neg-vec = (case audit-native-binary arm-bytes (Cons (BinarySpillBudget "" "spilling_arm64" 0 10 10 True) Nil) of
          Err e -> Cons (Fail "arm64 neg-vec parse" (binary-audit-error-message e)) Nil
          Ok r2 -> Cons (refute "arm64 spilling_arm64 fails max-vec=0 budget" (bin-report-passed r2)) Nil) in
        -- Negative test 2: .shared cold-path stub MUST FAIL when forbid-shared == True
        let neg-shared = (case audit-native-binary arm-bytes (Cons (BinarySpillBudget "MyMod" "hot-fn" 0 0 0 True) Nil) of
          Err e -> Cons (Fail "arm64 neg-shared parse" (binary-audit-error-message e)) Nil
          Ok r3 ->
            Cons (refute "arm64 MyMod.hot-fn.shared0 fails forbid-shared=True" (bin-report-passed r3))
            (Cons (assert-eq "arm64 matched .shared stub" (1 :: Nat) (bin-report-audited-fns r3)) Nil)) in
        -- Negative test 3: missing budget symbol MUST FAIL
        let neg-missing = (case audit-native-binary arm-bytes (Cons (BinarySpillBudget "NoSuch" "fn" 0 0 0 True) Nil) of
          Err e -> Cons (Fail "arm64 neg-missing parse" (binary-audit-error-message e)) Nil
          Ok r4 -> Cons (refute "arm64 missing symbol fails audit" (bin-report-passed r4)) Nil) in
        concat-checks base-checks (concat-checks clean-checks (concat-checks spill-checks (concat-checks neg-vec (concat-checks neg-shared neg-missing))))

  test-x8664-elf-decoder :: Bytes -> List Check
  test-x8664-elf-decoder x86-bytes =
    let budgets = (
      Cons (BinarySpillBudget "" "clean_leaf_x86" 0 0 0 True)
      (Cons (BinarySpillBudget "" "spilling_x86" 3 2 1 True) Nil)) in
    case audit-native-binary x86-bytes budgets of
      Err e -> Cons (Fail "x86_64 ELF parse" (binary-audit-error-message e)) Nil
      Ok rep ->
        let base-checks = (
          Cons (assert "x86_64 format+arch auto-detected" (is-elf-x8664 rep))
          (Cons (assert "x86_64 matching budgets pass" (bin-report-passed rep))
          (Cons (assert-eq "x86_64 audited fn count" (2 :: Nat) (bin-report-audited-fns rep)) Nil))) in
        let clean-checks = (case find-fn (bin-report-fns rep) "clean_leaf_x86" of
          None -> Cons (Fail "clean_leaf_x86 found" "missing") Nil
          Some f ->
            let st = bin-fn-stats f in
            Cons (assert-eq "clean_leaf_x86 vec spills == 0" (0 :: Nat) (spill-vec-ops st))
            (Cons (assert-eq "clean_leaf_x86 gp spills == 0" (0 :: Nat) (spill-gp-ops st))
            (Cons (assert-eq "clean_leaf_x86 frame ops == 2" (2 :: Nat) (spill-frame-ops st))
            (Cons (assert-eq "clean_leaf_x86 call count == 0" (0 :: Nat) (spill-bl-calls st)) Nil)))) in
        let spill-checks = (case find-fn (bin-report-fns rep) "spilling_x86" of
          None -> Cons (Fail "spilling_x86 found" "missing") Nil
          Some f ->
            let st = bin-fn-stats f in
            Cons (assert-eq "spilling_x86 vec spills == 3 (SSE+AVX+AVX512)" (3 :: Nat) (spill-vec-ops st))
            (Cons (assert-eq "spilling_x86 gp spills == 2" (2 :: Nat) (spill-gp-ops st))
            (Cons (assert-eq "spilling_x86 call count == 1" (1 :: Nat) (spill-bl-calls st)) Nil))) in
        let neg-vec = (case audit-native-binary x86-bytes (Cons (BinarySpillBudget "" "spilling_x86" 0 10 10 True) Nil) of
          Err e -> Cons (Fail "x86_64 neg-vec parse" (binary-audit-error-message e)) Nil
          Ok r2 -> Cons (refute "x86_64 spilling_x86 fails max-vec=0 budget" (bin-report-passed r2)) Nil) in
        concat-checks base-checks (concat-checks clean-checks (concat-checks spill-checks neg-vec))

  test-llvm-ir-positive-and-negative :: Unit -> List Check
  test-llvm-ir-positive-and-negative _ =
    let clean-ir = (string-concat hw-ir-prelude "define i64 @\"TestMod.hot-loop\"(i64 %x) {{\n  %y = add i64 %x, 1\n  ret i64 %y\n}}\n") in
    let r-clean = audit-llvm-ir (string-to-bytes clean-ir) synthetic-targets in
    let alloc-ir = (string-concat hw-ir-prelude "define i64 @\"TestMod.hot-loop\"(i64 %x) {{\n  %p = call ptr @cinch_alloc(i64 32)\n  ret i64 %x\n}}\n") in
    let r-alloc = audit-llvm-ir (string-to-bytes alloc-ir) synthetic-targets in
    let atomic-ir = (string-concat hw-ir-prelude "define i64 @\"TestMod.hot-loop\"(i64 %x) {{\n  %r = atomicrmw add ptr null, i64 1 monotonic\n  ret i64 %x\n}}\n") in
    let r-atomic = audit-llvm-ir (string-to-bytes atomic-ir) synthetic-targets in
    let apply-ir = (string-concat hw-ir-prelude "define i64 @\"TestMod.hot-loop\"(i64 %x) {{\n  %r = call i64 @cinch_apply(i64 %x)\n  ret i64 %r\n}}\n") in
    let r-apply = audit-llvm-ir (string-to-bytes apply-ir) synthetic-targets in
    let sh-def-ir = (string-concat hw-ir-prelude "define i64 @\"TestMod.hot-loop.shared0\"(i64 %x) {{\n  ret i64 %x\n}}\n") in
    let r-sh-def = audit-llvm-ir (string-to-bytes sh-def-ir) synthetic-targets in
    let sh-call-ir = (string-concat hw-ir-prelude "define i64 @\"TestMod.hot-loop\"(i64 %x) {{\n  %r = call i64 @\"TestMod.hot-loop.shared0\"(i64 %x)\n  ret i64 %r\n}}\n") in
    let r-sh-call = audit-llvm-ir (string-to-bytes sh-call-ir) synthetic-targets in
    Cons (assert "clean IR passes" (ir-report-passed r-clean))
    (Cons (assert "clean IR detects crypto HW" (ir-hw-crypto-active (ir-report-hw-checks r-clean)))
    (Cons (refute "cinch_alloc in hot-loop fails IR audit" (ir-report-passed r-alloc))
    (Cons (assert-eq "cinch_alloc count == 1" (1 :: Nat) (ir-report-allocs r-alloc))
    (Cons (refute "atomicrmw in hot-loop fails IR audit" (ir-report-passed r-atomic))
    (Cons (assert-eq "atomic_rc count == 1" (1 :: Nat) (ir-report-atomic-rc r-atomic))
    (Cons (refute "cinch_apply in hot-loop fails IR audit" (ir-report-passed r-apply))
    (Cons (assert-eq "applies count == 1" (1 :: Nat) (ir-report-applies r-apply))
    (Cons (refute ".shared0 def fails IR audit" (ir-report-passed r-sh-def))
    (Cons (assert-eq "shared_defs == 1" (1 :: Nat) (ir-report-shared-defs r-sh-def))
    (Cons (refute ".shared0 call fails IR audit" (ir-report-passed r-sh-call))
    (Cons (assert-eq "shared_calls == 1" (1 :: Nat) (ir-report-shared-calls r-sh-call)) Nil)))))))))))

  concat-checks :: List Check -> List Check -> List Check
  concat-checks xs ys = concat-rev (reverse xs) ys

  concat-rev :: List Check -> List Check -> List Check
  concat-rev rev-xs ys = case rev-xs of
    Nil -> ys
    Cons x rest -> concat-rev rest (Cons x ys)

  run-all :: forall r. using (io :: Io r) => Unit ->{{IO r}} Int
  run-all _ =
    case fs-read (path-from-string "{arm_path}") of
      Err _ -> 10
      Ok arm-bytes -> case fs-read (path-from-string "{x86_path}") of
        Err _ -> 11
        Ok x86-bytes ->
          let suite = (
            Cons (TestCase "arm64-macho-decoder-and-negatives" (\_ -> test-arm64-macho-decoder arm-bytes))
            (Cons (TestCase "x86_64-elf-decoder-and-negatives" (\_ -> test-x8664-elf-decoder x86-bytes))
            (Cons (TestCase "llvm-ir-positive-and-negatives" test-llvm-ir-positive-and-negative) Nil))) in
          let rep = run-suite suite in
          let _ = ioWrite (string-to-bytes (render-report rep)) in
          if report-ok rep then 0 else 1

  main :: Unit ->{{IO r}} Int
  main _ = with (io = newIO ()) in run-all ()
"#
    );

    let (stdout, _stderr) = build_and_run_leak_checked(&dir, "decoder_suite", &cinch_src, Some(2), 0);
    assert!(
        stdout.contains("3 cases,") && stdout.contains("0 failures"),
        "expected 3 passing Effect.Test cases, got:\n{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 2. Full Engine microbench.cinch LLVM IR + -O3 Native Binary Audit
// =========================================================================

#[test]
fn engine_hot_loop_llvm_ir_and_native_binary_audit() {
    let dir = fresh_dir("microbench-full-audit");
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let microbench_src = manifest_dir.join("../benchmarks/engine/microbench.cinch");
    let staged_src = dir.join("microbench.cinch");
    std::fs::copy(&microbench_src, &staged_src).expect("stage microbench.cinch");

    let out_ll = dir.join("microbench.ll");
    let out_exe = dir.join("microbench_o3");
    let profile = TargetProfile::native();

    // 1. Emit LLVM IR via common::drive_with_profile_opts (works on Rust seed + Stage 3)
    let ir_opts = DriverOptions::default();
    common::drive_with_profile_opts(
        Mode::EmitIr,
        StageMode::Refresh,
        &dir,
        "microbench.cinch",
        Some(out_ll.clone()),
        &profile,
        &ir_opts,
    )
    .unwrap_or_else(|e| panic!("emit-ir microbench.cinch failed:\n{e}"));
    assert!(out_ll.is_file(), "expected emitted LLVM IR at {}", out_ll.display());

    // 2. Build -O3 native Mach-O/ELF binary via common::drive_with_profile_opts
    let o3_opts = DriverOptions {
        opt_level: Some(3),
        ..DriverOptions::default()
    };
    common::drive_with_profile_opts(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "microbench.cinch",
        Some(out_exe.clone()),
        &profile,
        &o3_opts,
    )
    .unwrap_or_else(|e| panic!("build -O3 microbench.cinch failed:\n{e}"));
    assert!(out_exe.is_file(), "expected compiled binary at {}", out_exe.display());

    let ll_path = cinch_escape_path(&out_ll);
    let exe_path = cinch_escape_path(&out_exe);

    // 3. Run pure-Cinch Effect.Test suite auditing BOTH the emitted .ll and -O3 binary
    let auditor_src = format!(
        r#"
module Main where

  import Data.Bool
  import Data.Bytes
  import Data.List
  import Data.Nat
  import Data.Path
  import Data.Result
  import Data.String
  import Effect.Fs
  import Effect.Test
  import Engine.Audit
  import Relation.Eq
  import Text.Show

  audit-native-for-host :: Bytes -> Result BinaryAuditError BinaryAuditReport
  audit-native-for-host bin-bytes =
    case audit-native-binary bin-bytes (engine-default-spill-budgets-for ArchX8664) of
      Err e -> Err e
      Ok probe ->
        let budgets = engine-default-spill-budgets-for (bin-report-arch probe) in
        audit-native-binary bin-bytes budgets

  run-all :: forall r. using (io :: Io r) => Unit ->{{IO r}} Int
  run-all _ =
    case fs-read (path-from-string "{ll_path}") of
      Err _ -> 20
      Ok ir-bytes -> case fs-read (path-from-string "{exe_path}") of
        Err _ -> 21
        Ok bin-bytes ->
          let ir-rep = audit-llvm-ir-default ir-bytes in
          let _ = ioWrite (string-to-bytes (render-ir-audit-report ir-rep)) in
          case audit-native-for-host bin-bytes of
            Err e ->
              let _ = ioWrite (string-to-bytes (string-concat "binary audit error: " (string-concat (binary-audit-error-message e) "\n"))) in
              22
            Ok bin-rep ->
              let _ = ioWrite (string-to-bytes (render-binary-audit-report bin-rep)) in
              let suite = (
                Cons (TestCase "engine-llvm-ir-hot-loop-and-cold-path-audit" (\_ ->
                  Cons (assert "audited >= 16 modules" (ir-report-audited-modules ir-rep >= 16))
                  (Cons (assert "audited >= 150 hot IR fns" (ir-report-audited-hot-fns ir-rep >= 150))
                  (Cons (assert-eq "total allocs == 0" (0 :: Nat) (ir-report-allocs ir-rep))
                  (Cons (assert-eq "total atomic_rc == 0" (0 :: Nat) (ir-report-atomic-rc ir-rep))
                  (Cons (assert-eq "total applies == 0" (0 :: Nat) (ir-report-applies ir-rep))
                  (Cons (assert-eq "total .shared defs in hot targets == 0" (0 :: Nat) (ir-report-shared-defs ir-rep))
                  (Cons (assert-eq "total .shared calls in hot targets == 0" (0 :: Nat) (ir-report-shared-calls ir-rep))
                    (ir-report-to-checks ir-rep)))))))))
                (Cons (TestCase "engine-native-binary-zero-vector-spill-audit" (\_ ->
                  Cons (assert-eq "total vector spills == 0" (0 :: Nat) (bin-report-total-vec-spills bin-rep))
                    (binary-report-to-checks bin-rep))) Nil)) in
              let test-rep = run-suite suite in
              let _ = ioWrite (string-to-bytes (render-report test-rep)) in
              if report-ok test-rep then 0 else 1

  main :: Unit ->{{IO r}} Int
  main _ = with (io = newIO ()) in run-all ()
"#
    );

    let (stdout, _stderr) = build_and_run_leak_checked(&dir, "full_audit_runner", &auditor_src, Some(2), 0);
    println!("{stdout}");
    assert!(
        stdout.contains("2 cases,") && stdout.contains("0 failures"),
        "expected 2 passing Effect.Test cases, got:\n{stdout}"
    );
    assert!(
        stdout.contains("totals: vec_spills=0"),
        "expected 0 vector spills in binary audit output, got:\n{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 3. ARM64 Linux (aarch64-unknown-linux-gnu) ELF64 End-to-End Audit
// =========================================================================

/// Convert a real little-endian ELF64 relocatable object (`ET_REL`) into a linked
/// image (`e_type` = `ET_EXEC` (2) or `ET_DYN` (3)) with non-zero virtual
/// addresses on every `SHF_EXECINSTR` `SHT_PROGBITS` section and matching
/// relocated `st_value` addresses in `.symtab`.
fn relocate_elf64_to_linked_image(obj_bytes: &[u8], new_e_type: u16, base_vaddr: u64) -> Vec<u8> {
    let mut out = obj_bytes.to_vec();
    assert!(out.len() >= 64 && &out[0..4] == b"\x7fELF" && out[4] == 2 && out[5] == 1);

    out[16..18].copy_from_slice(&new_e_type.to_le_bytes());

    let shoff = u64::from_le_bytes(out[40..48].try_into().unwrap()) as usize;
    let shentsize = u16::from_le_bytes(out[58..60].try_into().unwrap()) as usize;
    let shnum = u16::from_le_bytes(out[60..62].try_into().unwrap()) as usize;

    let mut sec_vaddrs = std::collections::HashMap::<u16, u64>::new();
    let mut symtab_range: Option<(usize, usize, usize)> = None;

    for idx in 0..shnum {
        let sh = shoff + idx * shentsize;
        let sh_type = u32::from_le_bytes(out[sh + 4..sh + 8].try_into().unwrap());
        let sh_flags = u64::from_le_bytes(out[sh + 8..sh + 16].try_into().unwrap());
        let sh_offset = u64::from_le_bytes(out[sh + 24..sh + 32].try_into().unwrap()) as usize;
        let sh_size = u64::from_le_bytes(out[sh + 32..sh + 40].try_into().unwrap()) as usize;
        let sh_entsize = u64::from_le_bytes(out[sh + 56..sh + 64].try_into().unwrap()) as usize;

        // SHT_PROGBITS (1) + SHF_EXECINSTR (4) + non-empty
        if sh_type == 1 && (sh_flags & 4) != 0 && sh_size > 0 {
            let vaddr = base_vaddr + (idx as u64) * 0x1000;
            out[sh + 16..sh + 24].copy_from_slice(&vaddr.to_le_bytes());
            sec_vaddrs.insert(idx as u16, vaddr);
        } else if sh_type == 2 {
            // SHT_SYMTAB (2)
            symtab_range = Some((sh_offset, sh_size, sh_entsize.max(24)));
        }
    }

    if let Some((sym_off, sym_sz, entsz)) = symtab_range {
        let count = sym_sz / entsz;
        for i in 1..count {
            let pos = sym_off + i * entsz;
            let shndx = u16::from_le_bytes(out[pos + 6..pos + 8].try_into().unwrap());
            if let Some(&vaddr) = sec_vaddrs.get(&shndx) {
                let old_val = u64::from_le_bytes(out[pos + 8..pos + 16].try_into().unwrap());
                let new_val = old_val + vaddr;
                out[pos + 8..pos + 16].copy_from_slice(&new_val.to_le_bytes());
            }
        }
    }

    out
}

#[test]
fn engine_audit_arm64_linux_elf64_end_to_end() {
    let dir = fresh_dir("arm64-linux-elf64");

    // 1. Real ARM64 Linux ELF64 assembly object with:
    //    - clean_leaf_arm64_elf (0 vec, 0 gp, 2 fp, 0 bl; non-SP Q/D loads/stores)
    //    - spilling_arm64_elf (4 vec, 2 gp, 2 fp, 1 bl) + inline .quad constant pool
    //      triggering $x / $d ARM64 ELF mapping symbols
    //    - unsized_arm64_elf (no .size directive, contains a local .Lmid label before
    //      a vector spill to prove .L* filtering prevents zero-size label truncation)
    //    - MyMod.hot-fn.shared0 (.shared cold-path stub symbol)
    let arm_elf_s = dir.join("arm64_linux_fixture.s");
    let arm_elf_o = dir.join("arm64_linux_fixture.o");
    std::fs::write(
        &arm_elf_s,
        r#"
.text
.p2align 2
.globl clean_leaf_arm64_elf
.type clean_leaf_arm64_elf, @function
clean_leaf_arm64_elf:
    stp x29, x30, [sp, #-16]!
    str q0, [x0, #16]
    ldr q1, [x1, #32]
    stp q2, q3, [x2, #32]
    ldp d4, d5, [x3, #16]
    add x0, x0, x1
    ldp x29, x30, [sp], #16
    ret
.size clean_leaf_arm64_elf, .-clean_leaf_arm64_elf

.p2align 2
.globl spilling_arm64_elf
.type spilling_arm64_elf, @function
spilling_arm64_elf:
    stp x29, x30, [sp, #-80]!
    str q0, [sp, #16]
    stp q8, q9, [sp, #32]
    str d8, [sp, #8]
    ldr q0, [sp, #16]
    str x19, [sp, #64]
    ldr x19, [sp, #64]
    bl helper
    ldp x29, x30, [sp], #80
    ret
.Lconst_pool:
    .quad 0x1122334455667788
.size spilling_arm64_elf, .-spilling_arm64_elf

.p2align 2
.globl unsized_arm64_elf
unsized_arm64_elf:
    stp x29, x30, [sp, #-32]!
    add x0, x0, #1
.Lmid:
    str q1, [sp, #16]
    ldp x29, x30, [sp], #32
    ret

.p2align 2
.globl "MyMod.hot-fn.shared0"
.type "MyMod.hot-fn.shared0", @function
"MyMod.hot-fn.shared0":
    ret
.size "MyMod.hot-fn.shared0", .-"MyMod.hot-fn.shared0"
"#,
    )
    .expect("write arm64_linux_fixture.s");

    let cc_arm_elf = Command::new("clang")
        .args(["-target", "aarch64-unknown-linux-gnu", "-c"])
        .arg(&arm_elf_s)
        .arg("-o")
        .arg(&arm_elf_o)
        .output()
        .expect("assemble ARM64 Linux ELF64 fixture");
    assert!(
        cc_arm_elf.status.success(),
        "clang aarch64-unknown-linux-gnu fixture failed:\n{}",
        String::from_utf8_lossy(&cc_arm_elf.stderr)
    );

    // Derive linked ET_EXEC (VMA 0x401000+) and ET_DYN (VMA 0x10000+) images from the real ELF64 .o
    let rel_bytes = std::fs::read(&arm_elf_o).expect("read arm64_linux_fixture.o");
    let arm_elf_exec = dir.join("arm64_linux_fixture.exec");
    let arm_elf_dyn = dir.join("arm64_linux_fixture.dyn");
    std::fs::write(&arm_elf_exec, relocate_elf64_to_linked_image(&rel_bytes, 2, 0x401000))
        .expect("write ET_EXEC fixture");
    std::fs::write(&arm_elf_dyn, relocate_elf64_to_linked_image(&rel_bytes, 3, 0x10000))
        .expect("write ET_DYN fixture");

    // 2. -ffunction-sections ARM64 Linux ELF64 object (.text.fn_a and .text.fn_b, empty .text)
    let fn_sec_s = dir.join("arm64_fn_sections.s");
    let fn_sec_o = dir.join("arm64_fn_sections.o");
    std::fs::write(
        &fn_sec_s,
        r#"
.section .text.fn_a,"ax",@progbits
.p2align 2
.globl fn_a
.type fn_a, @function
fn_a:
    stp x29, x30, [sp, #-16]!
    add x0, x0, #1
    ldp x29, x30, [sp], #16
    ret
.size fn_a, .-fn_a

.section .text.fn_b,"ax",@progbits
.p2align 2
.globl fn_b
.type fn_b, @function
fn_b:
    stp x29, x30, [sp, #-32]!
    str q0, [sp, #16]
    bl fn_a
    ldp x29, x30, [sp], #32
    ret
.Lfn_b_pool:
    .quad 0x0102030405060708
.size fn_b, .-fn_b
"#,
    )
    .expect("write arm64_fn_sections.s");

    let cc_fn_sec = Command::new("clang")
        .args(["-target", "aarch64-unknown-linux-gnu", "-ffunction-sections", "-c"])
        .arg(&fn_sec_s)
        .arg("-o")
        .arg(&fn_sec_o)
        .output()
        .expect("assemble ARM64 Linux -ffunction-sections fixture");
    assert!(
        cc_fn_sec.status.success(),
        "clang -ffunction-sections failed:\n{}",
        String::from_utf8_lossy(&cc_fn_sec.stderr)
    );

    // 3. Real Cinch Cross-Compiled ARM64 Linux ELF64 Audit on microbench.cinch
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let microbench_src = manifest_dir.join("../benchmarks/engine/microbench.cinch");
    let staged_src = dir.join("microbench.cinch");
    std::fs::copy(&microbench_src, &staged_src).expect("stage microbench.cinch");

    let linux_arm64_ll = dir.join("microbench_aarch64_linux.ll");
    let linux_arm64_o = dir.join("microbench_aarch64_linux.o");
    let linux_arm64_fnsec_o = dir.join("microbench_aarch64_linux_fnsec.o");

    let linux_arm64_opts = DriverOptions {
        target: Some("aarch64-unknown-linux-gnu".to_string()),
        ..DriverOptions::default()
    };
    let linux_arm64_profile = cinch::driver::target_profile(&linux_arm64_opts)
        .expect("derive aarch64-unknown-linux-gnu target profile");

    common::drive_with_profile_opts(
        Mode::EmitIr,
        StageMode::Refresh,
        &dir,
        "microbench.cinch",
        Some(linux_arm64_ll.clone()),
        &linux_arm64_profile,
        &linux_arm64_opts,
    )
    .unwrap_or_else(|e| panic!("emit-ir microbench.cinch for aarch64-unknown-linux-gnu failed:\n{e}"));
    assert!(linux_arm64_ll.is_file(), "expected emitted ARM64 Linux LLVM IR");

    let cc_mb = Command::new("clang")
        .args(["-target", "aarch64-unknown-linux-gnu", "-O3", "-c"])
        .arg(&linux_arm64_ll)
        .arg("-o")
        .arg(&linux_arm64_o)
        .output()
        .expect("cross-compile microbench.ll to ARM64 Linux ELF64");
    assert!(
        cc_mb.status.success(),
        "clang -target aarch64-unknown-linux-gnu -O3 -c microbench.ll failed:\n{}",
        String::from_utf8_lossy(&cc_mb.stderr)
    );

    let cc_mb_fnsec = Command::new("clang")
        .args(["-target", "aarch64-unknown-linux-gnu", "-O3", "-ffunction-sections", "-c"])
        .arg(&linux_arm64_ll)
        .arg("-o")
        .arg(&linux_arm64_fnsec_o)
        .output()
        .expect("cross-compile microbench.ll with -ffunction-sections to ARM64 Linux ELF64");
    assert!(
        cc_mb_fnsec.status.success(),
        "clang -target aarch64-unknown-linux-gnu -O3 -ffunction-sections -c microbench.ll failed:\n{}",
        String::from_utf8_lossy(&cc_mb_fnsec.stderr)
    );

    let rel_path = cinch_escape_path(&arm_elf_o);
    let exec_path = cinch_escape_path(&arm_elf_exec);
    let dyn_path = cinch_escape_path(&arm_elf_dyn);
    let fnsec_path = cinch_escape_path(&fn_sec_o);
    let mb_o_path = cinch_escape_path(&linux_arm64_o);
    let mb_fnsec_path = cinch_escape_path(&linux_arm64_fnsec_o);

    let auditor_src = format!(
        r#"
module Main where

  import Data.Bool
  import Data.Bytes
  import Data.Int
  import Data.List
  import Data.Nat
  import Data.Option
  import Data.Path
  import Data.Result
  import Data.String
  import Effect.Fs
  import Effect.Test
  import Engine.Audit
  import Relation.Eq
  import Text.Show

  find-fn :: List BinaryFnAudit -> String -> Option BinaryFnAudit
  find-fn fns sym = case fns of
    Nil -> None
    Cons f rest ->
      if bin-fn-symbol f == sym then Some f
      else find-fn rest sym

  count-shared :: List BinaryFnAudit -> Nat -> Nat
  count-shared fns acc = case fns of
    Nil -> acc
    Cons f rest ->
      count-shared rest (if bin-fn-is-shared f then acc + 1 else acc)

  is-elf-arm64 :: BinaryAuditReport -> Bool
  is-elf-arm64 rep =
    let f-ok = (case bin-report-format rep of
      FormatElf -> True
      FormatMachO -> False) in
    let a-ok = (case bin-report-arch rep of
      ArchArm64 -> True
      _ -> False) in
    f-ok && a-ok

  concat-checks :: List Check -> List Check -> List Check
  concat-checks xs ys = concat-rev (reverse xs) ys

  concat-rev :: List Check -> List Check -> List Check
  concat-rev rev-xs ys = case rev-xs of
    Nil -> ys
    Cons x rest -> concat-rev rest (Cons x ys)

  check-fixture-image :: String -> Bytes -> List Check
  check-fixture-image tag bytes =
    let budgets = (
      Cons (BinarySpillBudget "" "clean_leaf_arm64_elf" 0 0 0 True)
      (Cons (BinarySpillBudget "" "spilling_arm64_elf" 4 2 1 True)
      (Cons (BinarySpillBudget "" "unsized_arm64_elf" 1 0 0 True) Nil))) in
    case audit-native-binary bytes budgets of
      Err e -> Cons (Fail (string-concat tag " parse") (binary-audit-error-message e)) Nil
      Ok rep ->
        let base-checks = (
          Cons (assert (string-concat tag " FormatElf+ArchArm64 auto-detected") (is-elf-arm64 rep))
          (Cons (assert (string-concat tag " matching budgets pass") (bin-report-passed rep))
          (Cons (assert-eq (string-concat tag " total text symbols == 4 ($x/$d/.L* filtered)") (4 :: Nat) (bin-report-total-symbols rep))
          (Cons (assert-eq (string-concat tag " audited fn count == 3") (3 :: Nat) (bin-report-audited-fns rep)) Nil)))) in
        let clean-checks = (case find-fn (bin-report-fns rep) "clean_leaf_arm64_elf" of
          None -> Cons (Fail (string-concat tag " clean_leaf_arm64_elf found") "missing") Nil
          Some f ->
            let st = bin-fn-stats f in
            Cons (assert-eq (string-concat tag " clean vec == 0") (0 :: Nat) (spill-vec-ops st))
            (Cons (assert-eq (string-concat tag " clean gp == 0") (0 :: Nat) (spill-gp-ops st))
            (Cons (assert-eq (string-concat tag " clean fp == 2") (2 :: Nat) (spill-frame-ops st))
            (Cons (assert-eq (string-concat tag " clean bl == 0") (0 :: Nat) (spill-bl-calls st)) Nil)))) in
        let spill-checks = (case find-fn (bin-report-fns rep) "spilling_arm64_elf" of
          None -> Cons (Fail (string-concat tag " spilling_arm64_elf found") "missing") Nil
          Some f ->
            let st = bin-fn-stats f in
            Cons (assert-eq (string-concat tag " spill vec == 4") (4 :: Nat) (spill-vec-ops st))
            (Cons (assert-eq (string-concat tag " spill gp == 2") (2 :: Nat) (spill-gp-ops st))
            (Cons (assert-eq (string-concat tag " spill fp == 2") (2 :: Nat) (spill-frame-ops st))
            (Cons (assert-eq (string-concat tag " spill bl == 1") (1 :: Nat) (spill-bl-calls st)) Nil)))) in
        let unsized-checks = (case find-fn (bin-report-fns rep) "unsized_arm64_elf" of
          None -> Cons (Fail (string-concat tag " unsized_arm64_elf found") "missing") Nil
          Some f ->
            let st = bin-fn-stats f in
            Cons (assert-eq (string-concat tag " unsized vec == 1 (not truncated at .Lmid)") (1 :: Nat) (spill-vec-ops st))
            (Cons (assert-eq (string-concat tag " unsized gp == 0") (0 :: Nat) (spill-gp-ops st))
            (Cons (assert-eq (string-concat tag " unsized fp == 2") (2 :: Nat) (spill-frame-ops st))
            (Cons (assert-eq (string-concat tag " unsized bl == 0") (0 :: Nat) (spill-bl-calls st)) Nil)))) in
        let neg-vec = (case audit-native-binary bytes (Cons (BinarySpillBudget "" "spilling_arm64_elf" 0 10 10 True) Nil) of
          Err e -> Cons (Fail (string-concat tag " neg-vec parse") (binary-audit-error-message e)) Nil
          Ok r2 -> Cons (refute (string-concat tag " spilling_arm64_elf fails max-vec=0") (bin-report-passed r2)) Nil) in
        let neg-shared = (case audit-native-binary bytes (Cons (BinarySpillBudget "MyMod" "hot-fn" 0 0 0 True) Nil) of
          Err e -> Cons (Fail (string-concat tag " neg-shared parse") (binary-audit-error-message e)) Nil
          Ok r3 ->
            Cons (refute (string-concat tag " .shared stub fails forbid-shared=True") (bin-report-passed r3))
            (Cons (assert-eq (string-concat tag " matched .shared stub == 1") (1 :: Nat) (bin-report-audited-fns r3)) Nil)) in
        concat-checks base-checks (concat-checks clean-checks (concat-checks spill-checks (concat-checks unsized-checks (concat-checks neg-vec neg-shared))))

  check-fn-sections :: Bytes -> List Check
  check-fn-sections bytes =
    let budgets = (
      Cons (BinarySpillBudget "" "fn_a" 0 0 0 True)
      (Cons (BinarySpillBudget "" "fn_b" 1 0 1 True) Nil)) in
    case audit-native-binary bytes budgets of
      Err e -> Cons (Fail "fn-sections parse" (binary-audit-error-message e)) Nil
      Ok rep ->
        let base-checks = (
          Cons (assert "fn-sections FormatElf+ArchArm64" (is-elf-arm64 rep))
          (Cons (assert "fn-sections matching budgets pass" (bin-report-passed rep))
          (Cons (assert-eq "fn-sections total symbols == 2 ($x filtered)" (2 :: Nat) (bin-report-total-symbols rep))
          (Cons (assert-eq "fn-sections audited fns == 2" (2 :: Nat) (bin-report-audited-fns rep)) Nil)))) in
        let fn-a-checks = (case find-fn (bin-report-fns rep) "fn_a" of
          None -> Cons (Fail "fn_a found" "missing") Nil
          Some f ->
            let st = bin-fn-stats f in
            Cons (assert-eq "fn_a vec == 0" (0 :: Nat) (spill-vec-ops st))
            (Cons (assert-eq "fn_a fp == 2" (2 :: Nat) (spill-frame-ops st))
            (Cons (assert-eq "fn_a bl == 0" (0 :: Nat) (spill-bl-calls st)) Nil))) in
        let fn-b-checks = (case find-fn (bin-report-fns rep) "fn_b" of
          None -> Cons (Fail "fn_b found" "missing") Nil
          Some f ->
            let st = bin-fn-stats f in
            Cons (assert-eq "fn_b vec == 1" (1 :: Nat) (spill-vec-ops st))
            (Cons (assert-eq "fn_b fp == 2" (2 :: Nat) (spill-frame-ops st))
            (Cons (assert-eq "fn_b bl == 1" (1 :: Nat) (spill-bl-calls st)) Nil))) in
        let neg-b = (case audit-native-binary bytes (Cons (BinarySpillBudget "" "fn_b" 0 10 10 True) Nil) of
          Err e -> Cons (Fail "fn-sections neg-b parse" (binary-audit-error-message e)) Nil
          Ok r2 -> Cons (refute "fn_b fails max-vec=0 budget" (bin-report-passed r2)) Nil) in
        concat-checks base-checks (concat-checks fn-a-checks (concat-checks fn-b-checks neg-b))

  check-microbench-elf :: String -> Bytes -> Result BinaryAuditError (BinaryAuditReport, List Check)
  check-microbench-elf tag bytes =
    case audit-native-binary bytes (engine-default-spill-budgets-for ArchArm64) of
      Err e -> Err e
      Ok rep ->
        let shared-cnt = count-shared (bin-report-fns rep) 0 in
        let checks = (
          Cons (assert (string-concat tag " FormatElf+ArchArm64") (is-elf-arm64 rep))
          (Cons (assert (string-concat tag " audited >= 9 engine fns") (bin-report-audited-fns rep >= 9))
          (Cons (assert-eq (string-concat tag " total vector spills == 0") (0 :: Nat) (bin-report-total-vec-spills rep))
          (Cons (assert-eq (string-concat tag " total .shared stubs == 0") (0 :: Nat) shared-cnt)
            (binary-report-to-checks rep))))) in
        Ok (rep, checks)

  run-all :: forall r. using (io :: Io r) => Unit ->{{IO r}} Int
  run-all _ =
    case fs-read (path-from-string "{rel_path}") of
      Err _ -> 30
      Ok rel-bytes -> case fs-read (path-from-string "{exec_path}") of
        Err _ -> 31
        Ok exec-bytes -> case fs-read (path-from-string "{dyn_path}") of
          Err _ -> 32
          Ok dyn-bytes -> case fs-read (path-from-string "{fnsec_path}") of
            Err _ -> 33
            Ok fnsec-bytes -> case fs-read (path-from-string "{mb_o_path}") of
              Err _ -> 34
              Ok mb-bytes -> case fs-read (path-from-string "{mb_fnsec_path}") of
                Err _ -> 35
                Ok mb-fnsec-bytes -> case check-microbench-elf "microbench-elf" mb-bytes of
                  Err e ->
                    let _ = ioWrite (string-to-bytes (string-concat "microbench-elf error: " (string-concat (binary-audit-error-message e) "\n"))) in
                    36
                  Ok mb-pair -> case mb-pair of
                    (mb-rep, mb-checks) ->
                      let _ = ioWrite (string-to-bytes (string-concat "=== ARM64 Linux ELF64 microbench.o ===\n" (render-binary-audit-report mb-rep))) in
                      case check-microbench-elf "microbench-fnsec" mb-fnsec-bytes of
                        Err e ->
                          let _ = ioWrite (string-to-bytes (string-concat "microbench-fnsec error: " (string-concat (binary-audit-error-message e) "\n"))) in
                          37
                        Ok fn-pair -> case fn-pair of
                          (fn-rep, fn-checks) ->
                            let _ = ioWrite (string-to-bytes (string-concat "=== ARM64 Linux ELF64 -ffunction-sections microbench.o ===\n" (render-binary-audit-report fn-rep))) in
                            let suite = (
                              Cons (TestCase "arm64-linux-elf64-rel" (\_ -> check-fixture-image "ET_REL" rel-bytes))
                              (Cons (TestCase "arm64-linux-elf64-exec" (\_ -> check-fixture-image "ET_EXEC" exec-bytes))
                              (Cons (TestCase "arm64-linux-elf64-dyn" (\_ -> check-fixture-image "ET_DYN" dyn-bytes))
                              (Cons (TestCase "arm64-linux-elf64-function-sections" (\_ -> check-fn-sections fnsec-bytes))
                              (Cons (TestCase "arm64-linux-elf64-microbench-o3" (\_ -> mb-checks))
                              (Cons (TestCase "arm64-linux-elf64-microbench-o3-fnsec" (\_ -> fn-checks)) Nil)))))) in
                            let test-rep = run-suite suite in
                            let _ = ioWrite (string-to-bytes (render-report test-rep)) in
                            if report-ok test-rep then 0 else 1

  main :: Unit ->{{IO r}} Int
  main _ = with (io = newIO ()) in run-all ()
"#
    );

    let (stdout, _stderr) =
        build_and_run_leak_checked(&dir, "arm64_linux_elf64_suite", &auditor_src, Some(2), 0);
    println!("{stdout}");
    assert!(
        stdout.contains("6 cases,") && stdout.contains("0 failures"),
        "expected 6 passing ARM64 Linux ELF64 Effect.Test cases, got:\n{stdout}"
    );
    assert!(
        stdout.contains("ELF/arm64,") && stdout.contains("totals: vec_spills=0"),
        "expected ELF/arm64 with 0 vector spills in output, got:\n{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn engine_audit_arm64_elf_fixture_positive_and_refusal_budgets() {
    let dir = fresh_dir("arm64-elf-budget-boundaries");
    let assembly = dir.join("budgets.s");
    let object = dir.join("budgets.o");
    std::fs::write(&assembly, r#"
.text
.p2align 2
.globl clean_leaf
.type clean_leaf, %function
clean_leaf:
    stp x29, x30, [sp, #-16]!
    str q0, [x0, #16]
    ldp x29, x30, [sp], #16
    ret
.size clean_leaf, .-clean_leaf
.globl spilling_leaf
.type spilling_leaf, %function
spilling_leaf:
    sub sp, sp, #32
    str q0, [sp]
    ldr q1, [sp]
    str x19, [sp, #16]
    ldr x20, [sp, #16]
    bl clean_leaf
    add sp, sp, #32
    ret
.size spilling_leaf, .-spilling_leaf
.globl "Audit.hot.shared0"
.type "Audit.hot.shared0", %function
"Audit.hot.shared0":
    ret
.size "Audit.hot.shared0", .-"Audit.hot.shared0"
"#).expect("write actual ARM64 ELF assembly");
    let assembled = Command::new("clang")
        .args(["-target", "aarch64-unknown-linux-gnu", "-c"])
        .arg(&assembly).arg("-o").arg(&object).output().expect("assemble ARM64 ELF");
    assert!(assembled.status.success(), "{}", String::from_utf8_lossy(&assembled.stderr));
    let path = cinch_escape_path(&object);
    let source = format!(r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.List
  import Data.Option
  import Data.Path
  import Data.Result
  import Engine.Audit
  import Effect.Fs

  refused :: Bytes -> BinarySpillBudget -> Bool
  refused bytes budget = case audit-native-binary bytes [budget] of
    Err _ -> False
    Ok report -> not (bin-report-passed report)

  accepted :: Bytes -> Bool
  accepted bytes = case audit-native-binary bytes [
        BinarySpillBudget "" "clean_leaf" 0 0 0 True,
        BinarySpillBudget "" "spilling_leaf" 2 2 1 True] of
    Err _ -> False
    Ok report ->
      let format-ok = (case bin-report-format report of FormatElf -> True; _ -> False) in
      let arch-ok = (case bin-report-arch report of ArchArm64 -> True; _ -> False) in
      format-ok && arch-ok && bin-report-passed report

  main :: Unit ->{{IO r}} Int
  main _ = with (io = newIO ()) in case fs-read (path-from-string "{path}") of
    Err _ -> 2
    Ok bytes ->
      let positive = accepted bytes in
      let vector = refused bytes (BinarySpillBudget "" "spilling_leaf" 0 2 1 True) in
      let general = refused bytes (BinarySpillBudget "" "spilling_leaf" 2 0 1 True) in
      let calls = refused bytes (BinarySpillBudget "" "spilling_leaf" 2 2 0 True) in
      let cold = refused bytes (BinarySpillBudget "Audit" "hot" 0 0 0 True) in
      let missing = refused bytes (BinarySpillBudget "" "missing_leaf" 0 0 0 True) in
      if positive && vector && general && calls && cold && missing then 0 else 1
"#);
    build_and_run_leak_checked(&dir, "arm64_elf_budget_boundaries", &source, Some(2), 0);
    let _ = std::fs::remove_dir_all(&dir);
}
