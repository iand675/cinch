//! Named proof references exist only in erased Core operands and scopes.
mod common;

#[test]
fn core_proof_scopes_preserve_effects_and_refuse_runtime_elimination() {
    let dir = common::project("proof_terms", &[
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("cinch/kinds.cinch", include_str!("../../compiler/cinch/kinds.cinch")),
        ("cinch/global.cinch", include_str!("../../compiler/cinch/global.cinch")),
        ("cinch/instance.cinch", include_str!("../../compiler/cinch/instance.cinch")),
        ("cinch/typing.cinch", include_str!("../../compiler/cinch/typing.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.ProofTerms.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "proof-terms")
        .expect("build erased proof term checker");
    for size in [0, 1, 17, 129, 4096] {
        std::fs::write(dir.join("nonce.txt"), vec![b'x'; size]).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "proof term case at nonce {size}; project {}\n{}",
            dir.display(), String::from_utf8_lossy(&output.stderr));
    }
    common::cleanup(&dir);
}
