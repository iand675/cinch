//! Real emitted contracts are consumed by the compiled Cinch frontend.
mod common;
use cinch::interface::Iface;
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch { '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)), c => out.push(c) }
    }
    out.push('"'); out
}


#[test]
fn imported_conditions_use_actual_caller_arguments() {
    let source = common::project("condition_source", &[
        ("A.cinch", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments")),
        ("Facade.cinch", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_17")),
        ("Main.cinch", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_2")),
    ]);
    common::check_library_fixture_native(&source, "Main.cinch").expect("emit portable preconditions");
    let dir = common::project("condition_consumer", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.ImportedPreconditions.cinch")),
    ]);
    let mut rows = Vec::new();
    for file in std::fs::read_dir(source.join("build")).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|s| s == "cinchif") {
            let iface = Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            if iface.module != "Main" {
                rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
            }
        }
    }
    rows.sort();
    std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
    let exe = common::build_executable(&dir, "Main.cinch", "imported-preconditions").expect("build imported precondition consumer");
    let cases = [
        ("literal", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_18"), 0),
        ("branch", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_3"), 0),
        ("forwarded condition", "safe: (x > 0) => (x: Nat) -> Nat\n  safe actual = previous actual", 0),
        ("two arguments", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_19"), 0),
        ("partial application", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_20"), 0),
        ("mixed contexts", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_4"), 0),
        ("mixed contexts reject bad condition", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_5"), 4),
        ("rejected literal", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_21"), 4),
        ("ignored result", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_22"), 4),
        ("wrong argument", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_23"), 4),
        ("shadowed argument", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_6"), 4),
        ("reversed arguments", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_24"), 4),
        ("addition argument", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_7"), 0),
        ("addition guard", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_8"), 0),
        ("multiplication argument", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_9"), 0),
        ("insufficient arithmetic guard", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_10"), 4),
        ("integer subtraction argument", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_11"), 0),
        ("unsafe integer subtraction argument", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_12"), 4),
        ("shadowed comparison", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_13"), 4),
        ("lexical ordering dictionary is opaque", common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_14"), 4),
    ];
    for (name, body, wanted) in cases {
        let input = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_15"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &input).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "imported-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "{name}: {input}\n{report}\n{}", String::from_utf8_lossy(&output.stderr));
        if wanted == 4 { assert!(report.contains("precondition is not established"), "{name}: {report}"); }
    }
    // Imported method facts require the same checked body declarations in
    // the independent Core pass. Dropping that context must still refuse
    // the branch certificate; restoring it must accept the unchanged input.
    let branch = common::cinch_corpus::source("bootstrap_imported_preconditions", "imported_conditions_use_actual_caller_arguments_16");
    std::fs::write(dir.join("source.cinch"), branch).unwrap();
    for (mode, wanted) in [("drop", 94), ("", 0)] {
        std::fs::write(dir.join("body-context-mode.txt"), mode).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "imported-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "actual imported method context {mode:?}: {report}\n{}", String::from_utf8_lossy(&output.stderr));
        if wanted == 94 { assert!(report.contains("lost its Core evidence")); }
    }
    common::cleanup(&source); common::cleanup(&dir);
}
