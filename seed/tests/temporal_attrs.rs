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

// --------------------------------------------------------- `#[recurrence]`

/// The structurally recursive loop whose state recurs every cycle (the
/// retired `contract recurrence ... recur (P)` shape, in attribute form).
const WALK_MUT: &str = "\
module Main
  walk: forall region. Mut region Nat -> List Nat -> Nat
  walk m xs = case xs of
    Nil -> copyOut m
    Cons x rest ->
      let u = refSet m 3 in
      walk m rest
";

#[test]
fn recurrence_on_a_definition_holds_over_structural_recursion() {
    // The bound is the decreasing argument's size, and every cycle writes
    // the value the predicate admits, so the state recurs.
    expect_ok(
        "recurrence definition passes",
        &format!(
            "{WALK_MUT}
  #[recurrence(walk)]
  marker: forall region. Mut region Nat -> List Nat -> Bool
  marker m xs = copyOut m < 5

  main: Int
  main = 0
"
        ),
    );
}

#[test]
fn recurrence_on_a_definition_fails_when_a_cycle_does_not_re_establish() {
    // The recursive cycle never writes the state, so nothing re-establishes
    // `copyOut m < 5` between one call and the next.
    expect_err(
        "recurrence definition unwitnessed",
        &format!(
            "{WALK_MUT}
  #[recurrence(walk)]
  marker: forall region. Mut region Nat -> List Nat -> Bool
  marker m xs = copyOut m < 5

  main: Int
  main = 0
"
        )
        .replace("      let u = refSet m 3 in\n      walk m rest", "      walk m rest"),
        &["temporal recurrence", "not witnessed at the recursive call", "no step of the cycle re-establishes"],
    );
}

#[test]
fn recurrence_on_a_definition_fails_when_the_written_value_violates_it() {
    // The same shape with the write mutated to `refSet m 9`: the step exists
    // but leaves the predicate false, so the cycle does not re-establish it.
    expect_err(
        "recurrence definition mutated guard",
        &format!(
            "{WALK_MUT}
  #[recurrence(walk)]
  marker: forall region. Mut region Nat -> List Nat -> Bool
  marker m xs = copyOut m < 5

  main: Int
  main = 0
"
        )
        .replace("refSet m 3", "refSet m 9"),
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
        r#"
module Main
  grow: forall region. Mut region Nat -> Nat -> Nat
  grow m n =
    let u = refSet m 3 in
    grow m (n + 1)

  #[recurrence(grow)]
  marker: forall region. Mut region Nat -> Nat -> Bool
  marker m n = copyOut m < 5

  main: Int
  main = 0
"#,
        &["not proved terminating", "no strictly decreasing parameter"],
    );
}

#[test]
fn recurrence_on_a_definition_needs_a_cycle() {
    // A recurrence claim is over the cycles of a recursion: a non-recursive
    // definition has none.
    expect_err(
        "recurrence definition non-recursive",
        r#"
module Main
  once: forall region. Mut region Nat -> Nat
  once m = let u = refSet m 3 in copyOut m

  #[recurrence(once)]
  marker: forall region. Mut region Nat -> Bool
  marker m = copyOut m < 5

  main: Int
  main = 0
"#,
        &["temporal recurrence", "has no cycle", "does not recurse"],
    );
}

#[test]
fn recurrence_on_a_definition_needs_mutable_state() {
    // The claim is over a `Mut` location its cycles re-establish: a predicate
    // that reads no mutable state claims nothing about the recursion.
    expect_err(
        "recurrence definition stateless",
        r#"
module Main
  count: Nat -> Nat
  count n = if n == 0 then 0 else count (n - 1)

  #[recurrence(count)]
  marker: Nat -> Bool
  marker n = n < 5

  main: Int
  main = 0
"#,
        &["temporal recurrence", "reads no mutable state"],
    );
}

#[test]
fn recurrence_on_a_machine_holds_when_the_state_recurs_on_every_fair_run() {
    // The retired `[]<> Q` machine claim: with `complete` and `submit` fair,
    // no fair cycle stays in `pending` forever.
    expect_ok(
        "recurrence machine passes",
        r#"
module Main
  data Job = { pending: Bool, ticks: Nat }

  tick: Job -> Option Job
  tick s =
    if s.ticks < 2
    then Some (Job { ..s, ticks = s.ticks + 1 })
    else Some (Job { ..s, ticks = 0 })

  complete: Job -> Option Job
  complete s =
    if s.pending
    then Some (Job { ..s, pending = False })
    else None

  submit: Job -> Option Job
  submit s =
    if not s.pending
    then Some (Job { ..s, pending = True })
    else None

  machine JobService
    state = Job
    init = Job { pending = True, ticks = 0 }
    actions = [tick, complete, submit]
    fair = [complete, submit]

  #[recurrence(JobService)]
  idle-recurs: Job -> Bool
  idle-recurs s = not s.pending

  main: Int
  main = 0
"#,
    );
}

#[test]
fn recurrence_on_a_machine_fails_with_a_fair_cycle_counterexample() {
    // `atS1` holds once, but the machine then parks at `S2` forever: a fair
    // cycle that never re-establishes it.
    expect_err(
        "recurrence machine fails",
        r#"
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

  #[recurrence(CounterM)]
  atS1: Counter -> Bool
  atS1 s = case s.val of
    S1 -> True
    _ -> False

  main: Int
  main = 0
"#,
        &["temporal recurrence violation", "atS1", "fair cycle"],
    );
}

#[test]
fn recurrence_on_a_machine_refuses_a_vacuous_claim() {
    // No reachable state satisfies the predicate, so `[]<> P` proves nothing
    // and must be refused rather than passed.
    expect_err(
        "recurrence machine vacuous",
        r#"
module Main
  data Step | S0 | S1
  data Counter = { val: Step }

  step: Counter -> Option Counter
  step s = case s.val of
    S0 -> Some (Counter { val = S1 })
    S1 -> Some (Counter { val = S1 })

  machine CounterM
    state = Counter
    init = Counter { val = S0 }
    max_states = 16
    actions = [step]

  #[recurrence(CounterM)]
  unreachable: Counter -> Bool
  unreachable _ = False

  main: Int
  main = 0
"#,
        &["vacuous temporal contract", "0 reachable states"],
    );
}

#[test]
fn recurrence_rejects_a_leads_to_clause() {
    expect_err(
        "recurrence with to",
        &format!(
            "{WALK_MUT}
  #[recurrence(CounterM, to = (\\s -> True))]
  oops: forall region. Mut region Nat -> List Nat -> Bool
  oops m xs = copyOut m < 5

  main: Int
  main = 0
"
        ),
        &["takes no `to` clause"],
    );
}

#[test]
fn recurrence_naming_nothing_is_an_error() {
    expect_err(
        "recurrence unknown target",
        &format!(
            "{WALK_MUT}
  #[recurrence(nothinghere)]
  marker: forall region. Mut region Nat -> List Nat -> Bool
  marker m xs = copyOut m < 5

  main: Int
  main = 0
"
        ),
        &["E-RECURRENCE-NOT-FOUND", "nothinghere"],
    );
}

// ------------------------------------------------- machine name resolution

/// Two modules each declare a machine named `Walk` whose single action stops
/// at a different state: `a` stops at `2`, `b` stops at `1`.
const TWO_WALKS: &str = "\
module a
  data St = { n: Nat }

  step: St -> Option St
  step s = if s.n < 2 then Some (St { n = s.n + 1 }) else None

  machine Walk
    state = St
    init = St { n = 0 }
    max_states = 8
    actions = [step]

  #[invariant(Walk)]
  below3: St -> Bool
  below3 s = s.n < 3
module b
  data St = { n: Nat }

  step: St -> Option St
  step s = if s.n < 1 then Some (St { n = s.n + 1 }) else None

  machine Walk
    state = St
    init = St { n = 0 }
    max_states = 8
    actions = [step]
";

#[test]
fn a_bare_machine_name_resolves_to_the_attributes_own_module_first() {
    // `a.below3` names `Walk`, which both modules declare: it means `a`'s.
    // `b`'s own `#[invariant(Walk)]` checks `b`'s machine, so the bound that
    // only `b` satisfies passes there.
    expect_ok(
        "own-module machine",
        &format!(
            "{TWO_WALKS}
  #[invariant(Walk)]
  below2: St -> Bool
  below2 s = s.n < 2
module main
  main: Int
  main = 0
"
        ),
    );
}

#[test]
fn a_bare_machine_name_checks_the_own_modules_machine_not_a_namesake() {
    // `a`'s `Walk` reaches `n = 2`, so the bound `n < 2` fails there even
    // though `b`'s `Walk` would satisfy it.
    expect_err(
        "own-module machine is the one checked",
        &format!(
            "{}module main\n  main: Int\n  main = 0\n",
            TWO_WALKS.replace("below3 s = s.n < 3", "below3 s = s.n < 2")
        ),
        &["temporal safety violation", "below3"],
    );
}

#[test]
fn a_bare_machine_name_declared_elsewhere_twice_is_ambiguous() {
    expect_err(
        "ambiguous foreign machine",
        &format!(
            "{TWO_WALKS}module main
  import a
  #[invariant(Walk)]
  anything: a/St -> Bool
  anything _ = True

  main: Int
  main = 0
"
        ),
        &["E-MACHINE-AMBIGUOUS", "Walk"],
    );
}

#[test]
fn a_qualified_machine_name_reaches_another_modules_machine() {
    expect_ok(
        "qualified foreign machine",
        &format!(
            "{TWO_WALKS}module main
  import b
  #[invariant(b/Walk)]
  small: b/St -> Bool
  small s = s.n < 2

  main: Int
  main = 0
"
        ),
    );
}
