//! Certificate-checked Integer Presburger Arithmetic (`omega`) tests.
//! Routed through `common::source_frontend::check_sources` so every surface
//! test runs on BOTH the Rust seed and the Stage 3 self-hosted compiler.
mod common;

use common::source_frontend::check_sources;

fn checks(body: &str) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
    if let Err(e) = check_sources(&src, "<tactic-omega-test>") {
        panic!("expected acceptance: {e}");
    }
}

fn refuses_any(body: &str, needles: &[&str]) {
    let src = format!("module Main where\n{body}\n  main :: Int\n  main = 0\n");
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
    checks(r#"
  proof odd-eq-zero :: (x :: Int) -> (h :: 2 * x == 1) -> False
  proof odd-eq-zero x h = by omega

  proof odd-nat-eq :: (x :: Nat) -> (h :: 2 * x == 1) -> False
  proof odd-nat-eq x h = by omega

  proof even-eq-odd :: (x :: Int) -> (y :: Int) -> (h :: 2 * x == 2 * y + 1) -> False
  proof even-eq-odd x y h = by omega

  proof multi-var-gcd2 :: (x :: Int) -> (y :: Int) -> (h :: 2 * x + 4 * y == 3) -> False
  proof multi-var-gcd2 x y h = by omega

  proof multi-var-gcd3 :: (x :: Int) -> (y :: Int) -> (h :: 3 * x + 6 * y == 1) -> False
  proof multi-var-gcd3 x y h = by omega

  proof tight-upper :: (x :: Int) -> (h :: 2 * x <= 5) -> x <= 2
  proof tight-upper x h = by omega

  proof tight-lower :: (x :: Int) -> (h :: 2 * x >= 3) -> x >= 2
  proof tight-lower x h = by omega

  proof tight-neg-upper-one :: (x :: Int) -> (h :: 2 * x <= -1) -> x <= -1
  proof tight-neg-upper-one x h = by omega

  proof tight-neg-upper-three :: (x :: Int) -> (h :: 2 * x <= -3) -> x <= -2
  proof tight-neg-upper-three x h = by omega

  proof tight-neg-lower :: (x :: Int) -> (h :: 3 * x >= -2) -> x >= 0
  proof tight-neg-lower x h = by omega

  proof tight-search-str :: (x :: Int) -> (h :: 2 * x <= 5) -> x <= 2
  proof tight-search-str x h = Proof.search "omega"

  -- Runtime Fin bound discharged via GCD cut (`2 * i <= 5` => `i <= 2` => `i < 3`).
  half-bounded :: (i :: Nat) -> Option (Fin 3)
  half-bounded i = if 2 * i <= 5 then Some (Fin i (by omega)) else None
"#);
}

#[test]
fn omega_derived_cuts_and_int_split_solve_presburger_polytopes() {
    checks(r#"
  -- Rational solution in (4/3, 3/2), no integer solution.
  proof gap-no-int :: (x :: Int) -> (h1 :: 2 * x <= 3) -> (h2 :: 3 * x >= 4) -> False
  proof gap-no-int x h1 h2 = by omega

  -- 4-row diamond around (1/2, 1/2): every input constraint has gcd == 1,
  -- requiring Fourier-Motzkin elimination followed by GCD cuts.
  proof diamond-unsat :: (x :: Int) -> (y :: Int) -> (h1 :: x + y >= 1) -> (h2 :: x + y <= 1) -> (h3 :: x - y <= 0) -> (h4 :: y - x <= 0) -> False
  proof diamond-unsat x y h1 h2 h3 h4 = by omega

  -- 4-corner-cut unit square: rational solutions exist at (0, 1/2), (1, 1/2),
  -- (1/2, 0), (1/2, 1), so both x and y project onto [0, 1] with exact integer
  -- endpoints; requires IntSplit + GcdCut.
  proof unit-square-corners :: (x :: Int) -> (y :: Int)
    -> (h1 :: 3 * x + 2 * y >= 1)
    -> (h2 :: 2 * x + 3 * y <= 4)
    -> (h3 :: 3 * x - 2 * y <= 2)
    -> (h4 :: 2 * y - 3 * x <= 1)
    -> (hx0 :: 0 <= x) -> (hx1 :: x <= 1)
    -> (hy0 :: 0 <= y) -> (hy1 :: y <= 1)
    -> False
  proof unit-square-corners x y h1 h2 h3 h4 hx0 hx1 hy0 hy1 = by omega

  -- Shifted unbounded gray shadow: x, y, z are all individually unbounded,
  -- while (x - z) and (y - z) span [0, 1].
  proof shifted-gray-shadow :: (x :: Int) -> (y :: Int) -> (z :: Int)
    -> (h1 :: 3 * (x - z) + 2 * (y - z) >= 1)
    -> (h2 :: 2 * (x - z) + 3 * (y - z) <= 4)
    -> (h3 :: 3 * (x - z) - 2 * (y - z) <= 2)
    -> (h4 :: 2 * (y - z) - 3 * (x - z) <= 1)
    -> (hx0 :: 0 <= x - z) -> (hx1 :: x - z <= 1)
    -> (hy0 :: 0 <= y - z) -> (hy1 :: y - z <= 1)
    -> False
  proof shifted-gray-shadow x y z h1 h2 h3 h4 hx0 hx1 hy0 hy1 = by omega

  -- Frobenius coin problems over Nat (using Nat non-negativity + IntSplit + GcdCut).
  proof frobenius-two-three :: (x :: Nat) -> (y :: Nat) -> 2 * x + 3 * y /= 1
  proof frobenius-two-three x y = by omega

  proof frobenius-three-five :: (x :: Nat) -> (y :: Nat) -> 3 * x + 5 * y /= 7
  proof frobenius-three-five x y = by omega
"#);
}

#[test]
fn omega_handles_propositional_connectives_nat_nonzero_and_ex_falso() {
    checks(r#"
  -- Disjunctive hypotheses (`||`, `Not (a && b)`, `/=`).
  proof disj-parity :: (x :: Int) -> (y :: Int) -> (h :: 2 * x == 1 || 2 * y == 1) -> False
  proof disj-parity x y h = by omega

  proof disj-bounds :: (x :: Int) -> (h :: x <= 2 || x <= 3) -> x <= 3
  proof disj-bounds x h = by omega

  proof neg-and-hyp :: (x :: Int) -> (y :: Int) -> (h :: Not (x < 5 && y < 5)) -> (hx :: x < 5) -> y >= 5
  proof neg-and-hyp x y h hx = by omega

  proof neq-hyp :: (x :: Int) -> (h0 :: 0 <= x) -> (h1 :: x <= 1) -> (hne :: x /= 0) -> x == 1
  proof neq-hyp x h0 h1 hne = by omega

  -- Negated goals, conjunctions, disjunctions, Eq, NonZero, Nat non-negativity.
  proof neg-goal :: (x :: Int) -> Not (2 * x == 1)
  proof neg-goal x = by omega

  proof conj-goal :: (x :: Int) -> (h :: 2 * x <= 5) -> x <= 2 && x < 3
  proof conj-goal x h = by omega

  proof dichotomy-goal :: (x :: Int) -> x <= 0 || x >= 1
  proof dichotomy-goal x = by omega

  proof trichotomy-goal :: (x :: Int) -> (y :: Int) -> x < y || x == y || y < x
  proof trichotomy-goal x y = by omega

  proof eq-goal :: (x :: Int) -> Eq (2 * x) (x + x)
  proof eq-goal x = by omega

  proof odd-nonzero :: (x :: Nat) -> NonZero (2 * x + 1)
  proof odd-nonzero x = by omega

  proof odd-nonzero-int :: (x :: Int) -> 2 * x - 1 /= 0
  proof odd-nonzero-int x = by omega

  proof nat-nonneg :: (n :: Nat) -> n >= 0 && 2 * n + 1 >= 1
  proof nat-nonneg n = by omega

  -- Ex falso: integer-unsatisfiable hypothesis implies any proposition `q`
  -- and any unrelated `Fin` bound.
  proof exfalso-prop :: forall (q :: Prop). (x :: Int) -> (h :: 2 * x == 1) -> q
  proof exfalso-prop x h = by omega

  exfalso-fin :: (x :: Int) -> (i :: Nat) -> (n :: Nat) -> Option (Fin n)
  exfalso-fin x i n = if 2 * x == 1 then Some (Fin i (by omega)) else None
"#);
}

#[test]
fn omega_soundness_rejects_satisfiable_int_nonneg_wrapping_and_stale() {
    // Satisfiable: x = 2 satisfies 2 * x <= 4 but not x <= 1.
    refuses_any(r#"
  proof bad-tight :: (x :: Int) -> (h :: 2 * x <= 4) -> x <= 1
  proof bad-tight x h = by omega
"#, &["could not prove"]);

    // Satisfiable: x = 1, y = 1 satisfies 2 * x + 2 * y == 4.
    refuses_any(r#"
  proof bad-parity :: (x :: Int) -> (y :: Int) -> (h :: 2 * x + 2 * y == 4) -> False
  proof bad-parity x y h = by omega
"#, &["could not prove", "obligation disproved"]);

    // Satisfiable Frobenius: x = 1, y = 1 gives 3*1 + 5*1 == 8.
    refuses_any(r#"
  proof bad-frob8 :: (x :: Nat) -> (y :: Nat) -> 3 * x + 5 * y /= 8
  proof bad-frob8 x y = by omega
"#, &["could not prove"]);

    // Satisfiable negative bound: x = -1 satisfies 2 * x <= -2 but not x <= -2.
    refuses_any(r#"
  proof bad-neg :: (x :: Int) -> (h :: 2 * x <= -2) -> x <= -2
  proof bad-neg x h = by omega
"#, &["could not prove"]);

    // Satisfiable: x = 1 satisfies 2 * x <= 3 && 3 * x >= 3.
    refuses_any(r#"
  proof bad-gap :: (x :: Int) -> (h1 :: 2 * x <= 3) -> (h2 :: 3 * x >= 3) -> False
  proof bad-gap x h1 h2 = by omega
"#, &["could not prove", "obligation disproved"]);

    // Soundness: Int must NEVER be assumed >= 0.
    refuses_any(r#"
  proof bad-int-nonneg :: (x :: Int) -> x >= 0
  proof bad-int-nonneg x = by omega
"#, &["could not prove"]);

    refuses_any(r#"
  proof bad-int-double-nonneg :: (x :: Int) -> 2 * x >= 0
  proof bad-int-double-nonneg x = by omega
"#, &["could not prove"]);

    // Soundness: wrapping machine integers (U64) must NEVER be linearized.
    refuses_any(r#"
  import Data.Machine

  proof bad-u64-wrap :: (x :: U64) -> wrapping-add-u64 x 1 > x
  proof bad-u64-wrap x = by omega
"#, &["could not prove", "no actual defining total body", "ill-sorted"]);

    refuses_any(r#"
  import Data.Machine

  need-u64-gt :: (x :: U64) -> (y :: U64) -> (h :: y > x) -> Int
  need-u64-gt x y h = 0

  bad-u64-wrap-rt :: (x :: U64) -> Int
  bad-u64-wrap-rt x = let y = wrapping-add-u64 x 1 in need-u64-gt x y (by omega)
"#, &["could not prove"]);

    // Soundness: stale mutable evidence MUST still be rejected with "stale evidence",
    // even when omega uses GCD cuts.
    refuses_any(r#"
  unsafe :: forall region. Mut region Nat -> Option (Fin 5)
  unsafe m = case decide (copyOut m < 5) of
    Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (by omega))
    No _ -> None
"#, &["stale evidence"]);

    refuses_any(r#"
  unsafe-gcd :: forall region. Mut region Nat -> Option (Fin 3)
  unsafe-gcd m = case decide (2 * copyOut m <= 5) of
    Yes bound -> let u = refSet m 9 in Some (Fin (copyOut m) (by omega))
    No _ -> None
"#, &["stale evidence"]);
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
