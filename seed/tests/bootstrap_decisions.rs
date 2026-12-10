//! Decision evidence is tied to executable fixed-semantics predicates.
mod common;

#[test]
fn core_decisions_recheck_tests_constructor_authority_and_branch_evidence() {
    let dir = common::project("core_decisions", &[
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("cinch/kinds.cinch", include_str!("../../compiler/cinch/kinds.cinch")),
        ("cinch/global.cinch", include_str!("../../compiler/cinch/global.cinch")),
        ("cinch/instance.cinch", include_str!("../../compiler/cinch/instance.cinch")),
        ("cinch/typing.cinch", include_str!("../../compiler/cinch/typing.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.Decisions.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "core-decisions")
        .expect("build fixed-semantics decision checker");
    for size in [0, 1, 17, 129, 4096] {
        std::fs::write(dir.join("nonce.txt"), vec![b'x'; size]).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "decision case at nonce {size}; project {}\n{}",
            dir.display(), String::from_utf8_lossy(&output.stderr));
    }
    common::cleanup(&dir);
}
