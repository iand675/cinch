//! Small `Nat`/`Int` immediates (design/reclamation.md section 2.6; the
//! runtime ABI's "Small `Nat`/`Int` immediates" in
//! `seed/runtime/src/lib.rs`), observed through compiled programs.
//!
//! A `Nat` word carries `0 ..= 2^63 - 1` and an `Int` word
//! `-2^62 ..= 2^62 - 1` without a heap block; outside those ranges the
//! value is a bignum block. Every result is canonical, so these programs
//! cross each edge in both directions: a sum or product that overflows an
//! immediate must come back exact, and a difference, quotient or negation
//! that falls back in range must equal the value every other path builds
//! (a folded literal, a decimal parse, a machine conversion). Each program
//! takes a zero from its own (empty) command line, so no operand is a
//! compile-time constant the optimizer could fold away: the runtime's
//! fast and slow paths are what run.
//!
//! The exit code is the 1-based position of the first failed check (0
//! when all pass), so a red run names the check.

mod common;
use common::source_frontend::{check_sources, run_source};

/// Compile and run `src`; its exit code.
fn run(name: &str, src: &str) -> i32 {
    match run_source(src) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

/// The shared helpers: the verdict, a decimal parser written in Cinch
/// (so the round trip does not lean on the runtime's own formatter), and
/// the `U64` crossings, which the language spells through `I64`.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("small_nats", "helpers")
}

/// A program whose `checks` takes the runtime zero `z` (the length of
/// the empty argument list).
fn program(checks: &str) -> String {
    common::cinch_corpus::fill(&common::cinch_corpus::source("small_nats", "program"), &[("HELPERS", &(helpers_src()).to_string()), ("checks", &(checks).to_string())])
}

#[test]
fn nat_crosses_the_immediate_edge_exactly_in_both_directions() {
    let src = program(
        common::cinch_corpus::source("small_nats", "nat_crosses_the_immediate_edge_exactly_in_both_directions"),
    );
    // A nonzero exit is the position of the first failed check.
    assert_eq!(run("nat-edges", &src), 0);
}

#[test]
fn int_crosses_both_immediate_edges_and_their_negations() {
    let src = program(
        common::cinch_corpus::source("small_nats", "int_crosses_both_immediate_edges_and_their_negations"),
    );
    assert_eq!(run("int-edges", &src), 0);
}

#[test]
fn equal_values_agree_as_map_keys_whichever_path_built_them() {
    // `Hash` and `Eq` must agree across spellings: a key stored from one
    // computation is found under the literal of the same value and under
    // a different computation of it, on both sides of each edge.
    let src = program(
        common::cinch_corpus::source("small_nats", "equal_values_agree_as_map_keys_whichever_path_built_them"),
    );
    assert_eq!(run("map-keys", &src), 0);
}

#[test]
fn division_by_an_immediate_takes_a_decided_divisor() {
    // The divisor is a `NonZero`, so the immediate fast path never sees a
    // zero from well-typed code: a runtime divisor is decided first, and
    // both arms run on immediates (`z` is 0 here).
    for (name, expr) in [
        ("nat-div", "let d = 5 + z in case decide (NonZero d) of\n      Yes w -> nat-div (10 + z) (NonZero d w) == 2\n      No _ -> False"),
        ("nat-rem", "let d = 3 + z in case decide (NonZero d) of\n      Yes w -> nat-rem (10 + z) (NonZero d w) == 1\n      No _ -> False"),
        ("zero-refused", "case decide (NonZero z) of\n      Yes w -> False\n      No _ -> True"),
    ] {
        let checks = common::cinch_corpus::fill(&common::cinch_corpus::source("small_nats", "division_by_an_immediate_takes_a_decided_divisor"), &[("_n_expr", &(expr).to_string())]);
        assert_eq!(run(name, &program(&checks)), 0, "{name}");
    }
}

#[test]
fn nat_subtraction_on_immediates_takes_its_evidence_from_a_test() {
    // Both operands immediate: a difference needs `b <= a`, so the
    // below-zero case is the guard's other branch, never a wrapped
    // immediate (`z` is 0 here).
    for (name, expr) in [
        ("nat-sub-in-order", "if 4 <= 7 + z then (7 + z) - 4 == 3 else False"),
        ("nat-sub-reversed", "if 4 <= 3 + z then False else (case checked-sub (3 + z) 4 of None -> True; Some _ -> False)"),
    ] {
        let checks = common::cinch_corpus::fill(&common::cinch_corpus::source("small_nats", "nat_subtraction_on_immediates_takes_its_evidence_from_a_test"), &[("_n_expr", &(expr).to_string())]);
        assert_eq!(run(name, &program(&checks)), 0, "{name}");
    }
}

#[test]
fn nat_from_a_possibly_negative_i64_is_refused_and_the_checked_form_answers() {
    // `nat-from-i64` states `0 <= x`: an argument that may be negative is
    // a compile error (the runtime's negative check is a compiler-bug
    // trap), and `checked-nat-from-i64` answers `None` for it.
    let refused = common::cinch_corpus::source("small_nats", "nat_from_a_possibly_negative_i64_is_refused_and_the_checked_form_answers");
    match check_sources(&program(refused), "<test>") {
        Ok(_) => panic!("a possibly negative argument must be refused"),
        Err(e) => assert!(e.to_string().contains("the obligation `0 <= "), "{e}"),
    }
    let checks = common::cinch_corpus::source("small_nats", "nat_from_a_possibly_negative_i64_is_refused_and_the_checked_form_answers_2");
    assert_eq!(run("checked-nat-from-neg-i64", &program(checks)), 0, "checked-nat-from-neg-i64");
}
