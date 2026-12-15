//! Integration tests for `Engine.Timer` (4-level hierarchical hashed timer wheel
//! + `CoarseClockCache` RFC 9110 date formatter) and `Engine.Timer.Spec`
//! (compile-time TLA+-style formal proof M4 `TimerWheelMachine`).
//!
//! Routed through `common::project` / `common::drive_with_profile_opts` /
//! `common::build_executable` so the exact same suite runs against both the
//! Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use std::process::Command;

const ENGINE_TYPES: &str = include_str!("../prelude/engine/types.cinch");
const PRIM_ATOMIC: &str = include_str!("../prelude/prim/atomic.cinch");
const ENGINE_TIMER: &str = include_str!("../prelude/engine/timer.cinch");
const ENGINE_TIMER_SPEC: &str = include_str!("../prelude/engine/timer/spec.cinch");
const DATA_FINITE: &str = include_str!("../prelude/data/finite.cinch");
const EFFECT_TEST_PROPERTY: &str = include_str!("../prelude/effect/test/property.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn project_with_timer(tag: &str, main_src: &str) -> std::path::PathBuf {
    common::project(
        tag,
        &[
            ("prim/atomic.cinch", PRIM_ATOMIC),
            ("engine/types.cinch", ENGINE_TYPES),
            ("engine/timer.cinch", ENGINE_TIMER),
            ("engine/timer/spec.cinch", ENGINE_TIMER_SPEC),
            ("data/finite.cinch", DATA_FINITE),
            ("effect/test/property.cinch", EFFECT_TEST_PROPERTY),
            ("Main.cinch", main_src),
        ],
    )
}

fn run_leak_checked(tag: &str, src: &str, expected: i32) {
    let dir = project_with_timer(tag, src);
    let exe = common::build_executable(&dir, "Main.cinch", "engine-timer-test")
        .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "128M")
        .output()
        .expect("run built binary");
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(expected),
        "{tag}: expected exit {expected}, got {:?};\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak report; stderr:\n{stderr}"
    );
    common::cleanup(&dir);
}

#[test]
fn engine_timer_and_spec_registered_in_stdlib_package_manifest() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, path) in [
        ("Engine.Timer", "Engine/Timer.cinch"),
        ("Engine.Timer.Spec", "Engine/Timer/Spec.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} listed in seed/prelude/package.toml modules"));
        assert_eq!(entry.path, path);
    }
}

#[test]
fn engine_timer_m4_formal_model_verifies_uncapped_zero_violations() {
    let main_src = common::cinch_corpus::source("engine_timer", "engine_timer_m4_formal_model_verifies_uncapped_zero_violations");
    let dir = common::project(
        "engine-timer-m4-spec",
        &[
            ("engine/timer/spec.cinch", ENGINE_TIMER_SPEC),
            ("Main.cinch", main_src),
        ],
    );

    // 1. Check via `common::drive_with_profile_opts` with `model_fail_on_capped = true`
    // (works under both Rust seed and Stage 3 self-hosted compiler).
    let mut opts = DriverOptions::default();
    opts.model_fail_on_capped = true;
    common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &opts,
    )
    .expect("M4 TimerWheelMachine check must succeed with model_fail_on_capped=true");

    let manifest = std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .expect("read build/Main.manifest.json");
    for needle in [
        "\"contract\":\"noEarlyFireAndExactCount\"",
        "\"contract\":\"timerDeadlockFree\"",
        "\"contract\":\"allTimersFire\"",
        "\"contract\":\"allActiveDrain\"",
        "refines TimerWheelMachine AbstractTimerSet",
        "measure strictly decreasing",
        "0 violations",
    ] {
        assert!(
            manifest.contains(needle),
            "expected manifest to contain {needle:?}, got:\n{manifest}"
        );
    }
    assert!(
        !manifest.contains("[CAPPED") && !manifest.contains("capped: true"),
        "M4 must not be capped; manifest:\n{manifest}"
    );

    // 2. Also verify via `cinch model inspect --json` with `CINCH_MODEL_FAIL_ON_CAPPED=1`
    // on `Engine.Timer.Spec.cinch` directly and assert `capped: false` & 0 violations.
    let spec_file = dir.join("engine/timer/spec.cinch");
    let bin = env!("CARGO_BIN_EXE_cinch");
    let inspect = Command::new(bin)
        .args([
            "model",
            "inspect",
            spec_file.to_str().expect("utf8 path"),
            "TimerWheelMachine",
            "--json",
        ])
        .env("CINCH_MODEL_FAIL_ON_CAPPED", "1")
        .output()
        .expect("run cinch model inspect");
    let inspect_stdout = String::from_utf8_lossy(&inspect.stdout);
    let inspect_stderr = String::from_utf8_lossy(&inspect.stderr);
    assert!(
        inspect.status.success(),
        "cinch model inspect failed:\nstdout:\n{inspect_stdout}\nstderr:\n{inspect_stderr}"
    );
    let json: serde_json::Value = serde_json::from_str(&inspect_stdout)
        .unwrap_or_else(|e| panic!("invalid JSON from model inspect: {e}\n{inspect_stdout}"));
    let machine_obj = json
        .get("machine")
        .or_else(|| json.as_array().and_then(|a| a.first()))
        .unwrap_or(&json);
    assert_eq!(
        machine_obj.get("capped").and_then(|v| v.as_bool()),
        Some(false),
        "TimerWheelMachine must have capped: false; json:\n{inspect_stdout}"
    );
    let states = machine_obj
        .get("state_count")
        .and_then(|v| v.as_u64())
        .expect("state_count field in model inspect json");
    let edges = machine_obj
        .get("edge_count")
        .and_then(|v| v.as_u64())
        .expect("edge_count field in model inspect json");
    eprintln!(
        "M4 TimerWheelMachine verified: state_count={states}, edge_count={edges}, capped=false"
    );
    assert!(
        states > 0 && states < 65536,
        "unexpected state count {states}; json:\n{inspect_stdout}"
    );

    common::cleanup(&dir);
}

#[test]
fn engine_timer_property_differential_1000_traces() {
    let src = common::cinch_corpus::source("engine_timer", "engine_timer_property_differential_1000_traces");

    run_leak_checked("engine-timer-prop-1024", src, 0);
}

#[test]
fn engine_timer_cascades_coarse_clock_and_zero_alloc_hot_loop() {
    let src = common::cinch_corpus::source("engine_timer", "engine_timer_cascades_coarse_clock_and_zero_alloc_hot_loop");

    run_leak_checked("engine-timer-runtime-50k", src, 0);
}
