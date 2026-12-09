// Included by translate_val.rs. Every operation below runs in the existing
// Core evaluator and the existing DmaMem; this file has no memory evaluator.
// The audited runtime is an explicit TCB boundary, not a source lease theorem.

const PHYSICAL_RUNTIME_PIN: [u8; 32] =
    crate::runtime_abi::source_manifest::AUDITED_PHYSICAL_PIN;

#[derive(Clone, Debug, Default)]
struct PhysicalState {
    enabled: bool,
    allocations: Vec<PhysicalAllocation>,
    input_domain: Option<NodeId>,
    vector_requests: Vec<CoreVectorProofRequest>,
    atomics: Vec<PhysicalAtomic>,
    events: Vec<PhysicalEvent>,
    pointers: Vec<PhysicalPointerOrigin>,
    frames: Vec<(u64, crate::core::GlobalId)>,
    next_frame: u64,
    runtime_archive: Option<[u8; 32]>,
    blocks: Vec<PhysicalHeapBlock>,
    frame_entries: Vec<PhysicalFrameEntry>,
    callback_boundaries: Vec<usize>,
    pointer_slots: Vec<PhysicalPointerSlot>,
    protocol_request: Option<CorePhysicalProtocolRequest>,
    protocol_induction: Option<PhysicalProtocolInduction>,
    task_scopes: Vec<PhysicalTaskScope>,
    tasks: Vec<PhysicalTask>,
    active_task: Option<usize>,
    native_aggregates: Vec<PhysicalNativeAggregate>,
    native_joins: Vec<PhysicalNativeJoin>,
}

#[derive(Clone, Debug)]
struct PhysicalAllocation {
    base: NodeId,
    bytes: NodeId,
    live: NodeId,
    generation: u64,
    owner: Option<(usize, NodeId)>,
    scopes: Vec<u64>,
    reclaim_attempts: NodeId,
}

#[derive(Clone, Debug)]
struct PhysicalPointerOrigin {
    value: NodeId,
    generation: u64,
    reach: NodeId,
}

#[derive(Clone, Debug)]
struct PhysicalAtomic {
    value: NodeId,
    retained: NodeId,
    references: NodeId,
    shared: NodeId,
    generation: u64,
    held: NodeId,
    reclaimers: Vec<(u64, NodeId)>,
    owner_bound: Option<NodeId>,
    owner_constructor: Option<crate::core::GlobalId>,
    scopes: Vec<u64>,
}

fn physical_reclaimer_permission(g: &mut SemGraph,
    frames: &[(u64, crate::core::GlobalId)], callback_floor: usize,
    cell: &PhysicalAtomic) -> NodeId {
    cell.reclaimers.iter().filter(|(scope, _)|
        frames[callback_floor..].iter().any(|(active, _)| active == scope))
        .fold(g.bool_const(false), |permission, (_, winner)| g.or(permission, *winner))
}

fn physical_origin(arguments: std::fmt::Arguments<'_>) -> String {
    struct HashWriter(Sha256);
    impl std::fmt::Write for HashWriter {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            self.0.update(text.as_bytes());
            Ok(())
        }
    }
    let mut hash = HashWriter(Sha256::new());
    std::fmt::write(&mut hash, arguments).expect("infallible physical authority hash");
    format!("{:x}", hash.0.finalize())
}

/// These constructors are private to the checked evaluator. A Bool parameter,
/// nominal Obj/Bytes, raw pointer or serialized event cannot create one.
#[derive(Clone, Debug)]
enum PhysicalEffect {
    Allocate { generation: u64, base: NodeId, bytes: NodeId, success: NodeId },
    Free { generation: u64, success: NodeId },
    Owner { constructor: crate::core::GlobalId, factory_scope: u64,
        header_generation: u64, allocation_generations: Vec<u64> },
    Atomic { generation: u64, operation: crate::sync_prim::AtomicOp,
        operands: Vec<NodeId>, before: NodeId, after: NodeId, result: NodeId },
    ConstructBlock { generation: u64 },
    ConstructClosure { generation: u64, worker: crate::core::GlobalId, captures: usize },
    ReferenceCount { generation: u64, increment: bool, before: NodeId,
        after: NodeId, shared: NodeId, final_release: NodeId },
    PointerStore { address: NodeId, value: NodeId, generation: u64, memory_after: usize },
    MarkShared { generation: u64, shared: NodeId },
    ApplyTransfer { generation: u64, unique: NodeId, worker: crate::core::GlobalId },
    PointerLoad { address: NodeId, value: NodeId, generation: u64, memory_after: usize },
    ReleaseBlock { generation: u64, before: NodeId, unique: NodeId },
    TaskRuntime { operation: crate::core::ConcOp, site: PhysicalRuntimeSite,
        word: NodeId, acknowledgement: bool },
    ProtocolAudit { definition: crate::core::GlobalId, assumptions: NodeId,
        receipt: super::TrustReceipt },
    Access { address: NodeId, bytes: u64, write: bool, permission: NodeId },
}

#[derive(Clone, Debug)]
struct PhysicalEvent {
    reach: NodeId,
    memory_prestate: usize,
    raw_epoch: u64,
    // Exact original checked implementation identity, not an accepted name.
    origin: String,
    effect: PhysicalEffect,
}

fn physical_runtime_authority(
    source: Option<&CheckedCoreAssertionContext<'_>>,
    production: Option<&crate::driver::CountedProgramView<'_>>,
    uf: &mut UfRegistry,
) -> Result<(), String> {
    let abi = if let Some(view) = production {
        let artifact = view.source_header().runtime_artifact()
            .ok_or("physical execution has no actual selected runtime artifact")?;
        crate::runtime_abi::RuntimeAbi::from_selected_runtime(view.profile(), artifact)?
    } else {
        crate::runtime_abi::RuntimeAbi::from_checked_source(
            source.ok_or("physical execution has neither a checked source nor a production header")?)?
    };
    let artifact = abi.physical_runtime()?;
    let archive = *artifact.archive_digest();
    if uf.physical.runtime_archive.is_some_and(|prior| prior != archive) {
        return Err("one Core execution cannot mix selected runtime archives".into());
    }
    uf.physical.runtime_archive = Some(archive);
    if abi.implementation_hash() != &PHYSICAL_RUNTIME_PIN {
        return Err("physical runtime implementation/layout differs from the audited source pin".into());
    }
    if uf.runtime_abi_hash.is_some_and(|prior| prior != PHYSICAL_RUNTIME_PIN) {
        return Err("one Core execution cannot mix physical runtime authorities".into());
    }
    uf.runtime_abi_hash = Some(PHYSICAL_RUNTIME_PIN);
    Ok(())
}

fn physical_word(g: &SemGraph, value: &CoreVal) -> Result<NodeId, String> {
    let value = value.as_scalar()?;
    if g.ty(value) != SemTy::Bv(64) {
        return Err("physical runtime ABI requires an actual 64-bit scalar word".into());
    }
    Ok(value)
}

fn physical_fresh(g: &mut SemGraph, uf: &mut UfRegistry, label: &str, ty: SemTy) -> NodeId {
    // Unlike a pure function UF, a syscall/RMW observation is never reused
    // merely because its operands match an earlier invocation.
    let serial = uf.next_param_idx;
    uf.record(g, &format!("__physical_event_{serial}_{label}"), &[], ty)
}

fn physical_fault(g: &mut SemGraph, uf: &mut UfRegistry, reach: NodeId, valid: NodeId) {
    let invalid = g.not(valid);
    uf.faults.push(g.and(reach, invalid));
}

fn physical_event(uf: &mut UfRegistry, dma: &DmaMem, reach: NodeId,
    origin: String, effect: PhysicalEffect) {
    uf.physical.events.push(PhysicalEvent { reach, memory_prestate: dma.writes.len(),
        raw_epoch: dma.raw_epoch, origin, effect });
}

fn physical_next_generation(uf: &mut UfRegistry) -> Result<u64, String> {
    let generation = uf.allocation_serial;
    uf.allocation_serial = uf.allocation_serial.checked_add(1)
        .ok_or("physical allocation generation supply exhausted")?;
    Ok(generation)
}

fn physical_atomic_origin(source: Option<&CheckedCoreAssertionContext<'_>>, definition: &FnDef,
    operation: crate::sync_prim::AtomicOp,
    production: Option<&crate::driver::CountedProgramView<'_>>) -> Result<String, String> {
    let (scheme, unifier, profile) = if let Some(view) = production {
        physical_counted_program(view)?;
        if !std::ptr::eq(view.definition(&definition.id)?, definition) {
            return Err("atomic effect does not borrow the actual counted definition".into());
        }
        let original = view.original_unit(&definition.id)?;
        let declaration = view.source_header().declarations().find(|declaration|
            declaration.identity() == *original)
            .ok_or("actual atomic primitive has no checked original value declaration")?;
        if declaration.primitive() != Some(PrimOp::Atomic(operation)) {
            return Err("actual atomic operation differs from its checked primitive declaration".into());
        }
        (view.scheme(&definition.id)?, view.source_header().unifier(), Some(view.profile()))
    } else {
        let source = source.ok_or("atomic effect has no checked source or actual production view")?;
        if !std::ptr::eq(source.definition(&definition.id)?, definition) {
            return Err("atomic effect does not borrow its checked definition".into());
        }
        (source.scheme(&definition.id)?, source.unifier(), source.target())
    };
    if definition.prim != Some(PrimOp::Atomic(operation)) {
        return Err("atomic effect differs from the actual checked primitive operation".into());
    }
    let (parameters, result) = operation.sig();
    if definition.arity() != parameters.len() || definition.repr.params.len() != parameters.len() {
        return Err("atomic primitive has a different actual runtime arity".into());
    }
    // Read the original primitive's checked scheme directly. A residual ABI
    // slot is never interpreted through the original equation's local map.
    let mut ty = unifier.zonk(&scheme.ty);
    for expected in &parameters {
        let (domain, codomain) = match ty {
            Ty::Fun(domain, _, _, codomain) | Ty::Pi { dom: domain, cod: codomain, .. } =>
                (domain, codomain),
            _ => return Err("atomic primitive has no checked signature arrow".into()),
        };
        if *domain != *expected {
            return Err("atomic primitive checked scheme differs from the audited ABI".into());
        }
        ty = *codomain;
    }
    if ty != result {
        return Err("atomic primitive checked result differs from the audited ABI".into());
    }
    Ok(physical_origin(format_args!("{:?}", (profile, scheme, definition,
        production.map(|view| (view.profile(), &view.program().borrowed, &view.program().lent_entries))))))
}

fn lower_physical_atomic(
    g: &mut SemGraph, operation: crate::sync_prim::AtomicOp, arguments: &[CoreVal],
    reach: NodeId, dma: &mut DmaMem, source: Option<&CheckedCoreAssertionContext<'_>>,
    definition: &FnDef, uf: &mut UfRegistry,
    production: Option<&crate::driver::CountedProgramView<'_>>,
) -> Result<CoreVal, String> {
    use crate::sync_prim::AtomicOp;
    if !uf.physical.enabled {
        return Err("hardware atomic effects require an explicit physical execution domain".into());
    }
    physical_runtime_authority(source, production, uf)?;
    let origin = physical_atomic_origin(source, definition, operation, production)?;
    let (parameters, _) = operation.sig();
    if arguments.len() != parameters.len() { return Err("atomic effect argument arity mismatch".into()); }
    if operation == AtomicOp::New {
        let initial = physical_word(g, &arguments[0])?;
        let generation = physical_next_generation(uf)?;
        let index = uf.physical.atomics.len();
        let held = g.bv_const(64, 0);
        let scopes = uf.physical.frames.iter().map(|(scope, _)| *scope).collect();
        let references = g.bv_const(64, 1);
        let shared = g.bool_const(false);
        uf.physical.atomics.push(PhysicalAtomic { value: initial, retained: reach, references, shared, generation,
            held, reclaimers: Vec::new(), owner_bound: None, owner_constructor: None, scopes });
        physical_event(uf, dma, reach, origin, PhysicalEffect::Atomic {
            generation, operation, operands: vec![initial], before: initial, after: initial, result: initial });
        return Ok(CoreVal::PhysicalAtomic(index));
    }
    let scalar_args = if operation == AtomicOp::Fence { arguments } else { &arguments[1..] };
    let operands = scalar_args.iter().map(|value| physical_word(g, value)).collect::<Result<Vec<_>, _>>()?;
    // Preserve the actual runtime's defined-invalid-order fault, including CAS
    // failure order restrictions. There is no Bool/Bv coercion at this boundary.
    let allowed_order = |g: &mut SemGraph, order: NodeId, allowed: &[u64]| {
        let mut valid = g.bool_const(false);
        for code in allowed {
            let code = g.bv_const(64, *code as u128);
            let same = g.bv_eq(order, code);
            valid = g.or(valid, same);
        }
        valid
    };
    if operation == AtomicOp::Fence {
        if uf.proof_allocation_floor.is_some() {
            return Err("erased source proof cannot establish a runtime hardware fence".into());
        }
        let valid = allowed_order(g, operands[0], &[1, 2, 3, 4]);
        physical_fault(g, uf, reach, valid);
        return Ok(CoreVal::Scalar(g.bv_const(64, 0)));
    }
    let CoreVal::PhysicalAtomic(index) = arguments[0] else {
        return Err("atomic argument has no retained runtime header/allocation generation".into());
    };
    physical_protocol_interference(g, uf, index, reach, dma)?;
    let cell = uf.physical.atomics.get(index).ok_or("atomic generation is absent from this execution")?.clone();
    if operation != AtomicOp::Load
        && uf.proof_allocation_floor.is_some_and(|floor| cell.generation < floor) {
        return Err("erased source proof cannot mutate a caller atomic-header generation".into());
    }
    physical_fault(g, uf, reach, cell.retained);
    let order_slot = if operation == AtomicOp::Load { 0 } else if operation == AtomicOp::Cas { 2 } else { 1 };
    let allowed: &[u64] = match operation {
        AtomicOp::Load => &[0, 1, 4], AtomicOp::Store => &[0, 2, 4], _ => &[0, 1, 2, 3, 4],
    };
    let valid = allowed_order(g, operands[order_slot], allowed);
    physical_fault(g, uf, reach, valid);
    let before = cell.value;
    let mut after = before;
    let result = match operation {
        AtomicOp::Load => before,
        AtomicOp::Store => { after = operands[0]; g.bv_const(64, 0) }
        AtomicOp::Swap => { after = operands[0]; before }
        AtomicOp::FetchAdd => { after = g.bv_add(before, operands[0]); before }
        AtomicOp::FetchSub => { after = g.bv_sub(before, operands[0]); before }
        AtomicOp::FetchAnd => { after = g.bv_and(before, operands[0]); before }
        AtomicOp::FetchOr => { after = g.bv_or(before, operands[0]); before }
        AtomicOp::FetchXor => { after = g.bv_xor(before, operands[0]); before }
        AtomicOp::Cas => {
            let valid = allowed_order(g, operands[3], &[0, 1, 4]);
            physical_fault(g, uf, reach, valid);
            let success = g.bv_eq(before, operands[0]);
            after = g.ite(success, operands[1], before);
            let one = g.bv_const(64, 1);
            let zero = g.bv_const(64, 0);
            g.ite(success, one, zero)
        }
        AtomicOp::New | AtomicOp::Fence => unreachable!("handled before accessing an atomic header"),
    };
    observe_physical_lease_atomic(g, uf, index, reach, operation, &operands, before, result)?;
    check_physical_protocol_step(g, uf, index, reach, before, after, cell.held);
    uf.physical.atomics[index].value = g.ite(reach, after, before);
    physical_event(uf, dma, reach, origin, PhysicalEffect::Atomic {
        generation: cell.generation, operation, operands, before, after, result });
    Ok(CoreVal::Scalar(result))
}

fn lower_physical_foreign(
    g: &mut SemGraph, unit: &str, arguments: &[CoreVal], reach: NodeId,
    dma: &mut DmaMem, pod: PodContext<'_>, uf: &mut UfRegistry,
) -> Result<Option<CoreVal>, String> {
    if !uf.physical.enabled { return Ok(None); }
    let source = pod.source;
    let program = if let Some(view) = pod.production { view.program() }
        else { source.ok_or("physical foreign effect has no checked source or production view")?.program() };
    let Some(plan) = program.foreigns.get(unit) else { return Ok(None) };
    let abi = if let Some(view) = pod.production {
        let artifact = view.source_header().runtime_artifact()
            .ok_or("physical foreign effect has no actual selected runtime artifact")?;
        crate::runtime_abi::RuntimeAbi::from_selected_runtime(view.profile(), artifact)?
    } else {
        crate::runtime_abi::RuntimeAbi::from_checked_source(
            source.ok_or("physical foreign effect has no checked source")?)?
    };
    let Some(operation) = abi.foreign_operation(unit, plan)? else { return Ok(None) };
    let allocate = matches!(operation, crate::runtime_abi::RuntimeForeignOperation::DmaAlloc);
    if arguments.len() != 2 {
        return Err("DMA foreign actual argument arity differs from the audited ABI".into());
    }
    physical_runtime_authority(source, pod.production, uf)?;
    let a = physical_word(g, &arguments[0])?;
    let b = physical_word(g, &arguments[1])?;
    let origin = physical_origin(format_args!("{:?}", (abi.profile(), plan)));
    let zero = g.bv_const(64, 0);
    if allocate {
        let base = physical_fresh(g, uf, "dma_allocation_result", SemTy::Bv(64));
        let success = g.bv_slt(zero, base);
        let failed = g.bv_eq(base, zero);
        let result_domain = g.or(success, failed);
        let positive_size = g.bv_slt(zero, a);
        let nonnegative_align = g.bv_sle(zero, b);
        let min_align = g.bv_const(64, 4096);
        let default_align = g.bv_eq(b, zero);
        let alignment = g.ite(default_align, min_align, b);
        let one = g.bv_const(64, 1);
        let minus_one = g.bv_sub(alignment, one);
        let power_bits = g.bv_and(alignment, minus_one);
        let power_two = g.bv_eq(power_bits, zero);
        let sufficient = g.bv_ule(min_align, alignment);
        let alignment_valid = g.and(power_two, sufficient);
        let size_alignment = g.and(positive_size, nonnegative_align);
        let valid_arguments = g.and(size_alignment, alignment_valid);
        let end = g.bv_add(base, a);
        let nonwrap = g.bv_ule(base, end);
        let base_bits = g.bv_and(base, minus_one);
        let aligned = g.bv_eq(base_bits, zero);
        let mapped = g.and(nonwrap, aligned);
        let success_valid = g.and(valid_arguments, mapped);
        let syscall_contract = g.implies(success, success_valid);
        let contract = g.and(result_domain, syscall_contract);
        uf.world_facts.push(g.implies(reach, contract));
        // mmap success returns fresh disjoint live mappings, not merely a
        // pointer whose nominal type happens to have the right spelling.
        for allocation in &uf.physical.allocations {
            let prior_end = g.bv_add(allocation.base, allocation.bytes);
            let left = g.bv_ule(end, allocation.base);
            let right = g.bv_ule(prior_end, base);
            let disjoint = g.or(left, right);
            let both_live = g.and(success, allocation.live);
            let active = g.and(reach, both_live);
            uf.world_facts.push(g.implies(active, disjoint));
        }
        let live = g.and(reach, success);
        let generation = physical_next_generation(uf)?;
        let scopes = uf.physical.frames.iter().map(|(scope, _)| *scope).collect();
        uf.physical.allocations.push(PhysicalAllocation { base, bytes: a, live, generation,
            owner: None, scopes, reclaim_attempts: zero });
        uf.physical.pointers.push(PhysicalPointerOrigin { value: base, generation, reach: live });
        let zero_byte = g.bv_const(8, 0);
        dma.fill(g, live, base, a, zero_byte)?;
        physical_event(uf, dma, reach, origin, PhysicalEffect::Allocate { generation, base, bytes: a, success });
        Ok(Some(CoreVal::Scalar(base)))
    } else {
        let status = physical_fresh(g, uf, "dma_free_result", SemTy::Bv(64));
        let success = g.bv_eq(status, zero);
        let failure = g.bv_const(64, u64::MAX as u128);
        let failed = g.bv_eq(status, failure);
        let result_domain = g.or(success, failed);
        uf.world_facts.push(g.implies(reach, result_domain));
        check_physical_ghost_mutation(uf, a)?;
        let mut owned = g.bool_const(false);
        let mut released = Vec::new();
        let pointer_origins = uf.physical.pointers.iter().filter(|origin| origin.value == a)
            .map(|origin| (origin.generation, origin.reach)).collect::<Vec<_>>();
        for allocation in &mut uf.physical.allocations {
            let same_base = g.bv_eq(a, allocation.base);
            let same_size = g.bv_eq(b, allocation.bytes);
            let same = g.and(same_base, same_size);
            let live_same = g.and(same, allocation.live);
            let provenance = pointer_origins.iter().filter(|(generation, _)| *generation == allocation.generation)
                .fold(g.bool_const(false), |known, (_, valid)| g.or(known, *valid));
            let live_same = g.and(live_same, provenance);
            let live_same = if let Some((header, bound)) = allocation.owner {
                let callback_floor = uf.physical.callback_boundaries.last().copied().unwrap_or(0);
                let reclaiming = physical_reclaimer_permission(g, &uf.physical.frames,
                    callback_floor, &uf.physical.atomics[header]);
                let permitted = g.implies(bound, reclaiming);
                g.and(live_same, permitted)
            } else { live_same };
            owned = g.or(owned, live_same);
            let attempt = g.and(reach, live_same);
            if allocation.owner.is_some() {
                let one = g.bv_const(64, 1);
                let count = g.bv_add(allocation.reclaim_attempts, one);
                allocation.reclaim_attempts = g.ite(attempt, count, allocation.reclaim_attempts);
            }
            let freed = g.and(attempt, success);
            let not_freed = g.not(freed);
            allocation.live = g.and(allocation.live, not_freed);
            released.push((allocation.generation, freed));
        }
        physical_fault(g, uf, reach, owned);
        for (generation, success) in released {
            physical_event(uf, dma, reach, origin.clone(), PhysicalEffect::Free { generation, success });
        }
        Ok(Some(CoreVal::Scalar(status)))
    }
}
fn physical_raw_origin(source: Option<&CheckedCoreAssertionContext<'_>>, name: &str,
    bits: u16, write: bool,
    production: Option<&crate::driver::CountedProgramView<'_>>) -> Result<String, String> {
    let identity = crate::core::GlobalId(name.to_owned().into());
    let (definition, program, scheme, profile) = if let Some(view) = production {
        (view.definition(&identity)?, view.program(), view.scheme(&identity)?, Some(view.profile()))
    } else {
        let source = source.ok_or("physical raw access has no checked source or production view")?;
        (source.definition(&identity)?, source.program(), source.scheme(&identity)?, source.target())
    };
    let plan = program.prims.iter().find(|plan| plan.unit == name)
        .ok_or("physical raw access has no actual selected primitive plan")?;
    let body = plan.bodies.get(plan.selected).ok_or("physical raw access has no selected body")?;
    let pointer = crate::core::PrimAbiTy::Int { bits: 64, signed: true };
    let value = if write { plan.args.get(1) } else { Some(&plan.res) };
    let Some(crate::core::PrimAbiTy::Int { bits: actual_bits, .. }) = value else {
        return Err("physical raw access payload has no exact scalar ABI".into());
    };
    if *actual_bits != u32::from(bits) || plan.args.first() != Some(&pointer)
        || plan.args.len() != if write { 2 } else { 1 }
        || (write && plan.res != crate::core::PrimAbiTy::Unit)
        || body.family != "llvm" || !body.uses.is_empty()
        || definition.arity() != plan.args.len() || !definition.meta.prim_body {
        return Err("physical raw access disagrees with its actual checked ABI/body".into());
    }
    // The pinned semantic boundary admits exactly these byte-aligned payloads,
    // not every procedure called raw-load/raw-store. Any altered address,
    // width, value, extra instruction or ordering fails closed.
    let expected = if write {
        format!("%p = inttoptr i64 %0 to ptr\nstore i{bits} %1, ptr %p, align 1\nret void")
    } else {
        format!("%p = inttoptr i64 %0 to ptr\n%v = load i{bits}, ptr %p, align 1\nret i{bits} %v")
    };
    if !body.fragment.split_whitespace().eq(expected.split_whitespace()) {
        return Err("physical raw access implementation is outside the audited payload semantics".into());
    }
    Ok(physical_origin(format_args!("{:?}", (profile, scheme, definition, plan))))
}


fn check_physical_access(g: &mut SemGraph, uf: &mut UfRegistry, dma: &DmaMem,
    reach: NodeId, address: NodeId, bytes: u64, write: bool, origin: &str) -> Result<(), String> {
    if !uf.physical.enabled { return Ok(()); }
    if g.ty(address) != SemTy::Bv(64) { return Err("physical span address must be Bv64".into()); }
    let width = g.bv_const(64, bytes as u128);
    let permission = physical_span(g, uf, address, width);
    physical_fault(g, uf, reach, permission);
    physical_event(uf, dma, reach, origin.into(), PhysicalEffect::Access { address, bytes, write, permission });
    Ok(())
}

fn physical_execution_identity(state: &PhysicalState) -> String {
    // Bind all chronological effects, even when their return value is dead.
    format!("cinch-physical-effects@1:{:?}",
        (&PHYSICAL_RUNTIME_PIN, &state.runtime_archive, &state.events))
}

/// Build the physical-domain form of the SAME checked Core assertion. Raw
/// modular assertions deliberately do not acquire these allocation obligations.
/// Unknown calls, external borrows and unsupported source protocols fail closed.
pub fn build_core_physical_assertion_obligation_with_context(
    context: &CheckedCoreAssertionContext<'_>, function_name: &str,
) -> Result<Obligation, String> {
    let target = context.target().ok_or("physical execution requires an actual selected target")?;
    let word_bits = u16::try_from(target.word_size).map_err(|_| "physical target word size exceeds u16")?;
    build_core_assertion_obligation_impl(context.program(), function_name, word_bits, Some(context), None, true, &[], None, None,
        CoreActivationContract::AllAmbientStates)
}

/// An explicit theorem specification. The unit selects an original checked
/// PrimPlan; its actual payload must independently prove this policy.
#[derive(Clone, Debug)]
pub struct CoreVectorProofRequest {
    pub unit: String,
    pub policy: super::vector_memory::PrefixPolicy,
}

#[derive(Clone, Debug)]
struct PhysicalSpanWitness {
    runtime: [u8; 32],
    runtime_archive: [u8; 32],
    generations: Vec<u64>,
    headers: Vec<(u64, NodeId, NodeId)>,
    base: NodeId,
    length: NodeId,
    capacity: NodeId,
    reach: NodeId,
    memory_prestate: usize,
    raw_epoch: u64,
    receipt: super::TrustReceipt,
}

impl PhysicalSpanWitness {
    fn remap(&self, nodes: &[NodeId]) -> Self {
        let n = |id: NodeId| nodes[id.0 as usize];
        Self { base: n(self.base), length: n(self.length), capacity: n(self.capacity),
            reach: n(self.reach),
            headers: self.headers.iter().map(|(generation, held, retained)|
                (*generation, n(*held), n(*retained))).collect(),
            ..self.clone() }
    }
}

fn physical_span(g: &mut SemGraph, uf: &UfRegistry,
    base: NodeId, count: NodeId) -> NodeId {
    let mut permission = g.bool_const(false);
    for allocation in &uf.physical.allocations {
        let provenance = uf.physical.pointers.iter()
            .filter(|origin| origin.value == base && origin.generation == allocation.generation)
            .fold(g.bool_const(false), |known, origin| g.or(known, origin.reach));
        let offset = g.bv_sub(base, allocation.base);
        let enough = g.bv_ule(count, allocation.bytes);
        let remaining = g.bv_sub(allocation.bytes, count);
        let inside = g.bv_ule(offset, remaining);
        let end = g.bv_add(base, count);
        let nonwrap = g.bv_ule(base, end);
        let forward = g.bv_ule(allocation.base, base);
        let ordered = g.and(nonwrap, forward);
        let bounded = g.and(enough, inside);
        let bounded = g.and(bounded, ordered);
        let live = g.and(allocation.live, bounded);
        let live = g.and(live, provenance);
        let live = if let Some((header, bound)) = allocation.owner {
            let cell = &uf.physical.atomics[header];
            let zero = g.bv_const(64, 0);
            let held = g.bv_ult(zero, cell.held);
            let callback_floor = uf.physical.callback_boundaries.last().copied().unwrap_or(0);
            let reclaiming = physical_reclaimer_permission(g, &uf.physical.frames, callback_floor, cell);
            let lease_or_reclaim = g.or(held, reclaiming);
            let lease_or_reclaim = g.and(lease_or_reclaim, cell.retained);
            let permitted = g.implies(bound, lease_or_reclaim);
            g.and(live, permitted)
        } else { live };
        permission = g.or(permission, live);
    }
    permission
}

fn certify_physical_span(g: &mut SemGraph, uf: &UfRegistry, dma: &DmaMem,
    reach: NodeId, base: NodeId, length: NodeId, capacity: NodeId,
    required_domain: NodeId, binding: &str) -> Result<PhysicalSpanWitness, String> {
    use super::{Checker, Prover, ProverOutcome, TrustTier};
    let permission = physical_span(g, uf, base, capacity);
    let live_domain = g.implies(reach, permission);
    let justified = g.and(live_domain, required_domain);
    let justified = uf.faults.iter().fold(justified, |valid, fault| {
        let no_fault = g.not(*fault);
        g.and(valid, no_fault)
    });
    let mut assumptions = uf.physical.input_domain.ok_or("physical span has no original caller input domain")?;
    for fact in &uf.world_facts { assumptions = g.and(assumptions, *fact); }
    let congruence = uf.ackermann_axioms(g);
    assumptions = g.and(assumptions, congruence);
    let goal = g.implies(assumptions, justified);
    let parameters = g.nodes().iter().filter_map(|(op, ty)| {
        if let super::sem::SemOp::Param { index, name, .. } = op {
            Some(SemParam { index: *index, name: name.clone(), ty: *ty, signed: false })
        } else { None }
    }).collect();
    let runtime_archive = uf.physical.runtime_archive
        .ok_or("physical span has no authenticated selected runtime archive")?;
    let identity = format!("cinch-physical-span@1:{binding}:{:?}:{:?}:{:?}:{}:{}",
        PHYSICAL_RUNTIME_PIN, runtime_archive, uf.physical.events, dma.writes.len(), dma.raw_epoch);
    let obligation = Obligation::new("actual checked caller physical span", identity,
        ObligationKind::Refinement { description: "live exclusive allocation and exact conditional vector span".into() },
        parameters, g.clone(), goal);
    let proof = match super::bitblast::CdclLratProver::default().prove(&obligation) {
        ProverOutcome::Proved(proof) => proof,
        ProverOutcome::Disproved(counterexample) => return Err(format!("physical vector caller counterexample: {counterexample:?}")),
        ProverOutcome::Unknown(reason) => return Err(format!("physical vector caller has no kernel proof: {reason}")),
    };
    let receipt = super::bitblast::KernelLratChecker::default().check(&obligation, &proof)
        .map_err(|error| error.to_string())?;
    if receipt.tier != TrustTier::KernelCert || receipt.goal_hash != obligation.goal_hash {
        return Err("physical span is not bound to the exact kernel-checked caller obligation".into());
    }
    Ok(PhysicalSpanWitness { runtime: PHYSICAL_RUNTIME_PIN, runtime_archive,
        generations: uf.physical.pointers.iter().filter(|origin| origin.value == base)
            .map(|origin| origin.generation).collect(),
        headers: uf.physical.allocations.iter().filter_map(|allocation| {
            if !uf.physical.pointers.iter().any(|origin|
                origin.value == base && origin.generation == allocation.generation) { return None; }
            allocation.owner.map(|(header, _)| {
                let cell = &uf.physical.atomics[header];
                (cell.generation, cell.held, cell.retained)
            })
        }).collect(),
        base, length, capacity, reach, memory_prestate: dma.writes.len(),
        raw_epoch: dma.raw_epoch, receipt })
}

#[derive(Clone, Debug)]
enum ActualVectorBodyProof {
    Prefix(super::vector_memory::VerifiedRawXorRegion),
    Zero { binding: String },
}

#[derive(Clone, Debug)]
struct ActualVectorBodyCertificate {
    program: usize,
    primitive: usize,
    body_index: usize,
    authority: usize,
    required_isa: u64,
    llvm_features: String,
    runtime_variant: bool,
    proof: ActualVectorBodyProof,
}

fn actual_vector_body_certificate(pod: PodContext<'_>,
    primitive: &crate::core::PrimPlan, body_index: usize, required_isa: u64,
    features: &str, runtime_variant: bool, uf: &mut UfRegistry) -> Result<usize, String> {
    use super::vector_memory::{self, InferredRawPrimitivePlan, PrimitiveBodySelection, PrimitiveEmissionContext};
    let actual_program = pod_actual_program(pod)?;
    let program = actual_program as *const Program as usize;
    let authority = match (pod.source, pod.production) {
        (Some(source), None) => source as *const CheckedCoreAssertionContext<'_> as usize,
        (None, Some(view)) => view as *const crate::driver::CountedProgramView<'_> as usize,
        _ => return Err("vector certificate requires one actual checked/counting authority".into()),
    };
    let primitive_identity = primitive as *const crate::core::PrimPlan as usize;
    if let Some(index) = uf.actual_vector_certificates.iter().position(|certificate|
        certificate.program == program && certificate.primitive == primitive_identity && certificate.body_index == body_index
            && certificate.authority == authority && certificate.required_isa == required_isa
            && certificate.llvm_features == features && certificate.runtime_variant == runtime_variant) {
        return Ok(index);
    }
    let profile = pod_checked_profile(pod)?;
    let layout = crate::codegen::target_datalayout(profile).ok_or("actual primitive has no production data layout")?;
    let actual_emission = pod_native_primitive_body_emission(pod, primitive, body_index, required_isa, runtime_variant)?;
    let emission = PrimitiveEmissionContext { profile, data_layout: layout, llvm_features: features,
        streaming_body_attribute: actual_emission.streaming_body_attribute(),
        memory_domain_identity: vector_memory::RAW_MODULAR_MEMORY_DOMAIN_ID };
    let selection = if runtime_variant { PrimitiveBodySelection::RuntimeVariant { body_index } }
        else { PrimitiveBodySelection::Selected };
    let actual = vector_memory::plan_inferred_raw_selected_primitive(actual_program, &primitive.unit, selection, &emission)?;
    let proof = match actual {
        InferredRawPrimitivePlan::Zero { actual_abi, body_index: actual_index, required_isa: actual_isa } => {
            if actual_index != body_index || actual_isa != required_isa {
                return Err("actual zero-return primitive selected a different implementation".into());
            }
            ActualVectorBodyProof::Zero { binding: physical_origin(format_args!("{:?}:{:?}", primitive, actual_abi)) }
        }
        InferredRawPrimitivePlan::Prefix(plan) => {
            if plan.body_index != body_index || plan.required_isa != required_isa {
                return Err("actual vector proof selected a different retained implementation".into());
            }
            let mut store = super::EvidenceStore::from_env().with_shared_memory();
            let certificate = plan.plan.certify_with_store(&mut store, profile.replay_only)?;
            let body = primitive.bodies.get(body_index).ok_or("actual vector body is absent")?;
            if !certificate.matches(&body.fragment, &plan.actual_abi) {
                return Err("actual vector receipt changed its original payload/profile/ABI".into());
            }
            ActualVectorBodyProof::Prefix(certificate)
        }
    };
    let index = uf.actual_vector_certificates.len();
    uf.actual_vector_certificates.push(ActualVectorBodyCertificate {
        program, primitive: primitive_identity, body_index, proof, authority, required_isa,
        llvm_features: features.to_owned(), runtime_variant });
    Ok(index)
}

fn lower_actual_pure_primitive_body(g: &mut SemGraph, primitive: &crate::core::PrimPlan,
    body_index: usize, arguments: &[CoreVal], reach: NodeId, uf: &mut UfRegistry) -> Result<NodeId, String> {
    use crate::core::PrimAbiTy;
    let body = primitive.bodies.get(body_index).ok_or("actual retained pure body is absent")?;
    if body.family != "llvm" { return Err("actual pure runtime variant is not LLVM".into()); }
    let integer = |ty: &PrimAbiTy| match ty {
        PrimAbiTy::Int { bits, .. } => u16::try_from(*bits).map(SemTy::Bv)
            .map_err(|_| "actual pure primitive scalar is too wide".to_owned()),
        _ => Err("actual pure dispatch primitive requires its machine scalar ABI".into()),
    };
    let parameters = primitive.args.iter().enumerate().map(|(index, ty)| Ok(SemParam {
        index, name: format!("actual_arg_{index}"), ty: integer(ty)?,
        signed: matches!(ty, PrimAbiTy::Int { signed: true, .. }) })).collect::<Result<Vec<_>, String>>()?;
    let returned_type = integer(&primitive.res)?;
    let lowered = lower_llvm_fragment(&body.fragment, &parameters, returned_type).map_err(|error| error.to_string())?;
    let args = arguments.iter().zip(&parameters).map(|(argument, parameter)|
        coerce_bv(g, argument.as_scalar()?, parameter.ty)).collect::<Result<Vec<_>, _>>()?;
    let map = g.import_graph(&lowered.graph, &args);
    let (value, poison) = lowered.result.as_scalar().ok_or("actual pure primitive returned an aggregate")?;
    let invalid = g.or(map[lowered.ub_cond.0 as usize], map[poison.0 as usize]);
    uf.faults.push(g.and(reach, invalid));
    let result = map[value.0 as usize];
    match returned_type {
        SemTy::Bv(bits) if bits < 64 => Ok(g.bv_zext(result, 64)),
        _ => Ok(result),
    }
}

fn lower_actual_vector_primitive_body(g: &mut SemGraph, pod: PodContext<'_>,
    primitive: &crate::core::PrimPlan, body_index: usize, required_isa: u64, features: &str,
    runtime_variant: bool, arguments: &[CoreVal], reach: NodeId, dma: &mut DmaMem,
    uf: &mut UfRegistry) -> Result<NodeId, String> {
    let index = actual_vector_body_certificate(pod, primitive, body_index, required_isa, features, runtime_variant, uf)?;
    let certificate = match &uf.actual_vector_certificates[index].proof {
        ActualVectorBodyProof::Zero { binding } => {
            if !uf.core_loop_bindings.contains(binding) { uf.core_loop_bindings.insert(binding.clone()); }
            return Ok(g.bv_const(64, 0));
        }
        ActualVectorBodyProof::Prefix(certificate) => certificate.clone(),
    };
    let base = arguments[0].as_scalar()?;
    let length = arguments[1].as_scalar()?;
    let key = coerce_bv(g, arguments[2].as_scalar()?, SemTy::Bv(32))?;
    check_physical_ghost_mutation(uf, base)?;
    let span = if uf.physical.enabled {
        let valid = g.bool_const(true);
        Some(certify_physical_span(g, uf, dma, reach, base, length, length, valid, certificate.binding())?)
    } else { None };
    uf.core_loop_bindings.insert(certificate.binding().to_owned());
    let result = certificate.processed_prefix(g, length);
    dma.writes.push(DmaWrite::RawVectorXor { reach, base, length, key, certificate, span });
    dma.raw_epoch = dma.raw_epoch.checked_add(1).ok_or("raw content epoch supply exhausted")?;
    Ok(result)
}

fn lower_actual_primitive_dispatch(g: &mut SemGraph, name: &str, arguments: &[CoreVal],
    reach: NodeId, dma: &mut DmaMem, pod: PodContext<'_>, uf: &mut UfRegistry) -> Result<Option<CoreVal>, String> {
    use crate::core::PrimAbiTy as A;
    if !pod.has_checked_program() { return Ok(None) }
    let program = pod_actual_program(pod)?;
    let Some(primitive) = program.prims.iter().find(|primitive| primitive.unit == name) else { return Ok(None) };
    let memory_effect = super::vector_memory::actual_scalar_memory_effect(primitive)?;
    let vector_candidate = !primitive.pure && primitive.args.as_slice() == [
        A::Int { bits: 64, signed: true }, A::Int { bits: 64, signed: false }, A::Int { bits: 32, signed: false }]
        && primitive.res == (A::Int { bits: 64, signed: false }) && !primitive.res_bool;
    if memory_effect.is_none() && !vector_candidate
        && (!primitive.pure || primitive.runtime_variants.is_empty()) { return Ok(None) }
    let definition = pod_checked_definition(pod, &crate::core::GlobalId(name.to_owned().into()))?;
    if arguments.len() != primitive.arity || arguments.len() != definition.arity() {
        return Err("actual dispatched primitive differs from its checked runtime telescope".into());
    }
    if let Some((bits, write)) = memory_effect {
        let profile = pod_checked_profile(pod)?;
        if profile.endian != "little" { return Err("actual scalar byte-world lowering requires the supported little-endian profile".into()); }
        let base = arguments[0].as_scalar()?;
        let binding = physical_origin(format_args!("actual-scalar-memory@1:{primitive:?}:{profile:?}"));
        if write { check_physical_ghost_mutation(uf, base)?; }
        if uf.physical.enabled {
            check_physical_access(g, uf, dma, reach, base, u64::from(bits / 8), write, &binding)?;
        }
        uf.core_loop_bindings.insert(binding);
        let result = if write {
            let value = arguments[1].as_scalar()?;
            check_physical_pointer_store(g, uf, reach, base, value)?;
            dma.store(g, reach, base, value, bits)?;
            record_physical_pointer_store(g, uf, dma, reach, base, value, bits)?;
            g.bv_const(64, 0)
        } else {
            let loaded = dma.load(g, uf, base, bits)?;
            observe_physical_pointer_load(g, uf, dma, reach, base, loaded, bits)?;
            if bits < 64 { g.bv_zext(loaded, 64) } else { loaded }
        };
        return Ok(Some(CoreVal::Scalar(result)));
    }
    let profile = pod_checked_profile(pod)?;
    let features = if primitive.runtime_variants.is_empty() { None } else {
        let observed = uf.record(g, "cinch_cpu_features", &[], SemTy::Bv(64));
        uf.public_observations.insert(observed);
        Some(observed)
    };
    let mut pending = reach;
    let result_bits = match primitive.res { A::Int { bits, .. } => bits.max(64), _ =>
        return Err("actual primitive dispatch has no supported scalar result".into()) };
    let mut result = g.bv_const(u16::try_from(result_bits).map_err(|_| "primitive result is too wide")?, 0);
    // Exactly the production wrapper's ordered subset tests and baseline
    // fallback, using its one stable, unconstrained actual runtime probe.
    for variant in &primitive.runtime_variants {
        let mask = g.bv_const(64, u128::from(variant.required_isa));
        let selected = g.bv_and(features.expect("retained dispatch has a probe"), mask);
        let available = g.bv_eq(selected, mask);
        let taken = g.and(pending, available);
        let value = if vector_candidate {
            lower_actual_vector_primitive_body(g, pod, primitive, variant.body_index, variant.required_isa,
                &variant.llvm_features, true, arguments, taken, dma, uf)?
        } else { lower_actual_pure_primitive_body(g, primitive, variant.body_index, arguments, taken, uf)? };
        result = g.ite(taken, value, result);
        let unavailable = g.not(available);
        pending = g.and(pending, unavailable);
    }
    let selected_features = crate::isa::llvm_target_features(&profile.arch, primitive.required_isa).unwrap_or_default();
    let value = if vector_candidate {
        lower_actual_vector_primitive_body(g, pod, primitive, primitive.selected, primitive.required_isa,
            &selected_features, false, arguments, pending, dma, uf)?
    } else { lower_actual_pure_primitive_body(g, primitive, primitive.selected, arguments, pending, uf)? };
    result = g.ite(pending, value, result);
    Ok(Some(CoreVal::Scalar(result)))
}

fn lower_checked_vector_call(g: &mut SemGraph, name: &str, arguments: &[CoreVal],
    reach: NodeId, dma: &mut DmaMem, pod: PodContext<'_>,
    uf: &mut UfRegistry) -> Result<Option<CoreVal>, String> {
    use super::vector_memory::{self, PrimitiveBodySelection, PrimitiveEmissionContext};
    let Some(request) = uf.physical.vector_requests.iter().find(|request| request.unit == name).cloned() else {
        return lower_actual_primitive_dispatch(g, name, arguments, reach, dma, pod, uf);
    };
    let program = pod_actual_program(pod)?;
    let definition = pod_checked_definition(pod, &crate::core::GlobalId(name.to_owned().into()))?;
    let profile = pod_checked_profile(pod)?;
    let primitive = program.prims.iter().find(|primitive| primitive.unit == name)
        .ok_or("vector application has no actual checked primitive plan")?;
    if definition.arity() != arguments.len() || arguments.len() != 3 {
        return Err("actual vector application ABI arity mismatch".into());
    }
    let base = physical_word(g, &arguments[0])?;
    check_physical_ghost_mutation(uf, base)?;
    let length = physical_word(g, &arguments[1])?;
    let key_word = physical_word(g, &arguments[2])?;
    let key = g.bv_trunc(key_word, 32);
    let layout = crate::codegen::target_datalayout(profile).ok_or("selected vector target has no production data layout")?;
    let features = crate::isa::llvm_target_features(&profile.arch, primitive.required_isa).unwrap_or_default();
    let actual_emission = pod_native_primitive_body_emission(pod, primitive,
        primitive.selected, primitive.required_isa, false)?;
    let streaming = actual_emission.streaming_body_attribute();
    let domain = if uf.physical.enabled { "cinch-actual-exclusive-physical-span@1" }
        else { vector_memory::RAW_MODULAR_MEMORY_DOMAIN_ID };
    let emission = PrimitiveEmissionContext { profile, data_layout: layout, llvm_features: &features,
        streaming_body_attribute: streaming, memory_domain_identity: domain };
    let body = primitive.bodies.get(primitive.selected).ok_or("vector application selected body is absent")?;
    let mut store = super::EvidenceStore::from_env().with_shared_memory();
    let returned = if uf.physical.enabled {
        physical_runtime_authority(pod.source, pod.production, uf)?;
        // Revalidate the actual selected archive at the sealed range boundary,
        // without rehashing the archive for every scalar atomic operation.
        pod_runtime_abi(pod)?.physical_runtime()?;
        let plan = vector_memory::plan_selected_primitive(program, name,
            PrimitiveBodySelection::Selected, &emission, request.policy)?;
        let certificate = plan.plan.certify_with_store(&mut store, profile.replay_only)?;
        if !certificate.matches(&body.fragment, &plan.actual_abi) {
            return Err("physical vector certificate does not match the actual selected payload/profile/ABI".into());
        }
        // The entire supplied region must be readable and writable. Logical
        // Bytes metadata or an arbitrary capacity parameter cannot justify it.
        let capacity = length;
        let watch = g.bv_const(64, 0);
        let previous = dma.read_byte(g, uf, watch)?;
        let application = certificate.instantiate_byte(g, reach, base, length, capacity, key, watch, previous);
        let span = certify_physical_span(g, uf, dma, reach, base, length, capacity,
            application.required_domain, certificate.binding())?;
        if span.runtime != PHYSICAL_RUNTIME_PIN || span.memory_prestate != dma.writes.len()
            || uf.physical.runtime_archive != Some(span.runtime_archive)
            || span.raw_epoch != dma.raw_epoch || span.base != base || span.length != length
            || span.capacity != capacity || span.reach != reach || span.generations.is_empty()
            || span.receipt.tier != super::TrustTier::KernelCert {
            return Err("physical vector application has a stale or unrelated live-span witness".into());
        }
        let result = application.returned_prefix;
        dma.writes.push(DmaWrite::PhysicalVectorXor { reach, base, length, capacity, key, certificate, span });
        result
    } else {
        let plan = vector_memory::plan_raw_selected_primitive(program, name,
            PrimitiveBodySelection::Selected, &emission, request.policy)?;
        let certificate = plan.plan.certify_with_store(&mut store, profile.replay_only)?;
        if !certificate.matches(&body.fragment, &plan.actual_abi) {
            return Err("raw vector certificate does not match the actual selected payload/profile/ABI".into());
        }
        let result = certificate.processed_prefix(g, length);
        dma.writes.push(DmaWrite::RawVectorXor { reach, base, length, key, certificate, span: None });
        result
    };
    dma.raw_epoch = dma.raw_epoch.checked_add(1).ok_or("raw content epoch supply exhausted")?;
    Ok(Some(CoreVal::Scalar(returned)))
}

/// The request is a law to prove about actual selected implementations, never
/// an authority token. Physical and total modular domains stay distinct.
pub fn build_core_vector_assertion_obligation_with_context(
    context: &CheckedCoreAssertionContext<'_>, function_name: &str,
    physical: bool, requests: &[CoreVectorProofRequest],
) -> Result<Obligation, String> {
    let target = context.target().ok_or("checked vector assertion has no selected target")?;
    let word_bits = u16::try_from(target.word_size).map_err(|_| "vector target word size exceeds u16")?;
    build_core_assertion_obligation_impl(context.program(), function_name, word_bits,
        Some(context), None, physical, requests, None, None, CoreActivationContract::AllAmbientStates)
}

#[crate::grows_stack]
fn physical_type_contains(ty: &Ty, owner: &Ty) -> bool {
    if ty == owner { return true; }
    match ty {
        Ty::Adt(_, arguments) | Ty::Tuple(arguments) =>
            arguments.iter().any(|argument| physical_type_contains(argument, owner)),
        _ => false,
    }
}

#[crate::grows_stack]
fn physical_handles(value: &CoreVal, headers: &mut Vec<usize>, addresses: &mut Vec<NodeId>) {
    match value {
        CoreVal::PhysicalAtomic(index) => headers.push(*index),
        CoreVal::Scalar(address) => addresses.push(*address),
        CoreVal::Aggregate { fields, .. } | CoreVal::NativeAggregate { fields, .. } => {
            for field in fields { physical_handles(field, headers, addresses); }
        }
        CoreVal::Conditional { yes, no, .. } => {
            physical_handles(yes, headers, addresses);
            physical_handles(no, headers, addresses);
        }
        CoreVal::Struct { fields, .. } => addresses.extend(fields.iter().map(|(_, _, node)| *node)),
        CoreVal::BoundFunction { captured, .. } => {
            for value in captured { physical_handles(value, headers, addresses); }
        }
        CoreVal::Dictionary { arguments, .. } => {
            for value in arguments { physical_handles(value, headers, addresses); }
        }
        _ => {}
    }
}

fn bind_physical_owner(g: &mut SemGraph, uf: &mut UfRegistry,
    _source: Option<&CheckedCoreAssertionContext<'_>>, identity: &crate::core::GlobalId,
    fields: &[CoreVal], reach: NodeId, dma: &DmaMem,
    production: Option<&crate::driver::CountedProgramView<'_>>) -> Result<(), String> {
    if !uf.physical.enabled { return Ok(()); }
    let selected = if let Some(request) = &uf.physical.protocol_request {
        let production = production.ok_or("concurrent protocol request has no actual post-count view")?;
        production.original_unit(identity)? == &request.owner_constructor
    } else { false };
    // A wrapper around an already formed owner is not a new owner. Identify
    // disjoint header/resource fields from the actual constructor application.
    let mut headers = Vec::new();
    let mut addresses = Vec::new();
    let mut header_field = false;
    let mut resource_field = false;
    for field in fields {
        let mut field_headers = Vec::new();
        let mut field_addresses = Vec::new();
        physical_handles(field, &mut field_headers, &mut field_addresses);
        let contains_allocation = uf.physical.pointers.iter()
            .any(|origin| field_addresses.contains(&origin.value));
        if !field_headers.is_empty() && !contains_allocation {
            header_field = true;
            headers.extend(field_headers);
        }
        resource_field |= contains_allocation;
        addresses.extend(field_addresses);
    }
    let generations: Vec<_> = uf.physical.pointers.iter().filter(|origin|
        addresses.contains(&origin.value)).map(|origin| origin.generation).collect();
    headers.sort_unstable();
    headers.dedup();
    if !header_field || !resource_field {
        if selected {
            return Err("requested actual protocol owner has no complete header/resource field binding".into());
        }
        return Ok(());
    }
    if headers.len() != 1 {
        return Err("physical owner has no single authenticated header generation".into());
    }
    let production = production.ok_or(
        "physical owner requires the actual post-count program, collector and ownership boundary")?;
    let program = physical_counted_program(production)?;
    let original = production.original_unit(identity)?;
    let actual = production.definition(identity)?;
    if actual.ctor.is_none() || actual.repr.params.len() != fields.len() {
        return Err("physical owner fields differ from the actual counted constructor".into());
    }
    if production.source_header().is_exported(original)? {
        return Err("a publicly forgeable constructor cannot establish a physical lease owner".into());
    }
    let constructor = production.constructor(identity)?;
    let mut owner_type = &constructor.scheme().ty;
    while let Ty::Fun(_, _, _, result) | Ty::Pi { cod: result, .. } = owner_type {
        owner_type = result;
    }
    let owner_type = production.source_header().unifier().zonk(owner_type);
    let header = headers[0];
    let cell = uf.physical.atomics.get(header).ok_or("physical constructor header generation is absent")?;
    // Ownership is derived from allocations performed in the actual factory
    // activation returning this owner, not every pointer stored in its state.
    // Caller-created RouterFrozen/StaticBundle fields remain independent borrows.
    let mut factory_scope = None;
    for (scope, function) in uf.physical.frames.iter().rev() {
        if !cell.scopes.contains(scope) { continue; }
        let returned = production.source_header().unifier().zonk(production.return_type(function)?);
        if !physical_type_contains(&returned, &owner_type) { continue; }
        if uf.physical.allocations.iter().any(|allocation|
            generations.contains(&allocation.generation) && allocation.scopes.contains(scope)) {
            factory_scope = Some(*scope);
            break;
        }
    }
    let scope = factory_scope.ok_or("owner constructor has no actual allocation-producing source factory activation")?;
    let already_bound = cell.owner_bound;
    let header_generation = cell.generation;
    let zero = g.bv_const(64, 0);
    let initialized = g.bv_eq(cell.value, zero);
    let retained = cell.retained;
    if already_bound.is_none() {
        let valid = g.and(initialized, retained);
        let one = g.bv_const(64, 1);
        let unpublished = g.bv_eq(cell.references, one);
        let valid = g.and(valid, unpublished);
        physical_fault(g, uf, reach, valid);
    }
    let factory = uf.physical.frames.iter().find(|(activation, _)| *activation == scope)
        .map(|(_, function)| function).ok_or("physical factory activation is absent")?;
    let factory_original = production.original_unit(factory)?;
    let origin = physical_origin(format_args!("{:?}", (production.profile(), actual,
        constructor.scheme(), owner_type, factory_original, production.scheme(factory)?,
        &program.borrowed, &program.lent_entries,
        production.boundary().map(|boundary| (boundary.modules, boundary.imported, boundary.closed)))));
    let mut allocation_generations = Vec::new();
    for allocation in &mut uf.physical.allocations {
        if generations.contains(&allocation.generation) && allocation.scopes.contains(&scope) {
            allocation_generations.push(allocation.generation);
            match allocation.owner {
                None => allocation.owner = Some((header, reach)),
                Some((previous, bound)) if previous == header =>
                    allocation.owner = Some((header, g.or(bound, reach))),
                Some(_) => return Err("one allocation generation is bound to different physical owner headers".into()),
            }
        }
    }
    uf.physical.atomics[header].owner_bound =
        Some(already_bound.map_or(reach, |bound| g.or(bound, reach)));
    uf.physical.atomics[header].owner_constructor = Some(identity.clone());
    physical_event(uf, dma, reach, origin, PhysicalEffect::Owner {
        constructor: identity.clone(), factory_scope: scope, header_generation, allocation_generations });
    Ok(())
}

fn observe_physical_lease_atomic(g: &mut SemGraph, uf: &mut UfRegistry,
    index: usize, reach: NodeId, operation: crate::sync_prim::AtomicOp,
    operands: &[NodeId], before: NodeId, result: NodeId) -> Result<(), String> {
    use crate::sync_prim::AtomicOp;
    let cell = uf.physical.atomics[index].clone();
    let Some(bound) = cell.owner_bound else { return Ok(()); };
    let active = g.and(reach, bound);
    let zero = g.bv_const(64, 0);
    let one = g.bv_const(64, 1);
    let retired = g.bv_const(64, 1u128 << 63);
    let maximum = g.bv_const(64, (1u128 << 63) - 1);
    let acqrel = g.bv_const(64, 3);
    let acquire = g.bv_const(64, 1);
    match operation {
        AtomicOp::Load => {
            let valid = g.bv_eq(operands[0], acquire);
            physical_fault(g, uf, active, valid);
        }
        AtomicOp::Cas => {
            let success = g.bv_eq(result, one);
            let acquired = g.and(active, success);
            let old_retired = g.bv_and(before, retired);
            let live = g.bv_eq(old_retired, zero);
            let maximal = g.bv_eq(before, maximum);
            let room = g.not(maximal);
            let increment = g.bv_add(before, one);
            let exact = g.bv_eq(operands[1], increment);
            let expected = g.bv_eq(operands[0], before);
            let count = g.and(room, exact);
            let count = g.and(count, expected);
            let valid = g.and(live, count);
            physical_fault(g, uf, acquired, valid);
            let success_order = g.bv_eq(operands[2], acqrel);
            let failure_order = g.bv_eq(operands[3], acquire);
            let valid_order = g.and(success_order, failure_order);
            physical_fault(g, uf, active, valid_order);
            let held = g.bv_add(cell.held, one);
            uf.physical.atomics[index].held = g.ite(acquired, held, cell.held);
        }
        AtomicOp::FetchSub => {
            let delta = g.bv_eq(operands[0], one);
            let order = g.bv_eq(operands[1], acqrel);
            let held = g.bv_ult(zero, cell.held);
            let valid = g.and(delta, order);
            let valid = g.and(valid, held);
            physical_fault(g, uf, active, valid);
            let remaining = g.bv_sub(cell.held, one);
            uf.physical.atomics[index].held = g.ite(active, remaining, cell.held);
            let last = g.bv_const(64, (1u128 << 63) | 1);
            let last = g.bv_eq(before, last);
            let reclaiming = g.and(active, last);
            let scope = uf.physical.frames.last().ok_or("final release has no actual source activation")?.0;
            uf.physical.atomics[index].reclaimers.push((scope, reclaiming));
        }
        AtomicOp::FetchOr => {
            let mask = g.bv_eq(operands[0], retired);
            let order = g.bv_eq(operands[1], acqrel);
            let valid = g.and(mask, order);
            physical_fault(g, uf, active, valid);
            let empty = g.bv_eq(before, zero);
            let reclaiming = g.and(active, empty);
            let scope = uf.physical.frames.last().ok_or("retirement has no actual source activation")?.0;
            uf.physical.atomics[index].reclaimers.push((scope, reclaiming));
        }
        _ => {
            let invalid = g.bool_const(false);
            physical_fault(g, uf, active, invalid);
        }
    }
    Ok(())
}

fn finish_physical_leases(g: &mut SemGraph, uf: &mut UfRegistry) {
    let zero = g.bv_const(64, 0);
    let obligations: Vec<_> = uf.physical.atomics.iter().filter_map(|cell| {
        cell.owner_bound.map(|bound| (bound, g.bv_eq(cell.held, zero)))
    }).collect();
    for (bound, balanced) in obligations { physical_fault(g, uf, bound, balanced); }
    let retired = g.bv_const(64, 1u128 << 63);
    let one = g.bv_const(64, 1);
    let cleanup: Vec<_> = uf.physical.allocations.iter().filter_map(|allocation| {
        allocation.owner.map(|(header, bound)| {
            let retired_empty = g.bv_eq(uf.physical.atomics[header].value, retired);
            let required = g.and(bound, retired_empty);
            let exact = g.bv_eq(allocation.reclaim_attempts, one);
            (required, exact)
        })
    }).collect();
    for (required, exact) in cleanup { physical_fault(g, uf, required, exact); }
}


fn check_physical_ghost_mutation(uf: &UfRegistry, address: NodeId) -> Result<(), String> {
    let Some(floor) = uf.proof_allocation_floor else { return Ok(()); };
    let mut known = false;
    for origin in uf.physical.pointers.iter().filter(|origin| origin.value == address) {
        known = true;
        if origin.generation < floor {
            return Err("erased source proof cannot mutate a caller allocation generation".into());
        }
    }
    if !known { return Err("erased source proof has no fresh destination provenance for raw mutation".into()); }
    Ok(())
}

fn observe_physical_scalar_result(g: &mut SemGraph, uf: &mut UfRegistry,
    operation: PrimOp, arguments: &[NodeId], result: NodeId, reach: NodeId) {
    if !uf.physical.enabled || g.ty(result) != SemTy::Bv(64) { return; }
    let preserved = match operation {
        PrimOp::Arith { ty: Scalar::I64 | Scalar::U64, op: crate::core::ArithOp::Add, .. }
            if arguments.len() == 2 => Some(&arguments[..]),
        PrimOp::Arith { ty: Scalar::I64 | Scalar::U64, op: crate::core::ArithOp::Sub, .. }
            if arguments.len() == 2 => Some(&arguments[..1]),
        PrimOp::Conv { from: Scalar::I64 | Scalar::U64, to: Scalar::I64 | Scalar::U64, .. }
            if arguments.len() == 1 => Some(&arguments[..]),
        _ => None,
    };
    let Some(preserved) = preserved else { return; };
    let origins = uf.physical.pointers.iter().filter(|origin| preserved.contains(&origin.value))
        .map(|origin| (origin.generation, origin.reach)).collect::<Vec<_>>();
    for (generation, valid) in origins {
        let active = g.and(reach, valid);
        if let Some(origin) = uf.physical.pointers.iter_mut()
            .find(|origin| origin.value == result && origin.generation == generation) {
            origin.reach = g.or(origin.reach, active);
        } else {
            uf.physical.pointers.push(PhysicalPointerOrigin { value: result, generation, reach: active });
        }
    }
}

fn observe_physical_conditional(g: &mut SemGraph, uf: &mut UfRegistry,
    condition: NodeId, yes: NodeId, no: NodeId, result: NodeId) {
    if !uf.physical.enabled || g.ty(result) != SemTy::Bv(64) { return; }
    let inverse = g.not(condition);
    let origins = uf.physical.pointers.iter().filter_map(|origin| {
        if origin.value == yes { Some((origin.generation, origin.reach, condition)) }
        else if origin.value == no { Some((origin.generation, origin.reach, inverse)) }
        else { None }
    }).collect::<Vec<_>>();
    for (generation, valid, branch) in origins {
        let valid = g.and(valid, branch);
        if let Some(origin) = uf.physical.pointers.iter_mut()
            .find(|origin| origin.value == result && origin.generation == generation) {
            origin.reach = g.or(origin.reach, valid);
        } else {
            uf.physical.pointers.push(PhysicalPointerOrigin { value: result, generation, reach: valid });
        }
    }
}

include!("physical_rc_protocol.rs");
include!("physical_tasks.rs");
