//! Stable mutable list handles preserve exact sequence, identity, membership and detached-value behavior.
mod common;

use cinch::driver::Mode;
use serde_json::Value;

fn growth_checks(bits: u32, suffix: &str) -> String {
    let maximum: u128 = ((1u128 << (bits - 1)) - 1 - 32) / 8;
    let half = maximum / 2;
    let rows = [
        (0, 1, 4),
        (1, 2, 4),
        (3, 4, 4),
        (4, 5, 8),
        (5, 6, 10),
        (half, half + 1, half * 2),
        (half, maximum, maximum),
        (half + 1, half + 2, maximum),
        (maximum - 1, maximum, maximum),
        (maximum, maximum, maximum),
    ];
    let mut parts = vec![format!("eq-u64 maximum-slots{suffix} {maximum}")];
    for (capacity, needed, expected) in rows {
        parts.push(format!(
            "eq-u64 (grown-capacity{suffix} {capacity} {needed}) {expected}"
        ));
    }
    parts.join(" && ")
}

fn growth_source() -> String {
    let module = include_str!("../prelude/data/mutable/linked-list.cinch");
    let max_sig = module
        .find("  maximum-slots: U64")
        .expect("maximum-slots signature");
    let maximum_start = module[..max_sig].rfind("  -- |").expect("maximum-slots doc");
    let maximum_end = maximum_start
        + module[maximum_start..]
            .find("  -- | Advance an already bounded slot")
            .expect("maximum-slots end");
    let growth_start = module
        .find("  -- | Grow geometrically without overflowing")
        .expect("grown-capacity doc");
    let growth_end = growth_start
        + module[growth_start..]
            .find("  -- | Install enough arena space")
            .expect("grown-capacity end");
    let actual = format!(
        "{}{}",
        &module[maximum_start..maximum_end],
        &module[growth_start..growth_end]
    );
    let primitive = "(wrapping-usize-to-u64 max-bound-usize)";
    let mut modeled = String::new();
    for bits in [32u32, 64u32] {
        let suffix = format!("-model{bits}");
        let copy = actual
            .replace("maximum-slots", &format!("maximum-slots{suffix}"))
            .replace("grown-capacity", &format!("grown-capacity{suffix}"));
        assert_eq!(
            copy.matches(primitive).count(),
            1,
            "capacity model requires one exact target primitive input"
        );
        let max_val: u128 = (1u128 << bits) - 1;
        modeled.push_str(&copy.replace(primitive, &format!("(model-input {max_val})")));
    }
    let opaque = "  -- | Supply the target primitive value opaquely to source folding while retaining ordinary LLVM optimization.\n\
                  \x20 prim model-input :: U64 -> U64 where\n\
                  \x20   llvm {\n      ret i64 %0\n    }\n\n";
    format!(
        "-- | Check actual private capacity arithmetic without allocating its synthetic boundary sizes.\n\
         \x20 import data/machine\n\
         \n\
         {opaque}{actual}{modeled}  -- | Check both modeled target inputs and the actual native target against independent constants.\n\
         \x20 main: Int\n\
         \x20 main = if {} then (if {} then (if eq-u64 (wrapping-usize-to-u64 max-bound-usize) 4294967295 then (if {} then 0 else 3) else (if {} then 0 else 4)) else 2) else 1\n\
         ",
        growth_checks(32, "-model32"),
        growth_checks(64, "-model64"),
        growth_checks(32, ""),
        growth_checks(64, ""),
    )
}

/// Project an independently generated trace without requiring its reference SDK at test time.
fn source(index: usize, mode: &str) -> String {
    if mode == "capacity" {
        return include_str!("fixtures/linked-list-capacity-control.cinch").to_owned();
    }
    if mode == "growth" {
        return growth_source();
    }
    if mode == "control" {
        return include_str!("fixtures/linked-list-control.cinch").to_owned();
    }
    let rows: Vec<Value> =
        serde_json::from_str(include_str!("fixtures/linked-list-vectors.json")).unwrap();
    let row = &rows[index];
    let fields = [
        "kind", "list", "handle", "marker", "value", "code", "identity", "returned", "state",
    ];
    let mut steps = String::from("Nil");
    for op in row["operations"].as_array().unwrap().iter().rev() {
        let values: Vec<String> = fields.iter().map(|f| op[*f].to_string()).collect();
        steps = format!("(Cons (Step {}) {steps})", values.join(" "));
    }
    format!(
        "{}\n\
         \x20 -- | Verify one complete independently recorded mutation trace.\n\
         \x20 main: [Mut r] Int\n\
         \x20 main = if trace-case {} {steps} then 0 else 1\n\
         ",
        include_str!("fixtures/linked-list-consumer.cinch"),
        row["initial"]
    )
}

/// Compile the actual module, separating ordinary reclamation from poisoned-free quarantine validation.
fn run(index: usize, mode: &str) {
    let directory = tempfile::tempdir().unwrap();
    for (name, contents) in [
        (
            "Data.Mutable.LinkedList",
            include_str!("../prelude/data/mutable/linked-list.cinch"),
        ),
        (
            "Data.Mutable.Vec",
            include_str!("../prelude/data/mutable/vec.cinch"),
        ),
    ] {
        std::fs::write(directory.path().join(format!("{name}.cinch")), contents).unwrap();
    }
    std::fs::write(directory.path().join("Main.cinch"), source(index, mode)).unwrap();
    let executable = directory.path().join("consumer");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    common::drive_with_profile(
        Mode::Build,
        cinch::check::StageMode::Refresh,
        directory.path(),
        "Main.cinch",
        Some(executable.clone()),
        &profile,
    )
    .unwrap();
    for debug in [false, true] {
        let output = std::process::Command::new(&executable)
            .env("CINCH_HEAP_LIMIT", if debug { "256M" } else { "32M" })
            .env("CINCH_STACK_SIZE", "8M")
            .env("CINCH_LEAK_CHECK", "1")
            .env("CINCH_RC_DEBUG", if debug { "1" } else { "0" })
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "case {index}, {mode}, poisoned={debug}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(
            errors.contains("cinch-leak: live=0") && errors.contains("leaked=0"),
            "{errors}"
        );
    }
}

/// Check empty and short sequences with all independently recorded structural actions.
#[test]
fn small_lists_preserve_complete_reference_traces() {
    for index in 0..4 {
        run(index, "trace");
    }
}

/// Check geometric growth, clear generations, slot reuse and retained removed handles.
#[test]
fn grown_lists_preserve_complete_reference_traces() {
    for index in 4..6 {
        run(index, "trace");
    }
}

/// Check long traversals and bounded self-copy while retaining every detached node.
#[test]
fn large_lists_preserve_complete_reference_traces() {
    for index in 6..8 {
        run(index, "trace");
    }
}

/// Check named stale/foreign refusals and owned byte values after the root is destroyed.
#[test]
fn checked_handles_preserve_detached_value_ownership() {
    run(0, "control");
}

/// Reject the first physically unrepresentable constructor and reserve sizes without changing live handles.
#[test]
fn physical_capacity_refusals_preserve_existing_list_state() {
    run(0, "capacity");
}

/// Exercise actual private geometric growth near both target limits without allocating those capacities.
#[test]
fn geometric_capacity_growth_clamps_to_target_layout_limits() {
    run(0, "growth");
}
