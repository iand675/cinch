//! Integration, RFC 9000 varint & frame codec, RFC 9001 Appendix A bit-for-bit
//! packet protection test vectors, core-routable Connection ID steering, and
//! 50,000-packet zero-allocation hot-loop tests for
//! `Net.Quic.{Types,Varint,Frame,Packet}`.
//!
//! Routed through `common::drive_with_profile_opts` so the exact same suite
//! runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-net-quic-crypto-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("quic-crypto-{tag}"));
    let opts = DriverOptions::default();
    let build_res = common::drive_with_profile_opts(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(exe.clone()),
        &TargetProfile::native(),
        &opts,
    );
    if let Err(e) = build_res {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("{tag}: build failed:\n{e}");
    }

    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "128M")
        .output()
        .expect("run built binary");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);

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

// =========================================================================
// 1. Stdlib manifest registration & #[no-alloc] module check
// =========================================================================

#[test]
fn net_quic_crypto_modules_registered_and_no_alloc_checked() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, rel_path) in [
        ("Net.Quic.Types", "Net/Quic/Types.cinch"),
        ("Net.Quic.Varint", "Net/Quic/Varint.cinch"),
        ("Net.Quic.Frame", "Net/Quic/Frame.cinch"),
        ("Net.Quic.Packet", "Net/Quic/Packet.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, rel_path);
    }

    // Type-check a caller that invokes #[no-alloc] entrypoints from all 4 modules inside #[no-alloc].
    let dir = fresh_dir("no-alloc-check");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_quic_crypto", "net_quic_crypto_modules_registered_and_no_alloc_checked"),
    )
    .expect("write Main.cinch");

    let opts = DriverOptions::default();
    let res = common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &opts,
    );
    let _ = std::fs::remove_dir_all(&dir);
    res.expect("Net.Quic.* #[no-alloc] check must succeed");
}

// =========================================================================
// 2. RFC 9000 §16 & §A.1 Varint exhaustive boundaries, non-minimal decode,
//    fixed-width 2B/4B encoding, and overflow/truncation rejection
// =========================================================================

#[test]
fn quic_varint_rfc9000_boundaries_and_vectors() {
    let src = common::cinch_corpus::source("net_quic_crypto", "quic_varint_rfc9000_boundaries_and_vectors");
    build_and_run_leak_checked("varint-rfc9000", src, 0);
}

// =========================================================================
// 3. RFC 9001 Appendix A bit-for-bit test vectors (A.2, A.3, A.4, A.5)
// =========================================================================

#[test]
fn rfc9001_appendix_a_bit_for_bit_vectors() {
    let src = common::cinch_corpus::source("net_quic_crypto", "rfc9001_appendix_a_bit_for_bit_vectors");
    build_and_run_leak_checked("rfc9001-appendix-a", src, 0);
}

// =========================================================================
// 4. All 22+ QUIC frame types + RFC 9221 DATAGRAM round-trips, PN window
//    reconstruction edge cases, and core-routable CID codec
// =========================================================================

#[test]
fn all_quic_frames_pn_decode_and_core_cid_roundtrips() {
    let src = common::cinch_corpus::source("net_quic_crypto", "all_quic_frames_pn_decode_and_core_cid_roundtrips");
    build_and_run_leak_checked("frames-pn-cid", src, 0);
}

// =========================================================================
// 5. Steady-state 50,000 in-place 1-RTT packet protect+unprotect loop:
//    allocs == 0, atomic_rc == 0, CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1 (leaked=0)
// =========================================================================

#[test]
fn steady_state_50000_1rtt_packets_zero_allocs_zero_atomic_rc() {
    let src = common::cinch_corpus::source("net_quic_crypto", "steady_state_50000_1rtt_packets_zero_allocs_zero_atomic_rc");
    build_and_run_leak_checked("hot-50000-zero-alloc", src, 0);
}
