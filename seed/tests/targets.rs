//! Target selection: the triples `--target` accepts, the profile each one
//! builds from, the module header the emitted IR carries, the
//! architecture-gated `asm` bodies a target selects for the syscall layer,
//! what a cross `build` says when its runtime archive is absent or belongs
//! to another architecture, and what `run` refuses.
//!
//! The point of every assertion here is that layout and body selection read
//! the TARGET, not the build host: the same test binary runs on one host and
//! asserts two operating systems and two architectures.

mod common;

use cinch::core::TargetProfile;
use cinch::driver::{
    base_package, target_profile, DriverOptions, Mode, SUPPORTED_TARGETS,
};
use std::path::PathBuf;

/// The `aarch64-unknown-linux-gnu` datalayout, spelled as clang prints it.
const AARCH64_LINUX_LAYOUT: &str = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i8:8:32-i16:16:32-i64:64-i128:128-n32:64-S128";

/// The `x86_64-unknown-linux-gnu` datalayout.
const X86_64_LINUX_LAYOUT: &str =
    "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128";

/// The `aarch64-apple-darwin` datalayout.
const AARCH64_DARWIN_LAYOUT: &str =
    "e-m:o-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-n32:64-S128";

/// A two-line module: enough for `check`, `emit-ir`, and `build`.
const TRIVIAL: &str = "module Main where\n  main :: Int\n  main = 0\n";

/// A module that reaches the Linux syscall layer, so the emitted IR carries
/// the `asm` bodies the target selects. `sys-o-rdonly` names the module
/// without performing I/O, which `main :: Int` cannot do.
/// A module that reaches the Linux syscall layer's `openat` body, so the
/// emitted IR carries the `asm` bodies the target selects. The program is
/// never run: the body is what this asserts on. It goes through
/// `sys-open-read`, because a whole-program build emits only the units an
/// entry point reaches and the constant `sys-o-rdonly` alone folds away.
const SYS: &str = "\
module Main where
  import Prim.Sys.Linux

  main :: Unit ->{IO r} Int
  main u = with (io = newIO ()) in
    case sys-open-read \"\" of
      _ -> 0
";

/// A module that runs a transaction, so the emitted IR carries the atomic
/// operations and the two architecture-gated bodies of `Effect.Stm` (the
/// spin hint and the cycle counter).
const STM: &str = "\
module Main where
  import Effect.Stm

  main :: Unit ->{STM, Diverge} Int
  main u =
    let t = tvar-new-io (41 :: Nat) in
    case atomically (tvar-modify t (\\x -> x + 1)) of
      _ -> if tvar-read-io t == 42 then 0 else 1
";

/// An AArch64 target distinct from the host, for cross-link and execution refusals.
fn foreign_arm_triple() -> &'static str {
    if TargetProfile::native().triple == "aarch64-unknown-linux-gnu" {
        "aarch64-apple-darwin"
    } else {
        "aarch64-unknown-linux-gnu"
    }
}

/// The profile `--target <triple>` builds.
fn profile(triple: &str) -> TargetProfile {
    target_profile(&DriverOptions {
        target: Some(triple.to_string()),
        ..DriverOptions::default()
    })
    .unwrap_or_else(|e| panic!("{triple}: {e}"))
}

/// Write one source to a fresh temporary project and return its directory.
fn write_project(name: &str, src: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cinch-targets-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project");
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    dir
}

/// Emit one source's IR under one target.
fn emit(name: &str, src: &str, target: &TargetProfile) -> String {
    let program = cinch::driver::check_sources_profile(src, name, target)
        .unwrap_or_else(|e| panic!("{name}: check failed: {e}"));
    cinch::codegen::emit_for(target, &program)
        .unwrap_or_else(|e| panic!("{name}: emit failed: {e}"))
}

/// Assemble emitted IR to an object for `triple` with clang, the
/// assembler a build uses. This is where an inline `asm` body written in
/// the wrong dialect, or with an instruction the architecture lacks, is
/// found: emission only copies the text.
fn assemble(name: &str, ir: &str, triple: &str) {
    let dir = write_project(name, "");
    let ll = dir.join("out.ll");
    std::fs::write(&ll, ir).expect("write IR");
    let out = std::process::Command::new("clang")
        .arg("-c")
        .arg(format!("--target={triple}"))
        .arg(&ll)
        .arg("-o")
        .arg(dir.join("out.o"))
        .output()
        .expect("run clang");
    assert!(
        out.status.success(),
        "{name}: clang refused the {triple} module: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A minimal static archive holding one object that begins with `object`,
/// so the archive check can be exercised without a cross toolchain.
fn archive_with(object: &[u8]) -> Vec<u8> {
    let mut out = b"!<arch>\n".to_vec();
    let mut header = [b' '; 60];
    header[0..6].copy_from_slice(b"obj.o/");
    // size is the decimal field at 48..58, then the "`\n" terminator.
    let size = format!("{}", object.len());
    header[48..48 + size.len()].copy_from_slice(size.as_bytes());
    header[58..60].copy_from_slice(b"`\n");
    out.extend_from_slice(&header);
    out.extend_from_slice(object);
    out
}

#[test]
fn every_supported_triple_builds_a_profile_from_the_triple_alone() {
    assert_eq!(SUPPORTED_TARGETS.len(), 38, "all 36 Go-matrix targets (excl. Plan 9) + wasm32 + wasm64");
    for triple in SUPPORTED_TARGETS {
        let p = profile(triple);
        assert_eq!(&p.triple, triple, "the profile carries the requested triple");
        assert_eq!(p.name, *triple, "the store key names the target, not the host");
        let words = if matches!(
            p.arch.as_str(),
            "wasm32" | "i386" | "i686" | "arm" | "armv6" | "armv7" | "mips" | "mipsel"
        ) {
            32
        } else {
            64
        };
        assert_eq!(p.word_size, words, "{triple} carries the word width its triple names");
        let endian = if matches!(p.arch.as_str(), "powerpc64" | "s390x" | "mips" | "mips64") {
            "big"
        } else {
            "little"
        };
        assert_eq!(p.endian, endian, "{triple} carries the byte order its triple names");
        assert!(!p.os.is_empty() && !p.arch.is_empty() && !p.libc.is_empty());
    }
    // Spot-check components across OS families.
    let linux = profile("x86_64-unknown-linux-gnu");
    assert_eq!((linux.os.as_str(), linux.arch.as_str(), linux.libc.as_str()), ("linux", "x86_64", "glibc"));
    let darwin = profile("aarch64-apple-darwin");
    assert_eq!((darwin.os.as_str(), darwin.arch.as_str(), darwin.libc.as_str()), ("darwin", "aarch64", "libSystem"));
    let freebsd = profile("aarch64-unknown-freebsd");
    assert_eq!((freebsd.os.as_str(), freebsd.arch.as_str(), freebsd.libc.as_str()), ("freebsd", "aarch64", "libc"));
    let openbsd = profile("riscv64-unknown-openbsd");
    assert_eq!((openbsd.os.as_str(), openbsd.arch.as_str(), openbsd.libc.as_str()), ("openbsd", "riscv64", "libc"));
    let illumos = profile("x86_64-unknown-illumos");
    assert_eq!((illumos.os.as_str(), illumos.arch.as_str(), illumos.libc.as_str()), ("illumos", "x86_64", "libc"));
    let solaris = profile("x86_64-pc-solaris");
    assert_eq!((solaris.os.as_str(), solaris.arch.as_str(), solaris.libc.as_str()), ("solaris", "x86_64", "libc"));
    let win = profile("aarch64-pc-windows-msvc");
    assert_eq!((win.os.as_str(), win.arch.as_str(), win.libc.as_str()), ("windows", "aarch64", "msvcrt"));
    let aix = profile("powerpc64-ibm-aix");
    assert_eq!((aix.os.as_str(), aix.arch.as_str(), aix.libc.as_str()), ("aix", "powerpc64", "libc"));
}

#[test]
fn an_unsupported_triple_is_refused_by_naming_the_supported_list() {
    let err = target_profile(&DriverOptions {
        target: Some("riscv64gc-unknown-linux-gnu".to_string()),
        ..DriverOptions::default()
    })
    .expect_err("an unsupported triple is refused");
    let msg = err.to_string();
    assert!(msg.contains("riscv64gc-unknown-linux-gnu"), "{msg}");
    for triple in SUPPORTED_TARGETS {
        assert!(msg.contains(triple), "{msg} does not name {triple}");
    }
    // A list, not a guess: one comma-separated run of triples.
    assert!(
        msg.contains(&SUPPORTED_TARGETS.join(", ")),
        "{msg} does not read as the list"
    );
    // The message keeps the phrase `package_link`'s refusal test pins.
    assert!(msg.contains("cross compilation"), "{msg}");
}

#[test]
fn the_host_triple_is_accepted_and_keeps_the_host_profile() {
    let host = TargetProfile::native();
    if !SUPPORTED_TARGETS.contains(&host.triple.as_str()) {
        // A host outside the table is refused like any other unknown
        // triple; the table grows by adding the host's own spelling.
        assert!(target_profile(&DriverOptions {
            target: Some(host.triple.clone()),
            ..DriverOptions::default()
        })
        .is_err());
        return;
    }
    let p = profile(&host.triple);
    assert_eq!(p.triple, host.triple);
    assert_eq!(p.os, host.os);
    assert_eq!(p.arch, host.arch);
    assert_eq!(p.libc, host.libc);
    assert_eq!(p.word_size, host.word_size);
    assert_eq!(p.endian, host.endian);
}

#[test]
fn the_emitted_module_names_the_target_and_its_datalayout() {
    let arm = emit("sys-arm", SYS, &profile("aarch64-unknown-linux-gnu"));
    assert!(
        arm.contains("target triple = \"aarch64-unknown-linux-gnu\""),
        "the module names the target triple: {arm}"
    );
    assert!(
        arm.contains(&format!("target datalayout = \"{AARCH64_LINUX_LAYOUT}\"")),
        "the aarch64 ELF datalayout is the module's: {arm}"
    );
    assert!(arm.contains("mov x8, #56"), "the aarch64 `openat` body: {arm}");
    assert!(arm.contains("svc #0"), "the aarch64 trap instruction: {arm}");
    assert!(!arm.contains("mov rax"), "no x86_64 body survived: {arm}");

    let x86 = emit("sys-x86", SYS, &profile("x86_64-unknown-linux-gnu"));
    assert!(
        x86.contains("target triple = \"x86_64-unknown-linux-gnu\""),
        "the module names the target triple: {x86}"
    );
    assert!(
        x86.contains(&format!("target datalayout = \"{X86_64_LINUX_LAYOUT}\"")),
        "the x86_64 ELF datalayout is the module's: {x86}"
    );
    assert!(x86.contains("mov rax, 257"), "the x86_64 `openat` body: {x86}");
    assert!(x86.contains("syscall"), "the x86_64 trap instruction: {x86}");
    assert!(!x86.contains("mov x8, #56"), "no aarch64 body survived: {x86}");
    assert!(!x86.contains("svc #0"), "no aarch64 body survived: {x86}");

    assert_ne!(arm, x86, "the two targets do not emit the same module");
}

#[test]
fn the_target_gated_bodies_assemble_for_each_architecture() {
    for triple in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "aarch64-apple-darwin"] {
        let target = profile(triple);
        assemble(&format!("asm-sys-{triple}"), &emit("asm-sys", SYS, &target), triple);
        let stm = emit("asm-stm", STM, &target);
        let (hint, counter) = if triple.starts_with("x86_64") {
            ("\"pause\"", "\"rdtsc\"")
        } else {
            ("\"isb\"", "cntvct_el0")
        };
        assert!(stm.contains(hint), "{triple}: the spin hint is the architecture's own");
        assert!(stm.contains(counter), "{triple}: the cycle counter is the architecture's own");
        assemble(&format!("asm-stm-{triple}"), &stm, triple);
    }
}

#[test]
fn a_darwin_target_emits_a_macho_datalayout() {
    let ir = emit("trivial-arm-darwin", TRIVIAL, &profile("aarch64-apple-darwin"));
    assert!(ir.contains("target triple = \"aarch64-apple-darwin\""), "{ir}");
    assert!(
        ir.contains(&format!("target datalayout = \"{AARCH64_DARWIN_LAYOUT}\"")),
        "the aarch64 Mach-O datalayout is the module's: {ir}"
    );
    // `m:o` is Mach-O and `m:e` is ELF: the distinction the layout carries.
    assert!(AARCH64_DARWIN_LAYOUT.contains("-m:o-"), "Mach-O spelling");
    assert!(AARCH64_LINUX_LAYOUT.contains("-m:e-"), "ELF spelling");
}

#[test]
fn a_cross_build_without_a_runtime_archive_names_what_is_missing() {
    let dir = write_project("cross-no-archive", TRIVIAL);
    let out = dir.join("prog");
    let opts = DriverOptions {
        target: Some(foreign_arm_triple().to_owned()),
        ..DriverOptions::default()
    };
    let err = common::drive_opts(Mode::Build, &dir, "Main.cinch", Some(out.clone()), &opts)
        .expect_err("a cross build without the target's runtime archive fails");
    let msg = err.to_string();
    assert!(msg.contains(foreign_arm_triple()), "{msg}");
    assert!(msg.contains("--runtime-archive"), "{msg} does not name the flag");
    assert!(
        msg.contains("none was named"),
        "{msg} does not say what is missing"
    );
    assert!(
        !msg.contains("is not implemented"),
        "{msg} is the old blanket refusal"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_runtime_archive_that_is_absent_is_named_by_path() {
    let dir = write_project("cross-absent-archive", TRIVIAL);
    let missing = dir.join("nope").join("libcinchruntime.a");
    let opts = DriverOptions {
        target: Some(foreign_arm_triple().to_owned()),
        runtime_archive: Some(missing.clone()),
        ..DriverOptions::default()
    };
    let err = common::drive_opts(Mode::Build, &dir, "Main.cinch", Some(dir.join("prog")), &opts)
        .expect_err("an absent archive fails the build");
    let msg = err.to_string();
    assert!(msg.contains(&missing.display().to_string()), "{msg}");
    assert!(msg.contains(foreign_arm_triple()), "{msg}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_runtime_archive_of_the_wrong_architecture_is_named_as_such() {
    let dir = write_project("cross-wrong-archive", TRIVIAL);
    // A well-formed archive whose one member is an x86_64 Mach-O object,
    // offered for an AArch64 target.
    let mut object = vec![0u8; 32];
    object[0..4].copy_from_slice(b"\xcf\xfa\xed\xfe");
    object[4..8].copy_from_slice(&0x0100_0007u32.to_le_bytes());
    let archive = dir.join("libcinchruntime.a");
    std::fs::write(&archive, archive_with(&object)).expect("write a synthetic archive");
    let opts = DriverOptions {
        target: Some(foreign_arm_triple().to_owned()),
        runtime_archive: Some(archive.clone()),
        ..DriverOptions::default()
    };
    let err = common::drive_opts(Mode::Build, &dir, "Main.cinch", Some(dir.join("prog")), &opts)
        .expect_err("the wrong architecture is refused before the link");
    let msg = err.to_string();
    assert!(msg.contains("x86_64"), "{msg} does not name what the archive holds");
    assert!(msg.contains("not aarch64"), "{msg} does not name the target's arch");
    assert!(msg.contains(foreign_arm_triple()), "{msg}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn run_refuses_a_foreign_target_and_says_why() {
    let dir = write_project("cross-run", TRIVIAL);
    let opts = DriverOptions {
        target: Some(foreign_arm_triple().to_owned()),
        ..DriverOptions::default()
    };
    let err = common::drive_opts(Mode::Run, &dir, "Main.cinch", None, &opts)
        .expect_err("a foreign target cannot run here");
    let msg = err.to_string();
    assert!(msg.contains(foreign_arm_triple()), "{msg}");
    let host = TargetProfile::native();
    assert!(msg.contains(&host.triple), "{msg} does not name this host");
    assert!(msg.contains("does not run here"), "{msg}");
    assert!(msg.contains("cinch build"), "{msg} does not say what to do instead");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_artifact_manifest_records_the_target_of_a_cross_check() {
    let dir = write_project("cross-manifest", TRIVIAL);
    let opts = DriverOptions {
        target: Some("aarch64-unknown-linux-gnu".to_string()),
        ..DriverOptions::default()
    };
    common::drive_opts(Mode::Check, &dir, "Main.cinch", None, &opts).expect("the cross check writes its artifacts");
    let manifest = std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .expect("the artifact manifest");
    assert!(
        manifest.contains("\"triple\":\"aarch64-unknown-linux-gnu\""),
        "{manifest}"
    );
    assert!(manifest.contains("\"os\":\"linux\""), "{manifest}");
    assert!(manifest.contains("\"arch\":\"aarch64\""), "{manifest}");
    assert!(manifest.contains("\"libc\":\"glibc\""), "{manifest}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_package_store_key_moves_with_the_target() {
    let pkg = base_package();
    let sources = pkg
        .ordered_sources()
        .expect("the base manifest names its embedded sources");
    let key = |triple: &str| {
        cinch::store::package_key_for(pkg, &sources, &profile(triple), &[])
    };
    let linux_arm = key("aarch64-unknown-linux-gnu");
    let linux_x86 = key("x86_64-unknown-linux-gnu");
    let darwin_arm = key("aarch64-apple-darwin");
    assert_ne!(linux_arm, linux_x86, "the architecture is part of the key");
    assert_ne!(linux_arm, darwin_arm, "the operating system is part of the key");
    assert_ne!(
        linux_arm,
        cinch::store::package_key_for(pkg, &sources, &TargetProfile::native(), &[]),
        "a cross target is not the host's entry"
    );
}

/// Assemble emitted LLVM IR to a native object file for any target triple using
/// `llc -filetype=obj` (which supports all 40 triples without host cc-wrapper flags).
fn assemble_llc(name: &str, ir: &str, triple: &str) {
    let dir = write_project(name, "");
    let ll = dir.join("out.ll");
    let obj = dir.join("out.o");
    std::fs::write(&ll, ir).expect("write IR");
    let out = std::process::Command::new("llc")
        .arg("-filetype=obj")
        .arg(format!("-mtriple={triple}"))
        .arg(&ll)
        .arg("-o")
        .arg(&obj)
        .output()
        .expect("run llc");
    assert!(
        out.status.success(),
        "{name}: llc refused the {triple} module:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let meta = std::fs::metadata(&obj).expect("object file written");
    assert!(meta.len() > 0, "{name}: empty object file for {triple}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program that exercises the target-selected `Prim.Sys` facade across every
/// OS and architecture in the matrix.
const SYS_FACADE: &str = "\
module Main where
  import Prim.Sys

  main :: Unit ->{IO r} Int
  main u = with (io = newIO ()) in
    case sys-open-read \"/dev/null\" of
      _ -> 0
";

#[test]
fn every_supported_triple_emits_prim_sys_ir_and_assembles_to_object() {
    for triple in SUPPORTED_TARGETS {
        let p = profile(triple);

        // 1. Whole-program emission includes `Prim.Sys.*` bodies so we can verify
        //    the exact OS errno symbol / inline asm syscall and assemble it with llc.
        let ir = emit(&format!("matrix-{triple}"), SYS_FACADE, &p);
        assert!(
            ir.contains(&format!("target triple = \"{triple}\"")),
            "{triple}: missing target triple header"
        );
        assert!(
            ir.contains("target datalayout = \""),
            "{triple}: missing target datalayout header"
        );

        // Verify target-specific syscall lowering per OS/arch family.
        match p.os.as_str() {
            "darwin" => assert!(ir.contains("@\"__error\""), "{triple}: missing Darwin __error"),
            "freebsd" | "netbsd" | "dragonfly" => match p.arch.as_str() {
                "x86_64" => assert!(ir.contains("syscall\\0A jnc 1f"), "{triple}: missing direct BSD x86_64 syscall"),
                "aarch64" => assert!(ir.contains("svc #0\\0A b.cc 1f"), "{triple}: missing direct BSD aarch64 svc #0"),
                "i386" => assert!(ir.contains("int $$0x80"), "{triple}: missing direct BSD i386 int 0x80"),
                "armv7" => assert!(ir.contains("rsbcs r0, r0, #0"), "{triple}: missing direct BSD armv7 svc #0"),
                other => panic!("unexpected direct BSD arch {other}"),
            },
            "openbsd" => assert!(ir.contains("@\"__errno\""), "{triple}: missing OpenBSD libc __errno"),
            "illumos" | "solaris" => assert!(ir.contains("@\"___errno\""), "{triple}: missing illumos/Solaris ___errno"),
            "aix" => assert!(ir.contains("@\"_Errno\""), "{triple}: missing AIX _Errno"),
            "windows" => assert!(ir.contains("@\"_open\"") && ir.contains("@\"_errno\""), "{triple}: missing Windows _open/_errno"),
            "linux" => match p.arch.as_str() {
                "x86_64" => assert!(ir.contains("mov rax, 257"), "{triple}: missing x86_64 openat"),
                "aarch64" => assert!(ir.contains("mov x8, #56"), "{triple}: missing aarch64 openat"),
                "riscv64" => assert!(ir.contains("li a7, 56"), "{triple}: missing riscv64 openat"),
                "loongarch64" => assert!(ir.contains("li.d $$r11, 56"), "{triple}: missing loongarch64 openat"),
                "powerpc64" | "powerpc64le" => assert!(ir.contains("li 0, 286"), "{triple}: missing ppc64 openat"),
                "s390x" => assert!(ir.contains("lghi %r1, 288"), "{triple}: missing s390x openat"),
                "i686" => assert!(ir.contains("movl $$295, %eax"), "{triple}: missing i686 openat"),
                "armv6" => assert!(ir.contains("svc #0") && ir.contains("i32 322"), "{triple}: missing armv6 openat"),
                "mips" | "mipsel" => assert!(ir.contains("li $$2, 4288"), "{triple}: missing mips32 openat"),
                "mips64" | "mips64el" => assert!(ir.contains("li $$2, 5247"), "{triple}: missing mips64 openat"),
                other => panic!("unexpected linux arch {other}"),
            },
            "unknown" => {} // wasm32 -> Prim.Sys.Portable
            other => panic!("unexpected os {other}"),
        }

        // Assemble the emitted LLVM IR into a real native object file via LLVM's backend!
        assemble_llc(&format!("llc-{triple}"), &ir, triple);

        // 2. Also verify the selected frontend (Seed or Stage 3 via `run-stage-targets.sh`)
        //    accepts `--target <triple>` and emits a matching triple + datalayout header.
        //    Under Stage 3 with a pinned pre-matrix `library-provider`, cross base-library
        //    materialisation is limited to the pinned provider's triples (host + aarch64-linux).
        let run_frontend = if std::env::var_os("CINCH_TEST_RUNTIME_ARCHIVE").is_some() {
            *triple == TargetProfile::native().triple || *triple == "aarch64-unknown-linux-gnu"
        } else {
            true
        };
        if run_frontend {
            let dir = write_project(&format!("stage-matrix-{triple}"), TRIVIAL);
            let out_ll = dir.join("Main.ll");
            let opts = DriverOptions {
                target: Some((*triple).to_string()),
                ..DriverOptions::default()
            };
            common::drive_opts(Mode::EmitIr, &dir, "Main.cinch", Some(out_ll.clone()), &opts)
                .unwrap_or_else(|e| panic!("{triple}: frontend emit-ir failed: {e}"));
            let fe_ir = std::fs::read_to_string(&out_ll)
                .unwrap_or_else(|e| panic!("{triple}: read frontend IR failed: {e}"));
            assert!(
                fe_ir.contains(&format!("target triple = \"{triple}\"")),
                "{triple}: frontend IR missing target triple"
            );
            assert!(
                fe_ir.contains("target datalayout = \""),
                "{triple}: frontend IR missing target datalayout"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

/// `wasm64-unknown-unknown` combines 64-bit pointer/Usize widths (`p:64:64`,
/// `memcpy(..., i64)`) with the freestanding WebAssembly ABI (`define i32 @main()`,
/// `+tail-call`, no host argv).
#[test]
fn wasm64_uses_64bit_usize_and_freestanding_entry() {
    let src = "\
module Main where
  big :: Usize
  big = 4294967296

  main :: Int
  main = if big > 0 then 0 else 1
";
    let ir = if std::env::var_os("CINCH_TEST_RUNTIME_ARCHIVE").is_some() {
        // Under Stage 3 with a pre-matrix pinned `library-provider`, cross base-library
        // materialisation is limited to the pinned provider's triples; exercise whole-program
        // check + IR emission + llc assembly directly.
        emit("wasm64-usize", src, &profile("wasm64-unknown-unknown"))
    } else {
        let dir = write_project("wasm64-usize", src);
        let out_ll = dir.join("Main.ll");
        let opts = DriverOptions {
            target: Some("wasm64-unknown-unknown".to_string()),
            ..DriverOptions::default()
        };
        common::drive_opts(Mode::EmitIr, &dir, "Main.cinch", Some(out_ll.clone()), &opts)
            .expect("wasm64-unknown-unknown accepts 64-bit Usize literal");
        let ir = std::fs::read_to_string(&out_ll).expect("read wasm64 IR");
        let _ = std::fs::remove_dir_all(&dir);
        ir
    };
    assert!(
        ir.contains("target triple = \"wasm64-unknown-unknown\""),
        "missing wasm64 target triple"
    );
    assert!(
        ir.contains("target datalayout = \"e-m:e-p:64:64-p10:8:8-p20:8:8-i64:64-i128:128-n32:64-S128-ni:1:10:20\""),
        "missing wasm64 p:64:64 datalayout"
    );
    assert!(
        ir.contains("define i32 @main()"),
        "wasm64 should emit 0-arg freestanding main()"
    );
    assert!(
        !ir.contains("declare ptr @memcpy(ptr, ptr, i32)"),
        "wasm64 should use 64-bit size_t for memcpy, not i32"
    );
    assemble_llc("llc-wasm64-usize", &ir, "wasm64-unknown-unknown");
}
