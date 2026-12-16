//! Explicit region quantifiers keep pure factories in the runtime-identity namespace.
mod common;

/// A pure constructor factory still stores callbacks tied to the captured cell owner.
fn actions_src() -> &'static str {
    common::cinch_corpus::source("explicit_region_quantifiers", "actions")
}

/// Copy actual source dependencies without replacing the embedded base family.
fn project(main: &str) -> std::path::PathBuf {
    common::project("explicit_region_quantifiers", &[
        ("data/mutable/var.cinch", include_str!("../prelude/data/mutable/var.cinch")),
        ("Actions.cinch", actions_src()),
        ("Main.cinch", main),
    ])
}

/// Pure and nested factories preserve real mutable-cell observations at runtime.
#[test]
fn pure_factories_and_nested_region_quantifiers_execute() {
    let dir = project(common::cinch_corpus::source("explicit_region_quantifiers", "pure_factories_and_nested_region_quantifiers_execute"));
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

/// Refusals must come from the intended consumer after its dependencies check.
fn reject(declarations: &str) {
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("explicit_region_quantifiers", "reject"), &[("_n_declarations", &(declarations).to_string())]);
    let dir = project(&source);
    let error = common::check(&dir, "Main.cinch").expect_err("region constraints must remain enforced");
    assert!(error.contains("Main.cinch"), "dependency failed before intended refusal: {error}");
    assert!(error.contains("region") || error.contains("Region"), "{error}");
    common::cleanup(&dir);
}

/// Distinct explicitly quantified identities cannot be exchanged by a pure function.
#[test]
fn explicit_regions_cannot_be_relabelled() {
    reject(common::cinch_corpus::source("explicit_region_quantifiers", "explicit_regions_cannot_be_relabelled"));
}

/// A runtime identity is not a mathematical index value.
#[test]
fn explicit_regions_cannot_be_numeric_indices() {
    reject(common::cinch_corpus::source("explicit_region_quantifiers", "explicit_regions_cannot_be_numeric_indices"));
}

/// Explicit row and region namespaces must remain disjoint.
#[test]
fn explicit_regions_cannot_be_row_tails() {
    reject(common::cinch_corpus::source("explicit_region_quantifiers", "explicit_regions_cannot_be_row_tails"));
}

/// Nested region annotations cannot disguise a numeric index.
#[test]
fn nested_explicit_regions_cannot_be_numeric_indices() {
    reject(common::cinch_corpus::source("explicit_region_quantifiers", "nested_explicit_regions_cannot_be_numeric_indices"));
}

/// A caller cannot turn one concrete identity into an action valid under every identity.
#[test]
fn nested_universal_region_cannot_capture_a_specific_identity() {
    reject(common::cinch_corpus::source("explicit_region_quantifiers", "nested_universal_region_cannot_capture_a_specific_identity"));
}

/// Runtime identities cannot stand for inhabited value types.
#[test]
fn explicit_regions_cannot_be_value_types() {
    reject(common::cinch_corpus::source("explicit_region_quantifiers", "explicit_regions_cannot_be_value_types"));
}

/// Nested runtime identities cannot become effect row tails.
#[test]
fn nested_explicit_regions_cannot_be_row_tails() {
    reject(common::cinch_corpus::source("explicit_region_quantifiers", "nested_explicit_regions_cannot_be_row_tails"));
}

/// A capability constraint cannot turn a runtime identity into an inhabited type.
#[test]
fn capability_regions_cannot_be_value_types() {
    reject(common::cinch_corpus::source("explicit_region_quantifiers", "capability_regions_cannot_be_value_types"));
}

/// A concrete type cannot manufacture a kernel capability identity.
#[test]
fn capability_arguments_require_region_variables() {
    reject(common::cinch_corpus::source("explicit_region_quantifiers", "capability_arguments_require_region_variables"));
}
