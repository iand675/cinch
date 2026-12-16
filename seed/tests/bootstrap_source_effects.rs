//! Source effect declarations retain checked owner labels and operation slots.
mod common;
#[test]
fn source_effect_declarations_and_calls_retain_checked_contracts() {
    let dir = common::project("source_effects", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceEffects.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "source-effects").expect("build actual Cinch source effect checker");
    for (name, body, wanted) in [
        ("direct do named binding", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_2"), 0),
        ("direct do layout", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_3"), 0),
        ("direct do shadowing", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_4"), 0),
        ("direct do effects retained", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_5"), 0),
        ("direct do effects cannot escape", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_6"), 4),
        ("blocking foreign effect cannot escape", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts"), 4),
        ("direct do pure let polymorphism", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_7"), 0),
        ("direct do binding is monomorphic", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_8"), 4),
        ("direct do let remains pure", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_9"), 4),
        ("direct do binding cannot escape scope", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_10"), 4),
        ("direct do refutable binding rejected", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_11"), 4),
        ("direct do must end in expression", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_12"), 4),
        ("direct do empty block rejected", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_13"), 4),
        ("inferred open effect row", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_14"), 0),
        ("explicit open effect row", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_15"), 0),
        ("open effect row with labels", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_16"), 0),
        ("open effect row cannot erase tail", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_17"), 4),
        ("open effect row cannot substitute identity", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_18"), 4),
        ("open effect row explicit Type refused", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_19"), 4),
        ("open effect row explicit Region refused", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_20"), 4),
        ("open effect row unbound refused", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_21"), 4),
        ("open effect row conflicting type use refused", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_22"), 4),
        ("open effect row cannot hide named effect", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_23"), 4),
        ("simple operation", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_24"), 0),
        ("polymorphic parse operation", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_25"), 0),
        ("curried operation", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_26"), 0),
        ("first class operation", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_27"), 0),
        ("two source effects", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_28"), 0),
        ("declared region parameter", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_29"), 0),
        (common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_30"), common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_31"), 0),
        (common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_32"), common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_33"), 0),
        ("dependent operation result", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_34"), 0),
        ("pure operation rejected", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_35"), 4),
        ("wrong owner label", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_36"), 4),
        ("extra operation effect", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_37"), 4),
        ("row on earlier arrow", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_38"), 4),
        ("operation cannot also be defined", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_39"), 4),
        ("call cannot erase effect", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_40"), 4),
        (common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_41"), common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_42"), 4),
        ("data is not an effect", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_43"), 4),
        ("wrong region kind", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_44"), 4),
        ("duplicate operation quantifier", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_45"), 4),
        ("wrong region identity", common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_46"), 4),
    ] {
        // This runner independently requires a retained source effect declaration.
        // Row-only callbacks still need that fixture invariant, even when pure.
        let body = if name.starts_with("inferred open") || name.starts_with("explicit open") || name.starts_with("open effect row") {
            common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_47"), &[("_n_body", &(body).to_string())])
        } else { body.to_owned() };
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_source_effects", "source_effect_declarations_and_calls_retain_checked_contracts_48"), &[("_n_body", &(body).to_string())]);
        if name.starts_with("direct do") || name.starts_with("inferred open") || name.starts_with("explicit open") || name.starts_with("open effect row") {
            let reference = cinch::driver::check_sources(&source, "native-direct-do-oracle.cinch");
            assert_eq!(reference.is_ok(), wanted == 0, "Native reference {name}: {reference:?}");
        }
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "effect-source-report.txt");
        assert_eq!(result.status.code(), Some(wanted), "{name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
        if name == "blocking foreign effect cannot escape" {
            assert!(report.contains("performed effects exceed the declared row") && report.contains("Blocking"), "{report}");
        }
        println!("checked source effect case passed: {name}");
    }
    common::cleanup(&dir);
}
