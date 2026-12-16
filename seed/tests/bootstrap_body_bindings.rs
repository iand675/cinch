//! Final Core checks bind total semantics to actual global declarations.
mod common;

#[test]
fn compiled_cinch_rechecks_body_bindings_refinements_and_changed_callees() {
    let dir = common::project("body_bindings", &[
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("cinch/instance.cinch", include_str!("../../compiler/cinch/instance.cinch")),
        ("cinch/global.cinch", include_str!("../../compiler/cinch/global.cinch")),
        ("cinch/kinds.cinch", include_str!("../../compiler/cinch/kinds.cinch")),
        ("cinch/typing.cinch", include_str!("../../compiler/cinch/typing.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.BodyBindings.cinch")),
    ]);
    for (file, low, high) in [("bodies.json", 1, 4), ("changed.json", 5, 7)] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_body_bindings", "compiled_cinch_rechecks_body_bindings_refinements_and_changed_callees"), &[("_n_low", &(low).to_string()), ("_n_high", &(high).to_string())]);
        let checked = cinch::driver::check_sources(&source, "actual-body-declaration.cinch").unwrap();
        std::fs::write(dir.join(file), checked.total_bodies.closure(["Main.width"]).unwrap().to_json()).unwrap();
    }
    let exe = common::build(&dir, "Main.cinch", "body-bindings").expect("compile body/declaration association checker");
    for size in [0, 1, 17, 129, 4096] {
        std::fs::write(dir.join("nonce.txt"), vec![b'x'; size]).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(result.status.code(), Some(0), "body binding at nonce{size}; project {}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
    }
    common::cleanup(&dir);
}


#[test]
fn compiled_cinch_source_bodies_require_the_actual_root_and_dependency_definitions() {
    let dir = common::project("source_body_bindings", &[
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("cinch/global.cinch", include_str!("../../compiler/cinch/global.cinch")),
        ("cinch/instance.cinch", include_str!("../../compiler/cinch/instance.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceBodyBindings.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "source-body-bindings").expect("compile actual source-body association checker");
    for size in [0, 8, 64] {
        std::fs::write(dir.join("nonce.txt"), vec![b'x'; size]).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir)
            .env("CINCH_HEAP_LIMIT", "32M").env("CINCH_RC_DEBUG", "1").env("CINCH_LEAK_CHECK", "1").output().unwrap();
        assert_eq!(result.status.code(), Some(0), "source-body authority at nonce{size}; project {}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
        assert!(String::from_utf8_lossy(&result.stderr).contains("cinch-leak: live=0 immortal=0 leaked=0"));
    }
    common::cleanup(&dir);
}
