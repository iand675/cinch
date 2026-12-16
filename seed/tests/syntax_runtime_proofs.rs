//! Generated and captured evidence retains its runtime value and erasure scope.
mod common;
use common::source_frontend::{check_sources, run_source};

const BASE: &str = include_str!("fixtures/syntax/runtime-proof-bindings.cinch");

#[track_caller]
fn run(source: &str) {
    assert_eq!(run_source(source).unwrap(), 42);
}

#[track_caller]
fn refuses(source: &str, reason: &str) {
    let error = check_sources(source, "runtime-proof-bindings.cinch").err().expect("must refuse").to_string();
    assert!(error.contains(reason), "{error}");
}

fn captured() -> String {
    BASE.replace("  stage family :: Declarations", common::cinch_corpus::source("syntax_runtime_proofs", "captured"))
        .replace("Refined value witness", "Refined value (hide!((witness), witness))")
}

fn surrounded(rhs: &str) -> String {
    BASE.replace("  stage family :: Declarations", common::cinch_corpus::source("syntax_runtime_proofs", "surrounded"))
        .replace("Refined value witness", &format!("Refined value (surround!((witness), ignored, ({rhs})))"))
}

#[test]
fn runtime_decision_witnesses_keep_their_subject_across_group_instances() {
    run(BASE);
}

#[test]
fn captured_witness_survives_a_same_spelled_generated_boolean_binder() {
    run(&captured());
}

#[test]
fn proof_lets_cannot_retarget_evidence_to_another_runtime_value() {
    refuses(&BASE.replace("Refined value witness", "Refined candidate witness"), "not of");
    refuses(&captured().replace("Refined value (hide!", "Refined candidate (hide!"), "not of");
}

#[test]
fn erased_proof_lets_refuse_effects_even_when_the_caller_permits_them() {
    let source = surrounded("pulse 0")
        .replace("  stage family :: Declarations", common::cinch_corpus::source("syntax_runtime_proofs", "erased_proof_lets_refuse_effects_even_when_the_caller_permits_them"))
        .replace("Nat -> Nat -> Option Refined", "Nat -> Nat -> [Foreign Probe] Option Refined")
        .replace(common::cinch_corpus::source("syntax_runtime_proofs", "erased_proof_lets_refuse_effects_even_when_the_caller_permits_them_2"), common::cinch_corpus::source("syntax_runtime_proofs", "erased_proof_lets_refuse_effects_even_when_the_caller_permits_them_3"))
        .replace("  main =", "  main unit =");
    refuses(&source, "an erased proof let must be pure");
}

#[test]
fn erased_proof_lets_cannot_launder_a_linear_runtime_use() {
    let source = surrounded("if token then False else False")
        .replace("Nat -> Nat -> Option Refined", "Nat -> Nat -> Bool %1 -> Option Refined")
        .replace("make value candidate =", "make value candidate token =")
        .replace("No _ -> None", "No _ -> if token then None else None")
        .replace("small-build 3 9", "small-build 3 9 True")
        .replace("small-build 9 3", "small-build 9 3 True")
        .replace("other-build 4 8", "other-build 4 8 False")
        .replace("other-build 8 4", "other-build 8 4 False");
    refuses(&source, "an erased proof let cannot consume a linear or affine runtime value");
    run(&source.replace("Bool %1 ->", "Bool ->"));
}

#[test]
fn proof_local_scopes_keep_termination_and_ghost_boundaries() {
    refuses(common::cinch_corpus::source("syntax_runtime_proofs", "proof_local_scopes_keep_termination_and_ghost_boundaries"), "must terminate");
    let source = captured().replace("  stage family :: Declarations", "  proof known: Eq 3 3\\n  proof known = refl\\n  stage family: Declarations")
        .replace("Some (Refined value (hide!((witness), witness)))",
            "let constructed = Some (Refined value (hide!((witness), witness))) in let leaked = known in constructed");
    refuses(&source, "erased ghost code");
}

#[test]
fn recursive_proof_locals_keep_existing_evidence_and_reject_eager_cycles() {
    run(&BASE.replace("Refined value witness", "Refined value (letrec alias = witness in alias)"));
    refuses(&BASE.replace("Refined value witness", "Refined value (letrec alias = alias in alias)"), "unguarded recursion");
}

#[test]
fn proposition_results_require_termination_without_a_proof_modifier() {
    // This used to check, build, and return 42: `cycle 9` was erased,
    // manufacturing a member of the false refinement Zero at runtime.
    refuses(common::cinch_corpus::source("syntax_runtime_proofs", "proposition_results_require_termination_without_a_proof_modifier"), "must terminate");
    refuses(common::cinch_corpus::source("syntax_runtime_proofs", "proposition_results_require_termination_without_a_proof_modifier_2"), "mutually recursive");
    run(common::cinch_corpus::source("syntax_runtime_proofs", "proposition_results_require_termination_without_a_proof_modifier_3"));
}

#[test]
fn proof_admission_rejects_computational_bottom_and_stage_only_evidence() {
    refuses(common::cinch_corpus::source("syntax_runtime_proofs", "proof_admission_rejects_computational_bottom_and_stage_only_evidence"), "compile-time definition is not runtime evidence");
    refuses(common::cinch_corpus::source("syntax_runtime_proofs", "proof_admission_rejects_computational_bottom_and_stage_only_evidence_2"), "checked, total logical fragment");
}

#[test]
fn erased_runtime_bindings_need_checked_total_bodies_including_forward_references() {
    let looping = surrounded("loop True").replace("  stage family :: Declarations", common::cinch_corpus::source("syntax_runtime_proofs", "erased_runtime_bindings_need_checked_total_bodies_including_forward_references"));
    refuses(&looping, "must terminate");
    let total = surrounded("total True").replace(common::cinch_corpus::source("syntax_runtime_proofs", "erased_runtime_bindings_need_checked_total_bodies_including_forward_references_3"), common::cinch_corpus::source("syntax_runtime_proofs", "erased_runtime_bindings_need_checked_total_bodies_including_forward_references_2"));
    run(&total);
}

#[test]
fn erased_destructuring_cannot_extract_evidence_from_a_looping_container() {
    refuses(common::cinch_corpus::source("syntax_runtime_proofs", "erased_destructuring_cannot_extract_evidence_from_a_looping_container"), "must terminate");
}

#[test]
fn erased_bindings_check_generic_data_and_actual_callback_bodies() {
    let data = surrounded("identity (Payload True)").replace(common::cinch_corpus::source("syntax_runtime_proofs", "erased_bindings_check_generic_data_and_actual_callback_bodies_4"), common::cinch_corpus::source("syntax_runtime_proofs", "erased_bindings_check_generic_data_and_actual_callback_bodies"));
    run(&data);
    let callback = surrounded("apply (\\flag -> flag) True").replace(common::cinch_corpus::source("syntax_runtime_proofs", "erased_bindings_check_generic_data_and_actual_callback_bodies_5"), common::cinch_corpus::source("syntax_runtime_proofs", "erased_bindings_check_generic_data_and_actual_callback_bodies_2"));
    run(&callback);
    let looping = surrounded("apply (\\flag -> loop flag) True").replace(common::cinch_corpus::source("syntax_runtime_proofs", "erased_bindings_check_generic_data_and_actual_callback_bodies_6"), common::cinch_corpus::source("syntax_runtime_proofs", "erased_bindings_check_generic_data_and_actual_callback_bodies_3"));
    refuses(&looping, "must terminate");
}
