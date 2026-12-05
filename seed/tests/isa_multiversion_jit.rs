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

#[test]
fn live_sme2_sha3_sha2_multi_tier_bit_exact_and_zero_leaks() {
    if std::env::var_os("CINCH_TEST_COMPILER").is_some() {
        // Stage 3 test harnesses link against the pinned pre-lane `base.cpk` and
        // pinned `libcinchruntime.a` until main integration bumps the pin; Stage 3
        // direct multi-tier ISA IR + execution parity is covered by
        // `stage3_direct_multi_tier_wide_isa_ir_and_execution_parity`.
        return;
    }
    // Verifies live ArmSme2 (512-bit Streaming SVE2+xar) vs intermediate ArmSme
    // vs intermediate ArmAes vs portable baseline on the SAME binary!
    let src = r#"module Main where
  import Data.Wide
  import Prim.Wide
  import Prim.Machine
  import Data.Nat
  import Data.String (string-concat, string-to-bytes)
  import Text.Show (nat-to-string)

  foreign import ccall "cinch_engine_dma_alloc" test-dma-alloc :: U64 -> U64 ->{IO} U64
  foreign import ccall "cinch_engine_dma_free" test-dma-free :: U64 -> U64 ->{IO} Unit

  prim raw-store-u8 :: I64 -> U8 ->{MVar} Unit where
    unsafe llvm {
      %p = inttoptr i64 %0 to ptr
      store i8 %1, ptr %p, align 1
      ret void
    }

  prim raw-load-u8 :: I64 ->{MVar} U8 where
    unsafe llvm {
      %p = inttoptr i64 %0 to ptr
      %v = load i8, ptr %p, align 1
      ret i8 %v
    }

  u64-to-nat-local :: U64 -> Nat
  u64-to-nat-local x =
    let hi = u32-to-nat (wrapping-u64-to-u32 (wrapping-shr-u64 x 32)) in
    let lo = u32-to-nat (wrapping-u64-to-u32 x) in
    hi * 4294967296 + lo

  fill-buf :: I64 -> U64 -> U64 ->{MVar} Unit
  fill-buf p i n =
    if ge-u64 i n then ()
    else
      let v = wrapping-u64-to-u8 (wrapping-add-u64 (wrapping-mul-u64 i 13) 7) in
      let _ = raw-store-u8 (wrapping-add-i64 p (wrapping-u64-to-i64 i)) v in
      fill-buf p (wrapping-add-u64 i 1) n

  fnv-buf :: I64 -> U64 -> U64 -> U64 ->{MVar} U64
  fnv-buf p i n acc =
    if ge-u64 i n then acc
    else
      let b = u8-to-u64 (raw-load-u8 (wrapping-add-i64 p (wrapping-u64-to-i64 i))) in
      let h = wrapping-mul-u64 (bit-xor-u64 acc b) 1099511628211 in
      fnv-buf p (wrapping-add-u64 i 1) n h

  #[multiversion]
  #[no-alloc]
  sha-and-clmul-rounds :: U32 -> U128 -> U128 -> U128 -> U128
  sha-and-clmul-rounds n a b c =
    if eq-u32 n 0 then a
    else
      let eor = simd-eor3-u128 a b c in
      let xar = simd-xar-u64x2 eor c 7 in
      let s0 = sha256-su0-u128 eor xar in
      let s1 = sha256-su1-u128 s0 eor xar in
      let h1 = sha256-h-u128 eor xar s1 in
      let h2 = sha256-h2-u128 xar eor s1 in
      let ch = clmul-u64-hi h1 h2 in
      let clh = clmul-u64-lo-hi h1 h2 in
      let next-a = bit-xor-u128 (bit-xor-u128 h1 h2) (bit-xor-u128 ch clh) in
      sha-and-clmul-rounds (wrapping-sub-u32 n 1) next-a h1 h2

  run-wide :: forall r. using (io :: Io r) => Unit ->{IO r, IO, MVar} Int
  run-wide _ =
    let mix = sha-and-clmul-rounds 16 0x11223344556677889900aabbccddeeff 0x0102030405060708090a0b0c0d0e0f10 0xf0e0d0c0b0a090807060504030201000 in
    let dma = test-dma-alloc 32768 4096 in
    let key = wrapping-u64-to-i64 dma in
    let nonce = wrapping-add-i64 key 64 in
    let buf = wrapping-add-i64 key 256 in
    let _ = fill-buf key 0 32 in
    let _ = fill-buf nonce 0 12 in
    let _ = fill-buf buf 0 16417 in
    let _ = wide-xor-mask-dma buf 16417 0x11223344 in
    let h1 = fnv-buf buf 0 16417 14695981039346656037 in
    let _ = raw-store-u8 (wrapping-add-i64 buf 12345) 0xFE in
    let pos = wide-find-byte-dma buf 16417 0xFE in
    let _ = wide-chacha20-xor-blocks-dma key nonce buf 16417 1 in
    let h2 = fnv-buf buf 0 16417 h1 in
    let _ = wide-vpclmul4x buf key (wrapping-add-i64 buf 16600) in
    let h3 = fnv-buf (wrapping-add-i64 buf 16600) 0 64 h2 in
    let _ = test-dma-free dma 32768 in
    let digest = bit-xor-u64 (bit-xor-u64 h3 pos) (bit-xor-u64 (wrapping-u128-to-u64 mix) (wrapping-u128-to-u64 (wrapping-shr-u128 mix 64))) in
    let _ = ioWrite (string-to-bytes (string-concat (nat-to-string (u64-to-nat-local digest)) "\n")) in
    if eq-u64 pos 12345 then 0 else 2

  main :: Unit ->{IO r, IO, MVar} Int
  main _ = with (io = newIO ()) in run-wide ()
"#;
    let (dir, exe) = build_portable("wide-multi-tier", src);
    let tiers = [
        ("auto", None),
        ("sme1_tier", Some("ArmSme,ArmSha3,ArmSha2,ArmAes")),
        ("arm_aes_only", Some("ArmAes")),
        ("baseline", Some("baseline")),
    ];
    let mut digests = Vec::new();
    for (label, override_val) in tiers {
        let mut cmd = Command::new(&exe);
        cmd.env("CINCH_RC_DEBUG", "1").env("CINCH_LEAK_CHECK", "1");
        if let Some(val) = override_val {
            cmd.env("CINCH_CPU_FEATURES", val);
        }
        let out = cmd.output().expect("run multi-tier binary");
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        assert_eq!(
            out.status.code(),
            Some(0),
            "tier `{label}` failed (rc={:?}):\n{stderr}",
            out.status.code()
        );
        assert!(
            stderr.contains("leaked=0"),
            "tier `{label}` leaked memory:\n{stderr}"
        );
        assert!(!stdout.is_empty(), "tier `{label}` produced empty digest");
        digests.push((label, stdout));
    }
    let _ = std::fs::remove_dir_all(&dir);
    let expected = &digests[0].1;
    for (label, got) in &digests[1..] {
        assert_eq!(
            got, expected,
            "tier `{label}` digest ({got}) != auto digest ({expected})"
        );
    }
}

#[test]
fn cross_compile_x86_64_and_linux_aarch64_wide_isa_assembly_verified() {
    if std::env::var_os("CINCH_TEST_COMPILER").is_some() {
        // Cross-target `emit-ir --target` exercises seed cross-profile lowering.
        return;
    }
    let src = r#"module Main where
  import Prim.Wide
  import Prim.SimdExt
  import Prim.Machine

  #[multiversion]
  #[no-alloc]
  exercise-wide :: I64 -> I64 -> I64 -> U64 -> U128 -> U128 -> U128 ->{MVar} U64
  exercise-wide k n b len x y z =
    let eor = simd-eor3-u128 x y z in
    let sh = sha256-rnds2-u128 eor y z in
    let sh2 = sha256-h-u128 sh y z in
    let c1 = clmul-u64-hi sh2 x in
    let c2 = clmul-u64-lo-hi c1 y in
    let crc = hw-crc32c-u64 0 (u32-to-u64 (cpu-has-avx512 0)) in
    let _ = wide-xor-mask-dma b len 0x11223344 in
    let pos = wide-find-byte-dma b len 0x0A in
    let _ = wide-chacha20-xor-blocks-dma k n b len 1 in
    let _ = wide-vaes4x-round b k n in
    let _ = wide-vpclmul4x b k n in
    let _ = c2 in
    wrapping-add-u64 pos (u32-to-u64 crc)

  main :: Unit ->{MVar} Int
  main _ =
    let r = exercise-wide 0 0 0 0 1 2 3 in
    if eq-u64 r 0 then 0 else 1
"#;

    let targets: &[(&str, &[&str])] = &[
        (
            "x86_64-unknown-linux-gnu",
            &[
                "vaesenc",
                "vpclmulqdq",
                "vpxor",
                "vpxorq",
                "vpcmpeqb",
                "kmovq",
                "vpmovmskb",
                "vprold",
                "sha256rnds2",
                "pclmulqdq",
                "crc32q",
                "cinch_cpu_features",
            ],
        ),
        (
            "aarch64-unknown-linux-gnu",
            &[
                "smstart",
                "smstop",
                "ld1b",
                "cmpeq",
                "brkb",
                "cntp",
                "xar",
                "sha256h",
                "pmull",
                "crc32cx",
                "cinch_cpu_features",
            ],
        ),
    ];

    for &(triple, required_tokens) in targets {
        let arch = if triple.starts_with("x86_64") { "x86_64" } else { "aarch64" };
        let profile = TargetProfile {
            name: triple.to_string(),
            triple: triple.to_string(),
            arch: arch.to_string(),
            os: "linux".to_string(),
            libc: "glibc".to_string(),
            ..TargetProfile::native()
        };
        let ir = emit_ir_with_profile(&format!("xcompile-{triple}"), src, &profile);
        assert!(
            ir.contains("@cinch_cpu_features"),
            "{triple}: IR missing runtime @cinch_cpu_features dispatch"
        );
        // Verify SIGILL soundness: no `$mv_base` definition carries ISA target-features.
        for line in ir.lines() {
            if line.contains("define ") && line.contains("$mv_base") {
                assert!(
                    !line.contains("target-features"),
                    "{triple}: SIGILL violation: $mv_base carries target-features: {line}"
                );
            }
        }
        // Verify `#[no-alloc]` function did not get `.shared0` outlined.
        assert!(
            !ir.contains("exercise-wide.shared"),
            "{triple}: #[no-alloc] function should not be .shared-outlined"
        );
        let dir = fresh_dir(&format!("clang-{triple}"));
        let ir_path = dir.join("out.ll");
        let asm_path = dir.join("out.s");
        std::fs::write(&ir_path, &ir).expect("write ir");
        let status = Command::new("clang")
            .args(["-O3", &format!("--target={triple}"), "-x", "ir"])
            .arg(&ir_path)
            .args(["-S", "-o"])
            .arg(&asm_path)
            .output()
            .expect("invoke clang");
        assert!(
            status.status.success(),
            "{triple}: clang -O3 -S failed:\n{}",
            String::from_utf8_lossy(&status.stderr)
        );
        let asm = std::fs::read_to_string(&asm_path).expect("read asm");
        let _ = std::fs::remove_dir_all(&dir);
        for tok in required_tokens {
            assert!(
                asm.contains(tok),
                "{triple}: expected `{tok}` in cross-compiled assembly"
            );
        }
    }
}

#[test]
fn stage3_direct_multi_tier_wide_isa_ir_and_execution_parity() {
    // Runs on BOTH Rust seed AND Stage 3 self-hosted compiler (zero dependency on
    // post-pin `base.cpk` exports!). Declares multi-tier `ArmSme2` / `ArmSme` /
    // `ArmSve2` / `ArmSha3` / `ArmSha2` / baseline prims directly in source and
    // verifies:
    //   1. Both seed and Stage 3 emit `"target-features"="+sme2"`, `"+sme"`,
    //      `"+sve2"`, `"+sha3"`, `"+sha2"` with SIGILL-sound `$mv_base` and
    //      descending-specificity runtime dispatch via `@cinch_cpu_features()`.
    //   2. Native execution produces bit-exact results across `auto`, `ArmSha3`,
    //      and `baseline` with zero leaks.
    let src = r#"module Main where
  import Data.Wide
  import Prim.Machine
  import Data.Nat
  import Data.String (string-concat, string-to-bytes)
  import Text.Show (nat-to-string)

  signature ArmSme where
    sme-ev :: Unit -> Unit

  signature ArmSme2 where
    sme2-ev :: Unit -> Unit

  signature ArmSve2 where
    sve2-ev :: Unit -> Unit

  signature ArmSha3 where
    sha3-ev :: Unit -> Unit

  signature ArmSha2 where
    sha2-ev :: Unit -> Unit

  prim local-eor3 :: U128 -> U128 -> U128 -> U128 where
    llvm {
      %va = bitcast i128 %0 to <16 x i8>
      %vb = bitcast i128 %1 to <16 x i8>
      %vc = bitcast i128 %2 to <16 x i8>
      %t = xor <16 x i8> %va, %vb
      %vr = xor <16 x i8> %t, %vc
      %r = bitcast <16 x i8> %vr to i128
      ret i128 %r
    } when arch aarch64 when Available ArmSha3 justify verify
    llvm {
      %t = xor i128 %0, %1
      %r = xor i128 %t, %2
      ret i128 %r
    } justify verify

  prim local-multi-tier :: U64 -> U64 where
    unsafe llvm {
      %r = add i64 %0, 1
      ret i64 %r
    } when arch aarch64 when Available ArmSve2 when not (Available ArmSme) when not (Available ArmSme2)
    unsafe llvm {
      %r = add i64 %0, 1
      ret i64 %r
    } when arch aarch64 when Available ArmSme when not (Available ArmSme2)
    unsafe llvm {
      %r = add i64 %0, 1
      ret i64 %r
    } when arch aarch64 when Available ArmSme2
    unsafe llvm {
      %r = add i64 %0, 1
      ret i64 %r
    }

  prim local-sha2-probe :: U64 -> U64 where
    llvm {
      %r = xor i64 %0, 305419896
      ret i64 %r
    } when arch aarch64 when Available ArmSha2
    llvm {
      %r = xor i64 %0, 305419896
      ret i64 %r
    }

  u64-to-nat-local :: U64 -> Nat
  u64-to-nat-local x =
    let hi = u32-to-nat (wrapping-u64-to-u32 (wrapping-shr-u64 x 32)) in
    let lo = u32-to-nat (wrapping-u64-to-u32 x) in
    hi * 4294967296 + lo

  #[multiversion]
  #[no-alloc]
  mix-tiers :: U32 -> U128 -> U128 -> U128 -> U64
  mix-tiers n a b c =
    if eq-u32 n 0 then
      local-multi-tier (local-sha2-probe (wrapping-u128-to-u64 a))
    else
      let e = local-eor3 a b c in
      mix-tiers (wrapping-sub-u32 n 1) e c a

  run-test :: forall r. using (io :: Io r) => Unit ->{IO r} Int
  run-test _ =
    let v = mix-tiers 32 0x11223344556677889900aabbccddeeff 0x0102030405060708090a0b0c0d0e0f10 0xf0e0d0c0b0a090807060504030201000 in
    let _ = ioWrite (string-to-bytes (string-concat (nat-to-string (u64-to-nat-local v)) "\n")) in
    0

  main :: Unit ->{IO r} Int
  main _ = with (io = newIO ()) in run-test ()
"#;

    // 1. Check emitted IR from active compiler (seed OR Stage 3).
    let ir = emit_ir_with_profile("stage3-wide-ir", src, &TargetProfile::native());
    assert!(
        ir.contains("@cinch_cpu_features"),
        "expected @cinch_cpu_features in IR"
    );
    #[cfg(target_arch = "aarch64")]
    {
        for feat in ["+sme2", "+sme", "+sve2", "+sha3", "+sha2"] {
            assert!(
                ir.contains(feat),
                "expected LLVM target-feature `{feat}` in IR"
            );
        }
        // Verify SIGILL soundness: `$mv_base` must not carry ISA target-features.
        for line in ir.lines() {
            if line.contains("define ") && line.contains("$mv_base") {
                assert!(
                    !line.contains("target-features"),
                    "SIGILL violation on $mv_base: {line}"
                );
            }
        }
    }

    // 2. Build & run natively across tiers (seed AND Stage 3!).
    let (dir, exe) = build_portable("stage3-wide-run", src);
    let mut outs = Vec::new();
    for (label, env_val) in [("auto", None), ("sha3", Some("ArmSha3")), ("baseline", Some("baseline"))] {
        let mut cmd = Command::new(&exe);
        cmd.env("CINCH_RC_DEBUG", "1").env("CINCH_LEAK_CHECK", "1");
        if let Some(v) = env_val {
            cmd.env("CINCH_CPU_FEATURES", v);
        }
        let out = cmd.output().expect("run stage3-wide-run");
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        assert_eq!(out.status.code(), Some(0), "{label} failed (status={:?}):\n{stderr}", out.status);
        assert!(!stdout.is_empty(), "{label} empty output");
        outs.push((label, stdout));
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(outs[0].1, outs[1].1, "auto != sha3");
    assert_eq!(outs[0].1, outs[2].1, "auto != baseline");
}

#[test]
fn endianness_api_and_per_arch_cpu_features_parity() {
    let src = r#"module Main where
  import Data.Bytes
  import Data.Machine
  import Data.Nat
  import Data.String (string-concat, string-to-bytes)
  import Prim.Wide (ArmLse, ArmSha512, Avx512Dq, Adx, cpu-has-sme-fa64)
  import Text.Show (nat-to-string)

  prim probe-lse-or-adx :: U32 -> U32 where
    llvm {
      ret i32 1
    } when arch aarch64 when Available ArmLse
    llvm {
      ret i32 2
    } when arch x86_64 when Available Adx
    llvm {
      ret i32 0
    }

  run-test :: forall r. using (io :: Io r) => Unit ->{IO r} Int
  run-test _ =
    let le = if target-is-little-endian && not target-is-big-endian && target-endian == TargetLittleEndian then 1 else 0 in
    let r16 = if eq-u16 (u16-from-be (u16-to-be 4660)) 4660 && eq-u16 (u16-to-be 4660) 13330 then 1 else 0 in
    let r32 = if eq-u32 (u32-from-be (u32-to-be 305419896)) 305419896 && eq-u32 (u32-to-be 305419896) 2018915346 then 1 else 0 in
    let r64 = if eq-u64 (u64-from-le (u64-to-le 81985529216486895)) 81985529216486895 then 1 else 0 in
    let _fa = cpu-has-sme-fa64 0 in
    let _hw = probe-lse-or-adx 0 in
    let ok = le + r16 + r32 + r64 in
    let _ = ioWrite (string-to-bytes (string-concat (nat-to-string ok) "\n")) in
    if ok == 4 then 0 else 1

  main :: Unit ->{IO r} Int
  main _ = with (io = newIO ()) in run-test ()
"#;

    let (dir, exe) = build_portable("endian-per-arch", src);
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run endian-per-arch");
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(0), "endian-per-arch failed:\n{stderr}");
    assert_eq!(stdout, "4");

    // Verify big-endian cross-IR emits `ret i8 1` for `target-big-endian`.
    let mut profile = TargetProfile::native();
    profile.name = "powerpc64-unknown-linux-gnu".into();
    profile.triple = "powerpc64-unknown-linux-gnu".into();
    profile.arch = "powerpc64".into();
    profile.os = "linux".into();
    profile.libc = "glibc".into();
    profile.endian = "big".into();
    let ir = emit_ir_with_profile("endian-be-ir", src, &profile);
    assert!(
        ir.contains("define ") && ir.contains("ret i8 1"),
        "expected big-endian IR to select `when endian big` (`ret i8 1`)"
    );
}

#[test]
fn live_arm_sha512_and_lse_atomics_bit_exact_parity() {
    let src = r#"module Main where
  import Data.Bytes
  import Data.Machine
  import Data.Nat
  import Data.String (string-concat, string-to-bytes)
  import Engine.Types (engine-dma-alloc, engine-dma-free)
  import Prim.Atomic
  import Text.Hex (hex-encode)
  import Text.Sha512 (sha512-sum, sha384-sum, sha512t256-sum)
  import Text.Show (nat-to-string)

  run-test :: forall r. using (io :: Io r) => Unit ->{IO r, IO, MVar} Int
  run-test _ =
    let msg = string-to-bytes "The quick brown fox jumps over the lazy dog. 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef" in
    let d512 = hex-encode (sha512-sum msg) in
    let d384 = hex-encode (sha384-sum msg) in
    let d256 = hex-encode (sha512t256-sum msg) in
    let dma = engine-dma-alloc 4096 4096 in
    let addr = wrapping-u64-to-i64 dma in
    let _ = atomic-store-release-i64 addr 10 in
    let prev1 = atomic-fetch-add-acqrel-i64 addr 5 in
    let ok1 = atomic-cas-acqrel-i64 addr 15 42 in
    let prev2 = atomic-swap-acqrel-i64 addr 99 in
    let final-v = atomic-load-acquire-i64 addr in
    let _ = engine-dma-free dma 4096 in
    let a-ok = if prev1 == 10 && ok1 && prev2 == 42 && final-v == 99 then 1 else 0 in
    let line = string-concat d512 (string-concat ":" (string-concat d384 (string-concat ":" (string-concat d256 (string-concat ":" (string-concat (nat-to-string a-ok) "\n")))))) in
    let _ = ioWrite (string-to-bytes line) in
    if a-ok == 1 then 0 else 1

  main :: Unit ->{IO r, IO, MVar} Int
  main _ = with (io = newIO ()) in run-test ()
"#;

    let ir = emit_ir_with_profile("sha512-lse-ir", src, &TargetProfile::native());
    #[cfg(target_arch = "aarch64")]
    {
        if std::env::var_os("CINCH_TEST_OBJECTS").is_some() {
            // Stage 3 encodes `-` as `$2d` in local workers and `\XX` hex escapes
            // in external `library.o` symbols (whose `$isa_1000` clones contain `sha512h`).
            let has_sha512_h = ir.contains("Prim.Wide.sha512-h-u128")
                || ir.contains(r"\50\72\69\6D\2E\57\69\64\65\2E\73\68\61\35\31\32\2D\68\2D\75\31\32\38");
            let has_sha512_su0 = ir.contains("Prim.Wide.sha512-su0-u128")
                || ir.contains(r"\50\72\69\6D\2E\57\69\64\65\2E\73\68\61\35\31\32\2D\73\75\30\2D\75\31\32\38");
            assert!(
                ir.contains("$mv_hw_4096")
                    && ir.contains("\"target-features\"=\"+sha3\"")
                    && has_sha512_h
                    && has_sha512_su0,
                "expected Stage 3 multiversion IR to emit ArmSha512 $mv_hw_4096 (+sha3) and call Prim.Wide SHA-512 symbols in library object"
            );
        } else {
            assert!(
                ir.contains("sha512h ") && ir.contains("sha512h2 ") && ir.contains("sha512su0 ") && ir.contains("sha512su1 "),
                "expected ARMv8.2 SHA-512 hardware instructions in aarch64 IR"
            );
        }
        assert!(
            ir.contains("+lse"),
            "expected ARMv8.1 LSE `+lse` target-feature for atomic RMW/CAS clones in aarch64 IR"
        );
    }

    let (dir, exe) = build_portable("sha512-lse-run", src);
    let mut outs = Vec::new();
    for (label, env_val) in [("auto", None), ("baseline", Some("baseline"))] {
        let mut cmd = Command::new(&exe);
        cmd.env("CINCH_RC_DEBUG", "1").env("CINCH_LEAK_CHECK", "1");
        if let Some(v) = env_val {
            cmd.env("CINCH_CPU_FEATURES", v);
        }
        let out = cmd.output().expect("run sha512-lse-run");
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(0), "{label} failed (status={:?}):\n{stderr}", out.status);
        assert!(stdout.ends_with(":1"), "{label} atomic check failed: {stdout}");
        outs.push((label, stdout));
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(outs[0].1, outs[1].1, "ArmSha512/ArmLse auto != baseline");
}
