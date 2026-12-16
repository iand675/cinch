//! Cross-call Koka-style algebraic effect handlers (`Effect.Throw`, tail-resumptive
//! and abortive handlers, cooperative bubbling, exact Perceus RC, `%1` linearity
//! soundness, flow-sensitive narrowing, and zero-overhead pure functions).
//!
//! Routed through `common::build_executable` / `common::check` / `common::drive`
//! so the same suite runs against both the Rust seed and Stage 3.

mod common;
use std::process::Command;

fn run_leak_checked(tag: &str, source: &str) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = common::build_executable(&dir, "Main.cinch", "cross-eff")
        .unwrap_or_else(|e| panic!("{tag}: {e}"));
    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run the built program");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(42), "{tag}: exit status; stderr:\n{stderr}");
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: every block must be released cleanly on abort/resume; stderr:\n{stderr}"
    );
    common::cleanup(&dir);
}

fn refused_any(tag: &str, source: &str, needles: &[&str]) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let error = common::check(&dir, "Main.cinch").expect_err(tag);
    assert!(
        needles.iter().any(|needle| error.contains(needle)),
        "{tag}: expected one of {needles:?} in:\n{error}"
    );
    common::cleanup(&dir);
}

#[test]
fn throw_deep_recursive_short_circuit_is_leak_free() {
    run_leak_checked(
        "throw-deep-recursive",
        common::cinch_corpus::source("cross_call_effects", "throw_deep_recursive_short_circuit_is_leak_free"),
    );
}

#[test]
fn throw_higher_order_map_and_fold_short_circuit_leak_free() {
    run_leak_checked(
        "throw-higher-order-map-fold",
        common::cinch_corpus::source("cross_call_effects", "throw_higher_order_map_and_fold_short_circuit_leak_free"),
    );
}

#[test]
fn nested_multiple_typed_throws_and_polymorphic_ensure() {
    run_leak_checked(
        "nested-typed-throws",
        common::cinch_corpus::source("cross_call_effects", "nested_multiple_typed_throws_and_polymorphic_ensure"),
    );
}

#[test]
fn non_tail_handle_expressions_compose_cleanly() {
    run_leak_checked(
        "non-tail-handles",
        common::cinch_corpus::source("cross_call_effects", "non_tail_handle_expressions_compose_cleanly"),
    );
}

#[test]
fn cross_call_tail_resumptive_and_mixed_handlers() {
    run_leak_checked(
        "tail-and-mixed-handlers",
        common::cinch_corpus::source("cross_call_effects", "cross_call_tail_resumptive_and_mixed_handlers"),
    );
}

#[test]
fn flow_sensitive_narrowing_after_throw_guard() {
    run_leak_checked(
        "flow-sensitive-throw",
        common::cinch_corpus::source("cross_call_effects", "flow_sensitive_narrowing_after_throw_guard"),
    );
}

#[test]
fn static_refusals_for_linear_abort_and_nontail_cross_call() {
    refused_any(
        "linear-live-across-throw",
        common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call"),
        &["must be used exactly once", "linear"],
    );

    refused_any(
        "linear-live-across-aborting-handler",
        common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call_2"),
        &["must be used exactly once", "linear"],
    );

    refused_any(
        "linear-live-across-cross-call-default-effect",
        common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call_3"),
        &["must be used exactly once", "linear"],
    );

    refused_any(
        "non-multishot-resume-twice-refused",
        common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call_4"),
        &["at most once", "multiplicity"],
    );

    refused_any(
        "affine-live-across-multishot-refused",
        common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call_5"),
        &[common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call_10"), "at most once"],
    );

    refused_any(
        "mut-borrow-live-across-multishot-refused",
        common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call_6"),
        &[common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call_11"), "Mut"],
    );

    refused_any(
        "multishot-escaping-with-scope-refused",
        common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call_7"),
        &["withScope", common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call_12")],
    );

    refused_any(
        "multishot-inside-memo-group-refused",
        common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call_8"),
        &["memo", common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call_13")],
    );

    refused_any(
        "escaping-k-with-local-region-escape-refused",
        common::cinch_corpus::source("cross_call_effects", "static_refusals_for_linear_abort_and_nontail_cross_call_9"),
        &["region escape", "escaping continuation"],
    );
}

#[test]
fn cross_call_nontail_handlers_and_recursion_are_leak_free() {
    run_leak_checked(
        "cross-call-nontail-shift",
        common::cinch_corpus::source("cross_call_effects", "cross_call_nontail_handlers_and_recursion_are_leak_free"),
    );
}

#[test]
fn multishot_amb_cross_call_nested_and_composed_are_leak_free() {
    run_leak_checked(
        "multishot-amb-cross-call",
        common::cinch_corpus::source("cross_call_effects", "multishot_amb_cross_call_nested_and_composed_are_leak_free"),
    );
}

#[test]
fn escaping_continuations_coroutines_and_early_drop_are_leak_free() {
    run_leak_checked(
        "escaping-k-coroutine",
        common::cinch_corpus::source("cross_call_effects", "escaping_continuations_coroutines_and_early_drop_are_leak_free"),
    );
}

#[test]
fn pure_functions_keep_zero_overhead_llvm_ir() {
    let dir = common::project(
        "pure-zero-overhead-ir",
        &[(
            "Main.cinch",
            common::cinch_corpus::source("cross_call_effects", "pure_functions_keep_zero_overhead_llvm_ir"),
        )],
    );
    let ir_path = dir.join("out.ll");
    common::drive(cinch::driver::Mode::EmitIr, &dir, "Main.cinch", Some(ir_path.clone()))
        .expect("emit IR");
    let ir = std::fs::read_to_string(&ir_path).expect("read emitted IR");
    let pure_fn_start = ir
        .match_indices("define ")
        .find(|(idx, _)| {
            let line = ir[*idx..].lines().next().unwrap_or("");
            line.contains("pure-add") || line.contains("pure_add") || line.contains("pure$2dadd")
        })
        .map(|(idx, _)| idx)
        .expect("pure-add function definition should appear in emitted IR");
    let pure_slice = &ir[pure_fn_start..];
    let pure_fn_body = &pure_slice[..pure_slice.find("\n}\n").unwrap_or(pure_slice.len())];
    assert!(
        !pure_fn_body.contains("cinch_ev_is_yielding"),
        "pure function must not emit cooperative yield checks:\n{pure_fn_body}"
    );
    let exe = common::build_executable(&dir, "Main.cinch", "pure-ir-exe")
        .expect("build pure-ir-exe");
    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .output()
        .expect("run pure-ir-exe");
    assert_eq!(out.status.code(), Some(42));
    common::cleanup(&dir);
}
