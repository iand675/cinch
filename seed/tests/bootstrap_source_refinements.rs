//! Refinement source is supplied after compilation; checked Core retains evidence.
mod common;

#[test]
fn source_refinements_check_actual_values_and_preserve_effects() {
    let dir = common::project("source_refinements", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceRefinements.cinch")),
    ]);
    let exe = common::build_refinement_checker(&dir, "source-refinements").expect("build the Cinch source refinement checker");
    let cases = [
        ("opaque cannot replace builtin Nat", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_2"), 4, "cannot redefine a builtin type"),
        ("opaque cannot replace builtin Scope", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_3"), 4, "cannot redefine a builtin type"),
        ("opaque abstract identity", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_4"), 0, ""),
        ("opaque carrier is not a literal", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_63"), 4, common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_5")),
        ("opaque carrier cannot justify empty case", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_6"), 4, "non-exhaustive"),
        ("opaque identities remain distinct", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_7"), 4, common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_8")),
        ("opaque application checks parameter kind", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_9"), 4, "kind"),
        ("opaque value parameter", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_10"), 0, ""),
        ("opaque higher kind parameter", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_11"), 0, ""),
        ("bare structural NonZero", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_64"), 0, ""),
        ("parenthesized structural NonZero", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_65"), 0, ""),
        ("bare structural NonZero signed", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_66"), 0, ""),
        ("bare NonZero cannot accept zero", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_67"), 4, "refinement predicate is not established"),
        ("bare NonZero does not capture argument", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_12"), 4, "refinement predicate is not established"),
        ("bare NonZero rejects Boolean carrier", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_68"), 4, "`NonZero` decides numeric values (`Nat`, `Int`, machine integers, `F32`, `F64`), not `Bool`"),
        ("certified refined argument dependent result", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_13"), 0, ""),
        ("certified argument witness survives result let", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_14"), 0, ""),
        ("certified argument result projects to carrier", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_15"), 0, ""),
        ("certified argument witness survives ordinary let", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_16"), 0, ""),
        ("certified argument cannot accept zero", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_17"), 4, "refinement predicate is not established"),
        ("certified argument retains call effect", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_18"), 0, ""),
        ("certified argument cannot erase call effect", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_19"), 4, "effect"),
        ("call result reversed bound", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_20"), 0, ""),
        ("call bound cannot strengthen from implementation", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_21"), 4, "does not flow to the target"),
        ("call bound cannot use another argument identity", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_22"), 4, "refinement predicate is not established"),
        ("effectful result weakening retains row", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_23"), 0, ""),
        ("effectful result weakening cannot erase row", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_24"), 4, "effect"),
        ("named refined parameter dependent result", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_25"), 0, ""),
        ("named refined parameter dependent call", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_26"), 0, ""),
        ("dependent arithmetic retains projection", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_27"), 0, ""),
        ("dependent refined argument cannot borrow another identity", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_69"), 4, "refinement predicate is not established"),
        ("mixed Nat Int contract", "keep: (n < i) => (n: Nat) -> (i: Int) -> { out: Int | out > n }\n  keep n i = i", 0, ""),
        ("mixed Nat Int contract cannot strengthen", "bad: (n <= i) => (n: Nat) -> (i: Int) -> { out: Int | out > n }\n  bad n i = i", 4, "refinement predicate is not established"),
        ("fixed integer comparison contract", "keep: (n > 0) => (n: I64) -> { out: I64 | out > 0 }\n  keep n = n", 0, ""),
        ("fixed integer needs evidence", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_28"), 4, "refinement predicate is not established"),
        ("fixed integer arithmetic needs result evidence", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_29"), 4, "refinement predicate is not established"),
        (common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_30"), "need: (n + 1 > n) => (n: I64) -> I64\n  need n = n\n  edge: I64\n  edge = need (9223372036854775807: I64)", 0, ""),
        (common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_31"), "need: (n + 1 <= n) => (n: I64) -> I64\n  need n = n\n  bad: I64\n  bad = need (9223372036854775807: I64)", 4, "precondition is not established"),
        ("generic result proof", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_32"), 0, ""),
        ("generic refined identity", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_33"), 0, ""),
        ("non-comparison point needs explicit projection", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_34"), 4, common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_35")),
        ("literal", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_70"), 0, ""),
        ("integer literal", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_71"), 0, ""),
        ("global preserves result", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_72"), 0, ""),
        ("global numeric projection", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_73"), 0, ""),
        ("positive successor", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_36"), 0, ""),
        ("branch evidence", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_37"), 0, ""),
        ("case branches", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_38"), 0, ""),
        ("guard evidence", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_39"), 0, ""),
        ("let within expected result", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_40"), 0, ""),
        ("local preserves refinement", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_41"), 0, ""),
        ("comparison weakening", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_42"), 0, ""),
        ("numeric parameter projection", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_43"), 0, ""),
        ("refined arithmetic", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_44"), 0, ""),
        ("refined comparison", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_45"), 0, ""),
        ("refined equality", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_46"), 0, ""),
        ("higher order result", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_74"), 0, ""),
        ("declared assumption", "keep: (n > 0) => (n: Nat) -> { r: Nat | r > 0 }\n  keep n = n", 0, ""),
        ("dependent result", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_47"), 0, ""),
        ("effectful caller retains row", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_48"), 0, ""),
        ("own operator gives no mathematical fact", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_49"), 4, "refinement predicate is not established"),
        // A defined nullary index stays bound to its global even when the result is positive.
        ("global name is not a result binder", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_75"), 4, "checked-call Main.zeroGlobal"),
        ("argument name is not a result binder", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_50"), 4, "refinement predicate is not established"),
        ("scalar annotation enters typed checking", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_76"), 0, ""),
        ("annotation cannot erase failure", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_77"), 4, "refinement predicate is not established"),
        ("ignored annotation stays strict", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_78"), 4, "refinement predicate is not established"),
        ("zero rejected", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_79"), 4, "refinement predicate is not established"),
        ("negative rejected", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_80"), 4, "refinement predicate is not established"),
        ("unproved parameter", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_51"), 4, "refinement predicate is not established"),
        ("bad branch", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_52"), 4, "refinement predicate is not established"),
        ("wrong identity", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_81"), 4, "refinement predicate is not established"),
        ("shadowed identity", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_53"), 4, "refinement predicate is not established"),
        ("branch cannot escape", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_54"), 4, "refinement predicate is not established"),
        ("unused false definition", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_82"), 4, "refinement predicate is not established"),
        ("strict argument", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_55"), 4, "refinement predicate is not established"),
        ("weak cannot strengthen", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_56"), 4, "refinement predicate is not established"),
        ("unproved float refinement rejected", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_57"), 4, "refinement predicate is not established"),
        ("ambiguous result names", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_83"), 4, "more than one unbound value name"),
        ("unknown call stays opaque", common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_84"), 4, "index application has no actual defining total body declaration"),
        (common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_58"), common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_59"), 4, "effect"),
    ];
    for (name, body, wanted, diagnostic) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_60"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "refinement-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "{name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        if wanted != 0 { assert!(report.contains(diagnostic) || (diagnostic == "refinement predicate is not established" && report.contains("does not flow to the target")), "{name}: expected {diagnostic}: {report}"); }
        else { assert!(report.is_empty(), "{name}: {report}"); }
    }
    // The monomorphic wrapper cannot be checked in a total-body retry that
    // omits its polymorphic callee. An independent body still proves its range.
    for (wrapper, upper, wanted) in [
        ("hidden n", 4, 0),
        ("hidden n", 9, 4),
        ("let temporary = hidden n in if n < 8 then temporary else 6", 4, 0),
        ("if n < 8 then hidden n else 6", 9, 4),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects"), &[("wrapper", &(wrapper).to_string()), ("upper", &(upper).to_string())]);
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "refinement-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "{source}\n{report}");
        if wanted == 0 {
            assert!(report.is_empty(), "{report}");
        } else {
            assert!(report.contains("undischarged refinement obligation"), "{report}");
        }
    }
    // The full closed kernel vocabulary must survive source checking. A
    // known label is still an effect: neither erasure nor a different label
    // can satisfy its caller's row, and unknown/unsaturated labels are refused.
    for effect in ["Diverge", "Blocking", "Global", "Fail", "Reentrant", "ThreadAffine"] {
        for (name, caller, wanted) in [
            ("propagated", format!("{{{effect}}}"), 0),
            ("erased", String::new(), 4),
            ("distinct", format!("{{{}}}", if effect == "Global" { "Blocking" } else { "Global" }), 4),
        ] {
            let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_61"), &[("_n_effect", &(effect).to_string()), ("_n_caller", &(caller).to_string())]);
            std::fs::write(dir.join("source.cinch"), &source).unwrap();
            let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
            let report = common::read_output(&dir, "refinement-report.txt");
            assert_eq!(output.status.code(), Some(wanted), "{effect} {name}: {source}\n{report}");
            if wanted == 0 { assert!(report.is_empty(), "{effect}: {report}"); }
            else { assert!(report.contains("effect"), "{effect} {name}: {report}"); }
        }
    }
    for label in ["Global Int"] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_refinements", "source_refinements_check_actual_values_and_preserve_effects_62"), &[("_n_label", &(label).to_string())]);
        std::fs::write(dir.join("source.cinch"), source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(output.status.code(), Some(4), "invalid effect {label}: {}", common::read_output(&dir, "refinement-report.txt"));
    }
    common::cleanup(&dir);
}
