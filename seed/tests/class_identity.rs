mod common;

#[test]
fn a_local_data_type_can_shadow_a_legacy_signature_spelling() {
    let dir = common::project("class_data_spelling", &[("Main.cinch", common::cinch_corpus::source("class_identity", "a_local_data_type_can_shadow_a_legacy_signature_spelling"))]);
    assert_eq!(common::run(&dir, "Main.cinch"), 37);
    common::cleanup(&dir);
}

#[test]
fn distinct_declaring_classes_with_the_same_name_select_their_own_instances() {
    let dir = common::project("class_identity", &[("Main.cinch", common::cinch_corpus::source("class_identity", "distinct_declaring_classes_with_the_same_name_select_their_own_instances"))]);
    assert_eq!(common::run(&dir, "Main.cinch"), 43);
    common::cleanup(&dir);
}

#[test]
fn evidence_for_another_declaring_class_is_rejected() {
    let source = common::cinch_corpus::source("class_identity", "evidence_for_another_declaring_class_is_rejected");
    let dir = common::project("wrong_class_evidence", &[("Main.cinch", source)]);
    assert!(common::check(&dir, "Main.cinch").is_err());
    common::cleanup(&dir);
}
