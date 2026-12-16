//! Deeply nested programs, of the shapes generated code produces, compile
//! and run with no nesting limit and no stack overflow. Every recursive pass
//! grows its stack on demand (`seed/src/stack_growth.rs`), so each probe runs
//! on a 2 MiB thread, a quarter of the stack the CLI starts with: what passes
//! here is the stack growth, not the size of the starting stack.

mod common;

use common::source_frontend::run_source;

const STACK: usize = 2 << 20;

fn runs_on_a_small_stack(name: &'static str, source: String, expected: i32) {
    std::thread::Builder::new()
        .name(name.into())
        .stack_size(STACK)
        .spawn(move || match run_source(&source) {
            Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
            Err(e) => panic!("{name}: compilation failed: {e}"),
        })
        .expect("spawn the probe thread")
        .join()
        .unwrap_or_else(|_| panic!("{name}: the probe panicked or overflowed"));
}

#[test]
fn long_let_chain() {
    let levels = 1000;
    let body: String = (1..=levels).map(|i| format!("  let x{i} = x{} + 1 in\n", i - 1)).collect();
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("deep_nesting", "long_let_chain"), &[("_n_body", &(body).to_string()), ("_n_levels", &(levels).to_string()), ("_p0", &(levels - 1).to_string())]);
    runs_on_a_small_stack("let chain", source, 1);
}

#[test]
fn long_operator_chain() {
    let terms = 1000;
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("deep_nesting", "long_operator_chain"), &[("_p0", &(" + 1".repeat(terms)).to_string()), ("_p1", &(terms - 2).to_string())]);
    runs_on_a_small_stack("operator chain", source, 2);
}

#[test]
fn long_else_if_chain() {
    let arms = 300;
    let middle: String = (1..arms).map(|i| format!("  else if x == {i} then {}\n", i % 7)).collect();
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("deep_nesting", "long_else_if_chain"), &[("_n_middle", &(middle).to_string())]);
    runs_on_a_small_stack("else-if chain", source, 299 % 7);
}

#[test]
fn long_list_literal() {
    let items = 2000;
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("deep_nesting", "long_list_literal"), &[("_p0", &(vec!["1"; items].join(", ")).to_string()), ("_p1", &(items - 3).to_string())]);
    runs_on_a_small_stack("list literal", source, 3);
}

#[test]
fn deeply_nested_parentheses() {
    let depth = 2000;
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("deep_nesting", "deeply_nested_parentheses"), &[("_p0", &("(".repeat(depth)).to_string()), ("_p1", &(")".repeat(depth)).to_string())]);
    runs_on_a_small_stack("nested parentheses", source, 4);
}

#[test]
fn many_case_arms() {
    let arms = 1000;
    let body: String = (0..arms).map(|i| format!("  {i} -> {}\n", i % 5)).collect();
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("deep_nesting", "many_case_arms"), &[("_n_body", &(body).to_string())]);
    runs_on_a_small_stack("case arms", source, 998 % 5);
}
