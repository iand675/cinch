//! Source handler checks executed by the compiled Cinch elaborator.
//! The pinned Native reference has separate known limitations: type-parameter
//! labels and explicit Region syntax, and accepts some continuation aliases.
//! No aggregate Native/Cinch parity claim is made by this test.
//! Source effect declarations retain checked owner labels and operation slots.
mod common;
#[test]
fn source_handlers_preserve_declarations_effects_and_resumptions() {
    let dir = common::project("source_handlers", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceEffects.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "source-handlers").expect("build actual Cinch source effect checker");
    for (name, body, wanted) in [
        ("cannot erase a different region", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions"), 4),
        ("hidden operation through function", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_2"), 0),
        ("non-tail hidden operation through function", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_3"), 4),
        ("polymorphic result cannot specialize", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_4"), 4),
        ("handle and resume", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_5"), 0),
        ("abort operation", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_6"), 0),
        ("first class handler value", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_7"), 0),
        ("resume once in each branch", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_8"), 0),
        ("resume twice", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_9"), 4),
        ("resume escapes", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_10"), 4),
        ("wrong resume argument", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_11"), 4),
        ("missing operation", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_12"), 4),
        ("duplicate operation", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_13"), 4),
        ("too many operation patterns", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_14"), 4),
        ("too few operation patterns", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_15"), 4),
        ("handle expects handler", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_16"), 4),
        ("preserve unrelated effects", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_17"), 0),
        ("cannot erase unrelated effect", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_18"), 4),
        ("preserve return clause effect", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_19"), 0),
        ("cannot erase return clause effect", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_20"), 4),
        ("preserve operation clause effect", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_21"), 0),
        ("cannot erase operation clause effect", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_22"), 4),
        ("reperformed handled effect remains", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_23"), 0),
        ("cannot erase reperformed effect", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_24"), 4),
        ("polymorphic failure and note", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_25"), 0),
        ("region parameter", common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_26"), 0),
        (common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_27"), common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_28"), 0),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_handlers", "source_handlers_preserve_declarations_effects_and_resumptions_29"), &[("_n_body", &(body).to_string())]);
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "effect-source-report.txt");
        assert_eq!(result.status.code(), Some(wanted), "{name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
        println!("checked source effect case passed: {name}");
    }
    common::cleanup(&dir);
}
