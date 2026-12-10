//! Stable circular cursors preserve independent join/split traces and managed owners.
mod common;

use cinch::driver::{DriverOptions, Mode};
use serde_json::Value;

fn format_ring_num(v: &Value) -> String {
    if let Some(i) = v.as_i64() {
        if i < 0 {
            format!("({i})")
        } else {
            i.to_string()
        }
    } else if let Some(u) = v.as_u64() {
        u.to_string()
    } else {
        panic!("expected integer in ring fixture, got {v}");
    }
}

fn kernel_source() -> String {
    let ring = include_str!("../prelude/data/mutable/ring.cinch");
    let start = ring
        .find("  -- | Offset independent previous/next links")
        .expect("offset-pair doc");
    let end = start
        + ring[start..]
            .find("  -- | Adjust both links")
            .expect("offset-pair end");
    let values: [u64; 7] = [
        0,
        1,
        (1u64 << 32) - 1,
        1u64 << 32,
        (1u64 << 63) - 1,
        1u64 << 63,
        u64::MAX,
    ];
    let mut checks = Vec::new();
    for (left_index, &left) in values.iter().enumerate() {
        for (right_index, &right) in values.iter().enumerate() {
            let offset = values[(left_index + 2 * right_index) % values.len()];
            let low = u128::from(left.wrapping_add(offset));
            let high = u128::from(right.wrapping_add(offset));
            let expected = low + (high << 64);
            checks.push(format!("(eq-u128 (offset-pair {left} {right} {offset}) {expected})"));
        }
    }
    format!(
        "-- | Verify independent packed lane offsets at every scalar boundary.\n\
         \x20 import data/wide\n\
         {}\n\
         \x20 -- | Require every independently computed full-width lane result.\n\
         \x20 main: Int\n\
         \x20 main = if {} then 0 else 1\n\
         ",
        &ring[start..end],
        checks.join(" && ")
    )
}

fn window_consumer(mut consumer: String) -> String {
    let replacements = [
        (
            "  import Data.Result\n",
            "  import Data.Result\n  import Data.String (unpack)\n  import Effect.Process (process-args)\n",
        ),
        (
            "  -- | Require every exact result, callback observation and post-action state in the original sequence.",
            "  -- | Check every replayed result and callback, and complete post-states only in the selected observation window.",
        ),
        (
            "steps-match: forall r. World r -> List Step -> [Mut r] Bool",
            "steps-match: forall r. World r -> Nat -> Nat -> List Step -> [Mut r] Bool",
        ),
        (
            "steps-match world steps = case steps of\n    Nil -> True",
            "steps-match world exempt remaining steps = if remaining == 0 then True else case steps of\n    Nil -> False",
        ),
        (
            "eq-u64 (state-hash world) expected-state && steps-match world rest",
            "(if exempt == 0 then eq-u64 (state-hash world) expected-state else True) && steps-match world (if exempt == 0 then 0 else exempt - 1) (remaining - 1) rest",
        ),
        (
            "trace-case: forall r. Nat -> List Step -> [Mut r] Bool",
            "trace-case: forall r. Nat -> List Step -> Nat -> Nat -> [Mut r] Bool",
        ),
        (
            "trace-case count steps =",
            "trace-case count steps exempt remaining =",
        ),
        (
            "&& steps-match world steps",
            "&& steps-match world exempt remaining steps",
        ),
    ];
    for (before, after) in replacements {
        assert_eq!(
            consumer.matches(before).count(),
            1,
            "window projection requires one exact fixture fragment: {before:?}"
        );
        consumer = consumer.replace(before, after);
    }
    consumer
}

fn window_main(initial: &Value, count: usize, steps: &str) -> String {
    format!(
        "\n\
         \x20 -- | Decode bounded decimal fixture arguments before replaying the independent trace.\n\
         \x20 window-number: List Char -> Nat -> Nat\n\
         \x20 window-number chars value = case chars of Nil -> value; Cons first rest -> case digit-value first of None -> 0; Some digit -> window-number rest (value * 10 + digit)\n\
         \n\
         \x20 -- | Replay the complete prefix and observe only the requested half-open action window.\n\
         \x20 main: [IO r, Mut r] Int\n\
         \x20 main = case process-args () of\n\
         \x20   Ok (Cons first (Cons last Nil)) ->\n\
         \x20     let start = window-number (unpack first) 0 in\n\
         \x20     let end = window-number (unpack last) 0 in\n\
         \x20     if start < end && end <= {count} then (if trace-case {initial} {steps} start end then 0 else 1) else 2\n\
         \x20   other -> 2\n\
         "
    )
}

/// Render independent offline observations without requiring the reference SDK during tests.
fn source(index: usize, mode: &str) -> String {
    if mode == "kernel" {
        return kernel_source();
    }
    if mode == "control" {
        return include_str!("fixtures/ring-control.cinch").to_owned();
    }
    let rows: Vec<Value> = serde_json::from_str(include_str!("fixtures/ring-vectors.json")).unwrap();
    let row = &rows[index];
    let mut consumer = include_str!("fixtures/ring-consumer.cinch").to_owned();
    if mode == "window" {
        consumer = window_consumer(consumer);
    }
    let ops = row["operations"].as_array().unwrap();
    let fields = [
        "kind", "source", "other", "result", "distance", "count", "value", "returned", "visit",
        "state",
    ];
    let mut steps = String::from("Nil");
    for op in ops.iter().rev() {
        let values: Vec<String> = fields.iter().map(|f| format_ring_num(&op[*f])).collect();
        steps = format!("(Cons (Step {}) {steps})", values.join(" "));
    }
    if mode == "window" {
        consumer.push_str(&window_main(&row["initial"], ops.len(), &steps));
        return consumer;
    }
    consumer.push_str(&format!(
        "\n\
         \x20 -- | Verify one complete independently recorded mutation trace.\n\
         \x20 main: [Mut r] Int\n\
         \x20 main = if trace-case {} {steps} then 0 else 1\n\
         ",
        row["initial"]
    ));
    consumer
}

/// Build actual source with generated count checks, then separate reclamation from poisoned quarantine.
fn run(index: usize, mode: &str) {
    let directory = tempfile::tempdir().unwrap();
    for (name, contents) in [
        (
            "Data.Mutable.Ring",
            include_str!("../prelude/data/mutable/ring.cinch"),
        ),
        (
            "Data.Mutable.Vec",
            include_str!("../prelude/data/mutable/vec.cinch"),
        ),
        (
            "Data.Mutable.Var",
            include_str!("../prelude/data/mutable/var.cinch"),
        ),
        ("Data.Array", include_str!("../prelude/data/array.cinch")),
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
    let profiles: Vec<(bool, Vec<String>)> = if mode == "window" {
        (0..96)
            .step_by(4)
            .map(|start| (true, vec![start.to_string(), (start + 4).to_string()]))
            .collect()
    } else if index == 7 && mode == "trace" {
        vec![(false, vec![])]
    } else {
        vec![(false, vec![]), (true, vec![])]
    };
    for (poisoned, arguments) in profiles {
        let output = std::process::Command::new(&executable)
            .args(&arguments)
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
            "case {index}, {mode}, poisoned={poisoned}, arguments={arguments:?}: {diagnostics}"
        );
        assert!(
            diagnostics.contains("cinch-leak: live=0") && diagnostics.contains("leaked=0"),
            "{diagnostics}"
        );
    }
    if index == 7 && mode == "trace" {
        // Quarantine retains freed test observations. Replaying each prefix
        // with a bounded observation window covers every oracle state without
        // increasing the poisoned heap budget or changing normal coverage.
        run(index, "window");
    }
}

/// Check empty and short sequences against every complete recorded action and alias observation.
#[test]
fn small_rings_preserve_complete_independent_traces() {
    for index in 0..4 {
        run(index, "trace");
    }
}

/// Check geometric growth and relocation while retaining every original cursor.
#[test]
fn grown_rings_preserve_complete_independent_traces() {
    for index in 4..6 {
        run(index, "trace");
    }
}

/// Check large cycles and complete bidirectional observations from every retained node.
#[test]
fn large_rings_preserve_complete_independent_traces() {
    for index in 6..8 {
        run(index, "trace");
    }
}

/// Check retained byte owners, fresh copies, callback forwarding, huge moves and layout refusals.
#[test]
fn aliases_preserve_split_components_and_managed_payload_owners() {
    run(0, "control");
}

/// Check the actual SIMD lane kernel against full-width independently computed results.
#[test]
fn independent_link_offset_lanes_preserve_wrapping_arithmetic() {
    run(0, "kernel");
}

/// Require portable vector IR and real object emission for both narrower and wider target backends.
#[test]
fn link_offset_kernel_emits_portable_aarch64_and_wasm_objects() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("Main.cinch"), source(0, "kernel")).unwrap();
    for triple in ["aarch64-unknown-linux-gnu", "wasm32-unknown-unknown"] {
        let ir = directory.path().join(format!("{triple}.ll"));
        let options = DriverOptions {
            target: Some(triple.into()),
            ..DriverOptions::default()
        };
        common::drive_opts(
            Mode::EmitIr,
            directory.path(),
            "Main.cinch",
            Some(ir.clone()),
            &options,
        )
        .unwrap();
        let contents = std::fs::read_to_string(&ir).unwrap();
        assert!(
            contents.contains("add <2 x i64>"),
            "missing independent vector lane addition for {triple}"
        );
        let output = std::process::Command::new("clang")
            .args(["-target", triple, "-O2", "-c", "-x", "ir"])
            .arg(&ir)
            .arg("-o")
            .arg(ir.with_extension("o"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{triple}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
