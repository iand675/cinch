//! Compile the Cinch checker once, then change its source input between runs.
mod common;

#[test]
fn source_effects_and_lexical_io_capabilities_are_checked_in_cinch() {
    let dir = common::project("source_effects", &[
        ("Cinch.Ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("Cinch.Report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("Cinch.Check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("Cinch.Resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("Cinch.Inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Cinch.Builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("Cinch.Contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("Cinch.Load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("Cinch.Interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.Effects.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "source-effects").expect("build Cinch source effect checker");
    let cases = [
        ("propagate", "pass: forall r. ( [IO r] Unit) -> [IO r] Unit\n  pass f = f", None),
        ("capture", "capture: forall r. ( [IO r] Unit) -> ( [IO r] Unit)\n  capture f = \\x -> f x", None),
        ("given", "write: forall r. Bytes -> [IO r] Unit\n  write bytes = ioWrite bytes", None),
        ("with", "write: forall r. Io r -> Bytes -> [IO r] Unit\n  write cap bytes = with (io = cap) in ioWrite bytes", None),
        ("fresh", "write: forall r. Bytes -> [IO r] Unit\n  write bytes = ioWrite bytes", None),
        ("implicit-row-region", "write: Bytes -> [IO r] Unit\n  write bytes = ioWrite bytes", None),
        ("pure-body", "bad: forall r. ( [IO r] Unit) -> Unit -> Unit\n  bad f x = f x", Some("performed effects exceed")),
        ("pure-callback", "bad: forall r. ( [IO r] Unit) -> (Unit -> Unit)\n  bad f = \\x -> f x", Some("performed effects exceed")),
        ("missing-provider", "bad: forall r. Bytes -> [IO r] Unit\n  bad bytes = ioWrite bytes", Some("capability in scope")),
        ("wrong-region", "bad: forall r s. Bytes -> [IO s] Unit\n  bad bytes = ioWrite bytes", Some("capability in scope")),
        ("with-does-not-mask", "bad: forall r. Io r -> Bytes -> Unit\n  bad cap bytes = with (io = cap) in ioWrite bytes", Some("performed effects exceed")),
        ("scope-does-not-leak", "bad: forall r. Io r -> Bytes -> [IO r] Unit\n  bad cap bytes = let ignored = with (io = cap) in () in ioWrite bytes", Some("capability in scope")),
        ("fresh-closure-escapes", "bad: Unit -> Unit\n  bad x = let escaped = \\bytes -> ioWrite bytes in ()", Some("fresh capability region escapes")),
        ("wrong-region-kind", "bad: forall (r: Type). [IO r] Unit\n  bad = x", Some("must have kind Region")),
        ("capability-is-not-a-region", "bad: forall (r: Region). r -> r\n  bad x = x", Some("must have kind Type")),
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
