//! Cinch libraries build native lambda binders around source-scoped bodies.
mod common;

use common::source_frontend::{check_sources, run_source};

fn run(source: &str) {
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn deliberate_lambda_binding_is_generic_and_nests_without_losing_outer_handles() {
    run(common::cinch_corpus::source("syntax_lambdas", "deliberate_lambda_binding_is_generic_and_nests_without_losing_outer_handles"));
}

#[test]
fn lambda_does_not_retarget_a_previously_captured_outer_reference() {
    run(common::cinch_corpus::source("syntax_lambdas", "lambda_does_not_retarget_a_previously_captured_outer_reference"));
}

#[test]
fn lambda_body_keeps_its_private_globals_and_source_fixities() {
    run(common::cinch_corpus::source("syntax_lambdas", "lambda_body_keeps_its_private_globals_and_source_fixities"));
}

#[test]
fn lambda_can_be_built_as_a_stage_value_and_spliced_into_a_declaration() {
    run(common::cinch_corpus::source("syntax_lambdas", "lambda_can_be_built_as_a_stage_value_and_spliced_into_a_declaration"));
}

#[test]
fn lambda_preserves_linear_parameter_usage() {
    let source = common::cinch_corpus::source("syntax_lambdas", "lambda_preserves_linear_parameter_usage");
    run(source);
    for body in ["consume resource + consume resource", "42"] {
        let wrong = source.replace(
            "function!(resource, consume resource)",
            &format!("function!(resource, {body})"),
        );
        let error = check_sources(&wrong, "linear-syntax-lambda.cinch")
            .err()
            .expect("lambda construction must preserve linear usage checks")
            .to_string();
        assert!(
            error.contains("%1") || error.contains("exactly once"),
            "{error}"
        );
    }
}

#[test]
fn lambda_preserves_latent_effects_and_the_native_handler_boundary() {
    let source = common::cinch_corpus::source("syntax_lambdas", "lambda_preserves_latent_effects_and_the_native_handler_boundary");
    check_sources(source, "latent-syntax-lambda.cinch").unwrap();
    let direct = source.replace(
        "fired = function!(unit, answer unit)",
        "fired = \\unit -> answer unit",
    );
    check_sources(&direct, "latent-direct-lambda.cinch").unwrap();
    for program in [source.to_string(), direct] {
        let wrong = program.replace(common::cinch_corpus::source("syntax_lambdas", "lambda_preserves_latent_effects_and_the_native_handler_boundary_3"), common::cinch_corpus::source("syntax_lambdas", "lambda_preserves_latent_effects_and_the_native_handler_boundary_4"));
        let error = check_sources(&wrong, "erased-syntax-lambda-effect.cinch")
            .err()
            .expect("the lambda body still needs its latent effect")
            .to_string();
        assert!(
            error.contains("pure") || error.contains(common::cinch_corpus::source("syntax_lambdas", "lambda_preserves_latent_effects_and_the_native_handler_boundary_5")),
            "{error}"
        );
        let indirect = program.replace("main = 42", "main = handle fired () with (handler Answer where\n    return value -> value\n    answer unit resume next -> next 42)");
        run(&indirect);
    }
    run(common::cinch_corpus::source("syntax_lambdas", "lambda_preserves_latent_effects_and_the_native_handler_boundary_2"));
}

#[test]
fn code_macro_result_types_are_checked_at_insertion() {
    let source = common::cinch_corpus::source("syntax_lambdas", "code_macro_result_types_are_checked_at_insertion");
    run(source);
    let wrong = source.replace(
        "main = number!(42)",
        "main = if number!(True) then 42 else 0",
    );
    assert!(check_sources(&wrong, "false-code-result.cinch").is_err());
}

#[test]
fn lambda_cannot_reintroduce_an_active_handle_or_escape_staging() {
    let reused = common::cinch_corpus::source("syntax_lambdas", "lambda_cannot_reintroduce_an_active_handle_or_escape_staging");
    let error = check_sources(reused, "duplicate-syntax-lambda.cinch")
        .err()
        .expect("one binding handle cannot be rebound beneath itself")
        .to_string();
    assert!(error.contains("introduced twice"), "{error}");
    let runtime = common::cinch_corpus::source("syntax_lambdas", "lambda_cannot_reintroduce_an_active_handle_or_escape_staging_2");
    let error = check_sources(runtime, "runtime-syntax-lambda.cinch")
        .err()
        .expect("lambda construction is compile-time only")
        .to_string();
    assert!(error.contains("compile-time only"), "{error}");
}
