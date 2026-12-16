//! Defining constructor contracts retain the source proof slot and zero payload.
mod common;

#[test]
fn source_projection_preserves_carriers_and_kernel_authority() {
    let dir = common::project("source_projection", &[
        ("cinch/parse.cinch", include_str!("../../compiler/cinch/parse.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/infer.cinch", include_str!("../../compiler/cinch/infer.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceProjection.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "source-projection").expect("build source constructor checker");
    let cases = [
        ("projected scalar is not callable", common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority"), 4, ""),
        ("projection under ordinary closure", common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_2"), 0, ""),
        ("vacuous named predicate is refused", common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_3"), 4, "predicate must mention its binder"),
        ("named comparison", common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_4"), 0, ""),
        ("Nat carrier", common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_5"), 0, ""),
        ("strict let", common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_6"), 0, ""),
        ("wrong result carrier", common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_7"), 4, ""),
        ("plain input", common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_8"), 4, "unrefine projects a refinement"),
        ("plain collection", common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_9"), 4, "unrefine projects a refinement"),
        ("missing argument", common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_15"), 4, "not a first-class function"),
    ];
    for (name, body, expected, diagnostic) in cases {
        std::fs::write(dir.join("source.cinch"), common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_10"), &[("_n_body", &(body).to_string())])).unwrap();
        std::fs::write(dir.join("mutation.txt"), "").unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-projection-report.txt");
        assert_eq!(output.status.code(), Some(expected), "{name}; project {}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        assert!(report.contains(diagnostic), "{name}: {report}");
        assert!(!report.contains("bootstrap.resolve:"), "projection must resolve before checking its carrier: {report}");
    }
    let valid = common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_11");
    for field in ["name", "operation", "runtime_abi", "first_class", "arity", "variadic"] {
        std::fs::write(dir.join("source.cinch"), valid).unwrap();
        std::fs::write(dir.join("mutation.txt"), field).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-projection-report.txt");
        assert_eq!(output.status.code(), Some(4), "mutated {field}: {report}");
        assert!(report.contains("kernel contract"), "mutated {field}: {report}");
    }
    for body in [common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_12"), common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_13")] {
        std::fs::write(dir.join("source.cinch"), common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_projection", "source_projection_preserves_carriers_and_kernel_authority_14"), &[("_n_body", &(body).to_string())])).unwrap();
        std::fs::write(dir.join("mutation.txt"), "ordinary").unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "ordinary name must retain ordinary function behavior: {}", common::read_output(&dir, "source-projection-report.txt"));
    }
}
