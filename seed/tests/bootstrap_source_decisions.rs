//! Defining constructor contracts retain the source proof slot and zero payload.
mod common;

#[test]
fn source_decisions_preserve_predicates_and_check_authority() {
    let dir = common::project("source_decisions", &[
        ("cinch/parse.cinch", include_str!("../../compiler/cinch/parse.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/infer.cinch", include_str!("../../compiler/cinch/infer.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceDecisions.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "source-decisions").expect("build source constructor checker");
    let cases = [
        ("ambiguous conjunction branch", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority"), 0),
        ("ambiguous disjunction branch", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_2"), 0),
        ("total Nat subtraction", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_3"), 0),
        ("disjunction retains total Nat subtraction", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_4"), 0),
        ("Nat subtraction strict let", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_5"), 0),
        ("wrong short circuit branch does not order subtraction", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_6"), 4),
        ("no proof escape from disjunction", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_7"), 4),
        ("nonzero Int", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_8"), 0),
        ("numeric comparison", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_9"), 0),
        ("nonzero Nat", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_10"), 0),
        ("comparison machine byte", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_11"), 0),
        ("strict let alias", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_12"), 0),
        ("positive evidence remains proposition", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_13"), 0),
        ("constant truth", "choose: Dec True\n  choose = decide True", 0),
        ("constant falsehood", "choose: Dec False\n  choose = decide False", 0),
        ("logical negation", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_14"), 0),
        ("conjunction", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_15"), 0),
        ("disjunction", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_16"), 0),
        ("mathematical arithmetic", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_17"), 0),
        ("negative literal", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_18"), 0),
        ("large integer", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_19"), 0),
        ("negative evidence cannot prove positive", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_20"), 4),
        ("changed value cannot retain proof", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_43"), 4),
        ("changed comparison cannot retain proof", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_21"), 4),
        ("runtime Bool is not predicate syntax", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_22"), 4),
        ("opaque Prop needs procedure", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_23"), 4),
        ("proof reference is not procedure", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_24"), 4),
        ("first class decide is rejected", "choose = decide", 4),
        ("arbitrary predicate function", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_25"), 4),
        ("checked pure total source helper", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_26"), 0),
        ("checked two-argument Int helper", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_27"), 0),
        ("checked two-argument Nat helper", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_28"), 0),
        ("partial helper is not numeric", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_29"), 4),
        ("machine arithmetic cannot pretend mathematical", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_30"), 4),
        ("Nat subtraction requires ordering", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_31"), 4),
        ("proof cannot be runtime result", common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_32"), 4),
    ];
    for (name, body, expected) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_33"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let mutation = if name.starts_with("checked ") { "require-body-context" } else { "" };
        std::fs::write(dir.join("mutation.txt"), mutation).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-decisions-report.txt");
        assert_eq!(output.status.code(), Some(expected), "case {name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        if name == "opaque Prop needs procedure" {
            assert!(report.contains("predicate needs an executable checked decision procedure"), "{name}: {report}");
            assert!(!report.contains("bootstrap.resolve:"), "opaque propositions must resolve before their missing decision authority is refused: {report}");
        }
    }
    for (body, diagnostic) in [
        (common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_34"), "decision arithmetic needs checked mathematical semantics"),
        (common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_35"), "decision Nat subtraction needs checked ordering evidence"),
        (common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_36"), "decision calls need checked pure total body authority"),
    ] {
        std::fs::write(dir.join("source.cinch"), common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_37"), &[("_n_body", &(body).to_string())])).unwrap();
        std::fs::write(dir.join("mutation.txt"), "").unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-decisions-report.txt");
        assert_eq!(output.status.code(), Some(4), "expected {diagnostic}: {report}");
        assert!(report.contains(diagnostic), "expected {diagnostic}: {report}");
    }
    std::fs::write(dir.join("source.cinch"), common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_38")).unwrap();
    for field in ["name", "operation", "runtime_abi", "first_class", "predicate_kind", "scheme"] {
        std::fs::write(dir.join("mutation.txt"), field).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-decisions-report.txt");
        assert_eq!(output.status.code(), Some(4), "mutated {field}; project {}\n{report}", dir.display());
        assert!(report.contains("kernel predicate contract"), "mutated {field}: {report}");
    }
    std::fs::write(dir.join("source.cinch"), common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_39")).unwrap();
    for field in ["syntax-type", "constructor-type"] {
        std::fs::write(dir.join("mutation.txt"), field).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-decisions-report.txt");
        assert_eq!(output.status.code(), Some(4), "cached {field}; project {}\n{report}", dir.display());
        assert!(report.contains("cached kernel type disagrees"), "cached {field}: {report}");
    }
    for body in [common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_40"), common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_41")] {
        std::fs::write(dir.join("source.cinch"), common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_decisions", "source_decisions_preserve_predicates_and_check_authority_42"), &[("_n_body", &(body).to_string())])).unwrap();
        std::fs::write(dir.join("mutation.txt"), "ordinary").unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-decisions-report.txt");
        assert_eq!(output.status.code(), Some(0), "ordinary shadow; project {}\n{report}", dir.display());
    }
    common::cleanup(&dir);
}
