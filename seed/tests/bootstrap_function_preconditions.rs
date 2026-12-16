//! Function preconditions stay attached until checked at each call.
mod common;

#[test]
fn function_preconditions_use_actual_arguments_and_cannot_be_ignored() {
    let dir = common::project("function_preconditions", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.FunctionPreconditions.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "function-preconditions").expect("build the Cinch function precondition checker");
    let cases = [
        ("partial Boolean right conjunction proves subtraction", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_24"), 0),
        ("partial Boolean left conjunction retains subtraction", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_25"), 0),
        ("partial Boolean right disjunction false proves subtraction", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_26"), 0),
        ("partial Boolean nested conjunction proves call", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_27"), 0),
        ("partial Boolean false conjunction cannot prove subtraction", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_28"), 4),
        ("partial Boolean true disjunction cannot prove subtraction", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_29"), 4),
        ("partial Boolean right fact keeps actual identities", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_30"), 4),
        ("partial Boolean fact cannot escape its branch", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_31"), 4),
        ("partial Boolean nested disjunction false proves call", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_32"), 0),
        ("declared assumption", "pred: (n > 0) => (n: Nat) -> Nat\n  pred actual = actual - 1", 0),
        ("proved literal", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored"), 0),
        ("proved branch", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_2"), 0),
        ("callee argument name differs", "pred: (n > 0) => (n: Nat) -> Nat\n  pred actual = actual - 1\n  safe: (i > 0) => (i: Nat) -> Nat\n  safe value = pred value", 0),
        ("two arguments", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_33"), 0),
        ("partial application", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_34"), 0),
        ("conjunction", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_35"), 0),
        ("conditional lambda", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_36"), 0),
        ("false unused definition", "never: (False) => Nat\n  never = (0: Nat) - 1", 0),
        ("true nullary contract", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_37"), 0),
        ("higher order preserves contract", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_3"), 0),
        ("higher order rejects bad call", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_4"), 4),
        ("recursive contract", "count: (n > 0) => (n: Nat) -> Nat\n  count actual = if actual > 1 then count (actual - 1) else 0", 0),
        ("unsafe recursive contract", "count: (n > 0) => (n: Nat) -> Nat\n  count actual = count (actual - 1)", 4),
        ("disjunction", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_5"), 0),
        ("conditional effect arrow", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_6"), 0),
        ("zero argument", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_7"), 4),
        ("ignored result", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_8"), 4),
        ("wrong identity", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_9"), 4),
        ("shadowed identity", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_10"), 4),
        ("missing precondition", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_11"), 4),
        ("false forced", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_38"), 4),
        ("false ignored", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_39"), 4),
        ("partial bad application", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_40"), 4),
        ("guard cannot escape", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_12"), 4),
    ];
    for (name, body, wanted) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_13"), &[("_n_body", &(body).to_string())]);
        if name.starts_with("partial Boolean ") {
            let oracle = cinch::driver::check_sources(&source, "partial-boolean-branch-oracle.cinch");
            assert_eq!(oracle.is_ok(), wanted == 0, "Native partial Boolean oracle: {name}\n{oracle:?}");
        }
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "signature-type-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "{name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        if wanted == 4 {
            let expected = if name == "missing precondition" || matches!(name, "partial Boolean false conjunction cannot prove subtraction" | "partial Boolean true disjunction cannot prove subtraction") { "ordering evidence" } else { "precondition is not established" };
            assert!(report.contains(expected), "{name}: {report}");
        }
    }
    // These source forms are independently accepted/refused by Native;
    // qualified contexts must not turn erased evidence into runtime data.
    for (name, body, wanted, diagnostic) in [
        ("unnamed effectful False domain", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_14"), 0, None),
        ("named effectful False domain", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_15"), 0, None),
        ("generic effectful proof domain", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_16"), 0, None),
        ("logical context retains proof", "use: (True) => True -> Dec True\n  use h = Yes h", 0, None),
        ("numeric context across erased argument", "use: (n > 0) => (n: Nat) -> True -> Nat\n  use n h = n - 1", 0, None),
        ("erased argument cannot discharge numeric context", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_17"), 4, Some("precondition")),
        ("erased call retains IO", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_18"), 4, Some("effect")),
        ("runtime integer cannot become qualified proof", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_19"), 4, None),
        ("unrelated qualified proof cannot prove False", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_20"), 4, None),
        ("erased binder cannot become numeric index", "bad: (h > 0) => (h: True) -> Nat\n  bad h = 0", 4, None),
        ("ordinary Boolean stays runtime data", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_21"), 0, None),
        ("ordinary Boolean cannot become qualified proof", common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_22"), 4, None),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_function_preconditions", "function_preconditions_use_actual_arguments_and_cannot_be_ignored_23"), &[("_n_body", &(body).to_string())]);
        let oracle = cinch::driver::check_sources(&source, "qualified-proof-arrow-oracle.cinch");
        assert_eq!(oracle.is_ok(), wanted == 0, "Native oracle {name}: {oracle:?}");
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "signature-type-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "{name}; {source}\n{report}\n{}", String::from_utf8_lossy(&output.stderr));
        if let Some(message) = diagnostic { assert!(report.contains(message), "{name}: {report}"); }
        println!("qualified proof source case passed: {name}");
    }
    common::cleanup(&dir);
}
