//! Independent guarded-body admission uses actual code and full callable guards.
mod common;
#[test]
fn guarded_calls_recheck_actual_body_declarations_and_stale_aliases() {
    let dir = common::project("guarded_body_association", &[
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("cinch/global.cinch", include_str!("../../compiler/cinch/global.cinch")),
        ("cinch/typing.cinch", include_str!("../../compiler/cinch/typing.cinch")),
        ("cinch/instance.cinch", include_str!("../../compiler/cinch/instance.cinch")),
        ("cinch/kinds.cinch", include_str!("../../compiler/cinch/kinds.cinch")),
        ("cinch/guarded.cinch", include_str!("../../compiler/cinch/guarded.cinch")),
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/proof.cinch", include_str!("../../compiler/cinch/proof.cinch")),
        ("cinch/nominal.cinch", include_str!("../../compiler/cinch/nominal.cinch")),
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.GuardedAssociation.cinch")),
    ]);
    let (_, interfaces) = cinch::driver::check_sources_ifaces(common::cinch_corpus::source("bootstrap_guarded_association", "guarded_calls_recheck_actual_body_declarations_and_stale_aliases"), "guarded-kernel-base.cinch").unwrap();
    let nat = interfaces.iter().find(|iface| iface.module == "Data.Nat").unwrap();
    std::fs::write(dir.join("interface.json"), nat.to_json()).unwrap();
    let exe = common::build(&dir, "Main.cinch", "guarded-association").expect("compile independent guarded-body admission");
    let result = std::process::Command::new(exe).current_dir(&dir).output().unwrap();
    let report = common::read_output(&dir, "guarded-association-report.txt");
    assert_eq!(result.status.code(), Some(0), "project {}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
    common::cleanup(&dir);
}
