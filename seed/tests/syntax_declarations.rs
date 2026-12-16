//! Native declaration objects preserve the scope of captured field types.
mod common;

use cinch::driver::{Mode, StageMode};
use common::drive_with;
use common::source_frontend::{check_source_interfaces, check_sources, run_source};

fn run(source: &str) {
    assert_eq!(run_source(source).unwrap(), 42);
}

fn refuses(source: &str, needles: &[&str]) {
    let error = check_sources(source, "native-declaration.cinch")
        .err().expect("invalid native declarations must be refused").to_string();
    for needle in needles { assert!(error.contains(needle), "{error}"); }
}

#[test]
fn native_record_declaration_constructs_checked_field_trees() {
    run(common::cinch_corpus::source("syntax_declarations", "native_record_declaration_constructs_checked_field_trees"));
}

#[test]
fn ordinary_headers_can_name_generated_record_types() {
    run(common::cinch_corpus::source("syntax_declarations", "ordinary_headers_can_name_generated_record_types"));
}

#[test]
fn ordinary_headers_before_generators_can_name_generated_types() {
    run(common::cinch_corpus::source("syntax_declarations", "ordinary_headers_before_generators_can_name_generated_types"));
}

#[test]
fn generated_types_keep_export_and_import_ownership() {
    let source = common::cinch_corpus::source("syntax_declarations", "generated_types_keep_export_and_import_ownership");
    run(source);
    let interfaces = check_source_interfaces(source, "generated-export.cinch").unwrap();
    let library = interfaces.iter().find(|interface| interface.module == "Library").unwrap();
    let caller = interfaces.iter().find(|interface| interface.module == "Main").unwrap();
    let wire_type = library.exports.types.iter().find(|ty| ty.name == "Envelope").unwrap();
    let caller_type = caller.exports.types.iter().find(|ty| ty.name == "Envelope").unwrap();
    assert_ne!(wire_type.identity, caller_type.identity);
    // Portable value contracts for record fields are still unsupported.
    // The native-import milestone must supply that representation; the
    // declaration boundary here proves the actual exported type identity.
    refuses(&source.replace("Wire.make 42", "(Envelope {payload = True} :: Envelope)"), &[common::cinch_corpus::source("syntax_declarations", "generated_types_keep_export_and_import_ownership_2")]);
}

#[test]
fn generated_data_headers_keep_portable_definition_site_owners() {
    let source = common::cinch_corpus::source("syntax_declarations", "generated_data_headers_keep_portable_definition_site_owners");
    run(source);
    let interfaces = check_source_interfaces(source, "generated-data-export.cinch").unwrap();
    let library = interfaces.iter().find(|interface| interface.module == "Library").unwrap();
    let wire_type = library.exports.types.iter().find(|ty| ty.name == "Envelope").unwrap();
    let make = library.exports.values.iter().find(|value| value.name == "make").unwrap();
    assert!(make.resolved.as_ref().expect("data contracts retain checked nominal ownership").nominals.iter()
        .any(|nominal| nominal.identity == wire_type.identity));
}

#[test]
fn generated_nominal_names_and_constructors_reach_the_driver_manifest() {
    let directory = std::env::temp_dir().join(format!("cinch-generated-nominal-report-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("Main.cinch");
    std::fs::write(&path, common::cinch_corpus::source("syntax_declarations", "generated_nominal_names_and_constructors_reach_the_driver_manifest")).unwrap();
    drive_with(Mode::Check, StageMode::Refresh, &directory, "Main.cinch", None).unwrap();
    let manifest = std::fs::read_to_string(directory.join("build/Main.manifest.json")).unwrap();
    let compact: String = manifest.chars().filter(|character| !character.is_whitespace()).collect();
    assert!(compact.contains(r#""generated":{"Main":["Choice","Envelope","Off","On"]}"#), "{manifest}");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn generated_types_support_selected_renamed_imports_and_reexports() {
    run(common::cinch_corpus::source("syntax_declarations", "generated_types_support_selected_renamed_imports_and_reexports"));
}

#[test]
fn generated_header_deferral_does_not_admit_missing_names_or_bad_bodies() {
    let source = common::cinch_corpus::source("syntax_declarations", "generated_header_deferral_does_not_admit_missing_names_or_bad_bodies");
    refuses(&source.replace("Int -> Envelope", "Int -> Absent"), &["unknown type Absent"]);
    refuses(&source.replace("payload = value", "payload = True"), &[common::cinch_corpus::source("syntax_declarations", "generated_header_deferral_does_not_admit_missing_names_or_bad_bodies_2")]);
    refuses(&source.replace("  make value = Envelope {payload = value}\n", ""), &["missing defining equation for make"]);
    refuses(&source.replace(common::cinch_corpus::source("syntax_declarations", "generated_header_deferral_does_not_admit_missing_names_or_bad_bodies_3"), common::cinch_corpus::source("syntax_declarations", "generated_header_deferral_does_not_admit_missing_names_or_bad_bodies_4")), &["duplicate signature for make"]);
}

#[test]
fn generated_header_deferral_keeps_private_names_and_validates_final_exports() {
    let source = common::cinch_corpus::source("syntax_declarations", "generated_header_deferral_keeps_private_names_and_validates_final_exports");
    refuses(source, &["unknown type Wire.Envelope"]);
    let public = source.replace(common::cinch_corpus::source("syntax_declarations", "generated_header_deferral_keeps_private_names_and_validates_final_exports_2"), common::cinch_corpus::source("syntax_declarations", "generated_header_deferral_keeps_private_names_and_validates_final_exports_3"));
    run(&public);
    refuses(&public.replace(common::cinch_corpus::source("syntax_declarations", "generated_header_deferral_keeps_private_names_and_validates_final_exports_4"), common::cinch_corpus::source("syntax_declarations", "generated_header_deferral_keeps_private_names_and_validates_final_exports_5")), &["not a name in scope to export"]);
    let selection = public.replace(common::cinch_corpus::source("syntax_declarations", "generated_header_deferral_keeps_private_names_and_validates_final_exports_7"), common::cinch_corpus::source("syntax_declarations", "generated_header_deferral_keeps_private_names_and_validates_final_exports_8"))
        .replace(common::cinch_corpus::source("syntax_declarations", "generated_header_deferral_keeps_private_names_and_validates_final_exports_6"), "")
        .replace("main = inspect (Wire.make 42)", "main = 42");
    refuses(&selection, &["has no member `Absent` to import"]);
}

#[test]
fn later_generators_can_compile_helpers_with_generated_nominal_headers() {
    run(common::cinch_corpus::source("syntax_declarations", "later_generators_can_compile_helpers_with_generated_nominal_headers"));
}

#[test]
fn generated_nominal_headers_participate_in_staging_cycle_detection() {
    refuses(common::cinch_corpus::source("syntax_declarations", "generated_nominal_headers_participate_in_staging_cycle_detection"), &["cycle"]);
}

fn definition_source() -> &'static str {
    common::cinch_corpus::source("syntax_declarations", "definition_source")
}

#[test]
fn native_record_fields_keep_private_definition_types_under_same_spelled_caller_types() {
    let source = definition_source();
    run(source);
    refuses(&source.replace("payload = makeToken 42", "payload = (Token True :: Token)"), &[common::cinch_corpus::source("syntax_declarations", "native_record_fields_keep_private_definition_types_under_same_spelled_caller_types"), "Token"]);
}

#[test]
fn native_record_fields_cannot_acquire_private_types_from_insertion() {
    let source = definition_source().replace("  generate do\n    emit (declare!(Envelope))", common::cinch_corpus::source("syntax_declarations", "native_record_fields_cannot_acquire_private_types_from_insertion"));
    refuses(&source, &["unknown type Library.Token"]);
}

#[test]
fn unbound_native_field_types_stay_unbound_when_delivered() {
    let source = definition_source()
        .replace("fields!({payload :: Token;", "fields!({payload :: Absent;")
        .replace("", common::cinch_corpus::source("syntax_declarations", "unbound_native_field_types_stay_unbound_when_delivered"));
    refuses(&source, &["unknown type Absent"]);
}

#[test]
fn native_record_fields_still_check_duplicates_and_requested_names() {
    let source = common::cinch_corpus::source("syntax_declarations", "native_record_fields_still_check_duplicates_and_requested_names");
    refuses(source, &["duplicate record field payload"]);
    refuses(&source.replace("Envelope,", "envelope,"), &["record's name must be a constructor identifier"]);
}

#[test]
fn native_record_erased_fields_keep_proof_obligations() {
    let source = common::cinch_corpus::source("syntax_declarations", "native_record_erased_fields_keep_proof_obligations");
    run(source);
    refuses(&source.replace("Eq 42 42", "Eq 42 43"), &["obligation disproved"]);
}

#[test]
fn native_record_fields_bind_the_record_itself() {
    let source = common::cinch_corpus::source("syntax_declarations", "native_record_fields_bind_the_record_itself");
    run(source);
    // An unverified container around the recursive field must still be refused.
    refuses(&source.replace("Unit -> Node", "Option Node"), &["positivity"]);
}

#[test]
fn native_record_fields_bind_only_preceding_telescope_values() {
    let source = common::cinch_corpus::source("syntax_declarations", "native_record_fields_bind_only_preceding_telescope_values");
    run(source);
    refuses(&source.replace(common::cinch_corpus::source("syntax_declarations", "native_record_fields_bind_only_preceding_telescope_values_2"), "erased bound :: bytes-len bytes == 3; bytes :: Bytes"), &["unknown index bytes"]);
}

#[test]
fn declaration_quotations_bind_their_own_data_and_record_constructors() {
    run(common::cinch_corpus::source("syntax_declarations", "declaration_quotations_bind_their_own_data_and_record_constructors"));
}

#[test]
fn declaration_quotation_index_helpers_keep_definition_site_authority() {
    let source = common::cinch_corpus::source("syntax_declarations", "declaration_quotation_index_helpers_keep_definition_site_authority");
    run(source);
    let unbound = source.replace("payload: Tagged (measure 7)", "payload: Tagged (absent 7)")
        .replace("  measure value = 2", common::cinch_corpus::source("syntax_declarations", "declaration_quotation_index_helpers_keep_definition_site_authority_2"))
        .replace("main = let row = Envelope {payload = known} in case row.payload of Tag value -> value", "main = 42");
    refuses(&unbound, &["absent", "does not resolve where this template was defined"]);
}

#[test]
fn declaration_quotation_field_telescopes_keep_local_binders() {
    let source = common::cinch_corpus::source("syntax_declarations", "declaration_quotation_field_telescopes_keep_local_binders");
    run(source);
    refuses(&source.replace("bytes: Bytes\n        erased bound: bytes-len bytes == 3", "erased bound: bytes-len bytes == 3\n        bytes: Bytes"), &["bytes", "does not resolve where this template was defined"]);
}

#[test]
fn native_declaration_construction_cannot_escape_into_runtime() {
    refuses(common::cinch_corpus::source("syntax_declarations", "native_declaration_construction_cannot_escape_into_runtime"), &["compile-time only"]);
}

#[test]
fn declaration_quotation_rows_and_regions_follow_their_renamed_binders() {
    run(common::cinch_corpus::source("syntax_declarations", "declaration_quotation_rows_and_regions_follow_their_renamed_binders"));
    let source = common::cinch_corpus::source("syntax_declarations", "declaration_quotation_rows_and_regions_follow_their_renamed_binders_2");
    check_sources(source, "quoted-region-row.cinch").unwrap();
}

#[test]
fn declaration_quotation_effect_parameters_scope_their_operation_types() {
    run(common::cinch_corpus::source("syntax_declarations", "declaration_quotation_effect_parameters_scope_their_operation_types"));
}

#[test]
fn declaration_quotation_builtin_propositions_keep_their_native_reading() {
    let source = common::cinch_corpus::source("syntax_declarations", "declaration_quotation_builtin_propositions_keep_their_native_reading");
    run(source);
    refuses(&source.replace("Eq (2 + 3) 5", "Eq (2 + 3) 6"), &["obligation disproved"]);
}

#[test]
fn declaration_quotation_capitalized_constructor_parameters_are_bound() {
    run(common::cinch_corpus::source("syntax_declarations", "declaration_quotation_capitalized_constructor_parameters_are_bound"));
}

#[test]
fn declaration_generation_keeps_stage_and_macro_phase_barriers_under_attributes() {
    for attribute in ["", common::cinch_corpus::source("syntax_declarations", "declaration_generation_keeps_stage_and_macro_phase_barriers_under_attributes_3")] {
        refuses(&common::cinch_corpus::fill(&common::cinch_corpus::source("syntax_declarations", "declaration_generation_keeps_stage_and_macro_phase_barriers_under_attributes"), &[("attribute", &(attribute).to_string())]), &["a generator cannot emit `generate`, `stage` or `macro`"]);
    }
    refuses(common::cinch_corpus::source("syntax_declarations", "declaration_generation_keeps_stage_and_macro_phase_barriers_under_attributes_2"), &["a generator cannot emit `generate`, `stage` or `macro`"]);
}
