//! Certificate-checked Integer Presburger Arithmetic (`omega`) tests.
//! Routed through `common::source_frontend::check_sources` so every surface
//! test runs on BOTH the Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_omega", "checks"), &[("_n_body", &(body).to_string())]);
    if let Err(e) = check_sources(&src, "<tactic-omega-test>") {
        panic!("expected acceptance: {e}");
    }
}

fn refuses_any(body: &str, needles: &[&str]) {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("tactic_omega", "refuses_any"), &[("_n_body", &(body).to_string())]);
    let err = match check_sources(&src, "<tactic-omega-test>") {
        Ok(_) => panic!("expected rejection containing one of {needles:?}"),
        Err(e) => e.to_string(),
    };
    assert!(
        needles.iter().any(|n| err.contains(n)),
        "expected one of {needles:?}, got {err}"
    );
}

#[test]
fn omega_gcd_cuts_prove_parity_and_tightened_bounds() {
    checks(common::cinch_corpus::source("tactic_omega", "omega_gcd_cuts_prove_parity_and_tightened_bounds"));
}

#[test]
fn omega_derived_cuts_and_int_split_solve_presburger_polytopes() {
    checks(common::cinch_corpus::source("tactic_omega", "omega_derived_cuts_and_int_split_solve_presburger_polytopes"));
}

#[test]
fn omega_handles_propositional_connectives_nat_nonzero_and_ex_falso() {
    checks(common::cinch_corpus::source("tactic_omega", "omega_handles_propositional_connectives_nat_nonzero_and_ex_falso"));
}

#[test]
fn omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale() {
    // Satisfiable: x = 2 satisfies 2 * x <= 4 but not x <= 1.
    refuses_any(common::cinch_corpus::source("tactic_omega", "omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale"), &["could not prove"]);

    // Satisfiable: x = 1, y = 1 satisfies 2 * x + 2 * y == 4.
    refuses_any(common::cinch_corpus::source("tactic_omega", "omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale_2"), &["could not prove", "obligation disproved"]);

    // Satisfiable Frobenius: x = 1, y = 1 gives 3*1 + 5*1 == 8.
    refuses_any(common::cinch_corpus::source("tactic_omega", "omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale_3"), &["could not prove"]);

    // Satisfiable negative bound: x = -1 satisfies 2 * x <= -2 but not x <= -2.
    refuses_any(common::cinch_corpus::source("tactic_omega", "omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale_4"), &["could not prove"]);

    // Satisfiable: x = 1 satisfies 2 * x <= 3 && 3 * x >= 3.
    refuses_any(common::cinch_corpus::source("tactic_omega", "omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale_5"), &["could not prove", "obligation disproved"]);

    // Soundness: Int must NEVER be assumed >= 0.
    refuses_any(common::cinch_corpus::source("tactic_omega", "omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale_6"), &["could not prove"]);

    refuses_any(common::cinch_corpus::source("tactic_omega", "omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale_7"), &["could not prove"]);

    // Soundness: wrapping machine integers (U64) must NEVER be linearized.
    refuses_any(common::cinch_corpus::source("tactic_omega", "omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale_8"), &["could not prove", "no actual defining total body", "ill-sorted"]);

    refuses_any(common::cinch_corpus::source("tactic_omega", "omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale_9"), &["could not prove"]);

    // Soundness: stale mutable evidence MUST still be rejected with "stale evidence",
    // even when omega uses GCD cuts.
    refuses_any(common::cinch_corpus::source("tactic_omega", "omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale_10"), &["stale evidence"]);

    refuses_any(common::cinch_corpus::source("tactic_omega", "omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale_11"), &["stale evidence"]);
}

#[test]
fn omega_certificate_checker_rejects_forged_certificates() {
    use cinch::omega::{check_omega_proof, omega_entails, OmegaCert, OmegaCitation, OmegaProof};
    use cinch::types::{ITerm, IdxCmp, IdxOp, IntSort, PTerm, Sorts};

    let x = ITerm::Var("x".into());
    let two_x = ITerm::Bin(IdxOp::Mul, Box::new(ITerm::num(2)), Box::new(x.clone()));
    let hyp = PTerm::Cmp(IdxCmp::Le, Box::new(two_x), Box::new(ITerm::num(5)));
    let goal = PTerm::Cmp(IdxCmp::Le, Box::new(x.clone()), Box::new(ITerm::num(2)));
    let sorts = Sorts {
        vars: vec![("x".into(), IntSort::Int)],
        fns: Vec::new(),
        values: Vec::new(),
    };

    // Valid proof checks out and fails when hypotheses or goal are mutated.
    let valid = omega_entails(&[hyp.clone()], &goal, &sorts).expect("valid omega proof");
    assert!(check_omega_proof(&[hyp.clone()], &goal, &valid, &sorts));
    assert!(!check_omega_proof(&[], &goal, &valid, &sorts));
    let stricter_goal = PTerm::Cmp(IdxCmp::Le, Box::new(x.clone()), Box::new(ITerm::num(1)));
    assert!(!check_omega_proof(&[hyp.clone()], &stricter_goal, &valid, &sorts));

    // Divisor <= 1 rejected.
    let bad_div1 = OmegaProof::Refutation(OmegaCert::GcdCut {
        weights: vec![(1, OmegaCitation::Hyp { hyp: 0, conj: 0 })],
        divisor: 1,
        cont: Box::new(OmegaCert::Farkas(vec![
            (1, OmegaCitation::Derived(0)),
            (1, OmegaCitation::NegatedGoal(0)),
        ])),
    });
    assert!(!check_omega_proof(&[hyp.clone()], &goal, &bad_div1, &sorts));

    // Non-divisible coefficient rejected.
    let bad_div3 = OmegaProof::Refutation(OmegaCert::GcdCut {
        weights: vec![(1, OmegaCitation::Hyp { hyp: 0, conj: 0 })],
        divisor: 3,
        cont: Box::new(OmegaCert::Farkas(vec![
            (1, OmegaCitation::Derived(0)),
            (1, OmegaCitation::NegatedGoal(0)),
        ])),
    });
    assert!(!check_omega_proof(&[hyp.clone()], &stricter_goal, &bad_div3, &sorts));

    // Negative multiplier in GcdCut rejected.
    let bad_neg_mult = OmegaProof::Refutation(OmegaCert::GcdCut {
        weights: vec![(-1, OmegaCitation::Hyp { hyp: 0, conj: 0 })],
        divisor: 2,
        cont: Box::new(OmegaCert::Farkas(vec![(1, OmegaCitation::Derived(0))])),
    });
    assert!(!check_omega_proof(&[hyp.clone()], &goal, &bad_neg_mult, &sorts));

    // Out-of-scope Derived citation rejected.
    let bad_derived = OmegaProof::Refutation(OmegaCert::Farkas(vec![
        (1, OmegaCitation::Derived(0)),
        (1, OmegaCitation::NegatedGoal(0)),
    ]));
    assert!(!check_omega_proof(&[hyp.clone()], &goal, &bad_derived, &sorts));

    // IntSplit on non-integer / unknown sort rejected.
    let bad_int_split = OmegaProof::Refutation(OmegaCert::IntSplit {
        expr: vec![(ITerm::Var("f".into()), 1)],
        bound: 0,
        le_cert: Box::new(OmegaCert::Farkas(vec![
            (1, OmegaCitation::Derived(0)),
            (1, OmegaCitation::NegatedGoal(0)),
        ])),
        ge_cert: Box::new(OmegaCert::Farkas(vec![
            (1, OmegaCitation::Derived(0)),
            (1, OmegaCitation::NegatedGoal(0)),
        ])),
    });
    assert!(!check_omega_proof(&[hyp], &goal, &bad_int_split, &Sorts::default()));
}
