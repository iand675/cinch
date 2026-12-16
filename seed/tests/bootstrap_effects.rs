//! Compile the Cinch checker once, then change its source input between runs.
mod common;

#[test]
fn source_effects_and_lexical_io_capabilities_are_checked_in_cinch() {
    let dir = common::project("source_effects", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.Effects.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "source-effects").expect("build Cinch source effect checker");
    let cases = [
        ("propagate", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch"), None),
        ("capture", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_2"), None),
        ("given", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_3"), None),
        ("with", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_4"), None),
        ("fresh", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_5"), None),
        ("implicit-row-region", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_6"), None),
        ("pure-body", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_7"), Some("performed effects exceed")),
        ("pure-callback", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_8"), Some("performed effects exceed")),
        ("missing-provider", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_9"), Some("capability in scope")),
        ("wrong-region", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_10"), Some("capability in scope")),
        ("with-does-not-mask", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_11"), Some("performed effects exceed")),
        ("scope-does-not-leak", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_12"), Some("capability in scope")),
        ("fresh-closure-escapes", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_13"), Some("fresh capability region escapes")),
        ("wrong-region-kind", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_14"), Some("must have kind Region")),
        ("capability-is-not-a-region", common::cinch_corpus::source("bootstrap_effects", "source_effects_and_lexical_io_capabilities_are_checked_in_cinch_15"), Some("must have kind Type")),
    ];
    for (name, body, expected) in cases {
        std::fs::write(dir.join("source.cinch"), format!("{body}\n")).unwrap();
        let out = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "effects-report.txt");
        assert_eq!(out.status.code(), Some(if expected.is_some() {4} else {0}), "case {name}; project {}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&out.stderr));
        if let Some(message) = expected {
            assert!(report.contains(message), "case {name} expected {message:?}; project {}\n{report}", dir.display());
        }
    }
    common::cleanup(&dir);
}
