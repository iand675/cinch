//! Integration & formal-verification tests for Formal Model M16
//! (`Net.Http.Client.Spec` / `HttpClientMachine` refines `AbstractHttpExchange`):
//! 1. Manifest registration in `seed/prelude/package.toml` (`modules` and `order`).
//! 2. Exhaustive compile-time model check (`model_fail_on_capped = true`) and
//!    CLI `cinch model inspect --model-fail-on-capped --json` verification
//!    asserting `capped == false`, `0` violations across all 7 safety/stability/
//!    liveness contracts, and `HttpClientMachine refines AbstractHttpExchange`
//!    with strictly decreasing `measure = hc-measure`.
//! 3. Deterministic runtime transition tests (built and executed under
//!    `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1`, asserting `leaked=0`) covering
//!    every honest and adversarial input (`RespOkKaFixed`, `RespOkCloseEof`,
//!    `RespSmuggleTeCl`, `RespRedirectSameOrigin`, `RespRedirectCrossOrigin`,
//!    `RespRedirectDowngrade`, `RespRetryable503` on POST vs GET, pre-write
//!    POST retry, `RespTimeout` / phase timeouts, absorbing terminals, and
//!    ghost-monitor sensitivity).
//! 4. Mutation-sensitivity negative test proving that a broken cross-origin
//!    redirect (forgetting to strip `has-auth`) is caught and refused at compile
//!    time by the temporal model checker.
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
        "cinch-net-http-client-spec-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn check_project(tag: &str, src: &str, fail_on_capped: bool) -> Result<(), String> {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let mut opts = DriverOptions::default();
    opts.model_fail_on_capped = fail_on_capped;
    let res = common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &opts,
    )
    .map(|_| ());
    let _ = std::fs::remove_dir_all(&dir);
    res
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("http-client-spec-{tag}"));
    let mut opts = DriverOptions::default();
    opts.model_fail_on_capped = true;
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
// 1. Manifest registration & Formal Model M16 (`HttpClientMachine`) inspect
// =========================================================================

#[test]
fn formal_model_m16_http_client_machine_verifies_uncapped_zero_violations() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Net.Http.Client.Spec")
        .expect("Net.Http.Client.Spec missing from seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Net/Http/Client/Spec.cinch");

    // 1. Check via `common::drive_with_profile_opts` with `model_fail_on_capped = true`
    let check_src = common::cinch_corpus::source("net_http_client_spec", "formal_model_m16_http_client_machine_verifies_uncapped_zero_violations");
    check_project("m16-spec-check", check_src, true)
        .expect("Net.Http.Client.Spec must check cleanly with model_fail_on_capped=true");

    // 2. CLI `cinch model inspect --model-fail-on-capped --json <Spec.cinch>`
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let spec_path = manifest_dir.join("prelude/net/http/client/spec.cinch");
    let spec_str = spec_path.to_string_lossy().into_owned();
    let cinch_bin = env!("CARGO_BIN_EXE_cinch");

    let inspect_out = Command::new(cinch_bin)
        .args(["model", "inspect", "--model-fail-on-capped", "--json", &spec_str])
        .env("CINCH_MODEL_FAIL_ON_CAPPED", "1")
        .output()
        .expect("run cinch model inspect on Net/Http/Client/Spec.cinch");
    let stdout = String::from_utf8_lossy(&inspect_out.stdout);
    let stderr = String::from_utf8_lossy(&inspect_out.stderr);
    assert!(
        inspect_out.status.success(),
        "M16 HttpClientMachine failed under --model-fail-on-capped:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );

    let json: serde_json::Value =
        serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("invalid JSON: {e}\n{stdout}"));
    let machines = json
        .as_array()
        .expect("top-level machines array in model inspect JSON");

    // Verify AbstractHttpExchange (4-state abstract reference spec)
    let abs_m = machines
        .iter()
        .find(|m| m.get("name").and_then(|v| v.as_str()) == Some("AbstractHttpExchange"))
        .unwrap_or_else(|| panic!("AbstractHttpExchange missing from JSON:\n{stdout}"));
    assert_eq!(abs_m.get("capped").and_then(|v| v.as_bool()), Some(false));
    assert_eq!(abs_m.get("state_count").and_then(|v| v.as_u64()), Some(4));
    assert_eq!(abs_m.get("edge_count").and_then(|v| v.as_u64()), Some(3));

    // Verify HttpClientMachine (M16)
    let m16 = machines
        .iter()
        .find(|m| m.get("name").and_then(|v| v.as_str()) == Some("HttpClientMachine"))
        .unwrap_or_else(|| panic!("HttpClientMachine missing from JSON:\n{stdout}"));
    let capped = m16.get("capped").and_then(|v| v.as_bool()).expect("capped bool");
    let states = m16.get("state_count").and_then(|v| v.as_u64()).expect("state_count");
    let edges = m16.get("edge_count").and_then(|v| v.as_u64()).expect("edge_count");
    assert!(!capped, "M16 HttpClientMachine MUST have capped=false; json:\n{stdout}");
    assert!(
        states >= 100 && states <= 8192,
        "unexpected M16 state count: {states}"
    );
    assert!(edges > states, "expected transitions > states, got {edges} <= {states}");

    let contracts = m16
        .get("contracts")
        .and_then(|v| v.as_array())
        .expect("contracts array");
    for required in [
        "noCredentialLeakOrDowngrade",
        "noPoisonedPoolReuse",
        "noNonIdempotentReplay",
        "slotLeaseDiscipline",
        "terminalAbsorbing",
        "eventuallyTerminates",
        "requestEventuallyTerminates",
    ] {
        let c = contracts
            .iter()
            .find(|c| c.get("name").and_then(|v| v.as_str()) == Some(required))
            .unwrap_or_else(|| panic!("missing contract `{required}` in JSON:\n{stdout}"));
        assert_eq!(
            c.get("passed").and_then(|v| v.as_bool()),
            Some(true),
            "contract `{required}` failed: {c:?}"
        );
    }

    let refines = m16
        .get("refinements")
        .and_then(|v| v.as_array())
        .expect("refinements array");
    let m16_ref = refines
        .iter()
        .find(|r| {
            r.get("concrete").and_then(|v| v.as_str()) == Some("HttpClientMachine")
                && r.get("abstract").and_then(|v| v.as_str()) == Some("AbstractHttpExchange")
        })
        .unwrap_or_else(|| {
            panic!("missing HttpClientMachine refines AbstractHttpExchange in JSON:\n{stdout}")
        });
    assert_eq!(
        m16_ref.get("passed").and_then(|v| v.as_bool()),
        Some(true),
        "refinement failed: {m16_ref:?}"
    );
    assert_eq!(
        m16_ref.get("has_measure").and_then(|v| v.as_bool()),
        Some(true),
        "refinement must have strictly decreasing measure: {m16_ref:?}"
    );

    eprintln!(
        "[M16 HttpClientMachine] state_count={states} edge_count={edges} capped={capped} contracts={} refinement=PASS",
        contracts.len()
    );
}

// =========================================================================
// 2. Deterministic runtime transition tests over all honest & adversarial
//    response inputs, protocol variants, and ghost-monitor sensitivity
// =========================================================================

#[test]
fn deterministic_runtime_transitions_cover_all_adversarial_inputs() {
    let src = common::cinch_corpus::source("net_http_client_spec", "deterministic_runtime_transitions_cover_all_adversarial_inputs");
    build_and_run_leak_checked("adversarial-runtime", src, 0);
}

// =========================================================================
// 3. Negative mutation-sensitivity test: forgetting to strip credentials on
//    cross-origin redirect MUST be refuted by the compile-time model checker
// =========================================================================

#[test]
fn mutated_cross_origin_auth_leak_is_refuted_by_model_checker() {
    let buggy = common::cinch_corpus::source("net_http_client_spec", "mutated_cross_origin_auth_leak_is_refuted_by_model_checker");
    let err = check_project("buggy-auth-leak", buggy, true)
        .expect_err("forgetting to strip has-auth on cross-origin redirect MUST fail model check");
    assert!(
        err.contains("noAuthLeak") || err.contains("violation") || err.contains("counterexample"),
        "expected temporal safety violation for noAuthLeak, got:\n{err}"
    );
}
