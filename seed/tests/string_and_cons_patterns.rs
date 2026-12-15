//! End-to-end tests for string literal patterns (`case s of "default" -> ...`)
//! and list `[]` / `:` cons expressions and patterns.

mod common;
use cinch::driver::Mode;

fn run_main(tag: &str, src: &str) -> i32 {
    let dir = common::project(tag, &[("Main.cinch", src)]);
    let code = common::drive(Mode::Run, &dir, "Main.cinch", None)
        .unwrap_or_else(|e| panic!("{tag}: compilation/run failed: {e}"));
    common::cleanup(&dir);
    code
}

fn check_err(tag: &str, src: &str) -> String {
    let dir = common::project(tag, &[("Main.cinch", src)]);
    let err = common::check(&dir, "Main.cinch").expect_err("expected check error");
    common::cleanup(&dir);
    err.to_string()
}

#[test]
fn string_literal_patterns_basic_nested_guarded_and_wide() {
    let src = common::cinch_corpus::source("string_and_cons_patterns", "string_literal_patterns_basic_nested_guarded_and_wide");
    assert_eq!(run_main("string_patterns", src), 0);
}

#[test]
fn string_pattern_requires_fallback() {
    let src = common::cinch_corpus::source("string_and_cons_patterns", "string_pattern_requires_fallback");
    let err = check_err("string_non_exhaustive", src);
    assert!(err.contains("non-exhaustive"), "expected non-exhaustive error, got: {err}");
}

#[test]
fn string_pattern_comparisons_do_not_materialize_byte_buffers() {
    let source = common::cinch_corpus::source("string_and_cons_patterns", "string_pattern_comparisons_do_not_materialize_byte_buffers");
    let llvm = common::source_frontend::emit_ir(source).unwrap();
    let definitions: Vec<_> = llvm
        .split("\ndefine ")
        .filter(|definition| definition.lines().next().is_some_and(|line| line.contains("classify")))
        .collect();
    assert!(!definitions.is_empty(), "classify was not emitted");
    for definition in definitions {
        let body = definition.split("\n}").next().unwrap();
        assert!(!body.contains("@cinch_bytes_from_data("), "literal materialized in:\n{body}");
    }
}

#[test]
fn list_cons_and_nil_expressions_and_patterns() {
    let src = common::cinch_corpus::source("string_and_cons_patterns", "list_cons_and_nil_expressions_and_patterns");
    assert_eq!(run_main("list_cons_patterns", src), 0);
}
