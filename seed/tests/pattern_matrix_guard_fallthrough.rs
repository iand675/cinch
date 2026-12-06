//! Irrefutable leading rows must not wait for later rows' column decisions.
mod common;
use common::source_frontend::{check_sources, run_source};
use cinch::core::Core;

fn zero_results(body: &Core) -> usize {
    match body {
        Core::Int(value) => usize::from(*value == 0),
        Core::ConstBig { nat: false, digits } => usize::from(digits == "0"),
        Core::Let(_, _, value, rest) => zero_results(value) + zero_results(rest),
        Core::App(head, args) => zero_results(head) + args.iter().map(zero_results).sum::<usize>(),
        Core::If(test, yes, no) => zero_results(test) + zero_results(&yes.body) + zero_results(&no.body),
        Core::Case { scrut, alts } => zero_results(scrut) + alts.iter().map(|alt| zero_results(&alt.body)).sum::<usize>(),
        Core::Join { body, rest, .. } => zero_results(body) + zero_results(rest),
        Core::Jump { args, .. } => args.iter().map(zero_results).sum(),
        Core::Var(_) | Core::Global(..) | Core::Ctor(..) | Core::Prim(_) | Core::Bool(_) | Core::Unit => 0,
        other => panic!("unexpected Core in the Boolean matrix: {other:?}"),
    }
}

fn boolean_matrix(arity: usize) -> String {
    let names: Vec<_> = (0..arity).map(|i| format!("x{i}")).collect();
    let mut source = format!(
        "module Main where\n  choose :: {}Int\n  choose gate {} = case ({}) of\n",
        "Bool -> ".repeat(arity + 1), names.join(" "), names.join(", "),
    );
    for first in 0..arity {
        let pats: Vec<_> = (0..arity).map(|i| if i == first { "True" } else { "_" }).collect();
        source.push_str(&format!("    ({}) | gate -> {first}\n", pats.join(", ")));
    }
    source.push_str(&format!("    _ -> {arity}\n  main :: Int\n  main = 0\n"));
    source
}

#[test]
fn a_ready_guard_body_is_not_copied_into_later_column_combinations() {
    for arity in 2..=5 {
        let program = cinch::driver::check_sources(&boolean_matrix(arity), "<pattern-matrix>")
            .expect("the real source checker accepts a covered matrix");
        let choose = program.fns.iter().find(|f| f.id.0 == "Main.choose")
            .expect("the checked function is present");
        // Inspect actual Core, including mathematical integer literals rather
        // than mistaking them for the raw machine-word Int representation.
        // A nonzero count also makes the size regression non-vacuous.
        assert_eq!(zero_results(&choose.body), 1, "arity {arity}: first-row Core was duplicated");
    }
}

#[test]
fn first_row_guards_keep_priority_and_where_scope_before_fallthrough() {
    let source = r#"
module Main where
  score :: Bool -> Int -> Bool -> Int
  score True value _ | positive = answer
    where
      positive = value > 0
      answer = value + 10
  score _ 0 True = 99
  score _ value _ = value - 1
  main :: Int
  main = if score True 3 True == 13 && score True 3 False == 13 && score False 3 True == 2 && score True 0 True == 99 && score True 0 False == -1 && score True (-1) True == -2 then 0 else 1
"#;
    assert_eq!(run_source(source).expect("compile and run real guarded equations"), 0);
}

#[test]
fn guard_only_coverage_and_first_row_alias_escape_are_rejected() {
    let uncovered = "module Main where\n  choose :: Bool -> Int -> Bool -> Int\n  choose True n _ | n > 0 = n\n  choose _ 0 True = 0\n";
    let error = check_sources(uncovered, "<guard-coverage>").expect_err("guards do not cover the residual matrix");
    assert!(error.contains("non-exhaustive"), "{error}");
    let escaping = "module Main where\n  choose :: Bool -> Int -> Bool -> Int\n  choose True secret _ | secret > 0 = secret\n  choose _ 0 True = secret\n  choose _ n _ = n\n";
    let error = check_sources(escaping, "<guard-alias>").expect_err("a failed row does not export its pattern aliases");
    assert!(error.contains("secret"), "{error}");
}

#[test]
fn guard_refinement_is_available_only_on_its_success_path() {
    let prefix = "module Main where\n  previous :: using (n > 0) => (n :: Nat) -> Nat\n  previous n = n - 1\n  choose :: Bool -> Nat -> Bool -> Nat\n  choose True n _ | n > 0 = previous n\n";
    let valid = format!("{prefix}  choose _ 0 True = 0\n  choose _ n _ = n\n");
    check_sources(&valid, "<guard-refinement>").expect("the true guard establishes its row's precondition");
    let invalid = format!("{prefix}  choose _ n True = previous n\n  choose _ n _ = n\n");
    let error = check_sources(&invalid, "<guard-refinement-leak>").expect_err("failed guards do not establish positive preconditions");
    assert!(error.contains("n > 0") && error.contains("evidence"), "{error}");
}

#[test]
fn guard_fallthrough_preserves_linear_parameter_usage() {
    let valid = "module Main where\n  keep :: Bool -> Nat %1 -> Bool -> Nat\n  keep flag value gate = case (flag, gate) of\n    (True, _) | gate -> value\n    (_, True) -> value\n    (_, False) -> value\n";
    check_sources(valid, "<guard-owned>").expect("exclusive guard paths may each return the linear parameter once");
    let invalid = "module Main where\n  duplicate :: Bool -> Nat %1 -> Bool -> Nat\n  duplicate flag value gate = case (flag, gate) of\n    (True, _) | gate -> value + value\n    (_, True) -> value\n    (_, False) -> value\n";
    let error = check_sources(invalid, "<guard-owned-duplication>").expect_err("the successful guard path cannot use a linear parameter twice");
    assert!(error.contains("multiplicity %1") && error.contains("1 to 2 time"), "{error}");
}

#[test]
fn effectful_guards_keep_scrutinees_strict_once_and_run_only_after_a_match() {
    let source = r#"
module Main where
  write-false :: forall r. Mut r Nat -> Bool
  write-false cell = let written = refSet cell 1 in False
  pick :: forall r. Mut r Nat -> Bool -> Int
  pick cell flag = case (flag, copyOut cell) of
    (True, _) | write-false cell -> 0
    (_, 0) -> 1
    _ -> 2
  exercise :: forall r. Mut r Nat -> Int
  exercise cell = let first = pick cell False in let before = copyOut cell in let second = pick cell True in let after = copyOut cell in if first == 1 && before == 0 && second == 1 && after == 1 then 0 else 1
  main :: Int
  main = exercise (mutBorrow 0)
"#;
    assert_eq!(run_source(source).expect("compile and run an actual mutable guard"), 0);
}

#[test]
fn guarded_inner_case_survives_case_of_case_push() {
    let source = r#"
module Main where
  data Tag where
    A :: Int -> Tag
    B :: Tag
  loop :: Int -> Int -> Int
  loop n acc = if n <= 0 then acc else
    let t = if n == 3 then B else A n in
    let r = (case (case t of
              A k | k > 2 -> Some k
              _ -> None) of
              Some v -> v + 1
              None -> 0) in
    loop (n - 1) (acc + r)
  main :: Int
  main = if loop 10 0 == 56 then 0 else 1
"#;
    assert_eq!(run_source(source).expect("compile and run guarded case-of-case"), 0);
}
