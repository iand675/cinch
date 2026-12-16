//! Row-local names agree only when later constructor fields depend on them.
mod common;

use common::source_frontend::{check_sources, run_source};

#[test]
fn nested_json_patterns_can_use_different_row_local_names() {
    let source = common::cinch_corpus::source("pattern_field_names", "nested_json_patterns_can_use_different_row_local_names");
    assert_eq!(run_source(source).expect("compile nested JSON patterns"), 0);
}

#[test]
fn independent_evidence_field_names_can_differ_between_rows() {
    let source = common::cinch_corpus::source("pattern_field_names", "independent_evidence_field_names_can_differ_between_rows");
    assert_eq!(
        run_source(source).expect("retain dependent field substitutions"),
        0
    );
}

#[test]
fn fin_constructor_requires_the_exact_decided_bound() {
    for (decision, index) in [("3 < 9", "3"), ("3 > 10", "3"), ("3 < 10", "4")] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("pattern_field_names", "fin_constructor_requires_the_exact_decided_bound"), &[("_n_decision", &(decision).to_string()), ("_n_index", &(index).to_string())]);
        assert!(
            check_sources(&source, "mismatched-fin-bound").is_err(),
            "accepted {decision} as evidence for {index} < 10"
        );
    }
}

#[test]
fn fields_mentioned_by_later_fields_still_require_consistent_names() {
    let source = common::cinch_corpus::source("pattern_field_names", "fields_mentioned_by_later_fields_still_require_consistent_names");
    let error = match check_sources(source, "dependent-pattern-names") {
        Ok(_) => panic!("dependent field binders were silently mixed across rows"),
        Err(error) => error.to_string(),
    };
    assert!(
        error.contains("every row must bind the same names"),
        "{error}"
    );
}


#[test]
fn empty_data_and_refuted_index_columns_admit_empty_matches() {
    let cases = [
        (common::cinch_corpus::source("pattern_field_names", "empty_data_and_refuted_index_columns_admit_empty_matches"), true),
        (common::cinch_corpus::source("pattern_field_names", "empty_data_and_refuted_index_columns_admit_empty_matches_2"), true),
        (common::cinch_corpus::source("pattern_field_names", "empty_data_and_refuted_index_columns_admit_empty_matches_3"), false),
        (common::cinch_corpus::source("pattern_field_names", "empty_data_and_refuted_index_columns_admit_empty_matches_4"), false),
        (common::cinch_corpus::source("pattern_field_names", "empty_data_and_refuted_index_columns_admit_empty_matches_5"), false),
        (common::cinch_corpus::source("pattern_field_names", "empty_data_and_refuted_index_columns_admit_empty_matches_6"), false),
        (common::cinch_corpus::source("pattern_field_names", "empty_data_and_refuted_index_columns_admit_empty_matches_7"), false),
        (common::cinch_corpus::source("pattern_field_names", "empty_data_and_refuted_index_columns_admit_empty_matches_8"), false),
    ];
    for (body, valid) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("pattern_field_names", "empty_data_and_refuted_index_columns_admit_empty_matches_9"), &[("_n_body", &(body).to_string())]);
        let result = check_sources(&source, "empty-data-column.cinch");
        assert_eq!(result.is_ok(), valid, "{source}\n{result:?}");
        if valid {
            assert_eq!(run_source(&source).expect("compile empty data match"), 0);
        }
    }
}


#[test]
fn concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage() {
    let cases = [
        ("original nullary constructor lambda", common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_2"), true),
        ("constructor payload lambda", common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_3"), true),
        ("constructor lambda keeps later argument distinct", common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_4"), true),
        ("tuple lambda", common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_5"), true),
        ("unit lambda", common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_6"), true),
        ("complete bool matrix", common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_7"), true),
        ("list matrix", common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_8"), true),
        ("literal matrix", common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_9"), true),
        ("incomplete constructor matrix", common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_10"), false),
        ("incomplete bool matrix", common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_11"), false),
        ("different family at application", common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_12"), false),
        ("incompatible tuple rows", common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_13"), false),
    ];
    for (name, body, valid) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage_14"), &[("_n_body", &(body).to_string())]);
        let result = check_sources(&source, "inferred-pattern-shape.cinch");
        assert_eq!(result.is_ok(), valid, "{name}: {result:?}\n{source}");
    }
    let runtime = common::cinch_corpus::source("pattern_field_names", "concrete_lambda_patterns_infer_their_input_shape_and_keep_coverage");
    assert_eq!(run_source(runtime).expect("compile inferred lambda pattern shapes"), 0);
}
