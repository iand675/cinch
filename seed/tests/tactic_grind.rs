//! Integration tests for the `grind` tactic: Congruence Closure (E-graph with
//! proof-forest explanations), bounded propositional case-splitting, and
//! Nelson-Oppen theory combination with linear integer arithmetic.
//!
//! Routed through `common::source_frontend::check_sources` so every test runs
//! against both the Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "checks"), &[("_n_body", &(body).to_string())]);
    if let Err(e) = check_sources(&src, "<tactic-grind-test>") {
        panic!("expected acceptance: {e}");
    }
}

fn refuses(body: &str, needle: &str) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "refuses"), &[("_n_body", &(body).to_string())]);
    let err = match check_sources(&src, "<tactic-grind-test>") {
        Ok(_) => panic!("expected rejection containing {needle:?}"),
        Err(e) => e.to_string(),
    };
    assert!(err.contains(needle), "expected {needle:?}, got {err}");
}

/// Shared recursive pure helpers so symbolic calls `f a`, `g a`, `h a b` stay
/// opaque during normalization and genuinely exercise congruence closure.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("tactic_grind", "helpers")
}

#[test]
fn congruence_closure_symmetry_transitivity_nested_and_multi_arg() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "congruence_closure_symmetry_transitivity_nested_and_multi_arg"), &[("HELPERS", &(helpers_src()).to_string())]));
}

#[test]
fn cc_and_linear_arithmetic_theory_combination() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "cc_and_linear_arithmetic_theory_combination"), &[("HELPERS", &(helpers_src()).to_string())]));
}

#[test]
fn distinctness_contradictions_and_ex_falso() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "distinctness_contradictions_and_ex_falso"), &[("HELPERS", &(helpers_src()).to_string())]));
}

#[test]
fn propositional_decomposition_and_bounded_case_splitting() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "propositional_decomposition_and_bounded_case_splitting"), &[("HELPERS", &(helpers_src()).to_string())]));
}

#[test]
fn soundness_negative_cases_and_stale_mutable_evidence() {
    // 1. Non-congruent functions: a == b must NOT prove f a == g b.
    refuses(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "soundness_negative_cases_and_stale_mutable_evidence"), &[("HELPERS", &(helpers_src()).to_string())]),
        "could not prove",
    );

    // 2. Partial congruence: a == c alone must NOT prove h a b == h c d.
    refuses(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "soundness_negative_cases_and_stale_mutable_evidence_2"), &[("HELPERS", &(helpers_src()).to_string())]),
        "could not prove",
    );

    // 3. Case split where one branch fails must be rejected.
    refuses(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "soundness_negative_cases_and_stale_mutable_evidence_3"), &[("HELPERS", &(helpers_src()).to_string())]),
        "could not prove",
    );

    // 4. One-sided inequality must NOT imply equality for congruence.
    refuses(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "soundness_negative_cases_and_stale_mutable_evidence_4"), &[("HELPERS", &(helpers_src()).to_string())]),
        "could not prove",
    );

    // 4b. Wide context with slack of 1 must NOT spuriously equate variables.
    refuses(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "soundness_negative_cases_and_stale_mutable_evidence_5"), &[("HELPERS", &(helpers_src()).to_string())]),
        "could not prove",
    );

    // 5. Stale mutable evidence: direct stale bound invalidated by refSet.
    refuses(
        common::cinch_corpus::source("tactic_grind", "soundness_negative_cases_and_stale_mutable_evidence_6"),
        "stale evidence",
    );

    // 6. Stale mutable evidence: stale equality used through transitivity + LA.
    refuses(
        common::cinch_corpus::source("tactic_grind", "soundness_negative_cases_and_stale_mutable_evidence_7"),
        "stale evidence",
    );

    // 7. Stale mutable evidence: stale equality used in equality/arith combination.
    refuses(
        common::cinch_corpus::source("tactic_grind", "soundness_negative_cases_and_stale_mutable_evidence_8"),
        "stale evidence",
    );
}

#[test]
fn algebraic_constructor_injectivity_noconfusion_and_acyclicity() {
    checks(
        common::cinch_corpus::source("tactic_grind", "algebraic_constructor_injectivity_noconfusion_and_acyclicity"),
    );
}

#[test]
fn constructor_soundness_negative_and_stale_cases() {
    refuses(
        common::cinch_corpus::source("tactic_grind", "constructor_soundness_negative_and_stale_cases"),
        "could not prove",
    );

    refuses(
        common::cinch_corpus::source("tactic_grind", "constructor_soundness_negative_and_stale_cases_2"),
        "could not prove",
    );

    refuses(
        common::cinch_corpus::source("tactic_grind", "constructor_soundness_negative_and_stale_cases_3"),
        "stale evidence",
    );
}

#[test]
fn polynomial_ring_congruence_and_stale_evidence() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "polynomial_ring_congruence_and_stale_evidence"), &[("HELPERS", &(helpers_src()).to_string())]));

    refuses(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "polynomial_ring_congruence_and_stale_evidence_2"), &[("HELPERS", &(helpers_src()).to_string())]),
        "could not prove",
    );

    refuses(
        common::cinch_corpus::source("tactic_grind", "polynomial_ring_congruence_and_stale_evidence_3"),
        "stale evidence",
    );
}

#[test]
fn gcd_deglex_monotonicity_and_int_promoted_parity() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "gcd_deglex_monotonicity_and_int_promoted_parity"), &[("HELPERS", &(helpers_src()).to_string())]));

    refuses(
        common::cinch_corpus::source("tactic_grind", "gcd_deglex_monotonicity_and_int_promoted_parity_2"),
        "could not prove",
    );

    refuses(
        common::cinch_corpus::source("tactic_grind", "gcd_deglex_monotonicity_and_int_promoted_parity_3"),
        "stale evidence",
    );
}

#[test]
fn groebner_spoly_cancellation_and_signed_nonlinear_parity() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "groebner_spoly_cancellation_and_signed_nonlinear_parity"), &[("HELPERS", &(helpers_src()).to_string())]));

    refuses(
        common::cinch_corpus::source("tactic_grind", "groebner_spoly_cancellation_and_signed_nonlinear_parity_2"),
        "could not prove",
    );

    refuses(
        common::cinch_corpus::source("tactic_grind", "groebner_spoly_cancellation_and_signed_nonlinear_parity_3"),
        "stale evidence",
    );
}

#[test]
fn nonmonic_spoly_scaled_amgm_and_multibinding_stale_parity() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "nonmonic_spoly_scaled_amgm_and_multibinding_stale_parity"), &[("HELPERS", &(helpers_src()).to_string())]));

    refuses(
        common::cinch_corpus::source("tactic_grind", "nonmonic_spoly_scaled_amgm_and_multibinding_stale_parity_2"),
        "stale evidence",
    );
}

#[test]
fn symbolic_promoted_unfolding_in_grind_parity() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_grind", "symbolic_promoted_unfolding_in_grind_parity"), &[("HELPERS", &(helpers_src()).to_string())]));

    refuses(
        common::cinch_corpus::source("tactic_grind", "symbolic_promoted_unfolding_in_grind_parity_2"),
        "stale evidence",
    );
}
