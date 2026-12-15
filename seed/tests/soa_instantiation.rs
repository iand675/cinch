//! Integration tests for Option 1 on-demand polymorphic instantiation from
//! `.cpk` `native_module` tables and byte-level SoA `Storable` / `PackedCol`
//! + `Represent` abstractions.
//!
//! Routed through `common::build_executable` so the exact same suite runs
//! against both the Rust seed and the Stage 3 self-hosted compiler via
//! `tooling/run-stage-targets.sh --compiler ... soa_instantiation`.

mod common;

use std::path::PathBuf;
use std::process::Command;

fn make_project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cinch-soa-inst-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp project dir");
    for (fname, content) in files {
        std::fs::write(dir.join(fname), content).expect("write source file");
    }
    dir
}

fn build_and_run_leak_checked(name: &str, files: &[(&str, &str)]) -> i32 {
    let dir = make_project(name, files);
    let exe = common::build_executable(&dir, "Main.cinch", "app")
        .unwrap_or_else(|e| panic!("{name}: build failed:\n{e}"));
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .unwrap_or_else(|e| panic!("{name}: run failed: {e}"));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("leaked=0") || !stderr.contains("leaked="),
        "{name}: expected zero leaks, got stderr:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    out.status.code().unwrap_or(-1)
}

#[test]
fn on_demand_polymorphic_instantiation_unrooted_types() {
    let src = common::cinch_corpus::source("soa_instantiation", "on_demand_polymorphic_instantiation_unrooted_types");
    let code = build_and_run_leak_checked("unrooted-poly", &[("Main.cinch", src)]);
    assert_eq!(code, 0, "on-demand polymorphic instantiation program must exit 0");
}

#[test]
fn soa_storable_packed_col_cow_roundtrip() {
    let src = common::cinch_corpus::source("soa_instantiation", "soa_storable_packed_col_cow_roundtrip");
    let code = build_and_run_leak_checked("storable-cow", &[("Main.cinch", src)]);
    assert_eq!(code, 0, "SoA Storable/PackedCol COW test must exit 0");
}
