//! Integration tests for Congruence Closure + Integer Presburger Arithmetic
//! (`grind` with `omega` Nelson-Oppen combination).
//!
//! Routed through `common::source_frontend::check_sources` so every test runs
//! against both the Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("grind_omega", "checks"), &[("_n_body", &(body).to_string())]);
    if let Err(e) = check_sources(&src, "<grind-omega-test>") {
        panic!("expected acceptance: {e}");
    }
}

fn refuses_any(body: &str, needles: &[&str]) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("grind_omega", "refuses_any"), &[("_n_body", &(body).to_string())]);
    let err = match check_sources(&src, "<grind-omega-test>") {
        Ok(_) => panic!("expected rejection containing one of {needles:?}"),
        Err(e) => e.to_string(),
    };
    assert!(
        needles.iter().any(|n| err.contains(n)),
        "expected one of {needles:?}, got {err}"
    );
}

/// Recursive total helpers so symbolic calls `f x`, `g x`, `h x`, `fi x` stay
/// opaque during normalization and genuinely exercise congruence closure.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("grind_omega", "helpers")
}

#[test]
fn presburger_gcd_cuts_feed_congruence_closure() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("grind_omega", "presburger_gcd_cuts_feed_congruence_closure"), &[("HELPERS", &(helpers_src()).to_string())]));
}

#[test]
fn congruence_closure_feeds_presburger_and_ex_falso() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("grind_omega", "congruence_closure_feeds_presburger_and_ex_falso"), &[("HELPERS", &(helpers_src()).to_string())]));
}

#[test]
fn multi_hop_presburger_and_congruence_ping_pong() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("grind_omega", "multi_hop_presburger_and_congruence_ping_pong"), &[("HELPERS", &(helpers_src()).to_string())]));
}

#[test]
fn presburger_exchange_saturates_beyond_four_rounds() {
    let mut body = String::from(helpers_src());
    body.push_str("\\n  proof deep-exchange: (a: Nat) -> (b: Nat)");
    for i in 0..9 {
        body.push_str(&format!(" -> (x{i} :: Nat)"));
    }
    body.push_str(" -> (h0 :: 2 * x0 <= 2 * a + 1 && 2 * x0 >= 2 * a)");
    for i in 1..9 {
        body.push_str(&format!(
            " -> (h{i} :: 2 * x{i} <= 2 * f x{} + 1 && 2 * x{i} >= 2 * f x{})",
            i - 1, i - 1
        ));
    }
    body.push_str(" -> (heq :: a == b) -> f x8 == ");
    for _ in 0..9 {
        body.push_str("(f ");
    }
    body.push('b');
    body.extend(std::iter::repeat_n(')', 9));
    body.push('\n');
    body.push_str("  proof deep-exchange a b");
    for i in 0..9 {
        body.push_str(&format!(" x{i}"));
    }
    for i in 0..9 {
        body.push_str(&format!(" h{i}"));
    }
    body.push_str(" heq = by grind\n");
    checks(&body);
}

#[test]
fn gray_shadow_and_int_split_with_congruence_closure() {
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("grind_omega", "gray_shadow_and_int_split_with_congruence_closure"), &[("HELPERS", &(helpers_src()).to_string())]));
}

#[test]
fn soundness_negative_cases_and_stale_mutable_evidence() {
    // 1. Satisfiable Presburger + CC goals MUST be rejected.
    refuses_any(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("grind_omega", "soundness_negative_cases_and_stale_mutable_evidence"), &[("HELPERS", &(helpers_src()).to_string())]),
        &["could not prove"],
    );

    refuses_any(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("grind_omega", "soundness_negative_cases_and_stale_mutable_evidence_2"), &[("HELPERS", &(helpers_src()).to_string())]),
        &["could not prove"],
    );

    refuses_any(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("grind_omega", "soundness_negative_cases_and_stale_mutable_evidence_3"), &[("HELPERS", &(helpers_src()).to_string())]),
        &["could not prove"],
    );

    // 2. Int MUST NEVER be assumed >= 0.
    refuses_any(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("grind_omega", "soundness_negative_cases_and_stale_mutable_evidence_4"), &[("HELPERS", &(helpers_src()).to_string())]),
        &["could not prove"],
    );

    refuses_any(
        common::cinch_corpus::source("grind_omega", "soundness_negative_cases_and_stale_mutable_evidence_5"),
        &["could not prove"],
    );

    // 3. Wrapping machine integers (U64) MUST stay opaque (never linearized).
    refuses_any(
        common::cinch_corpus::source("grind_omega", "soundness_negative_cases_and_stale_mutable_evidence_6"),
        &["could not prove"],
    );

    // 4. Stale mutable evidence (`refSet m 9`) MUST ALWAYS be rejected with "stale evidence",
    //    even when `grind` discharges the goal via Presburger GCD cuts + CC!
    refuses_any(
        common::cinch_corpus::source("grind_omega", "soundness_negative_cases_and_stale_mutable_evidence_7"),
        &["stale evidence"],
    );

    refuses_any(
        common::cinch_corpus::source("grind_omega", "soundness_negative_cases_and_stale_mutable_evidence_8"),
        &["stale evidence"],
    );

    refuses_any(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("grind_omega", "soundness_negative_cases_and_stale_mutable_evidence_9"), &[("HELPERS", &(helpers_src()).to_string())]),
        &["stale evidence"],
    );
}
