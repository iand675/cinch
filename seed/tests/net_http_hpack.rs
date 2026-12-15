//! Integration, RFC 7541 Appendix A/B/C exact wire-byte compliance, ABI layout,
//! `#[no-alloc]` verification, strict error/padding/overflow rejection, automatic
//! Never-Indexed policy, and 50,000-iteration steady-state zero-alloc / zero-atomic-RC
//! / leak-checked tests for `Net.Http.Hpack.{StaticTable,Huffman,Codec}`.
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
const HPACK_STATIC: &str = include_str!("../prelude/net/http/hpack/static-table.cinch");
const HPACK_HUFFMAN: &str = include_str!("../prelude/net/http/hpack/huffman.cinch");
const HPACK_CODEC: &str = include_str!("../prelude/net/http/hpack/codec.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn project_with_hpack(tag: &str, main_src: &str) -> std::path::PathBuf {
    common::project(
        tag,
        &[
            ("prim/atomic.cinch", PRIM_ATOMIC),
            ("engine/types.cinch", ENGINE_TYPES),
            ("net/http/types.cinch", NET_HTTP_TYPES),
            ("net/http/hpack/static-table.cinch", HPACK_STATIC),
            ("net/http/hpack/huffman.cinch", HPACK_HUFFMAN),
            ("net/http/hpack/codec.cinch", HPACK_CODEC),
            ("Main.cinch", main_src),
        ],
    )
}

fn run_leak_checked(tag: &str, src: &str, expected: i32) -> (String, std::time::Duration) {
    let dir = project_with_hpack(tag, src);
    let exe = common::build_executable(&dir, "Main.cinch", "net-http-hpack-test")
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
// 1. Manifest registration, direct stdlib resolution, ABI layouts & #[no-alloc]
// =========================================================================

#[test]
fn net_http_hpack_manifest_abi_and_no_alloc_check() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, path) in [
        ("Net.Http.Hpack.StaticTable", "Net/Http/Hpack/StaticTable.cinch"),
        ("Net.Http.Hpack.Huffman", "Net/Http/Hpack/Huffman.cinch"),
        ("Net.Http.Hpack.Codec", "Net/Http/Hpack/Codec.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, path);
    }

    // Direct stdlib resolution without copying sources into the project directory.
    let dir_std = common::project(
        "hpack-stdlib-resolve",
        &[(
            "Main.cinch",
            common::cinch_corpus::source("net_http_hpack", "net_http_hpack_manifest_abi_and_no_alloc_check"),
        )],
    );
    let code = common::drive_with_profile(
        Mode::Run,
        StageMode::Refresh,
        &dir_std,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("direct stdlib resolution of Net.Http.Hpack.*");
    common::cleanup(&dir_std);
    assert_eq!(code, 0);

    // ABI layout & #[no-alloc] interface assertions across all 3 HPACK modules.
    let src = common::cinch_corpus::source("net_http_hpack", "net_http_hpack_manifest_abi_and_no_alloc_check_2");
    let dir = project_with_hpack("hpack-abi-no-alloc", src);
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");

    let iface_of = |name: &str| {
        ifaces
            .iter()
            .find(|i| i.module == name)
            .unwrap_or_else(|| panic!("missing interface for {name}"))
    };
    let static_iface = iface_of("Net.Http.Hpack.StaticTable");
    let huff_iface = iface_of("Net.Http.Hpack.Huffman");
    let codec_iface = iface_of("Net.Http.Hpack.Codec");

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

    assert_eq!(layout_of(static_iface, "HpackStaticMatch").size, 8);
    assert_eq!(layout_of(huff_iface, "HpackHuffmanTable").size, 16);
    assert_eq!(layout_of(huff_iface, "HpackHuffmanResult").size, 8);
    assert_eq!(layout_of(codec_iface, "HpackIntResult").size, 16);
    assert_eq!(layout_of(codec_iface, "HpackWriteResult").size, 8);
    assert_eq!(layout_of(codec_iface, "HpackHeader").size, 20);
    assert_eq!(layout_of(codec_iface, "HpackDecodeResult").size, 16);
    assert_eq!(layout_of(codec_iface, "HpackDynEntry").size, 24);
    assert_eq!(layout_of(codec_iface, "HpackDynamicTable").size, 16);
    assert_eq!(layout_of(codec_iface, "HpackDecoder").size, 32);
    assert_eq!(layout_of(codec_iface, "HpackEncoder").size, 32);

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
        "hpack-static-name",
        "hpack-static-value",
        "hpack-static-name-len",
        "hpack-static-value-len",
        "hpack-static-from-known",
        "hpack-static-to-known",
        "hpack-static-write-name-dma",
        "hpack-static-write-value-dma",
        "hpack-static-match-known-dma",
        "hpack-static-match-dma",
        "hpack-is-sensitive-known",
        "hpack-is-sensitive-name-dma",
    ] {
        assert_no_alloc(static_iface, f);
    }

    for f in [
        "hpack-huffman-entry",
        "hpack-huffman-code",
        "hpack-huffman-len",
        "hpack-huffman-encode-len",
        "hpack-huffman-encode-len-pure",
        "hpack-huffman-encode-raw",
        "hpack-huffman-decode-raw",
    ] {
        assert_no_alloc(huff_iface, f);
    }

    for f in [
        "hpack-encode-int-raw",
        "hpack-decode-int-raw",
        "hpack-decode-int-u32-raw",
        "hpack-dyn-set-max-size",
        "hpack-dyn-insert",
        "hpack-dyn-get",
        "hpack-dyn-find",
        "hpack-encode-string-raw",
        "hpack-encode-indexed",
        "hpack-encode-table-size-update",
        "hpack-encode-header",
        "hpack-encode-header-with-mode",
        "hpack-decode-block",
    ] {
        assert_no_alloc(codec_iface, f);
    }

    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

// =========================================================================
// 2. All RFC 7541 Appendix A (61 entries) & Appendix C (C.1 .. C.6) Vectors
// =========================================================================

#[test]
fn net_http_hpack_rfc7541_appendix_c_exact_wire_vectors() {
    let src = common::cinch_corpus::source("net_http_hpack", "net_http_hpack_rfc7541_appendix_c_exact_wire_vectors");
    run_leak_checked("hpack-rfc7541-appendix-c", src, 0);
}

// =========================================================================
// 3. Huffman 256-Byte Round-Trip, Strict Error Rejection, Size Updates,
//    Self-Ref Eviction Safety & Automatic High-Entropy Never-Indexed Policy
// =========================================================================

#[test]
fn net_http_hpack_huffman_256_strict_errors_and_never_indexed_policy() {
    let src = common::cinch_corpus::source("net_http_hpack", "net_http_hpack_huffman_256_strict_errors_and_never_indexed_policy");
    run_leak_checked("hpack-huffman-256-errors-policy", src, 0);
}

// =========================================================================
// 4. 50,000-Iteration Steady-State Zero-Alloc / Zero-Atomic-RC / Leak-Free Proof
// =========================================================================

#[test]
fn net_http_hpack_50k_steady_state_zero_alloc_zero_atomic_rc() {
    let src = common::cinch_corpus::source("net_http_hpack", "net_http_hpack_50k_steady_state_zero_alloc_zero_atomic_rc");
    let (_stdout, elapsed) = run_leak_checked("hpack-50k-steady-state", src, 0);
    let secs = elapsed.as_secs_f64();
    let ops_per_sec = 50_000.0 / secs.max(1e-9);
    let ns_per_op = (secs * 1e9) / 50_000.0;
    eprintln!(
        "Net.Http.Hpack 50,000 encode+decode blocks (incl. process+setup): {:.2} ms ({:.2}k blocks/s, {:.1} ns/block), allocs=0, atomic_rcs=0, leaked=0",
        secs * 1000.0,
        ops_per_sec / 1e3,
        ns_per_op
    );
}
