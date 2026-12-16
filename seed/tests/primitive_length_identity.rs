//! Length facts follow the checked primitive, including executable index witnesses.
mod common;

#[test]
fn fresh_primitive_declaration_supplies_stable_length_facts() {
    let dir=common::project("length_primitive_alias", &[("Main.cinch", common::cinch_corpus::source("primitive_length_identity", "fresh_primitive_declaration_supplies_stable_length_facts"))]);
    assert_eq!(common::run(&dir,"Main.cinch"),0);
    common::cleanup(&dir);
}

#[test]
fn primitive_index_witness_executes_the_operation_not_a_missing_global() {
    let dir=common::project("length_index_witness", &[("Main.cinch", common::cinch_corpus::source("primitive_length_identity", "primitive_index_witness_executes_the_operation_not_a_missing_global"))]);
    assert_eq!(common::run(&dir,"Main.cinch"),0);
    common::cleanup(&dir);
}

#[test]
fn allocation_promise_agrees_with_an_actual_primitive_alias() {
    let dir=common::project("length_allocation_promise", &[("Main.cinch", common::cinch_corpus::source("primitive_length_identity", "allocation_promise_agrees_with_an_actual_primitive_alias"))]);
    assert_eq!(common::run(&dir,"Main.cinch"),0);
    common::cleanup(&dir);
}

#[test]
fn same_spelled_ordinary_reader_cannot_supply_immutable_facts() {
    let dir=common::project("length_ordinary_reader", &[("Main.cinch", common::cinch_corpus::source("primitive_length_identity", "same_spelled_ordinary_reader_cannot_supply_immutable_facts"))]);
    let error=common::check(&dir,"Main.cinch").expect_err("ordinary mutable-content reader must not become the length primitive");
    assert!(error.contains("obligation") || error.contains("NonZero"),"{error}");
    common::cleanup(&dir);
}

#[test]
fn length_indices_reject_non_byte_carriers() {
    for carrier in ["Nat", "Int", "Bool"] {
        let source=common::cinch_corpus::fill(&common::cinch_corpus::source("primitive_length_identity", "length_indices_reject_non_byte_carriers"), &[("_n_carrier", &(carrier).to_string())]);
        let dir=common::project("length_wrong_carrier", &[("Main.cinch", &source)]);
        let error=common::check(&dir,"Main.cinch").expect_err("the actual observation operand must be Bytes");
        assert!(error.contains("Bytes") || error.contains("kind"),"{carrier}: {error}");
        common::cleanup(&dir);
    }
}

#[test]
fn primitive_indices_check_result_carriers_and_arity() {
    for index in ["extent b", "extent b b", "extent"] {
        let source=common::cinch_corpus::fill(&common::cinch_corpus::source("primitive_length_identity", "primitive_indices_check_result_carriers_and_arity"), &[("_n_index", &(index).to_string())]);
        let dir=common::project("length_wrong_result", &[("Main.cinch", &source)]);
        let error=common::check(&dir,"Main.cinch").expect_err("length is a unary Bytes -> Nat primitive");
        assert!(error.contains("type") || error.contains("carrier") || error.contains("kind"),"{index}: {error}");
        common::cleanup(&dir);
    }
}

#[test]
fn index_operands_use_forall_and_nested_application_carriers() {
    for signature in ["forall (n :: Nat). Mark (extent n)", "(f :: Nat -> Nat) -> (n :: Nat) -> Mark (extent (f n))"] {
        let source=common::cinch_corpus::fill(&common::cinch_corpus::source("primitive_length_identity", "index_operands_use_forall_and_nested_application_carriers"), &[("_n_signature", &(signature).to_string())]);
        let dir=common::project("length_wrong_nested_carrier", &[("Main.cinch", &source)]);
        let error=common::check(&dir,"Main.cinch").expect_err("nested observation operands retain actual declared carriers");
        assert!(error.contains("Bytes"),"{signature}: {error}");
        common::cleanup(&dir);
    }
}

#[test]
fn refined_byte_operands_and_polymorphic_helpers_keep_their_carriers() {
    let dir=common::project("length_typed_operands", &[("Main.cinch", common::cinch_corpus::source("primitive_length_identity", "refined_byte_operands_and_polymorphic_helpers_keep_their_carriers"))]);
    common::check(&dir,"Main.cinch").expect("refined Bytes and instantiated helper result are valid observation operands");
    common::cleanup(&dir);
}

#[test]
fn named_observation_refinements_check_the_defining_carrier_even_when_unused() {
    for carrier in ["Nat", "Int", "Bool", "Bytes"] {
        let source=common::cinch_corpus::fill(&common::cinch_corpus::source("primitive_length_identity", "named_observation_refinements_check_the_defining_carrier_even_when_unused"), &[("_n_carrier", &(carrier).to_string())]);
        let dir=common::project("length_named_carrier", &[("Main.cinch", &source)]);
        if carrier=="Bytes" { common::check(&dir,"Main.cinch").expect("a genuine byte observation is admissible over a Bytes binder"); }
        else { let error=common::check(&dir,"Main.cinch").expect_err("an unused refinement must still type its actual observation input"); assert!(error.contains("Bytes"),"{carrier}: {error}"); }
        common::cleanup(&dir);
    }
}
