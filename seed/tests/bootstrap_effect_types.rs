//! Effect and region types must survive real executable unification.
mod common;

#[test]
fn closed_effect_rows_regions_and_scope_are_checked_in_cinch() {
    let dir = common::project("effect_types", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("cinch/dictionary.cinch", include_str!("../../compiler/cinch/dictionary.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.EffectTypes.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "effect-types").expect("build Cinch effect type runner");
    for input in ["", "a", "region", "distinct regions"] {
        std::fs::write(dir.join("case.txt"), input).unwrap();
        let out = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "input {input:?}; project {}\n{}\n{}", dir.display(), common::read_output(&dir, "effect-report.txt"), String::from_utf8_lossy(&out.stderr));
    }
    common::cleanup(&dir);
}
