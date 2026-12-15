//! Token captures inside a declaration quote retain its owned namespaces.
mod common;
use common::source_frontend::{check_sources, run_source};

fn owned_src() -> &'static str {
    common::cinch_corpus::source("syntax_quoted_macro_scope", "owned")
}

#[test]
fn quoted_macro_arguments_keep_owned_values_constructors_and_annotation_types() {
    assert_eq!(run_source(owned_src()).unwrap(), 42);
    let direct_constructor = owned_src().replace("maker 42 :: Local", "Constructor 42 :: Local");
    assert_eq!(run_source(&direct_constructor).unwrap(), 42);
}

#[test]
fn an_existing_caller_capture_does_not_acquire_a_quoted_sibling_by_spelling() {
    let source = common::cinch_corpus::source("syntax_quoted_macro_scope", "an_existing_caller_capture_does_not_acquire_a_quoted_sibling_by_spelling");
    let error = check_sources(source, "quoted-macro-scope.cinch")
        .err().expect("the original caller Bool must remain Bool").to_string();
    assert!(error.contains("Bool") && error.contains("Int"), "{error}");
}
