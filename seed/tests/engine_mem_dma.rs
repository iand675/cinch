//! Integration tests for `Engine.Mem.DmaPool`:
//! - Package manifest registration (`seed/prelude/package.toml`).
//! - ABI layouts for `DmaPool` (16B POD) and `DmaSlice` (24B POD).
//! - 4096-byte page alignment (`addr % 4096 == 0`), distinct non-overlapping
//!   ranges across 4 KiB / 16 KiB / 64 KiB buffer sizes, pool exhaustion and
//!   refill, headroom/body/tailroom splits (9B H2 + 64B TLS/QUIC + 16B AEAD),
//!   `ByteSpan` conversion, and `io_uring` `IORING_REGISTER_PBUF_RING` 16B
//!   descriptor table layout.
//! - Compile-fail linearity tests proving dropping or double-releasing a `%1`
//!   `DmaBufHandle` is rejected by the compiler.
//! - Steady-state 50,000 acquire/write/read/release loop asserting
//!   `engine-thread-alloc-count () == 0`, `engine-thread-atomic-rc-count () == 0`,
//!   and `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`leaked=0`).
//!
//! Routed through `common::project` / `common::drive_with_profile` /
//! `common::check_interfaces` / `common::build_executable` /
//! `common::check_diagnostics` so the exact same suite runs against both the
//! Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{Mode, Package};
use std::process::Command;

const DMA_POOL: &str = include_str!("../prelude/engine/mem/dma-pool.cinch");
const ENGINE_TYPES: &str = include_str!("../prelude/engine/types.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn project_with_dma_pool(tag: &str, main_src: &str) -> std::path::PathBuf {
    common::project(
        tag,
        &[
            ("engine/types.cinch", ENGINE_TYPES),
            ("engine/mem/dma-pool.cinch", DMA_POOL),
            ("Main.cinch", main_src),
        ],
    )
}

fn run_leak_checked(tag: &str, src: &str, expected: i32) {
    let dir = project_with_dma_pool(tag, src);
    let exe = common::build_executable(&dir, "Main.cinch", "engine-mem-dma-test")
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
fn engine_mem_dma_registered_in_stdlib_package_manifest() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Engine.Mem.DmaPool")
        .expect("Engine.Mem.DmaPool listed in seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Engine/Mem/DmaPool.cinch");

    // Also verify direct stdlib resolution via `drive_with_profile` without copying the module.
    let dir = common::project(
        "dma-stdlib-resolve",
        &[(
            "Main.cinch",
            common::cinch_corpus::source("engine_mem_dma", "engine_mem_dma_registered_in_stdlib_package_manifest"),
        )],
    );
    let code = common::drive_with_profile(
        Mode::Run,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("run direct stdlib import of Engine.Mem.DmaPool");
    common::cleanup(&dir);
    assert_eq!(code, 0);
}

#[test]
fn engine_mem_dma_abi_layouts() {
    let src = common::cinch_corpus::source("engine_mem_dma", "engine_mem_dma_abi_layouts");

    let dir = project_with_dma_pool("dma-abi", src);
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");
    let dma = ifaces
        .iter()
        .find(|i| i.module == "Engine.Mem.DmaPool")
        .expect("Engine.Mem.DmaPool interface emitted");

    let layout_of = |name: &str| {
        dma.layouts
            .iter()
            .find(|l| l.name == name)
            .unwrap_or_else(|| panic!("missing layout for {name} in Engine.Mem.DmaPool"))
    };

    // DmaSlice == 24B POD (4x U32 + 1x I64)
    let slice_l = layout_of("DmaSlice");
    assert_eq!(slice_l.size, 24, "DmaSlice layout: {slice_l:?}");
    assert_eq!(slice_l.align, 8, "DmaSlice align: {slice_l:?}");
    assert_eq!(slice_l.fields.len(), 5);
    assert_eq!(slice_l.fields[0].offset, 0);
    assert_eq!(slice_l.fields[1].offset, 4);
    assert_eq!(slice_l.fields[2].offset, 8);
    assert_eq!(slice_l.fields[3].offset, 12);
    assert_eq!(slice_l.fields[4].offset, 16);

    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

#[test]
fn engine_mem_dma_alignment_disjoint_slices_and_pbuf_ring() {
    let src = common::cinch_corpus::source("engine_mem_dma", "engine_mem_dma_alignment_disjoint_slices_and_pbuf_ring");

    run_leak_checked("dma-functional", src, 0);
}

#[test]
fn engine_mem_dma_linear_handle_drop_and_double_release_are_rejected() {
    // 1. Dropping a `%1` linear `DmaBufHandle` without calling `dma-pool-release`
    //    must be rejected at compile time.
    let drop_src = common::cinch_corpus::source("engine_mem_dma", "engine_mem_dma_linear_handle_drop_and_double_release_are_rejected");
    let dir_drop = project_with_dma_pool("dma-linear-drop", drop_src);
    let err_drop = common::check_diagnostics(&dir_drop, "Main.cinch")
        .expect_err("dropping a %1 DmaBufHandle must fail type/multiplicity checking");
    common::cleanup(&dir_drop);
    assert!(
        err_drop.contains("multiplicity %1") && err_drop.contains("never used"),
        "expected linear drop diagnostic, got: {err_drop}"
    );

    // 2. Dropping a `%1` linear `DmaBufHandle` on one branch must also be rejected.
    let branch_drop_src = common::cinch_corpus::source("engine_mem_dma", "engine_mem_dma_linear_handle_drop_and_double_release_are_rejected_2");
    let dir_branch = project_with_dma_pool("dma-linear-branch-drop", branch_drop_src);
    let err_branch = common::check_diagnostics(&dir_branch, "Main.cinch")
        .expect_err("dropping a %1 DmaBufHandle on one branch must be rejected");
    common::cleanup(&dir_branch);
    assert!(
        err_branch.contains("multiplicity %1") && err_branch.contains("unused on some path"),
        "expected linear branch-drop diagnostic, got: {err_branch}"
    );

    // 3. Double-releasing a `%1` linear `DmaBufHandle` must be rejected.
    let double_src = common::cinch_corpus::source("engine_mem_dma", "engine_mem_dma_linear_handle_drop_and_double_release_are_rejected_3");
    let dir_double = project_with_dma_pool("dma-linear-double-release", double_src);
    let err_double = common::check_diagnostics(&dir_double, "Main.cinch")
        .expect_err("double-releasing a %1 DmaBufHandle must be rejected");
    common::cleanup(&dir_double);
    assert!(
        err_double.contains("multiplicity %1") && err_double.contains("used 2 time"),
        "expected linear double-use diagnostic, got: {err_double}"
    );

    // 4. Inspecting via `dma-buf-as-slice` and dropping the returned handle via a
    //    linear continuation must be rejected; releasing it must succeed.
    let inspect_leak_src = common::cinch_corpus::source("engine_mem_dma", "engine_mem_dma_linear_handle_drop_and_double_release_are_rejected_4");
    let dir_inspect = project_with_dma_pool("dma-linear-inspect-drop", inspect_leak_src);
    let err_inspect = common::check_diagnostics(&dir_inspect, "Main.cinch")
        .expect_err("dropping linear DmaBufHandle returned by dma-buf-as-slice must be rejected");
    common::cleanup(&dir_inspect);
    assert!(
        err_inspect.contains("multiplicity %1"),
        "expected linear diagnostic after dma-buf-as-slice, got: {err_inspect}"
    );
}

#[test]
fn engine_mem_dma_steady_state_50k_zero_alloc_zero_atomic_rc() {
    let src = common::cinch_corpus::source("engine_mem_dma", "engine_mem_dma_steady_state_50k_zero_alloc_zero_atomic_rc");

    run_leak_checked("dma-50k-zero-alloc", src, 0);
}
