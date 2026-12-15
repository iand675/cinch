//! Saturation and constant-space calls carrying checked runtime evidence.
mod common;

use cinch::driver::Mode;

/// Compile one source and retain the generated LLVM beside a checked runtime execution.
fn run(source: &str) -> String {
    run_expected(source, b"")
}

/// Preserve observable effect order while checking runtime ownership and the emitted calls.
fn run_expected(source: &str, expected_stdout: &[u8]) -> String {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("Main.cinch"), source).unwrap();
    let exe = directory.path().join("consumer");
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
        Some(exe.clone()),
        &profile,
    )
    .unwrap();
    let output = std::process::Command::new(&exe)
        .env("CINCH_STACK_SIZE", "8M")
        .env("CINCH_HEAP_LIMIT", "16M")
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("leaked=0"));
    assert_eq!(output.stdout, expected_stdout);
    std::fs::read_to_string(exe.with_extension("ll")).unwrap()
}

/// Saturated evidence calls avoid partial closures while genuine partial and excess applications still work.
#[test]
fn qualified_calls_preserve_saturation_partial_and_excess_arguments() {
    let ir = run(common::cinch_corpus::source("qualified_calls", "qualified_calls_preserve_saturation_partial_and_excess_arguments"));
    if common::external_frontend::configured().unwrap().is_some() {
        let body = ir
            .split("define i64 @\"cinch.typed.m.Main.caller\"")
            .nth(1)
            .expect("selected source caller")
            .split("\n}")
            .next()
            .unwrap();
        assert!(
            body.contains("call i64 @\"cinch.typed.m.Main.plus\""),
            "{body}"
        );
        assert!(
            !body.contains("@__apply") && !body.contains("@cinch_alloc_shaped"),
            "saturated evidence call still allocates an application chain: {body}"
        );
    }
}

/// Mutual recursion includes the evidence prefix in its shared prototype even when source arities differ.
#[test]
fn qualified_mutual_tail_calls_keep_constant_stack_and_heap() {
    let ir = run(common::cinch_corpus::source("qualified_calls", "qualified_mutual_tail_calls_keep_constant_stack_and_heap"));
    if common::external_frontend::configured().unwrap().is_some() {
        assert!(ir.contains("musttail call i64 @\"cinch.typed.m.Main.odd#tail\""));
        assert!(ir.contains("musttail call i64 @\"cinch.typed.m.Main.even#tail\""));
    }
}

/// Owned evidence survives mutual transfers, partial capture and the final boxed result without count imbalance.
#[test]
fn qualified_owned_evidence_is_retained_before_frame_roots_are_dropped() {
    run(common::cinch_corpus::source("qualified_calls", "qualified_owned_evidence_is_retained_before_frame_roots_are_dropped"));
}

/// An effectful application stage runs before evaluating an excess argument to its returned function.
#[test]
fn qualified_excess_arguments_preserve_observable_effect_order() {
    run_expected(
        common::cinch_corpus::source("qualified_calls", "qualified_excess_arguments_preserve_observable_effect_order"),
        b"1F2",
    );
}

/// A function returned through a local alias preserves every effectful application boundary.
#[test]
fn qualified_nested_effectful_stages_keep_arguments_after_their_prefix() {
    run_expected(
        common::cinch_corpus::source("qualified_calls", "qualified_nested_effectful_stages_keep_arguments_after_their_prefix"),
        b"1F2G3",
    );
}
