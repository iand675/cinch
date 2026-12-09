// Included in the SAME Core evaluator. Opaque task/scope words grant no byte
// permission. Only an authenticated native Conc operation can create a record.
#[derive(Clone, Debug)]
struct PhysicalRuntimeSite {
    caller: crate::core::GlobalId,
    callee: PhysicalRuntimeCallee,
    address: usize,
}

#[derive(Clone, Debug)]
enum PhysicalRuntimeCallee {
    Definition(crate::core::GlobalId),
    Occurrence(crate::core::ConcOp),
}

// A direct builtin occurrence is reborrowed from the same counted caller; a
// body-shaped lookalike or a copied FnDef is never a runtime/type producer.
fn physical_site_occurrence<'a>(site: &PhysicalRuntimeSite,
    production: &crate::driver::CountedProgramView<'a>)
    -> Result<crate::runtime_abi::CountedPrimitiveOccurrence<'a>, String> {
    let PhysicalRuntimeCallee::Occurrence(operation) = &site.callee else {
        return Err("runtime site is not an actual direct builtin occurrence".into());
    };
    let caller = production.definition(&site.caller)?;
    let expression = physical_find_core_site(&caller.body, site.address)
        .ok_or("runtime site lost its actual borrowed counted expression")?;
    let occurrence = crate::runtime_abi::CountedPrimitiveOccurrence::from_call(
        production, caller, expression)?;
    if occurrence.operation() != *operation {
        return Err("runtime site changed its actual emitted concurrent operation".into());
    }
    Ok(occurrence)
}

fn physical_site_checked_call<'a>(site: &PhysicalRuntimeSite,
    production: &crate::driver::CountedProgramView<'a>)
    -> Result<crate::source_carriers::CheckedPrimitiveCall<'a>, String> {
    let occurrence = physical_site_occurrence(site, production)?;
    let (unit, result) = occurrence.source_result()?;
    let call = occurrence.header().checked_primitive_call(unit, result)?;
    if call.operation() != PrimOp::Conc(occurrence.operation())
        || call.runtime_arity() != occurrence.args().len() {
        return Err("actual checked builtin argument/result row differs from its counted emission".into());
    }
    Ok(call)
}

fn physical_site_parameter_type<'a>(site: &PhysicalRuntimeSite, slot: usize,
    production: &crate::driver::CountedProgramView<'a>) -> Result<&'a Ty, String> {
    match &site.callee {
        PhysicalRuntimeCallee::Definition(identity) => production.parameter_type(identity, slot),
        PhysicalRuntimeCallee::Occurrence(_) => physical_site_checked_call(site, production)?.parameter_type(slot),
    }
}

fn physical_site_result_type<'a>(site: &PhysicalRuntimeSite,
    production: &crate::driver::CountedProgramView<'a>) -> Result<&'a Ty, String> {
    match &site.callee {
        PhysicalRuntimeCallee::Definition(identity) => production.return_type(identity),
        PhysicalRuntimeCallee::Occurrence(_) => physical_site_checked_call(site, production)?.return_type(),
    }
}

fn physical_site_join_layout(site: &PhysicalRuntimeSite,
    production: &crate::driver::CountedProgramView<'_>)
    -> Result<crate::runtime_abi::JoinLayout, String> {
    let abi = crate::runtime_abi::RuntimeAbi::from_counted_program(production)?;
    let layout = match &site.callee {
        PhysicalRuntimeCallee::Definition(identity) => abi.join_layout(production.definition(identity)?)?,
        PhysicalRuntimeCallee::Occurrence(_) => abi.join_occurrence_layout(&physical_site_occurrence(site, production)?)?,
    };
    layout.ok_or_else(|| "actual runtime site is not the canonical JoinN handover emission".into())
}

#[derive(Clone, Debug)]
struct PhysicalTaskScope {
    word: NodeId,
    live: NodeId,
    children: Vec<usize>,
    site: PhysicalRuntimeSite,
    callback: CoreVal,
}

#[derive(crate::StackClone, Debug)]
struct PhysicalTask {
    word: NodeId,
    scope: usize,
    closure: CoreVal,
    site: PhysicalRuntimeSite,
    live: NodeId,
    done: NodeId,
    taken: NodeId,
    joined: NodeId,
    cancel_requested: NodeId,
    cancel_observed: NodeId,
    result: Option<CoreVal>,
    source: Option<PhysicalTaskSource>,
    effect_control: Option<CoreEffectControl>,
}

#[derive(Clone, Debug)]
struct PhysicalTaskSource {
    caller: crate::core::GlobalId,
    local: LocalId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PhysicalNativeAggregateOrigin(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PhysicalNativeAggregateKind { Tuple, Ok }

#[derive(Clone, Debug)]
struct PhysicalNativeAggregate {
    join: usize,
    kind: PhysicalNativeAggregateKind,
    block: usize,
    generation: u64,
    source: Option<PhysicalTaskSource>,
}

#[derive(Clone, Debug)]
struct PhysicalNativeJoin {
    site: PhysicalRuntimeSite,
    width: usize,
    mask: u64,
    tasks: Vec<usize>,
}

#[crate::grows_stack]
fn validate_physical_native_aggregate(registry: &UfRegistry, value: &CoreVal,
    production: &crate::driver::CountedProgramView<'_>) -> Result<(), String> {
    if let CoreVal::Conditional { yes, no, .. } = value {
        validate_physical_native_aggregate(registry, yes, production)?;
        return validate_physical_native_aggregate(registry, no, production);
    }
    let CoreVal::NativeAggregate { origin, tag, fields, block: Some(block) } = value else {
        return Err("native aggregate lacks its actual emitted allocation generation".into());
    };
    let record = registry.physical.native_aggregates.get(origin.0)
        .ok_or("native aggregate has a foreign producer identity")?;
    let join = registry.physical.native_joins.get(record.join)
        .ok_or("native aggregate has no actual join emission")?;
    let caller = production.definition(&join.site.caller)?;
    if physical_find_core_site(&caller.body, join.site.address).is_none() {
        return Err("native aggregate lost its actual counted producing callsite".into());
    }
    let artifact = production.source_header().runtime_artifact()
        .ok_or("native aggregate has no actual selected runtime artifact")?;
    if registry.physical.runtime_archive != Some(*artifact.archive_digest()) {
        return Err("native aggregate belongs to a different runtime archive".into());
    }
    let layout = physical_site_join_layout(&join.site, production)?;
    if layout.width() != join.width || layout.forwards_member_result()
        || join.tasks.len() != join.width {
        return Err("native aggregate differs from its actual multi-join emission width".into());
    }
    let mask_bits = join.width.min(layout.reported_mask_bits());
    let mask_limit = (1u64 << mask_bits) - 1;
    if join.mask & !mask_limit != 0 {
        return Err("native join mask was not reported by its actual member handover".into());
    }
    let (actual_tag, arity) = match record.kind {
        PhysicalNativeAggregateKind::Tuple => (layout.tuple_tag(), join.width),
        PhysicalNativeAggregateKind::Ok => (layout.ok_tag(), 1),
    };
    let actual_tag = usize::try_from(actual_tag).map_err(|_| "native constructor tag exceeds usize")?;
    let allocation = registry.physical.blocks.get(*block)
        .ok_or("native aggregate has a foreign counted block")?;
    if *tag != actual_tag || fields.len() != arity || record.block != *block
        || record.generation != allocation.generation {
        return Err("native aggregate tag, fields or generation differ from its actual producer".into());
    }
    Ok(())
}

fn register_physical_native_aggregate(g: &mut SemGraph, registry: &mut UfRegistry,
    join_index: usize, kind: PhysicalNativeAggregateKind, fields: Vec<CoreVal>,
    reach: NodeId, memory: &DmaMem, production: &crate::driver::CountedProgramView<'_>)
    -> Result<CoreVal, String> {
    let join = registry.physical.native_joins.get(join_index)
        .ok_or("native aggregate has no actual join producer")?;
    let artifact = production.source_header().runtime_artifact()
        .ok_or("native join allocation has no actual selected runtime")?;
    let layout = physical_site_join_layout(&join.site, production)?;
    if layout.width() != join.width || layout.forwards_member_result()
        || fields.len() != match kind {
            PhysicalNativeAggregateKind::Tuple => join.width,
            PhysicalNativeAggregateKind::Ok => 1,
        } {
        return Err("native allocation fields differ from the actual emitter shape".into());
    }
    let mut children = Vec::new();
    for (slot, field) in fields.iter().enumerate() {
        let class = match kind {
            PhysicalNativeAggregateKind::Tuple => layout.tuple_field_class(slot, join.mask)?,
            PhysicalNativeAggregateKind::Ok => layout.ok_field_class(),
        };
        physical_counted_children(g, registry, field, class, reach, &mut children)?;
    }
    let tag = match kind {
        PhysicalNativeAggregateKind::Tuple => layout.tuple_tag(),
        PhysicalNativeAggregateKind::Ok => layout.ok_tag(),
    };
    let tag = usize::try_from(tag).map_err(|_| "native constructor tag exceeds usize")?;
    let origin = physical_origin(format_args!("{:?}",
        (production.profile(), &join.site, join.width, join.mask, kind,
            artifact.archive_digest())));
    for child in &children {
        let live = match child.handle {
            PhysicalCountedHandle::Atomic(index) => registry.physical.atomics.get(index)
                .ok_or("native tuple has a foreign atomic payload")?.retained,
            PhysicalCountedHandle::Block(index) => registry.physical.blocks.get(index)
                .ok_or("native tuple has a foreign block payload")?.live,
        };
        physical_fault(g, registry, child.reach, live);
    }
    let generation = physical_next_generation(registry)?;
    let block = registry.physical.blocks.len();
    let references = g.bv_const(64, 1);
    let shared = g.bool_const(false);
    registry.physical.blocks.push(PhysicalHeapBlock { generation, references, shared,
        live: reach, children, closure_source: None, closure_worker: None, partial_source: None });
    let identity = PhysicalNativeAggregateOrigin(registry.physical.native_aggregates.len());
    registry.physical.native_aggregates.push(PhysicalNativeAggregate {
        join: join_index, kind, block, generation, source: None });
    physical_event(registry, memory, reach, origin, PhysicalEffect::ConstructBlock { generation });
    Ok(CoreVal::NativeAggregate { origin: identity, tag, fields, block: Some(block) })
}

#[crate::grows_stack]
fn checked_physical_native_parameter(registry: &UfRegistry, value: &CoreVal,
    expected: &Ty, production: &crate::driver::CountedProgramView<'_>)
    -> Result<bool, String> {
    if let CoreVal::Conditional { yes, no, .. } = value {
        return Ok(checked_physical_native_parameter(registry, yes, expected, production)?
            && checked_physical_native_parameter(registry, no, expected, production)?);
    }
    let CoreVal::NativeAggregate { origin, .. } = value else { return Ok(false) };
    validate_physical_native_aggregate(registry, value, production)?;
    let record = &registry.physical.native_aggregates[origin.0];
    let join = &registry.physical.native_joins[record.join];
    let unifier = production.source_header().unifier();
    let expected = unifier.zonk(expected);
    if let Some(source) = &record.source {
        let actual = unifier.zonk(production.local_type(&source.caller, source.local)?);
        if actual != expected { return Ok(false); }
    }
    // The result/tuple role comes from the actual checked JoinN declaration,
    // not the emitted tag, a fabricated constructor or a nominal class.
    let formal = unifier.zonk(physical_site_result_type(&join.site, production)?);
    let Ty::Adt(formal_head, formal_args) = &formal else {
        return Err("native join has no actual checked Result return projection".into());
    };
    let [_, Ty::Tuple(formal_fields)] = formal_args.as_slice() else {
        return Err("native multi-join lacks its actual checked tuple result projection".into());
    };
    if formal_fields.len() != join.width {
        return Err("native join tuple projection differs from its actual runtime width".into());
    }
    let (tuple, error) = match record.kind {
        PhysicalNativeAggregateKind::Tuple => (&expected, None),
        PhysicalNativeAggregateKind::Ok => {
            let Ty::Adt(head, arguments) = &expected else { return Ok(false) };
            let [error, tuple] = arguments.as_slice() else { return Ok(false) };
            if head != formal_head { return Ok(false); }
            (tuple, Some(error))
        }
    };
    let Ty::Tuple(fields) = tuple else { return Ok(false) };
    if fields.len() != join.tasks.len() { return Ok(false); }
    for (index, expected) in join.tasks.iter().zip(fields) {
        let task = registry.physical.tasks.get(*index)
            .ok_or("native result has a foreign task publication generation")?;
        let callback = physical_site_callback_type(registry, &task.closure, &task.site, production)?;
        let (_, returned) = physical_callback_arrow(&callback)?;
        let Ty::Adt(head, arguments) = returned else {
            return Err("native result task lost its actual checked Result callback arrow".into());
        };
        let [actual_error, actual_payload] = arguments.as_slice() else {
            return Err("native task callback lost its checked Result type arguments".into());
        };
        if head != formal_head || actual_payload != expected
            || error.is_some_and(|expected| actual_error != expected) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn check_physical_task_byte_observation(registry: &UfRegistry) -> Result<(), String> {
    if registry.physical.active_task.is_some() {
        return Err("task byte observation lacks its actual concurrent immutable/owned-loan frame".into());
    }
    Ok(())
}

#[crate::grows_stack]
fn physical_task_reach_covered(g: &SemGraph, reach: NodeId, completed: NodeId) -> bool {
    use super::sem::SemOp;
    if reach == completed || matches!(g.op(completed), SemOp::BoolConst(true))
        || matches!(g.op(reach), SemOp::BoolConst(false)) {
        return true;
    }
    match (g.op(reach), g.op(completed)) {
        (SemOp::Not(a), SemOp::Not(b)) if a == b => true,
        (_, SemOp::Or(a, b)) if matches!(g.op(*a), SemOp::Not(n) if n == b)
            || matches!(g.op(*b), SemOp::Not(n) if n == a) => true,
        (SemOp::And(a, b), SemOp::And(c, d)) =>
            (physical_task_reach_covered(g, *a, *c) && physical_task_reach_covered(g, *b, *d))
                || (physical_task_reach_covered(g, *a, *d) && physical_task_reach_covered(g, *b, *c)),
        (SemOp::And(a, b), _) =>
            physical_task_reach_covered(g, *a, completed)
                || physical_task_reach_covered(g, *b, completed),
        (SemOp::Or(a, b), _) =>
            physical_task_reach_covered(g, *a, completed)
                && physical_task_reach_covered(g, *b, completed),
        (_, SemOp::Or(a, b)) =>
            physical_task_reach_covered(g, reach, *a)
                || physical_task_reach_covered(g, reach, *b),
        _ => false,
    }
}

#[crate::grows_stack]
fn bind_physical_task_type(registry: &mut UfRegistry, value: &CoreVal,
    local: LocalId, pod: PodContext<'_>) -> Result<(), String> {
    if !registry.physical.enabled { return Ok(()); }
    let production = pod.production.ok_or("actual task binder has no counted view")?;
    let caller = pod.proof_owner.ok_or("actual task binder has no caller")?;
    match value {
        CoreVal::Conditional { yes, no, .. } => {
            bind_physical_task_type(registry, yes, local, pod)?;
            bind_physical_task_type(registry, no, local, pod)
        }
        CoreVal::NativeAggregate { origin, .. } => {
            validate_physical_native_aggregate(registry, value, production)?;
            let unifier = production.source_header().unifier();
            let declared = production.local_type(caller, local).map(|ty| unifier.zonk(ty));
            let concrete_binder = declared.as_ref()
                .is_ok_and(|ty| !matches!(ty, Ty::Param(_) | Ty::Meta(_)));
            let actual = if concrete_binder {
                declared?
            } else {
                // A formal/Meta judgement or an unprojected counted alias is
                // not concrete type authority. Only this activation's existing
                // checked output and its exact result transport can provide it.
                let callee = production.definition(caller)?;
                let returned = production.return_type(caller).map(|ty| unifier.zonk(ty));
                let same_result_parameter = match (&declared, &returned) {
                    (Ok(ty @ Ty::Param(_)), Ok(result)) => ty == result,
                    _ => false,
                };
                if !same_result_parameter && !actual_core_returns_local(production, callee, local) {
                    return Err(format!("generic native result binder lacks its exact output projection: {} local {} has {declared:?}, return {returned:?}",
                        caller.0, local.0));
                }
                let output = pod.output.ok_or_else(|| format!(
                    "generic native result {} local {} has no checked activation output; actual caller/site {:?}",
                    caller.0, local.0, pod.invocation.map(|call|
                        (&call.caller.id, call.site))))?
                    .for_owner(callee)?;
                let actual = unifier.zonk(output.ty);
                if matches!(actual, Ty::Param(_) | Ty::Meta(_)) {
                    return Err("actual activation output Gamma is still generic".into());
                }
                use std::fmt::Write as _;
                let mut identity = AuthorityHash(Sha256::new());
                write!(identity, "checked-native-output-binding@1\0{:?}\0{:?}\0{:?}\0{:?}\0",
                    output.authority, caller, local, actual).expect("infallible output binding writer");
                registry.ordinary_call_bindings.insert(identity.0.finalize().into());
                actual
            };
            if !checked_physical_native_parameter(registry, value, &actual, production)? {
                return Err(format!("native task result differs from its actual checked output binder: {} local {} expects {actual:?}",
                    caller.0, local.0));
            }
            let record = &mut registry.physical.native_aggregates[origin.0];
            // Keep the genuine producer/custody and defer source stamping until
            // a concrete actual binder. Never save a formal Param as authority.
            if concrete_binder && record.source.is_none() {
                record.source = Some(PhysicalTaskSource { caller: caller.clone(), local });
            }
            Ok(())
        }
        CoreVal::PhysicalTask(index) => {
            let actual = production.definition(caller)?;
            let ty = production.source_header().unifier()
                .zonk(production.local_type(caller, local)?);
            let task = registry.physical.tasks.get(*index)
                .ok_or("actual task binder has a foreign publication generation")?;
            if let Some(previous) = &task.source {
                let previous_ty = production.source_header().unifier()
                    .zonk(production.local_type(&previous.caller, previous.local)?);
                if previous_ty != ty {
                    return Err(format!("actual task alias changes its checked type at {} local {}",
                        actual.id.0, local.0));
                }
            } else {
                registry.physical.tasks[*index].source =
                    Some(PhysicalTaskSource { caller: caller.clone(), local });
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

#[crate::grows_stack]
fn validate_physical_task_parameter(registry: &UfRegistry, value: &CoreVal,
    expected: &Ty, production: &crate::driver::CountedProgramView<'_>)
    -> Result<bool, String> {
    let expected = production.source_header().unifier().zonk(expected);
    match value {
        CoreVal::Conditional { yes, no, .. } => {
            let yes = validate_physical_task_parameter(registry, yes, &expected, production)?;
            let no = validate_physical_task_parameter(registry, no, &expected, production)?;
            Ok(yes && no)
        }
        CoreVal::PhysicalTask(index) => {
            let task = registry.physical.tasks.get(*index)
                .ok_or("task argument has a foreign publication generation")?;
            let source = task.source.as_ref()
                .ok_or("task argument lacks its actual produced checked result binder")?;
            let actual = production.source_header().unifier()
                .zonk(production.local_type(&source.caller, source.local)?);
            Ok(actual == expected)
        }
        CoreVal::PhysicalScope(index) => {
            let scope = registry.physical.task_scopes.get(*index)
                .ok_or("scope argument has a foreign runtime producer")?;
            let callback = physical_site_callback_type(registry, &scope.callback, &scope.site, production)?;
            let (domain, _) = physical_callback_arrow(&callback)?;
            Ok(*domain == expected)
        }
        _ => Ok(false),
    }
}

#[crate::grows_stack]
fn physical_find_core_site<'a>(expression: &'a Core, address: usize) -> Option<&'a Core> {
    if expression as *const Core as usize == address { return Some(expression); }
    let find = |child: &'a Core| physical_find_core_site(child, address);
    match expression {
        Core::App(head, arguments) => find(head).or_else(|| arguments.iter().find_map(find)),
        Core::Let(_, _, value, body) | Core::Join { body: value, rest: body, .. } =>
            find(value).or_else(|| find(body)),
        Core::If(test, yes, no) => find(test).or_else(|| find(&yes.body)).or_else(|| find(&no.body)),
        Core::Case { scrut, alts } => find(scrut).or_else(|| alts.iter().find_map(|alt| find(&alt.body))),
        Core::Lam { env, .. } | Core::InstDict(_, env, _)
        | Core::Reuse { args: env, .. } | Core::DeclsQuote { holes: env, .. } => env.iter().find_map(find),
        Core::Jump { args: env, .. } => env.iter().find_map(find),
        Core::DictProj(child, ..) | Core::Proj(child, _) | Core::Demand(child, _)
        | Core::LazyInit(_, child) | Core::BoxInit(_, child, _) | Core::BoxGet(child, _)
        | Core::BoxClear(child, _) | Core::RefSet(_, child, _) | Core::Dup(_, _, child)
        | Core::Drop(_, _, child) => find(child),
        Core::Release(rel) => { let child = &rel.body; find(child) },
        Core::Quote { holes, body, .. } => holes.iter().find_map(find)
            .or_else(|| body.as_deref().and_then(find)),
        _ => None,
    }
}

fn record_physical_runtime_site(_registry: &mut UfRegistry,
    production: &crate::driver::CountedProgramView<'_>, caller: &FnDef, site: &Core,
    callee: &FnDef) -> Result<PhysicalRuntimeSite, String> {
    if !std::ptr::eq(production.definition(&caller.id)?, caller)
        || !std::ptr::eq(production.definition(&callee.id)?, callee)
        || !matches!(site, Core::App(..) | Core::Global(..))
        || physical_find_core_site(&caller.body, site as *const Core as usize).is_none() {
        return Err("native runtime callsite is not in its actual borrowed counted caller".into());
    }
    Ok(PhysicalRuntimeSite { caller: caller.id.clone(), callee: PhysicalRuntimeCallee::Definition(callee.id.clone()),
        address: site as *const Core as usize })
}

#[crate::grows_stack]
fn physical_callback_type(registry: &UfRegistry, closure: &CoreVal,
    production: &crate::driver::CountedProgramView<'_>) -> Result<Ty, String> {
    let ty = match closure {
        CoreVal::Conditional { yes, no, .. } => {
            let yes = physical_callback_type(registry, yes, production)?;
            let no = physical_callback_type(registry, no, production)?;
            if yes != no {
                return Err("conditional callback targets lack one actual checked arrow type".into());
            }
            return Ok(yes);
        }
        CoreVal::BoundFunction { block: Some(block), .. } => {
            if let Some(ty) = physical_partial_closure_type(registry, *block, production)? {
                ty
            } else {
                let allocation = registry.physical.blocks.get(*block)
                    .ok_or("task callback has a foreign closure allocation")?;
                let worker = allocation.closure_worker.as_ref()
                    .ok_or("actual callback allocation has no borrowed worker identity")?;
                let original = production.original_unit(worker)?;
                if let Ok(ty) = production.source_header().checked_closure_type(original) {
                    ty
                } else {
                    let origin = allocation.closure_source.as_ref().ok_or_else(||
                        format!("task callback allocation {} has neither an actual checked lambda nor a mapped application binder", allocation.generation))?;
                    production.local_type(&origin.caller, origin.local)?
                }
            }
        }
        CoreVal::Function(name) => {
            let worker = crate::core::GlobalId(name.clone().into());
            let original = production.original_unit(&worker)?;
            match production.source_header().checked_closure_type(original) {
                Ok(ty) => ty,
                Err(_) => &production.scheme(&worker)
                    .map_err(|error| format!("actual callback {name}: {error}"))?.ty,
            }
        }
        _ => return Err("runtime callback lacks its actual closure producer and checked binder type".into()),
    };
    Ok(production.source_header().unifier().zonk(ty))
}

fn physical_site_callback_type(registry: &UfRegistry, closure: &CoreVal,
    site: &PhysicalRuntimeSite, production: &crate::driver::CountedProgramView<'_>)
    -> Result<Ty, String> {
    let actual = physical_callback_type(registry, closure, production)?;
    let expected = production.source_header().unifier()
        .zonk(physical_site_parameter_type(site, 1, production)?);
    if actual != expected {
        return Err(format!("actual closure creator/capture type differs from its checked caller argument: {actual:?} vs {expected:?}"));
    }
    Ok(actual)
}

fn physical_callback_arrow(ty: &Ty) -> Result<(&Ty, &Ty), String> {
    static UNIT_TY: Ty = Ty::Unit;
    match ty {
        Ty::Fun(domain, _, _, result) => Ok((domain, result)),
        Ty::Thunk { inner, .. } => Ok((&UNIT_TY, inner)),
        // A dependent or qualified callback needs its actual instantiated
        // application projection. Peeling away those binders is not a proof.
        _ => Err(format!("actual callback needs its instantiated arrow projection: {ty:?}")),
    }
}

#[crate::grows_stack]
fn physical_result_value(registry: &UfRegistry, value: &CoreVal, expected: &Ty,
    production: &crate::driver::CountedProgramView<'_>) -> Result<(), String> {
    match value {
        CoreVal::Conditional { yes, no, .. } => {
            physical_result_value(registry, yes, expected, production)?;
            physical_result_value(registry, no, expected, production)
        }
        CoreVal::NativeAggregate { .. } => {
            if checked_physical_native_parameter(registry, value, expected, production)? {
                Ok(())
            } else {
                Err("native task result differs from its actual checked callback result".into())
            }
        }
        CoreVal::Aggregate { constructor, tag, fields, block: Some(_), .. }
            if *tag <= 1 && fields.len() == 1 => {
            let constructor = production.constructor(constructor)?;
            let mut result = &constructor.scheme().ty;
            while let Ty::Fun(_, _, _, next) | Ty::Pi { cod: next, .. } = result { result = next; }
            let result = production.source_header().unifier().zonk(result);
            match (&result, expected) {
                (Ty::Adt(actual, actual_args), Ty::Adt(required, required_args))
                    if actual == required && actual_args.len() == required_args.len() => Ok(()),
                _ => Err(format!("actual task Result constructor differs from its checked callback result: {result:?} vs {expected:?}")),
            }
        }
        _ => Err("native task result lacks the actual checked boxed Result constructor/custody".into()),
    }
}

#[allow(clippy::too_many_arguments)]
#[crate::grows_stack]
fn physical_apply_callback(g: &mut SemGraph, closure: &CoreVal, argument: CoreVal,
    output_type: &Ty, site: &PhysicalRuntimeSite, reach: NodeId, dma: &mut DmaMem,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'_>, visiting: &mut HashSet<String>,
    word_bits: u16, registry: &mut UfRegistry) -> Result<CoreVal, String> {
    let production = pod.production.ok_or("actual runtime callback has no production view")?;
    if let CoreVal::Conditional { condition, yes, no } = closure {
        let yes_reach = g.and(reach, *condition);
        let inverse = g.not(*condition);
        let no_reach = g.and(reach, inverse);
        let yes = physical_apply_callback(g, yes, argument.clone(), output_type, site, yes_reach, dma,
            primitives, definitions, signatures, inlinable, pod, visiting, word_bits, registry)?;
        let no = physical_apply_callback(g, no, argument, output_type, site, no_reach, dma,
            primitives, definitions, signatures, inlinable, pod, visiting, word_bits, registry)?;
        return ite_core_val(g, *condition, yes, no, registry);
    }
    let (name, captures) = match closure {
        CoreVal::Function(name) => (name, &[][..]),
        CoreVal::BoundFunction { name, captured, .. } => (name, captured.as_slice()),
        _ => return Err("native runtime callback is not an actual resolved closure".into()),
    };
    let worker = production.definition(&crate::core::GlobalId(name.clone().into()))?;
    let constructor = worker.ctor.is_some()
        || matches!(worker.prim.as_ref(), Some(PrimOp::Value(ValOp::Construct { .. })));
    if !constructor && (worker.prim.is_some() || worker.meta.prim_body) {
        return Err(format!("runtime callback {} needs its actual primitive apply-body projection", worker.id.0));
    }
    let mut expanded = Vec::with_capacity(captures.len() + 1);
    expanded.extend_from_slice(captures);
    expanded.push(argument);
    let caller = production.definition(&site.caller)?;
    let expression = physical_find_core_site(&caller.body, site.address)
        .ok_or("runtime callback lost its actual producing callsite")?;
    record_physical_protocol_invocation(g, registry, production, caller, expression,
        worker, &expanded, reach, true, dma)?;
    if visiting.contains(worker.id.0.as_str()) {
        return Err(format!("actual runtime callback {} needs its recursive invocation-domain proof", worker.id.0));
    }
    if !constructor {
        require_normal_source_activation(g, registry, reach)?;
    }
    let ownership = begin_physical_closure_call(g, registry, closure, worker, &expanded,
        reach, production, dma)?;
    let frame = enter_physical_callback(g, registry, &worker.id, reach, &expanded)?;
    visiting.insert(worker.id.0.to_string());
    let environment = expanded.iter().enumerate()
        .map(|(slot, value)| (LocalId(slot), value.clone())).collect();
    let callback_pod = PodContext { proof_owner: Some(&worker.id), proof_site: None,
        joins: None, invocation: Some(CoreInvocation { caller, site: expression, callback: true, partial_application: None }), ..pod };
    let callback_pod = PodContext { output: Some(CoreOutputContext::checked(worker,
        output_type, caller, Some(expression), crate::codegen::emitted_call_result(caller, expression)?, None)),
        ..callback_pod };
    let result = if constructor {
        lower_physical_constructor(g, registry, worker, &expanded, reach, dma, callback_pod)
    } else {
        lower_core_val_ext(g, &worker.body, &environment, reach, dma,
            primitives, definitions, signatures, inlinable, callback_pod, visiting, word_bits,
            registry, false)
    };
    visiting.remove(worker.id.0.as_str());
    match result {
        Ok(result) => {
            if let Err(error) = finish_physical_closure_call(g, registry, ownership,
                &expanded, reach, production, dma) {
                abort_physical_frame(registry, frame)?;
                return Err(error);
            }
            exit_physical_frame(g, registry, frame, reach, &result)?;
            Ok(result)
        }
        Err(error) => { abort_physical_frame(registry, frame)?; Err(error) }
    }
}

#[allow(clippy::too_many_arguments)]
fn physical_finish_task(g: &mut SemGraph, index: usize, reach: NodeId, dma: &mut DmaMem,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'_>, visiting: &mut HashSet<String>,
    word_bits: u16, registry: &mut UfRegistry) -> Result<CoreVal, String> {
    let task = registry.physical.tasks.get(index).ok_or("foreign task execution record")?.clone();
    if physical_task_reach_covered(g, reach, task.done)
        || physical_task_reach_covered(g, task.live, task.done) {
        return task.result.ok_or("completed task lost its actual result custody".into());
    }
    let not_done = g.not(task.done);
    let active = g.and(reach, task.live);
    let active = g.and(active, not_done);
    if matches!(g.op(active), super::sem::SemOp::BoolConst(false)) {
        return task.result.ok_or("completed task has no actual result custody".into());
    }
    let production = pod.production.ok_or("task execution has no actual production view")?;
    let callback_ty = physical_site_callback_type(registry, &task.closure, &task.site, production)?;
    let (_, returned_ty) = physical_callback_arrow(&callback_ty)?;
    let memory_cursor = (dma.writes.len(), dma.objects.len(), dma.raw_epoch);
    if physical_task_has_bytes(&task.closure) {
        return Err(format!("actual task callback {} site {} has captured Bytes without a concurrent immutable/owned-loan domain",
            task.site.caller.0, task.site.address));
    }
    let previous_actor = registry.physical.active_task.replace(index);
    // The scheduler installs this fiber's own saved state, never the parent's.
    // Fresh idle is recorded only by the authenticated Spawn producer below.
    let previous_effect_control = registry.effect_control.take();
    registry.effect_control = task.effect_control;
    let suspended_pins: Vec<_> = registry.physical.atomics.iter().map(|cell| cell.held).collect();
    let zero = g.bv_const(64, 0);
    for cell in &mut registry.physical.atomics { cell.held = zero; }
    let floor = registry.physical.events.len();
    let unit = CoreVal::Scalar(g.bv_const(word_bits, 0));
    let result = physical_apply_callback(g, &task.closure, unit, returned_ty, &task.site, active, dma,
        primitives, definitions, signatures, inlinable, pod, visiting, word_bits, registry);
    let result = result.and_then(|result| {
        check_physical_task_ack(g, registry, active)?;
        physical_result_value(registry, &result, returned_ty, production)?;
        if memory_cursor != (dma.writes.len(), dma.objects.len(), dma.raw_epoch) {
            return Err(format!("actual task callback {} site {} changes the shared byte/metadata journal; needs real framed concurrent writer closure",
                task.site.caller.0, task.site.address));
        }
        // This is a genuine commuting-effect case, not a sequential schedule
        // presented as universal concurrency. Any shared/raw observation needs
        // the independently proved all-entry/mutable-memory domain first.
        for event in &registry.physical.events[floor..] {
            if !matches!(event.effect, PhysicalEffect::ConstructBlock { .. }
                | PhysicalEffect::ConstructClosure { .. } | PhysicalEffect::ReferenceCount { .. }
                | PhysicalEffect::ReleaseBlock { .. } | PhysicalEffect::ApplyTransfer { .. }
                | PhysicalEffect::MarkShared { .. } | PhysicalEffect::TaskRuntime { .. }) {
                return Err(format!("actual task callback {} site {} has a noncommuting event {:?}; missing all-entry/shared-memory domain closure",
                    task.site.caller.0, task.site.address, event.effect));
            }
        }
        Ok(result)
    });
    registry.physical.tasks[index].effect_control = registry.effect_control.take();
    registry.effect_control = previous_effect_control;
    registry.physical.active_task = previous_actor;
    for (cell, held) in registry.physical.atomics.iter_mut().zip(suspended_pins) { cell.held = held; }
    let result = result?;
    let value = match task.result {
        Some(previous) => CoreVal::Conditional { condition: active, yes: Box::new(result), no: Box::new(previous) },
        None => result,
    };
    registry.physical.tasks[index].result = Some(value.clone());
    registry.physical.tasks[index].done = g.or(task.done, active);
    physical_event(registry, dma, active, "actual Scope.finish after callback cleanup".into(),
        PhysicalEffect::TaskRuntime { operation: crate::core::ConcOp::Spawn,
            site: task.site, word: task.word, acknowledgement: true });
    Ok(value)
}

#[allow(clippy::too_many_arguments)]
fn lower_physical_concurrent_call(g: &mut SemGraph, definition: &FnDef, arguments: &[CoreVal],
    reach: NodeId, dma: &mut DmaMem,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'_>, visiting: &mut HashSet<String>,
    word_bits: u16, registry: &mut UfRegistry) -> Result<Option<CoreVal>, String> {
    if !registry.physical.enabled { return Ok(None); }
    let production = pod.production.ok_or("physical task operation has no actual production view")?;
    let artifact = production.source_header().runtime_artifact()
        .ok_or("physical task operation has no authenticated selected runtime")?;
    let abi = crate::runtime_abi::RuntimeAbi::from_selected_runtime(production.profile(), artifact)?;
    let Some(operation) = abi.concurrent_operation(definition)? else { return Ok(None) };
    if !std::ptr::eq(production.definition(&definition.id)?, definition)
        || arguments.len() != definition.arity() {
        return Err("actual task operation does not borrow its counted definition/arguments".into());
    }
    let original = production.original_unit(&definition.id)?;
    let declaration = production.source_header().declarations()
        .find(|declaration| declaration.identity() == *original)
        .ok_or("actual task operation has no checked original primitive declaration")?;
    if declaration.primitive() != Some(PrimOp::Conc(operation)) {
        return Err("actual task role differs from its checked original primitive".into());
    }
    let invocation = pod.invocation.ok_or("actual task operation has no producing invocation site")?;
    let site = record_physical_runtime_site(registry, production, invocation.caller, invocation.site, definition)?;
    lower_physical_task_operation(g, operation, site, arguments, reach, dma,
        primitives, definitions, signatures, inlinable, pod, visiting, word_bits, registry)
}

#[allow(clippy::too_many_arguments)]
fn lower_physical_concurrent_occurrence(g: &mut SemGraph,
    occurrence: &crate::runtime_abi::CountedPrimitiveOccurrence<'_>, arguments: &[CoreVal],
    reach: NodeId, dma: &mut DmaMem,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'_>, visiting: &mut HashSet<String>,
    word_bits: u16, registry: &mut UfRegistry) -> Result<Option<CoreVal>, String> {
    if !registry.physical.enabled { return Ok(None); }
    let production = pod.production.ok_or("actual builtin task operation has no counted view")?;
    if !std::ptr::eq(production.program(), occurrence.program())
        || !std::ptr::eq(production.profile(), occurrence.profile())
        || !std::ptr::eq(production.source_header(), occurrence.header())
        || arguments.len() != occurrence.args().len() {
        return Err("actual task occurrence belongs to a different checked/counted world".into());
    }
    let abi = crate::runtime_abi::RuntimeAbi::from_counted_program(production)?;
    let operation = abi.concurrent_occurrence(occurrence)?
        .ok_or("actual builtin task occurrence lost its emitted runtime role")?;
    let site = PhysicalRuntimeSite { caller: occurrence.caller().id.clone(),
        callee: PhysicalRuntimeCallee::Occurrence(operation),
        address: occurrence.site() as *const Core as usize };
    physical_site_checked_call(&site, production)?;
    lower_physical_task_operation(g, operation, site, arguments, reach, dma,
        primitives, definitions, signatures, inlinable, pod, visiting, word_bits, registry)
}

#[allow(clippy::too_many_arguments)]
#[crate::grows_stack]
fn lower_physical_task_operation(g: &mut SemGraph, operation: crate::core::ConcOp,
    site: PhysicalRuntimeSite, arguments: &[CoreVal], reach: NodeId, dma: &mut DmaMem,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'_>, visiting: &mut HashSet<String>,
    word_bits: u16, registry: &mut UfRegistry) -> Result<Option<CoreVal>, String> {
    let production = pod.production.ok_or("physical task operation has no actual production view")?;
    physical_runtime_authority(pod.source, Some(production), registry)?;
    if let Some((slot, condition, yes, no)) = arguments.iter().enumerate()
        .find_map(|(slot, argument)| match argument {
            CoreVal::Conditional { condition, yes, no } => Some((slot, *condition, yes, no)),
            _ => None,
        }) {
        let mut branch = arguments.to_vec();
        branch[slot] = (**yes).clone();
        let yes_reach = g.and(reach, condition);
        let yes = lower_physical_task_operation(g, operation, site.clone(), &branch, yes_reach, dma,
            primitives, definitions, signatures, inlinable, pod, visiting, word_bits, registry)?
            .ok_or("actual conditional task operation lost its runtime producer")?;
        branch[slot] = (**no).clone();
        let inverse = g.not(condition);
        let no_reach = g.and(reach, inverse);
        let no = lower_physical_task_operation(g, operation, site.clone(), &branch, no_reach, dma,
            primitives, definitions, signatures, inlinable, pod, visiting, word_bits, registry)?
            .ok_or("actual conditional task operation lost its runtime producer")?;
        return Ok(Some(ite_core_val(g, condition, yes, no, registry)?));
    }
    use crate::core::ConcOp;
    match operation {
        ConcOp::WithScope => {
            let callback_ty = physical_site_callback_type(registry, &arguments[0], &site, production)?;
            let (_, output_type) = physical_callback_arrow(&callback_ty)?;
            let word = physical_fresh(g, registry, "actual_scope_open", SemTy::Bv(64));
            let scope = registry.physical.task_scopes.len();
            registry.physical.task_scopes.push(PhysicalTaskScope { word, live: reach,
                children: Vec::new(), site: site.clone(), callback: arguments[0].clone() });
            let returned = physical_apply_callback(g, &arguments[0], CoreVal::PhysicalScope(scope), output_type, &site,
                reach, dma, primitives, definitions, signatures, inlinable, pod, visiting, word_bits, registry)?;
            let mut child = 0;
            while child < registry.physical.task_scopes[scope].children.len() {
                let index = registry.physical.task_scopes[scope].children[child];
                let cleanup = g.and(reach, registry.physical.tasks[index].live);
                if physical_task_reach_covered(g, cleanup, registry.physical.tasks[index].taken) {
                    child += 1;
                    continue;
                }
                if matches!(g.op(cleanup), super::sem::SemOp::BoolConst(false)) {
                    child += 1;
                    continue;
                }
                let cancel = registry.physical.tasks[index].cancel_requested;
                let unfinished = g.not(registry.physical.tasks[index].done);
                let request = g.and(cleanup, unfinished);
                registry.physical.tasks[index].cancel_requested = g.or(cancel, request);
                let value = physical_finish_task(g, index, cleanup, dma, primitives, definitions,
                    signatures, inlinable, pod, visiting, word_bits, registry)?;
                let not_taken = g.not(registry.physical.tasks[index].taken);
                let discard = g.and(cleanup, not_taken);
                physical_rc_step(g, registry, &value, Class::Obj, false, discard, production, dma)?;
                registry.physical.tasks[index].taken = g.or(registry.physical.tasks[index].taken, cleanup);
                child += 1;
            }
            let not_reach = g.not(reach);
            registry.physical.task_scopes[scope].live = g.and(registry.physical.task_scopes[scope].live, not_reach);
            physical_event(registry, dma, reach, "actual scope close after every cleanup acknowledgement".into(),
                PhysicalEffect::TaskRuntime { operation, site, word, acknowledgement: true });
            Ok(Some(returned))
        }
        ConcOp::Spawn => {
            let CoreVal::PhysicalScope(scope) = &arguments[0] else {
                return Err("actual spawn scope lacks its runtime producer/custody".into());
            };
            let scope = *scope;
            let live = registry.physical.task_scopes.get(scope)
                .ok_or("actual spawn scope has a foreign generation")?.live;
            physical_fault(g, registry, reach, live);
            let callback_ty = physical_site_callback_type(registry, &arguments[1], &site, production)?;
            let (domain, returned) = physical_callback_arrow(&callback_ty)?;
            if domain != &Ty::Unit || !matches!(returned, Ty::Adt(_, arguments) if arguments.len() == 2) {
                return Err(format!("actual spawn callback lacks its checked Unit -> Result arrow: {callback_ty:?}"));
            }
            mark_physical_task_closure(g, registry, &arguments[1], reach, production, dma)?;
            let word = physical_fresh(g, registry, "actual_task_spawn", SemTy::Bv(64));
            let index = registry.physical.tasks.len();
            let no = g.bool_const(false);
            registry.physical.tasks.push(PhysicalTask { word, scope, closure: arguments[1].clone(),
                site: site.clone(), live: reach, done: no, taken: no, joined: no,
                cancel_requested: no, cancel_observed: no, result: None, source: None,
                // The selected native fiber::new initializes its OWN IDLE
                // EffectState. WithScope never supplies this transition.
                effect_control: Some(CoreEffectControl { yielding: no }) });
            registry.physical.task_scopes[scope].children.push(index);
            physical_event(registry, dma, reach, "actual native task publication after mark".into(),
                PhysicalEffect::TaskRuntime { operation, site, word, acknowledgement: false });
            Ok(Some(CoreVal::PhysicalTask(index)))
        }
        ConcOp::JoinN(_) => {
            let layout = physical_site_join_layout(&site, production)?;
            lower_physical_join(g, registry, &site, layout, arguments, reach, dma,
                primitives, definitions, signatures, inlinable, pod, visiting, word_bits).map(Some)
        }
        ConcOp::PollCancel | ConcOp::IoSleep => {
            let observed = if let Some(index) = registry.physical.active_task {
                let choice = physical_fresh(g, registry, "actual_cooperative_cancel_observation", SemTy::Bool);
                let task = &mut registry.physical.tasks[index];
                let now = g.and(task.cancel_requested, choice);
                let now = g.and(reach, now);
                task.cancel_observed = g.or(task.cancel_observed, now);
                task.cancel_observed
            } else { g.bool_const(false) };
            let word = if operation == ConcOp::PollCancel {
                let yes = g.bv_const(word_bits, 1);
                let no = g.bv_const(word_bits, 0);
                g.ite(observed, yes, no)
            } else { g.bv_const(word_bits, 0) };
            physical_event(registry, dma, reach, "actual native cooperative cancellation observation".into(),
                PhysicalEffect::TaskRuntime { operation, site, word, acknowledgement: false });
            Ok(Some(CoreVal::Scalar(word)))
        }
        _ => Err("native task descriptor admitted an operation without semantics".into()),
    }
}

#[crate::grows_stack]
fn physical_task_has_bytes(value: &CoreVal) -> bool {
    match value {
        CoreVal::Bytes(_) => true,
        CoreVal::Aggregate { fields, .. } | CoreVal::NativeAggregate { fields, .. } =>
            fields.iter().any(physical_task_has_bytes),
        CoreVal::BoundFunction { captured, .. } =>
            captured.iter().any(physical_task_has_bytes),
        CoreVal::Dictionary { arguments, .. } =>
            arguments.iter().any(physical_task_has_bytes),
        CoreVal::Conditional { yes, no, .. } =>
            physical_task_has_bytes(yes) || physical_task_has_bytes(no),
        _ => false,
    }
}

fn physical_result_payload<'a>(registry: &UfRegistry, value: &'a CoreVal,
    production: &crate::driver::CountedProgramView<'_>)
    -> Result<(usize, &'a CoreVal, Class), String> {
    match value {
        CoreVal::Aggregate { constructor, tag, fields, block: Some(_), .. }
            if fields.len() == 1 => {
            let actual = production.definition(constructor)?;
            if actual.ctor != Some((*tag, 1)) || actual.repr.params.len() != 1
                || actual.repr.params[0].is_param() {
                return Err("task handover lost its actual checked Result payload map".into());
            }
            Ok((*tag, &fields[0], actual.repr.params[0]))
        }
        CoreVal::NativeAggregate { origin, tag, fields, .. } => {
            validate_physical_native_aggregate(registry, value, production)?;
            let record = &registry.physical.native_aggregates[origin.0];
            if record.kind != PhysicalNativeAggregateKind::Ok {
                return Err("task handover received a tuple instead of its actual Result".into());
            }
            let join = &registry.physical.native_joins[record.join];
            let layout = physical_site_join_layout(&join.site, production)?;
            Ok((*tag, &fields[0], layout.ok_field_class()))
        }
        _ => Err("task handover lacks an actual boxed Result generation and field map".into()),
    }
}

#[crate::grows_stack]
fn physical_result_alternatives<'a>(g: &mut SemGraph, value: &'a CoreVal,
    reach: NodeId, alternatives: &mut Vec<(NodeId, &'a CoreVal)>) {
    if matches!(g.op(reach), super::sem::SemOp::BoolConst(false)) { return; }
    if let CoreVal::Conditional { condition, yes, no } = value {
        let yes_reach = g.and(reach, *condition);
        physical_result_alternatives(g, yes, yes_reach, alternatives);
        let inverse = g.not(*condition);
        let no_reach = g.and(reach, inverse);
        physical_result_alternatives(g, no, no_reach, alternatives);
    } else {
        alternatives.push((reach, value));
    }
}

#[allow(clippy::too_many_arguments)]
#[crate::grows_stack]
fn physical_join_handover<'a>(g: &mut SemGraph, registry: &mut UfRegistry,
    site: &PhysicalRuntimeSite, layout: crate::runtime_abi::JoinLayout,
    tasks: &[usize], ranks: &[NodeId], alternatives: &[Vec<(NodeId, &'a CoreVal)>],
    selected: &mut Vec<&'a CoreVal>, reach: NodeId, memory: &DmaMem,
    production: &crate::driver::CountedProgramView<'_>) -> Result<CoreVal, String> {
    if let Some(choices) = alternatives.get(selected.len()) {
        let mut result = None;
        for (condition, value) in choices {
            let active = g.and(reach, *condition);
            selected.push(value);
            let branch = physical_join_handover(g, registry, site, layout, tasks, ranks,
                alternatives, selected, active, memory, production)?;
            selected.pop();
            result = Some(match result {
                None => branch,
                Some(previous) => ite_core_val(g, *condition, branch, previous, registry)?,
            });
        }
        return result.ok_or("actual task Result has no reachable return alternative".into());
    }
    let mut failures = Vec::new();
    for (slot, value) in selected.iter().enumerate() {
        let (tag, _, _) = physical_result_payload(registry, value, production)?;
        if tag as u64 != layout.ok_tag() { failures.push(slot); }
    }
    if !failures.is_empty() {
        if !layout.failure_forwards_member_result() {
            return Err("actual runtime failure does not forward its member Result".into());
        }
        let mut result = None;
        for slot in &failures {
            let mut first = reach;
            for other in &failures {
                if slot != other {
                    let earlier = g.bv_ult(ranks[*slot], ranks[*other]);
                    first = g.and(first, earlier);
                }
            }
            let task = &mut registry.physical.tasks[tasks[*slot]];
            task.taken = g.or(task.taken, first);
            let forwarded = (*selected[*slot]).clone();
            result = Some(match result {
                None => forwarded,
                Some(previous) => ite_core_val(g, first, forwarded, previous, registry)?,
            });
        }
        return result.ok_or("actual failed join has no error Result custody".into());
    }
    let mut mask = 0u64;
    let mut payloads = Vec::with_capacity(selected.len());
    for (slot, value) in selected.iter().enumerate() {
        let (_, payload, class) = physical_result_payload(registry, value, production)?;
        if matches!(class, Class::Obj | Class::TObj) && layout.mask_reports_slot(slot) {
            mask |= 1u64 << slot;
        }
        physical_rc_release(g, registry, value, &[(payload, class)], &[],
            false, reach, production, memory)?;
        payloads.push(payload.clone());
        let task = &mut registry.physical.tasks[tasks[slot]];
        task.taken = g.or(task.taken, reach);
    }
    let join = registry.physical.native_joins.len();
    registry.physical.native_joins.push(PhysicalNativeJoin {
        site: site.clone(), width: layout.width(), mask, tasks: tasks.to_vec() });
    let tuple = register_physical_native_aggregate(g, registry, join,
        PhysicalNativeAggregateKind::Tuple, payloads, reach, memory, production)?;
    register_physical_native_aggregate(g, registry, join,
        PhysicalNativeAggregateKind::Ok, vec![tuple], reach, memory, production)
}

#[crate::grows_stack]
fn physical_result_failure(g: &mut SemGraph, registry: &UfRegistry, value: &CoreVal,
    layout: crate::runtime_abi::JoinLayout,
    production: &crate::driver::CountedProgramView<'_>) -> Result<NodeId, String> {
    if let CoreVal::Conditional { condition, yes, no } = value {
        let yes = physical_result_failure(g, registry, yes, layout, production)?;
        let no = physical_result_failure(g, registry, no, layout, production)?;
        return Ok(g.ite(*condition, yes, no));
    }
    let (tag, _, _) = physical_result_payload(registry, value, production)?;
    Ok(g.bool_const(tag as u64 != layout.ok_tag()))
}

#[allow(clippy::too_many_arguments)]
fn lower_physical_join(g: &mut SemGraph, registry: &mut UfRegistry,
    site: &PhysicalRuntimeSite, layout: crate::runtime_abi::JoinLayout,
    arguments: &[CoreVal], reach: NodeId, dma: &mut DmaMem,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'_>, visiting: &mut HashSet<String>,
    word_bits: u16) -> Result<CoreVal, String> {
    let production = pod.production.ok_or("actual task join has no counted view")?;
    if arguments.len().checked_sub(1) != Some(layout.width()) {
        return Err("actual join arguments differ from its emitted member width".into());
    }
    let CoreVal::PhysicalScope(scope_index) = arguments[0] else {
        return Err("actual join lacks its scope producer custody".into());
    };
    let scope_live = registry.physical.task_scopes.get(scope_index)
        .ok_or("actual join scope has a foreign generation")?.live;
    let mut tasks = Vec::with_capacity(layout.width());
    for argument in &arguments[1..] {
        let CoreVal::PhysicalTask(index) = argument else {
            return Err("actual join member lacks its publication custody".into());
        };
        let task = registry.physical.tasks.get(*index)
            .ok_or("actual join member has a foreign publication generation")?;
        if task.scope != scope_index {
            return Err("actual task is joined by a different structured scope".into());
        }
        let not_joined = g.not(task.joined);
        let valid = g.and(task.live, not_joined);
        let valid = g.and(valid, scope_live);
        physical_fault(g, registry, reach, valid);
        if tasks.contains(index) {
            let invalid = g.bool_const(false);
            physical_fault(g, registry, reach, invalid);
        }
        tasks.push(*index);
    }
    for index in &tasks {
        let task = &mut registry.physical.tasks[*index];
        task.joined = g.or(task.joined, reach);
    }
    if layout.forwards_member_result() {
        let index = tasks[0];
        let value = physical_finish_task(g, index, reach, dma, primitives, definitions,
            signatures, inlinable, pod, visiting, word_bits, registry)?;
        let task = &mut registry.physical.tasks[index];
        task.taken = g.or(task.taken, reach);
        let word = task.word;
        physical_event(registry, dma, reach, "actual single-member owned Result handover".into(),
            PhysicalEffect::TaskRuntime { operation: crate::core::ConcOp::JoinN(layout.width()),
                site: site.clone(), word, acknowledgement: true });
        return Ok(value);
    }
    // Every actual completion order is represented, not one input-order
    // schedule. Callback effects must independently pass the commuting/frame
    // gates; cancellation observations remain monotone and reach guarded.
    let bits = u16::try_from(usize::BITS - layout.width().leading_zeros())
        .map_err(|_| "task completion rank width exceeds u16")?.max(1);
    let mut ranks = Vec::with_capacity(tasks.len());
    for slot in 0..tasks.len() {
        let rank = physical_fresh(g, registry, "actual_task_completion_rank", SemTy::Bv(bits));
        let bound = g.bv_const(bits, tasks.len() as u128);
        let valid = g.bv_ult(rank, bound);
        registry.world_facts.push(g.implies(reach, valid));
        for previous in &ranks {
            let equal = g.bv_eq(rank, *previous);
            let different = g.not(equal);
            registry.world_facts.push(g.implies(reach, different));
        }
        ranks.push(rank);
        debug_assert_eq!(ranks.len(), slot + 1);
    }
    for step in 0..tasks.len() {
        let position = g.bv_const(bits, step as u128);
        for (slot, index) in tasks.iter().enumerate() {
            let selected = g.bv_eq(ranks[slot], position);
            let active = g.and(reach, selected);
            let value = physical_finish_task(g, *index, active, dma, primitives, definitions,
                signatures, inlinable, pod, visiting, word_bits, registry)?;
            let failure = physical_result_failure(g, registry, &value, layout, production)?;
            let failed = g.and(active, failure);
            for sibling in &tasks {
                let task = &mut registry.physical.tasks[*sibling];
                let unfinished = g.not(task.done);
                let request = g.and(failed, unfinished);
                let request = g.and(request, task.live);
                task.cancel_requested = g.or(task.cancel_requested, request);
            }
        }
    }
    let mut values = Vec::with_capacity(tasks.len());
    for index in &tasks {
        let task = &mut registry.physical.tasks[*index];
        let completed = g.and(reach, task.live);
        task.done = g.or(task.done, completed);
        values.push(task.result.take()
            .ok_or("actual joined task has no completed Result custody")?);
    }
    let mut alternatives = Vec::with_capacity(values.len());
    let always = g.bool_const(true);
    for value in &values {
        let mut branches = Vec::new();
        physical_result_alternatives(g, value, always, &mut branches);
        alternatives.push(branches);
    }
    let result = physical_join_handover(g, registry, site, layout, &tasks, &ranks,
        &alternatives, &mut Vec::with_capacity(tasks.len()), reach, dma, production);
    for (index, value) in tasks.iter().zip(values) {
        registry.physical.tasks[*index].result = Some(value);
    }
    let result = result?;
    let scope_word = registry.physical.task_scopes[scope_index].word;
    physical_event(registry, dma, reach, "actual multi-member Result handover after every acknowledgement".into(),
        PhysicalEffect::TaskRuntime { operation: crate::core::ConcOp::JoinN(layout.width()),
            site: site.clone(), word: scope_word, acknowledgement: true });
    Ok(result)
}
