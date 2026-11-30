//! Integration & formal-verification tests for Formal Model M16
//! (`Net.Http.Client.Spec` / `HttpClientMachine` refines `AbstractHttpExchange`):
//! 1. Manifest registration in `seed/prelude/.cinchpkg` (`modules` and `order`).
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

const STDLIB_PKG: &str = include_str!("../prelude/.cinchpkg");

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
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/.cinchpkg");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Net.Http.Client.Spec")
        .expect("Net.Http.Client.Spec missing from seed/prelude/.cinchpkg modules");
    assert_eq!(entry.path, "Net/Http/Client/Spec.cinch");
    assert!(
        pkg.order.iter().any(|m| m == "Net.Http.Client.Spec"),
        "Net.Http.Client.Spec missing from seed/prelude/.cinchpkg order"
    );

    // 1. Check via `common::drive_with_profile_opts` with `model_fail_on_capped = true`
    let check_src = r#"
module Main where
  import Net.Http.Client.Spec

  main :: Int
  main = if hc-safety-ok hc-model-init then 0 else 1
"#;
    check_project("m16-spec-check", check_src, true)
        .expect("Net.Http.Client.Spec must check cleanly with model_fail_on_capped=true");

    // 2. CLI `cinch model inspect --model-fail-on-capped --json <Spec.cinch>`
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let spec_path = manifest_dir.join("prelude/Net/Http/Client/Spec.cinch");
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
    let src = r#"
module Main where
  import Data.Bool
  import Data.Nat
  import Data.Option
  import Net.Http.Client.Spec

  unwrap-state :: Option ClientModelState -> ClientModelState
  unwrap-state o = case o of
    Some s -> s
    None -> hc-model-init

  is-none-state :: Option ClientModelState -> Bool
  is-none-state o = case o of
    None -> True
    Some _ -> False

  -- Helper: start -> send -> finish-send into CReadingHead
  to-reading-head :: ClientProto -> Bool -> Bool -> Bool -> ClientModelState
  to-reading-head pr idemp is-https auth =
    let s1 = unwrap-state (hc-step-start pr idemp is-https auth hc-model-init) in
    let s2 = unwrap-state (hc-step-send s1) in
    unwrap-state (hc-step-finish-send s2)

  -- 1. Honest keep-alive fixed-body across ProtoH1, ProtoH2, ProtoH3
  test-ok-ka-fixed :: ClientProto -> Bool
  test-ok-ka-fixed pr =
    let rh = to-reading-head pr True True True in
    let b1 = unwrap-state (hc-step-recv-head RespOkKaFixed rh) in
    let b2 = unwrap-state (hc-step-read-body b1) in
    let done = unwrap-state (hc-step-read-body b2) in
    hc-safety-ok rh
      && hc-safety-ok b1
      && hc-safety-ok b2
      && hc-safety-ok done
      && client-proto-eq done.proto pr
      && client-phase-eq b1.phase CReadingBody && b1.body-rem == 2 && b1.slot-held && b1.pool-active == 1
      && client-phase-eq b2.phase CReadingBody && b2.body-rem == 1 && b2.slot-held && b2.pool-active == 1
      && client-phase-eq done.phase CCompleted
      && done.keep-alive
      && not done.eof-body
      && not done.slot-held
      && done.pool-active == 0
      && not done.poisoned-reuse
      && is-none-state (hc-step-send done)
      && is-none-state (hc-step-timeout done)

  -- 2. Honest close-delimited EOF body: MUST close slot, never poison pool
  test-ok-close-eof :: Bool
  test-ok-close-eof =
    let rh = to-reading-head ProtoH1 True False False in
    let b1 = unwrap-state (hc-step-recv-head RespOkCloseEof rh) in
    let done = unwrap-state (hc-step-read-body b1) in
    hc-safety-ok b1
      && hc-safety-ok done
      && client-phase-eq b1.phase CReadingBody
      && not b1.keep-alive
      && b1.eof-body
      && b1.body-rem == 1
      && client-phase-eq done.phase CCompleted
      && not done.keep-alive
      && done.eof-body
      && not done.slot-held
      && done.pool-active == 0
      && not done.poisoned-reuse

  -- 3. Adversarial RespSmuggleTeCl: MUST fail, mark smuggle-seen, close slot, stay absorbing
  test-smuggle-te-cl :: Bool
  test-smuggle-te-cl =
    let rh = to-reading-head ProtoH1 True True True in
    let failed = unwrap-state (hc-step-recv-head RespSmuggleTeCl rh) in
    hc-safety-ok failed
      && client-phase-eq failed.phase CFailed
      && failed.smuggle-seen
      && not failed.slot-held
      && failed.pool-active == 0
      && not failed.poisoned-reuse
      && failed.terminal-entered
      && is-none-state (hc-step-read-body failed)
      && is-none-state (hc-step-reacquire failed)
      && is-none-state (hc-step-recv-head RespOkKaFixed failed)

  -- 4. Adversarial RespRedirectCrossOrigin: MUST strip has-auth when origin changes 0 -> 1
  test-redirect-cross-origin :: Bool
  test-redirect-cross-origin =
    let rh0 = to-reading-head ProtoH2 True True True in
    let redir = unwrap-state (hc-step-recv-head RespRedirectCrossOrigin rh0) in
    let acq = unwrap-state (hc-step-reacquire redir) in
    let sending = unwrap-state (hc-step-send acq) in
    let rh1 = unwrap-state (hc-step-finish-send sending) in
    let b1 = unwrap-state (hc-step-recv-head RespOkKaFixed rh1) in
    let b2 = unwrap-state (hc-step-read-body b1) in
    let done = unwrap-state (hc-step-read-body b2) in
    hc-safety-ok redir
      && hc-safety-ok sending
      && hc-safety-ok done
      && client-phase-eq redir.phase CRedirecting
      && redir.origin-id == 1
      && not redir.has-auth
      && not redir.slot-held
      && redir.pool-active == 0
      && redir.redirect-hops == 1
      && client-phase-eq sending.phase CSending
      && not sending.auth-leaked
      && not sending.has-auth
      && client-phase-eq done.phase CCompleted
      && not done.slot-held
      && done.pool-active == 0

  -- 5. Same-origin redirects preserve auth up to max_hops=2; 3rd hop fails safely
  test-redirect-same-origin-and-cap :: Bool
  test-redirect-same-origin-and-cap =
    let rh0 = to-reading-head ProtoH3 True True True in
    let r1 = unwrap-state (hc-step-recv-head RespRedirectSameOrigin rh0) in
    let rh1 = unwrap-state (hc-step-finish-send (unwrap-state (hc-step-send (unwrap-state (hc-step-reacquire r1))))) in
    let r2 = unwrap-state (hc-step-recv-head RespRedirectSameOrigin rh1) in
    let rh2 = unwrap-state (hc-step-finish-send (unwrap-state (hc-step-send (unwrap-state (hc-step-reacquire r2))))) in
    let failed = unwrap-state (hc-step-recv-head RespRedirectSameOrigin rh2) in
    hc-safety-ok r1
      && hc-safety-ok r2
      && hc-safety-ok failed
      && r1.origin-id == 0 && r1.has-auth && r1.redirect-hops == 1
      && r2.origin-id == 0 && r2.has-auth && r2.redirect-hops == 2
      && client-phase-eq failed.phase CFailed
      && failed.redirect-hops == 2
      && not failed.slot-held
      && failed.pool-active == 0

  -- 6. Adversarial RespRedirectDowngrade (https -> http): MUST reject into CFailed
  test-redirect-downgrade :: Bool
  test-redirect-downgrade =
    let rh = to-reading-head ProtoH1 True True True in
    let failed = unwrap-state (hc-step-recv-head RespRedirectDowngrade rh) in
    hc-safety-ok failed
      && client-phase-eq failed.phase CFailed
      && failed.scheme-https
      && not failed.downgrade-followed
      && not failed.slot-held
      && failed.pool-active == 0
      && failed.terminal-entered

  -- 7. RespRetryable503 on GET (idempotent) vs POST (non-idempotent after bytes-sent)
  test-retry-get-vs-post :: Bool
  test-retry-get-vs-post =
    -- GET retries once, then fails on second 503 (max_retries = 1)
    let get-rh0 = to-reading-head ProtoH1 True True False in
    let get-ret = unwrap-state (hc-step-recv-head RespRetryable503 get-rh0) in
    let get-rh1 = unwrap-state (hc-step-finish-send (unwrap-state (hc-step-send (unwrap-state (hc-step-reacquire get-ret))))) in
    let get-fail = unwrap-state (hc-step-recv-head RespRetryable503 get-rh1) in
    -- POST after bytes-sent MUST NOT retry -> immediate CFailed with retries == 0
    let post-rh = to-reading-head ProtoH1 False True True in
    let post-fail = unwrap-state (hc-step-recv-head RespRetryable503 post-rh) in
    -- POST BEFORE bytes-sent (CAcquired pre-write fault) MAY safely retry once
    let post-acq = unwrap-state (hc-step-start ProtoH1 False True True hc-model-init) in
    let post-pre-ret = unwrap-state (hc-step-prewrite-retry post-acq) in
    let post-acq2 = unwrap-state (hc-step-reacquire post-pre-ret) in
    let post-rh2 = unwrap-state (hc-step-finish-send (unwrap-state (hc-step-send post-acq2))) in
    let post-done = unwrap-state (hc-step-read-body (unwrap-state (hc-step-read-body (unwrap-state (hc-step-recv-head RespOkKaFixed post-rh2))))) in
    hc-safety-ok get-ret
      && hc-safety-ok get-fail
      && hc-safety-ok post-fail
      && hc-safety-ok post-pre-ret
      && hc-safety-ok post-done
      && client-phase-eq get-ret.phase CRetrying && get-ret.retries == 1 && not get-ret.slot-held && get-ret.pool-active == 0
      && client-phase-eq get-fail.phase CFailed && get-fail.retries == 1 && not get-fail.slot-held
      && client-phase-eq post-fail.phase CFailed && post-fail.retries == 0 && not post-fail.non-idempotent-replayed && not post-fail.slot-held
      && client-phase-eq post-pre-ret.phase CRetrying && post-pre-ret.retries == 1 && not post-pre-ret.non-idempotent-replayed && not post-pre-ret.slot-held
      && client-phase-eq post-done.phase CCompleted && not post-done.slot-held && post-done.pool-active == 0

  -- 8. RespTimeout (in CReadingHead) and mid-body phase timeout (`hc-step-timeout`)
  test-timeouts :: Bool
  test-timeouts =
    let rh = to-reading-head ProtoH2 True True True in
    let t1 = unwrap-state (hc-step-recv-head RespTimeout rh) in
    let body = unwrap-state (hc-step-recv-head RespOkKaFixed rh) in
    let t2 = unwrap-state (hc-step-timeout body) in
    hc-safety-ok t1
      && hc-safety-ok t2
      && client-phase-eq t1.phase CTimedOut && not t1.slot-held && t1.pool-active == 0 && t1.terminal-entered
      && client-phase-eq t2.phase CTimedOut && not t2.slot-held && t2.pool-active == 0 && t2.body-rem == 0 && t2.terminal-entered
      && is-none-state (hc-step-read-body t2)

  -- 9. Ghost-monitor sensitivity check (`hc-check-poisoned`)
  test-poison-monitor-sensitivity :: Bool
  test-poison-monitor-sensitivity =
    not (hc-check-poisoned False True 0 False False True)
      && hc-check-poisoned False True 1 False False True
      && hc-check-poisoned False True 0 True False True
      && hc-check-poisoned False True 0 False True True
      && hc-check-poisoned False True 0 False False False
      && not (hc-check-poisoned False False 2 True True False)

  main :: Int
  main =
    if test-ok-ka-fixed ProtoH1
       && test-ok-ka-fixed ProtoH2
       && test-ok-ka-fixed ProtoH3
       && test-ok-close-eof
       && test-smuggle-te-cl
       && test-redirect-cross-origin
       && test-redirect-same-origin-and-cap
       && test-redirect-downgrade
       && test-retry-get-vs-post
       && test-timeouts
       && test-poison-monitor-sensitivity
    then 0
    else 1
"#;
    build_and_run_leak_checked("adversarial-runtime", src, 0);
}

// =========================================================================
// 3. Negative mutation-sensitivity test: forgetting to strip credentials on
//    cross-origin redirect MUST be refuted by the compile-time model checker
// =========================================================================

#[test]
fn mutated_cross_origin_auth_leak_is_refuted_by_model_checker() {
    let buggy = r#"
module Main where
  import Data.Bool
  import Data.Nat
  import Data.Option
  import Net.Http.Client.Spec

  buggy-recv-head :: RespInput -> ClientModelState -> Option ClientModelState
  buggy-recv-head inp s = case s.phase of
    CReadingHead ->
      case inp of
        RespRedirectCrossOrigin ->
          if s.redirect-hops < 2 then
            -- BUG: moves to origin-id = 1 WITHOUT stripping has-auth!
            Some (ClientModelState {
              phase = CRedirecting,
              proto = s.proto,
              method-idempotent = s.method-idempotent,
              bytes-sent = False,
              scheme-https = s.scheme-https,
              origin-id = 1,
              has-auth = s.has-auth,
              auth-leaked = s.auth-leaked,
              downgrade-followed = s.downgrade-followed,
              non-idempotent-replayed = s.non-idempotent-replayed,
              poisoned-reuse = s.poisoned-reuse,
              slot-held = False,
              pool-active = 0,
              keep-alive = False,
              eof-body = False,
              body-rem = 0,
              smuggle-seen = s.smuggle-seen,
              redirect-hops = s.redirect-hops + 1,
              retries = s.retries,
              terminal-entered = s.terminal-entered
            })
          else hc-step-recv-head inp s
        _ -> hc-step-recv-head inp s
    _ -> None

  machine BuggyClientMachine where
    state = ClientModelState
    init = hc-model-init
    actions = [hc-step-start, hc-step-send, hc-step-finish-send, buggy-recv-head, hc-step-read-body, hc-step-reacquire]
    max_states = 8192

  contract safety noAuthLeak for BuggyClientMachine where
    always = (\s -> not s.auth-leaked)

  main :: Int
  main = 0
"#;
    let err = check_project("buggy-auth-leak", buggy, true)
        .expect_err("forgetting to strip has-auth on cross-origin redirect MUST fail model check");
    assert!(
        err.contains("noAuthLeak") || err.contains("violation") || err.contains("counterexample"),
        "expected temporal safety violation for noAuthLeak, got:\n{err}"
    );
}
