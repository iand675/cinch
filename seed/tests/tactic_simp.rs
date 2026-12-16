//! Comprehensive tests for the `simp` tactic (`by simp` / `Proof.search "simp"`),
//! routed through `common::source_frontend` so every test runs on both the
//! Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_simp", "checks"), &[("_n_body", &(body).to_string())]);
    if let Err(e) = check_sources(&src, "<tactic-simp-test>") {
        panic!("expected acceptance:\n{e}");
    }
}

fn refuses(body: &str, needle: &str) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_simp", "refuses"), &[("_n_body", &(body).to_string())]);
    let err = match check_sources(&src, "<tactic-simp-test>") {
        Ok(_) => panic!("expected rejection containing {needle:?}"),
        Err(e) => e.to_string(),
    };
    assert!(
        err.contains(needle),
        "expected error containing {needle:?}, got:\n{err}"
    );
}

#[test]
fn algebraic_identities_cancellation_and_ac_normalization() {
    checks(common::cinch_corpus::source("tactic_simp", "algebraic_identities_cancellation_and_ac_normalization"));
}

#[test]
fn boolean_propositional_comparison_and_demorgan_laws() {
    checks(common::cinch_corpus::source("tactic_simp", "boolean_propositional_comparison_and_demorgan_laws"));
}

#[test]
fn bidirectional_oriented_equality_transitivity_and_congruence() {
    checks(common::cinch_corpus::source("tactic_simp", "bidirectional_oriented_equality_transitivity_and_congruence"));
}

#[test]
fn ex_falso_and_contradictory_hypotheses() {
    checks(common::cinch_corpus::source("tactic_simp", "ex_falso_and_contradictory_hypotheses"));
}

#[test]
fn pure_helper_unfolding_interleaved_with_simp() {
    checks(common::cinch_corpus::source("tactic_simp", "pure_helper_unfolding_interleaved_with_simp"));
}

#[test]
fn soundness_negative_cases_and_stale_mutable_evidence() {
    // False algebraic equalities must be rejected.
    for goal in [
        "Eq (x + 1) x",
        "Eq (x * 2) x",
        "Eq (2 + 2) 5",
        "Eq (x + y) (x * y)",
        "Eq (x - y) (y - x)",
    ] {
        refuses(
            &common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_simp", "soundness_negative_cases_and_stale_mutable_evidence"), &[("goal", &(goal).to_string())]),
            "",
        );
    }

    // Wrong directions and non-matching hypotheses must be rejected.
    refuses(
        common::cinch_corpus::source("tactic_simp", "soundness_negative_cases_and_stale_mutable_evidence_2"),
        "could not prove",
    );
    refuses(
        common::cinch_corpus::source("tactic_simp", "soundness_negative_cases_and_stale_mutable_evidence_3"),
        "could not prove",
    );
    refuses(
        common::cinch_corpus::source("tactic_simp", "soundness_negative_cases_and_stale_mutable_evidence_4"),
        "could not prove",
    );
    refuses(
        common::cinch_corpus::source("tactic_simp", "soundness_negative_cases_and_stale_mutable_evidence_5"),
        "could not prove",
    );
    refuses(
        common::cinch_corpus::source("tactic_simp", "soundness_negative_cases_and_stale_mutable_evidence_6"),
        "could not prove",
    );
    refuses(
        common::cinch_corpus::source("tactic_simp", "soundness_negative_cases_and_stale_mutable_evidence_7"),
        "",
    );

    // Stale mutable evidence must ALWAYS be rejected (direct, forward eq, backward eq, ex falso).
    refuses(
        common::cinch_corpus::source("tactic_simp", "soundness_negative_cases_and_stale_mutable_evidence_8"),
        "stale evidence",
    );
    refuses(
        common::cinch_corpus::source("tactic_simp", "soundness_negative_cases_and_stale_mutable_evidence_9"),
        "stale evidence",
    );
    refuses(
        common::cinch_corpus::source("tactic_simp", "soundness_negative_cases_and_stale_mutable_evidence_10"),
        "stale evidence",
    );

    // Unrelated stale mutable fact must NOT pollute a valid live proof.
    checks(common::cinch_corpus::source("tactic_simp", "soundness_negative_cases_and_stale_mutable_evidence_11"));

    // Wrapping machine arithmetic must NOT be unsoundly simplified as mathematical arithmetic
    // (rejected by both the Rust seed and the Stage 3 self-hosted compiler).
    refuses(
        common::cinch_corpus::source("tactic_simp", "soundness_negative_cases_and_stale_mutable_evidence_12"),
        "",
    );
}
