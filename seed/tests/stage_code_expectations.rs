//! Expected Code types must survive stored stage values, splices and composition.
mod common;
use common::source_frontend::{check_sources, run_source};

fn linear_refusal(source: &str) {
    let error = check_sources(source, "staged-linear-code.cinch")
        .err()
        .expect("stored Code must preserve its declared linear parameter")
        .to_string();
    assert!(
        error.contains("%1") || error.contains("exactly once"),
        "{error}"
    );
}

fn carrier_refusal(source: &str) {
    let error = check_sources(source, "staged-code-carrier.cinch")
        .err()
        .expect("Code Int must not expand as a Boolean")
        .to_string();
    assert!(error.contains("Int") && error.contains("Bool"), "{error}");
}

#[test]
fn stored_stage_values_preserve_linear_parameter_usage() {
    assert_eq!(
        run_source(stage_once_control_src()).unwrap(),
        42
    );
    linear_refusal(stage_linear_duplication_src());
    linear_refusal(stage_linear_drop_src());
}

#[test]
fn direct_and_explicit_declaration_controls_reject_duplicate_use() {
    linear_refusal(direct_linear_control_src());
    linear_refusal(stage_declaration_control_src());
}

#[test]
fn code_application_preserves_its_function_operands_expectation() {
    linear_refusal(stage_application_composition_src());
}

#[test]
fn staged_splices_preserve_the_declared_code_carrier() {
    carrier_refusal(direct_code_type_control_src());
    carrier_refusal(stage_code_type_expectation_src());
}

fn generic_declaration_source(argument: &str, marker: &str) -> String {
    common::cinch_corpus::source("stage_code_expectations", "generic_declaration_source")
    .replace("ARGUMENT", argument)
    .replace("MARKER", marker)
}

#[test]
fn generic_declaration_producers_keep_the_bool_callers_type() {
    for (argument, marker) in [("a", "(True :: Bool)"), ("Code a", "[| True |]")] {
        assert_eq!(
            run_source(&generic_declaration_source(argument, marker))
            .unwrap(),
            42
        );
    }
}

#[test]
fn generic_declaration_producers_cannot_freshen_an_int_caller_to_bool() {
    for (argument, marker) in [("a", "(42 :: Int)"), ("Code a", "[| (42 :: Int) |]")] {
        carrier_refusal(&generic_declaration_source(argument, marker));
    }
}

fn generic_identity_src() -> &'static str {
    common::cinch_corpus::source("stage_code_expectations", "generic_identity")
}

#[test]
fn separate_stage_instantiations_can_choose_different_types() {
    let source = format!(
        "{GENERIC_IDENTITY}{}",
        common::cinch_corpus::source("stage_code_expectations", "separate_stage_instantiations_can_choose_different_types")
    , GENERIC_IDENTITY = generic_identity_src());
    assert_eq!(
        run_source(&source).unwrap(),
        42
    );
    let producer = format!(
        "{GENERIC_IDENTITY}{}",
        common::cinch_corpus::source("stage_code_expectations", "separate_stage_instantiations_can_choose_different_types_2"),
     GENERIC_IDENTITY = generic_identity_src());
    assert_eq!(run_source(&producer).unwrap(), 42);
}

#[test]
fn one_monomorphic_code_value_cannot_choose_two_parameter_types() {
    let source = format!(
        "{GENERIC_IDENTITY}{}",
        common::cinch_corpus::source("stage_code_expectations", "one_monomorphic_code_value_cannot_choose_two_parameter_types")
    , GENERIC_IDENTITY = generic_identity_src());
    carrier_refusal(&source);
    carrier_refusal(&source.replace("let one = identity", "let (one, marker) = (identity, ())"));
}

#[test]
fn partial_application_retains_the_generic_callers_type() {
    for (marker, valid) in [("(True :: Bool)", true), ("(42 :: Int)", false)] {
        let source = generic_declaration_source("a", marker).replace(
            "let code = captureAs marker source in",
            "let produce = captureAs marker in\n    let code = produce source in",
        );
        if valid {
            assert_eq!(
                run_source(&source).unwrap(),
                42
            );
        } else {
            carrier_refusal(&source);
        }
    }
}

#[test]
fn returned_stage_closures_retain_the_generic_callers_type() {
    for (marker, valid) in [("(True :: Bool)", true), ("(42 :: Int)", false)] {
        let source = generic_declaration_source("a", marker)
            .replace(
                "stage buildDecls :: forall a. a %aff -> Syntax -> Declarations",
                "stage buildDecls: forall a. (copy: Copy a) => a %many -> Syntax -> Declarations",
            )
            .replace(
                "stage buildDecls marker source =",
                "stage buildDecls marker = \\source ->",
            );
        if valid {
            assert_eq!(
                run_source(&source).unwrap(),
                42
            );
        } else {
            carrier_refusal(&source);
        }
    }
}

#[test]
fn returned_stage_closures_cannot_capture_affine_arguments() {
    let source = generic_declaration_source("a", "(True :: Bool)").replace(
        "stage buildDecls marker source =",
        "stage buildDecls marker = \\source ->",
    );
    let error = check_sources(&source, "affine-stage-closure.cinch")
        .err()
        .expect("returning a closure does not permit unbounded uses of an affine capture")
        .to_string();
    assert!(
        error.contains("%aff") && error.contains("lambda"),
        "{error}"
    );
}

fn stage_once_control_src() -> &'static str {
    common::cinch_corpus::source("stage_code_expectations", "stage_once_control")
}

fn direct_linear_control_src() -> &'static str {
    common::cinch_corpus::source("stage_code_expectations", "direct_linear_control")
}

fn stage_declaration_control_src() -> &'static str {
    common::cinch_corpus::source("stage_code_expectations", "stage_declaration_control")
}

fn direct_code_type_control_src() -> &'static str {
    common::cinch_corpus::source("stage_code_expectations", "direct_code_type_control")
}

fn stage_linear_duplication_src() -> &'static str {
    common::cinch_corpus::source("stage_code_expectations", "stage_linear_duplication")
}

fn stage_linear_drop_src() -> &'static str {
    common::cinch_corpus::source("stage_code_expectations", "stage_linear_drop")
}

fn stage_application_composition_src() -> &'static str {
    common::cinch_corpus::source("stage_code_expectations", "stage_application_composition")
}

fn stage_code_type_expectation_src() -> &'static str {
    common::cinch_corpus::source("stage_code_expectations", "stage_code_type_expectation")
}
