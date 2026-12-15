//! Property definitions written inside a `machine` block
//! (`design/relational-metaprogramming-proposal.md` section 14.1: temporal
//! contracts are `#[invariant(M)]` / `#[liveness(M)]` / `#[recurrence(M)]` /
//! `#[refines(Spec)]` attributes, "or clauses inside `machine`").
//!
//! The block already says which machine a property is about, so the attribute
//! written inside it carries no machine name: `#[invariant]`,
//! `#[deadlock-free]`, `#[stable]`, `#[liveness(to = Q)]`,
//! `#[recurrence(...)]`, and `#[refines(Abstract)]` (+ `#[measure(g)]` beside
//! it). The parser fills the implied machine in and hoists the definition to
//! module level, so the in-block form *is* the standalone form: the same
//! checkers run, the same interface contract facts are recorded, and the same
//! manifest rows appear.

mod common;

use cinch::driver::check_sources_full_report;
use common::source_frontend::check_sources;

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
fn in_machine_invariant_holds_over_every_reachable_state() {
    expect_ok(
        "in-machine invariant passes",
        common::cinch_corpus::source("machine_clauses", "in_machine_invariant_holds_over_every_reachable_state"),
    );
}

#[test]
fn in_machine_invariant_violation_names_the_state() {
    expect_err(
        "in-machine invariant fails",
        common::cinch_corpus::source("machine_clauses", "in_machine_invariant_violation_names_the_state"),
        &["temporal safety violation", "alwaysS0", "falsified at State"],
    );
}

// --------------------------------------------------------- `#[deadlock-free]`

#[test]
fn in_machine_deadlock_free_holds_when_every_state_steps() {
    expect_ok(
        "in-machine deadlock-free passes",
        common::cinch_corpus::source("machine_clauses", "in_machine_deadlock_free_holds_when_every_state_steps"),
    );
}

#[test]
fn in_machine_deadlock_free_violation_names_the_deadlock() {
    expect_err(
        "in-machine deadlock-free fails",
        common::cinch_corpus::source("machine_clauses", "in_machine_deadlock_free_violation_names_the_deadlock"),
        &["deadlock", "live"],
    );
}

// ------------------------------------------------------------- `#[liveness]`

#[test]
fn in_machine_leads_to_fails_without_fairness() {
    // Without `fair`, the machine may loop in `PB` forever (`toB` re-enters
    // it), so `PB ~> PA` fails.
    expect_err(
        "in-machine leads-to without fairness",
        common::cinch_corpus::source("machine_clauses", "in_machine_leads_to_fails_without_fairness"),
        &["temporal liveness violation", "fromB"],
    );
}

#[test]
fn in_machine_leads_to_passes_with_fairness() {
    // Declaring `toA` fair makes that loop impossible, so the same contract,
    // still written inside the block, holds.
    expect_ok(
        "in-machine leads-to with fairness",
        common::cinch_corpus::source("machine_clauses", "in_machine_leads_to_passes_with_fairness"),
    );
}

#[test]
fn in_machine_vacuous_assume_is_rejected_not_passed() {
    expect_err(
        "in-machine vacuous assume",
        common::cinch_corpus::source("machine_clauses", "in_machine_vacuous_assume_is_rejected_not_passed"),
        &["vacuous temporal contract", "0 reachable states"],
    );
}

// --------------------------------------------------------------- `#[stable]`

#[test]
fn in_machine_stable_holds_when_the_fact_never_stops_holding() {
    expect_ok(
        "in-machine stable passes",
        common::cinch_corpus::source("machine_clauses", "in_machine_stable_holds_when_the_fact_never_stops_holding"),
    );
}

#[test]
fn in_machine_stable_violation_names_the_recurrence() {
    expect_err(
        "in-machine stable fails",
        common::cinch_corpus::source("machine_clauses", "in_machine_stable_violation_names_the_recurrence"),
        &["temporal stability violation", "atS1"],
    );
}

// --------------------------------------------------------- `#[recurrence]`

#[test]
fn in_machine_recurrence_holds_on_every_fair_run() {
    expect_ok(
        "in-machine recurrence passes",
        common::cinch_corpus::source("machine_clauses", "in_machine_recurrence_holds_on_every_fair_run"),
    );
}

#[test]
fn in_machine_recurrence_fails_with_a_fair_cycle_counterexample() {
    expect_err(
        "in-machine recurrence fails",
        common::cinch_corpus::source("machine_clauses", "in_machine_recurrence_fails_with_a_fair_cycle_counterexample"),
        &["temporal recurrence violation", "atS1", "fair cycle"],
    );
}

#[test]
fn in_machine_recurrence_refuses_a_vacuous_claim() {
    expect_err(
        "in-machine recurrence vacuous",
        common::cinch_corpus::source("machine_clauses", "in_machine_recurrence_refuses_a_vacuous_claim"),
        &["vacuous temporal contract", "0 reachable states"],
    );
}

// -------------------------------------------------------------- `#[refines]`

#[test]
fn in_machine_refines_stutter_with_decreasing_measure_is_accepted() {
    expect_ok(
        "in-machine refines passes",
        common::cinch_corpus::source("machine_clauses", "in_machine_refines_stutter_with_decreasing_measure_is_accepted"),
    );
}

#[test]
fn in_machine_refines_stutter_without_decreasing_measure_is_rejected() {
    expect_err(
        "in-machine refines measure",
        common::cinch_corpus::source("machine_clauses", "in_machine_refines_stutter_without_decreasing_measure_is_rejected"),
        &["refinement liveness violation", "did not decrease"],
    );
}

#[test]
fn in_machine_refines_without_measure_is_still_checked() {
    // The same stutter with no `#[measure]`: safety refinement holds (the
    // abstract machine has no liveness claim), so the program checks.
    expect_ok(
        "in-machine refines without measure",
        common::cinch_corpus::source("machine_clauses", "in_machine_refines_without_measure_is_still_checked"),
    );
}

// ---------------------------------------------------- explicit name refusal

#[test]
fn in_machine_invariant_naming_the_machine_is_an_error_naming_it() {
    expect_err(
        "in-machine explicit machine name",
        common::cinch_corpus::source("machine_clauses", "in_machine_invariant_naming_the_machine_is_an_error_naming_it"),
        &["takes no machine name", "CounterM"],
    );
}

#[test]
fn in_machine_liveness_naming_the_machine_is_an_error_naming_it() {
    expect_err(
        "in-machine explicit machine name in liveness",
        common::cinch_corpus::source("machine_clauses", "in_machine_liveness_naming_the_machine_is_an_error_naming_it"),
        &["takes no machine name", "CounterM"],
    );
}

#[test]
fn in_machine_refines_naming_the_enclosing_machine_is_a_self_refinement() {
    expect_err(
        "in-machine self-refinement",
        common::cinch_corpus::source("machine_clauses", "in_machine_refines_naming_the_enclosing_machine_is_a_self_refinement"),
        &["its own abstract target", "ConcM"],
    );
}

#[test]
fn in_machine_definition_without_a_temporal_attribute_is_refused() {
    expect_err(
        "in-machine unannotated definition",
        common::cinch_corpus::source("machine_clauses", "in_machine_definition_without_a_temporal_attribute_is_refused"),
        &["no temporal contract attribute", "helper"],
    );
}

// ------------------------------------------------------- mutated guard fails

#[test]
fn in_machine_mutated_guard_is_rejected() {
    // The predicate's guard is weakened from `<= 2` to `< 1`, which `accept`
    // falsifies: the same contract that passes above now fails, so the
    // in-block form is checked against the real machine and not merely
    // recorded.
    expect_err(
        "in-machine mutated guard",
        common::cinch_corpus::source("machine_clauses", "in_machine_mutated_guard_is_rejected"),
        &["temporal safety violation", "pool-capacity", "falsified at State"],
    );
}

// ------------------------------------------------------------ equivalence

/// The `#[invariant]` program in both spellings of the same contract: the
/// property written inside the block, and written beside the machine with the
/// machine named.
fn invariant_pair() -> (&'static str, &'static str) {
    (
        common::cinch_corpus::source("machine_clauses", "in_machine_and_standalone_forms_produce_the_same_result"),
        common::cinch_corpus::source("machine_clauses", "in_machine_and_standalone_forms_produce_the_same_result_2"),
    )
}

#[test]
fn in_machine_and_standalone_forms_produce_the_same_result() {
    let (in_block, standalone) = invariant_pair();
    expect_ok("in-block spelling", &in_block);
    expect_ok("standalone spelling", &standalone);
}

/// The interface-visible facts a verified machine contract leaves behind: the
/// machine report's contract rows (name, kind, formula, assumptions, verdict,
/// detail) and the `meta/machine-contracts` row, without the source span, which
/// necessarily differs between two spellings of the same program.
fn machine_facts(src: &str) -> (Vec<String>, Vec<String>) {
    let (_prog, _ifaces, report) =
        check_sources_full_report(src, "<test>").expect("both spellings check");
    let mut reports: Vec<String> = report
        .machines
        .iter()
        .flat_map(|m| {
            m.contracts.iter().map(|c| {
                format!(
                    "{}.{}|{}|{}|{}|{:?}|{}",
                    m.module, m.name, c.name, c.kind, c.formula, c.assumptions, c.detail
                )
            })
        })
        .collect();
    reports.sort();
    let mut rows: Vec<String> = report
        .meta_tables
        .get("meta/machine-contracts")
        .map(|rows| {
            rows.iter()
                .map(|row| {
                    // The last column is the source span; it differs by
                    // construction between the two spellings.
                    row.iter()
                        .take(row.len().saturating_sub(1))
                        .map(|v| format!("{v:?}"))
                        .collect::<Vec<_>>()
                        .join("|")
                })
                .collect()
        })
        .unwrap_or_default();
    rows.sort();
    (reports, rows)
}

#[test]
fn in_machine_and_standalone_forms_record_the_same_interface_facts() {
    let (in_block, standalone) = invariant_pair();
    let (block_reports, block_rows) = machine_facts(&in_block);
    let (standalone_reports, standalone_rows) = machine_facts(&standalone);
    assert_eq!(
        block_reports, standalone_reports,
        "the in-block and standalone spellings must record the same machine contract facts"
    );
    assert_eq!(
        block_rows, standalone_rows,
        "the in-block and standalone spellings must record the same `meta/machine-contracts` rows"
    );
    assert!(
        !block_reports.is_empty(),
        "the invariant must record a contract fact, or the comparison is vacuous"
    );
}

#[test]
fn in_machine_and_standalone_forms_agree_on_a_failing_contract() {
    // The equivalence holds for failures too: both spellings reject the same
    // weakened guard with the same violation kind and the same contract name.
    let (in_block, standalone) = invariant_pair();
    let weakened = |src: &str| {
        src.replace(
            "      S0 -> True\n      S1 -> True\n      S2 -> True",
            "      S0 -> True\n      S1 -> False\n      S2 -> True",
        )
        .replace(
            "    S0 -> True\n    S1 -> True\n    S2 -> True",
            "    S0 -> True\n    S1 -> False\n    S2 -> True",
        )
    };
    let block_err = check_sources(&weakened(&in_block), "<test>")
        .expect_err("in-block weakened guard is rejected")
        .to_string();
    let standalone_err = check_sources(&weakened(&standalone), "<test>")
        .expect_err("standalone weakened guard is rejected")
        .to_string();
    for fragment in ["temporal safety violation", "bounded", "falsified at State"] {
        assert!(
            block_err.contains(fragment),
            "in-block error must name `{fragment}`, got: {block_err}"
        );
        assert!(
            standalone_err.contains(fragment),
            "standalone error must name `{fragment}`, got: {standalone_err}"
        );
    }
}

// ------------------------------------------------------- multiple properties

#[test]
fn in_machine_several_properties_all_verify() {
    // One block holds a safety invariant, a deadlock-freedom claim, and a
    // persistence claim at once; each is checked against the same machine.
    expect_ok(
        "in-machine several properties",
        common::cinch_corpus::source("machine_clauses", "in_machine_several_properties_all_verify"),
    );
}

#[test]
fn in_machine_property_can_be_a_signature_and_several_equations() {
    // A property definition is an ordinary function: several equations over
    // the machine state are one predicate, exactly as at module level.
    expect_ok(
        "in-machine multi-equation property",
        common::cinch_corpus::source("machine_clauses", "in_machine_property_can_be_a_signature_and_several_equations"),
    );
}
