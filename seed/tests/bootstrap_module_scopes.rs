mod common;

#[test]
fn module_registries_do_not_collide_or_leak_private_values() {
    let dir = common::project(
        "module_scopes",
        &[
            (
                "cinch/ast.cinch",
                include_str!("../../compiler/cinch/ast.cinch"),
            ),
            (
                "cinch/report.cinch",
                include_str!("../../compiler/cinch/report.cinch"),
            ),
            (
                "cinch/check.cinch",
                include_str!("../../compiler/cinch/check.cinch"),
            ),
            (
                "cinch/parse.cinch",
                include_str!("../../compiler/cinch/parse.cinch"),
            ),
            (
                "cinch/ir.cinch",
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
