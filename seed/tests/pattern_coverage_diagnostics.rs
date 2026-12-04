mod common;

use common::source_frontend::{check_sources, run_source};

const NESTED: &str = r#"
module Main where
  data Inner where
    Leaf :: Inner
    Fork :: Inner
  data Outer where
    Wrap :: Inner -> Outer
    Stop :: Outer

  classify :: Outer -> Int
  classify value = case value of
    Wrap Leaf -> 1
    Stop -> 3
"#;

fn refusal(source: &str) -> String {
    let report = check_sources(source, "<coverage-path>").expect_err("missing pattern");
    assert!(report.contains("non-exhaustive patterns"), "{report}");
    report
}

#[test]
fn nested_constructor_refusal_names_the_outer_and_inner_decisions() {
    let report = refusal(NESTED);
    assert!(report.contains("constructor Wrap -> constructor Fork"), "{report}");
}

#[test]
fn equation_refusal_keeps_both_boolean_decisions() {
    let report = refusal("module Main where\n  choose :: Bool -> Bool -> Int\n  choose True _ = 1\n  choose False True = 2\n");
    assert!(report.contains("False -> False"), "{report}");
}

#[test]
fn a_guarded_constructor_row_still_leaves_the_nested_path_open() {
    let source = format!("{NESTED}    Wrap Fork | probe value -> 2\n  probe :: Outer -> Bool\n  probe value = False\n");
    let report = refusal(&source);
    assert!(report.contains("constructor Wrap -> constructor Fork"), "{report}");
    assert!(report.contains("unguarded row"), "{report}");
}

#[test]
fn a_single_missing_boolean_names_the_side_to_add() {
    let report = refusal("module Main where\n  choose :: Bool -> Int\n  choose True = 1\n");
    assert!(report.contains("False is not covered"), "{report}");
}

#[test]
fn adding_the_missing_constructor_makes_every_arm_runnable() {
    let source = format!(
        "{NESTED}    Wrap Fork -> 2\n  main :: Int\n  main = classify (Wrap Leaf) + classify (Wrap Fork) * 2 + classify Stop * 4\n"
    );
    assert_eq!(run_source(&source).expect("patched match must compile and run"), 17);
}
