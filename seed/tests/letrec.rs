//! Guarded `letrec` binding groups (surface grammar local amendments
//! section 9): recursion is admitted under a lambda, a `~` memo body, or
//! a `delay`; an eager cycle is a compile error naming the variable and
//! the missing guard. Multi-binding `let` groups cover the sequential
//! side.

mod common;

use common::source_frontend::{check_sources, run_source};

fn expect_ok(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_err(name: &str, src: &str, needle: &str) {
    match check_sources(src, "<test>") {
        Ok(_) => panic!("{name}: expected an error containing {needle:?}, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

#[test]
fn multi_binding_let_group() {
    expect_ok(
        "let-group",
        common::cinch_corpus::source("letrec", "multi_binding_let_group"),
        0,
    );
}

#[test]
fn letrec_local_function_recurses() {
    expect_ok(
        "letrec-self",
        common::cinch_corpus::source("letrec", "letrec_local_function_recurses"),
        0,
    );
}

#[test]
fn letrec_mutual_recursion() {
    expect_ok(
        "letrec-mutual",
        common::cinch_corpus::source("letrec", "letrec_mutual_recursion"),
        0,
    );
}

#[test]
fn unannotated_mutual_functions_infer_pure_recursive_calls() {
    expect_ok("inferred mutual calls", common::cinch_corpus::source("letrec", "unannotated_mutual_functions_infer_pure_recursive_calls"), 0);
}

#[test]
fn recursive_calls_preserve_callback_effects() {
    let source = common::cinch_corpus::source("letrec", "recursive_calls_preserve_callback_effects");
    check_sources(source, "Main.cinch").expect("the recursive callback can perform its declared IO");
    let pure = source.replace("-> Nat -> [IO r] Int", "-> Nat -> Int");
    expect_err("recursive callback in a pure function", &pure, "effect");
}

#[test]
fn letrec_group_of_functions_and_values() {
    expect_ok(
        "letrec-mixed",
        common::cinch_corpus::source("letrec", "letrec_group_of_functions_and_values"),
        0,
    );
}

#[test]
fn letrec_strict_forward_dependencies_run() {
    expect_ok(
        "letrec-forward-value",
        common::cinch_corpus::source("letrec", "letrec_strict_forward_dependencies_run"),
        42,
    );
    expect_ok(
        "letrec-forward-call",
        common::cinch_corpus::source("letrec", "letrec_strict_forward_dependencies_run_2"),
        42,
    );
    expect_ok(
        "letrec-forward-partial",
        common::cinch_corpus::source("letrec", "letrec_strict_forward_dependencies_run_3"),
        42,
    );
    expect_ok(
        "letrec-forward-boxed-nat",
        common::cinch_corpus::source("letrec", "letrec_strict_forward_dependencies_run_4"),
        42,
    );
}

#[test]
fn letrec_rejects_reordering_mutable_accesses() {
    expect_err(
        "letrec-forward-mutable-read",
        common::cinch_corpus::source("letrec", "letrec_rejects_reordering_mutable_accesses"),
        "recursive initializers cannot satisfy their dependencies in source evaluation order",
    );
}

#[test]
fn letrec_can_store_a_closure_before_its_capture_is_initialized() {
    check_sources(
        common::cinch_corpus::source("letrec", "letrec_can_store_a_closure_before_its_capture_is_initialized"),
        "letrec-store-closure",
    )
    .expect("constructing the closure does not read its captured box");
}

#[test]
fn eager_cycle_is_rejected_naming_the_variable() {
    expect_err(
        "letrec-eager-self",
        common::cinch_corpus::source("letrec", "eager_cycle_is_rejected_naming_the_variable"),
        "unguarded recursion",
    );
    expect_err(
        "letrec-eager-mutual",
        common::cinch_corpus::source("letrec", "eager_cycle_is_rejected_naming_the_variable_2"),
        "unguarded recursion",
    );
}

#[test]
fn eager_call_cycle_is_rejected() {
    // The recursive use sits under a lambda, but the group member is
    // called eagerly from a sibling's binding: an eager cycle.
    expect_err(
        "letrec-eager-call",
        common::cinch_corpus::source("letrec", "eager_call_cycle_is_rejected"),
        "unguarded recursion",
    );
}

#[test]
fn guarded_delay_cycle_runs() {
    // The self-use sits under `delay`, one of the suspension positions.
    expect_ok(
        "letrec-delay",
        common::cinch_corpus::source("letrec", "guarded_delay_cycle_runs"),
        0,
    );
}

#[test]
fn value_knot_read_under_a_lambda_yields_the_value() {
    // `r` is a value member whose own use sits under a lambda, so it
    // lives in a fixpoint box. Reading the box must return the stored
    // value (word 1 of `{ state; value }`), not the state word: reading
    // the state handed `case` the word 1 as if it were a block.
    expect_ok(
        "letrec-knot-read",
        common::cinch_corpus::source("letrec", "value_knot_read_under_a_lambda_yields_the_value"),
        0,
    );
}

#[test]
fn guarded_delay_value_cycle_is_accepted() {
    // A cyclic value through `delay`: the group checks (forcing the
    // cycle runs into the black-hole rule, by design).
    check_sources(
        common::cinch_corpus::source("letrec", "guarded_delay_value_cycle_is_accepted"),
        "letrec-delay-value",
    )
    .unwrap_or_else(|e| panic!("letrec-delay-value: a `delay` cycle must check: {e}"));
}

#[test]
fn guarded_lambda_cycle_is_accepted() {
    check_sources(
        common::cinch_corpus::source("letrec", "guarded_lambda_cycle_is_accepted"),
        "letrec-lambda",
    )
    .unwrap_or_else(|e| panic!("letrec-lambda: a lambda-guarded cycle must check: {e}"));
}

#[test]
fn recursive_value_cannot_escape_its_region() {
    let initializer = r"  letrec r: (Nat, Unit -> Nat); r = (41, \w -> case r of (n, f) -> n + 1)";
    for (name, declaration, equation, body) in [
        ("return-knot", common::cinch_corpus::source("letrec", "recursive_value_cannot_escape_its_region"), "keep u", "r"),
        ("return-knot-closure", common::cinch_corpus::source("letrec", "recursive_value_cannot_escape_its_region_2"), "keep u", "case r of (n, f) -> f"),
        (
            "store-knot-closure",
            common::cinch_corpus::source("letrec", "recursive_value_cannot_escape_its_region_3"),
            "store destination",
            "case r of (n, f) -> refSet destination f",
        ),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("letrec", "recursive_value_cannot_escape_its_region_4"), &[("_n_declaration", &(declaration).to_string()), ("_n_equation", &(equation).to_string()), ("_n_initializer", &(initializer).to_string()), ("_n_body", &(body).to_string())]);
        expect_err(name, &source, "region escape: a value retains recursive binding `r`");
    }
}

#[test]
fn values_independent_of_the_knot_can_escape() {
    expect_ok(
        "letrec-independent-value",
        common::cinch_corpus::source("letrec", "values_independent_of_the_knot_can_escape"),
        42,
    );
}

#[test]
fn guarded_value_scope_releases_every_iteration() {
    expect_ok(
        "letrec-knot-teardown",
        common::cinch_corpus::source("letrec", "guarded_value_scope_releases_every_iteration"),
        0,
    );
}

#[test]
fn reading_a_knot_while_it_initializes_faults() {
    expect_ok(
        "letrec-knot-black-hole",
        common::cinch_corpus::source("letrec", "reading_a_knot_while_it_initializes_faults"),
        70,
    );
}
