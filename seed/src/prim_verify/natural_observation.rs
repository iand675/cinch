// Included in translate_val.rs. This is an observational quotient of ALL Nat,
// not a tagged runtime word and not an additional arithmetic evaluator.
// A beyond-word input has an arbitrary high quotient and the recorded residue.
#[derive(Clone, Debug)]
struct NaturalObservation {
    word: NodeId,
    beyond: NodeId,
    identity: u64,
}

fn natural_observation(g: &mut SemGraph, uf: &mut UfRegistry, value: &CoreVal)
    -> Result<NaturalObservation, String> {
    match value {
        CoreVal::Natural(value) => Ok(value.clone()),
        CoreVal::Mathematical { node, natural: true } => {
            let small = g.bool_const(false);
            new_natural_observation(g, uf, *node, small)
        }
        _ => Err("natural operation has no actual checked Nat carrier".into()),
    }
}

fn new_natural_observation(g: &mut SemGraph, uf: &mut UfRegistry, word: NodeId, beyond: NodeId)
    -> Result<NaturalObservation, String> {
    let identity = uf.natural_identity;
    uf.natural_identity = identity.checked_add(1).ok_or("natural observation identity supply exhausted")?;
    g.record_natural_value(identity, word, beyond);
    Ok(NaturalObservation { word, beyond, identity })
}

fn natural_requirement(g: &mut SemGraph, uf: &mut UfRegistry, reach: NodeId, requirement: NodeId) {
    let required = g.implies(reach, requirement);
    if !matches!(g.op(required), super::sem::SemOp::BoolConst(true)) {
        uf.natural_requirements.push(required);
    }
}

fn require_small_natural(g: &mut SemGraph, uf: &mut UfRegistry, value: &CoreVal, reach: NodeId)
    -> Result<NodeId, String> {
    let value = natural_observation(g, uf, value)?;
    let small = g.not(value.beyond);
    natural_requirement(g, uf, reach, small);
    Ok(value.word)
}

fn natural_literal(g: &mut SemGraph, uf: &mut UfRegistry, digits: &str) -> Result<CoreVal, String> {
    if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return Err("checked natural literal is not a nonnegative decimal integer".into());
    }
    let mut low = 0u64;
    let mut beyond = false;
    for digit in digits.bytes() {
        let (times, overflow_mul) = low.overflowing_mul(10);
        let (next, overflow_add) = times.overflowing_add(u64::from(digit - b'0'));
        low = next;
        beyond |= overflow_mul || overflow_add;
    }
    let word = g.bv_const(64, u128::from(low));
    let beyond = g.bool_const(beyond);
    let observed = new_natural_observation(g, uf, word, beyond)?;
    g.bind_natural_witness(observed.identity, super::sem::NaturalWitnessSource::Literal(digits.to_owned()), None);
    Ok(CoreVal::Natural(observed))
}

fn lower_natural_observation(g: &mut SemGraph, operation: crate::core::NatOp,
    arguments: &[CoreVal], reach: NodeId, uf: &mut UfRegistry) -> Result<CoreVal, String> {
    use crate::core::NatOp as N;
    let unary = matches!(operation, N::FromI64 | N::ToI64);
    if arguments.len() != if unary { 1 } else { 2 } {
        return Err("natural primitive actual arity mismatch".into());
    }
    if operation == N::FromI64 {
        let word = arguments[0].as_scalar()?;
        let zero = g.bv_const(64, 0);
        let valid = g.bv_sle(zero, word);
        observation_requires(g, uf, reach, valid);
        let beyond = g.bool_const(false);
        let observed = new_natural_observation(g, uf, word, beyond)?;
        g.bind_natural_witness(observed.identity, super::sem::NaturalWitnessSource::FromMachine(word), Some(reach));
        return Ok(CoreVal::Natural(observed));
    }
    let a = natural_observation(g, uf, &arguments[0])?;
    if operation == N::ToI64 {
        // Bounded machine observations must establish their real bound. This
        // is not a global representability assumption on a source Nat input.
        let small = g.not(a.beyond);
        let maximum = g.bv_const(64, i64::MAX as u128);
        let bounded = g.bv_ule(a.word, maximum);
        let valid = g.and(small, bounded);
        observation_requires(g, uf, reach, valid);
        g.record_natural_observation(operation, a.identity, None, a.word, reach);
        return Ok(CoreVal::Scalar(a.word));
    }
    let b = natural_observation(g, uf, &arguments[1])?;
    let same = a.identity == b.identity;
    let zero = g.bv_const(64, 0);
    let a_small = g.not(a.beyond);
    let b_small = g.not(b.beyond);
    let both_small = g.and(a_small, b_small);
    let (word, beyond) = match operation {
        N::Add => {
            let word = g.bv_add(a.word, b.word);
            let carry = g.bv_ult(word, a.word);
            let input_big = g.or(a.beyond, b.beyond);
            (word, g.or(input_big, carry))
        }
        N::Cmp => {
            let (less, equal) = if same { (g.bool_const(false), g.bool_const(true)) }
            else {
                let both_big = g.and(a.beyond, b.beyond);
                let supported = g.not(both_big);
                natural_requirement(g, uf, reach, supported);
                let low_less = g.bv_ult(a.word, b.word);
                let finite_less = g.and(both_small, low_less);
                let cross_less = g.and(a_small, b.beyond);
                let low_equal = g.bv_eq(a.word, b.word);
                (g.or(finite_less, cross_less), g.and(both_small, low_equal))
            };
            let minus_one = g.bv_const(64, u64::MAX as u128);
            let one = g.bv_const(64, 1);
            let nonless = g.ite(equal, zero, one);
            let result = g.ite(less, minus_one, nonless);
            g.record_natural_observation(operation, a.identity, Some(b.identity), result, reach);
            return Ok(CoreVal::Scalar(result));
        }
        N::Sub if same => (zero, g.bool_const(false)),
        N::Sub => {
            let b_zero_word = g.bv_eq(b.word, zero);
            let b_zero = g.and(b_small, b_zero_word);
            let supported = g.or(a_small, b_zero);
            natural_requirement(g, uf, reach, supported);
            let difference = g.bv_sub(a.word, b.word);
            let in_order = g.bv_ule(b.word, a.word);
            let finite_order = g.and(both_small, in_order);
            let big_minus_small = g.and(a.beyond, b_small);
            let valid = g.or(finite_order, big_minus_small);
            observation_requires(g, uf, reach, valid);
            let word = g.ite(b_zero, a.word, difference);
            let beyond = g.and(a.beyond, b_zero);
            (word, beyond)
        }
        N::Mul | N::Div | N::Rem => {
            // No guessed high-word arithmetic. This requirement is discharged
            // separately before any caller can receive a proof/countermodel.
            natural_requirement(g, uf, reach, both_small);
            if matches!(operation, N::Div | N::Rem) {
                let b_zero = g.bv_eq(b.word, zero);
                let nonzero = g.not(b_zero);
                observation_requires(g, uf, reach, nonzero);
            }
            if operation == N::Mul {
                let a128 = g.bv_zext(a.word, 128);
                let b128 = g.bv_zext(b.word, 128);
                let product = g.bv_mul(a128, b128);
                let word = g.bv_trunc(product, 64);
                let widened = g.bv_zext(word, 128);
                let fits = g.bv_eq(product, widened);
                (word, g.not(fits))
            } else {
                let word = if operation == N::Div { g.bv_udiv(a.word, b.word) }
                    else { g.bv_urem(a.word, b.word) };
                (word, g.bool_const(false))
            }
        }
        _ => return Err("natural operation has no checked observational semantics".into()),
    };
    let observed = new_natural_observation(g, uf, word, beyond)?;
    g.bind_natural_witness(observed.identity, super::sem::NaturalWitnessSource::Operation {
        operation, left: a.identity, right: b.identity }, Some(reach));
    Ok(CoreVal::Natural(observed))
}

fn validate_natural_observations(g: &mut SemGraph, uf: &mut UfRegistry, assumptions: NodeId,
    parameters: &[SemParam]) -> Result<(), String> {
    use super::{Checker, Prover, ProverOutcome, TrustTier};
    for (index, &requirement) in uf.natural_requirements.iter().enumerate().skip(uf.natural_checked) {
        let goal = g.implies(assumptions, requirement);
        if matches!(g.op(goal), super::sem::SemOp::BoolConst(true)) { continue }
        let obligation = Obligation::new(format!("actual-nat-observation-{index}"),
            "cinch-actual-natural-observation-quotient@1",
            ObligationKind::Refinement { description: "actual guarded natural observation is quotient-exact".into() },
            parameters.to_vec(), g.clone(), goal);
        let evidence = match super::bitblast::CdclLratProver::default().prove(&obligation) {
            ProverOutcome::Proved(evidence) => evidence,
            _ => return Err("unsupported reachable unbounded Nat observation: no exact guarded mathematical witness".into()),
        };
        let receipt = super::bitblast::KernelLratChecker::default().check(&obligation, &evidence)
            .map_err(|error| error.to_string())?;
        if receipt.tier != TrustTier::KernelCert || receipt.goal_hash != obligation.goal_hash {
            return Err("natural observation guard lacks its exact strict LRAT certificate".into());
        }
    }
    uf.natural_checked = uf.natural_requirements.len();
    Ok(())
}

fn natural_proposition(g: &mut SemGraph, uf: &mut UfRegistry, a: &CoreVal, b: &CoreVal,
    operation: crate::types::IdxCmp, reach: NodeId) -> Result<NodeId, String> {
    use crate::types::IdxCmp;
    let comparison = lower_natural_observation(g, crate::core::NatOp::Cmp,
        &[a.clone(), b.clone()], reach, uf)?.as_scalar()?;
    let zero = g.bv_const(64, 0);
    Ok(match operation {
        IdxCmp::Eq => g.bv_eq(comparison, zero),
        IdxCmp::Ne => { let equal = g.bv_eq(comparison, zero); g.not(equal) }
        IdxCmp::Lt => g.bv_slt(comparison, zero),
        IdxCmp::Le => g.bv_sle(comparison, zero),
        IdxCmp::Gt => g.bv_slt(zero, comparison),
        IdxCmp::Ge => g.bv_sle(zero, comparison),
    })
}

fn validate_natural_entry_observations(g: &mut SemGraph, uf: &mut UfRegistry,
    input_domain: NodeId, parameters: &[SemParam]) -> Result<(), String> {
    if uf.natural_checked == uf.natural_requirements.len() { return Ok(()) }
    let congruence = uf.ackermann_axioms(g);
    let assumptions = g.and(input_domain, congruence);
    let assumptions = uf.world_facts.iter().fold(assumptions, |all, fact| g.and(all, *fact));
    let mut parameters = parameters.to_vec();
    parameters.extend(uf.collect_sem_params(g));
    validate_natural_observations(g, uf, assumptions, &parameters)
}
