//! Integration, RFC 9002 compliance, BBRv2 + CUBIC 10 Gbps / 20 ms RTT
//! discrete-event bottleneck simulation, ABI layout, `#[no-alloc]`, and
//! 50,000-iteration zero-allocation / zero-atomic-RC / leak-checked tests for
//! `Net.Quic.{AckMap,Recovery,Bbr,Pacer}`.
//!
//! Routed through `common::project` / `common::drive_with_profile` /
//! `common::check_interfaces` / `common::build_executable` so the exact same
//! suite runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{Mode, Package};
use std::process::Command;

const NET_QUIC_ACKMAP: &str = include_str!("../prelude/net/quic/ack-map.cinch");
const NET_QUIC_RECOVERY: &str = include_str!("../prelude/net/quic/recovery.cinch");
const NET_QUIC_BBR: &str = include_str!("../prelude/net/quic/bbr.cinch");
const NET_QUIC_PACER: &str = include_str!("../prelude/net/quic/pacer.cinch");
const ENGINE_TYPES: &str = include_str!("../prelude/engine/types.cinch");
const PRIM_ATOMIC: &str = include_str!("../prelude/prim/atomic.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn project_with_quic_recovery(tag: &str, main_src: &str) -> std::path::PathBuf {
    common::project(
        tag,
        &[
            ("prim/atomic.cinch", PRIM_ATOMIC),
            ("engine/types.cinch", ENGINE_TYPES),
            ("net/quic/ack-map.cinch", NET_QUIC_ACKMAP),
            ("net/quic/recovery.cinch", NET_QUIC_RECOVERY),
            ("net/quic/bbr.cinch", NET_QUIC_BBR),
            ("net/quic/pacer.cinch", NET_QUIC_PACER),
            ("Main.cinch", main_src),
        ],
    )
}

fn run_leak_checked(tag: &str, src: &str, expected: i32) -> (String, String) {
    let dir = project_with_quic_recovery(tag, src);
    let exe = common::build_executable(&dir, "Main.cinch", "net-quic-recovery-test")
        .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "128M")
        .output()
        .expect("run built binary");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    common::cleanup(&dir);
    assert_eq!(
        out.status.code(),
        Some(expected),
        "{tag}: expected exit {expected}, got {:?} (status: {:?});\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code(),
        out.status
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak report (`leaked=0`); stderr:\n{stderr}"
    );
    (stdout, stderr)
}

// =========================================================================
// 1. Manifest registration, direct stdlib import, ABI layouts & #[no-alloc]
// =========================================================================

#[test]
fn net_quic_recovery_manifest_abi_and_no_alloc() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, path) in [
        ("Net.Quic.AckMap", "Net/Quic/AckMap.cinch"),
        ("Net.Quic.Recovery", "Net/Quic/Recovery.cinch"),
        ("Net.Quic.Bbr", "Net/Quic/Bbr.cinch"),
        ("Net.Quic.Pacer", "Net/Quic/Pacer.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, path);
    }

    // Direct stdlib import without copying module sources into temp project.
    let dir_std = common::project(
        "quic-recovery-stdlib-resolve",
        &[(
            "Main.cinch",
            common::cinch_corpus::source("net_quic_recovery", "net_quic_recovery_manifest_abi_and_no_alloc"),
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
    .expect("direct stdlib import of Net.Quic.{AckMap,Recovery,Bbr,Pacer}");
    common::cleanup(&dir_std);
    assert_eq!(code, 0);

    // Check ABI layouts and #[no-alloc] assertions across all 4 modules.
    let src = common::cinch_corpus::source("net_quic_recovery", "net_quic_recovery_manifest_abi_and_no_alloc_2");
    let dir = project_with_quic_recovery("quic-recovery-abi", src);
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");

    let iface_of = |name: &str| {
        ifaces
            .iter()
            .find(|i| i.module == name)
            .unwrap_or_else(|| panic!("missing interface for {name}"))
    };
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

    let ack_iface = iface_of("Net.Quic.AckMap");
    let rec_iface = iface_of("Net.Quic.Recovery");
    let bbr_iface = iface_of("Net.Quic.Bbr");
    let pac_iface = iface_of("Net.Quic.Pacer");

    assert_eq!(layout_of(ack_iface, "AckMap").size, 56);
    assert_eq!(layout_of(rec_iface, "SentPacketEntry").size, 48);
    assert_eq!(layout_of(rec_iface, "RttEstimator").size, 48);
    assert_eq!(layout_of(pac_iface, "PacerState").size, 48);

    for f in [
        "ack-map-empty",
        "ack-map-is-duplicate",
        "ack-map-has-pn",
        "ack-map-on-recv",
        "ack-map-on-recv-checked",
        "ack-map-first-range",
        "ack-map-extract-ranges-raw",
    ] {
        assert_no_alloc(ack_iface, f);
    }

    for f in [
        "rtt-estimator-init",
        "rtt-estimator-update",
        "rtt-estimator-pto-base-ns",
        "rtt-estimator-loss-delay-ns",
        "recovery-on-packet-sent",
        "recovery-on-ack-received",
        "recovery-on-ack-ranges-received",
        "recovery-pto-duration-ns",
        "recovery-loss-time-ns",
        "recovery-next-timeout-ns",
        "recovery-on-loss-timeout",
    ] {
        assert_no_alloc(rec_iface, f);
    }

    for f in [
        "bbr-on-ack",
        "bbr-on-ecn",
        "bbr-on-persistent-congestion",
        "bbr-cwnd",
        "bbr-pacing-rate",
        "bbr-bdp",
        "cubic-on-ack",
        "cubic-on-loss",
        "cubic-on-persistent-congestion",
        "cubic-cwnd",
        "cubic-pacing-rate",
        "cubic-icbrt-u64",
    ] {
        assert_no_alloc(bbr_iface, f);
    }

    for f in [
        "pacer-init",
        "pacer-refill",
        "pacer-next-send-time-ns",
        "pacer-next-burst-time-ns",
        "pacer-can-send-now",
        "pacer-burst-budget",
        "pacer-on-packet-sent",
    ] {
        assert_no_alloc(pac_iface, f);
    }

    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

// =========================================================================
// 2. AckMap: 256-bit sliding window, reorder, duplicate, large jump,
//    and RFC 9000 multi-gap ACK range extraction across all 4 U64 words
// =========================================================================

#[test]
fn ack_map_sliding_window_reorder_dup_large_jump_and_multi_gap_ranges() {
    let src = common::cinch_corpus::source("net_quic_recovery", "ack_map_sliding_window_reorder_dup_large_jump_and_multi_gap_ranges");
    run_leak_checked("ack-map-full", src, 0);
}

// =========================================================================
// 3. RFC 9002: RTT estimation, packet-threshold (3), time-threshold (9/8 RTT),
//    PTO exponential backoff, persistent congestion (>= 3 * PTO), & AckMap bridge
// =========================================================================

#[test]
fn rfc9002_rtt_loss_thresholds_pto_backoff_and_persistent_congestion() {
    let src = common::cinch_corpus::source("net_quic_recovery", "rfc9002_rtt_loss_thresholds_pto_backoff_and_persistent_congestion");
    run_leak_checked("rfc9002-recovery", src, 0);
}

// =========================================================================
// 4. Deterministic 10 Gbps / 20 ms RTT simulated bottleneck link test:
//    - BBRv2 + Recovery + Pacer at 0.1% loss (> 92% utilization, bounded queue)
//    - BBRv2 + Recovery + Pacer at 1.0% loss (> 92% utilization, bounded queue)
//    - BBRv2 ProbeRTT cycle (> 10.5s) cleanly probes min_rtt & recovers
//    - CUBIC + Recovery + Pacer at 0.1% loss
// =========================================================================

#[test]
fn simulated_10gbps_20ms_link_bbrv2_and_cubic_with_pacer() {
    let src = common::cinch_corpus::source("net_quic_recovery", "simulated_10gbps_20ms_link_bbrv2_and_cubic_with_pacer");
    let (stdout, _stderr) = run_leak_checked("sim-10gbps-bbrv2-cubic", src, 0);
    eprintln!("[sim-10gbps-20ms] {}", stdout.trim());
}

// =========================================================================
// 5. Steady-state 50,000-op send + ack + BBRv2 + CUBIC + AckMap + Pacer loop:
//    allocs == 0, atomic_rc == 0, CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1 (leaked=0)
// =========================================================================

#[test]
fn steady_state_50000_send_ack_pace_zero_alloc_zero_atomic_rc() {
    let src = common::cinch_corpus::source("net_quic_recovery", "steady_state_50000_send_ack_pace_zero_alloc_zero_atomic_rc");
    run_leak_checked("hot-50k-zero-alloc", src, 0);
}
