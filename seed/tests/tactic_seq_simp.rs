//! Integration tests for `#[simp]` proof lemmas, explicit `by simp [...]` /
//! `by rw [...]` (including `<-` reverse rewrites), and sequential tactic
//! composition `by { simp; omega }`, `by { rw [h]; omega }`, `by { simp; grind }`,
//! and `by { split; omega; simp }`.
//!
//! Routed through `common::source_frontend::check_sources` so every test runs
//! against both the Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_seq_simp", "checks"), &[("_n_body", &(body).to_string())]);
    if let Err(e) = check_sources(&src, "<tactic-seq-simp-test>") {
        panic!("expected acceptance:\n{e}");
    }
}

fn checks_raw(src: &str) {
    if let Err(e) = check_sources(src, "<tactic-seq-simp-test>") {
        panic!("expected acceptance:\n{e}");
    }
}

fn refuses(body: &str, needle: &str) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_seq_simp", "refuses"), &[("_n_body", &(body).to_string())]);
    let err = match check_sources(&src, "<tactic-seq-simp-test>") {
        Ok(_) => panic!("expected rejection containing {needle:?}"),
        Err(e) => e.to_string(),
    };
    assert!(
        err.contains(needle),
        "expected error containing {needle:?}, got:\n{err}"
    );
}

#[test]
fn simp_attribute_ground_parameterized_and_propositional_lemmas() {
    checks(common::cinch_corpus::source("tactic_seq_simp", "simp_attribute_ground_parameterized_and_propositional_lemmas"));

    // Negative 1: `#[simp]` rejected on non-`proof` declarations.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "simp_attribute_ground_parameterized_and_propositional_lemmas_2"),
        "proof",
    );
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "simp_attribute_ground_parameterized_and_propositional_lemmas_3"),
        "proof",
    );
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "simp_attribute_ground_parameterized_and_propositional_lemmas_4"),
        "proof",
    );

    // Negative 2: `#[simp]` rejects unexpected arguments.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "simp_attribute_ground_parameterized_and_propositional_lemmas_5"),
        "no arguments",
    );

    // Negative 3: duplicate `#[simp]` rejected.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "simp_attribute_ground_parameterized_and_propositional_lemmas_6"),
        "two `simp`",
    );

    // Negative 4: unproved / failing `#[simp]` proof is rejected.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "simp_attribute_ground_parameterized_and_propositional_lemmas_7"),
        "",
    );

    // Negative 5: sort soundness — a `(x :: Nat)` `#[simp]` lemma MUST NOT fire on `Int`.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "simp_attribute_ground_parameterized_and_propositional_lemmas_8"),
        "could not prove",
    );
}

#[test]
fn runtime_simp_strict_rhs_keeps_callee_argument_and_branch_identity() {
    checks(common::cinch_corpus::source("tactic_seq_simp", "runtime_simp_strict_rhs_keeps_callee_argument_and_branch_identity"));
    for body in [
        common::cinch_corpus::source("tactic_seq_simp", "runtime_simp_strict_rhs_keeps_callee_argument_and_branch_identity_2"),
        common::cinch_corpus::source("tactic_seq_simp", "runtime_simp_strict_rhs_keeps_callee_argument_and_branch_identity_3"),
        common::cinch_corpus::source("tactic_seq_simp", "runtime_simp_strict_rhs_keeps_callee_argument_and_branch_identity_4"),
        common::cinch_corpus::source("tactic_seq_simp", "runtime_simp_strict_rhs_keeps_callee_argument_and_branch_identity_5"),
        common::cinch_corpus::source("tactic_seq_simp", "runtime_simp_strict_rhs_keeps_callee_argument_and_branch_identity_6"),
    ] {
        refuses(body, "could not prove");
    }
    refuses(common::cinch_corpus::source("tactic_seq_simp", "runtime_simp_strict_rhs_keeps_callee_argument_and_branch_identity_7"), "refl");
}

#[test]
fn explicit_simp_and_rw_lemmas_directions_cross_module_and_errors() {
    checks(common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors"));

    // Cross-module explicit `by simp [Lib.lemma]` and `by rw [Lib.lemma]`.
    checks_raw(common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_2"));

    // Negative 1: unknown name rejected in `by simp [...]` and `by rw [...]`.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_3"),
        "could not find",
    );
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_4"),
        "could not find",
    );

    // Negative 2: non-proof variable rejected in `by rw [...]` and `by simp [...]`.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_5"),
        "not a proof",
    );
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_6"),
        "not a proof",
    );

    // Negative 3: non-equality hypothesis rejected in `by rw [...]` and `by simp [...]`.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_7"),
        "equality",
    );
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_8"),
        "equality",
    );

    // Negative 4: self-referential proof cannot cite itself via `by simp [evil]` or `by rw [evil]`.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_9"),
        "",
    );
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_10"),
        "",
    );

    // Negative 5: `by rw [h]` fails cleanly when pattern does not match goal.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_11"),
        "did not match",
    );

    // Negative 6: stale mutable evidence MUST be rejected by `rw` and `simp [...]`.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_12"),
        "stale evidence",
    );
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_13"),
        "stale evidence",
    );
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "explicit_simp_and_rw_lemmas_directions_cross_module_and_errors_14"),
        "stale evidence",
    );
}

#[test]
fn sequential_tactic_composition_simp_rw_split_omega_grind() {
    checks(common::cinch_corpus::source("tactic_seq_simp", "sequential_tactic_composition_simp_rw_split_omega_grind"));

    // Negative 1: verify `simp` alone really CANNOT solve Presburger division.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "sequential_tactic_composition_simp_rw_split_omega_grind_2"),
        "could not prove",
    );

    // Negative 2: verify `omega` alone really CANNOT solve nonlinear noise.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "sequential_tactic_composition_simp_rw_split_omega_grind_3"),
        "could not prove",
    );

    // Negative 3: `split` on non-conjunction fails cleanly.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "sequential_tactic_composition_simp_rw_split_omega_grind_4"),
        "conjunction",
    );

    // Negative 4: false goal rejected even with sequential composition.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "sequential_tactic_composition_simp_rw_split_omega_grind_5"),
        "could not prove",
    );

    // Negative 5: stale mutable evidence rejected in `by { simp; omega }`.
    refuses(
        common::cinch_corpus::source("tactic_seq_simp", "sequential_tactic_composition_simp_rw_split_omega_grind_6"),
        "stale evidence",
    );
}

#[test]
fn backward_compatibility_macro_fallback_and_or_else() {
    checks(common::cinch_corpus::source("tactic_seq_simp", "backward_compatibility_macro_fallback_and_or_else"));
    checks(common::cinch_corpus::source("tactic_seq_simp", "backward_compatibility_macro_fallback_and_or_else_2"));
}
