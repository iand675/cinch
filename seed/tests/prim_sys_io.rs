//! Verification and native integration tests for `Prim.Sys.Io` (`Linux`, `Darwin`, `Portable`, facade).
//!
//! 1. `mem_contract` v2 audit (`cinch verify-prims --audit-unsafe`) on `Prim.Sys.Io.Linux.cinch`
//!    and `Prim.Sys.Io.Darwin.cinch` asserting **0 violations** and verifying TCB allowlist compliance.
//! 2. `tooling/verification/verify_kernel_abi.py` verification of `DarwinKevent`, `Iovec`,
//!    `SockAddrIn`, and `Timespec` against real macOS headers (`<sys/event.h>`, `<sys/uio.h>`,
//!    `<netinet/in.h>`, `<time.h>`), plus exact Linux `io_uring` / socket / timespec struct layout assertions.
//! 3. Cross-target checking, LLVM IR emission, and `clang` assembly verification for
//!    `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, and `wasm32-unknown-unknown`.
//! 4. Live native loopback test on macOS: `kqueue`, non-blocking `SO_REUSEPORT` TCP listener + client,
//!    `kevent` readiness + `writev`/`read` round-trip, UDP loopback `sendto`/`recvfrom`, `mmap`/`munmap`,
//!    and `clock_gettime` monotonic advance.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{target_profile, DriverOptions, Mode};
use cinch::prim_verify::mem_contract::audit_file_contracts;
use std::path::{Path, PathBuf};
use std::process::Command;

const PRIM_SYS_IO_FILES: &[(&str, &str)] = &[
    (
        "prim/sys/io/darwin.cinch",
        include_str!("../prelude/prim/sys/io/darwin.cinch"),
    ),
    (
        "prim/sys/io/linux.cinch",
        include_str!("../prelude/prim/sys/io/linux.cinch"),
    ),
    (
        "prim/sys/io/portable.cinch",
        include_str!("../prelude/prim/sys/io/portable.cinch"),
    ),
    (
        "prim/sys/io.cinch",
        include_str!("../prelude/prim/sys/io.cinch"),
    ),
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn gates_bench_bin(repo_root: &Path, bin: &str) -> PathBuf {
    let release_bin = repo_root
        .join("tools/cinch-gates-bench/target/release")
        .join(bin);
    if release_bin.is_file() {
        return release_bin;
    }
    let status = Command::new("cargo")
        .args(["build", "--release", "--offline", "--quiet", "--manifest-path"])
        .arg(repo_root.join("tools/cinch-gates-bench/Cargo.toml"))
        .args(["--bin", bin])
        .status()
        .expect("build cinch-gates-bench binary");
    assert!(status.success(), "failed to build {bin}");
    release_bin
}

fn profile_for(triple: &str) -> TargetProfile {
    target_profile(&DriverOptions {
        target: Some(triple.to_string()),
        ..DriverOptions::default()
    })
    .unwrap_or_else(|e| panic!("target profile {triple}: {e}"))
}

#[test]
fn mem_contract_v2_audit_and_tcb_allowlist_pass_with_zero_violations() {
    let root = repo_root();
    let linux_path = root.join("seed/prelude/prim/sys/io/linux.cinch");
    let darwin_path = root.join("seed/prelude/prim/sys/io/darwin.cinch");

    let linux_rep = audit_file_contracts(&linux_path).expect("audit Prim.Sys.Io.Linux");
    assert!(
        linux_rep.violations.is_empty(),
        "Prim.Sys.Io.Linux must have 0 mem_contract violations, got: {:?}",
        linux_rep.violations
    );
    assert_eq!(linux_rep.unsafe_bodies_audited, 72);
    assert_eq!(linux_rep.inline_asm_checked, 72);
    assert!(
        linux_rep.linux_syscalls_checked >= 70,
        "expected >= 70 pinned Linux syscall bodies audited, got {}",
        linux_rep.linux_syscalls_checked
    );

    let darwin_rep = audit_file_contracts(&darwin_path).expect("audit Prim.Sys.Io.Darwin");
    assert!(
        darwin_rep.violations.is_empty(),
        "Prim.Sys.Io.Darwin must have 0 mem_contract violations, got: {:?}",
        darwin_rep.violations
    );
    assert_eq!(darwin_rep.unsafe_bodies_audited, 1);
    assert_eq!(darwin_rep.memory_ops_checked, 1);

    // Run the full `cinch verify-prims --audit-unsafe` CLI pipeline directly.
    let cli_args = vec![
        "--audit-unsafe".to_string(),
        linux_path.to_string_lossy().into_owned(),
        darwin_path.to_string_lossy().into_owned(),
    ];
    let rc = cinch::prim_verify::cli(&cli_args);
    assert_eq!(rc, 0, "cinch verify-prims --audit-unsafe must exit 0");

    // Verify every unsafe prim in Prim.Sys.Io.{Linux,Darwin} is admitted by tcb_allowlist.json.
    let tmp = std::env::temp_dir().join(format!("cinch_prim_sys_io_tcb_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let manifest = tmp.join("PrimSysIo.manifest.json");
    let linux_prims = [
        "linux-io-uring-setup",
        "linux-io-uring-enter",
        "linux-io-uring-register",
        "linux-socket",
        "linux-bind",
        "linux-listen",
        "linux-accept4",
        "linux-setsockopt",
        "linux-getsockopt",
        "linux-close",
        "linux-fcntl",
        "linux-sendto",
        "linux-recvfrom",
        "linux-sendmsg",
        "linux-recvmsg",
        "linux-sendmmsg",
        "linux-recvmmsg",
        "linux-read",
        "linux-write",
        "linux-syscall4",
        "linux-mmap",
        "linux-munmap",
        "linux-madvise",
        "linux-openat",
        "linux-fallocate",
        "linux-fdatasync",
        "linux-fsync",
        "linux-lseek",
        "linux-splice",
        "linux-sendfile",
        "linux-eventfd2",
        "linux-clock-gettime",
        "linux-sched-setaffinity",
        "linux-epoll-create1",
        "linux-epoll-ctl",
        "linux-epoll-pwait",
    ];
    let mut entries: Vec<String> = linux_prims
        .iter()
        .map(|name| {
            format!(
                r#"{{"module":"Prim.Sys.Io.Linux","name":"{name}","tier":"assumed","receipts":[{{"tier":"assumed"}}]}}"#
            )
        })
        .collect();
    entries.push(
        r#"{"module":"Prim.Sys.Io.Darwin","name":"darwin-load-i32","tier":"assumed","receipts":[{"tier":"assumed"}]}"#
            .to_string(),
    );
    let manifest_json = format!(
        r#"{{"entry":"PrimSysIo","prims":[{}]}}"#,
        entries.join(",")
    );
    std::fs::write(&manifest, manifest_json).unwrap();

    let allowlist_bin = gates_bench_bin(&root, "cinch-tcb-allowlist");
    let out = Command::new(&allowlist_bin)
        .arg("--strict-jpl")
        .arg(&manifest)
        .output()
        .expect("run cinch-tcb-allowlist");
    assert!(
        out.status.success(),
        "tcb allowlist check failed: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn verify_kernel_abi_structs_against_real_headers_and_linux_layouts() {
    let root = repo_root();

    // 1. Check `Prim.Sys.Io.Darwin` via the selected frontend and verify its `.cinchif`
    //    `abi.layouts` byte-for-byte against host macOS headers with `verify_kernel_abi.py`.
    let darwin_profile = profile_for("aarch64-apple-darwin");
    let mut files = PRIM_SYS_IO_FILES.to_vec();
    files.push((
        "Main.cinch",
        common::cinch_corpus::source("prim_sys_io", "verify_kernel_abi_structs_against_real_headers_and_linux_layouts"),
    ));
    let dir = common::project("prim-sys-io-darwin-abi", &files);
    let ifaces = common::check_interfaces_profile(&dir, "Main.cinch", &darwin_profile)
        .expect("check Prim.Sys.Io.Darwin interfaces");
    let darwin_iface = ifaces
        .iter()
        .find(|i| i.module == "Prim.Sys.Io.Darwin")
        .expect("Prim.Sys.Io.Darwin interface");

    // Verify exact layout numbers in the checked interface.
    let by_name = |n: &str| {
        darwin_iface
            .layouts
            .iter()
            .find(|l| l.name == n)
            .unwrap_or_else(|| panic!("missing Darwin layout {n}"))
    };
    assert_eq!((by_name("DarwinKevent").size, by_name("DarwinKevent").align), (32, 4));
    assert_eq!((by_name("Iovec").size, by_name("Iovec").align), (16, 8));
    assert_eq!((by_name("SockAddrIn").size, by_name("SockAddrIn").align), (16, 4));
    assert_eq!((by_name("Timespec").size, by_name("Timespec").align), (16, 8));

    #[cfg(target_os = "macos")]
    {
        let cinchif_path = dir.join("Prim.Sys.Io.Darwin.cinchif");
        std::fs::write(&cinchif_path, darwin_iface.to_json()).unwrap();
        let spec_path = dir.join("darwin_kevent_spec.json");
        std::fs::write(
            &spec_path,
            r#"{
              "kevent": {
                "headers": ["<sys/types.h>", "<sys/event.h>", "<sys/time.h>"],
                "c_type": "struct kevent",
                "fields": {
                  "ident": "ident",
                  "filter": "filter",
                  "flags": "flags",
                  "fflags": "fflags",
                  "ev-data": "data",
                  "udata": "udata"
                }
              },
              "SockAddrIn": {
                "headers": ["<netinet/in.h>"],
                "c_type": "struct sockaddr_in",
                "fields": {
                  "sin-len": "sin_len",
                  "sin-family": "sin_family",
                  "sin-port": "sin_port",
                  "sin-addr": "sin_addr"
                }
              }
            }"#,
        )
        .unwrap();

        let abi_bin = gates_bench_bin(&root, "cinch-kernel-abi");
        let out = Command::new(&abi_bin)
            .arg("--require-all-repr-c")
            .arg("--spec")
            .arg(&spec_path)
            .arg(&cinchif_path)
            .output()
            .expect("run cinch-kernel-abi on Prim.Sys.Io.Darwin.cinchif");
        assert!(
            out.status.success(),
            "Darwin kernel ABI verification failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("checked=4 skipped=0 violations=0"),
            "expected all 4 Darwin structs verified with 0 violations, got: {stdout}"
        );
    }
    common::cleanup(&dir);

    // 2. Check `Prim.Sys.Io.Linux` across both `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`
    //    and assert exact Linux UAPI struct sizes, alignments, and field offsets.
    for triple in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        let lp = profile_for(triple);
        let mut lfiles = PRIM_SYS_IO_FILES.to_vec();
        lfiles.push((
            "Main.cinch",
            common::cinch_corpus::source("prim_sys_io", "verify_kernel_abi_structs_against_real_headers_and_linux_layouts_2"),
        ));
        let ldir = common::project(&format!("prim-sys-io-linux-abi-{triple}"), &lfiles);
        let lifaces = common::check_interfaces_profile(&ldir, "Main.cinch", &lp)
            .unwrap_or_else(|e| panic!("{triple}: check Prim.Sys.Io.Linux failed: {e}"));
        let linux_iface = lifaces
            .iter()
            .find(|i| i.module == "Prim.Sys.Io.Linux")
            .expect("Prim.Sys.Io.Linux interface");
        let get = |n: &str| {
            linux_iface
                .layouts
                .iter()
                .find(|l| l.name == n)
                .unwrap_or_else(|| panic!("{triple}: missing Linux layout {n}"))
        };

        let sqe = get("IoUringSqe");
        assert_eq!((sqe.size, sqe.align), (64, 8), "{triple}: IoUringSqe");
        let sqe_off = |f: &str| {
            let af = sqe.fields.iter().find(|x| x.name == f).unwrap();
            (af.offset, af.size)
        };
        assert_eq!(sqe_off("opcode"), (0, 1));
        assert_eq!(sqe_off("flags"), (1, 1));
        assert_eq!(sqe_off("ioprio"), (2, 2));
        assert_eq!(sqe_off("fd"), (4, 4));
        assert_eq!(sqe_off("off"), (8, 8));
        assert_eq!(sqe_off("addr"), (16, 8));
        assert_eq!(sqe_off("len"), (24, 4));
        assert_eq!(sqe_off("op-flags"), (28, 4));
        assert_eq!(sqe_off("user-data"), (32, 8));
        assert_eq!(sqe_off("buf-index"), (40, 2));
        assert_eq!(sqe_off("personality"), (42, 2));
        assert_eq!(sqe_off("splice-fd-in"), (44, 4));
        assert_eq!(sqe_off("addr3"), (48, 8));
        assert_eq!(sqe_off("pad2"), (56, 8));

        let cqe = get("IoUringCqe");
        assert_eq!((cqe.size, cqe.align), (16, 8), "{triple}: IoUringCqe");
        assert_eq!((cqe.fields[0].offset, cqe.fields[0].size), (0, 8));
        assert_eq!((cqe.fields[1].offset, cqe.fields[1].size), (8, 4));
        assert_eq!((cqe.fields[2].offset, cqe.fields[2].size), (12, 4));

        let sq_off = get("IoSqringOffsets");
        assert_eq!((sq_off.size, sq_off.align), (40, 8));
        let cq_off = get("IoCqringOffsets");
        assert_eq!((cq_off.size, cq_off.align), (40, 8));

        let params = get("IoUringParams");
        assert_eq!((params.size, params.align), (120, 8), "{triple}: IoUringParams");
        let p_sq = params.fields.iter().find(|f| f.name == "sq-off").unwrap();
        let p_cq = params.fields.iter().find(|f| f.name == "cq-off").unwrap();
        assert_eq!((p_sq.offset, p_sq.size), (40, 40));
        assert_eq!((p_cq.offset, p_cq.size), (80, 40));

        assert_eq!((get("Iovec").size, get("Iovec").align), (16, 8));
        assert_eq!((get("SockAddrIn").size, get("SockAddrIn").align), (16, 4));
        assert_eq!((get("Timespec").size, get("Timespec").align), (16, 8));
        common::cleanup(&ldir);
    }
}

#[test]
fn cross_target_linux_and_portable_emit_ir_and_assemble() {
    let linux_main = common::cinch_corpus::source("prim_sys_io", "cross_target_linux_and_portable_emit_ir_and_assemble");

    for (triple, expected_asm, expected_nr) in [
        ("x86_64-unknown-linux-gnu", "syscall", "mov rax, 425"),
        ("aarch64-unknown-linux-gnu", "svc #0", "mov x8, #425"),
    ] {
        let lp = profile_for(triple);
        let mut files = PRIM_SYS_IO_FILES.to_vec();
        files.push(("Main.cinch", linux_main));
        let dir = common::project(&format!("prim-sys-io-emit-{triple}"), &files);
        let ll = dir.join("program.ll");
        common::drive_with_profile(Mode::EmitIr, StageMode::Refresh, &dir, "Main.cinch", Some(ll.clone()), &lp)
            .unwrap_or_else(|e| panic!("{triple}: emit-ir failed: {e}"));
        let ir = std::fs::read_to_string(&ll).expect("read emitted IR");
        assert!(ir.contains(expected_asm), "{triple}: IR missing `{expected_asm}`");
        assert!(ir.contains(expected_nr), "{triple}: IR missing `{expected_nr}`");

        // Assemble with clang to prove every inline-asm constraint & instruction is valid on target!
        let obj = dir.join("program.o");
        let asm = Command::new("clang")
            .arg("-c")
            .arg(format!("--target={triple}"))
            .arg(&ll)
            .arg("-o")
            .arg(&obj)
            .output()
            .expect("run clang assembler");
        assert!(
            asm.status.success(),
            "{triple}: clang refused emitted Linux syscall IR:\n{}",
            String::from_utf8_lossy(&asm.stderr)
        );
        common::cleanup(&dir);
    }

    // Verify wasm32 selects Prim.Sys.Io.Portable cleanly.
    let wasm_main = common::cinch_corpus::source("prim_sys_io", "cross_target_linux_and_portable_emit_ir_and_assemble_2");
    let wp = profile_for("wasm32-unknown-unknown");
    let mut wfiles = PRIM_SYS_IO_FILES.to_vec();
    wfiles.push(("Main.cinch", wasm_main));
    let wdir = common::project("prim-sys-io-wasm", &wfiles);
    common::drive_with_profile(Mode::Check, StageMode::Refresh, &wdir, "Main.cinch", None, &wp)
        .expect("wasm32 Prim.Sys.Io.Portable check");
    common::cleanup(&wdir);
}

#[cfg(target_os = "macos")]
#[test]
fn native_darwin_kqueue_tcp_reuseport_writev_udp_mmap_and_clock() {
    let main_src = common::cinch_corpus::source("prim_sys_io", "native_darwin_kqueue_tcp_reuseport_writev_udp_mmap_and_clock");

    let mut files = PRIM_SYS_IO_FILES.to_vec();
    files.push(("Main.cinch", main_src));
    let dir = common::project("prim-sys-io-darwin-live", &files);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 0, "native Darwin kqueue/TCP/writev/UDP/mmap/clock test exited with {code}");
}
