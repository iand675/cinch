//! Integration tests for Wave 1 `Engine.Mem.Slab`, `Engine.Mem.Arena`, and
//! compile-time formal TLA+-style model M1 `SlabMachine` (`Engine.Mem.Slab.Spec`):
//!
//!   1. Stdlib package manifest registration (`seed/prelude/package.toml`).
//!   2. Exhaustive compile-time model check of `Engine.Mem.Slab.Spec` under
//!      `CINCH_MODEL_FAIL_ON_CAPPED=1` / `--model-fail-on-capped`, verifying
//!      `SlabMachine` & `AbstractSlabMap` pass with `capped: false`, `0 violations`,
//!      safety invariants (`slabInvariants`), deadlock freedom (`slabDeadlockFree`),
//!      weakly fair liveness (`slabReusable`), and checked stuttering refinement
//!      (`refines SlabMachine AbstractSlabMap`).
//!   3. Native `Effect.Test.Property.prop-check-machine-with` simulation (1,200
//!      trials x 30 steps) on the exact `SlabModelState` transition actions.
//!   4. Native leak-checked (`CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1`, `leaked=0`)
//!      execution of `RawSlab`, typed `Slab r a`, and `BumpArena` covering
//!      alloc/free/ABA rejection/double-free rejection/alignment/mark/rewind/reset,
//!      plus `engine-thread-alloc-count () == 0` and
//!      `engine-thread-atomic-rc-count () == 0` across 50,000 `RawSlab`
//!      alloc+free cycles and 50,000 `BumpArena` alloc+reset cycles.
//!
//! Routed through `common::project`, `common::drive_with_profile_opts`,
//! `common::build_executable`, and `common::run` so the exact same suite runs
//! against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use cinch::lsp::{parse_json, Json};
use std::process::Command;

const PRIM_ATOMIC: &str = include_str!("../prelude/prim/atomic.cinch");
const ENGINE_TYPES: &str = include_str!("../prelude/engine/types.cinch");
const MUT_ARRAY: &str = include_str!("../prelude/data/mutable/array.cinch");
const MUT_VAR: &str = include_str!("../prelude/data/mutable/var.cinch");
const DATA_FINITE: &str = include_str!("../prelude/data/finite.cinch");
const EFFECT_PROPERTY: &str = include_str!("../prelude/effect/test/property.cinch");
const ENGINE_MEM_SLAB: &str = include_str!("../prelude/engine/mem/slab.cinch");
const ENGINE_MEM_ARENA: &str = include_str!("../prelude/engine/mem/arena.cinch");
const ENGINE_MEM_SLAB_SPEC: &str = include_str!("../prelude/engine/mem/slab/spec.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn project_with_mem_slab(tag: &str, main_src: &str) -> std::path::PathBuf {
    common::project(
        tag,
        &[
            ("prim/atomic.cinch", PRIM_ATOMIC),
            ("engine/types.cinch", ENGINE_TYPES),
            ("data/mutable/array.cinch", MUT_ARRAY),
            ("data/mutable/var.cinch", MUT_VAR),
            ("engine/mem/slab.cinch", ENGINE_MEM_SLAB),
            ("engine/mem/arena.cinch", ENGINE_MEM_ARENA),
            ("engine/mem/slab/spec.cinch", ENGINE_MEM_SLAB_SPEC),
            ("Main.cinch", main_src),
        ],
    )
}

fn project_with_property_and_spec(tag: &str, main_src: &str) -> std::path::PathBuf {
    common::project(
        tag,
        &[
            ("data/finite.cinch", DATA_FINITE),
            ("effect/test/property.cinch", EFFECT_PROPERTY),
            ("engine/mem/slab/spec.cinch", ENGINE_MEM_SLAB_SPEC),
            ("Main.cinch", main_src),
        ],
    )
}

fn run_leak_checked(tag: &str, dir: &std::path::Path, expected: i32) {
    let exe = common::build_executable(dir, "Main.cinch", "engine-mem-slab-test")
        .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "64M")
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
}

#[test]
fn engine_mem_modules_registered_in_stdlib_package_manifest() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    for (name, path) in [
        ("Engine.Mem.Slab", "Engine/Mem/Slab.cinch"),
        ("Engine.Mem.Arena", "Engine/Mem/Arena.cinch"),
        ("Engine.Mem.Slab.Spec", "Engine/Mem/Slab/Spec.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/package.toml modules"));
        assert_eq!(entry.path, path);
    }
}

#[test]
fn slab_machine_m1_formal_model_verifies_uncapped_with_zero_violations() {
    let main_src = common::cinch_corpus::source("engine_mem_slab", "slab_machine_m1_formal_model_verifies_uncapped_with_zero_violations");

    let dir = common::project(
        "slab-machine-m1-check",
        &[
            ("engine/mem/slab/spec.cinch", ENGINE_MEM_SLAB_SPEC),
            ("Main.cinch", main_src),
        ],
    );

    // 1. Check via `common::drive_with_profile_opts` with `model_fail_on_capped = true`
    //    (routes through both Rust seed and Stage 3 when `CINCH_TEST_COMPILER` is set).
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
    .expect("M1 SlabMachine strict uncapped check via driver");

    let manifest = std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .expect("read build/Main.manifest.json");
    assert!(
        manifest.contains("\"contract\":\"slabInvariants\""),
        "expected slabInvariants in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("\"contract\":\"slabDeadlockFree\""),
        "expected slabDeadlockFree in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("\"contract\":\"slabReusable\""),
        "expected slabReusable in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("refines SlabMachine AbstractSlabMap"),
        "expected refinement row in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("0 violations"),
        "expected 0 violations in manifest:\n{manifest}"
    );
    assert!(
        !manifest.contains("CAPPED"),
        "M1 SlabMachine must not be capped:\n{manifest}"
    );

    // 2. Verify CLI `cinch check` with `CINCH_MODEL_FAIL_ON_CAPPED=1` and inspect
    //    JSON report from `cinch model inspect --json --model-fail-on-capped`
    //    to confirm `capped: false`, exact state count, and 0 violations.
    let bin = env!("CARGO_BIN_EXE_cinch");
    let spec_path = dir.join("engine/mem/slab/spec.cinch");
    let spec_str = spec_path.to_string_lossy().to_string();

    let check_out = Command::new(bin)
        .args(["check", "--model-fail-on-capped", &spec_str])
        .env("CINCH_MODEL_FAIL_ON_CAPPED", "1")
        .output()
        .expect("run cinch check --model-fail-on-capped on Spec");
    assert!(
        check_out.status.success(),
        "cinch check --model-fail-on-capped failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&check_out.stdout),
        String::from_utf8_lossy(&check_out.stderr)
    );

    let inspect_out = Command::new(bin)
        .args([
            "model",
            "inspect",
            &spec_str,
            "SlabMachine",
            "--json",
            "--model-fail-on-capped",
        ])
        .env("CINCH_MODEL_FAIL_ON_CAPPED", "1")
        .output()
        .expect("run cinch model inspect SlabMachine --json");
    assert!(
        inspect_out.status.success(),
        "cinch model inspect SlabMachine failed:\nstderr:\n{}",
        String::from_utf8_lossy(&inspect_out.stderr)
    );
    let json_text = String::from_utf8(inspect_out.stdout).expect("UTF-8 inspect JSON");
    let parsed = parse_json(&json_text).expect("parse SlabMachine inspect JSON");
    let report = match parsed.as_arr() {
        Some(arr) => arr
            .iter()
            .find(|m| m.get("name").and_then(Json::as_str) == Some("SlabMachine"))
            .unwrap_or_else(|| panic!("SlabMachine missing from inspect JSON: {json_text}")),
        None => &parsed,
    };
    assert_eq!(
        report.get("capped"),
        Some(&Json::Bool(false)),
        "SlabMachine must be uncapped: {json_text}"
    );
    let state_count = report
        .get("state_count")
        .and_then(Json::as_num)
        .expect("state_count number") as usize;
    let edge_count = report
        .get("edge_count")
        .and_then(Json::as_num)
        .expect("edge_count number") as usize;
    let diameter = report
        .get("diameter")
        .and_then(Json::as_num)
        .expect("diameter number") as usize;
    eprintln!(
        "M1 SlabMachine verified: state_count={state_count}, edge_count={edge_count}, diameter={diameter}, capped=false"
    );
    assert!(
        state_count > 100 && state_count < 65536,
        "unexpected SlabMachine state_count={state_count}: {json_text}"
    );
    assert_eq!(
        report
            .get("deadlocks")
            .and_then(Json::as_arr)
            .map(|a| a.len()),
        Some(0),
        "SlabMachine must have 0 deadlocks: {json_text}"
    );
    let contracts = report
        .get("contracts")
        .and_then(Json::as_arr)
        .expect("contracts array");
    assert!(contracts.len() >= 3, "expected >= 3 contracts: {json_text}");
    for c in contracts {
        assert_eq!(
            c.get("passed"),
            Some(&Json::Bool(true)),
            "contract failed: {c:?}"
        );
    }
    let refinements = report
        .get("refinements")
        .and_then(Json::as_arr)
        .expect("refinements array");
    assert_eq!(refinements.len(), 1, "expected 1 refinement: {json_text}");
    assert_eq!(
        refinements[0].get("passed"),
        Some(&Json::Bool(true)),
        "refinement failed: {json_text}"
    );

    common::cleanup(&dir);
}

#[test]
fn property_native_machine_simulation_over_slab_model_transitions() {
    let main_src = common::cinch_corpus::source("engine_mem_slab", "property_native_machine_simulation_over_slab_model_transitions");

    let dir = project_with_property_and_spec("slab-property-sim", main_src);
    run_leak_checked("slab-property-sim", &dir, 0);
    common::cleanup(&dir);
}

#[test]
fn raw_slab_typed_slab_bump_arena_functional_and_zero_alloc_hot_loops() {
    let main_src = common::cinch_corpus::source("engine_mem_slab", "raw_slab_typed_slab_bump_arena_functional_and_zero_alloc_hot_loops");

    let dir = project_with_mem_slab("engine-mem-slab-runtime", main_src);
    common::check(&dir, "Main.cinch").expect("Engine.Mem.Slab + Engine.Mem.Arena check");
    run_leak_checked("engine-mem-slab-runtime", &dir, 0);
    common::cleanup(&dir);
}
