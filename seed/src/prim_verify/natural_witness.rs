// Included in sem.rs. This extends the existing concrete countermodel checker
// with actual Nat-operation provenance; it never re-executes a Core body.
#[derive(Clone, Debug)]
pub(crate) enum NaturalWitnessSource {
    Finite(NodeId),
    Root { source_slot: usize },
    Literal(String),
    FromMachine(NodeId),
    Operation { operation: crate::core::NatOp, left: u64, right: u64 },
    Choose { condition: NodeId, yes: u64, no: u64 },
}

#[derive(Clone, Debug)]
struct NaturalWitnessValue {
    word: NodeId,
    beyond: NodeId,
    reach: Option<NodeId>,
    source: NaturalWitnessSource,
}

#[derive(Clone, Debug)]
enum NaturalWitnessEvent {
    Value(u64),
    Observation { operation: crate::core::NatOp, left: u64, right: Option<u64>, result: NodeId, reach: NodeId },
}

impl SemGraph {
    pub(crate) fn record_natural_value(&mut self, identity: u64, word: NodeId, beyond: NodeId) {
        self.natural_witness_required = true;
        if identity as usize != self.natural_witness_values.len() {
            self.natural_witness_missing = true;
            return;
        }
        self.natural_witness_values.push(NaturalWitnessValue {
            word, beyond, reach: None, source: NaturalWitnessSource::Finite(word) });
        self.natural_witness_events.push(NaturalWitnessEvent::Value(identity));
    }

    pub(crate) fn bind_natural_witness(&mut self, identity: u64, source: NaturalWitnessSource, reach: Option<NodeId>) {
        if let Some(value) = self.natural_witness_values.get_mut(identity as usize) {
            value.source = source;
            value.reach = reach;
        } else { self.natural_witness_missing = true; }
    }

    pub(crate) fn record_natural_observation(&mut self, operation: crate::core::NatOp,
        left: u64, right: Option<u64>, result: NodeId, reach: NodeId) {
        self.natural_witness_events.push(NaturalWitnessEvent::Observation { operation, left, right, result, reach });
    }
}

/// A candidate's high quotient is not an axiom. Replay only the retained
/// actual arithmetic DAG with the compiler's existing arbitrary-precision Big
/// operations, and compare every reached observation with the same concrete
/// SemGraph evaluation. Failure to realize the trace remains unvalidated.
pub(crate) fn validate_counterexample(graph: &SemGraph, goal: NodeId, args: &[ConcreteVal])
    -> Option<Vec<(usize, String)>> {
    use crate::core::{big::Big, NatOp as N};
    use std::cmp::Ordering;
    let mut memo = vec![None; graph.len()];
    if eval_node_cached(graph, goal, args, &mut memo).as_bool() { return None; }
    if !graph.natural_witness_required { return Some(Vec::new()); }
    if graph.natural_witness_missing || graph.natural_witness_values.is_empty() { return None; }
    if graph.nodes.iter().any(|(op, _)| matches!(op, SemOp::Param { index, .. } if *index >= args.len())) {
        return None;
    }
    let mut exact: Vec<Option<Big>> = vec![None; graph.natural_witness_values.len()];
    let mut witnesses = Vec::new();
    let modulus = Big::from_dec("18446744073709551616")?;
    let maximum = Big::from_dec("18446744073709551615")?;
    for event in &graph.natural_witness_events {
        match *event {
            NaturalWitnessEvent::Value(identity) => {
                let value = graph.natural_witness_values.get(identity as usize)?;
                if value.reach.is_some_and(|reach| !eval_node_cached(graph, reach, args, &mut memo).as_bool()) { continue; }
                let (width, word) = eval_node_cached(graph, value.word, args, &mut memo).as_bv();
                if width != 64 { return None; }
                let beyond = eval_node_cached(graph, value.beyond, args, &mut memo).as_bool();
                let number = match &value.source {
                    NaturalWitnessSource::Finite(node) => {
                        let (bits, word) = eval_node_cached(graph, *node, args, &mut memo).as_bv();
                        if bits != 64 { return None; }
                        Big::from_dec(&word.to_string())?
                    }
                    NaturalWitnessSource::Root { source_slot } => {
                        let candidate = word + if beyond { 1u128 << 64 } else { 0 };
                        let candidate = Big::from_dec(&candidate.to_string())?;
                        witnesses.push((*source_slot, candidate.to_dec()));
                        candidate
                    }
                    NaturalWitnessSource::Literal(digits) => Big::from_dec(digits)?,
                    NaturalWitnessSource::FromMachine(node) => {
                        let (bits, machine) = eval_node_cached(graph, *node, args, &mut memo).as_bv();
                        if bits != 64 { return None; }
                        let number = Big::from_i64(machine as u64 as i64);
                        // The reached actual conversion faults; no subsequent
                        // fabricated return value is needed to witness failure.
                        if number.neg { return Some(witnesses); }
                        number
                    }
                    NaturalWitnessSource::Choose { condition, yes, no } => {
                        let selected = if eval_node_cached(graph, *condition, args, &mut memo).as_bool() { *yes } else { *no };
                        exact.get(selected as usize)?.as_ref()?.clone()
                    }
                    NaturalWitnessSource::Operation { operation, left, right } => {
                        let a = exact.get(*left as usize)?.as_ref()?;
                        let b = exact.get(*right as usize)?.as_ref()?;
                        match operation {
                            N::Add => a.add(b), N::Sub => {
                                if a.cmp(b) == Ordering::Less { return Some(witnesses); }
                                a.sub(b)
                            }
                            N::Mul => a.mul(b),
                            N::Div | N::Rem => {
                                if b.is_zero() { return Some(witnesses); }
                                let (quotient, remainder) = a.divmod(b)?;
                                if *operation == N::Div { quotient } else { remainder }
                            }
                            _ => return None,
                        }
                    }
                };
                if number.neg { return None; }
                let residue = number.divmod(&modulus)?.1.to_dec().parse::<u64>().ok()?;
                if u128::from(residue) != word || (number.cmp(&maximum) == Ordering::Greater) != beyond { return None; }
                exact[identity as usize] = Some(number);
            }
            NaturalWitnessEvent::Observation { operation, left, right, result, reach } => {
                if !eval_node_cached(graph, reach, args, &mut memo).as_bool() { continue; }
                let a = exact.get(left as usize)?.as_ref()?;
                let expected = match operation {
                    N::Cmp => match a.cmp(exact.get(right? as usize)?.as_ref()?) {
                        Ordering::Less => u64::MAX, Ordering::Equal => 0, Ordering::Greater => 1,
                    },
                    N::ToI64 => match a.to_i64() {
                        Some(value) if value >= 0 => value as u64,
                        _ => return Some(witnesses),
                    },
                    _ => return None,
                };
                let (width, observed) = eval_node_cached(graph, result, args, &mut memo).as_bv();
                if width != 64 || observed != u128::from(expected) { return None; }
            }
        }
    }
    Some(witnesses)
}

#[cfg(test)]
mod natural_witness_tests {
    use super::*;

    fn beyond_root() -> (SemGraph, NodeId, NodeId, Vec<ConcreteVal>) {
        let mut graph = SemGraph::new();
        let word = graph.param(0, "actual_nat_word", SemTy::Bv(64));
        let beyond = graph.param(1, "actual_nat_beyond", SemTy::Bool);
        graph.record_natural_value(0, word, beyond);
        graph.bind_natural_witness(0, NaturalWitnessSource::Root { source_slot: 0 }, None);
        let args = vec![ConcreteVal::Bv { width: 64, bits: 0 }, ConcreteVal::Bool(true)];
        (graph, word, beyond, args)
    }

    #[test]
    fn beyond_word_candidate_replays_actual_big_addition() {
        let (mut graph, word, beyond, args) = beyond_root();
        let one = graph.bv_const(64, 1);
        let finite = graph.bool_const(false);
        graph.record_natural_value(1, one, finite);
        let sum = graph.bv_add(word, one);
        graph.record_natural_value(2, sum, beyond);
        graph.bind_natural_witness(2, NaturalWitnessSource::Operation {
            operation: crate::core::NatOp::Add, left: 0, right: 1 }, None);
        let goal = graph.not(beyond);
        let witnesses = validate_counterexample(&graph, goal, &args).expect("exact Big arithmetic realizes this abstract trace");
        assert_eq!(witnesses, [(0, "18446744073709551616".to_owned())]);
    }

    #[test]
    fn an_unrealizable_residue_is_not_a_mathematical_countermodel() {
        let (mut graph, word, beyond, args) = beyond_root();
        let one = graph.bv_const(64, 1);
        let finite = graph.bool_const(false);
        graph.record_natural_value(1, one, finite);
        graph.record_natural_value(2, word, beyond);
        graph.bind_natural_witness(2, NaturalWitnessSource::Operation {
            operation: crate::core::NatOp::Add, left: 0, right: 1 }, None);
        let goal = graph.not(beyond);
        assert!(validate_counterexample(&graph, goal, &args).is_none());
    }

    #[test]
    fn lost_operation_provenance_never_becomes_a_bv_only_validation() {
        let (mut graph, _, beyond, args) = beyond_root();
        let goal = graph.not(beyond);
        let serialized = serde_json::to_string(&graph).unwrap();
        let restored: SemGraph = serde_json::from_str(&serialized).unwrap();
        assert!(validate_counterexample(&restored, goal, &args).is_none());
    }
}
