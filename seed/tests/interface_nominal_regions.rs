//! Explicit declaration-owned Region roles survive nominal contracts and source deletion.
mod common;

use cinch::interface::Iface;
use std::collections::BTreeMap;
use std::path::Path;

/// Check genuine source and retain the exact interfaces produced by the selected compiler.
fn producer() -> (std::path::PathBuf, Vec<Iface>) {
    let dir = common::project("nominal_region_producer", &[
        ("Producer.cinch", include_str!("fixtures/nominal-region-contracts.cinch")),
    ]);
    let interfaces = common::check_interfaces(&dir, "Producer.cinch")
        .expect("check explicit nominal Region declarations");
    (dir, interfaces)
}

/// Require public and private contracts to retain the same defining parameter telescope.
#[test]
fn explicit_nominal_region_headers_and_resolved_reexports_agree() {
    let (dir, interfaces) = producer();
    cinch::interface::verify_chain(&interfaces).unwrap();
    let owner = interfaces.iter().find(|iface| iface.module == "RegionOwner").unwrap();
    let facade = interfaces.iter().find(|iface| iface.module == "RegionFacade").unwrap();
    for (name, alias, function) in [
        ("Carrier", "Handle", "run"), ("Phantom", "EmptyHandle", "keep-phantom"),
        ("Envelope", "Envelope", "keep-envelope"), ("Observed", "Observed", "keep-observed"),
        ("Mark", "Mark", "keep-mark"),
    ] {
        let header = owner.exports.types.iter().find(|row| row.name == name).unwrap();
        let exported = facade.exports.types.iter().find(|row| row.name == alias).unwrap();
        assert_eq!(header.parameters[0].kind, "Region", "{name}");
        assert_eq!(exported.identity, header.identity);
        assert_eq!(exported.parameters, header.parameters);
        let value = owner.exports.values.iter().find(|row| row.name == function).unwrap();
        let resolved = value.resolved.as_ref().expect(function);
        let nominal = resolved.nominals.iter().find(|row| row.identity == header.identity).unwrap();
        assert_eq!(nominal.parameters, header.parameters, "{function}");
        assert!(resolved.scheme.contains("r: Region"), "{}", resolved.scheme);
        let exported_name = if function == "run" { "invoke" } else { function };
        assert_eq!(facade.exports.values.iter().find(|row| row.name == exported_name).unwrap().resolved, value.resolved);
        assert_eq!(Iface::from_json(&owner.to_json()).unwrap(), *owner);
    }
    let phantom = owner.exports.types.iter().find(|row| row.name == "Phantom").unwrap();
    assert!(phantom.parameters[0].implicit, "erasure and implicitness are independent roles");
    assert!(owner.exports.values.iter().find(|row| row.name == "open-run").unwrap().resolved.is_none(),
        "a nominal role must not grant open-row transport authority");
    let legacy = owner.exports.types.iter().find(|row| row.name == "Legacy").unwrap();
    assert_eq!(legacy.parameters[0].kind, "Type", "unannotated legacy headers are never restamped");
    let legacy_use = owner.exports.values.iter().find(|row| row.name == "legacy-use").unwrap().resolved.as_ref().unwrap();
    assert!(legacy_use.scheme.contains("r: Region") && legacy_use.scheme.contains("Mut r"), "{}", legacy_use.scheme);
    assert_eq!(legacy_use.nominals.iter().find(|row| row.identity == "RegionOwner.Legacy").unwrap().parameters,
        legacy.parameters, "the function's latent identity cannot rewrite its defining nominal header");
    for (name, binder) in [("keep-runtime-identity", "runtime: Region"), ("keep-io", "r: Region")] {
        let resolved = owner.exports.values.iter().find(|row| row.name == name).unwrap().resolved.as_ref().expect(name);
        assert!(resolved.scheme.contains(binder), "{}", resolved.scheme);
    }
    common::cleanup(&dir);
}

/// Sibling quantifiers and separate declarations may reuse a spelling without sharing its role.
#[test]
fn nominal_region_kind_notes_stay_with_their_lexical_binders() {
    let source = common::cinch_corpus::source("interface_nominal_regions", "nominal_region_kind_notes_stay_with_their_lexical_binders");
    let dir = common::project("nominal_region_lexical_scopes", &[("Main.cinch", source)]);
    let interfaces = common::check_interfaces(&dir, "Main.cinch").expect("independent binders do not share kind notes");
    let main = interfaces.iter().find(|row| row.module == "Main").unwrap();
    for (name, expected) in [("region-first", "r: Region"), ("type-second", "r: Type"), ("region-third", "r: Region")] {
        let value = main.exports.values.iter().find(|row| row.name == name).unwrap().resolved.as_ref().unwrap();
        assert!(value.scheme.contains(expected), "{name}: {}", value.scheme);
    }
    common::cleanup(&dir);
    for body in [
        common::cinch_corpus::source("interface_nominal_regions", "nominal_region_kind_notes_stay_with_their_lexical_binders_2"),
        common::cinch_corpus::source("interface_nominal_regions", "nominal_region_kind_notes_stay_with_their_lexical_binders_3"),
    ] {
        let input = common::cinch_corpus::fill(&common::cinch_corpus::source("interface_nominal_regions", "nominal_region_kind_notes_stay_with_their_lexical_binders_4"), &[("_n_body", &(body).to_string())]);
        let dir = common::project("nominal_region_shadow_refusal", &[("Main.cinch", &input)]);
        let error = common::check(&dir, "Main.cinch").expect_err("nested forall shadowing remains refused");
        assert!(error.contains("shadows a type variable already in scope"), "{error}");
        common::cleanup(&dir);
    }
}

/// Reject incompatible explicit source roles before any interface is published.
#[test]
fn explicit_nominal_region_parameters_refuse_type_index_and_owner_confusion() {
    for (name, declaration) in [
        ("region as a field type", common::cinch_corpus::source("interface_nominal_regions", "explicit_nominal_region_parameters_refuse_type_index_and_owner_confusion")),
        ("Type as a mutation identity", common::cinch_corpus::source("interface_nominal_regions", "explicit_nominal_region_parameters_refuse_type_index_and_owner_confusion_2")),
        ("concrete type as a region", common::cinch_corpus::source("interface_nominal_regions", "explicit_nominal_region_parameters_refuse_type_index_and_owner_confusion_3")),
        ("explicit Type as a region", common::cinch_corpus::source("interface_nominal_regions", "explicit_nominal_region_parameters_refuse_type_index_and_owner_confusion_4")),
        ("checked role cannot also be a value type", common::cinch_corpus::source("interface_nominal_regions", "explicit_nominal_region_parameters_refuse_type_index_and_owner_confusion_5")),
        ("region as an explicit Type argument", common::cinch_corpus::source("interface_nominal_regions", "explicit_nominal_region_parameters_refuse_type_index_and_owner_confusion_6")),
        ("region as an index", common::cinch_corpus::source("interface_nominal_regions", "explicit_nominal_region_parameters_refuse_type_index_and_owner_confusion_7")),
        ("region as a higher kind", common::cinch_corpus::source("interface_nominal_regions", "explicit_nominal_region_parameters_refuse_type_index_and_owner_confusion_8")),
        ("duplicate role binder", common::cinch_corpus::source("interface_nominal_regions", "explicit_nominal_region_parameters_refuse_type_index_and_owner_confusion_9")),
    ] {
        let documented = declaration.lines().map(|line| {
            let line = line.strip_prefix("  ").unwrap_or(line);
            if line.contains(" :: ") || line.trim_start().starts_with("data ") {
                let indentation = &line[..line.len() - line.trim_start().len()];
                format!("{indentation}-- | Exercise a declaration-owned role refusal.\n{line}")
            } else { line.to_owned() }
        }).collect::<Vec<_>>().join("\n");
        let documented = documented.lines().map(|line| format!("  {line}")).collect::<Vec<_>>().join("\n");
        let source = format!("-- | Refuse an inconsistent nominal role.\n{documented}\n");
        let dir = common::project("nominal_region_refusal", &[("Main.cinch", &source)]);
        let error = common::check(&dir, "Main.cinch").expect_err(name);
        assert!(error.contains("kind") || error.contains("region") || error.contains("identity") || error.contains("duplicate"),
            "{name}: {error}");
        common::cleanup(&dir);
    }
}

/// Write complete dependency hashes without changing any defining nominal contract.
fn manifest(directory: &Path, interfaces: &[Iface]) {
    let mut rows = Vec::new();
    std::fs::create_dir_all(directory.join("interfaces")).unwrap();
    for interface in interfaces.iter().filter(|row| row.module != "Main") {
        let path = directory.join("interfaces").join(format!("{}.cinchif", interface.module));
        std::fs::write(&path, interface.to_json()).unwrap();
        rows.push(serde_json::json!([interface.module, interface.iface_hash(), path]));
    }
    std::fs::write(directory.join("interfaces.json"), serde_json::json!({"schema":1,"interfaces":rows}).to_string()).unwrap();
}

/// Keep mutated test contracts hash-coherent so refusal measures their actual meaning.
fn rehash(interfaces: &mut [Iface]) {
    for _ in 0..3 {
        let hashes: BTreeMap<_, _> = interfaces.iter().map(|row| (row.module.clone(), row.iface_hash())).collect();
        for interface in interfaces.iter_mut() {
            for dependency in &mut interface.imports { dependency.iface_hash = hashes[&dependency.module].clone(); }
        }
    }
    cinch::interface::verify_chain(interfaces).expect("mutated tests retain a coherent dependency hash closure");
}

/// Recheck genuine source-absent metadata, including the historical inconsistent-header refusal.
#[test]
fn compiled_native_checker_reads_source_absent_nominal_region_roles() {
    let (source, interfaces) = producer();
    let consumer = common::project("nominal_region_native_consumer", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.ImportedPreconditions.cinch")),
    ]);
    let executable = common::build(&consumer, "Main.cinch", "nominal-region-checker")
        .expect("build actual Native interface checker");
    manifest(&consumer, &interfaces);
    std::fs::remove_file(source.join("Producer.cinch")).unwrap();
    assert!(!consumer.join("RegionOwner.cinch").exists());
    for (name, body, status) in [
        ("closed mutation through alias", common::cinch_corpus::source("interface_nominal_regions", "compiled_native_checker_reads_source_absent_nominal_region_roles"), 0),
        ("qualified reexport retains owner", common::cinch_corpus::source("interface_nominal_regions", "compiled_native_checker_reads_source_absent_nominal_region_roles_2"), 0),
        ("pure alias retains role", common::cinch_corpus::source("interface_nominal_regions", "compiled_native_checker_reads_source_absent_nominal_region_roles_3"), 0),
        ("abstract explicit role", common::cinch_corpus::source("interface_nominal_regions", "compiled_native_checker_reads_source_absent_nominal_region_roles_4"), 0),
        ("different identities", common::cinch_corpus::source("interface_nominal_regions", "compiled_native_checker_reads_source_absent_nominal_region_roles_5"), 4),
        ("ordinary type is not a region", common::cinch_corpus::source("interface_nominal_regions", "compiled_native_checker_reads_source_absent_nominal_region_roles_6"), 4),
        ("legacy Type header remains authoritative", common::cinch_corpus::source("interface_nominal_regions", "compiled_native_checker_reads_source_absent_nominal_region_roles_7"), 4),
    ] {
        let import = if body.contains("Qualified.") { common::cinch_corpus::source("interface_nominal_regions", "compiled_native_checker_reads_source_absent_nominal_region_roles_10") } else { common::cinch_corpus::source("interface_nominal_regions", "compiled_native_checker_reads_source_absent_nominal_region_roles_11") };
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("interface_nominal_regions", "compiled_native_checker_reads_source_absent_nominal_region_roles_8"), &[("_n_import", &(import).to_string()), ("_n_body", &(body).to_string())]);
        std::fs::write(consumer.join("source.cinch"), source).unwrap();
        let output = std::process::Command::new(&executable).current_dir(&consumer).output().unwrap();
        let report = common::read_output(&consumer, "imported-report.txt");
        assert_eq!(output.status.code(), Some(status), "{name}: {report}\n{}", String::from_utf8_lossy(&output.stderr));
        if status == 0 { assert!(report.is_empty(), "{name}: {report}"); }
    }
    // A changed defining header gets fresh dependency hashes, not new authority.
    let mut changed = interfaces.clone();
    let owner = changed.iter_mut().find(|row| row.module == "RegionOwner").unwrap();
    owner.exports.types.iter_mut().find(|row| row.name == "Carrier").unwrap().parameters[0].kind = "Type".into();
    rehash(&mut changed);
    manifest(&consumer, &changed);
    std::fs::write(consumer.join("source.cinch"), common::cinch_corpus::source("interface_nominal_regions", "compiled_native_checker_reads_source_absent_nominal_region_roles_9")).unwrap();
    let output = std::process::Command::new(&executable).current_dir(&consumer).output().unwrap();
    assert_eq!(output.status.code(), Some(4), "the defining public Type role must refuse a Region argument during elaboration");
    let report = common::read_output(&consumer, "imported-report.txt");
    assert!(report.contains("kind mismatch"), "public-header role refusal: {report}");

    // Contradictory private mentions are a distinct loader-stage boundary.
    let mut inconsistent = interfaces.clone();
    let owner = inconsistent.iter_mut().find(|row| row.module == "RegionOwner").unwrap();
    let run = owner.exports.values.iter_mut().find(|row| row.name == "run").unwrap();
    let carrier = run.resolved.as_mut().unwrap().nominals.iter_mut()
        .find(|row| row.identity == "RegionOwner.Carrier").unwrap();
    carrier.parameters[0].kind = "Type".into();
    rehash(&mut inconsistent);
    manifest(&consumer, &inconsistent);
    std::fs::remove_file(consumer.join("imported-report.txt")).unwrap();
    let output = std::process::Command::new(&executable).current_dir(&consumer).output().unwrap();
    assert_eq!(output.status.code(), Some(90), "the loader must refuse contradictory private nominal contracts before elaboration");
    assert!(!consumer.join("imported-report.txt").exists(), "loader refusal must precede elaboration reporting");
    common::cleanup(&source);
    common::cleanup(&consumer);
}
