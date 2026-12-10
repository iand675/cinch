mod common;

#[test]
fn module_registries_do_not_collide_or_leak_private_values() {
    let dir = common::project(
        "module_scopes",
        &[
            (
                "Cinch.Ast.cinch",
                include_str!("../../compiler/cinch/ast.cinch"),
            ),
            (
                "Cinch.Report.cinch",
                include_str!("../../compiler/cinch/report.cinch"),
            ),
            (
                "Cinch.Check.cinch",
                include_str!("../../compiler/cinch/check.cinch"),
            ),
            (
                "Cinch.Parse.cinch",
                include_str!("../../compiler/cinch/parse.cinch"),
            ),
            (
                "Cinch.Ir.cinch",
                include_str!("../../compiler/cinch/ir.cinch"),
            ),
            (
                "Main.cinch",
                include_str!("../../compiler/programs/Run.ModuleScopes.cinch"),
            ),
        ],
    );
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 0, "module scope check: 1 private-name collision, 2 leaked private value, 3 import resolution guessed, 4 unqualified emission accepted");
}
