//! Index-position carrier rules under Draft 0.3's unified refinement form
//! (`{ x: T | P }`) and `type` aliases.
//!
//! These pin the three defects the stdlib migration exposed, each of which
//! rejected the prelude's own contracts:
//!
//!   alias predicates   a `type` alias whose right-hand side is a
//!                      refinement is a refinement TYPE, so `NonZero Nat`
//!                      is a carrier rather than the proposition `NonZero
//!                      n`; the alias-cycle check reads a refinement's
//!                      predicate as a proposition, never as an alias
//!                      reference;
//!   parametric carriers a parametric refinement states its predicate
//!                      once and decides it per instantiation, so an open
//!                      carrier is deferred rather than refused;
//!   integer comparisons two integer sorts name exact integers, so a
//!                      proposition may compare `Nat` against `I64` (the
//!                      `nat-from-i64`/`bytes-len-i64` contract shape).
//!
//! These are `#[ignore]`d while the base family still stops on an earlier
//! module: `data/char.cinch` fails its own header conversion, so no test
//! that loads the embedded family can run. They exercise fixes that are
//! already in place and pass once the family reaches them.

mod common;

use common::source_frontend::check_sources;

fn accepts(name: &str, src: &str) {
    if let Err(error) = check_sources(src, name) {
        panic!("{name}: expected the module to check: {error}");
    }
}

fn rejects(name: &str, src: &str, needle: &str) {
    match check_sources(src, name) {
        Ok(()) => panic!("{name}: expected an error containing {needle:?}"),
        Err(error) => assert!(
            error.contains(needle),
            "{name}: error {error:?} does not contain {needle:?}"
        ),
    }
}

#[test]
#[ignore = "blocked by the base family's signature-law index lookup bug"]
fn a_type_alias_whose_rhs_is_a_refinement_is_a_carrier_not_a_predicate() {
    // The alias's predicate shares the alias's name. The cycle check must
    // not read the predicate as an alias reference, and a use in argument
    // position must read the refinement TYPE (`NonZero Nat`), which is what
    // the divisor contracts in the prelude spell.
    accepts(
        "alias-refinement",
        common::cinch_corpus::source("draft03_index_carriers", "a_type_alias_whose_rhs_is_a_refinement_is_a_carrier_not_a_predicate"),
    );
}

#[test]
#[ignore = "blocked by the base family's signature-law index lookup bug"]
fn a_parametric_refinement_defers_its_predicate_to_each_instantiation() {
    // The carrier is a parameter, so the predicate is stated once and
    // decided where the carrier is fixed: an open carrier is not a wrong
    // carrier.
    accepts(
        "parametric-refinement",
        common::cinch_corpus::source("draft03_index_carriers", "a_parametric_refinement_defers_its_predicate_to_each_instantiation"),
    );
}

#[test]
#[ignore = "blocked by the base family's signature-law index lookup bug"]
fn a_named_refinement_predicate_takes_its_index_arguments_and_one_value() {
    // One spelling for the type and its predicate: `InRange 0 255 r` is the
    // predicate of the type `InRange 0 255 Nat`.
    accepts(
        "refinement-predicate-former",
        common::cinch_corpus::source("draft03_index_carriers", "a_named_refinement_predicate_takes_its_index_arguments_and_one_value"),
    );
}

#[test]
#[ignore = "blocked by the base family's signature-law index lookup bug"]
fn a_proposition_compares_integer_values_across_carriers() {
    // `Nat` and `I64` are distinct carriers whose values are both exact
    // integers. The prelude's conversion and measure contracts state that
    // the result's value equals the argument's (`nat-from-i64`,
    // `bytes-len-i64`), so the proposition must accept the comparison while
    // the term keeps its own sort.
    accepts(
        "cross-carrier-comparison",
        common::cinch_corpus::source("draft03_index_carriers", "a_proposition_compares_integer_values_across_carriers"),
    );
}

#[test]
#[ignore = "blocked by the base family's signature-law index lookup bug"]
fn a_non_integer_carrier_still_must_agree() {
    // Relaxing integer carriers must not relax anything else: comparing a
    // `Bool` index against a `Nat` one is still a mismatch.
    rejects(
        "non-integer-carrier",
        common::cinch_corpus::source("draft03_index_carriers", "a_non_integer_carrier_still_must_agree"),
        common::cinch_corpus::source("draft03_index_carriers", "a_non_integer_carrier_still_must_agree_2"),
    );
}

#[test]
#[ignore = "blocked by the base family's signature-law index lookup bug"]
fn a_refinement_binder_may_restate_a_value_parameter() {
    // `(x: { x: F32 | Finite x })` is the natural spelling of "this
    // argument is finite": the refinement binder names the refined value
    // and is scoped to the refinement.
    accepts(
        "value-binder-shadowing",
        common::cinch_corpus::source("draft03_index_carriers", "a_refinement_binder_may_restate_a_value_parameter"),
    );
}

#[test]
#[ignore = "blocked by the base family's signature-law index lookup bug"]
fn a_refinement_binder_may_not_shadow_a_type_variable() {
    // Rebinding a type variable inside a refinement would silently change
    // what the predicate says.
    rejects(
        "type-binder-shadowing",
        common::cinch_corpus::source("draft03_index_carriers", "a_refinement_binder_may_not_shadow_a_type_variable"),
        "shadows an enclosing type or index variable",
    );
}
