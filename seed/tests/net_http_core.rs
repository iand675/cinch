//! Integration, RFC 7541 / RFC 9204 / RFC 9218 compliance, ABI layout,
//! `#[no-alloc]`, linear `%1` `ResponseWriter` compile-fail, and 50,000-op
//! zero-allocation / zero-atomic-RC / leak-checked tests for `Net.Http.Types`
//! and `Net.Http.Priority`.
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

const NET_HTTP_TYPES: &str = include_str!("../prelude/net/http/types.cinch");
const NET_HTTP_PRIORITY: &str = include_str!("../prelude/net/http/priority.cinch");
const ENGINE_TYPES: &str = include_str!("../prelude/engine/types.cinch");
const PRIM_ATOMIC: &str = include_str!("../prelude/prim/atomic.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn project_with_http_core(tag: &str, main_src: &str) -> std::path::PathBuf {
    common::project(
        tag,
        &[
            ("prim/atomic.cinch", PRIM_ATOMIC),
            ("engine/types.cinch", ENGINE_TYPES),
            ("net/http/types.cinch", NET_HTTP_TYPES),
            ("net/http/priority.cinch", NET_HTTP_PRIORITY),
            ("Main.cinch", main_src),
        ],
    )
}

fn run_leak_checked(tag: &str, src: &str, expected: i32) {
    let dir = project_with_http_core(tag, src);
    let exe = common::build_executable(&dir, "Main.cinch", "net-http-core-test")
        .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "64M")
        .output()
        .expect("run built binary");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(expected),
        "{tag}: expected exit {expected}, got {:?};\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak report (`leaked=0`); stderr:\n{stderr}"
    );
    common::cleanup(&dir);
}

// =========================================================================
// 1. Package manifest registration & direct stdlib resolution
// =========================================================================

#[test]
fn net_http_core_registered_in_stdlib_package_manifest() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, path) in [
        ("Net.Http.Types", "Net/Http/Types.cinch"),
        ("Net.Http.Priority", "Net/Http/Priority.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, path);
    }

    // Direct stdlib import without copying sources into the project directory.
    let dir = common::project(
        "http-core-stdlib-resolve",
        &[(
            "Main.cinch",
            common::cinch_corpus::source("net_http_core", "net_http_core_registered_in_stdlib_package_manifest"),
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
    .expect("direct stdlib resolution of Net.Http.Types & Net.Http.Priority");
    common::cleanup(&dir);
    assert_eq!(code, 0);
}

// =========================================================================
// 2. ABI layouts & #[no-alloc] interface assertions
// =========================================================================

#[test]
fn net_http_core_abi_layouts_and_no_alloc_assertions() {
    let src = common::cinch_corpus::source("net_http_core", "net_http_core_abi_layouts_and_no_alloc_assertions");

    let dir = project_with_http_core("http-core-abi", src);
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");

    let types_iface = ifaces
        .iter()
        .find(|i| i.module == "Net.Http.Types")
        .expect("Net.Http.Types interface emitted");
    let prio_iface = ifaces
        .iter()
        .find(|i| i.module == "Net.Http.Priority")
        .expect("Net.Http.Priority interface emitted");

    fn layout_of<'a>(
        iface: &'a cinch::interface::Iface,
        name: &str,
    ) -> &'a cinch::interface::AbiLayout {
        iface
            .layouts
            .iter()
            .find(|l| l.name == name)
            .unwrap_or_else(|| panic!("missing layout for {name} in {}", iface.module))
    }

    // HttpStatus == 2B POD
    let st_l = layout_of(types_iface, "HttpStatus");
    assert_eq!(st_l.size, 2, "HttpStatus layout: {st_l:?}");
    assert_eq!(st_l.align, 2, "HttpStatus align: {st_l:?}");

    // HeaderPair == 20B POD
    let hp_l = layout_of(types_iface, "HeaderPair");
    assert_eq!(hp_l.size, 20, "HeaderPair layout: {hp_l:?}");
    assert_eq!(hp_l.align, 4, "HeaderPair align: {hp_l:?}");
    let hp_offsets: Vec<u64> = hp_l.fields.iter().map(|f| f.offset).collect();
    assert_eq!(hp_offsets, vec![0, 1, 2, 4, 8, 12, 16]);

    // RequestHead == 48B POD
    let rh_l = layout_of(types_iface, "RequestHead");
    assert_eq!(rh_l.size, 48, "RequestHead layout: {rh_l:?}");
    assert_eq!(rh_l.align, 8, "RequestHead align: {rh_l:?}");
    let rh_offsets: Vec<u64> = rh_l.fields.iter().map(|f| f.offset).collect();
    assert_eq!(rh_offsets, vec![0, 1, 2, 4, 8, 12, 16, 20, 24, 32, 40]);

    // StreamPriority == 4B POD
    let sp_l = layout_of(prio_iface, "StreamPriority");
    assert_eq!(sp_l.size, 4, "StreamPriority layout: {sp_l:?}");
    assert_eq!(sp_l.align, 2, "StreamPriority align: {sp_l:?}");
    let sp_offsets: Vec<u64> = sp_l.fields.iter().map(|f| f.offset).collect();
    assert_eq!(sp_offsets, vec![0, 1, 2]);

    // Verify #[no-alloc] facts on hot-path functions across both modules.
    let assert_no_alloc = |iface: &cinch::interface::Iface, fn_name: &str| {
        let entry = iface
            .assertions
            .iter()
            .find(|a| a.name == fn_name)
            .unwrap_or_else(|| panic!("missing assertion for {}.{}", iface.module, fn_name));
        assert!(
            entry.facts.iter().any(|f| f == "no-alloc"),
            "expected no-alloc fact on {}.{}, got {:?}",
            iface.module,
            fn_name,
            entry.facts
        );
    };

    for f in [
        "http-method-to-u8",
        "http-method-name",
        "http-version-to-u8",
        "http-version-name",
        "status-ok",
        "http-status-line",
        "known-header-bit",
        "known-header-hpack-index",
        "known-header-qpack-index",
        "known-header-wire-name",
        "known-header-match-dma",
        "known-header-match-bytes",
        "req-has-header",
        "req-has-flag",
    ] {
        assert_no_alloc(types_iface, f);
    }

    for f in [
        "stream-priority-default",
        "stream-priority-make-raw",
        "parse-priority-header-dma",
        "prio-sched-enqueue",
        "prio-sched-remove",
        "prio-sched-reprioritize",
        "prio-sched-next",
        "prio-sched-active-count",
    ] {
        assert_no_alloc(prio_iface, f);
    }

    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

// =========================================================================
// 3. All 61 KnownHeaders (RFC 7541 HPACK & RFC 9204 QPACK), case-insensitive
//    matching, bitmask uniqueness, status lines, and ResponseWriter output
// =========================================================================

#[test]
fn net_http_known_headers_rfc7541_rfc9204_matching_and_response_writer() {
    let src = common::cinch_corpus::source("net_http_core", "net_http_known_headers_rfc7541_rfc9204_matching_and_response_writer");

    run_leak_checked("http-core-known-headers-and-writer", src, 0);
}

// =========================================================================
// 4. Linear %1 ResponseWriter compile-fail state machine proofs
// =========================================================================

#[test]
fn net_http_response_writer_linear_state_machine_compile_fail() {
    let expect_reject = |tag: &str, src: &str, needles: &[&str]| {
        let dir = project_with_http_core(tag, src);
        let err = common::check_diagnostics(&dir, "Main.cinch")
            .expect_err(&format!("{tag}: expected compile-time rejection"));
        common::cleanup(&dir);
        for n in needles {
            assert!(
                err.contains(n),
                "{tag}: expected diagnostic containing {n:?}, got:\n{err}"
            );
        }
    };

    // 1. Dropping ResponseHeadPending %1 without finishing must be rejected!
    expect_reject(
        "rw-drop-head-direct",
        common::cinch_corpus::source("net_http_core", "net_http_response_writer_linear_state_machine_compile_fail"),
        &["multiplicity %1", "never used"],
    );

    // 2. Dropping ResponseHeadPending %1 inside `response-with-writer` must be rejected!
    expect_reject(
        "rw-drop-head-scoped",
        common::cinch_corpus::source("net_http_core", "net_http_response_writer_linear_state_machine_compile_fail_2"),
        &["multiplicity %1", "never used"],
    );

    // 3. Dropping ResponseHeadPending %1 on only one branch must be rejected!
    expect_reject(
        "rw-drop-head-branch",
        common::cinch_corpus::source("net_http_core", "net_http_response_writer_linear_state_machine_compile_fail_3"),
        &["multiplicity %1", "unused on some path"],
    );

    // 4. Calling `response-write-body` before `response-finish-head` must be rejected!
    expect_reject(
        "rw-body-before-head",
        common::cinch_corpus::source("net_http_core", "net_http_response_writer_linear_state_machine_compile_fail_4"),
        &["ResponseBodyOpen", "ResponseHeadPending"],
    );

    // 5. Calling `response-write-status` after `response-finish-head` must be rejected!
    expect_reject(
        "rw-status-after-head",
        common::cinch_corpus::source("net_http_core", "net_http_response_writer_linear_state_machine_compile_fail_5"),
        &["ResponseHeadPending", "ResponseBodyOpen"],
    );

    // 6. Calling `response-write-header-known` after `response-finish-head` must be rejected!
    expect_reject(
        "rw-header-after-head",
        common::cinch_corpus::source("net_http_core", "net_http_response_writer_linear_state_machine_compile_fail_6"),
        &["ResponseHeadPending", "ResponseBodyOpen"],
    );

    // 7. Double-calling `response-end` on a `ResponseBodyOpen %1` must be rejected!
    expect_reject(
        "rw-double-end",
        common::cinch_corpus::source("net_http_core", "net_http_response_writer_linear_state_machine_compile_fail_7"),
        &["multiplicity %1", "used 2 time"],
    );

    // 8. Dropping `ResponseClosed %1` without calling `response-finish-closed` must be rejected!
    expect_reject(
        "rw-drop-closed",
        common::cinch_corpus::source("net_http_core", "net_http_response_writer_linear_state_machine_compile_fail_8"),
        &["multiplicity %1", "never used"],
    );

    // 9. Private constructor `MkResponseHeadPending` cannot be forged outside `Net.Http.Types`!
    expect_reject(
        "rw-private-ctor",
        common::cinch_corpus::source("net_http_core", "net_http_response_writer_linear_state_machine_compile_fail_9"),
        &["MkResponseHeadPending"],
    );

    // 10. Valid full linear transition pipeline MUST compile cleanly!
    let valid_src = common::cinch_corpus::source("net_http_core", "net_http_response_writer_linear_state_machine_compile_fail_10");
    let dir_ok = project_with_http_core("rw-valid-pipeline", valid_src);
    common::check(&dir_ok, "Main.cinch")
        .expect("valid linear ResponseWriter pipeline must compile cleanly");
    common::cleanup(&dir_ok);
}

// =========================================================================
// 5. RFC 9218 Priority Header Parser, PriorityScheduler semantics, and
//    50,000-op steady-state 0-alloc / 0-atomic-RC / leaked=0 hot loop
// =========================================================================

#[test]
fn net_http_priority_rfc9218_scheduler_and_50k_zero_alloc_hot_loop() {
    let src = common::cinch_corpus::source("net_http_core", "net_http_priority_rfc9218_scheduler_and_50k_zero_alloc_hot_loop");

    run_leak_checked("http-priority-rfc9218-50k", src, 0);
}
