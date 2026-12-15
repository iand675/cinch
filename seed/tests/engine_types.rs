//! Integration tests for `Engine.Types`: frozen `#[repr(value)]` /
//! `#[repr(C, value)]` ABI layouts, bit-packing round-trips (`GenHandle`,
//! `IoToken`), `ByteSpan`/`MsgEnvelope`/`IoSqe`/`Completion` POD contracts,
//! `#[no-alloc]` verification + zero heap allocations in tight loops,
//! capability dictionaries (`ReactorOps`, `ClockOps`, `EntropyOps`), and
//! Wave 0A runtime FFI wrappers.
//!
//! Routed through `common::project` / `common::drive` / `common::check_interfaces` /
//! `common::build_executable` so the exact same suite runs against both the
//! Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::driver::{Mode, Package};
use std::process::Command;

const ENGINE_TYPES: &str = include_str!("../prelude/engine/types.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn project_with_engine_types(tag: &str, main_src: &str) -> std::path::PathBuf {
    common::project(
        tag,
        &[
            ("engine/types.cinch", ENGINE_TYPES),
            ("Main.cinch", main_src),
        ],
    )
}

fn run_leak_checked(tag: &str, src: &str, expected: i32) {
    let dir = project_with_engine_types(tag, src);
    let exe = common::build_executable(&dir, "Main.cinch", "engine-types-test")
        .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "64M")
        .output()
        .expect("run built binary");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(expected),
        "{tag}: expected exit {expected}, got {:?}; stderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak report; stderr:\n{stderr}"
    );
    common::cleanup(&dir);
}

#[test]
fn engine_types_registered_in_stdlib_package_manifest() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Engine.Types")
        .expect("Engine.Types listed in seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Engine/Types.cinch");
}

#[test]
fn engine_types_abi_layouts_and_register_passing() {
    let src = common::cinch_corpus::source("engine_types", "engine_types_abi_layouts_and_register_passing");

    let dir = project_with_engine_types("engine-types-abi", src);

    // 1. Verify `.cinchif` `abi.layouts` for `Engine.Types`.
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");
    let eng = ifaces
        .iter()
        .find(|i| i.module == "Engine.Types")
        .expect("Engine.Types interface emitted");

    let layout_of = |name: &str| {
        eng.layouts
            .iter()
            .find(|l| l.name == name)
            .unwrap_or_else(|| panic!("missing layout for {name} in Engine.Types"))
    };

    // Unboxed handles
    let core_id_l = layout_of("CoreId");
    assert_eq!(core_id_l.size, 2);
    assert_eq!(core_id_l.align, 2);

    let fd_l = layout_of("Fd");
    assert_eq!(fd_l.size, 4);
    assert_eq!(fd_l.align, 4);

    let slab_l = layout_of("SlabIdx");
    assert_eq!(slab_l.size, 4);
    assert_eq!(slab_l.align, 4);

    let buf_l = layout_of("BufId");
    assert_eq!(buf_l.size, 4);
    assert_eq!(buf_l.align, 4);

    let time_l = layout_of("TimeNs");
    assert_eq!(time_l.size, 8);
    assert_eq!(time_l.align, 8);

    let gh_l = layout_of("GenHandle");
    assert_eq!(gh_l.size, 8);
    assert_eq!(gh_l.align, 8);

    let tok_l = layout_of("IoToken");
    assert_eq!(tok_l.size, 8);
    assert_eq!(tok_l.align, 8);

    // ByteSpan == 16B (fits in `{ i64, i64 }` registers)
    let span_l = layout_of("ByteSpan");
    assert_eq!(span_l.size, 16, "ByteSpan layout: {span_l:?}");
    assert_eq!(span_l.align, 4, "ByteSpan align: {span_l:?}");
    assert_eq!(span_l.fields.len(), 4);
    assert_eq!(span_l.fields[0].offset, 0);
    assert_eq!(span_l.fields[1].offset, 4);
    assert_eq!(span_l.fields[2].offset, 8);
    assert_eq!(span_l.fields[3].offset, 12);

    // Completion == 16B (fits in `{ i64, i64 }` registers)
    let cqe_l = layout_of("Completion");
    assert_eq!(cqe_l.size, 16, "Completion layout: {cqe_l:?}");
    assert_eq!(cqe_l.align, 8, "Completion align: {cqe_l:?}");
    assert_eq!(cqe_l.fields.len(), 3);
    assert_eq!(cqe_l.fields[0].offset, 0);
    assert_eq!(cqe_l.fields[1].offset, 8);
    assert_eq!(cqe_l.fields[2].offset, 12);

    // IoSqe == 40B POD
    let sqe_l = layout_of("IoSqe");
    assert_eq!(sqe_l.size, 40, "IoSqe layout: {sqe_l:?}");
    assert_eq!(sqe_l.align, 8, "IoSqe align: {sqe_l:?}");
    assert_eq!(sqe_l.fields.len(), 9);
    assert_eq!(sqe_l.fields[0].offset, 0);
    assert_eq!(sqe_l.fields[1].offset, 1);
    assert_eq!(sqe_l.fields[2].offset, 2);
    assert_eq!(sqe_l.fields[3].offset, 4);
    assert_eq!(sqe_l.fields[4].offset, 8);
    assert_eq!(sqe_l.fields[5].offset, 16);
    assert_eq!(sqe_l.fields[6].offset, 20);
    assert_eq!(sqe_l.fields[7].offset, 24);
    assert_eq!(sqe_l.fields[8].offset, 32);

    // MsgEnvelope == 64B align 64 (exact cache line)
    let env_l = layout_of("MsgEnvelope");
    assert_eq!(env_l.size, 64, "MsgEnvelope layout: {env_l:?}");
    assert_eq!(env_l.align, 64, "MsgEnvelope align: {env_l:?}");
    assert_eq!(env_l.fields.len(), 10);
    assert_eq!(env_l.fields[0].offset, 0);
    assert_eq!(env_l.fields[1].offset, 4);
    assert_eq!(env_l.fields[2].offset, 6);
    assert_eq!(env_l.fields[3].offset, 8);
    assert_eq!(env_l.fields[4].offset, 16);
    assert_eq!(env_l.fields[9].offset, 56);

    // 2. Verify LLVM IR register-passing ABI for 16B & 64B types.
    let ir_path = dir.join("program.ll");
    common::drive(Mode::EmitIr, &dir, "Main.cinch", Some(ir_path.clone())).expect("emit IR");
    let ir = std::fs::read_to_string(&ir_path).expect("read IR");
    let def_span = ir
        .lines()
        .find(|l| l.starts_with("define ") && l.contains("Main.id-span"))
        .expect("Main.id-span in IR");
    assert!(
        def_span.contains("{ i64, i64 }"),
        "ByteSpan should pass/return in {{ i64, i64 }} registers: {def_span}"
    );
    let def_cqe = ir
        .lines()
        .find(|l| l.starts_with("define ") && l.contains("Main.id-cqe"))
        .expect("Main.id-cqe in IR");
    assert!(
        def_cqe.contains("{ i64, i64 }"),
        "Completion should pass/return in {{ i64, i64 }} registers: {def_cqe}"
    );
    let def_env = ir
        .lines()
        .find(|l| l.starts_with("define ") && l.contains("Main.id-env"))
        .expect("Main.id-env in IR");
    assert!(
        def_env.contains("sret([64 x i8])") && def_env.contains("align 64"),
        "MsgEnvelope should pass/return indirectly with align 64: {def_env}"
    );

    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

#[test]
fn engine_types_pack_unpack_roundtrip_and_zero_alloc_hot_loop() {
    let src = common::cinch_corpus::source("engine_types", "engine_types_pack_unpack_roundtrip_and_zero_alloc_hot_loop");

    let dir = project_with_engine_types("engine-types-check", src);
    common::check(&dir, "Main.cinch").expect("cinch check passes");
    common::cleanup(&dir);

    run_leak_checked("engine-types-hot-loop", src, 0);
}

#[test]
fn engine_types_capability_dictionaries_dst_and_live_interface() {
    let src = common::cinch_corpus::source("engine_types", "engine_types_capability_dictionaries_dst_and_live_interface");

    let dir = project_with_engine_types("engine-types-cap-check", src);
    common::check(&dir, "Main.cinch").expect("capability dicts check");
    common::cleanup(&dir);

    run_leak_checked("engine-types-cap-dicts", src, 0);
}
