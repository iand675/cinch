//! Results that lie in a known range by construction state it in their
//! types (`design/refinement-types.md`, "refined results"): a widening
//! conversion's `InRange lo hi`, `mask-i64`'s `[0, m]`, `char-code`'s
//! scalar range, `nat-rem`'s `r < d`, and the value-keeping `Nat`/`Int`/
//! `I64` conversions. The range reaches the difference-logic discharge as
//! a fact (a let-bound result's refined type, or an application's result
//! refinement inside an obligation), and where no range is demanded the
//! value is its number. `nat-from-i64`, `nat-to-i64` and `int-to-i64`
//! state the range they need, so a value out of range is a compile error
//! and the `checked-*` forms answer `None`.

mod common;

use common::source_frontend::{check_sources, run_source};

fn expect_run(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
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

#[test]
fn a_widening_conversion_discharges_a_subtraction_and_nat_from_i64() {
    expect_run(
        "widening",
        common::cinch_corpus::source("range_facts", "a_widening_conversion_discharges_a_subtraction_and_nat_from_i64"),
        0,
    );
}

#[test]
fn widening_intrinsics_preserve_signed_values_and_prove_named_bounds() {
    let source = common::cinch_corpus::source("range_facts", "widening_intrinsics_preserve_signed_values_and_prove_named_bounds");
    expect_run("signed-and-unsigned", source, 42);
    expect_err("too-small", &source.replace("AtMost 255 r", "AtMost 254 r"), &["the intrinsic promises"]);
}

#[test]
fn addition_preserves_a_refined_operand_in_either_position() {
    for expression in ["65 + nat-rem n 10", "nat-rem n 10 + 65"] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("range_facts", "addition_preserves_a_refined_operand_in_either_position"), &[("_n_expression", &(expression).to_string())]);
        expect_run(expression, &source, 0);
        expect_err(expression, &source.replace("0 74 Nat", "0 73 Nat"), &["73"]);
    }
}

#[test]
fn the_mask_bounds_its_result() {
    expect_run(
        "mask",
        common::cinch_corpus::source("range_facts", "the_mask_bounds_its_result"),
        0,
    );
    // `bit-and-i64` itself promises nothing: a negative mask is an
    // ordinary use of it.
    expect_err(
        "bit-and-promises-nothing",
        common::cinch_corpus::source("range_facts", "the_mask_bounds_its_result_2"),
        &["the obligation `0 <= "],
    );
    // The mask's own range needs a non-negative mask.
    expect_err(
        "negative-mask",
        common::cinch_corpus::source("range_facts", "the_mask_bounds_its_result_3"),
        &["0 <= "],
    );
}

#[test]
fn char_code_is_a_scalar_value() {
    expect_run(
        "char-code",
        common::cinch_corpus::source("range_facts", "char_code_is_a_scalar_value"),
        0,
    );
}

#[test]
fn a_refined_result_is_its_number_in_ordinary_use() {
    expect_run(
        "no-friction",
        common::cinch_corpus::source("range_facts", "a_refined_result_is_its_number_in_ordinary_use"),
        0,
    );
}

#[test]
fn an_out_of_range_use_is_refused() {
    expect_err(
        "signed-source",
        common::cinch_corpus::source("range_facts", "an_out_of_range_use_is_refused"),
        &["the obligation `0 <= "],
    );
    expect_err(
        "range-too-wide",
        common::cinch_corpus::source("range_facts", "an_out_of_range_use_is_refused_2"),
        &["<= 255"],
    );
    expect_err(
        "nat-to-i64-unbounded",
        common::cinch_corpus::source("range_facts", "an_out_of_range_use_is_refused_3"),
        &["9223372036854775807"],
    );
    // A declaration may state only what an intrinsic promises.
    expect_err(
        "false-promise",
        common::cinch_corpus::source("range_facts", "an_out_of_range_use_is_refused_4"),
        &["the intrinsic promises"],
    );
}

#[test]
fn the_conversions_are_total() {
    expect_run(
        "total",
        common::cinch_corpus::source("range_facts", "the_conversions_are_total"),
        0,
    );
}

#[test]
fn hash_int_hashes_a_huge_int_without_converting() {
    expect_run(
        "hash-int",
        common::cinch_corpus::source("range_facts", "hash_int_hashes_a_huge_int_without_converting"),
        0,
    );
}

#[test]
fn an_intrinsic_given_a_huge_nat_answers_totally() {
    // A `Nat` count past `i64` clamps in the intrinsic unit: the buffer
    // no allocation can hold is the defined heap `Exhausted` exit (73),
    // never a conversion fault.
    expect_run(
        "huge-count",
        common::cinch_corpus::source("range_facts", "an_intrinsic_given_a_huge_nat_answers_totally"),
        73,
    );
}

#[test]
fn a_cps_call_drops_its_argument_fact() {
    // Under a handler a call elaborates in continuation-passing style: it
    // still checks, and its result is a plain number.
    expect_run(
        "cps-checks",
        common::cinch_corpus::source("range_facts", "a_cps_call_drops_its_argument_fact"),
        0,
    );
    // The handler return clause sees the carrier after the continuation's
    // private argument goes out of scope. Its returned number still runs.
    expect_run(
        "cps-result",
        common::cinch_corpus::source("range_facts", "a_cps_call_drops_its_argument_fact_2"),
        65,
    );
    // No range is assumed there: a subtraction that would need one is
    // refused (under a handler `-` at `Nat` is not applied directly, so
    // its obligation cannot even be stated).
    expect_err(
        "cps-no-fact",
        common::cinch_corpus::source("range_facts", "a_cps_call_drops_its_argument_fact_3"),
        &["`-` needs `arg2 <= arg1`"],
    );
    // Outside a handler the remainder carries `r < 7`.
    expect_run(
        "direct-fact",
        common::cinch_corpus::source("range_facts", "a_cps_call_drops_its_argument_fact_4"),
        0,
    );
}

#[test]
fn a_function_value_keeps_its_refined_result() {
    // A function flows into a function type covariantly in its result:
    // an alias at the full refined type keeps the range (and the result
    // naming its argument), the same function at a plain type or under a
    // type variable is its numbers, and the alias's result is evidence
    // at its call.
    expect_run(
        "function-value",
        common::cinch_corpus::source("range_facts", "a_function_value_keeps_its_refined_result"),
        0,
    );
}
