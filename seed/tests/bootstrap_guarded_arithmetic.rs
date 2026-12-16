//! Scoped source evidence, retained certificates, and independent Core checks.
mod common;

#[test]
fn guarded_nat_subtraction_uses_actual_branch_facts() {
    let dir = common::project("guarded_arithmetic", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.GuardedArithmetic.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "guarded-arithmetic").expect("build the Cinch guarded-arithmetic checker");
    let cases = [
        ("positive branch", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts"), false),
        ("negative branch", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_2"), false),
        ("two actual arguments", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_21"), false),
        ("opposite comparison", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_22"), false),
        ("nested conditions", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_23"), false),
        ("Nat domain fact", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_3"), false),
        ("reflexive difference", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_4"), false),
        ("constant arithmetic", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_24"), false),
        ("nested certificates", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_5"), false),
        ("short circuit conjunction", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_6"), false),
        ("short circuit disjunction", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_7"), false),
        ("local equality fact", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_8"), false),
        ("later inference adds a Nat domain fact", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_9"), false),
        ("case guard", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_10"), false),
        ("equality condition", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_11"), false),
        ("large mathematical bound", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_12"), false),
        ("unreachable branch", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_25"), false),
        ("unguarded subtraction", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_13"), true),
        ("insufficient bound", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_14"), true),
        ("wrong branch", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_15"), true),
        ("different argument identity", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_26"), true),
        ("shadowed argument identity", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_16"), true),
        ("branch fact cannot escape let", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_17"), true),
        ("guard fact cannot escape its alternative", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_18"), true),
        ("unknown predicate call", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_19"), true),
        ("negative constant result", common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_27"), true),
    ];
    for (name, body, refused) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_guarded_arithmetic", "guarded_nat_subtraction_uses_actual_branch_facts_20"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "guarded-report.txt");
        assert_eq!(output.status.code(), Some(if refused {4} else {0}), "{name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        if refused { assert!(report.contains("ordering evidence"), "{name}: {report}"); }
    }
    common::cleanup(&dir);
}
