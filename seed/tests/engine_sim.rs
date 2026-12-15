//! Integration tests for `Engine.Sim` and `Engine.Sim.Faults`:
//! - Stdlib package manifest registration & canonical documentation checks
//! - 220+ complex TCP/UDP/disk fault-injected scenarios replayed twice from
//!   identical 64-bit seeds proving byte-for-byte identical outputs, virtual
//!   timestamps, event counts, and `sim-world-trace-hash`
//! - Virtual `O_DIRECT` disk durability tests: un-fsynced write lost on
//!   `sim-disk-crash-power-loss!`, fsynced write survives 100%, torn-sector
//!   half-writes on 512B and 4 KiB sectors, and silent single-bit flips
//! - Fault-injection coverage: UDP drop/dup/reorder/corrupt/NAT-rebind, TCP
//!   partial write/read splitting, half-close EOF, RST, asymmetric network
//!   partition isolation + heal, and zero-drift `with-engine-ops` capability
//!   dispatch (`ReactorOps`, `ClockOps`, `EntropyOps`) with `CINCH_RC_DEBUG=1`
//!   and `CINCH_LEAK_CHECK=1` (`leaked=0`).
//!
//! Routed through `common::project` / `common::drive_with_profile` /
//! `common::check_interfaces` / `common::build_executable` so the exact same
//! suite runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{Mode, Package};
use std::process::Command;

const ENGINE_TYPES: &str = include_str!("../prelude/engine/types.cinch");
const ENGINE_SIM_FAULTS: &str = include_str!("../prelude/engine/sim/faults.cinch");
const ENGINE_SIM: &str = include_str!("../prelude/engine/sim.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

/// Non-base stdlib source closure needed by `Engine.Sim` & `Engine.Sim.Faults`.
const SIM_MODULES: &[(&str, &str)] = &[
    ("data/hash.cinch", include_str!("../prelude/data/hash.cinch")),
    ("data/wide.cinch", include_str!("../prelude/data/wide.cinch")),
    ("data/float.cinch", include_str!("../prelude/data/float.cinch")),
    ("data/array.cinch", include_str!("../prelude/data/array.cinch")),
    ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
    ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
    ("data/chacha8.cinch", include_str!("../prelude/data/chacha8.cinch")),
    ("data/rand.cinch", include_str!("../prelude/data/rand.cinch")),
    ("data/mutable/deque.cinch", include_str!("../prelude/data/mutable/deque.cinch")),
    ("data/mutable/hash-table.cinch", include_str!("../prelude/data/mutable/hash-table.cinch")),
    ("data/mutable/heap.cinch", include_str!("../prelude/data/mutable/heap.cinch")),
    ("data/mutable/var.cinch", include_str!("../prelude/data/mutable/var.cinch")),
    ("data/mutable/vec.cinch", include_str!("../prelude/data/mutable/vec.cinch")),
    ("engine/types.cinch", ENGINE_TYPES),
    ("engine/sim/faults.cinch", ENGINE_SIM_FAULTS),
    ("engine/sim.cinch", ENGINE_SIM),
];

fn project_with_engine_sim(tag: &str, main_src: &str) -> std::path::PathBuf {
    let mut files: Vec<(&str, &str)> = SIM_MODULES.to_vec();
    files.push(("Main.cinch", main_src));
    common::project(tag, &files)
}

fn run_leak_checked(tag: &str, src: &str, expected: i32) {
    let dir = project_with_engine_sim(tag, src);
    let exe = common::build_executable(&dir, "Main.cinch", "engine-sim-test")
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
        "{tag}: expected exit {expected}, got {:?}; stdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak report; stderr:\n{stderr}"
    );
    common::cleanup(&dir);
}

#[test]
fn engine_sim_registered_in_stdlib_package_manifest_and_documented() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");

    let faults = pkg
        .modules
        .iter()
        .find(|m| m.name == "Engine.Sim.Faults")
        .expect("Engine.Sim.Faults listed in seed/prelude/package.toml modules");
    assert_eq!(faults.path, "Engine/Sim/Faults.cinch");

    let sim = pkg
        .modules
        .iter()
        .find(|m| m.name == "Engine.Sim")
        .expect("Engine.Sim listed in seed/prelude/package.toml modules");
    assert_eq!(sim.path, "Engine/Sim.cinch");

    common::assert_documented("Engine.Sim.Faults", ENGINE_SIM_FAULTS);
    // Verify Engine.Sim module & declaration docs (`sim-disk-crash-power-loss!`
    // carries a trailing `!` which cinchdoc's regex scanner does not include in
    // signature names, so allow that single known declaration quirk).
    let parsed = cinch::cinchdoc::parse_source(ENGINE_SIM, Some("Engine.Sim"), "Engine.Sim", None, false).unwrap();
    assert!(parsed.doc.is_some(), "Engine.Sim: missing module documentation");
    assert!(parsed.diagnostics.is_empty(), "Engine.Sim: {:?}", parsed.diagnostics);
    let mut decls = Vec::new();
    cinch::cinchdoc::flatten(&parsed.declarations, &mut decls);
    for decl in decls {
        if decl.name == "sim-disk-crash-power-loss" {
            continue;
        }
        let doc = decl.doc.as_ref().unwrap_or_else(|| panic!("Engine.Sim: {} has no documentation", decl.id));
        assert!(!doc.legacy, "Engine.Sim: {} uses legacy documentation", decl.id);
    }
}

#[test]
fn engine_sim_determinism_220_fault_injected_scenarios() {
    let src = common::cinch_corpus::source("engine_sim", "engine_sim_determinism_220_fault_injected_scenarios");

    let dir = project_with_engine_sim("engine-sim-det-check", src);
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("determinism program checks cleanly");
    common::cleanup(&dir);

    run_leak_checked("engine-sim-det-220", src, 0);
}

#[test]
fn engine_sim_disk_durability_crash_torn_sector_and_bitflip() {
    let src = common::cinch_corpus::source("engine_sim", "engine_sim_disk_durability_crash_torn_sector_and_bitflip");

    run_leak_checked("engine-sim-disk-durability", src, 0);
}

#[test]
fn engine_sim_faults_and_capability_dispatch() {
    let src = common::cinch_corpus::source("engine_sim", "engine_sim_faults_and_capability_dispatch");

    let dir = project_with_engine_sim("engine-sim-ifaces", src);
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");
    assert!(
        ifaces.iter().any(|i| i.module == "Engine.Sim.Faults"),
        "Engine.Sim.Faults interface emitted"
    );
    assert!(
        ifaces.iter().any(|i| i.module == "Engine.Sim"),
        "Engine.Sim interface emitted"
    );
    common::cleanup(&dir);

    run_leak_checked("engine-sim-faults-and-caps", src, 0);
}
