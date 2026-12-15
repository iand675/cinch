//! Integration, RFC 9204 Appendix A (all 99 static entries), RFC 9204 Appendix B
//! exact wire-byte interop (B.1..B.5), RFC 7541 Appendix B Huffman + 4-bit nibble
//! DFA, malformed/attack rejection, `#[no-alloc]` interface safety, and 50,000-iter
//! zero-allocation / zero-atomic-RC / leak-checked tests for
//! `Net.Http.Qpack.StaticTable` and `Net.Http.Qpack.Codec`.
//!
//! Routed through `common::project` / `common::drive_with_profile` /
//! `common::check_interfaces` / `common::build_executable` so the exact same
//! suite runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{Mode, Package};
use std::process::Command;
use std::time::Instant;

const PRIM_ATOMIC: &str = include_str!("../prelude/prim/atomic.cinch");
const ENGINE_TYPES: &str = include_str!("../prelude/engine/types.cinch");
const NET_HTTP_TYPES: &str = include_str!("../prelude/net/http/types.cinch");
const NET_HTTP_QPACK_STATIC: &str = include_str!("../prelude/net/http/qpack/static-table.cinch");
const NET_HTTP_QPACK_CODEC: &str = include_str!("../prelude/net/http/qpack/codec.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn project_with_qpack(tag: &str, main_src: &str) -> std::path::PathBuf {
    common::project(
        tag,
        &[
            ("prim/atomic.cinch", PRIM_ATOMIC),
            ("engine/types.cinch", ENGINE_TYPES),
            ("net/http/types.cinch", NET_HTTP_TYPES),
            ("net/http/qpack/static-table.cinch", NET_HTTP_QPACK_STATIC),
            ("net/http/qpack/codec.cinch", NET_HTTP_QPACK_CODEC),
            ("Main.cinch", main_src),
        ],
    )
}

fn run_leak_checked(tag: &str, src: &str, expected: i32) -> (String, std::time::Duration) {
    let dir = project_with_qpack(tag, src);
    let exe = common::build_executable(&dir, "Main.cinch", "net-http-qpack-test")
        .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));
    let started = Instant::now();
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "128M")
        .output()
        .expect("run built binary");
    let elapsed = started.elapsed();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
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
    (stdout, elapsed)
}

// =========================================================================
// 1. Package manifest registration, direct stdlib resolution & #[no-alloc]
// =========================================================================

#[test]
fn net_http_qpack_registered_in_manifest_and_no_alloc_safe() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, path) in [
        ("Net.Http.Qpack.StaticTable", "Net/Http/Qpack/StaticTable.cinch"),
        ("Net.Http.Qpack.Codec", "Net/Http/Qpack/Codec.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, path);
    }

    // Direct stdlib import without copying sources into the project directory.
    let dir_direct = common::project(
        "qpack-stdlib-resolve",
        &[(
            "Main.cinch",
            common::cinch_corpus::source("net_http_qpack", "net_http_qpack_registered_in_manifest_and_no_alloc_safe"),
        )],
    );
    let code = common::drive_with_profile(
        Mode::Run,
        StageMode::Refresh,
        &dir_direct,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("direct stdlib resolution of Net.Http.Qpack.*");
    common::cleanup(&dir_direct);
    assert_eq!(code, 0);

    // Verify POD ABI layouts and #[no-alloc] facts on hot-path functions.
    let src = common::cinch_corpus::source("net_http_qpack", "net_http_qpack_registered_in_manifest_and_no_alloc_safe_2");
    let dir = project_with_qpack("qpack-abi-no-alloc", src);
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");

    let st_iface = ifaces
        .iter()
        .find(|i| i.module == "Net.Http.Qpack.StaticTable")
        .expect("Net.Http.Qpack.StaticTable interface emitted");
    let codec_iface = ifaces
        .iter()
        .find(|i| i.module == "Net.Http.Qpack.Codec")
        .expect("Net.Http.Qpack.Codec interface emitted");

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

    assert_eq!(layout_of(codec_iface, "QpackIntResult").size, 16);
    assert_eq!(layout_of(codec_iface, "QpackStrResult").size, 12);
    assert_eq!(layout_of(codec_iface, "QpackPrefixResult").size, 24);
    assert_eq!(layout_of(codec_iface, "QpackEncodeResult").size, 8);
    assert_eq!(layout_of(codec_iface, "QpackDecodeResult").size, 32);
    assert_eq!(layout_of(codec_iface, "QpackDecoderInst").size, 16);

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
        "qpack-static-is-valid",
        "qpack-static-name",
        "qpack-static-value",
        "qpack-static-name-len",
        "qpack-static-value-len",
        "qpack-static-known-header",
        "qpack-static-from-known",
        "qpack-static-is-sensitive",
        "qpack-static-write-name-dma",
        "qpack-static-write-value-dma",
        "qpack-static-match-name-dma",
        "qpack-static-match-exact-by-name-dma",
        "qpack-static-match-known-exact-dma",
        "qpack-static-match-pair-dma",
    ] {
        assert_no_alloc(st_iface, f);
    }

    for f in [
        "qpack-encode-int",
        "qpack-decode-int",
        "qpack-huffman-encoded-len",
        "qpack-huffman-encode",
        "qpack-huffman-decode",
        "qpack-encode-string",
        "qpack-decode-string",
        "qpack-max-entries",
        "qpack-encode-prefix",
        "qpack-decode-prefix",
        "qpack-table-set-capacity",
        "qpack-table-insert",
        "qpack-table-duplicate",
        "qpack-process-encoder-stream",
        "qpack-decode-decoder-inst",
        "qpack-apply-decoder-inst",
        "qpack-encode-section-zero-hol",
        "qpack-decode-section-zero-hol",
        "qpack-decode-section",
    ] {
        assert_no_alloc(codec_iface, f);
    }

    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

// =========================================================================
// 2. All 99 RFC 9204 Appendix A static table entries & KnownHeader round-trip
// =========================================================================

#[test]
fn net_http_qpack_static_table_all_99_entries_and_known_header_roundtrip() {
    let src = common::cinch_corpus::source("net_http_qpack", "net_http_qpack_static_table_all_99_entries_and_known_header_roundtrip");
    run_leak_checked("qpack-static-99", src, 0);
}

// =========================================================================
// 3. RFC 9204 Appendix B exact wire-byte interop vectors (B.1, B.2, B.3, B.4, B.5)
//    + RFC 7541 Appendix C.4 Huffman + §4.5.1.1 Wraparound + N=1 Sensitivity
// =========================================================================

#[test]
fn net_http_qpack_rfc9204_appendix_b_wire_vectors() {
    let src = common::cinch_corpus::source("net_http_qpack", "net_http_qpack_rfc9204_appendix_b_wire_vectors");
    run_leak_checked("qpack-appendix-b", src, 0);
}

// =========================================================================
// 4. Malformed & attack rejection (bad indices, RIC, Huffman, varints, cap=0)
// =========================================================================

#[test]
fn net_http_qpack_malformed_and_attack_rejection() {
    let src = common::cinch_corpus::source("net_http_qpack", "net_http_qpack_malformed_and_attack_rejection");
    run_leak_checked("qpack-malformed-attacks", src, 0);
}

// =========================================================================
// 5. Steady-state 50,000 Zero-HOL encode + decode iterations:
//    allocs == 0, atomic_rc == 0, CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1 (leaked=0)
// =========================================================================

#[test]
fn net_http_qpack_50k_zero_hol_zero_alloc_zero_atomic_rc() {
    let src = common::cinch_corpus::source("net_http_qpack", "net_http_qpack_50k_zero_hol_zero_alloc_zero_atomic_rc");
    let (_stdout, elapsed) = run_leak_checked("qpack-50k-zero-hol", src, 0);
    let secs = elapsed.as_secs_f64();
    let ops_per_sec = 50_000.0 / secs.max(1e-9);
    eprintln!(
        "Net.Http.Qpack 50,000 zero-HOL encode+decode rounds (incl. process+setup): {:.2} ms ({:.0} rounds/s), allocs=0, atomic_rcs=0, leaked=0",
        secs * 1000.0,
        ops_per_sec
    );
}
