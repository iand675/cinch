//! Defining constructor contracts retain the source proof slot and zero payload.
mod common;

#[test]
fn decision_constructors_check_erasure_metadata_and_source_evidence() {
    let dir = common::project("source_constructors", &[
        ("cinch/parse.cinch", include_str!("../../compiler/cinch/parse.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/infer.cinch", include_str!("../../compiler/cinch/infer.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceConstructors.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "source-constructors").expect("build source constructor checker");
    let yes = common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence");
    let cases = [
        ("inferred coverage single constructor in checked case", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_2"), true),
        ("inferred coverage single constructor in inferred case", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_3"), true),
        ("inferred coverage both constructors", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_4"), true),
        ("inferred coverage missing feasible constructor", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_5"), false),
        ("inferred coverage nested tuple and constructor", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_6"), true),
        ("inferred coverage guard does not cover", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_7"), false),
        ("inferred coverage constructor family mismatch", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_8"), false),
        ("inferred coverage rigid index keeps other constructor", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_9"), false),
        ("projection scope infers a unique visible declaring record", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_10"), true),
        ("projection scope retains the original ambiguous lambda refusal", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_11"), false),
        ("projection scope accepts an annotated receiver among identical labels", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_12"), true),
        ("projection scope does not invent a record for a rigid generic receiver", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_13"), false),
        ("projection scope ignores a private unselected record with the same label", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_14"), true),
        ("projection scope admits an explicitly selected record alias", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_15"), true),
        ("projection scope cannot infer a record omitted by selective import", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_16"), false),
        ("projection scope preserves a known receiver without importing its type", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_17"), true),
        ("indexed coverage eliminates the different closed index", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_18"), true),
        ("indexed coverage selects the second closed index", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_19"), true),
        ("indexed coverage proves an empty closed index", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_20"), true),
        ("indexed coverage does not drop a feasible alternative", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_21"), false),
        ("indexed coverage does not treat a symbolic mismatch as impossible", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_22"), false),
        ("indexed coverage respects normalized closed arithmetic", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_23"), true),

        ("record declared Nat field controls literal carrier", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_24"), true),
        ("record expected generic result controls literal carrier", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_25"), true),
        ("record unsigned narrow field permits its upper bound", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_26"), true),
        ("record unsigned narrow field rejects overflow", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_27"), false),
        ("record Nat field rejects a negative literal", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_28"), false),
        ("record nested Nat initializer retains field type", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_29"), true),
        ("record function initializer receives its declared domain and result", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_30"), true),
        ("constructor result keeps ordinary type parameters", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_31"), true),
        ("constructor result cannot fix a type parameter", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_32"), false),
        ("constructor result cannot permute type parameters", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_33"), false),
        ("constructor result keeps proposition parameters", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_34"), true),
        ("constructor result cannot fix a proposition parameter", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_35"), false),

        ("record declaration retains generic fields", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_36"), true),
        ("record construction follows labels rather than initializer order", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_37"), true),
        ("record generic field projection", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_38"), true),
        ("record incomplete pattern is rejected", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_39"), false),
        ("record explicit wildcard discards owned field", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_40"), true),
        ("record nested construction and patterns", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_41"), true),
        ("record field names are selected by receiver type", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_42"), true),
        ("record function field", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_43"), true),
        ("record missing construction field", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_44"), false),
        ("record duplicate construction field", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_45"), false),
        ("record unknown construction field", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_46"), false),
        ("record duplicate declaration field", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_47"), false),
        ("record wrong field type", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_48"), false),
        ("record projection keeps its actual field type", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_49"), false),
        ("record unknown projection", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_50"), false),
        ("record unknown pattern field", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_51"), false),
        ("record duplicate pattern field", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_52"), false),
        ("nullary constructor does not capture following field", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_53"), true),
        ("two adjacent nullary constructor fields", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_54"), true),
        ("nested fields require parentheses", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_55"), false),
        ("equation constructor parameter does not capture next argument", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_56"), true),
        ("lambda constructor parameter does not capture next argument", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_57"), true),
        ("existential constructor declaration", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_58"), true),
        ("existential constructor introduction", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_59"), true),
        ("family and constructor binders retain distinct kinds", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_60"), true),
        ("constructor result distinguishes enum indices", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_61"), true),
        ("constructor result cannot substitute another enum index", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_62"), false),
        ("fixed indexed constructor result", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_63"), true),
        ("computed indexed constructor result", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_64"), true),
        ("constructor cannot return another family", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_65"), false),
        ("constructor result must be saturated", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_66"), false),
        ("constructor index kind remains checked", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_67"), false),
        ("hidden constructor payload cannot escape as Int", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_68"), false),
        ("hidden constructor payload cannot escape as Bool", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_69"), false),
        ("positive proof constructor", yes, true),
        ("negative proof constructor", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_70"), true),
        ("both decision alternatives", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_71"), true),
        ("vacuous assumption remains scoped", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_72"), true),
        ("ordinary source constructor may share spelling", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_73"), true),
        ("literal cannot be positive evidence", "bad: Dec False\n  bad = Yes 1", false),
        ("positive evidence is not negative evidence", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_74"), false),
        ("negative evidence is not positive evidence", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_75"), false),
        ("different propositions remain distinct", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_76"), false),
        ("decision must cover both alternatives", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_77"), false),
        ("evidence cannot be inspected", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_78"), false),
        ("proof binder is not a runtime result", common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_79"), false),
    ];
    for (name, body, accepted) in cases {
        let source = if body.starts_with("module ") { body.to_string() } else { common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_80"), &[("_n_body", &(body).to_string())]) };
        if name.starts_with("inferred coverage ") || name.starts_with("record ") || name.starts_with("constructor result ") || name.starts_with("indexed coverage ") || name.starts_with("projection scope ") {
            let oracle = cinch::driver::check_sources(&source, "native-record-source-oracle.cinch");
            assert_eq!(oracle.is_ok(), accepted, "Native record oracle: {name}\n{oracle:?}");
        }
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        std::fs::write(dir.join("mutation.txt"), "").unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-constructors-report.txt");
        assert_eq!(output.status.code(), Some(if accepted {0} else {4}), "case {name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
    }
    let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_constructors", "decision_constructors_check_erasure_metadata_and_source_evidence_81"), &[("_n_yes", &(yes).to_string())]);
    std::fs::write(dir.join("source.cinch"), &source).unwrap();
    for field in ["name", "family", "parameter_kind", "runtime_abi", "tag", "arity", "runtime_arity", "scheme", "erased"] {
        std::fs::write(dir.join("mutation.txt"), field).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-constructors-report.txt");
        assert_eq!(output.status.code(), Some(4), "mutated {field}; project {}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        assert!(report.contains("kernel proof/erasure contract"), "mutated {field}: {report}");
    }
    common::cleanup(&dir);
}
