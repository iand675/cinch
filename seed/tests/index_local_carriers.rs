//! Ordinary index annotations use checked lexical values and their carriers.
mod common;

use common::source_frontend::{check_sources, run_source};

fn source_src() -> &'static str {
    common::cinch_corpus::source("index_local_carriers", "source")
}

#[test]
fn ordinary_index_annotations_resolve_locals_and_check_their_carriers() {
    let program = source_src();
    assert_eq!(
        run_source(&program).unwrap(),
        42
    );
    let wrong = program
        .replace("(payload :: Int)", "(payload :: Bytes)")
        .replace(
            "main = use 7 (Tag 42)",
            "main = let buffer = bytes-new 1 in use buffer (Tag 42)",
        );
    let error = check_sources(&wrong, "wrong-ordinary-index-carrier.cinch")
        .err()
        .expect("ordinary index annotations must retain their argument's actual carrier")
        .to_string();
    assert!(error.contains("Int") && error.contains("Bytes"), "{error}");
}

#[test]
fn implicit_nominal_indices_pass_the_selected_constructor_to_the_worker() {
    let source = common::cinch_corpus::source("index_local_carriers", "implicit_nominal_indices_pass_the_selected_constructor_to_the_worker");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn implicit_string_length_indices_use_the_unicode_length_provider() {
    let source = common::cinch_corpus::source("index_local_carriers", "implicit_string_length_indices_use_the_unicode_length_provider");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn builtin_index_observations_pass_the_measured_value_to_the_worker() {
    let source = common::cinch_corpus::source("index_local_carriers", "builtin_index_observations_pass_the_measured_value_to_the_worker");
    assert_eq!(run_source(source).unwrap(), 42);
    for (from, to) in [("toNat value", "length value"), ("length value", "toNat value")] {
        let error = check_sources(&source.replace(from, to), "wrong-builtin-index-carrier.cinch")
            .expect_err("a builtin observation must check its operand carrier")
            .to_string();
        assert!(
            error.contains("Bytes") || error.contains("machine integer") || error.contains("U32"),
            "{error}"
        );
    }
}

#[test]
fn builtin_length_and_the_byte_length_primitive_stay_distinct_in_types() {
    let source = common::cinch_corpus::source("index_local_carriers", "builtin_length_and_the_byte_length_primitive_stay_distinct_in_types");
    check_sources(source, "opaque-length-index.cinch")
        .expect_err("two executable observations cannot silently convert between indexed types");
}
