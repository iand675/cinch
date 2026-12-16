//! Source Pi checking and actual term/index association, with runtime inputs.
mod common;
#[test]
fn source_dependent_functions_use_checked_argument_values() {
    let dir = common::project("source_pi", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/parse.cinch", include_str!("../../compiler/cinch/parse.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("cinch/infer.cinch", include_str!("../../compiler/cinch/infer.cinch")),
        ("cinch/nominal.cinch", include_str!("../../compiler/cinch/nominal.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourcePi.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "source-pi").expect("build source Pi checker");
    let nat = common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values");
    let int = common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_2");
    let cases = [
        ("nondependent named binder", "", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_3"), None),
        ("generic carrier avoids quantifier collision", "", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_4"), None),
        ("actual argument identity", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_5"), None),
        ("numeric application", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_6"), None),
        ("large numeric application", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_7"), None),
        ("hexadecimal mathematical literal", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_8"), None),
        ("integer negative argument", int, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_9"), None),
        ("lambda against Pi", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_49"), None),
        ("strict let literal beta", nat, "let-result: At 3\n  let-result = let index = (3: Nat) in make index", None),
        ("strict let outer argument alias", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_10"), None),
        ("strict let alias chain", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_11"), None),
        ("strict let mathematical beta", nat, "answer: At 3\n  answer = let index = ((1: Nat) + 2) in make index", None),
        ("strict let type annotation alias", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_12"), None),
        ("generic function-valued carrier", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_13"), common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_14"), None),
        ("generic Bool carrier", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_15"), common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_16"), None),
        ("opaque computation retains a private witness", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_17"), None),
        ("opaque dependent result projects to its carrier", "", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_18"), None),
        ("opaque effectful argument retains evaluation effects", "", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_19"), None),
        ("opaque argument cannot erase evaluation effects", "", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_20"), Some("effect")),
        ("carrier mismatch", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_21"), Some(common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_22"))),
        ("same name does not repair wrong identity", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_23"), Some(common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_24"))),
        ("strict let wrong constant", nat, "bad: At 4\n  bad = let index = (3: Nat) in make index", Some(common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_25"))),
        ("strict let cannot reflect unknown call", int, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_26"), Some(common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_27"))),
        ("Nat arithmetic retains its carrier", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_28"), None),
        ("Nat subtraction requires ordering evidence", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_29"), Some("ordering evidence")),
        ("symbolic addition is not conversion", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_30"), Some(common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_31"))),
        ("undefined subtraction in type", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_32"), Some("source index")),
        ("no unchecked symbolic subtraction", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_33"), Some("source index")),
        ("argument type is not an index value", nat, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_34"), Some(common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_35"))),
        (common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_36"), "", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_50"), Some("unknown type constructor")),
        // Runtime witnesses remain opaque: the private value cannot unify
        // with zero, including when unchecked evaluation is multiplied by zero.
        ("unknown calls cannot be reflected", int, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_37"), Some(common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_38"))),
        ("zero cannot erase a partial argument", int, common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_39"), Some(common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_40"))),
        ("dependent declaration kind cannot capture caller binder", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_41"), common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_42"), Some("binder-aware kind application")),
        ("implicit forall index has its actual runtime binding", "", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_43"), None),
        ("implicit index cannot invent an unrelated value", "", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_44"), Some("unknown name")),
        (common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_45"), "", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_46"), Some("unknown name")),
        ("proposition parameter has no runtime value", "", common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_47"), Some("unknown name")),
    ];
    for (name, prefix, body, refusal) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_pi", "source_dependent_functions_use_checked_argument_values_48"), &[("_n_prefix", &(prefix).to_string()), ("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-pi-report.txt");
        assert_eq!(output.status.code(), Some(if refusal.is_some() {4} else {0}), "case {name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        if let Some(message) = refusal { assert!(report.contains(message), "case {name} expected {message:?}: {report}"); }
    }
    common::cleanup(&dir);
}
