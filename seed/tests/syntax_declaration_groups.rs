//! Native declaration instantiation follows opaque ownership, never text.
mod common;

use common::source_frontend::{check_source_interfaces, check_sources, run_source};

#[track_caller]
fn run(source: &str) {
    assert_eq!(run_source(source).unwrap(), 42);
}

#[track_caller]
fn refuses(source: &str, needle: &str) {
    let error = check_sources(source, "declaration-group.cinch").err().expect("must refuse").to_string();
    assert!(error.contains(needle), "{error}");
}

#[test]
fn native_group_renames_record_type_constructor_and_sibling_references() {
    run(common::cinch_corpus::source("syntax_declaration_groups", "native_group_renames_record_type_constructor_and_sibling_references"));
}

#[test]
fn one_native_group_can_be_instantiated_twice_without_retargeting_the_first() {
    run(common::cinch_corpus::source("syntax_declaration_groups", "one_native_group_can_be_instantiated_twice_without_retargeting_the_first"));
}

#[test]
fn native_group_renames_data_constructor_patterns_recursion_and_annotations() {
    run(common::cinch_corpus::source("syntax_declaration_groups", "native_group_renames_data_constructor_patterns_recursion_and_annotations"));
}

#[test]
fn native_group_rename_preserves_private_helpers_and_caller_captures() {
    run(common::cinch_corpus::source("syntax_declaration_groups", "native_group_rename_preserves_private_helpers_and_caller_captures"));
}

#[test]
fn declaration_bindings_survive_a_nested_code_quotation_and_later_instantiation() {
    run(common::cinch_corpus::source("syntax_declaration_groups", "declaration_bindings_survive_a_nested_code_quotation_and_later_instantiation"));
}

#[test]
fn stage_body_macro_calls_share_nullary_and_unary_empty_argument_rules() {
    let source = common::cinch_corpus::source("syntax_declaration_groups", "stage_body_macro_calls_share_nullary_and_unary_empty_argument_rules");
    run(source);
    refuses(&source.replace("maker!()", "maker!(unexpected)"), "takes 0 token-tree");
    run(&source.replace("macro maker :: Code Int", "macro maker :: Syntax -> Code Int")
        .replace("macro maker = [|", "macro maker ignored = [|"));
    // A stage-body macro call returns Code; it does not execute that code or
    // erase its phase boundary to obtain a function returning Declarations.
    refuses(common::cinch_corpus::source("syntax_declaration_groups", "stage_body_macro_calls_share_nullary_and_unary_empty_argument_rules_2"), common::cinch_corpus::source("syntax_declaration_groups", "stage_body_macro_calls_share_nullary_and_unary_empty_argument_rules_3"));
}

#[test]
fn native_group_cannot_acquire_a_private_helper_by_selecting_its_name() {
    let source = common::cinch_corpus::source("syntax_declaration_groups", "native_group_cannot_acquire_a_private_helper_by_selecting_its_name");
    refuses(source, "not an owned member");
}

#[test]
fn native_group_exports_follow_owned_renames_without_exporting_private_constructors() {
    let source = common::cinch_corpus::source("syntax_declaration_groups", "native_group_exports_follow_owned_renames_without_exporting_private_constructors");
    run(source);
    refuses(&source.replace("Wire.create 42", "Wire.Wrap 42"), "unknown constructor Wire.Wrap");
}

#[test]
fn native_group_operator_references_and_exported_fixity_follow_the_owned_member() {
    let source = common::cinch_corpus::source("syntax_declaration_groups", "native_group_operator_references_and_exported_fixity_follow_the_owned_member");
    run(source);
    let interfaces = check_source_interfaces(source, "owned-fixity.cinch").unwrap();
    let main = interfaces.iter().find(|interface| interface.module == "Main").unwrap();
    assert!(main.exports.fixities.iter().any(|fixity| fixity.op == "<%>" && fixity.assoc == "right" && fixity.prec == 6));
    // The unrelated source operator and its fixity keep their own identity.
    assert!(main.exports.fixities.iter().any(|fixity| fixity.op == "<#>" && fixity.assoc == "right" && fixity.prec == 6));
}

#[test]
fn native_group_renaming_keeps_ordinary_checks_and_phase_barriers() {
    let source = common::cinch_corpus::source("syntax_declaration_groups", "native_group_renaming_keeps_ordinary_checks_and_phase_barriers");
    refuses(source, common::cinch_corpus::source("syntax_declaration_groups", "native_group_renaming_keeps_ordinary_checks_and_phase_barriers_5"));
    refuses(&source.replace("Envelope))", "Int))"), "builtin type name");
    refuses(&source.replace("Envelope))", "envelope))"), "constructor identifier");
    refuses(common::cinch_corpus::source("syntax_declaration_groups", "native_group_renaming_keeps_ordinary_checks_and_phase_barriers_2"), "identifier kind");
    refuses(common::cinch_corpus::source("syntax_declaration_groups", "native_group_renaming_keeps_ordinary_checks_and_phase_barriers_3"), "builtin type name");
    refuses(common::cinch_corpus::source("syntax_declaration_groups", "native_group_renaming_keeps_ordinary_checks_and_phase_barriers_4"), "compile-time");
}

#[test]
fn binary_format_is_a_native_group_with_definition_helpers_and_source_operands() {
    let source = format!("{}\n{}\n{}", include_str!("../../experiments/malleable-syntax/libraries/Binary.cinch"),
        include_str!("../../experiments/malleable-syntax/libraries/format-syntax.cinch"), common::cinch_corpus::source("syntax_declaration_groups", "binary_format_is_a_native_group_with_definition_helpers_and_source_operands"));
    run(&source);
}
