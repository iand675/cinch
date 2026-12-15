//! Integration, #[no-alloc] Tier-1 dispatch audit, showcase example build & run,
//! live single-port multi-protocol loopback (HTTP/1.1 + Alt-Svc + Date +
//! WebSocket 101 + Static sendfile 200/304/206 + HTTP/2 H2C + gRPC + UDP
//! QUIC/HTTP/3 + RFC 9297 H3 Datagram + Tier-2 Net.Http.Compat), deterministic
//! Engine.Sim tick, and 25,000-cycle zero-allocation / zero-atomic-RC /
//! leak-checked tests for `Net.Http.Server` and `Net.Http.Compat`.
//!
//! Routed through `common::drive_with_profile_opts` / `common::check_interfaces`
//! so the exact same suite runs against both the Rust seed and Stage 3.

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
        "cinch-net-http-unified-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("unified-{tag}"));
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
// 1. Manifest registration, #[no-alloc] Tier-1 server dispatch verification,
//    and `examples/http-world-record/Main.cinch` build + run verification
// =========================================================================

#[test]
fn net_http_unified_manifest_no_alloc_audit_and_world_record_example() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, rel_path) in [
        ("Net.Http.Server", "Net/Http/Server.cinch"),
        ("Net.Http.Compat", "Net/Http/Compat.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, rel_path);
    }

    // Compile-time #[no-alloc] audit across unified Tier-1 server dispatch APIs
    let dir = fresh_dir("no-alloc-audit");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_http_unified", "net_http_unified_manifest_no_alloc_audit_and_world_record_example"),
    )
    .expect("write Main.cinch");

    let ifaces = common::check_interfaces(&dir, "Main.cinch")
        .expect("Net.Http.Server #[no-alloc] Tier-1 audit must check cleanly");
    let main_iface = ifaces
        .iter()
        .find(|i| i.module == "Main")
        .expect("Main interface present");
    let entry = main_iface
        .assertions
        .iter()
        .find(|a| a.name == "audit-unified-tier1-hot")
        .expect("missing assertion for audit-unified-tier1-hot");
    assert!(
        entry.facts.iter().any(|f| f == "no-alloc"),
        "expected no-alloc fact on audit-unified-tier1-hot, got {:?}",
        entry.facts
    );
    let _ = std::fs::remove_dir_all(&dir);

    // Build and run `examples/http-world-record/Main.cinch` with leak check!
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let example_dir = manifest_dir
        .parent()
        .expect("repo root")
        .join("examples/http-world-record");
    assert!(
        example_dir.join("Main.cinch").is_file(),
        "examples/http-world-record/Main.cinch must exist"
    );

    let out_dir = fresh_dir("world-record-example");
    std::fs::copy(example_dir.join("Main.cinch"), out_dir.join("Main.cinch"))
        .expect("stage http-world-record Main.cinch into temp dir");
    let exe = out_dir.join("http-world-record");
    let opts = DriverOptions::default();
    common::drive_with_profile_opts(
        Mode::Build,
        StageMode::Refresh,
        &out_dir,
        "Main.cinch",
        Some(exe.clone()),
        &TargetProfile::native(),
        &opts,
    )
    .expect("examples/http-world-record/Main.cinch must compile cleanly");

    let run = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "128M")
        .output()
        .expect("run http-world-record showcase");
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    let _ = std::fs::remove_dir_all(&out_dir);

    assert_eq!(
        run.status.code(),
        Some(0),
        "http-world-record exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        run.status.code()
    );
    assert!(
        stdout.contains("ALL PROTOCOLS OK"),
        "expected ALL PROTOCOLS OK in stdout, got:\n{stdout}"
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "expected clean leak check on http-world-record, got stderr:\n{stderr}"
    );
}

// =========================================================================
// 2. Unified Single-Port Multi-Protocol Loopback Integration Test
//    (HTTP/1.1 pipelined + Alt-Svc + Date, WS 101 + masked frame,
//     Static 200/304/206 sendfile, HTTP/2 H2C + gRPC unary with trailers,
//     UDP QUIC + HTTP/3 + RFC 9297 H3 Datagram, Tier-2 Net.Http.Compat,
//     TLS ClientHello/ALPN detection, and Engine.Sim deterministic tick)
// =========================================================================

#[test]
fn net_http_unified_single_port_multi_protocol_loopback_and_compat() {
    let src = common::cinch_corpus::source("net_http_unified", "net_http_unified_single_port_multi_protocol_loopback_and_compat");
    build_and_run_leak_checked("single-port-loopback", src, 0);
}

// =========================================================================
// 3. Steady-State 25,000 Unified Tier-1 Dispatch Cycles (H1 + H2 + H3)
//    Asserting allocs == 0, atomic_rc == 0, and CINCH_LEAK_CHECK=1 (leaked=0)
// =========================================================================

#[test]
fn net_http_unified_25000_tier1_dispatch_cycles_zero_alloc_zero_atomic_rc() {
    let src = common::cinch_corpus::source("net_http_unified", "net_http_unified_25000_tier1_dispatch_cycles_zero_alloc_zero_atomic_rc");
    build_and_run_leak_checked("25000-cycles-zero-alloc", src, 0);
}
