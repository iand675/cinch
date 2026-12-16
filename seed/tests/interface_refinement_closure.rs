//! Real definition-site closure for private refinements in exported values.
mod common;
use cinch::interface::{Iface, SCHEMA_VERSION};

#[test]
fn private_refinement_contracts_survive_value_only_facades() {
    let dir = common::project("private_refinement_closure", &[
        ("A.cinch", common::cinch_corpus::source("interface_refinement_closure", "private_refinement_contracts_survive_value_only_facades")),
        ("Facade.cinch", common::cinch_corpus::source("interface_refinement_closure", "private_refinement_contracts_survive_value_only_facades_3")),
        ("Main.cinch", common::cinch_corpus::source("interface_refinement_closure", "private_refinement_contracts_survive_value_only_facades_2")),
    ]);
    common::check(&dir, "Main.cinch").expect("emit actual private refinement contracts");
    let read = |name: &str| common::project_interface(&dir, "Main.cinch", name);
    let a = read("A");
    let facade = read("Facade");
    assert_eq!(a.schema, SCHEMA_VERSION);
    assert!(a.exports.types.is_empty() && facade.exports.types.is_empty(), "private contract closure must not export source names");
    let get = |iface: &Iface, name: &str| iface.exports.values.iter().find(|v| v.name == name).unwrap().resolved.clone().expect("resolved defining refinement");
    let bounded = get(&a, "bounded");
    assert_eq!(get(&facade, "one"), bounded);
    assert_eq!(get(&facade, "wide"), get(&a, "widen"));
    assert_eq!(bounded.nominals.len(), 1);
    let window = &bounded.nominals[0];
    assert_eq!(window.identity, "A.Window");
    assert_eq!(window.kind, "refinement");
    assert!(window.constructors.is_none());
    assert_eq!(window.parameters.iter().map(|p| (p.name.as_str(), p.kind.as_str())).collect::<Vec<_>>(), [("lo", "Int"), ("hi", "Int"), ("a", "Type")]);
    let template = window.refinement.as_ref().unwrap();
    assert_eq!(template.binder, "x");
    assert_eq!(template.carrier, "a");
    assert!(template.predicate.contains("lo <= x") && template.predicate.contains("x <= hi"));
    let positive = get(&facade, "pos");
    assert_eq!(positive.nominals[0].identity, "A.Positive");
    assert_eq!(positive.nominals[0].refinement.as_ref().unwrap().carrier, "Nat");
    assert_eq!(Iface::from_json(&facade.to_json()).unwrap(), facade);
    let mut changed = facade.clone();
    changed.exports.values.iter_mut().find(|v| v.name == "one").unwrap().resolved.as_mut().unwrap().nominals[0].refinement.as_mut().unwrap().predicate = "lo < x && x < hi".into();
    assert_ne!(changed.iface_hash(), facade.iface_hash(), "private predicate changes invalidate consumers");
    for mutation in 0..4 {
        let mut malformed = facade.clone();
        let row = &mut malformed.exports.values.iter_mut().find(|v| v.name == "one").unwrap().resolved.as_mut().unwrap().nominals[0];
        match mutation {
            0 => row.refinement = None,
            1 => row.constructors = Some(vec![]),
            2 => row.refinement.as_mut().unwrap().binder = "lo".into(),
            _ => row.kind = "opaque".into(),
        }
        assert!(Iface::from_json(&malformed.to_json()).is_err(), "malformed defining template {mutation}");
    }
    common::cleanup(&dir);
}

#[test]
fn list_refinement_contracts_keep_the_checked_carrier_and_predicate() {
    let dir = common::project("list_refinement_closure", &[
        ("A.cinch", common::cinch_corpus::source("interface_refinement_closure", "list_refinement_contracts_keep_the_checked_carrier_and_predicate")),
        ("Facade.cinch", common::cinch_corpus::source("interface_refinement_closure", "list_refinement_contracts_keep_the_checked_carrier_and_predicate_3")),
        ("Main.cinch", common::cinch_corpus::source("interface_refinement_closure", "list_refinement_contracts_keep_the_checked_carrier_and_predicate_2")),
    ]);
    common::check(&dir, "Main.cinch").expect("emit the checked list refinement");
    let read = |name: &str| common::project_interface(&dir, "Main.cinch", name);
    let owner = read("A");
    let facade = read("Facade");
    let template = owner.exports.types.iter().find(|row| row.name == "NonEmpty").unwrap().refinement.as_ref().unwrap();
    assert_eq!(template.carrier, "data/core.List a");
    assert_eq!(template.predicate, "NotNull xs");
    let contract = facade.exports.values.iter().find(|row| row.name == "contents").unwrap().resolved.as_ref().unwrap();
    assert!(facade.exports.types.is_empty());
    assert!(contract.nominals.iter().any(|row| row.identity == "data/core.List" && row.kind == "data"));
    let refinement = contract.nominals.iter().find(|row| row.identity == "A.NonEmpty").unwrap();
    assert_eq!(refinement.refinement.as_ref(), Some(template));
    common::cleanup(&dir);
}

#[test]
fn private_ascii_alias_retains_its_string_carrier_without_exporting_the_alias() {
    let dir = common::project("ascii_refinement_closure", &[
        ("A.cinch", common::cinch_corpus::source("interface_refinement_closure", "private_ascii_alias_retains_its_string_carrier_without_exporting_the_alias")),
        ("Main.cinch", common::cinch_corpus::source("interface_refinement_closure", "private_ascii_alias_retains_its_string_carrier_without_exporting_the_alias_2")),
    ]);
    common::check(&dir, "Main.cinch").expect("check an ASCII alias");
    let owner = common::project_interface(&dir, "Main.cinch", "A");
    assert!(owner.exports.types.is_empty());
    let value = owner.exports.values.iter().find(|v| v.name == "as-text").unwrap();
    let scheme = value.resolved.as_ref().expect("private ASCII predicate");
    let plain = scheme.nominals.iter().find(|n| n.identity == "A.Plain").unwrap();
    let template = plain.refinement.as_ref().unwrap();
    assert_eq!(template.carrier, "data/string.String");
    assert_eq!(template.predicate, "Ascii s");
    assert!(scheme.nominals.iter().any(|n| n.identity == "data/string.String"));
    common::cleanup(&dir);
}
