//! The temporal contract attributes on ordinary typed functions
//! (`design/relational-metaprogramming-proposal.md` sections 11.8 and 14.1):
//!
//! * `#[invariant(M)] n: S -> Bool` is `always P` over every reachable state.
//! * `#[deadlock-free(M)] n: S -> Bool` requires an enabled action at every
//!   reachable state where the predicate holds.
//! * `#[liveness(M, to = Q)] n: S -> Bool` is `P ~> Q` under the machine's
//!   fairness (`fair = [...]` adds obligations), or `eventually P` with no
//!   `to`. `assume = A` restricts reachability, and an `assume` that no
//!   reachable state satisfies is vacuous and refused, never passed.
//! * `#[refines(A)]` + `#[measure(g)]` on the view is a checked stuttering
//!   simulation: every silent step must strictly decrease `g`.
//!
//! The predicate is the annotated function's own body: the retired
//! `contract ... where always = (...)`, `from = ...` spellings have no
//! second copy to keep in sync. Every attribute argument the checker does
//! not understand is an error naming it.

mod common;

use cinch::driver::check_sources;

/// The program must check (the contract verifies).
fn expect_ok(name: &str, src: &str) {
    if let Err(e) = check_sources(src, "<test>") {
        panic!("{name}: expected the program to check, but it failed: {e}");
    }
}

/// The program must fail, with a message containing every fragment.
fn expect_err(name: &str, src: &str, fragments: &[&str]) {
    let e = match check_sources(src, "<test>") {
        Ok(_) => panic!("{name}: expected the program to be rejected, but it checked"),
        Err(e) => e.to_string(),
    };
    for f in fragments {
        assert!(e.contains(f), "{name}: expected `{f}` in the error, got: {e}");
    }
}

// ------------------------------------------------------------- `#[invariant]`

#[test]
fn invariant_holds_over_every_reachable_state() {
    expect_ok(
        "invariant passes",
        common::cinch_corpus::source("temporal_attrs", "invariant_holds_over_every_reachable_state"),
    );
}

#[test]
fn invariant_violation_names_the_state() {
    expect_err(
        "invariant fails",
        common::cinch_corpus::source("temporal_attrs", "invariant_violation_names_the_state"),
        &["temporal safety violation", "alwaysS0", "falsified at State"],
    );
}

// --------------------------------------------------------- `#[deadlock-free]`

#[test]
fn deadlock_free_holds_when_every_state_steps() {
    // `step` never returns `None` here, so every reachable state has an
    // enabled action and `deadlock_free (True)` holds.
    expect_ok(
        "deadlock-free passes",
        common::cinch_corpus::source("temporal_attrs", "deadlock_free_holds_when_every_state_steps"),
    );
}

#[test]
fn deadlock_free_violation_names_the_deadlock() {
    // `S2` has no enabled action, so `deadlock_free (True)` is false there.
    expect_err(
        "deadlock-free fails",
        common::cinch_corpus::source("temporal_attrs", "deadlock_free_violation_names_the_deadlock"),
        &["deadlock", "live"],
    );
}

// ------------------------------------------------------------- `#[liveness]`

#[test]
fn leads_to_fails_without_fairness_and_passes_with_it() {
    // A two-state cycle `PA <-> PB`. Without `fair` the machine may loop in
    // `PB` forever (`toB` re-enters it), so `PB ~> PA` fails. Declaring `toA`
    // fair makes that loop impossible, so the same contract holds.
    expect_err(
        "leads-to without fairness",
        common::cinch_corpus::source("temporal_attrs", "leads_to_fails_without_fairness_and_passes_with_it"),
        &["temporal liveness violation", "fromB"],
    );
    expect_ok(
        "leads-to with fairness",
        common::cinch_corpus::source("temporal_attrs", "leads_to_fails_without_fairness_and_passes_with_it_2"),
    );
}

#[test]
fn vacuous_assume_is_rejected_not_passed() {
    // `assume = (\s -> False)` admits no state, so the contract proves
    // nothing and must be refused.
    expect_err(
        "vacuous assume",
        common::cinch_corpus::source("temporal_attrs", "vacuous_assume_is_rejected_not_passed"),
        &["vacuous temporal contract", "0 reachable states"],
    );
}

// --------------------------------------------------------------- `#[stable]`

#[test]
fn stable_holds_when_the_fact_never_stops_holding() {
    // `step` never leaves `S2`, so once `atS2` holds it holds forever.
    expect_ok(
        "stable passes",
        common::cinch_corpus::source("temporal_attrs", "stable_holds_when_the_fact_never_stops_holding"),
    );
}

#[test]
fn stable_violation_names_the_recurrence() {
    // `atS1` holds at `S1` but `step` carries the machine to `S2`, so the
    // fact does not survive a step.
    expect_err(
        "stable fails",
        common::cinch_corpus::source("temporal_attrs", "stable_violation_names_the_recurrence"),
        &["temporal stability violation", "atS1"],
    );
}

// -------------------------------------------------------------- `#[refines]`

#[test]
fn refines_stutter_without_decreasing_measure_is_rejected() {
    // `rank` is 1 before the silent step and 0 after, but the step can be
    // taken from `rank = 1` only, so a constant measure never decreases and
    // the silent loop is unbounded.
    expect_err(
        "refines measure",
        common::cinch_corpus::source("temporal_attrs", "refines_stutter_without_decreasing_measure_is_rejected"),
        &["refinement liveness violation", "did not decrease"],
    );
}

#[test]
fn refines_stutter_with_decreasing_measure_is_accepted() {
    expect_ok(
        "refines measure passes",
        common::cinch_corpus::source("temporal_attrs", "refines_stutter_with_decreasing_measure_is_accepted"),
    );
}

// ------------------------------------------------------ unknown arguments

#[test]
fn unknown_attribute_argument_is_an_error_naming_it() {
    expect_err(
        "unknown liveness clause",
        common::cinch_corpus::source("temporal_attrs", "unknown_attribute_argument_is_an_error_naming_it"),
        &["does not understand the clause `eventually`"],
    );
}

#[test]
fn measure_without_refines_is_an_error() {
    expect_err(
        "measure alone",
        common::cinch_corpus::source("temporal_attrs", "measure_without_refines_is_an_error"),
        &["has no `#[refines(A)]`"],
    );
}

// --------------------------------------------------------- `#[recurrence]`

#[test]
fn recurrence_on_a_definition_holds_over_structural_recursion() {
    // The bound is the decreasing argument's size, and every cycle writes
    // the value the predicate admits, so the state recurs.
    expect_ok(
        "recurrence definition passes",
        common::cinch_corpus::source("temporal_attrs", "recurrence_on_a_definition_holds_over_structural_recursion"),
    );
}

#[test]
fn recurrence_on_a_definition_fails_when_a_cycle_does_not_re_establish() {
    // The recursive cycle never writes the state, so nothing re-establishes
    // `copyOut m < 5` between one call and the next.
    expect_err(
        "recurrence definition unwitnessed",
        common::cinch_corpus::source("temporal_attrs", "recurrence_on_a_definition_fails_when_a_cycle_does_not_re_establish"),
        &["temporal recurrence", "not witnessed at the recursive call", "no step of the cycle re-establishes"],
    );
}

#[test]
fn recurrence_on_a_definition_fails_when_the_written_value_violates_it() {
    // The same shape with the write mutated to `refSet m 9`: the step exists
    // but leaves the predicate false, so the cycle does not re-establish it.
    expect_err(
        "recurrence definition mutated guard",
        common::cinch_corpus::source("temporal_attrs", "recurrence_on_a_definition_fails_when_the_written_value_violates_it"),
        &["temporal recurrence", "not witnessed at the recursive call"],
    );
}

#[test]
fn recurrence_on_a_definition_without_a_structural_bound_is_refused() {
    // The bound of a recurrence claim comes from structural recursion. A
    // recursion whose descent is unbounded (here `n + 1`) has no bound, and
    // an obligation the checker cannot establish is refused, never trusted.
    expect_err(
        "recurrence definition unbounded",
        common::cinch_corpus::source("temporal_attrs", "recurrence_on_a_definition_without_a_structural_bound_is_refused"),
        &["not proved terminating", "no strictly decreasing parameter"],
    );
}

#[test]
fn recurrence_on_a_definition_needs_a_cycle() {
    // A recurrence claim is over the cycles of a recursion: a non-recursive
    // definition has none.
    expect_err(
        "recurrence definition non-recursive",
        common::cinch_corpus::source("temporal_attrs", "recurrence_on_a_definition_needs_a_cycle"),
        &["temporal recurrence", "has no cycle", "does not recurse"],
    );
}

#[test]
fn recurrence_on_a_definition_needs_mutable_state() {
    // The claim is over a `Mut` location its cycles re-establish: a predicate
    // that reads no mutable state claims nothing about the recursion.
    expect_err(
        "recurrence definition stateless",
        common::cinch_corpus::source("temporal_attrs", "recurrence_on_a_definition_needs_mutable_state"),
        &["temporal recurrence", "reads no mutable state"],
    );
}

#[test]
fn recurrence_on_a_machine_holds_when_the_state_recurs_on_every_fair_run() {
    // The retired `[]<> Q` machine claim: with `complete` and `submit` fair,
    // no fair cycle stays in `pending` forever.
    expect_ok(
        "recurrence machine passes",
        common::cinch_corpus::source("temporal_attrs", "recurrence_on_a_machine_holds_when_the_state_recurs_on_every_fair_run"),
    );
}

#[test]
fn recurrence_on_a_machine_fails_with_a_fair_cycle_counterexample() {
    // `atS1` holds once, but the machine then parks at `S2` forever: a fair
    // cycle that never re-establishes it.
    expect_err(
        "recurrence machine fails",
        common::cinch_corpus::source("temporal_attrs", "recurrence_on_a_machine_fails_with_a_fair_cycle_counterexample"),
        &["temporal recurrence violation", "atS1", "fair cycle"],
    );
}

#[test]
fn recurrence_on_a_machine_refuses_a_vacuous_claim() {
    // No reachable state satisfies the predicate, so `[]<> P` proves nothing
    // and must be refused rather than passed.
    expect_err(
        "recurrence machine vacuous",
        common::cinch_corpus::source("temporal_attrs", "recurrence_on_a_machine_refuses_a_vacuous_claim"),
        &["vacuous temporal contract", "0 reachable states"],
    );
}

#[test]
fn recurrence_rejects_a_leads_to_clause() {
    expect_err(
        "recurrence with to",
        common::cinch_corpus::source("temporal_attrs", "recurrence_rejects_a_leads_to_clause"),
        &["takes no `to` clause"],
    );
}

#[test]
fn recurrence_naming_nothing_is_an_error() {
    expect_err(
        "recurrence unknown target",
        common::cinch_corpus::source("temporal_attrs", "recurrence_naming_nothing_is_an_error"),
        &["E-RECURRENCE-NOT-FOUND", "nothinghere"],
    );
}

// ------------------------------------------------- machine name resolution

#[test]
fn a_bare_machine_name_resolves_to_the_attributes_own_module_first() {
    // `a.below3` names `Walk`, which both modules declare: it means `a`'s.
    // `b`'s own `#[invariant(Walk)]` checks `b`'s machine, so the bound that
    // only `b` satisfies passes there.
    expect_ok(
        "own-module machine",
        common::cinch_corpus::source("temporal_attrs", "a_bare_machine_name_resolves_to_the_attributes_own_module_first"),
    );
}

#[test]
fn a_bare_machine_name_checks_the_own_modules_machine_not_a_namesake() {
    // `a`'s `Walk` reaches `n = 2`, so the bound `n < 2` fails there even
    // though `b`'s `Walk` would satisfy it.
    expect_err(
        "own-module machine is the one checked",
        common::cinch_corpus::source("temporal_attrs", "a_bare_machine_name_checks_the_own_modules_machine_not_a_namesake"),
        &["temporal safety violation", "below3"],
    );
}

#[test]
fn a_bare_machine_name_declared_elsewhere_twice_is_ambiguous() {
    expect_err(
        "ambiguous foreign machine",
        common::cinch_corpus::source("temporal_attrs", "a_bare_machine_name_declared_elsewhere_twice_is_ambiguous"),
        &["E-MACHINE-AMBIGUOUS", "Walk"],
    );
}

#[test]
fn a_qualified_machine_name_reaches_another_modules_machine() {
    expect_ok(
        "qualified foreign machine",
        common::cinch_corpus::source("temporal_attrs", "a_qualified_machine_name_reaches_another_modules_machine"),
    );
}
