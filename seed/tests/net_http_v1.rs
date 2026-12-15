//! Integration, formal-verification (M5 `Http1Machine`), RFC 9112 smuggling &
//! conformance corpus, 1,000-trial Property differential fuzzing, live macOS
//! loopback HTTP/1.1 pipelined server, and 50,000-request zero-allocation
//! hot-loop tests for `Net.Http.V1.{Parser,Conn,Spec}`.
//!
//! Routed through `common::drive_with_profile_opts` so the exact same suite
//! runs against both the Rust seed and the Stage 3 self-hosted compiler.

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
        "cinch-net-http-v1-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("http1-{tag}"));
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
// 1. Manifest registration & #[no-alloc] safety check
// =========================================================================

#[test]
fn net_http_v1_manifest_registration_and_no_alloc_check() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, rel_path) in [
        ("Net.Http.V1.Parser", "Net/Http/V1/Parser.cinch"),
        ("Net.Http.V1.Conn", "Net/Http/V1/Conn.cinch"),
        ("Net.Http.V1.Spec", "Net/Http/V1/Spec.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, rel_path);
    }

    // Compile-time #[no-alloc] audit across all hot-path Parser & Conn entry points
    let dir = fresh_dir("no-alloc-check");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_http_v1", "net_http_v1_manifest_registration_and_no_alloc_check"),
    )
    .expect("write Main.cinch");

    let opts = DriverOptions::default();
    common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &opts,
    )
    .expect("Net.Http.V1.{Parser,Conn} #[no-alloc] hot-path audit must check cleanly");
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 2. Formal Model M5 (`Http1Machine`): capped=false, 0 violations under
//    CINCH_MODEL_FAIL_ON_CAPPED=1 + refinement with decreasing measure
// =========================================================================

#[test]
fn formal_model_m5_http1_machine_verifies_uncapped_zero_violations() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let spec_path = manifest_dir.join("prelude/net/http/v1/spec.cinch");
    let spec_str = spec_path.to_string_lossy().into_owned();
    let cinch_bin = env!("CARGO_BIN_EXE_cinch");

    // 1. Check via `common::drive_with_profile_opts` with `model_fail_on_capped = true`
    let dir = fresh_dir("m5-spec-check");
    std::fs::write(
        dir.join("Main.cinch"),
        common::cinch_corpus::source("net_http_v1", "formal_model_m5_http1_machine_verifies_uncapped_zero_violations"),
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
    .expect("Net.Http.V1.Spec must check cleanly with model_fail_on_capped=true");

    // 2. CLI `cinch model inspect <Spec.cinch> Http1Machine --json` with CINCH_MODEL_FAIL_ON_CAPPED=1
    let inspect_out = Command::new(cinch_bin)
        .args(["model", "inspect", &spec_str, "Http1Machine", "--json"])
        .env("CINCH_MODEL_FAIL_ON_CAPPED", "1")
        .output()
        .expect("run cinch model inspect Http1Machine");
    let stdout = String::from_utf8_lossy(&inspect_out.stdout);
    let stderr = String::from_utf8_lossy(&inspect_out.stderr);
    assert!(
        inspect_out.status.success(),
        "M5 Http1Machine failed under CINCH_MODEL_FAIL_ON_CAPPED=1:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let json: serde_json::Value =
        serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("invalid JSON: {e}\n{stdout}"));
    let machines = json
        .as_array()
        .expect("top-level machines array in model inspect JSON");
    let m5 = machines
        .iter()
        .find(|m| m.get("name").and_then(|v| v.as_str()) == Some("Http1Machine"))
        .unwrap_or_else(|| panic!("Http1Machine missing from JSON:\n{stdout}"));
    let capped = m5.get("capped").and_then(|v| v.as_bool()).expect("capped bool");
    let states = m5.get("state_count").and_then(|v| v.as_u64()).expect("state_count");
    let edges = m5.get("edge_count").and_then(|v| v.as_u64()).expect("edge_count");
    assert!(!capped, "M5 Http1Machine MUST have capped=false; json:\n{stdout}");
    assert!(states >= 50 && states <= 4096, "unexpected M5 state count: {states}");

    let contracts = m5
        .get("contracts")
        .and_then(|v| v.as_array())
        .expect("contracts array");
    assert!(
        contracts.len() >= 5,
        "expected >= 5 verified contracts (always, 2x stable, 2x leads_to), got {contracts:?}"
    );
    for c in contracts {
        assert_eq!(
            c.get("passed").and_then(|v| v.as_bool()),
            Some(true),
            "contract failed: {c:?}"
        );
    }

    let refines = m5
        .get("refinements")
        .and_then(|v| v.as_array())
        .expect("refinements array");
    let m5_ref = refines
        .iter()
        .find(|r| {
            r.get("concrete").and_then(|v| v.as_str()) == Some("Http1Machine")
                && r.get("abstract").and_then(|v| v.as_str()) == Some("AbstractReqResPipe")
        })
        .unwrap_or_else(|| {
            panic!("missing Http1Machine refines AbstractReqResPipe in JSON:\n{stdout}")
        });
    assert_eq!(
        m5_ref.get("passed").and_then(|v| v.as_bool()),
        Some(true),
        "refinement failed: {m5_ref:?}"
    );

    eprintln!(
        "[M5 Http1Machine] state_count={states} edge_count={edges} capped={capped} contracts={} refinement=PASS",
        contracts.len()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// =========================================================================
// 3. RFC 9112 smuggling & malformed corpus (30+ attack vectors) + valid
//    pipelined, incremental NeedMore, chunked, 100-continue & Upgrade cases
// =========================================================================

#[test]
fn rfc9112_smuggling_corpus_and_conformance_suite() {
    let src = common::cinch_corpus::source("net_http_v1", "rfc9112_smuggling_corpus_and_conformance_suite");
    build_and_run_leak_checked("rfc9112-corpus", src, 0);
}

// =========================================================================
// 4. 1,000-trial Effect.Test.Property differential/fuzz test over parser +
//    connection state machine + M5 Http1Machine oracle
// =========================================================================

#[test]
fn property_1000_trial_differential_parser_and_conn_state_machine() {
    let src = common::cinch_corpus::source("net_http_v1", "property_1000_trial_differential_parser_and_conn_state_machine");
    build_and_run_leak_checked("property-1000-diff", src, 0);
}

// =========================================================================
// 5. Live macOS loopback plaintext HTTP/1.1 pipelined keep-alive server +
//    50,000-request steady-state parse+serialize zero-alloc hot loop
// =========================================================================

#[cfg(target_os = "macos")]
#[test]
fn live_macos_loopback_http1_pipelined_server_and_50000_req_zero_alloc_hot_loop() {
    let src = common::cinch_corpus::source("net_http_v1", "live_macos_loopback_http1_pipelined_server_and_50000_req_zero_alloc_hot_loop");
    build_and_run_leak_checked("live-loopback-and-50000-hot", src, 0);
}
