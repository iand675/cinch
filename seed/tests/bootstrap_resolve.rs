//! Module hygiene is observed through values, not only through symbol text.
mod common;

#[test]
fn source_module_imports_exports_and_lexical_scopes_resolve() {
    let dir = common::project("resolve", &[
        ("Cinch.Ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("Cinch.Builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("Cinch.Report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("Cinch.Parse.cinch", include_str!("../../compiler/cinch/parse.cinch")),
        ("Cinch.Resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("Cinch.Inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Cinch.Contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("Cinch.Load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("Cinch.Interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Cinch.Check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("Cinch.Eval.cinch", include_str!("../../compiler/cinch/eval.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.Resolve.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "resolve").expect("build namespace runner");
    let code = std::process::Command::new(exe).current_dir(&dir)
        .env("CINCH_HEAP_LIMIT", std::env::var("CINCH_HEAP_LIMIT").unwrap_or_else(|_| "2G".into()))
        .status().expect("run namespace runner").code().expect("runner exit code");
    let report = common::read_output(&dir, "resolve-report.txt");
    assert_eq!(code, 0, "resolution case {code}: values or named refusals; project: {}\n{report}", dir.display());
    common::cleanup(&dir);
}
