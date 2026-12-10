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
        ("projected scalar is not callable", "type Positive = { n: Int | n > 0 }\n  project: Positive -> Int\n  project n = unrefine n 42", 4, ""),
        ("projection under ordinary closure", "type Positive = { n: Int | n > 0 }\n  project: Unit -> Positive -> Int\n  project unit = \\n -> unrefine n", 0, ""),
        ("vacuous named predicate is refused", "type Callable = { f: Int -> Int | True }\n  project: Callable -> Int\n  project f = unrefine f 42", 4, "predicate must mention its binder"),
        ("named comparison", "type Positive = { n: Int | n > 0 }\n  project: Positive -> Int\n  project n = unrefine n", 0, ""),
        ("Nat carrier", "type Positive = { n: Nat | n > 0 }\n  project: Positive -> Nat\n  project n = unrefine n", 0, ""),
        ("strict let", "type Positive = { n: Int | n > 0 }\n  project: Positive -> Int\n  project n = let alias = n in unrefine alias", 0, ""),
        ("wrong result carrier", "type Positive = { n: Nat | n > 0 }\n  project: Positive -> Bool\n  project n = unrefine n", 4, ""),
        ("plain input", "project: Int -> Int\n  project n = unrefine n", 4, "unrefine projects a refinement"),
        ("plain collection", "data Collection a\n    | EmptyCollection: Collection a\n  project: Collection Int -> Collection Int\n  project n = unrefine n", 4, "unrefine projects a refinement"),
        ("missing argument", "project: Int -> Int\n  project = unrefine", 4, "not a first-class function"),
    ];
    for (name, body, expected, diagnostic) in cases {
        std::fs::write(dir.join("source.cinch"), format!("{body}\nmain: Int\nmain = 0\n")).unwrap();
        std::fs::write(dir.join("mutation.txt"), "").unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-projection-report.txt");
        assert_eq!(output.status.code(), Some(expected), "{name}; project {}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        assert!(report.contains(diagnostic), "{name}: {report}");
        assert!(!report.contains("bootstrap.resolve:"), "projection must resolve before checking its carrier: {report}");
    }
    let valid = "type Positive = { n: Int | n > 0 }\nproject: Positive -> Int\nproject n = unrefine n\nmain: Int\nmain = 0\n";
    for field in ["name", "operation", "runtime_abi", "first_class", "arity", "variadic"] {
        std::fs::write(dir.join("source.cinch"), valid).unwrap();
        std::fs::write(dir.join("mutation.txt"), field).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-projection-report.txt");
        assert_eq!(output.status.code(), Some(4), "mutated {field}: {report}");
        assert!(report.contains("kernel contract"), "mutated {field}: {report}");
    }
    for body in ["unrefine: Int -> Int\n  unrefine n = n\n  project: Int -> Int\n  project n = unrefine n", "project: (Int -> Int) -> Int\n  project unrefine = unrefine 7"] {
        std::fs::write(dir.join("source.cinch"), format!("{body}\nmain: Int\nmain = 0\n")).unwrap();
        std::fs::write(dir.join("mutation.txt"), "ordinary").unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "ordinary name must retain ordinary function behavior: {}", common::read_output(&dir, "source-projection-report.txt"));
    }
}
