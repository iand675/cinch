//! Runtime-fed Cinch source becomes typed Core and shared-runtime LLVM.
//! Bignums, tuples and source ADTs run with reclamation and leak checks enabled.
mod common;
use std::process::Command;

#[test]
fn typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words() {
    let dir = common::project("runtime_ir", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/runtime-ir.cinch", include_str!("../../compiler/cinch/runtime-ir.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.RuntimeIr.cinch")),
    ]);
    let producer = common::project("runtime_classes", &[
        ("RuntimeClasses.cinch", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words")),
        ("Main.cinch", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_34")),
    ]);
    // These are kernel/backend tests: produce genuine checked class
    // contracts against an empty Prelude, keeping executable base methods
    // outside this fixture's scope. The full bootstrap uses the real base.
    let prelude_source = "\n";
    let core_source = include_str!("../prelude/data/core.cinch");
    let class_source = std::fs::read_to_string(producer.join("RuntimeClasses.cinch")).unwrap();
    let main_source = std::fs::read_to_string(producer.join("Main.cinch")).unwrap();
    let fixities = Default::default();
    let tables = std::collections::HashMap::new();
    let prelude = cinch::driver::parse_source(prelude_source, "Prelude.cinch", &fixities, &tables).unwrap();
    let classes = cinch::driver::parse_source(&class_source, "RuntimeClasses.cinch", &fixities, &tables).unwrap();
    let entry = cinch::driver::parse_source(&main_source, "Main.cinch", &fixities, &tables).unwrap();
    let core = cinch::driver::parse_source(core_source, "data/core.cinch", &fixities, &tables).unwrap();
    let modules = [core.modules, classes.modules, entry.modules].concat();
    let hashes = [("Prelude".into(), cinch::interface::content_hash(prelude_source)),
        ("Data.Core".into(), cinch::interface::content_hash(core_source)),
        ("RuntimeClasses".into(), cinch::interface::content_hash(&class_source)),
        ("Main".into(), cinch::interface::content_hash(&main_source))].into_iter().collect();
    let (_, checked_interfaces, _, _) = cinch::check::check_program_multi_full(
        &prelude.modules, &modules, &hashes, &cinch::check::StagingCx::default(), &[], &cinch::core::TargetProfile::native(),
    ).expect("produce the actual declaring class contracts");
    std::fs::create_dir_all(producer.join("build")).unwrap();
    for interface in checked_interfaces {
        std::fs::write(producer.join(format!("build/{}.cinchif", interface.module)), interface.to_json()).unwrap();
    }
    let mut interfaces = Vec::new();
    for entry in std::fs::read_dir(producer.join("build")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|s| s == "cinchif") {
            let interface = cinch::interface::Iface::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            if interface.module != "Main" {
                interfaces.push(format!("[{},{},{}]", quote(&interface.module), quote(&interface.iface_hash()), quote(&path.display().to_string())));
            }
        }
    }
    interfaces.sort();
    std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", interfaces.join(","))).unwrap();
    let compiler = common::build_executable(&dir, "Main.cinch", "runtime-ir").expect("build the Cinch runtime emitter");
    let runtime = common::host_runtime_archive();
    assert!(runtime.is_file(), "the Native-built emitter must have built its shared runtime");
    let tag64 = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_164"), &[("_p0", &((0..64).map(|i| format!("    C{i} :: Tag\n")).collect::<String>()).to_string())]);
    let tag65 = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_165"), &[("_p0", &((0..65).map(|i| format!("    C{i} :: Tag\n")).collect::<String>()).to_string())]);
    let tag70 = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_2"), &[("_p0", &((0..69).map(|i| format!("    C{i} :: Tag\n")).collect::<String>()).to_string())]);
    let generic_tag70 = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_3"), &[("_p0", &((0..70).map(|i| format!("    C{i} :: a -> Wide a\n")).collect::<String>()).to_string())]);
    let cases = [
        ("Nat intrinsics use owned boxed words", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_4"), 149),
        ("higher-kinded specialization", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_35"), 1),
        ("fixed-index-signal-constructors", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_5"), 0),
        ("fixed-index-keeps-payload-representations", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_6"), 0),
        ("fixed-index-first-class-constructor", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_7"), 0),
        ("named-polymorphic-proof", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_36"), 42),
        ("named-owned-prefix", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_37"), 42),
        ("named-runtime-after-proof", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_38"), 42),
        ("named-nested-proofs", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_39"), 42),
        ("named-unused-divergence", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_40"), 42),
        ("named-multiple-prefix-equations", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_41"), 42),
        ("named-multiple-late-equations", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_42"), 42),
        ("named-multiple-late-owned", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_43"), 42),
        ("named-proof-forwarding", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_44"), 42),
        ("named-proof-between-runtime-stages", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_45"), 42),
        ("explicit-refinement-projection-bignum", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_46"), 42),
        ("explicit-refinement-projection-closure", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_47"), 42),
        ("proof-lambda-applied", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_48"), 42),
        ("proof-lambda-owned-capture", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_49"), 42),
        ("proof-lambda-unused-divergence", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_50"), 42),
        ("proof-lambda-twice", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_51"), 42),
        ("proof-lambda-nested", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_52"), 42),
        ("runtime-decision-yes", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_53"), 42),
        ("runtime-decision-no", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_54"), 42),
        ("runtime-decision-forward", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_55"), 42),
        ("runtime-decision-proof-refinement", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_56"), 42),
        ("mixed-indexed-owned-constructor", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_8"), 231),
        ("byte-index-witness-runtime", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_9"), 225),
        ("byte-index-witness-partial", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_10"), 227),
        ("owned-index-witness-closure", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_11"), 229),
        ("byte-allocation-primitive-promise", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_12"), 223),
        ("byte-primitive-get-alias", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_13"), 221),
        ("task-saturated-scoped-helper", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_14"), 219),
        ("task-empty-scope", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_15"), 205),
        ("task-single-join", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_16"), 207),
        ("task-pair-owned-raw", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_17"), 209),
        ("task-immutable-adt-capture", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_18"), 211),
        ("task-nested-scopes", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_19"), 213),
        ("task-failure-cancels-sibling", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_20"), 215),
        ("task-builtin-local-shadowing", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_21"), 217),
        ("direct-do-effect-order-once", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_57"), 193),
        ("direct-do-polymorphic-capture", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_58"), 195),
        ("direct-do-polymorphic-nested-alias", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_59"), 197),
        ("direct-do-owned-alias", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_60"), 187),
        ("direct-do-pure-polymorphic-let", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_61"), 189),
        ("direct-do-layout-shadow", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_62"), 191),
        ("function-valued-prefix", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_63"), 245),
        ("pure-unit-entry", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_64"), 83),
        ("pure-unit-closure-entry", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_65"), 85),
        ("machine-i64-overflow", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_66"), 239),
        ("machine-i64-first-class", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_67"), 241),
        ("machine-i64-owned-chain", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_68"), 243),
        ("huge", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_69"), 37),
        ("alias", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_70"), 39),
        ("call", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_71"), 41),
        ("branch", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_72"), 43),
        ("recursive", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_73"), 47),
        ("negative", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_74"), 53),
        ("natural", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_75"), 59),
        ("wildcard", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_76"), 61),
        ("tuple-field", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_77"), 67),
        ("tuple-case", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_78"), 71),
        ("nested-tuple", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_79"), 73),
        ("dropped-tuple", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_80"), 79),
        ("full-inline-map", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_81"), 83),
        ("nullary-constructors", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_82"), 89),
        ("recursive-tree", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_83"), 97),
        ("failed-nested-pattern", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_84"), 101),
        ("shared-constructor-root", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_85"), 103),
        ("raw-bool-patterns", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_86"), 107),
        ("numeric-equations", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_87"), 109),
        ("nested-case-guards", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_88"), 113),
        ("failed-case-guard", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_89"), 127),
        ("natural-literal-pattern", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_90"), 131),
        ("last-regular-tag", tag64.as_str(), 137),
        ("opaque-runtime-dependent-argument", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_91"), 149),
        ("partially-applied-constructor", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_92"), 147),
        ("first-escaped-tag", tag65.as_str(), 139),
        ("escaped-recursive-and-first-class", tag70.as_str(), 141),
        ("escaped-generic-representation-classes", generic_tag70.as_str(), 143),
        ("generic-identity-classes", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_93"), 151),
        ("generic-shared-tobj", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_94"), 157),
        ("generic-shared-obj", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_95"), 163),
        ("generic-tuple-fields", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_96"), 167),
        ("polymorphic-recursion", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_97"), 173),
        ("class-swapping-recursion", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_98"), 179),
        ("generic-data-classes", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_99"), 181),
        ("generic-recursive-data", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_100"), 191),
        ("generic-data-growing-recursion", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_101"), 193),
        ("generic-owned-result", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_102"), 197),
        ("lambda-argument", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_103"), 199),
        ("escaping-capture", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_104"), 201),
        ("shared-closure", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_105"), 203),
        ("global-function-value", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_106"), 205),
        ("partial-function", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_107"), 207),
        ("dynamic-partial-application", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_108"), 209),
        ("partial-constructor", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_109"), 211),
        ("nested-escaping-closures", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_110"), 213),
        ("unused-capture", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_111"), 215),
        ("shadowed-capture", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_112"), 217),
        ("copy-out-owned-tuple", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_113"), 42),
        ("generic-capture-classes", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_114"), 219),
        ("higher-order-generic-map", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_115"), 221),
        ("borrowed-field-capture", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_116"), 223),
        ("closure-constructor-field", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_117"), 225),
        ("branch-returned-closure", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_118"), 227),
        ("generic-object-capture", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_119"), 229),
        ("lambda-tuple-pattern", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_120"), 231),
        ("function-captures", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_121"), 233),
        ("selected-dictionary", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_122"), 101),
        ("dictionary-slot-order", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_123"), 103),
        ("dictionary-value", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_124"), 107),
        ("dictionary-object-value", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_125"), 109),
        ("dictionary-factory-context", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_126"), 113),
        ("dictionary-self-method", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_127"), 127),
        ("dictionary-self-escaping", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_128"), 131),
        ("dictionary-evidence-capture", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_129"), 137),
        ("dictionary-extra-evidence", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_130"), 139),
        ("dictionary-raw-value", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_131"), 149),
        ("dictionary-shared-evidence", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_132"), 151),
        ("erased-region-identity", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_133"), 157),
        ("io-unit-entry", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_134"), 163),
        ("io-cancellation", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_135"), 167),
        ("io-evidence-capture", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_136"), 173),
        ("io-observable-bytes", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_137"), 179),
        ("imported-tagged-fields", "  import RuntimeClasses\n  package: Parcel Int\n  package = LoadedParcel 18446744073709551616\n  main: Int\n  main = case package of\n    LoadedParcel n -> if n == 18446744073709551616 then 181 else 1\n    _ -> 2\n", 181),
        ("imported-raw-fields", "  import RuntimeClasses\n  package: Parcel Bool\n  package = LoadedParcel True\n  main: Int\n  main = case package of\n    LoadedParcel flag -> if flag then 191 else 1\n    _ -> 2\n", 191),
        ("imported-object-fields", "  import RuntimeClasses\n  data Box\n    | Box: Int -> Box\n  package: Parcel Box\n  package = LoadedParcel (Box 18446744073709551616)\n  main: Int\n  main = case package of\n    LoadedParcel (Box n) -> if n == 18446744073709551616 then 193 else 1\n    _ -> 2\n", 193),
        ("imported-nullary-tag", "  import RuntimeClasses\n  package: Parcel Int\n  package = EmptyParcel\n  main: Int\n  main = case package of\n    EmptyParcel -> 197\n    _ -> 1\n", 197),
        ("imported-declaration-order", "  import RuntimeClasses\n  package: Parcel Int\n  package = FlagParcel True\n  main: Int\n  main = case package of\n    FlagParcel flag -> if flag then 199 else 1\n    _ -> 2\n", 199),
        ("imported-constructor-closure", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_138"), 201),
        ("source-signature", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_139"), 203),
        ("source-signature-order", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_140"), 205),
        ("source-signature-values", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_141"), 207),
        ("source-signature-factory", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_142"), 209),
        ("source-signature-operator", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_143"), 211),
        ("source-signature-module", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_144"), 213),
        ("source-signature-method-polymorphism", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_145"), 215),
        ("source-signature-method-families", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_146"), 217),
        ("source-signature-own-factory-context", common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_147"), 219),
    ];
    for (index, (_, body, _)) in cases.iter().enumerate() {
        std::fs::write(dir.join(format!("input-{index}.source")), format!("{body}")).unwrap();
    }
    std::fs::write(dir.join(format!("input-{}.source", cases.len())), common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_148")).unwrap();
    std::fs::write(dir.join(format!("input-{}.source", cases.len() + 1)), "import RuntimeClasses\npackage: PrivateEnvelope\npackage = PublicEnvelope 18446744073709551616\nmain: Int\nmain = case package of PublicEnvelope n -> 0; _ -> 1\n").unwrap();
    let invalid_source_signatures = [
        // task-drop
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_22"),
        // task-wildcard-drop
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_23"),
        // task-duplicate
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_24"),
        // task-branch-drop
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_25"),
        // task-visible-escape
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_26"),
        // task-wrong-scope-join
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_27"),
        // task-inner-capture-in-outer
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_28"),
        // task-hidden-closure-escape
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_29"),
        // task-mutable-bytes-capture
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_30"),
        // task-spawn-missing-callback
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_31"),
        // task-join-missing-handle
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_32"),
        // task-wrong-body-result
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_33"),
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_149"),
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_150"),
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_151"),
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_152"),
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_153"),
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_154"),
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_155"),
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_156"),
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_157"),
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_158"),
    ];
    for (index, input) in invalid_source_signatures.iter().enumerate() {
        std::fs::write(dir.join(format!("input-{}.source", cases.len() + 2 + index)), input).unwrap();
    }
    let invalid_runtime_entries = [
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_159"),
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_160"),
        common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_161"),
    ];
    let entry_error_start = cases.len() + 2 + invalid_source_signatures.len();
    for (index, input) in invalid_runtime_entries.iter().enumerate() {
        std::fs::write(dir.join(format!("input-{}.source", entry_error_start + index)), input).unwrap();
    }
    std::fs::write(dir.join("batch.count"), vec![b'x'; entry_error_start + invalid_runtime_entries.len()]).unwrap();
    let output = Command::new(&compiler).current_dir(&dir).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "batch input/output: {}", String::from_utf8_lossy(&output.stderr));
    std::fs::remove_file(dir.join("batch.count")).unwrap();
    assert_eq!(common::read_output(&dir, &format!("output-{}.status", cases.len() + 1)), "5", "a partial public constructor table must not invent hidden layouts");
    assert!(common::read_output(&dir, &format!("output-{}.ll", cases.len() + 1)).is_empty());
    for index in 0..invalid_source_signatures.len() {
        assert_eq!(common::read_output(&dir, &format!("output-{}.status", cases.len() + 2 + index)), "4", "invalid source signature {index}");
        assert!(common::read_output(&dir, &format!("output-{}.ll", cases.len() + 2 + index)).is_empty());
        let task_reason = match index {
            0..=1 => Some("task handle must be joined exactly once"),
            2..=3 => Some("task handle must be consumed exactly once"),
            6 => Some("region escape: a task capture does not outlive the destination scope"),
            7 => Some("region escape: a scoped capture leaves its `withScope`"),
            8 => Some("without shareable evidence"),
            _ => None,
        };
        if let Some(reason) = task_reason {
            assert!(common::read_output(&dir, &format!("output-{}.diagnostics", cases.len() + 2 + index))
                .contains(reason),
                "task refusal {index} must reach ownership/lifetime checking, not fail an unrelated source check");
        }
    }
    for index in 0..invalid_runtime_entries.len() {
        let offset = entry_error_start + index;
        assert_eq!(common::read_output(&dir, &format!("output-{offset}.status")), "5", "invalid runtime entry {index}");
        assert!(common::read_output(&dir, &format!("output-{offset}.ll")).is_empty());
        assert!(common::read_output(&dir, &format!("output-{offset}.diagnostics")).contains("runtime entry must be"));
    }
    // Following ABI/refusal probes need no class interfaces.
    std::fs::write(dir.join("interfaces.json"), "{\"schema\":1,\"interfaces\":[]}").unwrap();
    for (index, (name, _, expected)) in cases.into_iter().enumerate() {
        assert_eq!(common::read_output(&dir, &format!("output-{index}.status")), "0", "{name}: {}", common::read_output(&dir, &format!("output-{index}.diagnostics")));
        assert!(common::read_output(&dir, &format!("output-{index}.diagnostics")).is_empty());
        let ir = common::read_output(&dir, &format!("output-{index}.ll"));
        std::fs::write(dir.join("output.ll"), &ir).unwrap();
        let identity_worker = |line: &&str| line.starts_with("define i64 ") && line.contains("m.Main.identity") && line.contains(".r");
        if name == "machine-i64-overflow" {
            assert!(ir.contains(" = add i64 %arg0, %arg1"));
            assert!(ir.contains(" = sub i64 %arg0, %arg1"));
            for primitive in ["eqI64", "wrappingAddI64", "wrappingSubI64"] {
                let header = format!("define i64 @\"cinch.typed.cinch.prim.{primitive}\"(");
                let body = ir.split(&header).nth(1).expect("machine primitive worker").split('}').next().unwrap();
                assert!(!body.contains("@cinch_dup") && !body.contains("@cinch_drop") && !body.contains("@cinch.typed.rc."), "raw machine arguments must not be reference counted: {body}");
                assert!(!body.contains(" nsw ") && !body.contains(" nuw "), "wrapping operations must preserve overflow: {body}");
            }
        }
        if name == "generic-identity-classes" {
            assert_eq!(ir.lines().filter(identity_worker).count(), 3, "one worker per reached Raw/Obj/TObj class");
            let raw_header = ir.lines().find(|line| line.starts_with("define i64 ") && line.contains("m.Main.identity.r0")).expect("raw identity worker");
            let raw = ir.split(raw_header).nth(1).unwrap();
            let raw_body = raw.split('}').next().unwrap();
            assert!(!raw_body.contains("@cinch_dup") && !raw_body.contains("@cinch_drop") && !raw_body.contains("@cinch.typed.rc."), "Raw values must never be reference counted: {raw_body}");
        }
        if name == "generic-shared-tobj" || name == "generic-shared-obj" {
            assert_eq!(ir.lines().filter(identity_worker).count(), 1, "{name}: callers with the same class must share one worker");
        }
        if name == "polymorphic-recursion" || name == "generic-data-growing-recursion" {
            let grow_name = "m.Main.grow";
            assert_eq!(ir.lines().filter(|line| line.starts_with("define i64 ") && line.contains(grow_name) && line.contains(".r")).count(), 2, "{name}: changing source types must reach only two representation versions");
        }
        let exe = dir.join(format!("emitted-{name}"));
        let output = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
            .arg(dir.join("output.ll")).arg(&runtime).args(["-lpthread", "-ldl", "-lm", "-o"]).arg(&exe).output().unwrap();
        assert!(output.status.success(), "{name}: {}", String::from_utf8_lossy(&output.stderr));
        let output = Command::new(&exe).env("CINCH_RC_DEBUG", "1").env("CINCH_LEAK_CHECK", "1").env("CINCH_HEAP_LIMIT", "32M").output().unwrap();
        assert_eq!(output.status.code(), Some(expected), "{name}: {}", String::from_utf8_lossy(&output.stderr));
        if name == "direct-do-effect-order-once" {
            assert_eq!(output.stdout, vec![0u8; 3], "do statements must perform their dependent writes exactly once");
        } else if name == "io-observable-bytes" {
            assert_eq!(output.stdout, vec![0u8; 4], "IO writes must reach stdout twice");
        } else {
            assert!(output.stdout.is_empty(), "unexpected stdout for {name}");
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        let leak = stderr.lines().find(|line| line.starts_with("cinch-leak:")).expect("runtime leak report");
        assert!(leak.split_whitespace().any(|word| word == "leaked=0"), "{name}: {stderr}");
        println!("{name}: exit {expected}; {leak}");
    }
    let dictionary_index = cases.len();
    assert_eq!(common::read_output(&dir, &format!("output-{dictionary_index}.status")), "0", "dictionary ABI: {}", common::read_output(&dir, &format!("output-{dictionary_index}.diagnostics")));
    let mut dictionary_ir = common::read_output(&dir, &format!("output-{dictionary_index}.ll"))
        .replace("define i32 @main(i32 %argc, ptr %argv)", "define i32 @cinch_program_main(i32 %argc, ptr %argv)");
    let encode = |name: &str| cinch::interface::module_global("Main", name);
    for (source, bridge) in [("getRaw", "raw"), ("getTagged", "tagged"), ("getObject", "object"), ("getFunction", "function"), ("getShared", "shared")] {
        let symbol = format!("cinch.typed.{}", encode(source));
        dictionary_ir.push_str(&format!("\ndefine i64 @cinch_abi_{bridge}() {{\nentry:\n  %value = call i64 @\"{symbol}\"()\n  ret i64 %value\n}}\n"));
    }
    std::fs::write(dir.join("dictionaries.ll"), dictionary_ir).unwrap();
    std::fs::write(dir.join("dictionaries.c"), r#"#include <stdint.h>
extern uint64_t cinch_abi_raw(void), cinch_abi_tagged(void), cinch_abi_object(void), cinch_abi_function(void), cinch_abi_shared(void);
extern void cinch_reclaim_enable(void), cinch_dup(uint64_t), cinch_drop(uint64_t);
extern uint64_t cinch_int_from_decimal(const char *, uint64_t), __apply(uint64_t, uint64_t, uint64_t *);
extern int64_t cinch_int_cmp(uint64_t, uint64_t), cinch_exit_check(int64_t);
// Self-describing header: kind at bit 35; the layout field is tag 0 and the
// counted mask of the slots after the method-count word.
static int dictionary(uint64_t word, uint64_t mask) {
  uint64_t *p = (uint64_t *)(uintptr_t)word, h = p[-1];
  return ((h >> 35) & 31) == 3 && p[0] == 1 && (h >> 40) == (mask << 8);
}
int main(void) {
  cinch_reclaim_enable();
  uint64_t raw = cinch_abi_raw(), tagged = cinch_abi_tagged(), object = cinch_abi_object(), function = cinch_abi_function();
  int good = dictionary(raw, 0) && dictionary(tagged, 1) && dictionary(object, 1) && dictionary(function, 1);
  good = good && ((uint64_t *)(uintptr_t)raw)[1] == 1;
  uint64_t expected = cinch_int_from_decimal("340282366920938463463374607431768211456", 39);
  good = good && cinch_int_cmp(((uint64_t *)(uintptr_t)tagged)[1], expected) == 0;
  cinch_drop(expected);
  uint64_t box = ((uint64_t *)(uintptr_t)object)[1];
  expected = cinch_int_from_decimal("18446744073709551616", 20);
  good = good && cinch_int_cmp(((uint64_t *)(uintptr_t)box)[0], expected) == 0;
  cinch_drop(expected);
  uint64_t f = ((uint64_t *)(uintptr_t)function)[1];
  good = good && ((((uint64_t *)(uintptr_t)f)[-1] >> 35) & 31) == 2;
  cinch_dup(f);
  uint64_t arg = cinch_int_from_decimal("2", 1), result = __apply(f, 1, &arg);
  expected = cinch_int_from_decimal("18446744073709551618", 20);
  good = good && cinch_int_cmp(result, expected) == 0;
  cinch_drop(result); cinch_drop(expected);
  cinch_drop(raw); cinch_drop(tagged); cinch_drop(object); cinch_drop(function);
  uint64_t shared = cinch_abi_shared(), *p = (uint64_t *)(uintptr_t)shared;
  uint64_t header = p[-1], shared_box = p[1];
  good = good && ((header >> 35) & 31) == 3 && p[0] == 4
    && (header >> 40) == (UINT64_C(15) << 8)
    && p[1] == p[2];
  uint64_t unit = 0, observer = p[3];
  cinch_dup(observer);
  uint64_t observed = __apply(observer, 1, &unit);
  good = good && observed == shared_box;
  cinch_drop(observed);
  uint64_t maker = p[4];
  cinch_dup(maker);
  uint64_t escaped = __apply(maker, 1, &unit);
  cinch_drop(shared);
  observed = __apply(escaped, 1, &unit);
  expected = cinch_int_from_decimal("18446744073709551616", 20);
  good = good && observed == shared_box
    && cinch_int_cmp(((uint64_t *)(uintptr_t)observed)[0], expected) == 0;
  cinch_drop(observed); cinch_drop(expected);
  return (int)cinch_exit_check(good ? 0 : 239);
}
"#).unwrap();
    let output = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
        .arg(dir.join("dictionaries.ll")).arg(dir.join("dictionaries.c")).arg(&runtime).args(["-lpthread", "-ldl", "-lm", "-o"]).arg(dir.join("dictionary-abi")).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let output = Command::new(dir.join("dictionary-abi")).env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").env("CINCH_HEAP_LIMIT", "32M").output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stderr).split_whitespace().any(|word| word == "leaked=0"));
    println!("C dictionary ABI: kind3, exact count/maps for Raw/TObj/Obj/closure values; {}", String::from_utf8_lossy(&output.stderr).trim());
    // Verify the physical ABI through C, including the anonymous tuple's
    // tag0 when its map matches a named tag1 constructor's map.
    std::fs::write(dir.join("input.source"), common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_162")).unwrap();
    let output = Command::new(&compiler).current_dir(&dir).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "ABI: {} {}", common::read_output(&dir, "output.diagnostics"), String::from_utf8_lossy(&output.stderr));
    let ir = common::read_output(&dir, "output.ll");
    assert!(ir.contains("define i32 @main(i32 %argc, ptr %argv)"));
    let mut ir = ir.replace("define i32 @main(i32 %argc, ptr %argv)", "define i32 @cinch_program_main(i32 %argc, ptr %argv)");
    let encode = |name: &str| cinch::interface::module_global("Main", name);
    let symbol = format!("cinch.typed.{}", encode("makePair"));
    ir.push_str(&format!("\ndefine i64 @cinch_abi_pair() {{\nentry:\n  %pair = call i64 @\"{symbol}\"()\n  ret i64 %pair\n}}\n"));
    let generic_symbol = format!("cinch.typed.{}", encode("makeGeneric"));
    ir.push_str(&format!("\ndefine i64 @cinch_abi_generic() {{\nentry:\n  %value = call i64 @\"{generic_symbol}\"()\n  ret i64 %value\n}}\n"));
    std::fs::write(dir.join("abi.ll"), ir).unwrap();
    std::fs::write(dir.join("abi.c"), r#"
#include <stdint.h>
extern uint64_t cinch_abi_pair(void);
extern uint64_t cinch_abi_generic(void);
extern void cinch_reclaim_enable(void);
extern void cinch_drop(uint64_t);
extern int64_t cinch_exit_check(int64_t);
static uint64_t tag(uint64_t word) { return (((uint64_t *)(uintptr_t)word)[-1] >> 40) & 255; }
static uint64_t layout(uint64_t word) { return ((uint64_t *)(uintptr_t)word)[-1] >> 40; }
int main(void) {
  cinch_reclaim_enable();
  uint64_t pair = cinch_abi_pair();
  uint64_t *fields = (uint64_t *)(uintptr_t)pair;
  uint64_t node = fields[0], leaf = fields[1];
  uint64_t *children = (uint64_t *)(uintptr_t)node;
  int good = tag(pair) == 0 && tag(node) == 1 && tag(leaf) == 0
    && children[0] == leaf && children[1] == leaf;
  uint64_t generic = cinch_abi_generic();
  uint64_t *boxes = (uint64_t *)(uintptr_t)generic;
  // Each specialization describes its own field: a raw Box counts
  // nothing, a tagged or object Box counts its one field.
  good = good && layout(boxes[0]) == 0 && layout(boxes[1]) == 256 && layout(boxes[2]) == 256
    && ((uint64_t *)(uintptr_t)boxes[0])[0] == 1;
  cinch_drop(pair);
  cinch_drop(generic);
  return (int)cinch_exit_check(good ? 0 : 149);
}
"#).unwrap();
    let output = Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
        .arg(dir.join("abi.ll")).arg(dir.join("abi.c")).arg(&runtime).args(["-lpthread", "-ldl", "-lm", "-o"]).arg(dir.join("abi-program")).output().unwrap();
    assert!(output.status.success(), "ABI link: {}", String::from_utf8_lossy(&output.stderr));
    let output = Command::new(dir.join("abi-program")).env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").output().unwrap();
    assert_eq!(output.status.code(), Some(0), "physical ABI: {}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stderr).split_whitespace().any(|word| word == "leaked=0"));
    println!("C ABI tags and aliases: exit0; {}", String::from_utf8_lossy(&output.stderr).trim());
    // An unsupported extended tuple must clear the preceding successful IR.
    std::fs::write(dir.join("input.source"), common::cinch_corpus::source("bootstrap_runtime_ir", "typed_runtime_numbers_preserve_exact_values_and_reclaim_owned_words_163")).unwrap();
    let output = Command::new(&compiler).current_dir(&dir).output().unwrap();
    assert_eq!(output.status.code(), Some(5), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(common::read_output(&dir, "output.diagnostics").contains("extended"));
    assert!(common::read_output(&dir, "output.ll").is_empty());
    // The former C64 refusal is now the positive first-escaped-tag case,
    // executed and leak-checked alongside the recursive and generic cases.
    common::cleanup(&producer);
    common::cleanup(&dir);
}

fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '\"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"),
            c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('\"'); out
}
