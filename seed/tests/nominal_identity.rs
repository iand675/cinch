mod common;
use common::source_frontend::{check_sources, run_source};

fn refuses(source: &str) {
    let error = check_sources(source, "nominal-identity.cinch")
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("A.Token") && error.contains("B.Token"),
        "{error}"
    );
}

#[test]
fn checked_quotation_cannot_change_its_nominal_owner() {
    refuses(include_str!(
        "../../experiments/malleable-syntax/regressions/nominal-identity.cinch"
    ));
}

#[test]
fn ordinary_functions_cannot_unify_same_spelled_types_from_different_modules() {
    refuses(
        common::cinch_corpus::source("nominal_identity", "ordinary_functions_cannot_unify_same_spelled_types_from_different_modules"),
    );
}

#[test]
fn a_macro_private_type_keeps_its_identity_when_the_caller_declares_the_same_name() {
    let source = common::cinch_corpus::source("nominal_identity", "a_macro_private_type_keeps_its_identity_when_the_caller_declares_the_same_name");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn type_aliases_and_reexports_preserve_the_defining_nominal_owner() {
    let source = common::cinch_corpus::source("nominal_identity", "type_aliases_and_reexports_preserve_the_defining_nominal_owner");
    assert_eq!(
        run_source(source).unwrap(),
        42
    );
}

#[test]
fn same_named_records_keep_their_field_types_and_representations() {
    let source = common::cinch_corpus::source("nominal_identity", "same_named_records_keep_their_field_types_and_representations");
    assert_eq!(
        run_source(source).unwrap(),
        0
    );
}

#[test]
fn imported_interfaces_record_the_actual_type_owner() {
    let dir = common::project("nominal_owner", &[
        ("A.cinch", common::cinch_corpus::source("nominal_identity", "imported_interfaces_record_the_actual_type_owner")),
        ("B.cinch", common::cinch_corpus::source("nominal_identity", "imported_interfaces_record_the_actual_type_owner_2")),
        ("Main.cinch", common::cinch_corpus::source("nominal_identity", "imported_interfaces_record_the_actual_type_owner_3")),
    ]);
    common::check(&dir, "Main.cinch").unwrap();
    let iface = common::project_interface(&dir, "Main.cinch", "A");
    let make = iface
        .exports
        .values
        .iter()
        .find(|v| v.name == "make")
        .unwrap();
    assert!(make.scheme.contains("A.Token"), "{}", make.scheme);
    std::fs::write(dir.join("Main.cinch"), common::cinch_corpus::source("nominal_identity", "imported_interfaces_record_the_actual_type_owner_4")).unwrap();
    let error = common::check(&dir, "Main.cinch").unwrap_err();
    assert!(
        error.contains("A.Token") && error.contains("B.Token"),
        "{error}"
    );
    common::cleanup(&dir);
}

#[test]
fn familiar_module_names_cannot_grant_new_types_intrinsic_identity() {
    let functor = common::cinch_corpus::fill(&common::cinch_corpus::source("nominal_identity", "familiar_module_names_cannot_grant_new_types_intrinsic_identity"), &[("_p0", &(include_str!("../prelude/category/functor.cinch")).to_string())]);
    let applicative = common::cinch_corpus::fill(&common::cinch_corpus::source("nominal_identity", "familiar_module_names_cannot_grant_new_types_intrinsic_identity_2"), &[("_p0", &(include_str!("../prelude/category/applicative.cinch")).to_string())]);
    let dir = common::project("base_module_nominals", &[
        ("Functor.cinch", &functor), ("Applicative.cinch", &applicative),
        ("Main.cinch", common::cinch_corpus::source("nominal_identity", "familiar_module_names_cannot_grant_new_types_intrinsic_identity_3")),
    ]);
    let error = common::check(&dir, "Main.cinch").unwrap_err();
    assert!(
        error.contains("Category.Functor.Token") && error.contains("Category.Applicative.Token"),
        "{error}"
    );
    common::cleanup(&dir);
}
