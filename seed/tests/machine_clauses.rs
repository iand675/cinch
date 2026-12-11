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

/// A two-state walk `S0 -> S1 -> S2` with the property definitions written
/// *inside* `machine CounterM`.
const WALK: &str = "\
module Main
  data Step | S0 | S1 | S2
  data Counter = { val: Step }

  step: Counter -> Option Counter
  step s = case s.val of
    S0 -> Some (Counter { val = S1 })
    S1 -> Some (Counter { val = S2 })
    S2 -> None

  machine CounterM
    state = Counter
    init = Counter { val = S0 }
    max_states = 16
    actions = [step]
";

/// `WALK` with a self-loop at `S2`, so every reachable state steps and the
/// machine can stay in `S2` forever.
fn walk_looping() -> String {
    WALK.replace("S2 -> None", "S2 -> Some (Counter { val = S2 })")
}

// ------------------------------------------------------------- `#[invariant]`

#[test]
fn in_machine_invariant_holds_over_every_reachable_state() {
    expect_ok(
        "in-machine invariant passes",
        &format!(
            "{WALK}
    #[invariant]
    reachable: Counter -> Bool
    reachable _ = True

  main: Int
  main = 0
"
        ),
    );
}

#[test]
fn in_machine_invariant_violation_names_the_state() {
    expect_err(
        "in-machine invariant fails",
        &format!(
            "{WALK}
    #[invariant]
    alwaysS0: Counter -> Bool
    alwaysS0 s = case s.val of
      S0 -> True
      S1 -> False
      S2 -> False

  main: Int
  main = 0
"
        ),
        &["temporal safety violation", "alwaysS0", "falsified at State"],
    );
}

// --------------------------------------------------------- `#[deadlock-free]`

#[test]
fn in_machine_deadlock_free_holds_when_every_state_steps() {
    expect_ok(
        "in-machine deadlock-free passes",
        &format!(
            "{}
    #[deadlock-free]
    live: Counter -> Bool
    live _ = True

  main: Int
  main = 0
",
            walk_looping()
        ),
    );
}

#[test]
fn in_machine_deadlock_free_violation_names_the_deadlock() {
    expect_err(
        "in-machine deadlock-free fails",
        &format!(
            "{WALK}
    #[deadlock-free]
    live: Counter -> Bool
    live _ = True

  main: Int
  main = 0
"
        ),
        &["deadlock", "live"],
    );
}

// ------------------------------------------------------------- `#[liveness]`

/// A two-state cycle `PA <-> PB` with its liveness claim written in the block.
fn cycle_src(actions_clause: &str) -> String {
    format!(
        "\
module Main
  data P | PA | PB
  data S = {{ p: P }}

  toB: S -> S
  toB _ = S {{ p = PB }}

  toA: S -> S
  toA _ = S {{ p = PA }}

  is-pa: S -> Bool
  is-pa s = case s.p of
    PA -> True
    PB -> False

  machine CycM
    state = S
    init = S {{ p = PA }}
    max_states = 8
    actions = [toB, toA]
{actions_clause}
    #[liveness(to = (\\s -> is-pa s))]
    fromB: S -> Bool
    fromB s = case s.p of
      PA -> False
      PB -> True

  main: Int
  main = 0
"
    )
}

#[test]
fn in_machine_leads_to_fails_without_fairness() {
    // Without `fair`, the machine may loop in `PB` forever (`toB` re-enters
    // it), so `PB ~> PA` fails.
    expect_err(
        "in-machine leads-to without fairness",
        &cycle_src(""),
        &["temporal liveness violation", "fromB"],
    );
}

#[test]
fn in_machine_leads_to_passes_with_fairness() {
    // Declaring `toA` fair makes that loop impossible, so the same contract,
    // still written inside the block, holds.
    expect_ok(
        "in-machine leads-to with fairness",
        &cycle_src("    fair = [toA]\n"),
    );
}

#[test]
fn in_machine_vacuous_assume_is_rejected_not_passed() {
    expect_err(
        "in-machine vacuous assume",
        &format!(
            "{WALK}
    #[liveness(to = (\\s -> True), assume = (\\s -> False))]
    unreachable: Counter -> Bool
    unreachable _ = True

  main: Int
  main = 0
"
        ),
        &["vacuous temporal contract", "0 reachable states"],
    );
}

// --------------------------------------------------------------- `#[stable]`

#[test]
fn in_machine_stable_holds_when_the_fact_never_stops_holding() {
    expect_ok(
        "in-machine stable passes",
        &format!(
            "{}
    #[stable]
    atS2: Counter -> Bool
    atS2 s = case s.val of
      S2 -> True
      _ -> False

  main: Int
  main = 0
",
            walk_looping()
        ),
    );
}

#[test]
fn in_machine_stable_violation_names_the_recurrence() {
    expect_err(
        "in-machine stable fails",
        &format!(
            "{WALK}
    #[stable]
    atS1: Counter -> Bool
    atS1 s = case s.val of
      S1 -> True
      _ -> False

  main: Int
  main = 0
"
        ),
        &["temporal stability violation", "atS1"],
    );
}

// --------------------------------------------------------- `#[recurrence]`

#[test]
fn in_machine_recurrence_holds_on_every_fair_run() {
    expect_ok(
        "in-machine recurrence passes",
        "\
module Main
  data Job = { pending: Bool, ticks: Nat }

  tick: Job -> Option Job
  tick s =
    if s.ticks < 2
    then Some (Job { ..s, ticks = s.ticks + 1 })
    else Some (Job { ..s, ticks = 0 })

  complete: Job -> Option Job
  complete s = if s.pending then Some (Job { ..s, pending = False }) else None

  submit: Job -> Option Job
  submit s = if not s.pending then Some (Job { ..s, pending = True }) else None

  machine JobService
    state = Job
    init = Job { pending = True, ticks = 0 }
    actions = [tick, complete, submit]
    fair = [complete, submit]

    #[recurrence]
    idle-recurs: Job -> Bool
    idle-recurs s = not s.pending

  main: Int
  main = 0
",
    );
}

#[test]
fn in_machine_recurrence_fails_with_a_fair_cycle_counterexample() {
    expect_err(
        "in-machine recurrence fails",
        &format!(
            "{}
    #[recurrence]
    atS1: Counter -> Bool
    atS1 s = case s.val of
      S1 -> True
      _ -> False

  main: Int
  main = 0
",
            walk_looping()
        ),
        &["temporal recurrence violation", "atS1", "fair cycle"],
    );
}

#[test]
fn in_machine_recurrence_refuses_a_vacuous_claim() {
    expect_err(
        "in-machine recurrence vacuous",
        &format!(
            "{WALK}
    #[recurrence]
    unreachable: Counter -> Bool
    unreachable _ = False

  main: Int
  main = 0
"
        ),
        &["vacuous temporal contract", "0 reachable states"],
    );
}

// -------------------------------------------------------------- `#[refines]`

/// A concrete machine that takes one silent step (the view is constant) beside
/// an abstract machine that must advance; the refinement view is written inside
/// the concrete block.
fn stutter_src(measure: &str) -> String {
    format!(
        "\
module Main
  data P | PA | PB
  data Conc = {{ p: P, rank: Nat }}
  data Abs = {{ p: P }}

  view: Conc -> Abs
  view s = Abs {{ p = s.p }}

  rank: Conc -> Nat
  rank s = s.rank

  silent: Conc -> Option Conc
  silent s = case s.rank of
    0 -> None
    _ -> Some (Conc {{ p = s.p, rank = 0 }})

  absAdvance: Abs -> Abs
  absAdvance _ = Abs {{ p = PB }}

  machine AbsM
    state = Abs
    init = Abs {{ p = PA }}
    max_states = 8
    actions = [absAdvance]

  machine ConcM
    state = Conc
    init = Conc {{ p = PA, rank = 1 }}
    max_states = 8
    actions = [silent]
{measure}
  main: Int
  main = 0
"
    )
}

#[test]
fn in_machine_refines_stutter_with_decreasing_measure_is_accepted() {
    expect_ok(
        "in-machine refines passes",
        &stutter_src(
            "
    #[refines(AbsM)]
    #[measure(rank)]
    viewFn: Conc -> Abs
    viewFn s = view s
",
        ),
    );
}

#[test]
fn in_machine_refines_stutter_without_decreasing_measure_is_rejected() {
    expect_err(
        "in-machine refines measure",
        &format!(
            "{}
  constantRank: Conc -> Nat
  constantRank _ = 7

  main: Int
  main = 0
",
            stutter_src(
                "
    #[refines(AbsM)]
    #[measure(constantRank)]
    viewFn: Conc -> Abs
    viewFn s = view s
",
            )
            .replace("\n  main: Int\n  main = 0\n", "")
        ),
        &["refinement liveness violation", "did not decrease"],
    );
}

#[test]
fn in_machine_refines_without_measure_is_still_checked() {
    // The same stutter with no `#[measure]`: safety refinement holds (the
    // abstract machine has no liveness claim), so the program checks.
    expect_ok(
        "in-machine refines without measure",
        &stutter_src(
            "
    #[refines(AbsM)]
    viewFn: Conc -> Abs
    viewFn s = view s
",
        ),
    );
}

// ---------------------------------------------------- explicit name refusal

#[test]
fn in_machine_invariant_naming_the_machine_is_an_error_naming_it() {
    expect_err(
        "in-machine explicit machine name",
        &format!(
            "{WALK}
    #[invariant(CounterM)]
    reachable: Counter -> Bool
    reachable _ = True

  main: Int
  main = 0
"
        ),
        &["takes no machine name", "CounterM"],
    );
}

#[test]
fn in_machine_liveness_naming_the_machine_is_an_error_naming_it() {
    expect_err(
        "in-machine explicit machine name in liveness",
        &format!(
            "{WALK}
    #[liveness(CounterM, to = (\\s -> True))]
    fromS0: Counter -> Bool
    fromS0 _ = True

  main: Int
  main = 0
"
        ),
        &["takes no machine name", "CounterM"],
    );
}

#[test]
fn in_machine_refines_naming_the_enclosing_machine_is_a_self_refinement() {
    expect_err(
        "in-machine self-refinement",
        &stutter_src(
            "
    #[refines(ConcM)]
    viewFn: Conc -> Abs
    viewFn s = view s
",
        ),
        &["its own abstract target", "ConcM"],
    );
}

#[test]
fn in_machine_definition_without_a_temporal_attribute_is_refused() {
    expect_err(
        "in-machine unannotated definition",
        &format!(
            "{WALK}
    helper: Counter -> Bool
    helper _ = True

  main: Int
  main = 0
"
        ),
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
        "\
module Main
  data Pool = { queued: Nat, running: Nat }

  accept: Pool -> Option Pool
  accept s =
    if s.queued < 2
    then Some (Pool { ..s, queued = s.queued + 1 })
    else None

  machine WorkerPool
    state = Pool
    init = Pool { queued = 0, running = 0 }
    actions = [accept]

    #[invariant]
    pool-capacity: Pool -> Bool
    pool-capacity s = s.queued + s.running < 1

  main: Int
  main = 0
",
        &["temporal safety violation", "pool-capacity", "falsified at State"],
    );
}

// ------------------------------------------------------------ equivalence

/// The `#[invariant]` program in both spellings of the same contract: the
/// property written inside the block, and written beside the machine with the
/// machine named.
fn invariant_pair() -> (String, String) {
    let body = "\
module Main
  data Step | S0 | S1 | S2
  data Counter = { val: Step }

  step: Counter -> Option Counter
  step s = case s.val of
    S0 -> Some (Counter { val = S1 })
    S1 -> Some (Counter { val = S2 })
    S2 -> Some (Counter { val = S2 })

  machine CounterM
    state = Counter
    init = Counter { val = S0 }
    max_states = 16
    actions = [step]
";
    let in_block = format!(
        "{body}
    #[invariant]
    bounded: Counter -> Bool
    bounded s = case s.val of
      S0 -> True
      S1 -> True
      S2 -> True

  main: Int
  main = 0
"
    );
    let standalone = format!(
        "{body}
  #[invariant(CounterM)]
  bounded: Counter -> Bool
  bounded s = case s.val of
    S0 -> True
    S1 -> True
    S2 -> True

  main: Int
  main = 0
"
    );
    (in_block, standalone)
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
        &format!(
            "{}
    #[invariant]
    bounded: Counter -> Bool
    bounded _ = True

    #[deadlock-free]
    live: Counter -> Bool
    live _ = True

    #[stable]
    atS2: Counter -> Bool
    atS2 s = case s.val of
      S2 -> True
      _ -> False

  main: Int
  main = 0
",
            walk_looping()
        ),
    );
}

#[test]
fn in_machine_property_can_be_a_signature_and_several_equations() {
    // A property definition is an ordinary function: several equations over
    // the machine state are one predicate, exactly as at module level.
    expect_ok(
        "in-machine multi-equation property",
        "\
module Main
  data Flag | Off | On

  flip: Flag -> Option Flag
  flip s = case s of
    Off -> Some On
    On -> None

  machine FlagM
    state = Flag
    init = Off
    max_states = 4
    actions = [flip]

    #[invariant]
    bounded: Flag -> Bool
    bounded Off = True
    bounded On = True

  main: Int
  main = 0
",
    );
}
