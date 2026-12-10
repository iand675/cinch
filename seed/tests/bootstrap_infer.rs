//! Pure polymorphism is checked by the Cinch elaborator, not the seed.
mod common;

#[test]
fn schemes_constructor_instantiation_and_scope_facts_are_checked_in_cinch() {
    let dir = common::project("infer", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.Infer.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "infer").expect("build Cinch inference runner");
    let out = std::process::Command::new(exe).current_dir(&dir).output().expect("run inference runner");
    let report = common::read_output(&dir, "infer-report.txt");
    assert_eq!(out.status.code(), Some(0), "inference case failed; project {}\n{}\n{}", dir.display(), String::from_utf8_lossy(&out.stderr), report);
    common::cleanup(&dir);
}
