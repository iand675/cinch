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
    let source = format!("main: Int\nmain =\n  let x0 = 0 in\n{body}  x{levels} - {}\n", levels - 1);
    runs_on_a_small_stack("let chain", source, 1);
}

#[test]
fn long_operator_chain() {
    let terms = 1000;
    let source = format!("main: Int\nmain = 0{} - {}\n", " + 1".repeat(terms), terms - 2);
    runs_on_a_small_stack("operator chain", source, 2);
}

#[test]
fn long_else_if_chain() {
    let arms = 300;
    let middle: String = (1..arms).map(|i| format!("  else if x == {i} then {}\n", i % 7)).collect();
    let source = format!(
        "main: Int\nmain = pick 299\n\npick: Int -> Int\npick x =\n  if x == 0 then 0\n{middle}  else 9\n"
    );
    runs_on_a_small_stack("else-if chain", source, 299 % 7);
}

#[test]
fn long_list_literal() {
    let items = 2000;
    let source = format!(
        "main: Int\nmain = length [{}] - {}\n",
        vec!["1"; items].join(", "),
        items - 3
    );
    runs_on_a_small_stack("list literal", source, 3);
}

#[test]
fn deeply_nested_parentheses() {
    let depth = 2000;
    let source = format!("main: Int\nmain = {}4{}\n", "(".repeat(depth), ")".repeat(depth));
    runs_on_a_small_stack("nested parentheses", source, 4);
}

#[test]
fn many_case_arms() {
    let arms = 1000;
    let body: String = (0..arms).map(|i| format!("  {i} -> {}\n", i % 5)).collect();
    let source = format!("main: Int\nmain = pick 998\n\npick: Int -> Int\npick x = case x of\n{body}  _ -> 9\n");
    runs_on_a_small_stack("case arms", source, 998 % 5);
}
