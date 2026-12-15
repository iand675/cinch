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

const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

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
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Engine.Audit")
        .expect("Engine.Audit missing from seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Engine/Audit.cinch");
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
        common::cinch_corpus::source("engine_codegen_audit", "engine_audit_arm64_and_x86_64_decoders_and_negative_spill_detection"),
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

    let cinch_src = common::cinch_corpus::fill(&common::cinch_corpus::source("engine_codegen_audit", "engine_audit_arm64_and_x86_64_decoders_and_negative_spill_detection_2"), &[("arm_path", &(arm_path).to_string()), ("x86_path", &(x86_path).to_string())]);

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
    let auditor_src = common::cinch_corpus::fill(&common::cinch_corpus::source("engine_codegen_audit", "engine_hot_loop_llvm_ir_and_native_binary_audit"), &[("ll_path", &(ll_path).to_string()), ("exe_path", &(exe_path).to_string())]);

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
        common::cinch_corpus::source("engine_codegen_audit", "engine_audit_arm64_linux_elf64_end_to_end"),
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
        common::cinch_corpus::source("engine_codegen_audit", "engine_audit_arm64_linux_elf64_end_to_end_2"),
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

    let auditor_src = common::cinch_corpus::fill(&common::cinch_corpus::source("engine_codegen_audit", "engine_audit_arm64_linux_elf64_end_to_end_3"), &[("rel_path", &(rel_path).to_string()), ("exec_path", &(exec_path).to_string()), ("dyn_path", &(dyn_path).to_string()), ("fnsec_path", &(fnsec_path).to_string()), ("mb_o_path", &(mb_o_path).to_string()), ("mb_fnsec_path", &(mb_fnsec_path).to_string())]);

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
    std::fs::write(&assembly, common::cinch_corpus::source("engine_codegen_audit", "engine_audit_arm64_elf_fixture_positive_and_refusal_budgets")).expect("write actual ARM64 ELF assembly");
    let assembled = Command::new("clang")
        .args(["-target", "aarch64-unknown-linux-gnu", "-c"])
        .arg(&assembly).arg("-o").arg(&object).output().expect("assemble ARM64 ELF");
    assert!(assembled.status.success(), "{}", String::from_utf8_lossy(&assembled.stderr));
    let path = cinch_escape_path(&object);
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("engine_codegen_audit", "engine_audit_arm64_elf_fixture_positive_and_refusal_budgets_2"), &[("path", &(path).to_string())]);
    build_and_run_leak_checked(&dir, "arm64_elf_budget_boundaries", &source, Some(2), 0);
    let _ = std::fs::remove_dir_all(&dir);
}
