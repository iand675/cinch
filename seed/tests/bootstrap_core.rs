//! The compiled Cinch elaborator retains the actual checked terms. Each
//! input is supplied after compilation, preventing constant evaluation of
//! the test source from substituting for the runtime frontend.
mod common;

#[test]
fn typed_terms_retain_instantiation_patterns_and_polymorphic_scope() {
    let dir = common::project("typed_core", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("cinch/dictionary.cinch", include_str!("../../compiler/cinch/dictionary.cinch")),
        ("cinch/infer.cinch", include_str!("../../compiler/cinch/infer.cinch")),
        ("cinch/nominal.cinch", include_str!("../../compiler/cinch/nominal.cinch")),
        ("cinch/parse.cinch", include_str!("../../compiler/cinch/parse.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.Core.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "core").expect("build Cinch typed-core reader");
    let mut cases = vec![
        ("evidence", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope"), None),
        ("data", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_2"), None),
        ("shadow", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_3"), None),
        ("as", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_4"), None),
        ("rejected", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_5"), Some("duplicate pattern binder")),
        ("rejected", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_6"), Some("declaration needs")),
        ("scope", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_7"), None),
        ("polymorphic", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_8"), None),
        ("constructor", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_9"), None),
        ("nested", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_10"), None),
        ("private", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_11"), None),
        ("guard", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_12"), None),
        ("rejected", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_13"), Some(common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_14"))),
        ("rejected", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_15"), Some("non-exhaustive")),
        ("rejected", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_16"), Some("duplicate pattern binder")),
        ("and", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_17"), None),
        ("or", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_18"), None),
        ("rejected", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_19"), Some(common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_20"))),
        ("bodies", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_21"), None),
        ("bodies", common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_22"), None),
    ];
    // Bigger than an individual compiler module, with fresh inference cells
    // in every body. The source is still supplied only after compilation.
    let mut many = String::from(common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_23"));
    for index in 0..1500 {
        many.push_str(&common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_core", "typed_terms_retain_instantiation_patterns_and_polymorphic_scope_24"), &[("_n_index", &(index).to_string())]));
    }
    cases.push(("many", many.as_str(), None));
    cases.push(("bodies", many.as_str(), None));
    for (index, (mode, source, diagnostic)) in cases.into_iter().enumerate() {
        std::fs::write(dir.join("case.txt"), mode).unwrap();
        std::fs::write(dir.join("source.cinch"), source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().expect("run typed-core reader");
        let report = common::read_output(&dir, "core-report.txt");
        assert_eq!(output.status.code(), Some(0), "core case {index} ({mode}); project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        if let Some(message) = diagnostic {
            assert!(report.contains(message), "case {index} must refuse with {message}: {report}");
        } else {
            assert!(report.is_empty(), "case {index}: {report}");
        }
    }
    common::cleanup(&dir);
}
