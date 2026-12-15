//! End-to-end tests: compile real programs through the full pipeline
//! (lex, layout, parse, check, LLVM IR, clang link) and assert exit codes.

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
fn arithmetic_through_class_methods() {
    expect_ok(
        "arith",
        common::cinch_corpus::source("integration", "arithmetic_through_class_methods"),
        0,
    );
}

#[test]
fn custom_class_custom_operator_custom_instance() {
    expect_ok(
        "custom-class",
        common::cinch_corpus::source("integration", "custom_class_custom_operator_custom_instance"),
        0,
    );
}

#[test]
fn generic_constraint_and_partial_application() {
    expect_ok(
        "partial",
        common::cinch_corpus::source("integration", "generic_constraint_and_partial_application"),
        0,
    );
}

#[test]
fn constructor_patterns_in_equations() {
    expect_ok(
        "match",
        common::cinch_corpus::source("integration", "constructor_patterns_in_equations"),
        0,
    );
}

#[test]
fn lambdas_capture_and_prelude_folds() {
    expect_ok(
        "folds",
        common::cinch_corpus::source("integration", "lambdas_capture_and_prelude_folds"),
        0,
    );
}

#[test]
fn recursion_negation_and_bool_operators() {
    expect_ok(
        "fib",
        common::cinch_corpus::source("integration", "recursion_negation_and_bool_operators"),
        0,
    );
}

#[test]
fn prelude_sum_list_generic() {
    expect_ok(
        "sum",
        common::cinch_corpus::source("integration", "prelude_sum_list_generic"),
        0,
    );
}

#[test]
fn where_clauses_in_equations() {
    expect_ok(
        "where",
        common::cinch_corpus::source("integration", "where_clauses_in_equations"),
        0,
    );
}

// ------------------------------------------------------------ rejections

#[test]
fn thunks_delay_and_force() {
    expect_ok(
        "thunk",
        common::cinch_corpus::source("integration", "thunks_delay_and_force"),
        0,
    );
}

#[test]
fn memo_bindings_demand_on_use() {
    // `~` cells allocate at scope entry, demand on first use, and the
    // group's `Eval` label discharges at scope end (so the nullary `main`
    // stays pure).
    expect_ok(
        "memo",
        common::cinch_corpus::source("integration", "memo_bindings_demand_on_use"),
        0,
    );
    expect_ok(
        "memo-boxed",
        common::cinch_corpus::source("integration", "memo_bindings_demand_on_use_2"),
        0,
    );
    expect_ok(
        "memo-strict-order",
        common::cinch_corpus::source("integration", "memo_bindings_demand_on_use_3"),
        0,
    );
}

#[test]
fn memo_cells_with_signatures_and_shared_use() {
    expect_ok(
        "memo-shared",
        common::cinch_corpus::source("integration", "memo_cells_with_signatures_and_shared_use"),
        0,
    );
}

#[test]
fn local_let_polymorphism() {
    expect_ok(
        "let-poly",
        common::cinch_corpus::source("integration", "local_let_polymorphism"),
        0,
    );
}

#[test]
fn memo_group_black_hole_is_rejected() {
    expect_err(
        "blackhole",
        common::cinch_corpus::source("integration", "memo_group_black_hole_is_rejected"),
        "memo group",
    );
    expect_err(
        "memo-before-strict-capture",
        common::cinch_corpus::source("integration", "memo_group_black_hole_is_rejected_2"),
        "before its captured locals are initialized",
    );
}

#[test]
fn memo_group_mutual_demand_is_rejected() {
    expect_err(
        "memo-cycle",
        common::cinch_corpus::source("integration", "memo_group_mutual_demand_is_rejected"),
        "memo group",
    );
}

#[test]
fn rejects_missing_instance() {
    expect_err(
        "no-instance",
        common::cinch_corpus::source("integration", "rejects_missing_instance"),
        "no instance for Add Bool",
    );
}

#[test]
fn rejects_type_mismatch() {
    expect_err(
        "mismatch",
        common::cinch_corpus::source("integration", "rejects_type_mismatch"),
        "type mismatch",
    );
}

#[test]
fn effect_rows_are_typed_and_honest() {
    // A function may declare an effect row; the row is checked against the
    // body. Here the body is pure and the declaration is open (`| e`), so
    // it checks, and the unused function is fine.
    expect_ok(
        "eff-rows",
        common::cinch_corpus::source("integration", "effect_rows_are_typed_and_honest"),
        0,
    );
    // Performing an effect in a nullary (pure) definition is rejected: a
    // definition without an arrow has no row to carry `IO`.
    expect_err(
        "hidden-effect",
        common::cinch_corpus::source("integration", "effect_rows_are_typed_and_honest_2"),
        "must be pure",
    );
    // Declaring pure while performing an effect is rejected too.
    expect_err(
        "undeclared-effect",
        common::cinch_corpus::source("integration", "effect_rows_are_typed_and_honest_3"),
        "effect rows do not match",
    );
}

#[test]
fn rejects_non_exhaustive_match() {
    expect_err(
        "coverage",
        common::cinch_corpus::source("integration", "rejects_non_exhaustive_match"),
        "non-exhaustive",
    );
}

#[test]
fn rejects_unknown_name() {
    expect_err(
        "unknown",
        common::cinch_corpus::source("integration", "rejects_unknown_name"),
        "unknown name",
    );
}

#[test]
fn rejects_wrong_main_type() {
    expect_err(
        "main-type",
        common::cinch_corpus::source("integration", "rejects_wrong_main_type"),
        "main must have type Int",
    );
}

#[test]
fn rejects_undeclared_operator() {
    expect_err(
        "undeclared-op",
        common::cinch_corpus::source("integration", "rejects_undeclared_operator"),
        "undeclared operator",
    );
}

// ------------------------------------------- P1 surface data completeness

#[test]
fn tuples_through_functions() {
    expect_ok(
        "tuples",
        common::cinch_corpus::source("integration", "tuples_through_functions"),
        0,
    );
}

#[test]
fn tuple_let_destructuring_and_types() {
    expect_ok(
        "tuple-let",
        common::cinch_corpus::source("integration", "tuple_let_destructuring_and_types"),
        33,
    );
}

#[test]
fn list_literals_and_list_patterns() {
    expect_ok(
        "lists",
        common::cinch_corpus::source("integration", "list_literals_and_list_patterns"),
        0,
    );
}

#[test]
fn literal_patterns_fall_through_in_source_order() {
    expect_ok(
        "literals",
        common::cinch_corpus::source("integration", "literal_patterns_fall_through_in_source_order"),
        0,
    );
}

#[test]
fn nested_constructor_patterns() {
    expect_ok(
        "nested",
        common::cinch_corpus::source("integration", "nested_constructor_patterns"),
        0,
    );
}

#[test]
fn case_guards_fall_through_to_later_rows() {
    expect_ok(
        "guards",
        common::cinch_corpus::source("integration", "case_guards_fall_through_to_later_rows"),
        0,
    );
}

#[test]
fn guard_failure_with_covered_patterns_is_rejected() {
    // A guarded row covers nothing: every applicable row can fail its
    // guard, so the match is rejected rather than faulting at runtime.
    expect_err(
        "guard-fault",
        common::cinch_corpus::source("integration", "guard_failure_with_covered_patterns_is_rejected"),
        "a scrutinee value is not covered by an unguarded row",
    );
}

#[test]
fn guard_failure_on_boxed_result_is_rejected() {
    // The review P0 repro (a boxed result behind an all-guarded match) no
    // longer reaches a runtime fallback at all.
    expect_err(
        "guard-fault-boxed",
        common::cinch_corpus::source("integration", "guard_failure_on_boxed_result_is_rejected"),
        "a scrutinee value is not covered by an unguarded row",
    );
}

#[test]
fn constructor_from_another_type_is_rejected() {
    // Review P0: a constructor of a different type used to be matched
    // against the same-position tag of the scrutinee's type.
    expect_err(
        "foreign-ctor",
        common::cinch_corpus::source("integration", "constructor_from_another_type_is_rejected"),
        "does not belong to type",
    );
    expect_err(
        "foreign-ctor-arity",
        common::cinch_corpus::source("integration", "constructor_from_another_type_is_rejected_2"),
        "does not belong to type",
    );
}

#[test]
fn duplicate_binders_in_one_pattern_are_rejected() {
    expect_err(
        "dup-binders",
        common::cinch_corpus::source("integration", "duplicate_binders_in_one_pattern_are_rejected"),
        "bound twice",
    );
    expect_err(
        "dup-binders-as",
        common::cinch_corpus::source("integration", "duplicate_binders_in_one_pattern_are_rejected_2"),
        "bound twice",
    );
}

#[test]
fn integer_match_without_catch_all_is_rejected() {
    // Integer literals cannot cover every `Int`, so a literal match needs a
    // catch-all row; without one it is a compile error, never a fault.
    expect_err(
        "literal-fault",
        common::cinch_corpus::source("integration", "integer_match_without_catch_all_is_rejected"),
        "a value other than 0, 1 is not covered",
    );
    expect_err(
        "literal-fault-case",
        common::cinch_corpus::source("integration", "integer_match_without_catch_all_is_rejected_2"),
        "a value other than 0, 1 is not covered",
    );
}

#[test]
fn records_construction_projection_and_patterns() {
    expect_ok(
        "records",
        common::cinch_corpus::source("integration", "records_construction_projection_and_patterns"),
        0,
    );
}

#[test]
fn record_rejections() {
    expect_err(
        "record-missing-field",
        common::cinch_corpus::source("integration", "record_rejections"),
        "missing field",
    );
    expect_err(
        "record-unknown-field",
        common::cinch_corpus::source("integration", "record_rejections_2"),
        "unknown record field",
    );
    expect_err(
        "record-pattern-missing-field",
        common::cinch_corpus::source("integration", "record_rejections_3"),
        "missing field",
    );
    expect_err(
        "record-erased-field",
        common::cinch_corpus::source("integration", "record_rejections_4"),
        "an `erased` field is evidence",
    );
}

#[test]
fn tuple_arity_mismatch_rejected() {
    expect_err(
        "tuple-pattern-arity",
        common::cinch_corpus::source("integration", "tuple_arity_mismatch_rejected"),
        "tuple pattern has 3 components",
    );
    expect_err(
        "tuple-type-arity",
        common::cinch_corpus::source("integration", "tuple_arity_mismatch_rejected_2"),
        "tuple pattern has 2 components",
    );
}

#[test]
fn nested_patterns_keep_source_order_fall_through() {
    expect_ok(
        "order",
        common::cinch_corpus::source("integration", "nested_patterns_keep_source_order_fall_through"),
        0,
    );
}

#[test]
fn surface_and_or_short_circuit() {
    // Primitive types specification section 10: surface `&&`/`||` elaborate
    // to `if`, so the right operand is not evaluated when the result is
    // already determined. The witness `mark b` records that it ran by
    // writing byte 0 of a buffer, so each program can tell whether the
    // right operand was evaluated without anything faulting (no
    // well-typed program can fault on purpose any more).
    let witness = |cond: &str, then_v: i32, else_v: i32| {
        format!(
            "mark: (0 < bytes-len b) => (b: Bytes) -> Bool\n\
             mark b = case bytes-set b 0 1 of\n\
             \x20 _ -> True\n\
             \n\
             main: Int\n\
             main =\n\
             \x20 let b = bytes-new 1 in\n\
             \x20 let r = if {cond} then {then_v} else {else_v} in\n\
             \x20 if bytes-get b 0 == 0 then r else r + 10\n\
             "
        )
    };
    // Not evaluated: the buffer stays 0.
    expect_ok("and-short-circuit", &witness("False && mark b", 1, 0), 0);
    expect_ok("or-short-circuit", &witness("True || mark b", 0, 1), 0);
    expect_ok(
        "and-false-propagates",
        &witness("(True && (int-div 4 2 == 3)) && mark b", 1, 0),
        0,
    );
    // Evaluated when the result depends on it: the mark shows (10 + 0).
    expect_ok("and-evaluates-right", &witness("True && mark b", 0, 1), 10);
    expect_ok("or-evaluates-right", &witness("False || mark b", 0, 1), 10);
    // When the result does depend on the right operand, it is evaluated.
    expect_ok(
        "and-or-evaluate-when-needed",
        "main: Int\n\
         main = if True && (int-div 4 2 == 2) then (if False || (int-div 6 3 == 2) then 0 else 1) else 2\n\
         ",
        0,
    );
}

#[test]
fn library_modules_check_without_an_entry_point() {
    // A module without `main` is a library: `check` accepts it (this is
    // how examples/source/06-counter-upgrade.cinch, a pure module, must
    // behave), while running it names the requirement.
    check_sources(
        "bump: Nat -> Nat\n\
         bump n = n + 1\n\
         ",
        "<test>",
    )
    .expect("library module should check without main");
    let err = run_source(
        "bump: Nat -> Nat\n\
         bump n = n + 1\n\
         ",
    )
    .expect_err("running a library module must fail");
    let msg = err.to_string();
    assert!(
        msg.contains("main"),
        "error {msg:?} should name the missing `main` requirement"
    );
}

#[test]
fn wrong_main_type_still_rejected() {
    expect_err(
        "wrong-main-type",
        "main: Nat\n\
         main = 0\n\
         ",
        "main must have type Int",
    );
}

/// `Nat` and `Int` arithmetic and comparison at the ends of the immediate
/// range. An emitter may decide two immediates in place and send anything
/// else to the runtime; the answer must not depend on which it did. Every
/// operand passes through a call so that no check is folded away, and the
/// exit code names the first check that failed.
#[test]
fn immediate_arithmetic_keeps_its_edges() {
    expect_ok(
        "immediate arithmetic edges",
        common::cinch_corpus::source("integration", "immediate_arithmetic_keeps_its_edges"),
        0,
    );
}
