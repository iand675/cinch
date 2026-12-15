//! Integration, formal-verification (M8 `QuicMachine`), protocol feature
//! (handshake, Stateless Retry, 3x anti-amplification, 0-RTT + AntiReplayFilter,
//! 1-RTT KeyUpdate, RFC 9221 DATAGRAM, UDP_GSO burst packing, RFC 9000 §9 NAT
//! Connection Migration), 1,000-seed deterministic chaos simulation, and
//! 20,000-cycle zero-allocation / zero-atomic-RC / leak-checked tests for
//! `Net.Quic.{Stream,Conn,Endpoint,Spec}`.
//!
//! Routed through `common::drive_with_profile_opts` / `common::check_interfaces`
//! so the exact same suite runs against both the Rust seed and the Stage 3
//! self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-net-quic-conn-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("quic-conn-{tag}"));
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
        .env("CINCH_HEAP_LIMIT", "256M")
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
// 1. Manifest registration, direct stdlib import, & #[no-alloc] safety check
// =========================================================================

#[test]
fn net_quic_conn_manifest_and_no_alloc() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, rel_path) in [
        ("Net.Quic.Stream", "Net/Quic/Stream.cinch"),
        ("Net.Quic.Conn", "Net/Quic/Conn.cinch"),
        ("Net.Quic.Endpoint", "Net/Quic/Endpoint.cinch"),
        ("Net.Quic.Spec", "Net/Quic/Spec.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, rel_path);
    }

    // Verify direct stdlib import AND transitive #[no-alloc] safety across
    // Stream, Conn, and Endpoint hot-path APIs via `common::check_interfaces`.
    let dir = fresh_dir("stdlib-no-alloc-check");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_quic_conn", "net_quic_conn_manifest_and_no_alloc"),
    )
    .expect("write Main.cinch");

    let ifaces = common::check_interfaces(&dir, "Main.cinch")
        .expect("Net.Quic.{Stream,Conn,Endpoint,Spec} must pass #[no-alloc] verification");
    let main_iface = ifaces
        .iter()
        .find(|i| i.module == "Main")
        .expect("Main interface present");
    for fn_name in [
        "probe-stream-no-alloc",
        "probe-conn-no-alloc",
        "probe-endpoint-no-alloc",
    ] {
        let entry = main_iface
            .assertions
            .iter()
            .find(|a| a.name == fn_name)
            .unwrap_or_else(|| panic!("missing assertion for {fn_name}"));
        assert!(
            entry.facts.iter().any(|f| f == "no-alloc"),
            "expected no-alloc fact on {fn_name}, got {:?}",
            entry.facts
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 2. Formal Model M8 (`QuicMachine`): capped=false, 0 violations under
//    CINCH_MODEL_FAIL_ON_CAPPED=1 + refinement to AbstractOrderedByteStream
// =========================================================================

#[test]
fn formal_model_m8_quic_machine_verifies_uncapped_zero_violations() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let spec_path = manifest_dir.join("prelude/net/quic/spec.cinch");
    let spec_str = spec_path.to_string_lossy().into_owned();
    let cinch_bin = env!("CARGO_BIN_EXE_cinch");

    // 1. Check via `common::drive_with_profile_opts` with `model_fail_on_capped = true`
    let dir = fresh_dir("m8-spec-check");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_quic_conn", "formal_model_m8_quic_machine_verifies_uncapped_zero_violations"),
    )
    .expect("write Main.cinch");

    let mut strict_opts = DriverOptions::default();
    strict_opts.model_fail_on_capped = true;
    common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &strict_opts,
    )
    .expect("Net.Quic.Spec must check cleanly with model_fail_on_capped=true");
    let _ = std::fs::remove_dir_all(&dir);

    // 2. CLI `cinch model inspect <Spec.cinch> QuicMachine --json` with CINCH_MODEL_FAIL_ON_CAPPED=1
    let inspect_out = Command::new(cinch_bin)
        .args(["model", "inspect", &spec_str, "QuicMachine", "--json"])
        .env("CINCH_MODEL_FAIL_ON_CAPPED", "1")
        .output()
        .expect("run cinch model inspect QuicMachine");
    let stdout = String::from_utf8_lossy(&inspect_out.stdout);
    let stderr = String::from_utf8_lossy(&inspect_out.stderr);
    assert!(
        inspect_out.status.success(),
        "M8 QuicMachine failed under CINCH_MODEL_FAIL_ON_CAPPED=1:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let json: serde_json::Value =
        serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("invalid JSON: {e}\n{stdout}"));
    let machines = json
        .as_array()
        .expect("top-level machines array in model inspect JSON");
    let m8 = machines
        .iter()
        .find(|m| m.get("name").and_then(|v| v.as_str()) == Some("QuicMachine"))
        .unwrap_or_else(|| panic!("QuicMachine missing from JSON:\n{stdout}"));
    let capped = m8.get("capped").and_then(|v| v.as_bool()).expect("capped bool");
    let states = m8
        .get("state_count")
        .and_then(|v| v.as_u64())
        .expect("state_count");
    let edges = m8
        .get("edge_count")
        .and_then(|v| v.as_u64())
        .expect("edge_count");
    assert!(!capped, "M8 QuicMachine MUST have capped=false; json:\n{stdout}");
    assert!(states > 10 && states < 65536, "unexpected M8 state count: {states}");

    let contracts = m8
        .get("contracts")
        .and_then(|v| v.as_array())
        .expect("contracts array");
    assert!(
        contracts.len() >= 5,
        "expected >= 5 verified contracts, got {contracts:?}"
    );
    for c in contracts {
        assert_eq!(
            c.get("passed").and_then(|v| v.as_bool()),
            Some(true),
            "contract failed: {c:?}"
        );
    }

    let refines = m8
        .get("refinements")
        .and_then(|v| v.as_array())
        .expect("refinements array");
    let m8_ref = refines
        .iter()
        .find(|r| {
            r.get("concrete").and_then(|v| v.as_str()) == Some("QuicMachine")
                && r.get("abstract").and_then(|v| v.as_str()) == Some("AbstractOrderedByteStream")
        })
        .unwrap_or_else(|| {
            panic!("missing QuicMachine refines AbstractOrderedByteStream in JSON:\n{stdout}")
        });
    assert_eq!(
        m8_ref.get("passed").and_then(|v| v.as_bool()),
        Some(true),
        "refinement failed: {m8_ref:?}"
    );
    assert_eq!(
        m8_ref.get("has_measure").and_then(|v| v.as_bool()),
        Some(true),
        "refinement must have measure: {m8_ref:?}"
    );

    eprintln!(
        "[M8 QuicMachine] state_count={states} edge_count={edges} capped={capped} contracts={} refinement=PASS",
        contracts.len()
    );
}

// =========================================================================
// 3. Full Protocol Suite: Handshake, Stateless Retry, 3x Anti-Amplification,
//    0-RTT + AntiReplayFilter, 1-RTT KeyUpdate, RFC 9221 DATAGRAM, UDP_GSO
//    Burst Packing, and NAT Connection Migration (PATH_CHALLENGE/RESPONSE)
// =========================================================================

#[test]
fn quic_protocol_handshake_retry_amp_0rtt_keyupdate_datagram_gso_migration() {
    let src = common::cinch_corpus::source("net_quic_conn", "quic_protocol_handshake_retry_amp_0rtt_keyupdate_datagram_gso_migration");
    build_and_run_leak_checked("protocol-suite", src, 0);
}

// =========================================================================
// 4. 1,000-Seed Deterministic Chaos Simulation (5% drop + 10% reorder +
//    5% duplicate + mid-transfer NAT IP/port migration) over Engine.Sim
// =========================================================================

#[test]
fn quic_1000_seed_deterministic_chaos_simulation() {
    let src = common::cinch_corpus::source("net_quic_conn", "quic_1000_seed_deterministic_chaos_simulation");
    build_and_run_leak_checked("chaos-1000-seeds", src, 0);
}

// =========================================================================
// 5. Steady-State 20,000 1-RTT Send/Recv Stream Packet Cycles:
//    0 heap allocs, 0 atomic RC ops, CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1
// =========================================================================

#[test]
fn quic_steady_state_20000_cycles_zero_alloc_zero_atomic_rc() {
    let src = common::cinch_corpus::source("net_quic_conn", "quic_steady_state_20000_cycles_zero_alloc_zero_atomic_rc");
    build_and_run_leak_checked("hot-20k-zero-alloc", src, 0);
}
