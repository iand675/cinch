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

/// A two-state machine (`S0 -> S1 -> S2`) whose `step` walks forward and
/// stops at `S2`.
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

// ------------------------------------------------------------- `#[invariant]`

#[test]
fn invariant_holds_over_every_reachable_state() {
    expect_ok(
        "invariant passes",
        &format!(
            "{WALK}
  #[invariant(CounterM)]
  reachable: Counter -> Bool
  reachable _ = True

  main: Int
  main = 0
"
        ),
    );
}

#[test]
fn invariant_violation_names_the_state() {
    expect_err(
        "invariant fails",
        &format!(
            "{WALK}
  #[invariant(CounterM)]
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
fn deadlock_free_holds_when_every_state_steps() {
    // `step` never returns `None` here, so every reachable state has an
    // enabled action and `deadlock_free (True)` holds.
    expect_ok(
        "deadlock-free passes",
        &format!(
            "{WALK}
  #[deadlock-free(CounterM)]
  live: Counter -> Bool
  live _ = True

  main: Int
  main = 0
"
        )
        .replace("S2 -> None", "S2 -> Some (Counter { val = S2 })"),
    );
}

#[test]
fn deadlock_free_violation_names_the_deadlock() {
    // `S2` has no enabled action, so `deadlock_free (True)` is false there.
    expect_err(
        "deadlock-free fails",
        &format!(
            "{WALK}
  #[deadlock-free(CounterM)]
  live: Counter -> Bool
  live _ = True

  main: Int
  main = 0
"
        )
        .replace("max_states = 16", "max_states = 16"),
        &["deadlock", "live"],
    );
}

// ------------------------------------------------------------- `#[liveness]`

#[test]
fn leads_to_fails_without_fairness_and_passes_with_it() {
    // A two-state cycle `PA <-> PB`. Without `fair` the machine may loop in
    // `PB` forever (`toB` re-enters it), so `PB ~> PA` fails. Declaring `toA`
    // fair makes that loop impossible, so the same contract holds.
    let cycle = "\
module Main
  data P | PA | PB
  data S = { p: P }

  toB: S -> S
  toB _ = S { p = PB }

  toA: S -> S
  toA _ = S { p = PA }

  machine CycM
    state = S
    init = S { p = PA }
    max_states = 8
    actions = [toB, toA]
";
    expect_err(
        "leads-to without fairness",
        &format!(
            "{cycle}
  #[liveness(CycM, to = (\\s -> is-pa s))]
  fromB: S -> Bool
  fromB s = case s.p of
    PA -> False
    PB -> True

  is-pa: S -> Bool
  is-pa s = case s.p of
    PA -> True
    PB -> False

  main: Int
  main = 0
"
        ),
        &["temporal liveness violation", "fromB"],
    );
    expect_ok(
        "leads-to with fairness",
        &format!(
            "{}
  #[liveness(CycM, to = (\\s -> is-pa s))]
  fromB: S -> Bool
  fromB s = case s.p of
    PA -> False
    PB -> True

  is-pa: S -> Bool
  is-pa s = case s.p of
    PA -> True
    PB -> False

  main: Int
  main = 0
",
            cycle.replace("actions = [toB, toA]", "actions = [toB, toA]\n    fair = [toA]")
        ),
    );
}

#[test]
fn vacuous_assume_is_rejected_not_passed() {
    // `assume = (\s -> False)` admits no state, so the contract proves
    // nothing and must be refused.
    expect_err(
        "vacuous assume",
        &format!(
            "{WALK}
  #[liveness(CounterM, to = (\\s -> True), assume = (\\s -> False))]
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
fn stable_holds_when_the_fact_never_stops_holding() {
    // `step` never leaves `S2`, so once `atS2` holds it holds forever.
    expect_ok(
        "stable passes",
        &format!(
            "{WALK}
  #[stable(CounterM)]
  atS2: Counter -> Bool
  atS2 s = case s.val of
    S2 -> True
    _ -> False

  main: Int
  main = 0
"
        )
        .replace("S2 -> None", "S2 -> Some (Counter { val = S2 })"),
    );
}

#[test]
fn stable_violation_names_the_recurrence() {
    // `atS1` holds at `S1` but `step` carries the machine to `S2`, so the
    // fact does not survive a step.
    expect_err(
        "stable fails",
        &format!(
            "{WALK}
  #[stable(CounterM)]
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

// -------------------------------------------------------------- `#[refines]`

/// A concrete machine that takes one silent step (`view` is constant) beside
/// an abstract machine that must advance.
const STUTTER: &str = "\
module Main
  data P | PA | PB
  data Conc = { p: P, rank: Nat }
  data Abs = { p: P }

  view: Conc -> Abs
  view s = Abs { p = s.p }

  rank: Conc -> Nat
  rank s = s.rank

  silent: Conc -> Option Conc
  silent s = case s.rank of
    0 -> None
    _ -> Some (Conc { p = s.p, rank = 0 })

  absAdvance: Abs -> Abs
  absAdvance _ = Abs { p = PB }

  machine ConcM
    state = Conc
    init = Conc { p = PA, rank = 1 }
    max_states = 8
    actions = [silent]

  machine AbsM
    state = Abs
    init = Abs { p = PA }
    max_states = 8
    actions = [absAdvance]
";

#[test]
fn refines_stutter_without_decreasing_measure_is_rejected() {
    // `rank` is 1 before the silent step and 0 after, but the step can be
    // taken from `rank = 1` only, so a constant measure never decreases and
    // the silent loop is unbounded.
    expect_err(
        "refines measure",
        &format!(
            "{STUTTER}
  #[refines(AbsM)]
  #[measure(constantRank)]
  viewFn: Conc -> Abs
  viewFn s = view s

  constantRank: Conc -> Nat
  constantRank _ = 7

  main: Int
  main = 0
"
        ),
        &["refinement liveness violation", "did not decrease"],
    );
}

#[test]
fn refines_stutter_with_decreasing_measure_is_accepted() {
    expect_ok(
        "refines measure passes",
        &format!(
            "{STUTTER}
  #[refines(AbsM)]
  #[measure(rank)]
  viewFn: Conc -> Abs
  viewFn s = view s

  main: Int
  main = 0
"
        ),
    );
}

// ------------------------------------------------------ unknown arguments

#[test]
fn unknown_attribute_argument_is_an_error_naming_it() {
    expect_err(
        "unknown liveness clause",
        &format!(
            "{WALK}
  #[liveness(CounterM, eventually = (\\s -> True))]
  oops: Counter -> Bool
  oops _ = True

  main: Int
  main = 0
"
        ),
        &["does not understand the clause `eventually`"],
    );
}

#[test]
fn measure_without_refines_is_an_error() {
    expect_err(
        "measure alone",
        &format!(
            "{WALK}
  #[measure(rank)]
  dangling: Counter -> Nat
  dangling _ = 0

  main: Int
  main = 0
"
        ),
        &["has no `#[refines(A)]`"],
    );
}
