//! Retained checked Core and source stay associated across the pipeline boundary.
mod common;
fn files() -> Vec<(&'static str, &'static str)> {
    vec![
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/ir.cinch", include_str!("../../compiler/cinch/ir.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.CheckedProgram.cinch")),
    ]
}
#[test]
fn checked_program_retains_runtime_source_core_and_its_typed_emitter_boundary() {
    let dir = common::project("checked_program", &files());
    let exe = common::build_executable(&dir, "Main.cinch", "checked-program").expect("build actual Cinch checked boundary probe");
    let valid = "data Box a\n  | Box: a -> Box a\nidentity: forall a. a -> a\nidentity x = x\nunwrap: forall a. Box a -> a\nunwrap (Box value) = identity value\nmain: Int\nmain = 0\n";
    for (source, expected) in [(valid.to_owned(), 0), (valid.replace("identity value", "identity True"), 4)] {
        std::fs::write(dir.join("input.cinch"), source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(output.status.code(), Some(expected), "checked boundary: {}", String::from_utf8_lossy(&output.stderr));
    }
    common::cleanup(&dir);
}
#[test]
fn checked_program_constructor_is_not_an_external_authority_bypass() {
    let mut project = files();
    project.retain(|(name, _)| *name != "Main.cinch");
    project.push(("Main.cinch", "import cinch/ast\nimport cinch/infer (Elaboration)\nimport cinch/check\nforge: Program -> Elaboration -> CheckedProgram\nforge surface typed = MkCheckedProgram surface typed\nmain: Int\nmain = 0\n"));
    let dir = common::project("checked_program_private", &project);
    let error = common::check(&dir, "Main.cinch").expect_err("private checked constructor must be inaccessible");
    assert!(error.contains("MkCheckedProgram"), "{error}");
    common::cleanup(&dir);
}
