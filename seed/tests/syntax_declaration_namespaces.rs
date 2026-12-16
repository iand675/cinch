//! Owned declarations carry both their binding identity and their contracts.
mod common;

use common::source_frontend::{check_sources, run_source, run_source_objects};

#[track_caller]
fn run(source: &str) {
    assert_eq!(run_source(source).unwrap(), 42);
}

#[track_caller]
fn refuses(source: &str, needle: &str) {
    let error = check_sources(source, "declaration-namespaces.cinch").err().expect("must refuse").to_string();
    assert!(error.contains(needle), "{error}");
}

fn c_object(name: &str, source: &str) -> std::path::PathBuf {
    let scratch = std::env::temp_dir().join(format!("cinch-owned-foreign-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let fixture = scratch.join("fixture.c");
    let object = scratch.join("fixture.o");
    std::fs::write(&fixture, source).unwrap();
    let clang = std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into());
    let status = std::process::Command::new(clang).arg("-c").arg(&fixture).arg("-o").arg(&object).status().unwrap();
    assert!(status.success(), "compile native C fixture");
    object
}

#[test]
fn owned_refinement_rename_keeps_its_constructor_and_sibling_contracts() {
    let source = common::cinch_corpus::source("syntax_declaration_namespaces", "owned_refinement_rename_keeps_its_constructor_and_sibling_contracts");
    run(source);
    refuses(&source.replace("Small 3 (decide (3 < 5))", "Small 9 (decide (9 < 5))"), "disproved");
    let wrong_witness = source.replace("three: Small;", common::cinch_corpus::source("syntax_declaration_namespaces", "owned_refinement_rename_keeps_its_constructor_and_sibling_contracts_2"))
        .replace("three = Small 3 (decide (3 < 5))", "three value = Small value (decide (3 < 9))")
        .replace("unrefine first ==", "unrefine (first 3) ==");
    refuses(&wrong_witness, "index mismatch");
    let bound_witness = wrong_witness.replace(
        "three value = Small value (decide (3 < 9))",
        "three value = case decide (3 < 9) of { Yes witness -> Small value witness; No _ -> Small value (decide (3 < 9)) }",
    );
    refuses(&bound_witness, "not of");
}

#[test]
fn owned_refinement_instantiations_keep_their_independent_type_and_value_members() {
    run(common::cinch_corpus::source("syntax_declaration_namespaces", "owned_refinement_instantiations_keep_their_independent_type_and_value_members"));
}

#[test]
fn owned_refinement_link_replaces_the_placeholder_type_and_constructor_together() {
    run(common::cinch_corpus::source("syntax_declaration_namespaces", "owned_refinement_link_replaces_the_placeholder_type_and_constructor_together"));
}

#[test]
fn refinement_group_keeps_private_definition_types_separate_from_owned_members() {
    let source = common::cinch_corpus::source("syntax_declaration_namespaces", "refinement_group_keeps_private_definition_types_separate_from_owned_members");
    run(source);
    refuses(&source.replace("(sym-to-name 'Local) (sym-to-name 'Bounded)", "(sym-to-name 'Small) (sym-to-name 'Stolen)"), "not an owned member");
    refuses(&source.replace("  export family\n", common::cinch_corpus::source("syntax_declaration_namespaces", "refinement_group_keeps_private_definition_types_separate_from_owned_members_2")), "Bool");
}

#[test]
fn quoted_builtin_forms_keep_definition_site_selection_under_caller_decoys() {
    let source = common::cinch_corpus::source("syntax_declaration_namespaces", "quoted_builtin_forms_keep_definition_site_selection_under_caller_decoys");
    run(source);
    refuses(&source.replace("  export protect\n", common::cinch_corpus::source("syntax_declaration_namespaces", "quoted_builtin_forms_keep_definition_site_selection_under_caller_decoys_2")), "Bool");
}

#[test]
fn foreign_group_instances_rename_cinch_bindings_and_keep_the_external_contract() {
    let source = common::cinch_corpus::source("syntax_declaration_namespaces", "foreign_group_instances_rename_cinch_bindings_and_keep_the_external_contract");
    let program = cinch::driver::check_sources(source, "owned-foreign.cinch").unwrap();
    for name in ["Main.native-first", "Main.native-second"] {
        let plan = program.foreigns.get(name).expect("renamed foreign contract");
        assert_eq!(plan.symbol, "cinch_syntax_scale");
        assert_eq!(plan.unit, name);
        assert_eq!(plan.convention, "ccall");
        assert!(!plan.export);
    }
    let object = c_object("import", "long long cinch_syntax_scale(long long value) { return value * 2; }\n");
    assert_eq!(run_source_objects(source, &[object.to_str().unwrap()]).unwrap(), 42);
    refuses(&source.replace("I64 -> [Foreign Syntax] I64", "I64 -> I64"), "must declare its effects");
}

#[test]
fn foreign_export_renames_its_cinch_definition_without_changing_the_c_entry() {
    let source = common::cinch_corpus::source("syntax_declaration_namespaces", "foreign_export_renames_its_cinch_definition_without_changing_the_c_entry");
    let program = cinch::driver::check_sources(source, "owned-export.cinch").unwrap();
    let plan = program.foreigns.get("Main.native-export").expect("renamed export contract");
    assert!(plan.export);
    assert_eq!(plan.unit, "Main.native-export");
    assert_eq!(plan.symbol, "cinch_syntax_export");
    let object = c_object("export", "extern long long cinch_syntax_export(long long, long long);\nint main(void) { return cinch_syntax_export(6, 7) == 42 ? 42 : 0; }\n");
    assert_eq!(run_source_objects(source, &[object.to_str().unwrap()]).unwrap(), 42);
    refuses(&source.replace(
        "foreign export ccall \"cinch_syntax_export\" helper :: I64 -> I64 -> I64",
        "foreign export ccall \"cinch_syntax_export\" helper :: I64 -> I64",
    ), "exactly the target function's type");
}

#[test]
fn primitive_group_instances_keep_sibling_bindings_and_ir_containment() {
    let source = common::cinch_corpus::source("syntax_declaration_namespaces", "primitive_group_instances_keep_sibling_bindings_and_ir_containment");
    run(source);
    refuses(&source.replace("%next = add i32 %0, 1", "%next = call i32 @sneaky(i32 %0)"), "no-escape");
}
