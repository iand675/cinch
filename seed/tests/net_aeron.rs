//! Integration tests for Wave 5 `Net.Aeron` (`Net.Aeron.Protocol`,
//! `Net.Aeron.Transport`):
//!
//!   1. Stdlib manifest registration (`seed/prelude/package.toml`), canonical
//!      documentation, exact POD ABI layouts (`AeronDataHeader = 32B`,
//!      `AeronStatusHeader = 36B`, `AeronNakHeader = 28B`, `AeronSetupHeader = 32B`),
//!      and transitive `#[no-alloc]` verification across protocol & transport hot paths.
//!   2. Wire protocol codec & transport mechanics: `DATA`, `SM`, `NAK`, `SETUP`,
//!      multi-frame `BEGIN`/`END` fragmentation, 3-partition term rotation
//!      (`active`/`dirty`/`clean`), LRAT-verified Castagnoli CRC32C tamper
//!      rejection, `SM` flow-control backpressure, `Net.Quic.Pacer` pacing /
//!      `SO_TXTIME` + burst coalescing, zero-copy `try-claim`/`commit`, and
//!      lock-free `Engine.Ring.Disruptor` local-host IPC bridge.
//!   3. **5% Lossy + 10% Reordering + 5% Duplicate Deterministic UDP Simulation**
//!      over `Engine.Sim`: streams 2,000 variable-size messages (crossing dozens
//!      of 3-partition term rotations and multi-fragment messages) -> verifies
//!      **100% lossless, strictly ordered, byte-exact delivery** via NAK
//!      retransmission and SM flow control, 0 hangs, 0 leaks.
//!   4. **Live macOS Loopback UDP Transport (`Engine.Reactor.Darwin`) +
//!      50,000-Message Zero-Alloc Hot Loop**: exchanges variable-size messages
//!      over real non-blocking loopback UDP sockets + runs 50,000 steady-state
//!      `aeron-pub-offer` + `aeron-pub-poll-tx` + `aeron-sub-on-datagram` +
//!      `aeron-sub-poll` cycles asserting `allocs == 0`, `atomic_rc == 0`, and
//!      `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1` (`leaked=0`).
//!
//! Routed through `common::drive_with_profile` / `common::check_interfaces` /
//! `common::build_executable` so the exact same suite runs against both the
//! Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{Mode, Package};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const NET_AERON_PROTOCOL: &str = include_str!("../prelude/net/aeron/protocol.cinch");
const NET_AERON_TRANSPORT: &str = include_str!("../prelude/net/aeron/transport.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-net-aeron-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = common::build_executable(&dir, "Main.cinch", &format!("net-aeron-{tag}"))
        .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));

    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "512M")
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
        "{tag}: expected clean leak report (`leaked=0`), got stderr:\n{stderr}"
    );
    (stdout, stderr)
}

// =========================================================================
// 1. Manifest Registration, Exact POD ABI Layouts, Docs, & #[no-alloc]
// =========================================================================

#[test]
fn net_aeron_manifest_abi_layout_and_no_alloc() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, rel_path) in [
        ("Net.Aeron.Protocol", "Net/Aeron/Protocol.cinch"),
        ("Net.Aeron.Transport", "Net/Aeron/Transport.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, rel_path);
    }

    common::assert_documented("Net.Aeron.Protocol", NET_AERON_PROTOCOL);
    common::assert_documented("Net.Aeron.Transport", NET_AERON_TRANSPORT);

    // Check exact POD ABI sizes & #[no-alloc] facts directly via stdlib interfaces.
    let dir = common::project(
        "net-aeron-abi-no-alloc",
        &[
            ("net/aeron/protocol.cinch", NET_AERON_PROTOCOL),
            ("net/aeron/transport.cinch", NET_AERON_TRANSPORT),
            (
                "Main.cinch",
                common::cinch_corpus::source("net_aeron", "net_aeron_manifest_abi_layout_and_no_alloc"),
            ),
        ],
    );

    let ifaces = common::check_interfaces(&dir, "Main.cinch")
        .expect("Net.Aeron.{Protocol,Transport} must pass interface & #[no-alloc] checks");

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

    let proto = iface_of("Net.Aeron.Protocol");
    let trans = iface_of("Net.Aeron.Transport");
    let main_i = iface_of("Main");

    // Exact wire header ABI sizes required by spec:
    assert_eq!(layout_of(proto, "AeronDataHeader").size, 32);
    assert_eq!(layout_of(proto, "AeronStatusHeader").size, 36);
    assert_eq!(layout_of(proto, "AeronNakHeader").size, 28);
    assert_eq!(layout_of(proto, "AeronSetupHeader").size, 32);

    for f in [
        "aeron-align32",
        "aeron-partition-index",
        "aeron-compute-position",
        "aeron-data-compute-crc",
        "aeron-data-verify-crc",
        "aeron-encode-data-frame",
        "aeron-validate-data-frame",
        "aeron-encode-sm",
        "aeron-decode-sm",
        "aeron-encode-nak",
        "aeron-decode-nak",
        "aeron-encode-setup",
        "aeron-decode-setup",
    ] {
        assert_no_alloc(proto, f);
    }

    for f in [
        "aeron-pub-try-claim",
        "aeron-pub-commit",
        "aeron-pub-offer",
        "aeron-pub-poll-tx",
        "aeron-pub-poll-tx-burst",
        "aeron-pub-on-control",
        "aeron-sub-on-datagram",
        "aeron-sub-poll-control",
        "aeron-sub-poll",
    ] {
        assert_no_alloc(trans, f);
    }

    assert_no_alloc(main_i, "probe-protocol-no-alloc");
    assert_no_alloc(main_i, "probe-transport-no-alloc");

    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);

    // Also verify direct stdlib resolution without copying sources into temp project.
    let dir_std = fresh_dir("stdlib-direct");
    std::fs::write(
        dir_std.join("Main.cinch"),
        "import net/aeron/protocol\nimport net/aeron/transport\nmain: Int\nmain = if eq-u32 (aeron-align32 33) 64 then 0 else 1\n",
    )
    .expect("write Main.cinch");
    let code = common::drive_with_profile(
        Mode::Run,
        StageMode::Refresh,
        &dir_std,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("direct stdlib import of Net.Aeron.{Protocol,Transport}");
    let _ = std::fs::remove_dir_all(&dir_std);
    assert_eq!(code, 0);
}

// =========================================================================
// 2. Wire Protocol Codec, Fragmentation, 3-Partition Term Rotation, CRC32C
//    Tamper Rejection, Flow-Control Backpressure, Pacing, & Disruptor IPC
// =========================================================================

#[test]
fn net_aeron_codec_fragmentation_rotation_crc_backpressure_pacing_and_ipc() {
    let src = common::cinch_corpus::source("net_aeron", "net_aeron_codec_fragmentation_rotation_crc_backpressure_pacing_and_ipc");
    build_and_run_leak_checked("codec-transport-ipc", src, 0);
}

// =========================================================================
// 3. 5% Lossy + 10% Reordering + 5% Duplicate Deterministic UDP Simulation
//    over Engine.Sim: 2,000 Variable-Size Messages Crossing Many Terms
// =========================================================================

#[test]
fn net_aeron_5pct_lossy_reordering_2000_msgs_deterministic_sim() {
    let src = common::cinch_corpus::source("net_aeron", "net_aeron_5pct_lossy_reordering_2000_msgs_deterministic_sim");
    let (stdout, _stderr) = build_and_run_leak_checked("sim-5pct-2000-msgs", src, 0);
    assert!(
        stdout.contains("SIM_AERON_5PCT msgs=2000"),
        "expected SIM_AERON_5PCT summary, got:\n{stdout}"
    );
    eprintln!("{stdout}");
}

// =========================================================================
// 4. Live macOS Loopback UDP Transport (`Engine.Reactor.Darwin`) +
//    50,000-Message Zero-Alloc / Zero-Atomic-RC Hot Loop
// =========================================================================

#[cfg(target_os = "macos")]
#[test]
fn net_aeron_darwin_live_udp_loopback_and_50000_zero_alloc_hot_loop() {
    let src = common::cinch_corpus::source("net_aeron", "net_aeron_darwin_live_udp_loopback_and_50000_zero_alloc_hot_loop");
    build_and_run_leak_checked("darwin-udp-and-50k-zero-alloc", src, 0);
}
