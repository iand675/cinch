// Included by translate_val.rs. Cutpoints observe the existing evaluator;
// neither this module nor a certificate contains a copied Core body.

#[derive(Clone, Debug)]
struct CoreLoopCut {
    owner: crate::core::GlobalId,
    terminal_expressions: HashSet<usize>,
    arguments: Vec<CoreVal>,
    terminals: Vec<CoreLoopTerminal>,
}

#[derive(Clone, Debug)]
struct CoreLoopTerminal {
    reach: NodeId,
    target: CoreLoopTarget,
    arguments: Vec<CoreVal>,
    memory: DmaMem,
    physical: PhysicalState,
    faults: Vec<NodeId>,
}

#[derive(Clone, Debug)]
enum CoreLoopTarget {
    Return(CoreVal),
    Call(crate::core::GlobalId),
}

impl CoreLoopCut {
    #[crate::grows_stack]
    fn new(definition: &FnDef, arguments: Vec<CoreVal>) -> Result<Self, String> {
        let mut terminal_expressions = HashSet::new();
        collect_core_loop_terminals(&definition.body, &mut Vec::new(), &mut terminal_expressions)?;
        Ok(Self { owner: definition.id.clone(), terminal_expressions, arguments,
            terminals: Vec::new() })
    }
}

// This is lexical control-flow discovery, not execution. Join targets borrow
// the actual tree, and are visible only in their rest (as in the evaluator).
#[crate::grows_stack]
fn collect_core_loop_terminals<'a>(expression: &'a Core,
    joins: &mut Vec<(crate::core::JoinId, &'a Core)>, terminals: &mut HashSet<usize>)
    -> Result<(), String> {
    match expression {
        Core::Let(_, _, _, rest) | Core::Dup(_, _, rest) | Core::Drop(_, _, rest) =>
            collect_core_loop_terminals(rest, joins, terminals),
        Core::Release(rel) => { let body = &rel.body; collect_core_loop_terminals(body, joins, terminals) },
        Core::If(_, yes, no) => {
            collect_core_loop_terminals(&yes.body, joins, terminals)?;
            collect_core_loop_terminals(&no.body, joins, terminals)
        }
        Core::Case { alts, .. } => {
            for alternative in alts {
                collect_core_loop_terminals(&alternative.body, joins, terminals)?;
            }
            Ok(())
        }
        Core::Join { id, body, rest, .. } => {
            joins.push((*id, body));
            let result = collect_core_loop_terminals(rest, joins, terminals);
            joins.pop();
            result
        }
        Core::Jump { id, .. } => {
            let index = joins.iter().rposition(|(target, _)| target == id)
                .ok_or("loop cutpoint jump has no actual lexical target")?;
            let body = joins[index].1;
            // A nonrecursive join body sees only its outer lexical scope.
            let mut outer = joins[..index].to_vec();
            collect_core_loop_terminals(body, &mut outer, terminals)
        }
        _ => { terminals.insert(expression as *const Core as usize); Ok(()) }
    }
}

#[allow(clippy::too_many_arguments)]
fn lower_core_val_ext(g: &mut SemGraph, expression: &Core,
    env: &HashMap<LocalId, CoreVal>, reach: NodeId, memory: &mut DmaMem,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'_>, visiting: &mut HashSet<String>,
    word_bits: u16, registry: &mut UfRegistry, allow_uf: bool) -> Result<CoreVal, String> {
    let previous_terminal = registry.loop_terminal;
    let terminal = registry.loop_cut.as_ref().is_some_and(|cut|
        pod.proof_owner == Some(&cut.owner) &&
        cut.terminal_expressions.contains(&(expression as *const Core as usize)));
    registry.loop_terminal = terminal;
    let before = registry.loop_cut.as_ref().map_or(0, |cut| cut.terminals.len());
    let result = lower_core_val_ext_impl(g, expression, env, reach, memory, primitives,
        definitions, signatures, inlinable, pod, visiting, word_bits, registry, allow_uf);
    registry.loop_terminal = previous_terminal;
    if terminal {
        if let Ok(value) = &result {
            if let Some(cut) = &mut registry.loop_cut {
                if cut.terminals.len() == before {
                    cut.terminals.push(CoreLoopTerminal { reach,
                        target: CoreLoopTarget::Return(value.clone()),
                        arguments: cut.arguments.clone(), memory: memory.clone(),
                        physical: registry.physical.clone(), faults: registry.faults.clone() });
                }
            }
        }
    }
    result
}

fn cut_actual_core_loop_call(g: &mut SemGraph, definition: &FnDef, arguments: &[CoreVal], reach: NodeId,
    memory: &DmaMem, registry: &mut UfRegistry) -> Result<Option<CoreVal>, String> {
    let Some(cut) = &mut registry.loop_cut else { return Ok(None) };
    let is_self = cut.owner == definition.id;
    if !is_self && !actual_core_recursion(&definition.body, &definition.id) {
        return Ok(None);
    }
    if !registry.loop_terminal {
        if is_self { return Err("recursive Core call is not a terminal induction cutpoint".into()); }
        return Ok(None);
    }
    if arguments.len() != definition.arity() {
        return Err("actual loop backedge has a different checked runtime arity".into());
    }
    cut.terminals.push(CoreLoopTerminal { reach,
        target: CoreLoopTarget::Call(definition.id.clone()), arguments: arguments.to_vec(),
        memory: memory.clone(), physical: registry.physical.clone(), faults: registry.faults.clone() });
    // The value cannot escape this terminal boundary: no RHS or continuation
    // is licensed by a cut. The independently checked exit/IH owns its result.
    Ok(Some(CoreVal::Scalar(g.bv_const(64, 0))))
}

#[allow(clippy::too_many_arguments)]
fn lower_actual_core_loop_step(g: &mut SemGraph, definition: &FnDef,
    arguments: &[CoreVal], reach: NodeId, memory: &mut DmaMem,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'_>, word_bits: u16,
    registry: &mut UfRegistry) -> Result<Vec<CoreLoopTerminal>, String> {
    validate_actual_core_loop_definition(&pod, definition)?;
    if arguments.len() != definition.arity() {
        return Err("loop cutpoint does not borrow the actual checked definition and arguments".into());
    }
    let next_cut = CoreLoopCut::new(definition, arguments.to_vec())?;
    let previous_cut = registry.loop_cut.replace(next_cut);
    let previous_terminal = std::mem::replace(&mut registry.loop_terminal, false);
    let mut visiting = HashSet::from([definition.id.0.to_string()]);
    let environment = arguments.iter().enumerate()
        .map(|(slot, value)| (LocalId(slot), value.clone())).collect();
    let result = lower_core_val_ext(g, &definition.body, &environment, reach, memory,
        primitives, definitions, signatures, inlinable,
        PodContext { proof_owner: Some(&definition.id), joins: None, ..pod },
        &mut visiting, word_bits, registry, false);
    let observed = registry.loop_cut.take().expect("active actual Core cut");
    registry.loop_cut = previous_cut;
    registry.loop_terminal = previous_terminal;
    result?;
    if observed.terminals.is_empty() {
        return Err("actual Core induction body has no observed terminal path".into());
    }
    Ok(observed.terminals)
}

use super::vector_memory_core as loop_prefix;

#[derive(Clone)]
struct CoreLoopCertificate {
    abi: loop_prefix::CorePrefixAbi,
    proof: CoreLoopProof,
    snapshot: Option<CoreLoopMemoryBinding>,
}

impl std::fmt::Debug for CoreLoopCertificate {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("CoreLoopCertificate").field("binding", &self.proof.binding())
            .field("snapshot", &self.snapshot).finish()
    }
}

#[derive(Clone)]
enum CoreLoopProof {
    Raw(loop_prefix::VerifiedRawCorePrefix),
    ByteObject(loop_prefix::VerifiedByteObjectCorePrefix),
}
impl CoreLoopProof {
    #[crate::grows_stack]
    fn binding(&self) -> &str {
        match self { Self::Raw(proof) => proof.binding(), Self::ByteObject(proof) => proof.binding() }
    }
    fn dependency(&self) -> loop_prefix::CorePrefixDependency {
        match self {
            Self::Raw(proof) => loop_prefix::CorePrefixDependency::Raw(proof.clone()),
            Self::ByteObject(proof) => loop_prefix::CorePrefixDependency::ByteObject(proof.clone()),
        }
    }
    #[crate::grows_stack]
    fn instantiate_byte(&self, g: &mut SemGraph, reach: NodeId,
        domain: &loop_prefix::RawCorePrefixDomain, arguments: &[NodeId], previous: NodeId)
        -> Result<loop_prefix::RawCorePrefixApplication, String> {
        match self {
            Self::Raw(proof) => proof.instantiate_byte(g, reach, domain, arguments, previous),
            Self::ByteObject(proof) => proof.instantiate_byte(g, reach, domain, arguments, previous),
        }
    }
    #[crate::grows_stack]
    fn remap(&self, nodes: &[NodeId]) -> Self {
        match self {
            Self::Raw(proof) => Self::Raw(proof.clone()),
            Self::ByteObject(proof) => Self::ByteObject(proof.remap(nodes)),
        }
    }
}

/// Scope equality authenticates the actual immutable graph prefix and complete
/// incoming journal, not just an object name or a writable-kind number.
#[derive(Clone, Debug)]
struct CoreLoopMemoryBinding {
    graph_arena: u64,
    journal: CoreJournalPrefix,
    private_arenas: Vec<CoreInductionArena>,
}
impl CoreLoopMemoryBinding {
    fn capture(g: &SemGraph, memory: &DmaMem) -> Self {
        Self { graph_arena: g.arena_identity(), journal: memory.writes.prefix_identity(),
            private_arenas: memory.induction_arenas.clone() }
    }
    fn validate(&self, g: &SemGraph, memory: &DmaMem) -> Result<(), String> {
        if self.graph_arena != g.arena_identity() || self.journal != memory.writes.prefix_identity() ||
            self.private_arenas != memory.induction_arenas {
            return Err("scoped Bytes certificate changed its actual caller graph or incoming memory journal".into());
        }
        Ok(())
    }
}
impl CoreLoopCertificate {
    fn validate_snapshot(&self, g: &SemGraph, memory: &DmaMem) -> Result<(), String> {
        if let Some(snapshot) = &self.snapshot { snapshot.validate(g, memory)?; }
        Ok(())
    }
    #[crate::grows_stack]
    fn remap(&self, nodes: &[NodeId]) -> Self {
        // An already-recorded event is substituted together with its complete
        // earlier journal. Its scope nodes must undergo the SAME substitution.
        // The original capture binding remains immutable, so it cannot be
        // reused as a newly appended call in a different graph/journal.
        Self { abi: self.abi.clone(), proof: self.proof.remap(nodes), snapshot: self.snapshot.clone() }
    }
}

enum CoreLoopPlan {
    Raw(loop_prefix::RawCorePrefixPlan),
    ByteObject(loop_prefix::ByteObjectCorePrefixPlan),
}
struct ActualCoreLoopPlan {
    plan: CoreLoopPlan,
    snapshot: Option<CoreLoopMemoryBinding>,
}
impl ActualCoreLoopPlan {
    #[crate::grows_stack]
    fn obligations(&self) -> &[Obligation] {
        match &self.plan { CoreLoopPlan::Raw(plan) => plan.obligations(),
            CoreLoopPlan::ByteObject(plan) => plan.obligations() }
    }
}

struct CoreLoopIncoming {
    graph: SemGraph,
    registry: UfRegistry,
    memory: DmaMem,
    objects: HashMap<usize, loop_prefix::CoreByteObjectScope>,
    binding: CoreLoopMemoryBinding,
}

fn collect_loop_parameters(g: &SemGraph) -> Result<Vec<SemParam>, String> {
    let mut parameters = std::collections::BTreeMap::new();
    for (operation, ty) in g.nodes() {
        if let super::sem::SemOp::Param { index, name, .. } = operation {
            let parameter = SemParam { index: *index, name: name.clone(), ty: *ty, signed: false };
            if let Some(previous) = parameters.insert(*index, parameter) {
                if previous.name != *name || previous.ty != *ty {
                    return Err("actual caller graph reuses a parameter index with a different carrier".into());
                }
            }
        }
    }
    if parameters.keys().copied().enumerate().any(|(expected, actual)| expected != actual) {
        return Err("actual caller graph has a noncontiguous parameter supply".into());
    }
    Ok(parameters.into_values().collect())
}

fn loop_parameter_dependencies(g: &SemGraph, roots: impl IntoIterator<Item = NodeId>, public: &mut BTreeSet<usize>) {
    let mut pending: Vec<_> = roots.into_iter().collect();
    let mut seen = HashSet::new();
    while let Some(node) = pending.pop() {
        if !seen.insert(node) { continue }
        match g.op(node) {
            super::sem::SemOp::Param { index, .. } => { public.insert(*index); }
            operation => pending.extend(operation.children()),
        }
    }
}

fn loop_public_dependencies(g: &SemGraph, root: NodeId, public: &mut BTreeSet<usize>) {
    loop_parameter_dependencies(g, std::iter::once(root), public);
}

fn actual_core_loop_incoming(g: &mut SemGraph, memory: &mut DmaMem, registry: &mut UfRegistry,
    pod: PodContext<'_>, definition: &FnDef, arguments: &[CoreVal], reach: NodeId)
    -> Result<Option<CoreLoopIncoming>, String> {
    let mut objects = HashMap::new();
    for slot in 0..definition.arity() {
        let ty = pod_checked_parameter_type(pod, definition, slot)?
            .ok_or("actual loop argument has no checked/counting parameter type")?;
        if ty.as_ref() != &Ty::Bytes { continue }
        let reference = actual_byte_reference(arguments.get(slot).ok_or("missing actual Bytes loop argument")?)?;
        let producer = register_actual_byte_input(g, memory, registry, pod, definition, slot, reference)?;
        let (kind, length, data) = byte_fields(g, memory, registry, reference)?;
        // A private IH definition is not a producer event. Its current header
        // must still agree with the reached producer, and this condition is
        // exported for the actual caller/parent step to prove.
        let produced = memory.objects.iter().rev().find(|object|
            object.reference == reference && object.metadata_epoch == memory.raw_epoch)
            .ok_or("actual scoped Bytes input lost its reached producer record")?;
        let current_kind = g.bv_eq(kind, produced.kind);
        let current_length = g.bv_eq(length, produced.length);
        let current_data = g.bv_eq(data, produced.data);
        let current_header = g.and(current_kind, current_length);
        let current_header = g.and(current_header, current_data);
        let producer = g.and(producer, current_header);
        let writable = byte_kind_valid(g, kind, true);
        let permission = proof_byte_write_domain(g, memory, registry, reference)
            .unwrap_or_else(|| g.bool_const(true));
        let no_faults = loop_no_faults(g, &registry.faults);
        let domain = g.and(producer, no_faults);
        let producer_domain = g.and(reach, domain);
        objects.insert(slot, loop_prefix::CoreByteObjectScope { object: reference, data, length,
            producer_domain, writable, write_permission: permission });
    }
    if objects.is_empty() { return Ok(None) }
    let binding = CoreLoopMemoryBinding::capture(g, memory);
    let mut copied_registry = registry.clone();
    // This is only the logical effect theorem. The actual caller still
    // certifies its independent physical owner/permissions/live-span witness.
    copied_registry.physical.enabled = false;
    copied_registry.loop_cut = None;
    copied_registry.loop_terminal = false;
    Ok(Some(CoreLoopIncoming { graph: g.clone(), registry: copied_registry,
        memory: memory.clone(), objects, binding }))
}

#[crate::grows_stack]
fn actual_core_recursion(expression: &Core, owner: &crate::core::GlobalId) -> bool {
    match expression {
        Core::App(head, arguments) => matches!(head.as_ref(), Core::Global(id, _) if id == owner)
            || actual_core_recursion(head, owner)
            || arguments.iter().any(|argument| actual_core_recursion(argument, owner)),
        Core::Let(_, _, value, rest) => actual_core_recursion(value, owner) || actual_core_recursion(rest, owner),
        Core::Dup(_, _, rest) | Core::Drop(_, _, rest) => actual_core_recursion(rest, owner),
        Core::Release(rel) => { let rest = &rel.body; actual_core_recursion(rest, owner) },
        Core::If(test, yes, no) => actual_core_recursion(test, owner)
            || actual_core_recursion(&yes.body, owner) || actual_core_recursion(&no.body, owner),
        Core::Case { scrut, alts } => actual_core_recursion(scrut, owner)
            || alts.iter().any(|alternative| actual_core_recursion(&alternative.body, owner)),
        Core::Join { body, rest, .. } => actual_core_recursion(body, owner) || actual_core_recursion(rest, owner),
        Core::Jump { args, .. } => args.iter().any(|argument| actual_core_recursion(argument, owner)),
        _ => false,
    }
}

fn core_loop_node(value: &CoreVal) -> Result<NodeId, String> {
    match value {
        CoreVal::Scalar(node) | CoreVal::Bytes(node) | CoreVal::Mathematical { node, .. } => Ok(*node),
        CoreVal::Natural(value) => Ok(value.word),
        _ => Err("prefix induction requires the actual scalar, Bytes or natural formal carrier".into()),
    }
}

fn core_loop_bits(ty: &Ty) -> Result<u16, String> {
    match ty {
        Ty::Bytes | Ty::Nat => Ok(64),
        Ty::Prim(Scalar::I64 | Scalar::U64) => Ok(64),
        Ty::Prim(Scalar::U32) => Ok(32),
        Ty::Prim(Scalar::U128) => Ok(128),
        _ => Err(format!("actual source type `{ty:?}` has no checked prefix role")),
    }
}

fn loop_fresh(g: &mut SemGraph, parameters: &mut Vec<SemParam>, name: &str, bits: u16) -> NodeId {
    let index = parameters.len();
    parameters.push(SemParam { index, name: name.into(), ty: SemTy::Bv(bits), signed: false });
    g.param(index, name.to_owned(), SemTy::Bv(bits))
}

#[crate::grows_stack]
fn loop_strip_carrier(g: &SemGraph, node: NodeId) -> NodeId {
    match g.op(node) {
        super::sem::SemOp::BvZExt { x: value, .. } | super::sem::SemOp::BvExtract { x: value, lo: 0, .. } =>
            loop_strip_carrier(g, *value),
        _ => node,
    }
}

fn loop_subtracts_positive(g: &SemGraph, next: NodeId, previous: NodeId) -> bool {
    match g.op(loop_strip_carrier(g, next)) {
        super::sem::SemOp::BvSub(value, amount) if loop_strip_carrier(g, *value) == previous =>
            matches!(g.op(*amount), super::sem::SemOp::BvConst { bits, .. } if *bits > 0),
        _ => false,
    }
}

fn loop_expression_uses(g: &SemGraph, expression: NodeId, parameter: NodeId) -> bool {
    let mut pending = vec![expression];
    let mut visited = HashSet::new();
    while let Some(node) = pending.pop() {
        if node == parameter { return true }
        if visited.insert(node) { pending.extend(g.op(node).children()); }
    }
    false
}

struct CoreLoopTypedWorld<'a>(PodContext<'a>);

impl std::fmt::Debug for CoreLoopTypedWorld<'_> {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{:?}:{}:", pod_checked_profile(self.0).map_err(|_| std::fmt::Error)?,
            crate::interface::RUNTIME_ABI_VERSION)?;
        for definition in &pod_actual_program(self.0).map_err(|_| std::fmt::Error)?.fns {
            write!(out, "{:?}\0", definition.id)?;
            for slot in 0..definition.arity() {
                write!(out, "{:?}\0", pod_checked_parameter_type(self.0, definition, slot).ok())?;
            }
        }
        Ok(())
    }
}

// Roles are inferred from actual typed operands and already-certified callee
// edges. They are hypotheses for LRAT, never authority from spelling or shape.
fn infer_core_loop_abi(pod: PodContext<'_>, definition: &FnDef,
    g: &SemGraph, formal_nodes: &[NodeId], terminals: &[CoreLoopTerminal],
    dependencies: &HashMap<String, CoreLoopCertificate>, body_journal_start: usize)
    -> Result<loop_prefix::CorePrefixAbi, String> {
    use loop_prefix::{PrefixFormalRole as R, PrefixFormal, PrefixKeyMode, PrefixReturn};
    let types = (0..definition.arity()).map(|slot| {
        pod_checked_parameter_type(pod, definition, slot)?
            .ok_or_else(|| "actual prefix formal has no checked/counting source type".to_owned())
    }).collect::<Result<Vec<_>, _>>()?;
    let has_object = types.iter().any(|ty| **ty == Ty::Bytes);
    let indexed_raw = !has_object && types.iter().filter(|ty| ***ty == Ty::Prim(Scalar::U64)).count() >= 2;
    let mut roles = vec![None; types.len()];
    let mut naturals = Vec::new();
    let mut words = Vec::new();
    let mut unsigned = Vec::new();
    for (slot, ty) in types.iter().enumerate() {
        roles[slot] = match ty.as_ref() {
            Ty::Bytes => Some(R::Object),
            Ty::Prim(Scalar::I64) => Some(if has_object { R::Index { signed: true } }
                else if indexed_raw { R::Base } else { R::Pointer }),
            Ty::Prim(Scalar::U128) => Some(R::WideKey),
            Ty::Nat => { naturals.push(slot); None }
            Ty::Prim(Scalar::U32) => { words.push(slot); None }
            Ty::Prim(Scalar::U64) => { unsigned.push(slot); None }
            _ => return Err(format!("unsupported actual prefix formal `{ty:?}`")),
        };
    }
    if has_object || !unsigned.is_empty() {
        if words.len() != 1 { return Err("indexed/count64 prefix needs one actual U32 key carrier".into()); }
        roles[words[0]] = Some(R::Key);
        if !indexed_raw && !unsigned.is_empty() {
            if unsigned.len() != 1 { return Err("actual raw prefix has ambiguous count64 formals".into()); }
            roles[unsigned[0]] = Some(R::Remaining);
        }
    } else {
        let controlled: Vec<_> = words.iter().copied().filter(|&slot| terminals.iter()
            .any(|terminal| loop_expression_uses(g, terminal.reach, formal_nodes[slot]))).collect();
        let progress: Vec<_> = if controlled.len() == 1 { controlled } else {
            words.iter().copied().filter(|&slot| terminals.iter().any(|terminal|
                matches!(&terminal.target, CoreLoopTarget::Call(target) if target == &definition.id)
                && core_loop_node(&terminal.arguments[slot]).is_ok_and(|next|
                    loop_subtracts_positive(g, next, formal_nodes[slot])))).collect()
        };
        if progress.len() != 1 || words.len() != 2 {
            return Err("actual recursive operands do not identify a unique U32 rank and key".into());
        }
        roles[progress[0]] = Some(R::Remaining);
        roles[*words.iter().find(|&&slot| slot != progress[0]).expect("two distinct slots")] = Some(R::Key);
    }
    for terminal in terminals {
        let CoreLoopTarget::Call(target) = &terminal.target else { continue };
        if target == &definition.id { continue }
        let dependency = dependencies.get(target.0.as_str()).ok_or("actual tail transfer has no earlier certificate")?;
        for (argument, formal) in terminal.arguments.iter().zip(&dependency.abi.formals) {
            let node = loop_strip_carrier(g, core_loop_node(argument)?);
            if let Some(slot) = formal_nodes.iter().position(|&original| original == node) {
                if matches!(types[slot].as_ref(), Ty::Nat | Ty::Prim(Scalar::U64)) {
                    if roles[slot].as_ref().is_some_and(|role| role != &formal.role) {
                        return Err("actual transfers give conflicting natural formal roles".into());
                    }
                    roles[slot] = Some(formal.role.clone());
                }
            }
        }
    }
    if indexed_raw {
        let unassigned: Vec<_> = unsigned.iter().copied().filter(|&slot| roles[slot].is_none()).collect();
        if !unassigned.is_empty() {
            let indices: Vec<_> = unassigned.iter().copied().filter(|&slot|
                terminals.iter().any(|terminal| terminal.memory.writes.iter().any(|event| match event {
                    DmaWrite::Byte { address, .. } => loop_expression_uses(g, *address, formal_nodes[slot]),
                    _ => false,
                }))).collect();
            if indices.len() != 1 { return Err("actual memory operands do not identify a unique unsigned index".into()); }
            roles[indices[0]] = Some(R::Index { signed: false });
            let ends: Vec<_> = unassigned.into_iter().filter(|&slot| slot != indices[0]).collect();
            if ends.len() != 1 { return Err("actual callee operands do not identify a unique unsigned end".into()); }
            roles[ends[0]] = Some(R::End);
        }
    }
    let unassigned: Vec<_> = naturals.iter().copied().filter(|&slot| roles[slot].is_none()).collect();
    if naturals.len() == 1 && unassigned.len() == 1 {
        roles[unassigned[0]] = Some(R::End);
    } else if unassigned.len() == 1 {
        let widths: BTreeSet<_> = terminals.iter().filter(|terminal|
            matches!(&terminal.target, CoreLoopTarget::Call(target) if target == &definition.id))
            .map(|terminal| terminal.memory.writes[body_journal_start..].iter()
                .filter(|event| matches!(event, DmaWrite::Byte { .. })).count() as u64)
            .collect();
        if widths.len() != 1 { return Err("actual loop body has inconsistent full-chunk widths".into()); }
        let bytes = *widths.first().expect("one observed chunk width");
        roles[unassigned[0]] = Some(R::LastFullStart { bytes });
    } else if !unassigned.is_empty() {
        return Err("actual callee operands do not determine natural prefix roles".into());
    }
    if pod_checked_return_type(pod, &definition.id)?.as_ref() != &Ty::Unit {
        return Err("actual prefix loop result is not Unit".into());
    }
    let profile = pod_checked_profile(pod)?;
    let layout = crate::codegen::target_datalayout(profile).ok_or("actual loop target has no production layout")?;
    let payload = physical_origin(format_args!("{:?}", pod_actual_program(pod)?));
    let typed = physical_origin(format_args!("{:?}", CoreLoopTypedWorld(pod)));
    let formals = roles.into_iter().zip(types).map(|(role, ty)|
        Ok(PrefixFormal { role: role.ok_or("actual formal has no established prefix role")?, bits: core_loop_bits(&ty)? }))
        .collect::<Result<Vec<_>, String>>()?;
    let stage = dependencies.values().map(|dependency| dependency.abi.stage).max().unwrap_or(0)
        .checked_add(1).ok_or("acyclic prefix stage overflow")?;
    let entry_alignment = if indexed_raw && formals.iter().any(|formal| formal.role == R::WideKey) { 4 } else { 1 };
    let key_mode = if indexed_raw { PrefixKeyMode::AbsoluteIndex } else { PrefixKeyMode::Rotating };
    Ok(loop_prefix::CorePrefixAbi { typed_context_identity: typed, actual_source_payload: payload,
        memory_domain_identity: super::vector_memory::RAW_MODULAR_MEMORY_DOMAIN_ID.into(),
        target_triple: profile.triple.clone(), data_layout: layout.into(),
        byte_order: if layout.starts_with('e') { super::vector_memory::ByteOrder::Little } else { super::vector_memory::ByteOrder::Big },
        word_bits: 64, formals, key_mode, result: PrefixReturn::Unit,
        stage, entry_alignment })
}

struct ActualCorePrefixLowering<'a> {
    pod: PodContext<'a>,
    definitions: &'a HashMap<String, &'a FnDef>,
    primitives: &'a HashMap<String, (Vec<SemParam>, SemTy, String)>,
    signatures: &'a HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &'a HashSet<String>,
    abi: loop_prefix::CorePrefixAbi,
    terminals: Option<Vec<CoreLoopTerminal>>,
    dependencies: HashMap<String, CoreLoopCertificate>,
    typed_premise: NodeId,
    incoming_journal_end: usize,
    incoming_calls_end: usize,
    scoped_memory: bool,
}

fn loop_no_faults(g: &mut SemGraph, faults: &[NodeId]) -> NodeId {
    let bad = faults.iter().fold(g.bool_const(false), |bad, fault| g.or(bad, *fault));
    g.not(bad)
}

impl<'a> loop_prefix::CorePrefixLowering<'a> for ActualCorePrefixLowering<'a> {
    type Memory = DmaMem;
    type Registry = UfRegistry;
    type AuthenticatedContext = PodContext<'a>;

    fn validate_typed_context(&mut self, definition: &FnDef, abi: &loop_prefix::CorePrefixAbi,
        context: &Self::AuthenticatedContext) -> Result<(), String> {
        if !context.same_checked_authority(self.pod) || abi != &self.abi
            || !std::ptr::eq(pod_checked_definition(*context, &definition.id)?, definition) {
            return Err("prefix family does not borrow its actual checked/counting source/body/ABI".into());
        }
        for (slot, formal) in abi.formals.iter().enumerate() {
            let ty = pod_checked_parameter_type(*context, definition, slot)?
                .ok_or("prefix role has no actual checked/counting formal type")?;
            if core_loop_bits(ty.as_ref())? != formal.bits {
                return Err("prefix role width differs from the original checked formal type".into());
            }
        }
        Ok(())
    }

    fn validate_universal_memory(&mut self, memory: &DmaMem, registry: &UfRegistry) -> Result<(), String> {
        if !self.scoped_memory && (!memory.writes.is_empty() || registry.proof_allocation_floor.is_some()
            || registry.physical.enabled) {
            return Err("raw prefix family requires unrestricted incoming bytes, not a specialized caller snapshot".into());
        }
        Ok(())
    }

    #[crate::grows_stack]
    fn read_byte(&mut self, graph: &mut SemGraph, memory: &DmaMem, registry: &mut UfRegistry,
        address: NodeId) -> Result<NodeId, String> {
        memory.read_byte(graph, registry, address)
    }

    fn lower_body_once(&mut self, definition: &FnDef, abi: &loop_prefix::CorePrefixAbi,
        input: &loop_prefix::CoreStepInput,
        context: &mut loop_prefix::CoreStepContext<DmaMem, UfRegistry, Self::AuthenticatedContext>)
        -> Result<loop_prefix::CoreStepReport<'a, DmaMem>, String> {
        let terminals = self.terminals.take().ok_or("actual prefix body has already been consumed")?;
        let mut paths = Vec::with_capacity(terminals.len());
        let mut accesses = Vec::new();
        let mut public_trace = Vec::new();
        if self.scoped_memory {
            let loop_prefix::CorePrefixProofDomain::ByteObject { logical, .. } = &input.domain else {
                return Err("scoped Bytes body lost its local induction state".into());
            };
            for terminal in &terminals {
                let Some(DmaWrite::CoreInductionPrefix { arena, domain, through, key_mode }) =
                    terminal.memory.writes.get(context.incoming_memory.writes.len()) else {
                    return Err("actual Bytes body was not evaluated on its defined local IH state".into());
                };
                let owner = terminal.memory.induction_arenas.iter().find(|owner| owner.identity == *arena)
                    .ok_or("actual Bytes IH escaped its private proof arena")?;
                if owner.definition != definition as *const FnDef as usize ||
                    *through != input.current_index || *key_mode != abi.key_mode ||
                    domain.base != logical.base || domain.start != logical.start || domain.end != logical.end ||
                    domain.watched_address != logical.watched_address || domain.key != logical.key ||
                    domain.object != logical.object {
                    return Err("actual Bytes local IH differs from its checked cutpoint/source/graph state".into());
                }
            }
        }
        for mut terminal in terminals {
            public_trace.push(terminal.reach);
            let mut required_entry = context.graph.bool_const(true);
            for event in &terminal.memory.writes[self.incoming_journal_end..] {
                if let DmaWrite::Byte { reach, address, .. } = *event {
                    public_trace.push(address);
                    let bytes = context.graph.bv_const(64, 1);
                    accesses.push(loop_prefix::PrefixMemoryAccess { reach, address, bytes });
                }
            }
            let (target, target_abi) = match terminal.target {
                CoreLoopTarget::Return(value) => (
                    loop_prefix::CorePrefixTerminal::Return { value: value.as_scalar()? }, abi),
                CoreLoopTarget::Call(identity) => {
                    let callee = *self.definitions.get(identity.0.as_str())
                        .ok_or("actual cut callee is absent from the borrowed Program")?;
                    if !std::ptr::eq(callee, pod_checked_definition(context.authenticated_context, &identity)?) {
                        return Err("actual prefix transfer changed checked definitions".into());
                    }
                    required_entry = actual_core_loop_entry_domain(&mut context.graph, callee,
                        &terminal.arguments, terminal.reach, &mut terminal.memory, self.primitives,
                        self.definitions, self.signatures, self.inlinable, self.pod,
                        &mut HashSet::from([callee.id.0.to_string()]), 64, &mut context.registry)?;
                    if std::ptr::eq(callee, definition) {
                        (loop_prefix::CorePrefixTerminal::TailCall { definition: callee, abi: abi.clone(), certificate: None }, abi)
                    } else {
                        let certificate = self.dependencies.get(identity.0.as_str())
                            .ok_or("actual transfer has no independently certified predecessor")?;
                        certificate.validate_snapshot(&context.graph, &terminal.memory)?;
                        (loop_prefix::CorePrefixTerminal::TailCall { definition: callee, abi: certificate.abi.clone(),
                            certificate: Some(certificate.proof.dependency()) },
                            &certificate.abi)
                    }
                }
            };
            let actual_arguments = terminal.arguments.iter().zip(&target_abi.formals)
                .map(|(value, formal)| coerce_bv(&mut context.graph, core_loop_node(value)?, SemTy::Bv(formal.bits)))
                .collect::<Result<Vec<_>, _>>()?;
            let no_ub = loop_no_faults(&mut context.graph, &terminal.faults);
            let no_ub = context.graph.and(no_ub, required_entry);
            paths.push(loop_prefix::CorePrefixPath { reach: terminal.reach, actual_arguments,
                memory: terminal.memory, terminal: target, no_ub });
        }
        // Initial-byte calls retain every actual load address, including a
        // discarded load and a load whose value a later store overwrites.
        for (function, arguments, _, _) in &context.registry.calls[self.incoming_calls_end..] {
            if function == "__dma_init_byte" { public_trace.extend(arguments.iter().copied()); }
        }
        let no_ub = loop_no_faults(&mut context.graph, &context.registry.faults);
        Ok(loop_prefix::CoreStepReport { interpreted_binding: loop_prefix::core_prefix_binding(definition, abi),
            paths, accesses, public_trace, no_ub })
    }

    fn finish_parameters(&mut self,
        context: &mut loop_prefix::CoreStepContext<DmaMem, UfRegistry, Self::AuthenticatedContext>)
        -> Result<NodeId, String> {
        let next = context.params.len();
        context.params.extend(context.registry.collect_sem_params(&context.graph).into_iter()
            .filter(|parameter| parameter.index >= next));
        let congruence = context.registry.ackermann_axioms(&mut context.graph);
        let mut premise = context.graph.and(self.typed_premise, congruence);
        for &fact in &context.registry.world_facts { premise = context.graph.and(premise, fact); }
        validate_natural_observations(&mut context.graph, &mut context.registry, premise, &context.params)?;
        Ok(premise)
    }
}

/// Lower the actual callee's checked `using` predicates on its actual Core
/// arguments. This borrows declaration/origin metadata; it creates neither a
/// proof-site request nor a replacement checked context.
#[allow(clippy::too_many_arguments)]
fn actual_core_loop_entry_domain<'a>(graph: &mut SemGraph, definition: &'a FnDef,
    arguments: &[CoreVal], reach: NodeId, memory: &mut DmaMem,
    prim_bodies: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    all_fns: &HashMap<String, &'a FnDef>, llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'a>, visiting: &mut HashSet<String>,
    word_bits: u16, uf: &mut UfRegistry) -> Result<NodeId, String> {
    use crate::types::{ITerm, PropOblig};
    let scheme = if let Some(view) = pod.production {
        view.scheme(&definition.id)?
    } else {
        pod.source.ok_or("loop entry has no actual checked declaration")?.scheme(&definition.id)?
    };
    let mut predicates = Vec::with_capacity(scheme.obligs.len());
    let mut values = HashMap::new();
    let mut local_types = Vec::new();
    for obligation in &scheme.obligs {
        let PropOblig::Pred(predicate) = obligation else {
            return Err("loop entry requires an unsupported checked state-preservation contract".into());
        };
        let mut predicate = predicate.clone();
        let mut variables = Vec::new();
        predicate.free_vars(&mut variables);
        for variable in variables {
            let position = variable.strip_prefix("$a").and_then(|digits| digits.parse::<usize>().ok())
                .ok_or("loop entry predicate has a non-positional checked binder")?;
            let parameter = if let Some(view) = pod.production {
                view.source_parameter(&definition.id, position)?
            } else {
                pod.source.ok_or("loop entry lost its checked source")?.source_parameter(&definition.id, position)?
            };
            let (original, slot) = parameter.ok_or("loop entry needs an erased or absent checked source parameter")?;
            let value = arguments.get(slot).ok_or("loop entry source origin exceeds actual Core arguments")?;
            let ty = pod_checked_parameter_type(pod, definition, slot)?
                .ok_or("loop entry argument has no actual checked source carrier")?.into_owned();
            if let Some((_, previous)) = local_types.iter().find(|(identity, _)| *identity == original) {
                if previous != &ty { return Err("loop entry source binder has inconsistent actual carriers".into()); }
            } else {
                local_types.push((original, ty));
                values.insert(original, value.clone());
            }
            predicate = predicate.subst(&variable, &ITerm::LocalValue(original));
        }
        if !proof_entry_prop_is_total(&predicate, pod)? {
            return Err("loop entry needs unsupported checked observation semantics".into());
        }
        predicates.push(predicate);
    }
    let mut evaluator = ProofSiteEvaluation { graph, memory, uf, values, local_types: &local_types,
        reach, prim_bodies, all_fns, llvm_sigs, inlinable, pod, visiting, word_bits };
    let mut domain = evaluator.graph.bool_const(true);
    for predicate in predicates {
        let truth = evaluator.proposition(&predicate)?;
        domain = evaluator.graph.and(domain, truth);
    }
    Ok(domain)
}

#[allow(clippy::too_many_arguments)]
#[crate::grows_stack]
fn plan_actual_core_prefix<'a>(definition: &'a FnDef,
    primitives: &'a HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &'a HashMap<String, &'a FnDef>,
    signatures: &'a HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &'a HashSet<String>, pod: PodContext<'a>, stack: &mut HashSet<String>,
    incoming_world: Option<CoreLoopIncoming>)
    -> Result<(ActualCoreLoopPlan, loop_prefix::CorePrefixAbi), String> {
    pod_actual_program(pod)?;
    if !stack.insert(definition.id.0.to_string()) {
        return Err("cyclic prefix dependency has no already-checked induction hypothesis".into());
    }
    let result = (|| {
        let pod = PodContext { proof_owner: Some(&definition.id), proof_site: None, joins: None, ..pod };
        let (mut graph, mut registry, mut incoming, objects, snapshot) = match incoming_world {
            Some(world) => (world.graph, world.registry, world.memory, world.objects, Some(world.binding)),
            None => (SemGraph::new(), UfRegistry::new(0), DmaMem::default(), HashMap::new(), None),
        };
        let mut parameters = collect_loop_parameters(&graph)?;
        registry.next_param_idx = parameters.len();
        let mut incoming_journal_end = incoming.writes.len();
        let incoming_calls_end = registry.calls.len();
        let mut arguments = Vec::with_capacity(definition.arity());
        let mut formal_nodes = Vec::with_capacity(definition.arity());
        let mut typed_premise = graph.bool_const(true);
        let mut metadata_public = BTreeSet::new();
        for scope in objects.values() {
            typed_premise = graph.and(typed_premise, scope.producer_domain);
            for node in [scope.object, scope.data, scope.length] {
                loop_public_dependencies(&graph, node, &mut metadata_public);
            }
        }
        for slot in 0..definition.arity() {
            let ty = pod_checked_parameter_type(pod, definition, slot)?
                .ok_or("actual prefix input has no checked/counting source type")?;
            if ty.as_ref() == &Ty::Bytes {
                let scope = objects.get(&slot)
                    .ok_or("Bytes induction requires the actual caller's reached producer and SAME memory journal")?;
                formal_nodes.push(scope.object);
                arguments.push(CoreVal::Bytes(scope.object));
                continue;
            }
            let bits = core_loop_bits(&ty)?;
            let node = loop_fresh(&mut graph, &mut parameters, &format!("actual_formal_{slot}"), bits);
            formal_nodes.push(node);
            arguments.push(match ty.as_ref() {
                Ty::Bytes => unreachable!("Bytes argument was retained from its actual caller above"),
                Ty::Nat => {
                    let index = parameters.len();
                    let name = format!("actual_natural_{slot}_beyond_word");
                    parameters.push(SemParam { index, name: name.clone(), ty: SemTy::Bool, signed: false });
                    let beyond = graph.param(index, name, SemTy::Bool);
                    let observed = new_natural_observation(&mut graph, &mut registry, node, beyond)?;
                    graph.bind_natural_witness(observed.identity, super::sem::NaturalWitnessSource::Root { source_slot: slot }, None);
                    CoreVal::Natural(observed)
                }
                _ => {
                    let word = if bits < 64 { graph.bv_zext(node, 64) } else { node };
                    let valid = source_scalar_domain(&mut graph, word, &ty, 64)?;
                    typed_premise = graph.and(typed_premise, valid);
                    CoreVal::Scalar(word)
                }
            });
        }
        registry.next_param_idx = parameters.len();
        let reach = graph.bool_const(true);
        let mut visiting = HashSet::from([definition.id.0.to_string()]);
        let source_entry = actual_core_loop_entry_domain(&mut graph, definition, &arguments, reach,
            &mut incoming, primitives, definitions, signatures, inlinable, pod, &mut visiting, 64, &mut registry)?;
        typed_premise = graph.and(typed_premise, source_entry);
        validate_natural_entry_observations(&mut graph, &mut registry, typed_premise, &parameters)?;
        parameters = collect_loop_parameters(&graph)?;
        let base = match objects.values().next() {
            Some(scope) => scope.data,
            None => loop_fresh(&mut graph, &mut parameters, "logical_base", 64),
        };
        let start = loop_fresh(&mut graph, &mut parameters, "logical_start", 64);
        let end = loop_fresh(&mut graph, &mut parameters, "logical_end", 64);
        let watched_address = loop_fresh(&mut graph, &mut parameters, "logical_absolute_watch", 64);
        let key = loop_fresh(&mut graph, &mut parameters, "logical_key", 32);
        registry.next_param_idx = parameters.len();
        let mut observed = incoming.clone();
        if let Some(scope) = objects.values().next() {
            let mut indices = Vec::new();
            for slot in 0..definition.arity() {
                let ty = pod_checked_parameter_type(pod, definition, slot)?
                    .ok_or("actual IH progress formal has no checked type")?;
                if ty.as_ref() == &Ty::Prim(Scalar::I64) { indices.push(slot); }
            }
            let [index] = indices.as_slice() else {
                return Err("actual Bytes local IH has no unique checked I64 progress carrier".into());
            };
            let arena = CoreInductionArena::new(definition);
            observed.induction_arenas.push(arena.clone());
            observed.writes.push(DmaWrite::CoreInductionPrefix { arena: arena.identity,
                domain: loop_prefix::RawCorePrefixDomain { base, start, end, watched_address, key,
                    object: Some(scope.object) },
                through: formal_nodes[*index], key_mode: loop_prefix::PrefixKeyMode::Rotating });
            incoming_journal_end = observed.writes.len();
        }
        let terminals = lower_actual_core_loop_step(&mut graph, definition, &arguments, reach,
            &mut observed, primitives, definitions, signatures, inlinable, pod, 64, &mut registry)?;
        let mut dependencies = HashMap::new();
        for terminal in &terminals {
            let CoreLoopTarget::Call(target) = &terminal.target else { continue };
            if target == &definition.id || dependencies.contains_key(target.0.as_str()) { continue }
            let callee = *definitions.get(target.0.as_str()).ok_or("actual prefix dependency is absent")?;
            let mut dependency_memory = terminal.memory.clone();
            let world = actual_core_loop_incoming(&mut graph, &mut dependency_memory, &mut registry,
                pod, callee, &terminal.arguments, terminal.reach)?;
            let (plan, abi) = plan_actual_core_prefix(callee, primitives, definitions, signatures,
                inlinable, pod, stack, world)?;
            let certificate = certify_actual_core_prefix(plan, abi)?;
            certificate.validate_snapshot(&graph, &dependency_memory)?;
            dependencies.insert(target.0.to_string(), certificate);
        }
        let mut abi = infer_core_loop_abi(pod, definition, &graph, &formal_nodes, &terminals,
            &dependencies, incoming_journal_end)?;
        if snapshot.is_some() { abi.memory_domain_identity = loop_prefix::BYTE_OBJECT_MEMORY_DOMAIN_ID.into(); }
        // UF indices already allocated during the real body must not collide
        // with independently quantified logical-domain inputs added afterwards.
        parameters = collect_loop_parameters(&graph)?;
        if parameters.iter().enumerate().any(|(index, parameter)| index != parameter.index) {
            return Err("actual prefix graph parameter supply is not contiguous".into());
        }
        let scope = objects.values().next().cloned();
        if objects.len() > 1 { return Err("Bytes prefix roles do not identify a unique actual object".into()); }
        let object = scope.as_ref().map(|scope| scope.object);
        registry.next_param_idx = parameters.len();
        let mut public_parameters: BTreeSet<usize> = parameters.iter().map(|parameter| parameter.index).collect();
        public_parameters.extend(metadata_public.iter().copied());
        // Actual caller payload is still secret when supplied by scalar
        // parameters rather than initial-memory UF outputs. A previous loop's
        // key likewise does not become public in a nested proof arena.
        let mut payload_parameters = BTreeSet::new();
        loop_parameter_dependencies(&graph, incoming.writes.iter().filter_map(|event| match event {
            DmaWrite::Byte { value, .. } | DmaWrite::Fill { value, .. } => Some(*value),
            DmaWrite::CorePrefix { domain, .. } | DmaWrite::CoreInductionPrefix { domain, .. } => Some(domain.key),
            DmaWrite::RawVectorXor { key, .. } | DmaWrite::PhysicalVectorXor { key, .. } => Some(*key),
            DmaWrite::Copy { .. } | DmaWrite::InterferenceBarrier { .. } => None,
        }), &mut payload_parameters);
        public_parameters.retain(|index| !payload_parameters.contains(index) || metadata_public.contains(index));
        for (&formal, role) in formal_nodes.iter().zip(&abi.formals) {
            if matches!(role.role, loop_prefix::PrefixFormalRole::Key | loop_prefix::PrefixFormalRole::WideKey) {
                if let super::sem::SemOp::Param { index, .. } = graph.op(formal) { public_parameters.remove(index); }
            }
        }
        if let super::sem::SemOp::Param { index, .. } = graph.op(key) { public_parameters.remove(index); }
        // Payload UF outputs are not public just because they are parameters.
        for (_, _, _, value) in &registry.calls {
            if let super::sem::SemOp::Param { index, .. } = graph.op(*value) {
                if !metadata_public.contains(index) { public_parameters.remove(index); }
            }
        }
        for &observed in &registry.public_observations {
            loop_public_dependencies(&graph, observed, &mut public_parameters);
        }
        let domain = loop_prefix::RawCorePrefixDomain { base, start, end, watched_address, key, object };
        let domain = match scope {
            Some(scope) => loop_prefix::CorePrefixProofDomain::ByteObject { logical: domain, scope },
            None => loop_prefix::CorePrefixProofDomain::Raw(domain),
        };
        let scoped_memory = snapshot.is_some();
        let context = loop_prefix::CoreStepContext { graph, params: parameters,
            domain, actual_arguments: formal_nodes,
            incoming_memory: incoming, registry, authenticated_context: pod, public_parameters };
        let mut lowering = ActualCorePrefixLowering { pod, definitions, primitives, signatures,
            inlinable, abi: abi.clone(),
            terminals: Some(terminals), dependencies, typed_premise,
            incoming_journal_end, incoming_calls_end, scoped_memory };
        let plan = if scoped_memory {
            CoreLoopPlan::ByteObject(loop_prefix::build_byte_object_core_prefix_plan(definition, &abi, &mut lowering, context)?)
        } else {
            CoreLoopPlan::Raw(loop_prefix::build_raw_core_prefix_plan(definition, &abi, &mut lowering, context)?)
        };
        Ok((ActualCoreLoopPlan { plan, snapshot }, abi))
    })();
    stack.remove(definition.id.0.as_str());
    result
}

fn certify_actual_core_prefix(plan: ActualCoreLoopPlan, abi: loop_prefix::CorePrefixAbi)
    -> Result<CoreLoopCertificate, String> {
    use super::{Prover, ProverOutcome};
    let prover = super::bitblast::CdclLratProver::default();
    let mut evidence = Vec::with_capacity(plan.obligations().len());
    for goal in plan.obligations() {
        evidence.push(match prover.prove(goal) {
            ProverOutcome::Proved(evidence) => evidence,
            ProverOutcome::Disproved(model) => return Err(format!("actual loop `{}` disproved: {}", goal.name, model.summary)),
            ProverOutcome::Unknown(reason) => return Err(format!("actual loop `{}` unverified: {reason}", goal.name)),
        });
    }
    let proof = match &plan.plan {
        CoreLoopPlan::Raw(raw) => CoreLoopProof::Raw(raw.certify(&evidence)?),
        CoreLoopPlan::ByteObject(bytes) => CoreLoopProof::ByteObject(bytes.certify(&evidence)?),
    };
    Ok(CoreLoopCertificate { abi, proof, snapshot: plan.snapshot })
}

#[allow(clippy::too_many_arguments)]
fn lower_checked_core_loop_call(g: &mut SemGraph, definition: &FnDef, arguments: &[CoreVal],
    reach: NodeId, memory: &mut DmaMem,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'_>, word_bits: u16,
    registry: &mut UfRegistry) -> Result<Option<CoreVal>, String> {
    use loop_prefix::PrefixFormalRole as R;
    if !pod.has_checked_program() { return Ok(None) }
    if definition.prim.is_some() || definition.ctor.is_some()
        || !actual_core_recursion(&definition.body, &definition.id) {
        return Ok(None);
    }
    if word_bits != 64 { return Err("actual prefix bridge requires its checked 64-bit target".into()); }
    let world = actual_core_loop_incoming(g, memory, registry, pod, definition, arguments, reach)?;
    let (plan, abi) = plan_actual_core_prefix(definition, primitives, definitions, signatures,
        inlinable, pod, &mut HashSet::new(), world)?;
    let certificate = certify_actual_core_prefix(plan, abi)?;
    certificate.validate_snapshot(g, memory)?;
    let mut actual_nodes = Vec::with_capacity(arguments.len());
    for (argument, formal) in arguments.iter().zip(&certificate.abi.formals) {
        let value = if matches!(argument, CoreVal::Natural(_)) {
            require_small_natural(g, registry, argument, reach)?
        } else { core_loop_node(argument)? };
        actual_nodes.push(coerce_bv(g, value, SemTy::Bv(formal.bits))?);
    }
    if actual_nodes.len() != certificate.abi.formals.len() {
        return Err("actual prefix invocation differs from its checked telescope".into());
    }
    let role = |wanted: &R| certificate.abi.formals.iter().position(|formal| &formal.role == wanted)
        .map(|slot| actual_nodes[slot]);
    let key = role(&R::Key).ok_or("actual prefix invocation has no key")?;
    let object = role(&R::Object);
    let (base, start, end) = if let Some(reference) = object {
        let (_, _, data) = byte_fields(g, memory, registry, reference)?;
        let index = certificate.abi.formals.iter().position(|formal| matches!(formal.role, R::Index { .. }))
            .ok_or("actual Bytes prefix has no index")?;
        (data, actual_nodes[index], role(&R::End).ok_or("actual Bytes prefix has no end")?)
    } else if let Some(base) = role(&R::Base) {
        let index = role(&R::Index { signed: false }).ok_or("actual raw prefix has no unsigned index")?;
        (base, index, role(&R::End).ok_or("actual raw prefix has no unsigned end")?)
    } else {
        let pointer = role(&R::Pointer).ok_or("actual raw prefix has no pointer")?;
        let remaining = role(&R::Remaining).ok_or("actual raw prefix has no remaining count")?;
        (pointer, g.bv_const(64, 0), coerce_bv(g, remaining, SemTy::Bv(64))?)
    };
    let mut visiting = HashSet::from([definition.id.0.to_string()]);
    let entry = actual_core_loop_entry_domain(g, definition, arguments, reach, memory, primitives,
        definitions, signatures, inlinable, PodContext { proof_owner: Some(&definition.id),
            proof_site: None, joins: None, ..pod }, &mut visiting, word_bits, registry)?;
    observation_requires(g, registry, reach, entry);
    let domain = loop_prefix::RawCorePrefixDomain { base, start, end, watched_address: base, key, object };
    let previous = g.bv_const(8, 0);
    let application = certificate.proof.instantiate_byte(g, reach, &domain, &actual_nodes, previous)?;
    observation_requires(g, registry, reach, application.required_arguments);
    let span = if registry.physical.enabled {
        let address = g.bv_add(base, start);
        let count = g.bv_sub(end, start);
        Some(certify_physical_span(g, registry, memory, reach, address, count, count,
            application.required_arguments, certificate.proof.binding())?)
    } else { None };
    check_physical_ghost_mutation(registry, base)?;
    certificate.validate_snapshot(g, memory)?;
    memory.writes.push(DmaWrite::CorePrefix { reach, domain, arguments: actual_nodes,
        certificate: certificate.clone(), span });
    if object.is_none() {
        memory.raw_epoch = memory.raw_epoch.checked_add(1).ok_or("raw memory epoch supply exhausted")?;
    }
    registry.core_loop_bindings.insert(certificate.proof.binding().to_owned());
    Ok(Some(CoreVal::Scalar(application.returned)))
}

/// Actual private definitions are checked through the canonical source world.
/// The returned entry/step/exit/frame/progress goals contain the original body
/// and exact already-certified stage dependencies, not an extracted wrapper.
pub fn build_core_loop_prefix_obligations_with_context(source: &CheckedCoreAssertionContext<'_>,
    function: &str) -> Result<Vec<Obligation>, String> {
    let definitions: HashMap<_, _> = source.program().fns.iter().filter(|definition| definition.ctor.is_none())
        .map(|definition| (definition.id.0.to_string(), definition)).collect();
    let definition = *definitions.get(function).ok_or("actual loop definition is absent")?;
    let primitives = collect_program_prim_bodies(source.program());
    let tags = source.program().fns.iter().filter_map(|definition| definition.ctor
        .filter(|(_, arity)| *arity == 0).map(|(tag, _)| (definition.id.0.to_string(), tag as u64))).collect();
    let signatures = HashMap::new();
    let inlinable = HashSet::new();
    let pod = PodContext { layouts: &source.program().value_layouts, ctor_tags: &tags, source: Some(source),
        production: None, invocation: None, proof_site: None,
        proof_owner: Some(&definition.id), joins: None, output: None };
    let (plan, _) = plan_actual_core_prefix(definition, &primitives, &definitions, &signatures,
        &inlinable, pod, &mut HashSet::new(), None)?;
    Ok(plan.obligations().to_vec())
}
