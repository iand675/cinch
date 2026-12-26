//! Size-Change Termination (SCT) integration tests routed through
//! `common::source_frontend` so they run identically against both the Rust
//! seed and the Stage 3 self-hosted compiler.
//!
//! Tests cover Lee-Jones-Ben-Amram (POPL 2001) & Abel-Altenkirch (JFP 2002)
//! multi-parameter lexicographic descent, constructor reconstruction, argument
//! permutation, mutually recursive `spec` SCCs, and sound rejection of
//! non-terminating / higher-order escapes.

mod common;
use common::source_frontend::{check_sources, run_source};

#[track_caller]
fn refuses_all(label: &str, source: &str, expected_substrs: &[&str]) {
    let err = check_sources(source, "sct-test.cinch")
        .err()
        .unwrap_or_else(|| panic!("{label}: expected failure, but program checked"));
    let msg = err.to_string();
    for expected in expected_substrs {
        assert!(
            msg.contains(expected),
            "{label}: expected error containing {expected:?}, got: {msg}"
        );
    }
}

#[track_caller]
fn refuses(label: &str, source: &str, expected_substr: &str) {
    refuses_all(label, source, &[expected_substr]);
}

#[test]
fn ackermann_spec_passes_sct() {
    let source = common::cinch_corpus::source("sct_termination", "ackermann_spec_passes_sct");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn lexicographic_list_merge_passes_sct() {
    let source = common::cinch_corpus::source("sct_termination", "lexicographic_list_merge_passes_sct");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn swapped_arguments_with_strict_descent_pass_sct() {
    let source = common::cinch_corpus::source("sct_termination", "swapped_arguments_with_strict_descent_pass_sct");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn mutually_recursive_even_odd_specs_pass_sct() {
    let source = common::cinch_corpus::source("sct_termination", "mutually_recursive_even_odd_specs_pass_sct");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn guarded_nat_arithmetic_ackermann_gcd_and_halving_pass_sct() {
    let source = common::cinch_corpus::source("sct_termination", "guarded_nat_arithmetic_ackermann_gcd_and_halving_pass_sct");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn higher_order_map_and_foldr_structural_descent_pass_sct() {
    let source = common::cinch_corpus::source("sct_termination", "higher_order_map_and_foldr_structural_descent_pass_sct");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn multi_clause_and_mutual_proofs_pass_sct() {
    let source = common::cinch_corpus::source("sct_termination", "multi_clause_and_mutual_proofs_pass_sct");
    assert_eq!(run_source(source).unwrap(), 42);
}

#[test]
fn non_terminating_multi_arg_and_swapped_and_mutual_cycles_are_rejected() {
    refuses(
        "reset-without-decrease",
        common::cinch_corpus::source("sct_termination", "non_terminating_multi_arg_and_swapped_and_mutual_cycles_are_rejected"),
        "must terminate",
    );

    refuses_all(
        "swapped-without-strict-step",
        common::cinch_corpus::source("sct_termination", "non_terminating_multi_arg_and_swapped_and_mutual_cycles_are_rejected_2"),
        &["must terminate", "idempotent call cycle", "param#0 -> param#0 (<=)"],
    );

    refuses(
        "one-good-call-does-not-excuse-non-decreasing-call",
        common::cinch_corpus::source("sct_termination", "non_terminating_multi_arg_and_swapped_and_mutual_cycles_are_rejected_3"),
        "must terminate",
    );

    refuses_all(
        "mutual-non-decreasing-specs",
        common::cinch_corpus::source("sct_termination", "non_terminating_multi_arg_and_swapped_and_mutual_cycles_are_rejected_4"),
        &["mutually recursive", "idempotent call cycle"],
    );

    refuses(
        "higher-order-escape-in-spec",
        common::cinch_corpus::source("sct_termination", "non_terminating_multi_arg_and_swapped_and_mutual_cycles_are_rejected_5"),
        "must terminate",
    );

    refuses_all(
        "swapped-proof-cycle-is-rejected",
        common::cinch_corpus::source("sct_termination", "non_terminating_multi_arg_and_swapped_and_mutual_cycles_are_rejected_6"),
        &["must terminate", "idempotent call cycle", "param#0 -> param#0 (<=)"],
    );

    refuses_all(
        "unguarded-nat-div-is-rejected",
        common::cinch_corpus::source("sct_termination", "non_terminating_multi_arg_and_swapped_and_mutual_cycles_are_rejected_7"),
        &["must terminate", "idempotent call cycle"],
    );

    refuses_all(
        "signed-int-subtraction-is-rejected",
        common::cinch_corpus::source("sct_termination", "non_terminating_multi_arg_and_swapped_and_mutual_cycles_are_rejected_8"),
        &["must terminate", "idempotent call cycle"],
    );

    refuses_all(
        "mutual-non-decreasing-proofs-are-rejected",
        common::cinch_corpus::source("sct_termination", "non_terminating_multi_arg_and_swapped_and_mutual_cycles_are_rejected_9"),
        &["mutually recursive", "idempotent call cycle"],
    );
}

#[test]
fn temporal_recurrence_accepts_lexicographic_permuted_and_nat_sct() {
    let source = common::cinch_corpus::source("sct_termination", "temporal_recurrence_accepts_lexicographic_permuted_and_nat_sct");
    check_sources(source, "sct-temporal-recurrence-ok.cinch")
        .unwrap_or_else(|e| panic!("expected SCT temporal recurrence to check, got: {e}"));
}

#[test]
fn temporal_recurrence_rejects_oscillating_and_swapped_non_terminating_cycles() {
    // Oscillating two-parameter recursion: Call 1 shrinks `xs` while growing `ys`,
    // Call 2 shrinks `ys` while growing `xs`. Each call individually shrinks some
    // argument, yet the composed cycle is non-terminating.
    refuses_all(
        "sct-temporal-recurrence-ping-bad",
        common::cinch_corpus::source("sct_termination", "temporal_recurrence_rejects_oscillating_and_swapped_non_terminating_cycles"),
        &["temporal recurrence", "has no structural depth bound", "refused, never trusted"],
    );

    // Pure argument swap with no strict decrease anywhere.
    refuses_all(
        "sct-temporal-recurrence-swap-bad",
        common::cinch_corpus::source("sct_termination", "temporal_recurrence_rejects_oscillating_and_swapped_non_terminating_cycles_2"),
        &["temporal recurrence", "has no structural depth bound", "refused, never trusted"],
    );
}

#[test]
fn jpl_profile_accepts_permuted_and_guarded_nat_sct_recursion() {
    let source = common::cinch_corpus::source("sct_termination", "jpl_profile_accepts_permuted_and_guarded_nat_sct_recursion");
    check_sources(source, "sct-jpl-positive.cinch")
        .unwrap_or_else(|e| panic!("expected JPL SCT recursion to check, got: {e}"));
}

#[test]
fn only_unreachable_calls_can_skip_the_decrease_check() {
    // The inner guard contradicts the outer one in the first fixture.
    // Changing only its literal makes the unchanged recursive argument reachable.
    check_sources(
        common::cinch_corpus::source("sct_termination", "unreachable_non_decreasing_call"),
        "sct-test.cinch",
    )
    .expect("an impossible branch cannot recurse");
    refuses(
        "reachable self call",
        common::cinch_corpus::source("sct_termination", "reachable_non_decreasing_call"),
        "decreases",
    );
}

#[test]
fn a_rebuilt_argument_is_the_value_it_was_taken_from() {
    // Each call rebuilds its own argument, or a larger one, from parts that are smaller.
    refuses(
        "a false claim that cites itself",
        common::cinch_corpus::source("sct_termination", "a_rebuilt_argument_is_the_value_it_was_taken_from"),
        "must terminate",
    );
    refuses(
        "a false claim about a type with a counterexample",
        common::cinch_corpus::source("sct_termination", "a_rebuilt_argument_is_the_value_it_was_taken_from_5"),
        "decreas",
    );
    for name in [
        "a_rebuilt_argument_is_the_value_it_was_taken_from_7",
        "a_rebuilt_argument_is_the_value_it_was_taken_from_8",
        "a_rebuilt_argument_is_the_value_it_was_taken_from_9",
        "a_rebuilt_argument_is_the_value_it_was_taken_from_10",
        "a_rebuilt_argument_is_the_value_it_was_taken_from_11",
        "a_rebuilt_argument_is_the_value_it_was_taken_from_13",
        "a_rebuilt_argument_is_the_value_it_was_taken_from_14",
    ] {
        refuses("a name bound again to a larger value", common::cinch_corpus::source("sct_termination", name), "decreas");
    }
    // The seed refuses it earlier, as a proof whose argument reads a lazy value.
    refuses(
        "a lazy name bound again to a larger value",
        common::cinch_corpus::source("sct_termination", "a_rebuilt_argument_is_the_value_it_was_taken_from_12"),
        "proof must",
    );
    refuses(
        "a `spec` that never returns",
        common::cinch_corpus::source("sct_termination", "a_rebuilt_argument_is_the_value_it_was_taken_from_6"),
        "must terminate",
    );
    for (label, name) in [
        ("rebuilt whole", "a_rebuilt_argument_is_the_value_it_was_taken_from_2"),
        ("rebuilt through a new name", "a_rebuilt_argument_is_the_value_it_was_taken_from_3"),
        ("rebuilt larger", "a_rebuilt_argument_is_the_value_it_was_taken_from_4"),
    ] {
        refuses(label, common::cinch_corpus::source("sct_termination", name), "terminat");
    }
}

// A control: these calls do get smaller, and must still be accepted.
#[test]
fn a_constructor_rebuilt_from_its_own_pattern_descends() {
    let source = common::cinch_corpus::source("sct_termination", "a_constructor_rebuilt_from_its_own_pattern_descends");
    assert_eq!(run_source(source).unwrap(), 42);
}
