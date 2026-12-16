//! Experimental goal-directed elaboration must preserve ordinary evidence rules.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("goal_tactics", "checks"), &[("_n_body", &(body).to_string())]);
    if let Err(e) = check_sources(&src, "<tactic-test>") {
        panic!("expected acceptance: {e}");
    }
}

fn refusal(body: &str) -> String {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("goal_tactics", "refusal"), &[("_n_body", &(body).to_string())]);
    match check_sources(&src, "<tactic-test>") {
        Ok(_) => panic!("expected rejection"),
        Err(e) => e.to_string(),
    }
}

fn refuses(body: &str, needle: &str) {
    let err = refusal(body);
    assert!(err.contains(needle), "expected {needle:?}, got {err}");
}

#[test]
fn actual_expected_goals_and_multiple_facts_drive_search() {
    checks(common::cinch_corpus::source("goal_tactics", "actual_expected_goals_and_multiple_facts_drive_search"));
}

#[test]
fn native_macro_contracts_preserve_goals_scope_and_checked_evidence() {
    let macros = common::cinch_corpus::source("goal_tactics", "native_macro_contracts_preserve_goals_scope_and_checked_evidence");
    checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("goal_tactics", "native_macro_contracts_preserve_goals_scope_and_checked_evidence_2"), &[("macros", &(macros).to_string())]));
    refuses(&common::cinch_corpus::fill(&common::cinch_corpus::source("goal_tactics", "native_macro_contracts_preserve_goals_scope_and_checked_evidence_3"), &[("macros", &(macros).to_string())]), "could not prove");
    refuses(&common::cinch_corpus::fill(&common::cinch_corpus::source("goal_tactics", "native_macro_contracts_preserve_goals_scope_and_checked_evidence_4"), &[("macros", &(macros).to_string())]), "could not prove");
    refuses(&common::cinch_corpus::fill(&common::cinch_corpus::source("goal_tactics", "native_macro_contracts_preserve_goals_scope_and_checked_evidence_5"), &[("macros", &(macros).to_string())]), "stale evidence");
    refuses(common::cinch_corpus::source("goal_tactics", "native_macro_contracts_preserve_goals_scope_and_checked_evidence_6"), "needs an expected proposition");
}

#[test]
fn native_tactic_diagnostics_keep_the_goal_insertion_site() {
    let source = common::cinch_corpus::source("goal_tactics", "native_tactic_diagnostics_keep_the_goal_insertion_site");
    let error = cinch::driver::check_sources(source, "native-tactic-diagnostic.cinch")
        .err().expect("a missing fact cannot be supplied by the macro's definition scope");
    assert!(error.message.contains("could not prove `i < n`"), "{error}");
    let line = source.lines().position(|line| line.contains("unsafe i n =")).unwrap();
    let column = source.lines().nth(line).unwrap().find("attempt!").unwrap();
    let span = error.span.expect("the requested goal has a source site");
    assert_eq!((span.line() as usize, span.col() as usize), (line + 1, column + 1), "{error}");
}

#[test]
fn a_failed_assumption_does_not_solve_an_arithmetic_goal() {
    refuses(common::cinch_corpus::source("goal_tactics", "a_failed_assumption_does_not_solve_an_arithmetic_goal"), "could not prove");
}

#[test]
fn missing_and_false_goals_are_refused() {
    refuses(common::cinch_corpus::source("goal_tactics", "missing_and_false_goals_are_refused"), "could not prove");
    refuses(common::cinch_corpus::source("goal_tactics", "missing_and_false_goals_are_refused_2"), "obligation disproved");
}

#[test]
fn rebound_indices_cannot_reuse_old_facts() {
    refuses(common::cinch_corpus::source("goal_tactics", "rebound_indices_cannot_reuse_old_facts"), "could not prove");
}

#[test]
fn assumption_matches_free_local_indices_without_alpha_renaming() {
    for fact in ["n < i", "j < n"] {
        refuses(&common::cinch_corpus::fill(&common::cinch_corpus::source("goal_tactics", "assumption_matches_free_local_indices_without_alpha_renaming"), &[("fact", &(fact).to_string())]), "could not prove");
    }
}

#[test]
fn tactics_preserve_bootstrap_value_identity_across_aliases_and_shadowing() {
    for (fact, plan) in [("i < n", "assumption"), ("i + 1 <= n", "linear")] {
        checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("goal_tactics", "tactics_preserve_bootstrap_value_identity_across_aliases_and_shadowing"), &[("fact", &(fact).to_string()), ("plan", &(plan).to_string())]));
    }
}

#[test]
fn arithmetic_tactics_keep_opaque_measure_goals_in_the_facts_scope() {
    for (fact, plan) in [("i < string-length name", "assumption"),
                         ("i + 1 <= string-length name", "linear")] {
        checks(&common::cinch_corpus::fill(&common::cinch_corpus::source("goal_tactics", "arithmetic_tactics_keep_opaque_measure_goals_in_the_facts_scope"), &[("fact", &(fact).to_string()), ("plan", &(plan).to_string())]));
    }
    refuses(common::cinch_corpus::source("goal_tactics", "arithmetic_tactics_keep_opaque_measure_goals_in_the_facts_scope_2"), "could not prove");
}

#[test]
fn both_strategies_record_mutable_evidence_dependencies() {
    for (fact, plan) in [("copyOut m < 5", "assumption"), ("copyOut m + 1 <= 5", "linear")] {
        let body = common::cinch_corpus::fill(&common::cinch_corpus::source("goal_tactics", "both_strategies_record_mutable_evidence_dependencies"), &[("fact", &(fact).to_string()), ("plan", &(plan).to_string())]);
        refuses(&body, "stale evidence");
    }
}

#[test]
fn plans_are_literal_validated_and_limited_before_execution() {
    for plan in ["", "assumption bogus", "linear linear linear linear linear linear linear linear linear"] {
        refuses(&common::cinch_corpus::fill(&common::cinch_corpus::source("goal_tactics", "plans_are_literal_validated_and_limited_before_execution"), &[("plan", &(plan).to_string())]), "tactic plan needs");
    }
    refuses(common::cinch_corpus::source("goal_tactics", "plans_are_literal_validated_and_limited_before_execution_2"), "one literal tactic plan");
}

#[test]
fn the_elaboration_hook_cannot_escape_into_runtime_or_inference() {
    refuses(common::cinch_corpus::source("goal_tactics", "the_elaboration_hook_cannot_escape_into_runtime_or_inference"), "needs an expected proposition");
    refuses(common::cinch_corpus::source("goal_tactics", "the_elaboration_hook_cannot_escape_into_runtime_or_inference_2"), "needs an expected proposition");
}

#[test]
fn arithmetic_certificate_checker_refuses_changed_goal_facts_and_empty_certificate() {
    use cinch::types::{check_linear_proof, linear_entails, DiffCert, ITerm, IdxCmp, IntSort, PTerm, Sorts};
    let i = ITerm::Var("i".into());
    let n = ITerm::Var("n".into());
    let goal = PTerm::Cmp(IdxCmp::Lt, Box::new(i.clone()), Box::new(n.clone()));
    let hyps = vec![goal.clone()];
    let sorts = Sorts { vars: vec![("i".into(), IntSort::Nat), ("n".into(), IntSort::Nat)], fns: vec![], values: vec![] };
    let proof = linear_entails(&hyps, &goal, &sorts).expect("a checked certificate").remove(0);
    assert!(check_linear_proof(&hyps, &proof, &sorts));
    assert!(!check_linear_proof(&[], &proof, &sorts));
    let mut changed = proof.clone();
    changed.goal = PTerm::Cmp(IdxCmp::Lt, Box::new(n), Box::new(i));
    assert!(!check_linear_proof(&hyps, &changed, &sorts));
    changed = proof;
    changed.cert = DiffCert::Cycle(vec![]);
    assert!(!check_linear_proof(&hyps, &changed, &sorts));
}

#[test]
fn expanded_tactics_refl_decide_omega_simp_grind_and_proof_combinators() {
    checks(common::cinch_corpus::source("goal_tactics", "expanded_tactics_refl_decide_omega_simp_grind_and_proof_combinators"));
    // Soundness: stale mutable facts are rejected by omega, simp, and grind too.
    for plan in ["omega", "simp", "grind"] {
        refuses(&common::cinch_corpus::fill(&common::cinch_corpus::source("goal_tactics", "expanded_tactics_refl_decide_omega_simp_grind_and_proof_combinators_2"), &[("plan", &(plan).to_string())]), "stale evidence");
    }
    // Soundness: `decide` refuses non-ground goals even when a hypothesis is in scope.
    refuses(common::cinch_corpus::source("goal_tactics", "expanded_tactics_refl_decide_omega_simp_grind_and_proof_combinators_3"), "could not prove");
}

#[test]
fn native_sizeof_offsetof_and_function_unfolding_lrat_rewrite() {
    // Runs on both the Rust seed and the Stage 3 self-hosted compiler:
    // verifies native `SizeOf`, `AlignOf`, `OffsetOf` layout reduction and
    // function-unfolding LRAT `rewrite ... justify verify` (plus negative checks).
    checks(common::cinch_corpus::source("goal_tactics", "native_sizeof_offsetof_and_function_unfolding_lrat_rewrite"));

    // Negative: wrong SizeOf must be statically rejected.
    refuses(common::cinch_corpus::source("goal_tactics", "native_sizeof_offsetof_and_function_unfolding_lrat_rewrite_2"), "");

    // Negative: mutated implementation violating LRAT rewrite must be disproved.
    refuses(common::cinch_corpus::source("goal_tactics", "native_sizeof_offsetof_and_function_unfolding_lrat_rewrite_3"), "");
}

#[test]
fn by_tactic_syntax_and_pluggable_macro_tactics() {
    // Runs on both the Rust seed and Stage 3 self-hosted compiler:
    // 1. Built-in tactics without strings: `by refl`, `by decide`, `by assumption`,
    //    `by linear`, `by omega`, `by simp`, `by grind`, `by a <|> b`, `by { a; b }`.
    // 2. Pluggable user/library tactics via pure `macro`s: zero-arg `by my-bound`,
    //    parameterized `by sym-trans hab hbc`, and mixed fallback `by only-refl <|> omega`
    //    and `by { only-refl; assumption; linear }` — all checked by the same small kernel.
    // 3. Ordinary identifiers named `by` remain valid in patterns, args, and operators.
    checks(common::cinch_corpus::source("goal_tactics", "by_tactic_syntax_and_pluggable_macro_tactics"));

    // Soundness 1: pluggable tactic returning non-Prop `Code Int` is still rejected by kernel.
    refuses(common::cinch_corpus::source("goal_tactics", "by_tactic_syntax_and_pluggable_macro_tactics_2"), "needs an expected proposition");

    // Soundness 2: pluggable tactic cannot bypass stale mutable evidence invalidation.
    refuses(common::cinch_corpus::source("goal_tactics", "by_tactic_syntax_and_pluggable_macro_tactics_3"), "stale evidence");

    // Soundness 3: `by decide` refuses non-ground goals even with a hypothesis in scope.
    refuses(common::cinch_corpus::source("goal_tactics", "by_tactic_syntax_and_pluggable_macro_tactics_4"), "could not prove");

    // Soundness 4: `by` cannot escape into runtime value inference.
    refuses(common::cinch_corpus::source("goal_tactics", "by_tactic_syntax_and_pluggable_macro_tactics_5"), "needs an expected proposition");
}

#[test]
fn bv_decide_proves_and_refutes_functions_records_and_bounded_loops() {
    // Runs on both the Rust seed and Stage 3 self-hosted compiler:
    // 1. Pure scalar function unfolding (`by bv_decide` proves over all 2^32 inputs via LRAT KernelCert).
    // 2. POD record construction & field-projection roundtrip (`by bv_decide` over all 2^64+ inputs).
    // 3. Bounded fixed-iteration recursive loop unrolling (`by bv_decide` folds constant loop guards).
    // 4. Hypothesis-guarded state-transition invariant (`(h :: ...) -> ... = by bv_decide`).
    // 5. Negative tamper tests: mutating any function body or guard is disproved with a counterexample.
    checks(common::cinch_corpus::source("goal_tactics", "bv_decide_proves_and_refutes_functions_records_and_bounded_loops"));

    // Negative 1: mutated alignment mask must be disproved by `bv_decide`.
    refuses(common::cinch_corpus::source("goal_tactics", "bv_decide_proves_and_refutes_functions_records_and_bounded_loops_2"), "disproved");

    // Negative 2: mutated record roundtrip (wrong shift 31 instead of 32) must be disproved.
    refuses(common::cinch_corpus::source("goal_tactics", "bv_decide_proves_and_refutes_functions_records_and_bounded_loops_3"), "disproved");

    // Negative 3: odd number of XOR rounds does NOT cancel (`k = 1` counterexample).
    refuses(common::cinch_corpus::source("goal_tactics", "bv_decide_proves_and_refutes_functions_records_and_bounded_loops_4"), "disproved");
}

#[test]
fn pattern_guards_carry_proofs_like_if_statements() {
    // Positive: every guard form (`case` and multi-equation, positive branch
    // and negated fallthrough, compound `&&`/`||`, variable/scrutinee/renamed/
    // swapped binders, constructor/tuple patterns, chained guards, and
    // dependent `nat-rem`) carries flow-sensitive proofs just like `if`.
    checks(common::cinch_corpus::source("goal_tactics", "pattern_guards_carry_proofs_like_if_statements"));

    // Negative 1: insufficient guard (`w >= 0` does not prove `NonZero w`).
    refuses(common::cinch_corpus::source("goal_tactics", "pattern_guards_carry_proofs_like_if_statements_2"), "NonZero");

    // Negative 2: guard on a refutable constructor (`Some _ | w == 0`) must NOT
    // leak `w /= 0` into `None -> ...`, because the `Some` pattern itself failed.
    refuses(common::cinch_corpus::source("goal_tactics", "pattern_guards_carry_proofs_like_if_statements_3"), "NonZero");
}

#[test]
fn composable_simp_and_rewrite_tactics() {
    // Positive: `by simp [...]`, `by rewrite [...]`, `by rw [...]`, `<-` reverse
    // orientation, and `in <tactic>` chaining across quantified `proof` lemmas
    // and scoped equality hypotheses.
    checks(common::cinch_corpus::source("goal_tactics", "composable_simp_and_rewrite_tactics"));

    // Negative 1: citing a computational non-proof function MUST be rejected.
    refusal(common::cinch_corpus::source("goal_tactics", "composable_simp_and_rewrite_tactics_2"));

    // Negative 2: `by rewrite [...]` whose rule does not match the goal MUST fail.
    refuses(common::cinch_corpus::source("goal_tactics", "x"), "could not match");

    // Negative 3: `by simp [...]` that cannot close the simplified goal MUST fail.
    refusal(common::cinch_corpus::source("goal_tactics", "x_2"));
}

#[test]
fn proof_case_guards_are_pure_and_exhaustive() {
    // Positive: pure `case` guards inside a `proof` declaration carry both the
    // positive guard fact and the negated fallthrough fact.
    checks(common::cinch_corpus::source("goal_tactics", "proof_case_guards_are_pure_and_exhaustive"));

    // Negative 1: non-exhaustive guarded `case` inside a `proof` MUST fail.
    refuses(common::cinch_corpus::source("goal_tactics", "proof_case_guards_are_pure_and_exhaustive_2"), "non-exhaustive");
}

#[test]
fn structural_induction_checks_unbounded_list_reassembly() {
    checks(common::cinch_corpus::source("goal_tactics", "structural_induction_checks_unbounded_list_reassembly"));
}

#[test]
fn structural_induction_refuses_every_erased_recursion_escape() {
    for body in [
        "  proof loop: (xs: List Bytes) -> Eq xs xs\\n  proof loop xs = loop xs\\n",
        "  proof loop: (xs: List Bytes) -> Eq xs xs\\n  proof loop xs = by simp [loop]\\n",
        "  proof loop: (xs: List Bytes) -> Eq xs xs\\n  proof loop xs = by simp [loop xs]\\n",
        "  proof loop: (xs: List Bytes) -> (n: Nat) -> (m: Nat) -> Eq (n + m) (m + n)\\n  proof loop xs n m = by rewrite [loop xs n m]\\n",
        "  proof loop: (xs: List Bytes) -> Eq xs xs\\n  proof loop xs = sym (loop xs)\\n",
        "  proof loop: (xs: List Bytes) -> Eq xs xs\\n  proof loop xs = let same = xs in loop same\\n",
        // A subterm of ANOTHER parameter is not a decrease in its own
        // position: this loops forever once the second argument is rest.
        "  proof loop: (xs: List Bytes) -> (ys: List Bytes) -> Eq xs xs\\n  proof loop xs ys = case xs of\\n    Nil -> refl\\n    Cons x rest -> loop xs rest\\n",
    ] {
        refusal(body);
    }
    refuses(common::cinch_corpus::source("goal_tactics", "structural_induction_refuses_every_erased_recursion_escape"), "recursive");
    refuses(common::cinch_corpus::source("goal_tactics", "structural_induction_refuses_every_erased_recursion_escape_2"), "non-exhaustive");
}

#[test]
fn dependent_bytes_bounds_survive_machine_work_and_writes() {
    checks(common::cinch_corpus::source("goal_tactics", "dependent_bytes_bounds_survive_machine_work_and_writes"));
    refuses(common::cinch_corpus::source("goal_tactics", "dependent_bytes_bounds_survive_machine_work_and_writes_2"), "obligation");
}

#[test]
fn rewrite_cannot_invent_an_unused_uninhabited_parameter() {
    refusal(common::cinch_corpus::source("goal_tactics", "rewrite_cannot_invent_an_unused_uninhabited_parameter"));
}

#[test]
fn structural_induction_detects_changed_implementation() {
    refuses(common::cinch_corpus::source("goal_tactics", "structural_induction_detects_changed_implementation"), "could not be closed");
}

#[test]
fn dependent_refined_machine_ordering_keeps_exact_value_identity() {
    checks(common::cinch_corpus::source("goal_tactics", "dependent_refined_machine_ordering_keeps_exact_value_identity"));
    refuses(common::cinch_corpus::source("goal_tactics", "dependent_refined_machine_ordering_keeps_exact_value_identity_2"), "offset <= limit");
    refuses(common::cinch_corpus::source("goal_tactics", "dependent_refined_machine_ordering_keeps_exact_value_identity_3"), "refinement");
}
