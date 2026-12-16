//! Composition links owned declarations; captured syntax keeps source scope.
mod common;

use common::source_frontend::{check_sources, run_source};

#[track_caller]
fn run(source: &str) {
    assert_eq!(run_source(source).unwrap(), 42);
}
#[track_caller]
fn refuses(source: &str, needle: &str) {
    let error = check_sources(source, "declaration-composition.cinch").err().expect("must refuse").to_string();
    assert!(error.contains(needle), "{error}");
}

#[test]
fn composed_protocol_states_and_transitions_use_actual_owned_members() {
    let source = format!("{}\n{}", include_str!("../../experiments/malleable-syntax/libraries/protocol-syntax.cinch"), common::cinch_corpus::source("syntax_declaration_composition", "composed_protocol_states_and_transitions_use_actual_owned_members"));
    run(&source);
    refuses(&source.replace("confirm (authorize (Offered 0))", "confirm (Offered 0)"), common::cinch_corpus::source("syntax_declaration_composition", "composed_protocol_states_and_transitions_use_actual_owned_members_2"));
    let absent = source.replace("(confirm, Pending, Complete)", "(confirm, Pending, Missing)")
        .replace("", common::cinch_corpus::source("syntax_declaration_composition", "composed_protocol_states_and_transitions_use_actual_owned_members_3"));
    refuses(&absent, "no owned");
}

#[test]
fn syntax_sequence_readers_preserve_lexical_captures_and_nested_delimiters() {
    let source = common::cinch_corpus::source("syntax_declaration_composition", "syntax_sequence_readers_preserve_lexical_captures_and_nested_delimiters");
    run(source);
    refuses(&source.replace("((value), ((\"comma, in text\", [1, 2])))", "[]"), "expected two captured operands");
}

#[test]
fn syntax_name_is_descriptive_and_does_not_acquire_a_private_definition() {
    refuses(common::cinch_corpus::source("syntax_declaration_composition", "syntax_name_is_descriptive_and_does_not_acquire_a_private_definition"), "not an owned member");
}

#[test]
fn linking_a_type_refuses_dangling_constructor_references_instead_of_rebinding_them() {
    refuses(common::cinch_corpus::source("syntax_declaration_composition", "linking_a_type_refuses_dangling_constructor_references_instead_of_rebinding_them"), "unbound owned member");
}

#[test]
fn linking_refuses_ambiguous_context_members() {
    refuses(common::cinch_corpus::source("syntax_declaration_composition", "linking_refuses_ambiguous_context_members"), "ambiguous owned declaration member");
}

#[test]
fn native_syntax_readers_and_errors_keep_the_compile_time_boundary() {
    refuses(common::cinch_corpus::source("syntax_declaration_composition", "native_syntax_readers_and_errors_keep_the_compile_time_boundary"), "compile-time only");
    refuses(common::cinch_corpus::source("syntax_declaration_composition", "native_syntax_readers_and_errors_keep_the_compile_time_boundary_2"), "produces List Syntax");
}

#[test]
fn machine_payload_types_and_transition_handlers_keep_caller_bindings() {
    let source = format!("{}\n{}", include_str!("../../experiments/malleable-syntax/libraries/machine-syntax.cinch"), common::cinch_corpus::source("syntax_declaration_composition", "machine_payload_types_and_transition_handlers_keep_caller_bindings"));
    run(&source);
    refuses(&source.replace("submit (review (Editing (Payload 40)))", "submit (Editing (Payload 40))"), common::cinch_corpus::source("syntax_declaration_composition", "machine_payload_types_and_transition_handlers_keep_caller_bindings_2"));
    refuses(&source.replace("Reviewing, transform)", "Reviewing, (\\value -> True))"), common::cinch_corpus::source("syntax_declaration_composition", "machine_payload_types_and_transition_handlers_keep_caller_bindings_3"));
}

#[test]
fn specializing_owned_types_preserves_private_source_types_across_insertions() {
    let source = common::cinch_corpus::source("syntax_declaration_composition", "specializing_owned_types_preserves_private_source_types_across_insertions");
    run(source);
    refuses(&source.replace("Wrapped (make 42)", "Wrapped (Payload True :: Payload)"), common::cinch_corpus::source("syntax_declaration_composition", "specializing_owned_types_preserves_private_source_types_across_insertions_2"));
    refuses(&source.replace("(sym-to-name 'Slot) payload", "(sym-to-name 'Payload) payload"), "not an owned opaque type slot");
}

#[test]
fn opaque_type_quotation_renames_owned_uses_without_capturing_source_names() {
    run(common::cinch_corpus::source("syntax_declaration_composition", "opaque_type_quotation_renames_owned_uses_without_capturing_source_names"));
}

#[test]
fn combined_groups_can_be_reused_and_renamed_without_retargeting_other_instances() {
    run(common::cinch_corpus::source("syntax_declaration_composition", "combined_groups_can_be_reused_and_renamed_without_retargeting_other_instances"));
}

#[test]
fn captured_type_constructors_specialize_higher_kinded_slots_under_forall() {
    let source = common::cinch_corpus::source("syntax_declaration_composition", "captured_type_constructors_specialize_higher_kinded_slots_under_forall");
    run(source);
    refuses(&source.replace("declare!((List))", "declare!((Bool))"), "unknown type Bool");
}

#[test]
fn linking_within_one_possessed_group_follows_its_instantiated_anchors() {
    run(common::cinch_corpus::source("syntax_declaration_composition", "linking_within_one_possessed_group_follows_its_instantiated_anchors"));
}
