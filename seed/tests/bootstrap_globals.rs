//! Check retained global identities and dictionaries in compiled Cinch.
mod common;

#[test]
fn globals_recheck_instantiations_roles_slots_and_lexical_dictionaries() {
    let dir = common::project("global_references", &[
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("cinch/instance.cinch", include_str!("../../compiler/cinch/instance.cinch")),
        ("cinch/global.cinch", include_str!("../../compiler/cinch/global.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.GlobalReferences.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "global-references")
        .expect("build independent global reference checker");
    for size in [0, 1, 17, 129, 4096] {
        std::fs::write(dir.join("nonce.txt"), vec![b'x'; size]).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(result.status.code(), Some(0),
            "global reference check at nonce {size}; project {}\n{}",
            dir.display(), String::from_utf8_lossy(&result.stderr));
    }
    common::cleanup(&dir);
}

#[test]
fn hidden_constructor_parameters_cannot_be_chosen_by_a_pattern_annotation() {
    let dir = common::project("constructor_scopes", &[
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("cinch/instance.cinch", include_str!("../../compiler/cinch/instance.cinch")),
        ("cinch/global.cinch", include_str!("../../compiler/cinch/global.cinch")),
        ("cinch/typing.cinch", include_str!("../../compiler/cinch/typing.cinch")),
        ("cinch/kinds.cinch", include_str!("../../compiler/cinch/kinds.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.ConstructorScopes.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "constructor-scopes").expect("build actual Cinch constructor-scope checker");
    for size in [0, 1, 17, 129, 4096] {
        std::fs::write(dir.join("nonce.txt"), vec![b'x'; size]).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir)
            .env("CINCH_HEAP_LIMIT", "32M").env("CINCH_RC_DEBUG", "1").env("CINCH_LEAK_CHECK", "1").output().unwrap();
        assert_eq!(output.status.code(), Some(0), "constructor-scope control {size}: {}\nproject {}", String::from_utf8_lossy(&output.stderr), dir.display());
        assert!(String::from_utf8_lossy(&output.stderr).contains("cinch-leak: live=0 immortal=0 leaked=0"));
    }
    common::cleanup(&dir);
}
