mod common;

use common::source_frontend::{check_sources, run_source};

fn nested_src() -> &'static str {
    common::cinch_corpus::source("pattern_coverage_diagnostics", "nested")
}

fn refusal(source: &str) -> String {
    let report = check_sources(source, "<coverage-path>").expect_err("missing pattern");
    assert!(report.contains("non-exhaustive patterns"), "{report}");
    report
}

#[test]
fn nested_constructor_refusal_names_the_outer_and_inner_decisions() {
    let report = refusal(nested_src());
    assert!(report.contains("constructor Wrap -> constructor Fork"), "{report}");
}

#[test]
fn equation_refusal_keeps_both_boolean_decisions() {
    let report = refusal(common::cinch_corpus::source("pattern_coverage_diagnostics", "equation_refusal_keeps_both_boolean_decisions"));
    assert!(report.contains("False -> False"), "{report}");
}

#[test]
fn a_guarded_constructor_row_still_leaves_the_nested_path_open() {
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("pattern_coverage_diagnostics", "a_guarded_constructor_row_still_leaves_the_nested_path_open"), &[("_n_NESTED", &(nested_src()).to_string())]);
    let report = refusal(&source);
    assert!(report.contains("constructor Wrap -> constructor Fork"), "{report}");
    assert!(report.contains("unguarded row"), "{report}");
}

#[test]
fn a_single_missing_boolean_names_the_side_to_add() {
    let report = refusal(common::cinch_corpus::source("pattern_coverage_diagnostics", "a_single_missing_boolean_names_the_side_to_add"));
    assert!(report.contains("False is not covered"), "{report}");
}

#[test]
fn adding_the_missing_constructor_makes_every_arm_runnable() {
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("pattern_coverage_diagnostics", "adding_the_missing_constructor_makes_every_arm_runnable"), &[("_n_NESTED", &(nested_src()).to_string())]);
    assert_eq!(run_source(&source).expect("patched match must compile and run"), 17);
}
