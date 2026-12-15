//! Coinductive equality (`Bisim`) and guarded bisimulation proofs (`corec proof`).
//!
//! Comparing two streams (or any `codata` values) as equal objects requires a
//! bisimulation proof relating corresponding observations under a guarded rule.
//! `Bisim` is a propositional coinductive relation in `Prop` — erased at
//! runtime, never part of definitional equality, and distinct from `Eq`.

mod common;

use common::source_frontend::{check_sources, run_source};

fn expect_check_ok(name: &str, src: &str) {
    if let Err(e) = check_sources(src, "<test>") {
        panic!("{name}: expected the program to check, but it failed:\n{e}");
    }
}

fn expect_run_ok(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: run failed:\n{e}"),
    }
}

fn expect_check_err(name: &str, src: &str, needle: &str) {
    match check_sources(src, "<test>") {
        Ok(_) => panic!("{name}: expected an error containing {needle:?}, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

fn stream_prelude_src() -> &'static str {
    common::cinch_corpus::source("coinductive_equality", "stream_prelude")
}

// ---------------------------------------------------------------------------
// Positive tests: core bisimulation combinators & guarded coinductive proofs
// ---------------------------------------------------------------------------

#[test]
fn bisim_equivalence_combinators_check() {
    expect_check_ok(
        "bisim-combinators",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "bisim_equivalence_combinators_check"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
    );
}

#[test]
fn corec_proof_map_id_and_map_comp() {
    expect_check_ok(
        "map-id-and-comp",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "corec_proof_map_id_and_map_comp"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
    );
}

#[test]
fn corec_proof_shift_from_arithmetic() {
    expect_check_ok(
        "shift-from",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "corec_proof_shift_from_arithmetic"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
    );
}

#[test]
fn corec_proof_multi_step_unrolled_repeat() {
    expect_check_ok(
        "repeat-vs-repeat2",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "corec_proof_multi_step_unrolled_repeat"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
    );
}

#[test]
fn corec_proof_mutual_alternating_streams() {
    expect_check_ok(
        "mutual-corec-proof",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "corec_proof_mutual_alternating_streams"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
    );
}

#[test]
fn bisim_elimination_and_congruence_proofs() {
    expect_check_ok(
        "bisim-elim-and-congr",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "bisim_elimination_and_congruence_proofs"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
    );
}

#[test]
fn bisim_implies_finite_prefix_nth_equality() {
    expect_check_ok(
        "bisim-nth-prefix",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "bisim_implies_finite_prefix_nth_equality"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
    );
}

#[test]
fn bisim_up_to_equivalence_in_guarded_tail() {
    expect_check_ok(
        "bisim-up-to-equiv",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "bisim_up_to_equivalence_in_guarded_tail"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
    );
}

#[test]
fn general_codata_cotree_and_moore_machine() {
    expect_check_ok(
        "general-codata",
        common::cinch_corpus::source("coinductive_equality", "general_codata_cotree_and_moore_machine"),
    );
}

#[test]
fn bisim_evidence_is_erased_at_runtime() {
    expect_run_ok(
        "bisim-erased-runtime",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "bisim_evidence_is_erased_at_runtime"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
        0,
    );
}

// ---------------------------------------------------------------------------
// Negative soundness tests: every bogus proof MUST be rejected
// ---------------------------------------------------------------------------

#[test]
fn reject_unguarded_self_loop_corec_proof() {
    expect_check_err(
        "unguarded-self-loop",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "reject_unguarded_self_loop_corec_proof"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
        "guarded",
    );
}

#[test]
fn reject_recursive_call_in_head_observation() {
    expect_check_err(
        "recursive-call-in-head",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "reject_recursive_call_in_head_observation"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
        "guarded",
    );
}

#[test]
fn reject_guard_consuming_eliminator_trap() {
    // Classic Coq/Agda unsoundness trap: applying `force (...).tail` around a
    // coinductive call destroys the guard and would otherwise prove `Eq 1 2`.
    expect_check_err(
        "guard-consuming-elim",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "reject_guard_consuming_eliminator_trap"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
        "guarded",
    );
}

#[test]
fn reject_recursive_call_passed_to_user_helper() {
    expect_check_err(
        "recursive-call-under-helper",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "reject_recursive_call_passed_to_user_helper"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
        "guarded",
    );
}

#[test]
fn reject_missing_delay_on_later_observation() {
    expect_check_err(
        "missing-delay",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "reject_missing_delay_on_later_observation"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
        "delay",
    );
}

#[test]
fn reject_disproved_head_observation() {
    expect_check_err(
        "disproved-head",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "reject_disproved_head_observation"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
        "",
    );
}

#[test]
fn reject_refl_for_bisim_and_bisim_for_eq() {
    expect_check_err(
        "refl-at-bisim",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "reject_refl_for_bisim_and_bisim_for_eq"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
        "bisim-refl",
    );

    expect_check_err(
        "bisim-as-eq",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "reject_refl_for_bisim_and_bisim_for_eq_2"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
        "",
    );
}

#[test]
fn reject_bisim_on_non_codata_carrier() {
    expect_check_err(
        "bisim-non-codata",
        common::cinch_corpus::source("coinductive_equality", "reject_bisim_on_non_codata_carrier"),
        "codata",
    );
}

#[test]
fn reject_corec_proof_concluding_with_eq() {
    expect_check_err(
        "corec-proof-eq",
        common::cinch_corpus::source("coinductive_equality", "reject_corec_proof_concluding_with_eq"),
        "Bisim",
    );
}

#[test]
fn reject_mixed_corec_proof_and_inductive_proof_cycle() {
    expect_check_err(
        "mixed-cycle",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "reject_mixed_corec_proof_and_inductive_proof_cycle"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
        "",
    );
}

#[test]
fn reject_thunk_tail_as_coinductive_guard() {
    expect_check_err(
        "thunk-tail-not-guarded",
        common::cinch_corpus::source("coinductive_equality", "reject_thunk_tail_as_coinductive_guard"),
        "",
    );
}

#[test]
fn reject_missing_observation_in_bisim_intro() {
    expect_check_err(
        "missing-obs",
        &common::cinch_corpus::fill(&common::cinch_corpus::source("coinductive_equality", "reject_missing_observation_in_bisim_intro"), &[("STREAM_PRELUDE", &(stream_prelude_src()).to_string())]),
        "tail",
    );
}
