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
    let src = common::cinch_corpus::source("isa_multiversion_jit", "runtime_isa_detection_and_baseline_env_override_on_same_binary");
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
    let src = common::cinch_corpus::source("isa_multiversion_jit", "multiversion_ir_emits_hw_and_base_clones_with_sigill_soundness");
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
    let src = common::cinch_corpus::source("isa_multiversion_jit", "same_binary_prim_wide_multiversion_hw_and_baseline_parity");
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
    let src = common::cinch_corpus::source("isa_multiversion_jit", "same_binary_aes_gcm_bit_exact_between_hw_and_baseline_override");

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
    let src = common::cinch_corpus::source("isa_multiversion_jit", "jit_native_detected_eliminates_runtime_dispatch_and_slot_hotswap_executes");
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
    let src = common::cinch_corpus::source("isa_multiversion_jit", "live_sme2_sha3_sha2_multi_tier_bit_exact_and_zero_leaks");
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
    let src = common::cinch_corpus::source("isa_multiversion_jit", "cross_compile_x86_64_and_linux_aarch64_wide_isa_assembly_verified");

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
    let src = common::cinch_corpus::source("isa_multiversion_jit", "stage3_direct_multi_tier_wide_isa_ir_and_execution_parity");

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
    let src = common::cinch_corpus::source("isa_multiversion_jit", "endianness_api_and_per_arch_cpu_features_parity");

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
    let src = common::cinch_corpus::source("isa_multiversion_jit", "live_arm_sha512_and_lse_atomics_bit_exact_parity");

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
