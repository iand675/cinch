//! Proof patterns share typed lexical scope and coverage with ordinary patterns.
mod common;
use common::source_frontend::{check_sources, run_source};

#[track_caller]
fn refuses(source: &str, reason: &str) {
    let error = check_sources(source, "proof-patterns.cinch")
        .err().expect("invalid proof pattern must be refused").to_string();
    assert!(error.contains(reason), "{error}");
}

#[test]
fn proof_patterns_require_exhaustive_coverage() {
    refuses(include_str!("fixtures/syntax/proof-case-partial.cinch"), "non-exhaustive");
}

#[test]
fn proof_patterns_keep_recursive_calls_visible_to_termination() {
    refuses(include_str!("fixtures/syntax/proof-case-cyclic.cinch"), "must terminate");
}

#[test]
fn proof_patterns_check_the_actual_subject_carrier() {
    refuses(include_str!("fixtures/syntax/proof-case-wrong-carrier.cinch"), "pattern");
}

#[test]
fn typed_structural_induction_still_checks_and_erases() {
    assert_eq!(run_source(include_str!("fixtures/syntax/proof-case-induction.cinch")).unwrap(), 42);
}

#[test]
fn captured_induction_binders_survive_a_generated_shadow() {
    assert_eq!(run_source(include_str!("fixtures/syntax/proof-case-captured-induction.cinch")).unwrap(), 42);
}

fn shadowed_goal_src() -> &'static str {
    common::cinch_corpus::source("syntax_proof_patterns", "shadowed_goal")
}

#[test]
fn pattern_shadows_preserve_the_outer_goal_and_its_existing_evidence() {
    assert_eq!(run_source(shadowed_goal_src()).unwrap(), 42);
}

#[test]
fn a_pattern_binder_cannot_retarget_an_outer_goal_to_make_refl_fit() {
    refuses(&shadowed_goal_src().replace("S inner -> witness", "S inner -> refl"), "index mismatch");
}

#[test]
fn nested_constructor_patterns_retain_induction_fields() {
    let source = common::cinch_corpus::source("syntax_proof_patterns", "nested_constructor_patterns_retain_induction_fields");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn exhaustive_numeric_patterns_keep_the_default_subject() {
    let source = common::cinch_corpus::source("syntax_proof_patterns", "exhaustive_numeric_patterns_keep_the_default_subject");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn exhaustive_boolean_proof_patterns_still_check() {
    let source = common::cinch_corpus::source("syntax_proof_patterns", "exhaustive_boolean_proof_patterns_still_check");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn congruence_cannot_hide_a_non_decreasing_recursive_proof() {
    let source = common::cinch_corpus::source("syntax_proof_patterns", "congruence_cannot_hide_a_non_decreasing_recursive_proof");
    refuses(source, "must terminate");
}

#[test]
fn proof_former_value_arguments_check_their_carrier() {
    let source = common::cinch_corpus::source("syntax_proof_patterns", "proof_former_value_arguments_check_their_carrier");
    refuses(source, "Nat");
}

#[test]
fn a_strict_let_alias_is_not_a_structural_decrease() {
    let source = common::cinch_corpus::source("syntax_proof_patterns", "a_strict_let_alias_is_not_a_structural_decrease");
    refuses(source, "must terminate");
}

#[test]
fn generic_constructor_refinement_keeps_its_type_instantiation() {
    let source = common::cinch_corpus::source("syntax_proof_patterns", "generic_constructor_refinement_keeps_its_type_instantiation");
    assert_eq!(run_source(source).unwrap(), 42);
}

/// A declaration whose body is a proposition is a proof former, and the
/// global closure must accept it. `scheme-closed` demands a value kind of the
/// body, which is right for a constructor and an operation but wrong for a
/// declaration: `same :: (v :: Nat) -> Eq v v` returns a goal, and the seed
/// accepts exactly that. Before the fix every proof former was refused with
/// "global declaration environment is not closed", so this pins the
/// distinction between a value contract and a declaration contract.
#[test]
fn proposition_valued_declarations_reach_the_global_closure() {
    let source = common::cinch_corpus::source("syntax_proof_patterns", "proposition_valued_declarations_reach_the_global_closure");
    assert_eq!(run_source(source).unwrap(), 42);
}

fn captured_field_proof_src() -> &'static str {
    common::cinch_corpus::source("syntax_proof_patterns", "captured_field_proof")
}

#[test]
fn captured_erased_fields_keep_their_runtime_subject_under_shadowing() {
    assert_eq!(run_source(captured_field_proof_src()).unwrap(), 42);
}

#[test]
fn an_erased_field_cannot_retarget_the_goal_to_an_introduced_subject() {
    refuses(&captured_field_proof_src().replace("hide!((witness), index)", "hide!((refl), index)"), "index mismatch");
}

#[test]
fn ordinary_matches_preserve_captured_erased_field_subjects() {
    let source = captured_field_proof_src().replace(
        "isZero: (value: Certified) -> Eq (measure value) 0\n  isZero value = case value of Certified index witness -> hide!((witness), index)",
        "type Zero = { value: Nat | Eq value 0 }\n  extract: Certified -> Zero\n  extract (Certified index witness) = Zero index (hide!((witness), index))",
    );
    assert_ne!(source, captured_field_proof_src());
    assert_eq!(run_source(&source).unwrap(), 42);
}
