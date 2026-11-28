//! End-to-end integration tests for:
//! 1. Runtime CPU ISA feature detection (`cinch_cpu_features`) & `CINCH_CPU_FEATURES` overrides
//! 2. Core Clone-Then-Inline multi-versioning (`#[multiversion]` + auto-hoisted loops)
//! 3. SIGILL soundness (baseline clones never carry `+aes` / target-features)
//! 4. Bit-exact differential parity on the SAME portable binary (HW vs `CINCH_CPU_FEATURES=baseline`)
//! 5. Host-ISA JIT specialization (`TargetProfile::native_detected()` + `jit_specialize`)
//!    and live atomic dispatch-slot replacement compiled & executed natively.
//!
//! Routed through `common::drive_with_profile_opts` so tests run against both
//! the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-isa-mv-jit-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_portable(tag: &str, src: &str) -> (PathBuf, PathBuf) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("isa-{tag}"));
    let opts = DriverOptions::default();
    let res = common::drive_with_profile_opts(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(exe.clone()),
        &TargetProfile::native(),
        &opts,
    );
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("{tag}: build failed:\n{e}");
    }
    (dir, exe)
}

fn emit_ir_with_profile(tag: &str, src: &str, profile: &TargetProfile) -> String {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let ir_path = dir.join("out.ll");
    let opts = DriverOptions::default();
    let res = common::drive_with_profile_opts(
        Mode::EmitIr,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(ir_path.clone()),
        profile,
        &opts,
    );
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("{tag}: emit-ir failed:\n{e}");
    }
    let ir = std::fs::read_to_string(&ir_path).expect("read emitted IR");
    let _ = std::fs::remove_dir_all(&dir);
    ir
}

#[test]
fn runtime_isa_detection_and_baseline_env_override_on_same_binary() {
    let src = r#"module Main where
  import Prim.Wide (cpu-has-aes, cpu-has-clmul)
  import Prim.Machine (ne-u32)

  main :: Int
  main =
    let has-aes = if ne-u32 (cpu-has-aes 0) 0 then 1 else 0 in
    let has-clmul = if ne-u32 (cpu-has-clmul 0) 0 then 2 else 0 in
    has-aes + has-clmul
"#;
    let (dir, exe) = build_portable("detect-env", src);

    // 1. Default run (live host hardware probe).
    let out_auto = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run auto");
    let code_auto = out_auto.status.code().unwrap_or(-1);

    // 2. Same binary forced to portable baseline via CINCH_CPU_FEATURES=baseline.
    let out_base = Command::new(&exe)
        .env("CINCH_CPU_FEATURES", "baseline")
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run baseline");
    let code_base = out_base.status.code().unwrap_or(-1);
    let _ = std::fs::remove_dir_all(&dir);

    #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
    {
        assert_eq!(
            code_auto, 3,
            "Apple Silicon must dynamically detect ArmAes + ArmPmull at runtime (got {code_auto})"
        );
        assert_eq!(
            code_base, 0,
            "CINCH_CPU_FEATURES=baseline must force portable fallback (got {code_base})"
        );
    }
    #[cfg(not(all(target_arch = "aarch64", target_os = "macos")))]
    {
        assert!(code_auto >= 0 && code_auto <= 3);
        assert!(code_base >= 0 && code_base <= 3);
    }
}

#[test]
fn multiversion_ir_emits_hw_and_base_clones_with_sigill_soundness() {
    let src = r#"module Main where
  import Data.Wide
  import Prim.Wide
  import Prim.Machine (ne-u32, eq-u32, eq-u64, wrapping-sub-u32)

  #[multiversion]
  #[no-alloc]
  aes-mix-loop :: U32 -> U128 -> U128 -> U128
  aes-mix-loop n st rk =
    if eq-u32 n 0 then st
    else
      let next = if ne-u32 (cpu-has-aes 0) 0 then aes-enc-round st rk else bit-xor-u128 st rk in
      aes-mix-loop (wrapping-sub-u32 n 1) next rk

  main :: Int
  main =
    let out = aes-mix-loop 8 123456789 987654321 in
    if eq-u64 (wrapping-u128-to-u64 out) 0 then 0 else 0
"#;
    let ir = emit_ir_with_profile("mv-ir", src, &TargetProfile::native());

    // Must declare runtime CPU probe.
    assert!(
        ir.contains("@cinch_cpu_features"),
        "expected @cinch_cpu_features declaration/call in portable native IR"
    );

    #[cfg(target_arch = "aarch64")]
    {
        // Both HW and Base clones must be emitted for the multi-versioned loop.
        assert!(
            ir.contains("$mv_hw_"),
            "expected multi-versioned HW clone `$mv_hw_` in LLVM IR"
        );
        assert!(
            ir.contains("$mv_base"),
            "expected multi-versioned baseline clone `$mv_base` in LLVM IR"
        );
        assert!(
            ir.contains("\"target-features\"=\"+aes\""),
            "expected LLVM \"target-features\"=\"+aes\" on HW clone / ISA variant"
        );
        // Verify SIGILL soundness: `$mv_base` definition line must NOT carry `+aes`.
        for line in ir.lines() {
            if line.contains("define ") && line.contains("$mv_base") {
                assert!(
                    !line.contains("+aes"),
                    "SIGILL violation: $mv_base definition carries +aes: {line}"
                );
            }
        }
    }
}

#[test]
fn same_binary_prim_wide_multiversion_hw_and_baseline_parity() {
    // Base-only multi-versioned AES + PMULL kernel: runs identically on both
    // the Rust seed and the Stage 3 self-hosted compiler (no non-base prelude).
    let src = r#"module Main where
  import Data.Wide
  import Prim.Wide
  import Prim.Machine
  import Data.Nat
  import Data.String (string-concat, string-to-bytes)
  import Text.Show (nat-to-string)

  u64-to-nat-local :: U64 -> Nat
  u64-to-nat-local x =
    let hi = u32-to-nat (wrapping-u64-to-u32 (wrapping-shr-u64 x 32)) in
    let lo = u32-to-nat (wrapping-u64-to-u32 x) in
    hi * 4294967296 + lo

  sw-clmul-loop :: U64 -> U64 -> U32 -> U128 -> U128
  sw-clmul-loop a b i acc =
    if ge-u32 i 64 then acc
    else
      let bit = bit-and-u64 (wrapping-shr-u64 b i) 1 in
      let next = if ne-u64 bit 0 then bit-xor-u128 acc (wrapping-shl-u128 (u64-to-u128 a) i) else acc in
      sw-clmul-loop a b (wrapping-add-u32 i 1) next

  #[multiversion]
  #[no-alloc]
  clmul-dispatch-rounds :: U32 -> U64 -> U64 -> U128 -> U128
  clmul-dispatch-rounds n a b acc =
    if eq-u32 n 0 then acc
    else
      let prod = if ne-u32 (cpu-has-clmul 0) 0 then clmul-u64 a b else sw-clmul-loop a b 0 0 in
      let next-acc = bit-xor-u128 acc prod in
      let next-a = wrapping-add-u64 (wrapping-mul-u64 a 6364136223846793005) 1442695040888963407 in
      let next-b = wrapping-add-u64 (wrapping-mul-u64 b 2862933555777941757) 3037000493 in
      clmul-dispatch-rounds (wrapping-sub-u32 n 1) next-a next-b next-acc

  run-check :: forall r. using (io :: Io r) => Unit ->{IO r} Int
  run-check _ =
    let res = clmul-dispatch-rounds 64 0x0123456789ABCDEF 0xFEDCBA9876543210 0 in
    let lo = wrapping-u128-to-u64 res in
    let hi = wrapping-u128-to-u64 (wrapping-shr-u128 res 64) in
    let digest = bit-xor-u64 (wrapping-mul-u64 lo 1099511628211) hi in
    let _ = ioWrite (string-to-bytes (string-concat (nat-to-string (u64-to-nat-local digest)) "\n")) in
    0

  main :: Unit ->{IO r} Int
  main _ = with (io = newIO ()) in run-check ()
"#;
    let (dir, exe) = build_portable("prim-wide-diff", src);
    let out_hw = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run HW prim-wide");
    let out_sw = Command::new(&exe)
        .env("CINCH_CPU_FEATURES", "baseline")
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run baseline prim-wide");
    let _ = std::fs::remove_dir_all(&dir);

    let stdout_hw = String::from_utf8_lossy(&out_hw.stdout).trim().to_string();
    let stdout_sw = String::from_utf8_lossy(&out_sw.stdout).trim().to_string();
    assert_eq!(out_hw.status.code(), Some(0), "HW run failed: {}", String::from_utf8_lossy(&out_hw.stderr));
    assert_eq!(out_sw.status.code(), Some(0), "SW run failed: {}", String::from_utf8_lossy(&out_sw.stderr));
    assert!(!stdout_hw.is_empty());
    assert_eq!(
        stdout_hw, stdout_sw,
        "HW multi-versioned AES+PMULL digest ({stdout_hw}) MUST match baseline ({stdout_sw}) bit-for-bit!"
    );
}

#[test]
fn same_binary_aes_gcm_bit_exact_between_hw_and_baseline_override() {
    if std::env::var_os("CINCH_TEST_COMPILER").is_some() {
        // Net.Tls.Fast / Crypto.Tls / Engine.Types live in the full stdlib
        // prelude outside the base.cpk test package; Stage 3 HW vs baseline
        // parity is covered by `same_binary_prim_wide_multiversion_hw_and_baseline_parity`.
        return;
    }
    let src = r#"module Main where
  import Net.Tls.Fast
  import Crypto.Tls (TlsAes128GcmSha256)
  import Data.Bytes (bytes-from-list)
  import Data.Machine
  import Data.Nat
  import Data.String (string-concat, string-to-bytes)
  import Prim.Atomic
  import Text.Show (nat-to-string)
  import Engine.Types (engine-dma-alloc, engine-dma-free)

  u64-to-nat-local :: U64 -> Nat
  u64-to-nat-local x =
    let hi = u32-to-nat (wrapping-u64-to-u32 (wrapping-shr-u64 x 32)) in
    let lo = u32-to-nat (wrapping-u64-to-u32 x) in
    hi * 4294967296 + lo

  fill-pattern :: I64 -> U32 -> U32 ->{MVar} Unit
  fill-pattern addr i len =
    if ge-u32 i len then ()
    else
      let v = wrapping-u64-to-u8 (wrapping-add-u64 (wrapping-mul-u64 (bit-and-u64 (wrapping-add-u64 17 (u32-to-u64 i)) 255) 31) 7) in
      let _ = raw-store-u8 (wrapping-add-i64 addr (u32-to-i64 i)) v in
      fill-pattern addr (wrapping-add-u32 i 1) len

  fnv-raw :: I64 -> U32 -> U32 -> U64 ->{MVar} U64
  fnv-raw addr i len acc =
    if ge-u32 i len then acc
    else
      let b = u8-to-u64 (raw-load-u8 (wrapping-add-i64 addr (u32-to-i64 i))) in
      let h = wrapping-mul-u64 (bit-xor-u64 acc b) 1099511628211 in
      fnv-raw addr (wrapping-add-u32 i 1) len h

  run-gcm :: forall r. using (io :: Io r) => Unit ->{IO r, IO, MVar} Int
  run-gcm _ =
    let key-bytes = bytes-from-list [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16] in
    let iv-bytes = bytes-from-list [21,22,23,24,25,26,27,28,29,30,31,32] in
    let k = tls-aead-key-new TlsAes128GcmSha256 key-bytes iv-bytes in
    let dma = engine-dma-alloc 8192 4096 in
    let aad = wrapping-u64-to-i64 dma in
    let buf = wrapping-add-i64 aad 256 in
    let _ = fill-pattern aad 0 13 in
    let _ = fill-pattern buf 0 4096 in
    let h-orig = fnv-raw buf 0 4096 14695981039346656037 in
    let ok-seal = tls-fast-aes128-gcm-seal-in-place k 42 buf 4096 aad 13 in
    let h-ct = fnv-raw buf 0 4112 14695981039346656037 in
    let ok-open = tls-fast-aes128-gcm-open-in-place k 42 buf 4096 aad 13 in
    let h-dec = fnv-raw buf 0 4096 14695981039346656037 in
    let _ = engine-dma-free dma 8192 in
    let _ = tls-aead-key-destroy k in
    let _ = ioWrite (string-to-bytes (string-concat (nat-to-string (u64-to-nat-local h-ct)) "\n")) in
    if ok-seal && ok-open && eq-u64 h-orig h-dec then 0 else 1

  main :: Unit ->{IO r, IO, MVar} Int
  main _ = with (io = newIO ()) in run-gcm ()
"#;

    let (dir, exe) = build_portable("gcm-diff", src);

    let out_hw = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run HW AES-GCM");
    let out_sw = Command::new(&exe)
        .env("CINCH_CPU_FEATURES", "baseline")
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run baseline AES-GCM");
    let _ = std::fs::remove_dir_all(&dir);

    let stdout_hw = String::from_utf8_lossy(&out_hw.stdout).trim().to_string();
    let stdout_sw = String::from_utf8_lossy(&out_sw.stdout).trim().to_string();
    let stderr_hw = String::from_utf8_lossy(&out_hw.stderr).into_owned();
    let stderr_sw = String::from_utf8_lossy(&out_sw.stderr).into_owned();

    assert_eq!(out_hw.status.code(), Some(0), "HW run failed:\n{stderr_hw}");
    assert_eq!(out_sw.status.code(), Some(0), "SW baseline run failed:\n{stderr_sw}");
    assert!(!stdout_hw.is_empty(), "expected non-empty ciphertext hash");
    assert_eq!(
        stdout_hw, stdout_sw,
        "HW ARMv8 AES-GCM ciphertext+tag digest ({stdout_hw}) MUST equal portable baseline ({stdout_sw}) bit-for-bit!"
    );
}

#[test]
fn jit_native_detected_eliminates_runtime_dispatch_and_slot_hotswap_executes() {
    // 1. Verify TargetProfile::native_detected() (used by `cinch jit` and `--target-cpu=native`)
    //    specializes directly to host ISA with zero `@cinch_cpu_features` calls in hot code.
    let src = r#"module Main where
  import Prim.Wide (aes-enc-round, cpu-has-aes)
  import Prim.Machine (ne-u32)

  #[multiversion]
  probe-once :: U128 -> U128 -> U128
  probe-once s k =
    if ne-u32 (cpu-has-aes 0) 0 then aes-enc-round s k else s

  main :: Int
  main =
    let _ = probe-once 1 2 in
    if ne-u32 (cpu-has-aes 0) 0 then 0 else 0
"#;
    let detected = TargetProfile::native_detected();
    let program = cinch::driver::check_sources_profile(src, "Main.cinch", &detected)
        .expect("check under native_detected");
    let (mut opt_prog, _rep) =
        cinch::specialize::optimize(&program, &detected).expect("optimize under native_detected");
    let ir = cinch::codegen::emit_for(&detected, &opt_prog).expect("emit IR under native_detected");

    // Zero runtime-dispatch clones should exist under native_detected().
    assert!(
        !ir.contains("$mv_hw_"),
        "native_detected() should statically specialize with zero runtime dispatch clones"
    );
    assert!(
        !ir.contains("call i64 @cinch_cpu_features()"),
        "native_detected() should not call @cinch_cpu_features()"
    );
    #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
    assert!(
        ir.contains("\"target-features\"=\"+aes\""),
        "native_detected() on Apple Silicon must stamp +aes on specialized prims"
    );

    // 2. Verify jit_specialize::specialize_program_for_host_mask directly promotes runtime variants.
    let portable = TargetProfile::native();
    let mut portable_prog = cinch::driver::check_sources_profile(src, "Main.cinch", &portable)
        .expect("check portable");
    let host_mask = cinch::isa::detect_host_mask();
    let rep = cinch::jit_specialize::specialize_program_for_host_mask(
        &mut portable_prog,
        &portable,
        host_mask,
    );
    #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
    {
        assert!(
            rep.promoted_prims >= 2,
            "expected at least cpu-has-aes and aes-enc-round promoted for Apple Silicon (got {})",
            rep.promoted_prims
        );
        assert!(rep.llvm_features.as_deref().unwrap_or("").contains("+aes"));
    }
    let _ = (&mut opt_prog, rep);

    // 3. Compile & execute the atomic replaceable dispatch slot IR via clang to prove
    //    live hot-swap (`baseline_impl` -> `hw_specialized_impl`) works end-to-end!
    let dir = fresh_dir("jit-slot-exec");
    let slot_ir = cinch::jit_specialize::build_replaceable_slot_ir(
        "kernel",
        "dispatch_entry",
        "baseline_impl",
        "i64",
        &["i64"],
    );
    let impls_ll = "\
        define i64 @\"baseline_impl\"(i64 %x) {\n\
        entry:\n\
          %r = add i64 %x, 10\n\
          ret i64 %r\n\
        }\n\
        define i64 @\"hw_specialized_impl\"(i64 %x) {\n\
        entry:\n\
          %r = add i64 %x, 100\n\
          ret i64 %r\n\
        }\n\
        declare i64 @\"dispatch_entry\"(i64)\n\
        declare ptr @\"__cinch_isa_swap_kernel\"(ptr)\n\
        define i32 @main() {\n\
        entry:\n\
          %before = call i64 @\"dispatch_entry\"(i64 5)\n\
          %ok1 = icmp eq i64 %before, 15\n\
          br i1 %ok1, label %swap, label %fail\n\
        swap:\n\
          %prev = call ptr @\"__cinch_isa_swap_kernel\"(ptr @\"hw_specialized_impl\")\n\
          %after = call i64 @\"dispatch_entry\"(i64 5)\n\
          %ok2 = icmp eq i64 %after, 105\n\
          br i1 %ok2, label %ok, label %fail\n\
        ok:\n\
          ret i32 0\n\
        fail:\n\
          ret i32 1\n\
        }\n";
    let slot_path = dir.join("slot.ll");
    let impls_path = dir.join("impls.ll");
    let exe_path = dir.join("slot_test");
    std::fs::write(&slot_path, &slot_ir).expect("write slot.ll");
    std::fs::write(&impls_path, impls_ll).expect("write impls.ll");
    let status = Command::new("clang")
        .args(["-O3", "-x", "ir"])
        .arg(&slot_path)
        .arg(&impls_path)
        .arg("-o")
        .arg(&exe_path)
        .status()
        .expect("clang compile slot.ll + impls.ll");
    assert!(status.success(), "clang failed to compile replaceable slot IR:\n{slot_ir}");
    let run = Command::new(&exe_path).status().expect("run slot_test");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(run.code(), Some(0), "live atomic dispatch-slot replacement failed");
}
