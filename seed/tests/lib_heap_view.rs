//! Independent indexed heap traces, callback-visible bookkeeping and owned priority repairs.
mod common;

use cinch::driver::Mode;
use serde_json::Value;

fn heap_kind_id(kind: &str) -> u32 {
    match kind {
        "init" => 0,
        "push" => 1,
        "fix" => 2,
        "remove" => 3,
        "pop" => 4,
        "reverse" => 5,
        "invalid" => 6,
        other => panic!("unknown heap-view kind: {other}"),
    }
}

fn heap_step(value: &Value) -> String {
    let result = if value["result"].is_null() {
        "None".to_owned()
    } else {
        format!(
            "(Some (Item {} {}))",
            value["result"]["priority"], value["result"]["id"]
        )
    };
    let valid = if value["valid"].as_bool().unwrap() {
        "True"
    } else {
        "False"
    };
    format!(
        "Step {} {} {} {} {} {} {} {} {} {}",
        heap_kind_id(value["kind"].as_str().unwrap()),
        value["index"],
        value["priority"],
        value["id"],
        value["length"],
        value["storage"],
        value["positions"],
        value["trace"],
        result,
        valid
    )
}

/// Project one offline reference corpus without requiring the reference SDK during tests.
fn source(index: usize, mode: &str) -> String {
    let rows: Vec<Value> =
        serde_json::from_str(include_str!("fixtures/heap-view-vectors.json")).unwrap();
    let case = &rows[index];
    let initial_arr = case["initial"].as_array().unwrap();
    let mut packed_hex = String::with_capacity(initial_arr.len() * 8);
    for value in initial_arr {
        let p = value["priority"].as_u64().unwrap() as u16;
        let id = value["id"].as_u64().unwrap() as u16;
        for b in p.to_le_bytes().into_iter().chain(id.to_le_bytes()) {
            packed_hex.push_str(&format!("{b:02x}"));
        }
    }
    let initial = format!("(initial-items \"{packed_hex}\")");
    let action = match mode {
        "trace" => {
            let mut ops = String::from("Nil");
            for value in case["operations"].as_array().unwrap().iter().rev() {
                ops = format!("(Cons ({}) {ops})", heap_step(value));
            }
            format!("trace-case {initial} {} {ops}", case["slots"])
        }
        "owned" => format!(
            "owned-case {initial} {} {} {} {} {}",
            initial_arr.len() / 2,
            case["replace_hash"],
            case["fix_hash"],
            case["remove_hash"],
            case["reverse_hash"]
        ),
        _ => "control-case ()".to_owned(),
    };
    format!(
        "{}\n\
         \x20 -- | Return a failing status when any independently recorded observation differs.\n\
         \x20 main: [Mut r] Int\n\
         \x20 main = if {action} then 0 else 1\n\
         ",
        include_str!("fixtures/heap-view-consumer.cinch")
    )
}

/// Build the explicit frontend and separate ordinary reclamation from poisoned-free quarantine checks.
fn run(index: usize, mode: &str) {
    let directory = tempfile::tempdir().unwrap();
    for (name, contents) in [
        (
            "Data.Mutable.Heap",
            include_str!("../prelude/data/mutable/heap.cinch"),
        ),
        (
            "Data.Mutable.HeapView",
            include_str!("../prelude/data/mutable/heap-view.cinch"),
        ),
        (
            "Data.Mutable.Vec",
            include_str!("../prelude/data/mutable/vec.cinch"),
        ),
        (
            "Data.Mutable.Var",
            include_str!("../prelude/data/mutable/var.cinch"),
        ),
        (
            "Data.Bytes.Word",
            include_str!("../prelude/data/bytes/word.cinch"),
        ),
        ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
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
            "{mode}-{index} debug={debug}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stderr).contains("leaked=0"));
    }
}

/// Exact callback traces cover short and empty initial heaps and all indexed operations.
#[test]
fn heap_view_short_traces_preserve_every_callback_and_identity_position() {
    for index in 0..8 {
        run(index, "trace");
    }
}

/// Larger heaps retain independently specified storage order, repair paths and bookkeeping.
#[test]
fn heap_view_large_traces_match_independent_indexed_operations() {
    for index in 8..16 {
        run(index, "trace");
    }
}

/// Owned four-way storage supports checked removal, replacement and externally changed priorities.
#[test]
fn owned_heap_repairs_and_rebuilds_match_independently_sorted_values() {
    for index in 0..16 {
        run(index, "owned");
    }
}

/// Empty callbacks remain untouched, huge absent indices are safe, and aliases observe mutations.
#[test]
fn heap_empty_alias_and_unbounded_index_policies_are_explicit() {
    run(0, "control");
}
