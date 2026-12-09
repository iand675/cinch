// Included in translate_val.rs: bounded observations borrow the original Core
// let spine and use its existing evaluator. No implementation is reconstructed.

#[derive(Clone, Debug)]
pub struct CoreBindingObservation {
    pub owner: crate::core::GlobalId,
    pub first: LocalId,
    pub last: LocalId,
    pub goal: crate::types::PTerm,
}

struct BindingRegion<'a> {
    start: &'a Core,
    scope: Vec<(LocalId, &'a Class)>,
}

#[crate::grows_stack]
fn find_binding_regions<'a>(
    term: &'a Core, wanted: LocalId, scope: &mut Vec<(LocalId, &'a Class)>,
    found: &mut Vec<BindingRegion<'a>>,
) {
    match term {
        Core::Let(local, class, rhs, body) => {
            if *local == wanted {
                found.push(BindingRegion { start: term, scope: scope.clone() });
            }
            find_binding_regions(rhs, wanted, scope, found);
            scope.push((*local, class));
            find_binding_regions(body, wanted, scope, found);
            scope.pop();
        }
        Core::If(condition, yes, no) => {
            find_binding_regions(condition, wanted, scope, found);
            find_binding_regions(&yes.body, wanted, scope, found);
            find_binding_regions(&no.body, wanted, scope, found);
        }
        Core::Case { scrut, alts } => {
            find_binding_regions(scrut, wanted, scope, found);
            for alternative in alts {
                let before = scope.len();
                match &alternative.pat {
                    CPat::Var(local, class) => scope.push((*local, class)),
                    CPat::Con { fields, classes, .. } => {
                        scope.extend(fields.iter().copied().zip(classes));
                    }
                    CPat::Wild => {}
                }
                find_binding_regions(&alternative.body, wanted, scope, found);
                scope.truncate(before);
            }
        }
        Core::Join { params, body, rest, .. } => {
            let before = scope.len();
            scope.extend(params.iter().map(|(local, class)| (*local, class)));
            find_binding_regions(body, wanted, scope, found);
            scope.truncate(before);
            find_binding_regions(rest, wanted, scope, found);
        }
        Core::App(head, arguments) => {
            find_binding_regions(head, wanted, scope, found);
            for argument in arguments {
                find_binding_regions(argument, wanted, scope, found);
            }
        }
        Core::Dup(_, _, body) | Core::Drop(_, _, body) =>
            find_binding_regions(body, wanted, scope, found),
        _ => {}
    }
}

fn checked_binding_region<'a>(
    context: &CheckedCoreAssertionContext<'a>, owner: &crate::core::GlobalId, first: LocalId,
) -> Result<BindingRegion<'a>, String> {
    let definition = context.definition(owner)?;
    if definition.prim.is_some() || definition.params.len() != definition.repr.params.len() {
        return Err("binding selector requires the actual checked Core definition and ABI".into());
    }
    let mut scope: Vec<_> = definition.repr.params.iter().enumerate()
        .map(|(slot, class)| (LocalId(slot), class)).collect();
    let mut regions = Vec::new();
    for (lowered, original) in context.local_origins(owner)? {
        if *original == first {
            find_binding_regions(&definition.body, *lowered, &mut scope, &mut regions);
        }
    }
    if regions.len() != 1 {
        return Err("original binding selector is absent or ambiguous in its actual checked owner".into());
    }
    Ok(regions.pop().expect("one region checked above"))
}

/// Original identities in the actual lexical scope, not a name-based free map.
pub fn core_binding_scope_with_context(
    context: &CheckedCoreAssertionContext<'_>, owner: &crate::core::GlobalId, first: LocalId,
) -> Result<Vec<LocalId>, String> {
    let region = checked_binding_region(context, owner, first)?;
    let origins = context.local_origins(owner)?;
    Ok(region.scope.into_iter().filter_map(|(lowered, _)| origins.get(&lowered).copied()).collect())
}

/// Borrow the original continuation call after a source binding. Consumers
/// inspect actual argument Core and the callee's checked ABI, never source text.
pub fn core_binding_continuation_with_context<'a>(
    context: &CheckedCoreAssertionContext<'a>, owner: &crate::core::GlobalId, last: LocalId,
) -> Result<(&'a crate::core::GlobalId, &'a [Core]), String> {
    let region = checked_binding_region(context, owner, last)?;
    let Core::Let(_, _, _, continuation) = region.start else { unreachable!() };
    let Core::App(head, arguments) = continuation.as_ref() else {
        return Err("actual binding continuation is not a direct checked call".into());
    };
    let Core::Global(callee, _) = head.as_ref() else {
        return Err("actual binding continuation has no direct checked callee".into());
    };
    let definition = context.definition(callee)?;
    if definition.arity() != arguments.len() {
        return Err("actual continuation arguments differ from its checked ABI".into());
    }
    Ok((callee, arguments))
}

fn binding_observer_is_nonobserving(memory: &DmaMem, uf: &UfRegistry) -> Result<(), String> {
    if !memory.writes.is_empty() || !memory.objects.is_empty() || memory.raw_epoch != 0
        || !uf.calls.is_empty() || !uf.world_facts.is_empty()
        || uf.allocation_serial != 0 || !uf.byte_comparisons.is_empty()
        || uf.runtime_abi_hash.is_some()
    {
        return Err("a borrowed binding region observed memory or ambient authority; use the actual strict-prefix proof boundary".into());
    }
    Ok(())
}

struct BindingHash(Sha256);
impl std::fmt::Write for BindingHash {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        self.0.update(text.as_bytes());
        Ok(())
    }
}

/// Universally quantify actual machine-valued free captures of an original
/// contiguous let region. Discarding earlier control facts overapproximates its
/// input domain; no caller, memory, allocation or source-proof fact is assumed.
pub fn build_core_binding_obligation_with_context(
    context: &CheckedCoreAssertionContext<'_>, request: &CoreBindingObservation,
) -> Result<Obligation, String> {
    let target = context.target().ok_or("binding observation has no checked target")?;
    let word_bits = u16::try_from(target.word_size)
        .map_err(|_| "binding observation target width exceeds u16")?;
    if !matches!(word_bits, 32 | 64) {
        return Err("unsupported checked binding-observer target width".into());
    }
    let owner = context.definition(&request.owner)?;
    let origins = context.local_origins(&request.owner)?;
    let region = checked_binding_region(context, &request.owner, request.first)?;
    let mut cursor = region.start;
    let mut selected = Vec::new();
    loop {
        let Core::Let(local, _, rhs, body) = cursor else {
            return Err("last original binding is not in the same contiguous actual let region".into());
        };
        selected.push((*local, rhs.as_ref()));
        if origins.get(local) == Some(&request.last) { break; }
        cursor = body;
    }

    let mut captures = BTreeSet::new();
    let mut bound = HashSet::new();
    for (local, rhs) in &selected {
        let mut internal = Vec::new();
        crate::core::walk_locals(rhs, &mut |used| {
            if !bound.contains(&used) { captures.insert(used.0); }
        });
        // A nested let has its own checked binder, not a free capture. The
        // borrowed evaluator retains its actual scope and executes it once.
        for candidate in &captures {
            find_binding_regions(rhs, LocalId(*candidate), &mut Vec::new(), &mut internal);
        }
        for nested in internal {
            if let Core::Let(local, ..) = nested.start { captures.remove(&local.0); }
        }
        bound.insert(*local);
    }
    let mut goal_locals = Vec::new();
    request.goal.local_values(&mut goal_locals);
    goal_locals.sort_unstable_by_key(|local| local.0);
    goal_locals.dedup();
    for original in &goal_locals {
        let candidates: Vec<_> = origins.iter().filter(|(_, origin)| *origin == original)
            .filter(|(lowered, _)| bound.contains(*lowered)
                || region.scope.iter().any(|(local, _)| local == *lowered))
            .map(|(lowered, _)| *lowered).collect();
        if candidates.len() != 1 {
            return Err("goal local has no unique actual binding in the selected region's scope".into());
        }
        if !bound.contains(&candidates[0]) { captures.insert(candidates[0].0); }
    }

    let program = context.program();
    let all_fns: HashMap<_, _> = program.fns.iter().filter(|function| function.ctor.is_none())
        .map(|function| (function.id.0.to_string(), function)).collect();
    let primitives = collect_program_prim_bodies(program);
    let tags: HashMap<_, _> = program.fns.iter().filter_map(|function| match function.ctor {
        Some((tag, 0)) => Some((function.id.0.to_string(), tag as u64)),
        _ => None,
    }).collect();
    let pod = PodContext { layouts: &program.value_layouts, ctor_tags: &tags,
        source: Some(context), production: None, invocation: None,
        proof_site: None, proof_owner: Some(&request.owner), joins: None, output: None };
    let mut graph = SemGraph::new();
    let mut input_domain = graph.bool_const(true);
    let mut environment = HashMap::new();
    let mut params = Vec::with_capacity(captures.len());
    use std::fmt::Write as _;
    let mut identity = BindingHash(Sha256::new());
    for lowered_identity in captures {
        let local = LocalId(lowered_identity);
        let class = region.scope.iter().find(|(candidate, _)| *candidate == local)
            .map(|(_, class)| *class).ok_or("free capture is absent from the actual checked lexical scope")?;
        let source_type = resolved_source_type(context, context.local_type(&request.owner, local)?);
        let sem_type = class_to_sem_ty(class).ok_or("binding free capture is not a machine scalar")?;
        let expected_storage = match source_type.as_ref() {
            Ty::Bool | Ty::Unit => SemTy::Bv(64),
            Ty::Prim(scalar) if !scalar.is_float() =>
                SemTy::Bv(if scalar.width_for(u32::from(word_bits)) > 64 { 128 } else { 64 }),
            _ => return Err("binding free capture requires its actual nonobserving machine carrier".into()),
        };
        if sem_type != expected_storage {
            return Err("binding free capture's actual class differs from its checked carrier".into());
        }
        write!(identity, "capture\0{:?}\0{:?}\0{:?}\0{:?}\0",
            local, origins.get(&local), source_type, class).expect("infallible hash writer");
        let parameter = SemParam { index: params.len(), name: format!("source-local[{}]", origins
            .get(&local).ok_or("binding free capture lost its original identity")?.0), ty: sem_type,
            signed: matches!(source_type.as_ref(), Ty::Prim(scalar) if scalar.is_signed()) };
        let node = graph.param(parameter.index, parameter.name.clone(), parameter.ty);
        let domain = source_scalar_domain(&mut graph, node, &source_type, word_bits)?;
        input_domain = graph.and(input_domain, domain);
        params.push(parameter);
        environment.insert(local, CoreVal::Scalar(node));
    }
    let mut uf = UfRegistry::new(params.len());
    uf.implementation_names = Some(BTreeSet::new());
    let mut memory = DmaMem::default();
    let reach = graph.bool_const(true);
    let mut visiting = HashSet::from([request.owner.0.to_string()]);
    let signatures = HashMap::new();
    let inlinable = HashSet::new();
    for (local, rhs) in selected {
        let result = lower_core_val_ext(&mut graph, rhs, &environment, reach, &mut memory,
            &primitives, &all_fns, &signatures, &inlinable, pod, &mut visiting,
            word_bits, &mut uf, false)?;
        binding_observer_is_nonobserving(&memory, &uf)?;
        environment.insert(local, result);
    }
    let mut values = HashMap::new();
    let mut locals = Vec::with_capacity(goal_locals.len());
    for original in goal_locals {
        let mut actual = origins.iter().filter(|(lowered, origin)| **origin == original
            && environment.contains_key(*lowered));
        let (lowered, _) = actual.next().ok_or("goal value is absent after the actual region")?;
        if actual.next().is_some() { return Err("goal value has ambiguous simultaneous original identities".into()); }
        values.insert(original, environment[lowered].clone());
        locals.push((original, context.unifier().zonk(context.local_type(&request.owner, *lowered)?)));
    }
    let conclusion = ProofSiteEvaluation { graph: &mut graph, memory: &mut memory, uf: &mut uf,
        values, local_types: &locals, reach, prim_bodies: &primitives, all_fns: &all_fns,
        llvm_sigs: &signatures, inlinable: &inlinable, pod, visiting: &mut visiting, word_bits }
        .proposition(&request.goal)?;
    binding_observer_is_nonobserving(&memory, &uf)?;
    let mut clean = graph.bool_const(true);
    for fault in &uf.faults { let defined = graph.not(*fault); clean = graph.and(clean, defined); }
    let defined_conclusion = graph.and(clean, conclusion);
    let goal = graph.implies(input_domain, defined_conclusion);

    write!(identity, "checked-core-borrowed-binding@1\0{:?}\0{:?}\0{:?}\0{:?}\0{:?}\0",
        request, target, (&owner.id, &owner.params, &owner.body, &owner.repr, &owner.meta),
        context.scheme(&request.owner)?, (&locals, &program.value_layouts, &program.plans,
            &program.foreigns, crate::interface::RUNTIME_ABI_VERSION))
        .expect("infallible hash writer");
    let used = uf.implementation_names.as_ref().expect("actual implementation tracking enabled");
    for name in used {
        if let Some(function) = all_fns.get(name) {
            write!(identity, "{:?}\0", (&function.id, &function.params, &function.body,
                &function.prim, &function.repr, &function.meta)).expect("infallible hash writer");
            if function.prim.is_none() {
                write!(identity, "{:?}\0", context.scheme(&function.id)?).expect("infallible hash writer");
            }
        }
    }
    for primitive in &program.prims {
        if used.contains(&primitive.unit) { write!(identity, "{:?}\0", primitive).expect("infallible hash writer"); }
    }
    let digest = format!("{:x}", identity.0.finalize());
    Ok(Obligation::new(format!("{}::actual-binding-region", request.owner.0),
        format!("checked-core-borrowed-binding@1+{CORE_TV_SEMANTICS_ID}+{LLVM_SEMANTICS_ID}:{digest}"),
        ObligationKind::Refinement { description: "universal nonobserving original Core binding region".into() },
        params, graph, goal))
}
