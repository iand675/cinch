//! Stable map entries preserve complete reference traces, live mutation and IEEE key policies.
mod common;

use cinch::driver::Mode;
use serde_json::Value;

const MAP_OPERATIONS: &[&str] = &[
    "Collect",
    "Insert",
    "Copy",
    "DeleteFunc",
    "Clone",
    "Equal",
    "EqualFunc",
    "All",
    "Keys",
    "Values",
];

fn render_pairs(rows: &Value, boolean: bool) -> String {
    let Some(arr) = rows.as_array() else {
        return "[]".to_owned();
    };
    let items: Vec<String> = arr
        .iter()
        .map(|row| {
            let val = if boolean {
                if row["value"].as_bool().unwrap_or(false) {
                    "True".to_owned()
                } else {
                    "False".to_owned()
                }
            } else {
                row["value"].to_string()
            };
            format!("({},{val})", row["key"])
        })
        .collect();
    format!("[{}]", items.join(","))
}

fn map_trace_source(index: usize) -> String {
    let recorded: Value = serde_json::from_str(include_str!("fixtures/maps-vectors.json")).unwrap();
    let trace = &recorded["traces"][index];
    let steps_arr = trace["steps"].as_array().unwrap();
    assert_eq!(recorded["format"].as_u64(), Some(1));
    assert_eq!(steps_arr.len(), 100);
    let mut steps = Vec::with_capacity(steps_arr.len());
    for row in steps_arr {
        let op_name = row["operation"].as_str().unwrap();
        let op_idx = MAP_OPERATIONS
            .iter()
            .position(|&name| name == op_name)
            .unwrap_or_else(|| panic!("unknown map operation {op_name}"));
        steps.push(format!(
            "TraceStep {} {} {} {} {} {} {} {}",
            op_idx,
            row["key"],
            row["value"],
            render_pairs(&row["pairs"], false),
            render_pairs(&row["expected"], false),
            render_pairs(&row["auxiliary"], false),
            render_pairs(&row["other"], true),
            row["observed"],
        ));
    }
    let template = include_str!("fixtures/mutable-map-trace.cinch.in");
    assert_eq!(template.matches("@STEPS@").count(), 1);
    template.replace("@STEPS@", &format!("[{}]", steps.join(",\n    ")))
}

fn map_float_source(width: u32) -> String {
    let recorded: Value = serde_json::from_str(include_str!("fixtures/maps-vectors.json")).unwrap();
    let rows: Vec<&Value> = recorded["floats"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["width"].as_u64() == Some(u64::from(width)))
        .collect();
    assert_eq!(rows.len(), 7);
    let names = [
        "repeat-nan",
        "distinct-nans",
        "replace-signed-zero",
        "equal-self",
        "clone",
        "copy-fresh",
        "delete-all-by-key",
    ];
    let actual_names: Vec<&str> = rows
        .iter()
        .map(|row| row["operation"].as_str().unwrap())
        .collect();
    assert_eq!(actual_names.as_slice(), &names);
    let patterns: [u64; 4] = if width == 64 {
        [
            0x7FF8_0000_0000_0001,
            0x7FF0_0000_0000_0001,
            0xFFF8_0000_0000_0017,
            0x8000_0000_0000_0000,
        ]
    } else {
        [0x7FC0_0001, 0x7F80_0001, 0xFFC0_0017, 0x8000_0000]
    };
    let steps: Vec<String> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            format!(
                "FloatStep {index} {} {}",
                render_pairs(&row["expected"], false),
                row["observed"]
            )
        })
        .collect();
    let from_bits = if width == 64 {
        "      %value = bitcast i64 %0 to double\n      ret double %value"
    } else {
        "      %bits = trunc i64 %0 to i32\n      %value = bitcast i32 %bits to float\n      ret float %value"
    };
    let to_bits = if width == 64 {
        "      %bits = bitcast double %0 to i64\n      ret i64 %bits"
    } else {
        "      %bits = bitcast float %0 to i32\n      %wide = zext i32 %bits to i64\n      ret i64 %wide"
    };
    let mut template = include_str!("fixtures/mutable-map-float.cinch.in").to_owned();
    for (token, value) in [
        ("@FLOAT@", format!("F{width}")),
        ("@POLICY@", format!("map-f{width}-ieee-policy")),
        ("@NAN@", patterns[0].to_string()),
        ("@OTHER_NAN@", patterns[1].to_string()),
        ("@NEGATIVE_NAN@", patterns[2].to_string()),
        ("@NEGATIVE_ZERO@", patterns[3].to_string()),
        ("@STEPS@", format!("[{}]", steps.join(",\n    "))),
        ("@FROM_BITS@", from_bits.to_owned()),
        ("@TO_BITS@", to_bits.to_owned()),
    ] {
        template = template.replace(token, &value);
    }
    assert!(!template.contains('@'));
    template
}

fn map_edge_value(v: &Value) -> String {
    match v {
        Value::Bool(b) => if *b { "True" } else { "False" }.to_owned(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn map_edge_source() -> String {
    let recorded: Value =
        serde_json::from_str(include_str!("fixtures/maps-edge-vectors.json")).unwrap();
    assert_eq!(recorded["format"].as_u64(), Some(1));
    assert_eq!(recorded["sdk"].as_str(), Some("go1.27.4"));
    let nan = &recorded["value_nan"];
    let deletion = &recorded["delete_current_replacement"];
    let equality = &recorded["equality_current_lookup"];
    let mut template = include_str!("fixtures/mutable-map-edge-control.cinch.in").to_owned();
    for (token, value) in [
        ("@ORIGINAL_BITS@", &nan["original_bits"]),
        ("@REPLACEMENT_BITS@", &nan["replacement_bits"]),
        ("@SELF_EQUAL@", &nan["self_equal"]),
        ("@CLONE_EQUAL@", &nan["clone_equal"]),
        ("@CLONE_BIT_EQUAL@", &nan["clone_bit_equal"]),
        ("@REPLACEMENT_BIT_SAME@", &nan["replacement_bit_same"]),
        ("@ORIGINAL_SIZE@", &nan["original_size"]),
        ("@CLONE_SIZE@", &nan["clone_size"]),
        ("@ORIGINAL_VALUES_MATCH@", &deletion["original_values_match"]),
        ("@DELETE_CALLBACKS@", &deletion["callbacks"]),
        ("@DELETE_FINAL_SIZE@", &deletion["final_size"]),
        ("@EQUALITY_RESULT@", &equality["equal"]),
        ("@EQUALITY_CALLBACKS@", &equality["callbacks"]),
        ("@LEFT_SIZE@", &equality["left_size"]),
        ("@RIGHT_SIZE@", &equality["right_size"]),
    ] {
        assert_eq!(template.matches(token).count(), 1, "{token}");
        template = template.replace(token, &map_edge_value(value));
    }
    assert!(!template.contains('@'));
    template
}

/// Render independent recorded observations without requiring the reference SDK in this gate.
fn rendered(arguments: &[&str]) -> String {
    match arguments {
        ["--case", index] => map_trace_source(index.parse().unwrap()),
        ["--float-width", width] => map_float_source(width.parse().unwrap()),
        ["--edge-control"] => map_edge_source(),
        other => panic!("unexpected map case arguments: {other:?}"),
    }
}

/// Select the actual library sources rather than accepting a stale embedded implementation.
fn project(consumer: &str) -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    for (name, contents) in [
        (
            "Data.Mutable.Map",
            include_str!("../prelude/data/mutable/map.cinch"),
        ),
        (
            "Data.Mutable.Map.Optional",
            include_str!("../prelude/data/mutable/map/optional.cinch"),
        ),
        (
            "Data.Mutable.Map.Float",
            include_str!("../prelude/data/mutable/map/float.cinch"),
        ),
        (
            "Data.Mutable.HashTable",
            include_str!("../prelude/data/mutable/hash-table.cinch"),
        ),
        (
            "Data.Mutable.LinkedList",
            include_str!("../prelude/data/mutable/linked-list.cinch"),
        ),
        (
            "Data.Mutable.Var",
            include_str!("../prelude/data/mutable/var.cinch"),
        ),
    ] {
        std::fs::write(directory.path().join(format!("{name}.cinch")), contents).unwrap();
    }
    std::fs::write(directory.path().join("Main.cinch"), consumer).unwrap();
    directory
}

/// Build the selected source and check bounded reclamation separately from poisoned quarantine.
fn run(consumer: &str) {
    let directory = project(consumer);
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
    for poisoned in [false, true] {
        let output = std::process::Command::new(&executable)
            .env("CINCH_HEAP_LIMIT", if poisoned { "256M" } else { "32M" })
            .env("CINCH_STACK_SIZE", "8M")
            .env("CINCH_LEAK_CHECK", "1")
            .env("CINCH_RC_DEBUG", if poisoned { "1" } else { "0" })
            .output()
            .unwrap();
        let diagnostics = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            output.status.code(),
            Some(0),
            "poisoned={poisoned}: {diagnostics}"
        );
        assert!(
            diagnostics.contains("cinch-leak: live=0 immortal=0 leaked=0"),
            "{diagnostics}"
        );
    }
}

/// Cover collection, overwrite, clone, copy, traversal, deletion and heterogeneous equality.
#[test]
fn complete_independent_map_traces_preserve_every_state() {
    for index in 0..8 {
        run(&rendered(&["--case", &index.to_string()]));
    }
}

/// Preserve signaling/quiet NaN payload multiplicities and signed-zero replacement semantics.
#[test]
fn explicit_ieee_key_policies_preserve_all_recorded_bits() {
    for width in [32, 64] {
        run(&rendered(&["--float-width", &width.to_string()]));
    }
}

/// Pin live identities across callback growth, reuse, clear, nested traversal and retained owners.
#[test]
fn live_mutation_owners_and_late_producer_callbacks_are_safe() {
    run(include_str!("fixtures/mutable-map-control.cinch"));
}

/// Preserve non-reflexive values, predicate replacements and current right-side equality lookups.
#[test]
fn value_nan_and_predicate_mutation_contracts_remain_explicit() {
    run(&rendered(&["--edge-control"]));
}

/// Require actual IO-capable sources and callbacks without reducing the API's effect row.
#[test]
fn map_sources_and_callbacks_compose_with_io_effects() {
    run(include_str!("fixtures/mutable-map-effect-control.cinch"));
}

/// Distinct source and destination regions must remain usable in higher-order composition.
#[test]
fn independent_regions_compose_without_implicit_identity_unification() {
    for consumer in [
        include_str!("fixtures/maps-region-pair.cinch"),
        include_str!("fixtures/maps-region-source.cinch"),
    ] {
        let directory = project(consumer);
        common::drive(Mode::Check, directory.path(), "Main.cinch", None).unwrap();
    }
}

/// Keep mutable observations behind their declared region capability even from a pure caller.
#[test]
fn a_pure_function_cannot_observe_mutable_map_state() {
    let directory = project(include_str!(
        "fixtures/mutable-map-negative-pure-read.cinch"
    ));
    let error = common::drive(Mode::Check, directory.path(), "Main.cinch", None).unwrap_err();
    assert!(error.to_lowercase().contains("effect"), "{error}");
}
