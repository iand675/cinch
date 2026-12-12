// Included in sem.rs. A reached inline `llvm` prim application keeps its
// checked body, so a countermodel can be replayed through the compile-time
// evaluator, which interprets the same fragment and slot ABI without this
// graph's model of either.

#[derive(Clone, Debug)]
pub(crate) struct PrimitiveWitness {
    body: std::sync::Arc<super::translate_val::PrimBody>,
    arguments: Vec<NodeId>,
    result: NodeId,
    fault: NodeId,
    reach: NodeId,
}

impl SemGraph {
    /// Record that `body` applied to the slot words `arguments` yields the
    /// slot word `result` wherever `reach` holds and `fault` does not.
    pub(crate) fn record_primitive_witness(&mut self,
        body: std::sync::Arc<super::translate_val::PrimBody>, arguments: Vec<NodeId>,
        result: NodeId, fault: NodeId, reach: NodeId) {
        self.primitive_witnesses.push(PrimitiveWitness { body, arguments, result, fault, reach });
    }

    fn import_primitive_witnesses(&mut self, other: &SemGraph, map: &[NodeId]) {
        let node = |id: NodeId| map[id.0 as usize];
        self.primitive_witnesses.extend(other.primitive_witnesses.iter().map(|witness| PrimitiveWitness {
            body: witness.body.clone(),
            arguments: witness.arguments.iter().map(|&argument| node(argument)).collect(),
            result: node(witness.result),
            fault: node(witness.fault),
            reach: node(witness.reach),
        }));
    }
}

fn primitive_slot_word(graph: &SemGraph, node: NodeId, args: &[ConcreteVal],
    memo: &mut [Option<ConcreteVal>]) -> Option<u64> {
    match eval_node_cached(graph, node, args, memo) {
        ConcreteVal::Bv { width: 64, bits } => Some(bits as u64),
        _ => None,
    }
}

/// The first reached, non-faulting primitive application whose slot word in
/// `graph` differs from the compile-time evaluator's under `args`. Such an
/// assignment exposes a defect of the model rather than a counterexample.
/// Applications the evaluator cannot interpret (wide words, unsupported
/// instructions) are not compared.
pub(crate) fn primitive_model_disagreement(graph: &SemGraph, args: &[ConcreteVal]) -> Option<String> {
    if graph.primitive_witnesses.is_empty()
        || graph.nodes.iter().any(|(op, _)| matches!(op, SemOp::Param { index, .. } if *index >= args.len())) {
        return None;
    }
    let mut memo = vec![None; graph.len()];
    for witness in &graph.primitive_witnesses {
        if !eval_node_cached(graph, witness.reach, args, &mut memo).as_bool()
            || eval_node_cached(graph, witness.fault, args, &mut memo).as_bool() {
            continue;
        }
        let Some(arguments) = witness.arguments.iter()
            .map(|&argument| primitive_slot_word(graph, argument, args, &mut memo))
            .collect::<Option<Vec<_>>>() else { continue };
        let Some(modeled) = primitive_slot_word(graph, witness.result, args, &mut memo) else { continue };
        let body = &witness.body;
        let values: Vec<_> = arguments.iter().map(|&word| crate::core::Value::Word(word as i64)).collect();
        let expected = match crate::check::eval_llvm_prim_fragment(&body.unit, &body.abi_args,
            &body.abi_result, body.result_bool, &body.fragment, &values) {
            Ok(crate::core::Value::Word(word)) => word as u64,
            Ok(crate::core::Value::Bool(truth)) => u64::from(truth),
            _ => continue,
        };
        if expected != modeled {
            let arguments = arguments.iter().map(|word| format!("{word:#x}")).collect::<Vec<_>>().join(", ");
            return Some(format!("`{}` applied to slot words ({arguments}) is {modeled:#x} in the kernel model but {expected:#x} under the compile-time evaluator", body.unit));
        }
    }
    None
}
