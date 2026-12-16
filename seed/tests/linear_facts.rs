//! Linear facts over variables (`design/refinement-types.md`,
//! "narrowings and the implication theory"; `design/proof-automation.md`
//! section 4 item 2): a refinement obligation discharges from every fact
//! in scope together, read as difference constraints `x - y <= c` over
//! the integer-valued types and refuted with the obligation's negation
//! (a negative cycle). `i < n` gives `i + 1 <= n`, `n - i >= 1`, `0 < n`;
//! `i <= j` and `j < n` give `i < n`; a `Nat` is never negative; a `/=`
//! fact splits into its two strict cases. Every term denotes the value it
//! computes: `Nat` and `Int` arithmetic is exact, a machine integer is a
//! value in its range whose arithmetic (a user instance of some overflow
//! family) is opaque. A fact over a rebound name or a written place still
//! never participates.

mod common;

use common::source_frontend::{check_sources, run_source};

fn expect_checks(name: &str, src: &str) {
    if let Err(e) = check_sources(src, "<test>") {
        panic!("{name}: expected the program to check, but it failed: {e}");
    }
}

fn expect_err(name: &str, src: &str, needles: &[&str]) {
    match check_sources(src, "<test>") {
        Ok(_) => panic!("{name}: expected an error containing {needles:?}, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            for n in needles {
                assert!(msg.contains(n), "{name}: error {msg:?} does not contain {n:?}");
            }
        }
    }
}

fn expect_run(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

/// Obligation-bearing functions the programs below call: a strict and a
/// non-strict index bound over two arguments, and a positive argument.
fn defs_src() -> &'static str {
    common::cinch_corpus::source("linear_facts", "defs")
}

fn program(body: &str, main: &str) -> String {
    common::cinch_corpus::fill(&common::cinch_corpus::source("linear_facts", "program"), &[("_n_DEFS", &(defs_src()).to_string()), ("_n_body", &(body).to_string()), ("_n_main", &(main).to_string())])
}

/// The refusal every undischarged obligation names.
const NO_EVIDENCE: &str = "needs `Dec` evidence or a branch fact";

// ------------------------------------------------------------ loops

#[test]
fn loop_index_advances_under_its_bound() {
    // The recursive call owes `i + 1 <= n`; the branch's `i < n` is the
    // only fact, and `i < n` over integers is `i + 1 <= n`.
    expect_run(
        "nat-loop",
        &program(
            common::cinch_corpus::source("linear_facts", "loop_index_advances_under_its_bound"),
            "if sum-from 0 10 0 == 45 && sum-from 3 3 7 == 7 then 0 else 1",
        ),
        0,
    );
    // The bound is a measure: `list-length xs` is one opaque `Nat` value
    // (a pure global applied to its argument), here in both the
    // obligation and the fact.
    expect_run(
        "measure-loop",
        &program(
            common::cinch_corpus::source("linear_facts", "loop_index_advances_under_its_bound_2"),
            "if pairs 2 (Cons 5 (Cons 6 (Cons 7 (Cons 8 Nil)))) == 5 then 0 else 1",
        ),
        0,
    );
    // A polymorphic global's `Nat` result (`list-length :: List a ->
    // Nat`) is a fact term in a subtraction too.
    expect_run(
        "polymorphic-measure",
        &program(
            common::cinch_corpus::source("linear_facts", "loop_index_advances_under_its_bound_3"),
            "if room (Cons 'a' (Cons 'b' Nil)) == 7 then 0 else 1",
        ),
        0,
    );
}

// ------------------------------------------------------ differences

#[test]
fn a_difference_under_a_strict_bound_is_positive() {
    // `0 < n - i` is `i - n <= -1`, which is `i < n` itself.
    expect_run(
        "difference-positive",
        &program(
            common::cinch_corpus::source("linear_facts", "a_difference_under_a_strict_bound_is_positive"),
            "if remaining 3 10 == 7 && remaining 10 3 == 0 then 0 else 1",
        ),
        0,
    );
    // The same fact makes `n - i` a `NonZero` divisor (its negation `n -
    // i == 0` contradicts `i < n`).
    expect_run(
        "difference-divisor",
        &program(
            common::cinch_corpus::source("linear_facts", "a_difference_under_a_strict_bound_is_positive_2"),
            "if share 100 6 10 == 25 && share 100 10 10 == 0 then 0 else 1",
        ),
        0,
    );
    // A strict bound `i < n` also says `0 < n` (since `0 <= i`).
    expect_checks(
        "bound-positive",
        &program(
            common::cinch_corpus::source("linear_facts", "a_difference_under_a_strict_bound_is_positive_3"),
            "0",
        ),
    );
}

// --------------------------------------------------- chained bounds

#[test]
fn bounds_chain_through_other_variables() {
    // `i <= j` and `j < n` give `i < n`: `j` is in neither the obligation
    // nor the call, so the two facts are combined, not matched by name.
    expect_run(
        "nested-chain",
        &program(
            common::cinch_corpus::source("linear_facts", "bounds_chain_through_other_variables"),
            "if chained 2 4 5 == 25 && chained 2 5 5 == 0 then 0 else 1",
        ),
        0,
    );
    // The same chain through `&&`, and a three-link chain with slack.
    expect_checks(
        "and-chain",
        &program(
            common::cinch_corpus::source("linear_facts", "bounds_chain_through_other_variables_2"),
            "0",
        ),
    );
    // A `/=` fact splits into its two strict cases: with `i <= n`, `i /=
    // n` leaves only `i < n`.
    expect_run(
        "disequality-split",
        &program(
            common::cinch_corpus::source("linear_facts", "bounds_chain_through_other_variables_3"),
            "if step 2 5 == 25 && step 5 5 == 0 then 0 else 1",
        ),
        0,
    );
}

// ---------------------------------------------------- non-negativity

#[test]
fn nat_values_are_never_negative() {
    // No fact at all: `0 < i + 1` and `0 <= n` hold of every `Nat`.
    expect_run(
        "nat-nonnegative",
        &program(
            common::cinch_corpus::source("linear_facts", "nat_values_are_never_negative"),
            "if succ-positive 0 == 1 && from-zero 4 == 4 then 0 else 1",
        ),
        0,
    );
    // An `Int` may be negative: the same shape over `Int` is refused.
    expect_err(
        "int-may-be-negative",
        common::cinch_corpus::source("linear_facts", "nat_values_are_never_negative_2"),
        &[NO_EVIDENCE, "0 < (i + 1)"],
    );
}

// ---------------------------------------------------------- refusals

#[test]
fn off_by_one_is_refused() {
    // `i <= n` admits `i == n`, where `i < n` fails.
    expect_err(
        "off-by-one",
        &program(
            common::cinch_corpus::source("linear_facts", "off_by_one_is_refused"),
            "0",
        ),
        &[NO_EVIDENCE, "i < n"],
    );
    // A `/=` fact alone leaves `i > n` open.
    expect_err(
        "disequality-alone",
        &program(
            common::cinch_corpus::source("linear_facts", "off_by_one_is_refused_2"),
            "0",
        ),
        &[NO_EVIDENCE, "i < n"],
    );
}

#[test]
fn a_fact_over_another_variable_is_refused() {
    expect_err(
        "other-variable",
        &program(
            common::cinch_corpus::source("linear_facts", "a_fact_over_another_variable_is_refused"),
            "0",
        ),
        &[NO_EVIDENCE, "(i + 1) <= n"],
    );
    // A rebound name no longer denotes what the fact was about.
    expect_err(
        "rebound-name",
        &program(
            common::cinch_corpus::source("linear_facts", "a_fact_over_another_variable_is_refused_2"),
            "0",
        ),
        &[NO_EVIDENCE, "(i + 1) <= n"],
    );
}

#[test]
fn a_stale_fact_after_a_write_is_refused() {
    // The fact `copyOut m < n` speaks about the cell's contents before
    // the write; the combined discharge cites it, so the write refuses
    // it exactly as a single-fact discharge would be refused.
    expect_err(
        "stale-after-write",
        &program(
            common::cinch_corpus::source("linear_facts", "a_stale_fact_after_a_write_is_refused"),
            "0",
        ),
        &["stale evidence", "invalidated by the write"],
    );
    // Before any write the fact is valid.
    expect_checks(
        "use-before-write",
        &program(
            common::cinch_corpus::source("linear_facts", "a_stale_fact_after_a_write_is_refused_2"),
            "0",
        ),
    );
    // Re-tested after the write: the fresh fact is the one cited, not
    // the stale one of the same statement.
    expect_checks(
        "re-test-after-write",
        &program(
            common::cinch_corpus::source("linear_facts", "a_stale_fact_after_a_write_is_refused_3"),
            "0",
        ),
    );
}

// ------------------------------------------------- machine integers

/// `I64` with a user `Add` instance (the prelude gives machine integers
/// none): the instance wraps, so `i + 1` at `maxBound` is `minBound`.
fn i64_defs_src() -> &'static str {
    common::cinch_corpus::source("linear_facts", "i64_defs")
}

fn i64_program(body: &str, main: &str) -> String {
    common::cinch_corpus::fill(&common::cinch_corpus::source("linear_facts", "i64_program"), &[("_n_I64_DEFS", &(i64_defs_src()).to_string()), ("_n_body", &(body).to_string()), ("_n_main", &(main).to_string())])
}

#[test]
fn machine_integer_arithmetic_never_implies_through_overflow() {
    // Over `Nat`, `i + 1 < n` gives `i < n`.
    expect_checks(
        "nat-successor-bound",
        &program(
            common::cinch_corpus::source("linear_facts", "machine_integer_arithmetic_never_implies_through_overflow"),
            "0",
        ),
    );
    // Over `I64` it does not: at `i = maxBound` the instance's `i + 1`
    // wraps to `minBound`, below any `n`, while `i < n` fails.
    expect_err(
        "i64-successor-bound",
        &i64_program(
            common::cinch_corpus::source("linear_facts", "machine_integer_arithmetic_never_implies_through_overflow_2"),
            "0",
        ),
        &[NO_EVIDENCE, "i < n"],
    );
    // The edge is real: the condition holds at `maxBound` with `n = 0`.
    expect_run(
        "i64-wrap-edge",
        &i64_program(
            common::cinch_corpus::source("linear_facts", "machine_integer_arithmetic_never_implies_through_overflow_3"),
            "if wraps 9223372036854775807 0 then 0 else 1",
        ),
        0,
    );
    // `i + 1 <= n` from `i < n` is refused too: the instance's `+` is
    // code the solver does not read.
    expect_err(
        "i64-successor-goal",
        &i64_program(
            common::cinch_corpus::source("linear_facts", "machine_integer_arithmetic_never_implies_through_overflow_4"),
            "0",
        ),
        &[NO_EVIDENCE, "(i + 1) <= n"],
    );
    // Comparisons over machine values still chain, and the type's range
    // bounds a value: `i < n` with `n <= maxBound` gives `i < maxBound`.
    expect_run(
        "i64-chain-and-range",
        &i64_program(
            common::cinch_corpus::source("linear_facts", "machine_integer_arithmetic_never_implies_through_overflow_5"),
            "if chained 1 2 3 == 1 && not-max 4 5 == 4 && not-max 9223372036854775807 0 == 0 then 0 else 1",
        ),
        0,
    );
}


#[test]
fn generic_precondition_measures_use_the_checked_argument_telescope() {
    expect_checks("generic-measure-carrier", common::cinch_corpus::source("linear_facts", "generic_precondition_measures_use_the_checked_argument_telescope"));
    expect_err("wrong-measure-argument-carrier", common::cinch_corpus::source("linear_facts", "generic_precondition_measures_use_the_checked_argument_telescope_2"), &["index function argument carrier"]);
    expect_err("undeclared-measure-argument", common::cinch_corpus::source("linear_facts", "generic_precondition_measures_use_the_checked_argument_telescope_3"), &["unsolved"]);
}
