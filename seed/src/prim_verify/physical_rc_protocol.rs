// Included by physical_lease.rs. These are observations of the existing Core
// evaluator, not an interpreter or an allocator. In particular a parent's Dup
// does not duplicate its children: only its actual last Drop releases them.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PhysicalCountedHandle {
    Atomic(usize),
    Block(usize),
}

#[derive(Clone, Debug)]
struct PhysicalCountedChild {
    handle: PhysicalCountedHandle,
    reach: NodeId,
}

#[derive(Clone, Debug)]
struct PhysicalHeapBlock {
    generation: u64,
    references: NodeId,
    shared: NodeId,
    live: NodeId,
    children: Vec<PhysicalCountedChild>,
    closure_source: Option<PhysicalClosureSource>,
    // Exact counted worker identity; never a copied type/body or callee formal.
    closure_worker: Option<crate::core::GlobalId>,
    // Authentic supplied Source-arrow prefix; captures remain in the closure value.
    partial_source: Option<PhysicalPartialApplication>,
}

#[derive(Debug)]
struct PhysicalFrameToken {
    scope: Option<u64>,
}

#[derive(Clone, Debug)]
struct PhysicalFrameEntry {
    scope: u64,
    // Baselines are observations, never permissions from ARC borrowed modes.
    leases: Vec<NodeId>,
    brackets: Vec<usize>,
    callback: bool,
}

#[crate::grows_stack]
fn physical_counted_children(g: &mut SemGraph, uf: &UfRegistry, value: &CoreVal, class: Class,
    reach: NodeId, children: &mut Vec<PhysicalCountedChild>) -> Result<(), String> {
    if class.is_param() {
        return Err("physical RC requires the actual resolved post-collector class".into());
    }
    if !matches!(class, Class::Obj | Class::TObj) { return Ok(()); }
    match value {
        CoreVal::Natural(observation) if class == Class::TObj
            && physical_natural_literal_is_immediate(g, uf, observation)? => {}
        CoreVal::Dictionary { .. } if physical_dictionary_is_immortal(g, uf, value)? => {}
        CoreVal::PhysicalAtomic(index) => children.push(PhysicalCountedChild {
            handle: PhysicalCountedHandle::Atomic(*index), reach }),
        CoreVal::Aggregate { block: Some(index), .. }
        | CoreVal::NativeAggregate { block: Some(index), .. } => children.push(PhysicalCountedChild {
            handle: PhysicalCountedHandle::Block(*index), reach }),
        CoreVal::BoundFunction { block: Some(index), .. } => children.push(PhysicalCountedChild {
            handle: PhysicalCountedHandle::Block(*index), reach }),
        CoreVal::Aggregate { block: None, fields, .. } if fields.is_empty() => {
            // Actual nullary constructors are immortal static blocks.
        }
        CoreVal::Conditional { condition, yes, no } => {
            let yes_reach = g.and(reach, *condition);
            let not_condition = g.not(*condition);
            let no_reach = g.and(reach, not_condition);
            physical_counted_children(g, uf, yes, class, yes_reach, children)?;
            physical_counted_children(g, uf, no, class, no_reach, children)?;
        }
        CoreVal::Aggregate { .. } => return Err(
            "counted aggregate has no actual boxed-constructor generation or pointer-tag projection".into()),
        CoreVal::Function(_) => {
            // Actual global function closures are immortal static blocks.
        }
        _ => return Err(format!(
            "counted value lacks its actual allocation, tagged-immediate or immortal producer: {value:?}")),
    }
    Ok(())
}

fn physical_counted_program<'a>(production: &'a crate::driver::CountedProgramView<'_>)
    -> Result<&'a Program, String> {
    if !production.profile().reclaim {
        return Err("retained-header proof requires the actual reclaiming production profile".into());
    }
    Ok(production.program())
}

fn register_physical_block(g: &mut SemGraph, uf: &mut UfRegistry,
    definition: &FnDef, arguments: &[CoreVal], reach: NodeId,
    production: Option<&crate::driver::CountedProgramView<'_>>, dma: &DmaMem)
    -> Result<Option<usize>, String> {
    if !uf.physical.enabled { return Ok(None); }
    let production = production.ok_or(
        "physical constructor requires the actual post-count program and collector provenance")?;
    let program = physical_counted_program(production)?;
    if !program.fns.iter().any(|actual| std::ptr::eq(actual, definition))
        || definition.ctor.is_none() || arguments.len() != definition.arity()
        || definition.repr.params.len() != arguments.len() {
        return Err("physical constructor is not borrowed from the actual counted program".into());
    }
    let origin = production.origins().origin(&definition.id)
        .ok_or("boxed constructor has no actual collector copy decision")?;
    if origin.residual() != &definition.id {
        return Err("boxed constructor collector identity differs from the actual body".into());
    }
    let Some(result) = definition.repr.result else {
        return Err("physical constructor has no actual result representation".into());
    };
    if result.is_param() {
        return Err("physical constructor retains an unresolved result class".into());
    }
    if !matches!(result, Class::Obj | Class::TObj) || arguments.is_empty() {
        return Ok(None);
    }
    if result == Class::TObj {
        return Err("pointer-tagged constructor requires its actual allocation/forwarded-field projection".into());
    }
    if uf.physical.runtime_archive.is_none() {
        return Err("boxed-constructor generation has no authenticated selected runtime artifact".into());
    }
    let mut children = Vec::new();
    for (argument, class) in arguments.iter().zip(&definition.repr.params) {
        physical_counted_children(g, uf, argument, *class, reach, &mut children)?;
    }
    for child in &children {
        let live = match child.handle {
            PhysicalCountedHandle::Atomic(index) => uf.physical.atomics.get(index)
                .ok_or("constructor child has a foreign atomic generation")?.retained,
            PhysicalCountedHandle::Block(index) => uf.physical.blocks.get(index)
                .ok_or("constructor child has a foreign block generation")?.live,
        };
        physical_fault(g, uf, child.reach, live);
    }
    let generation = physical_next_generation(uf)?;
    let index = uf.physical.blocks.len();
    let references = g.bv_const(64, 1);
    let shared = g.bool_const(false);
    uf.physical.blocks.push(PhysicalHeapBlock { generation, references, shared,
        live: reach, children, closure_source: None, closure_worker: None, partial_source: None });
    let origin = physical_origin(format_args!("{:?}",
        (production.profile(), definition, origin.original(), origin.classes(),
         &program.borrowed, &program.lent_entries)));
    physical_event(uf, dma, reach, origin, PhysicalEffect::ConstructBlock { generation });
    Ok(Some(index))
}

// Core::Lam's actual producer allocates a closure with three raw metadata
// words and precisely the worker's captured-parameter prefix. The metadata
// below describes that producer; it does not flatten closure aliases into
// references to their children.
fn register_physical_closure(g: &mut SemGraph, uf: &mut UfRegistry,
    definition: &FnDef, captures: &[CoreVal], reach: NodeId,
    production: Option<&crate::driver::CountedProgramView<'_>>, dma: &DmaMem)
    -> Result<Option<usize>, String> {
    if !uf.physical.enabled { return Ok(None); }
    let production = production.ok_or("physical closure requires actual counted capture provenance")?;
    let program = physical_counted_program(production)?;
    if !program.fns.iter().any(|actual| std::ptr::eq(actual, definition))
        || captures.len() > definition.arity()
        || definition.repr.params.len() != definition.arity() {
        return Err("closure capture prefix differs from its actual counted worker".into());
    }
    let origin = production.origins().origin(&definition.id)
        .ok_or("closure worker has no actual collector decision")?;
    if uf.physical.runtime_archive.is_none() {
        return Err("closure allocation has no authenticated selected runtime artifact".into());
    }
    let mut children = Vec::new();
    for (capture, class) in captures.iter().zip(&definition.repr.params) {
        physical_counted_children(g, uf, capture, *class, reach, &mut children)?;
    }
    for child in &children {
        let live = match child.handle {
            PhysicalCountedHandle::Atomic(index) => uf.physical.atomics.get(index)
                .ok_or("closure capture has a foreign atomic generation")?.retained,
            PhysicalCountedHandle::Block(index) => uf.physical.blocks.get(index)
                .ok_or("closure capture has a foreign block generation")?.live,
        };
        physical_fault(g, uf, child.reach, live);
    }
    let generation = physical_next_generation(uf)?;
    let index = uf.physical.blocks.len();
    let references = g.bv_const(64, 1);
    let shared = g.bool_const(false);
    uf.physical.blocks.push(PhysicalHeapBlock { generation, references, shared, live: reach,
        children, closure_source: None, closure_worker: Some(definition.id.clone()), partial_source: None });
    let origin = physical_origin(format_args!("{:?}",
        (production.profile(), definition, origin.original(), origin.classes(),
         &definition.repr.params[..captures.len()])));
    physical_event(uf, dma, reach, origin, PhysicalEffect::ConstructClosure {
        generation, worker: definition.id.clone(), captures: captures.len() });
    Ok(Some(index))
}

// Positive frame markers are not heap counts. Shared counts use the negative
// signed field instead, so their magnitude has its own representation limit.
// These are reached header-integrity obligations: the runtime arithmetic is
// unchecked, and an unbounded-resource assumption cannot license overflow.
fn physical_reference_count_domain(g: &mut SemGraph, references: NodeId,
    shared: NodeId, increment: bool) -> NodeId {
    let zero = g.bv_const(64, 0);
    let positive = g.bv_ult(zero, references);
    let local_maximum = g.bv_const(64, (crate::codegen::block::RC_FRAME_RELEASED - 1) as u128);
    let shared_maximum = g.bv_const(64, (-crate::codegen::block::RC_MIN) as u128);
    let maximum = g.ite(shared, shared_maximum, local_maximum);
    let representable = if increment { g.bv_ult(references, maximum) }
        else { g.bv_ule(references, maximum) };
    g.and(positive, representable)
}

// A child is counted once per containing block, not once per alias of that
// block. This worklist follows only the destructor edges of an actual last
// release. Raw DMA words are deliberately absent from the counted map.
fn physical_rc_handles(g: &mut SemGraph, uf: &mut UfRegistry,
    initial: Vec<PhysicalCountedChild>, increment: bool, dma: &DmaMem,
    origin: &str) -> Result<(), String> {
    let zero = g.bv_const(64, 0);
    let one = g.bv_const(64, 1);
    let mut pending = initial;
    while let Some(child) = pending.pop() {
        let (generation, before, live, shared) = match child.handle {
            PhysicalCountedHandle::Atomic(index) => {
                let cell = uf.physical.atomics.get(index)
                    .ok_or("counted Atomic generation is not in this execution")?;
                (cell.generation, cell.references, cell.retained, cell.shared)
            }
            PhysicalCountedHandle::Block(index) => {
                let block = uf.physical.blocks.get(index)
                    .ok_or("counted constructor generation is not in this execution")?;
                (block.generation, block.references, block.live, block.shared)
            }
        };
        let count_valid = physical_reference_count_domain(g, before, shared, increment);
        let valid = g.and(live, count_valid);
        physical_fault(g, uf, child.reach, valid);
        let next = if increment { g.bv_add(before, one) } else { g.bv_sub(before, one) };
        let after = g.ite(child.reach, next, before);
        let last = if increment { g.bool_const(false) } else {
            let last = g.bv_eq(before, one);
            g.and(child.reach, last)
        };
        let not_last = g.not(last);
        let retained = g.and(live, not_last);
        match child.handle {
            PhysicalCountedHandle::Atomic(index) => {
                let cell = &uf.physical.atomics[index];
                // Header reclamation is separate from retirement of its DMA.
                // Dropping an owner never manufactures a lease release.
                let no_pin = g.bv_eq(cell.held, zero);
                physical_fault(g, uf, last, no_pin);
                uf.physical.atomics[index].references = after;
                uf.physical.atomics[index].retained = retained;
            }
            PhysicalCountedHandle::Block(index) => {
                let block = &mut uf.physical.blocks[index];
                block.references = after;
                block.live = retained;
                if !increment {
                    for field in &block.children {
                        let active = g.and(last, field.reach);
                        pending.push(PhysicalCountedChild { handle: field.handle, reach: active });
                    }
                }
            }
        }
        physical_event(uf, dma, child.reach, origin.into(), PhysicalEffect::ReferenceCount {
            generation, increment, before, after, shared, final_release: last });
    }
    Ok(())
}

fn physical_rc_step(g: &mut SemGraph, uf: &mut UfRegistry,
    value: &CoreVal, class: Class, increment: bool, reach: NodeId,
    production: &crate::driver::CountedProgramView<'_>, dma: &DmaMem)
    -> Result<(), String> {
    if !uf.physical.enabled { return Ok(()); }
    let program = physical_counted_program(production)?;
    let mut children = Vec::new();
    physical_counted_children(g, uf, value, class, reach, &mut children)?;
    let origin = physical_origin(format_args!("{:?}",
        (production.profile(), &program.borrowed, &program.lent_entries,
         production.boundary().map(|boundary|
             (boundary.modules, boundary.imported, boundary.closed)), class, increment)));
    physical_rc_handles(g, uf, children, increment, dma, &origin)
}

#[crate::grows_stack]
fn physical_rc_release(g: &mut SemGraph, uf: &mut UfRegistry,
    value: &CoreVal, moved: &[(&CoreVal, Class)], rest: &[(&CoreVal, Class)],
    reuse: bool, reach: NodeId, production: &crate::driver::CountedProgramView<'_>, dma: &DmaMem)
    -> Result<(), String> {
    physical_counted_program(production)?;
    if reuse {
        return Err("physical Reuse requires the actual allocation/forwarded-address projection".into());
    }
    if let CoreVal::Conditional { condition, yes, no } = value {
        let yes_reach = g.and(reach, *condition);
        let not_condition = g.not(*condition);
        let no_reach = g.and(reach, not_condition);
        physical_rc_release(g, uf, yes, moved, rest, false, yes_reach, production, dma)?;
        return physical_rc_release(g, uf, no, moved, rest, false, no_reach, production, dma);
    }
    let (CoreVal::Aggregate { block: Some(index), .. }
        | CoreVal::NativeAggregate { block: Some(index), .. }) = value else {
        return Err("physical Release requires the actual constructor block generation".into());
    };
    let block = uf.physical.blocks.get(*index)
        .ok_or("physical Release block generation is absent")?;
    let generation = block.generation;
    let before = block.references;
    let live = block.live;
    let shared_header = block.shared;
    let one = g.bv_const(64, 1);
    let zero = g.bv_const(64, 0);
    let positive = g.bv_ult(zero, before);
    let valid = g.and(live, positive);
    physical_fault(g, uf, reach, valid);
    let unique_count = g.bv_eq(before, one);
    let local = g.not(shared_header);
    let unique = if production.profile().rc_debug { g.bool_const(false) }
        else { g.and(unique_count, local) };
    let unique_reach = g.and(reach, unique);
    let not_unique = g.not(unique);
    let shared_reach = g.and(reach, not_unique);
    // On the shared branch only the moved fields acquire new references;
    // the parent's remaining children stay owned by its surviving aliases.
    for (field, class) in moved {
        physical_rc_step(g, uf, field, *class, true, shared_reach, production, dma)?;
    }
    physical_rc_step(g, uf, value, Class::Obj, false, shared_reach, production, dma)?;
    // The unique branch transfers moved fields without a dup and releases
    // precisely the rest in the actual Release instruction.
    for (field, class) in rest {
        physical_rc_step(g, uf, field, *class, false, unique_reach, production, dma)?;
    }
    let current = uf.physical.blocks[*index].references;
    uf.physical.blocks[*index].references = g.ite(unique_reach, zero, current);
    let not_unique_reach = g.not(unique_reach);
    let remaining_live = uf.physical.blocks[*index].live;
    uf.physical.blocks[*index].live = g.and(remaining_live, not_unique_reach);
    let origin = physical_origin(format_args!("{:?}",
        (production.profile(), generation, &production.program().borrowed,
         &production.program().lent_entries)));
    physical_event(uf, dma, reach, origin, PhysicalEffect::ReleaseBlock {
        generation, before, unique: unique_reach });
    Ok(())
}


fn enter_physical_frame(_g: &mut SemGraph, uf: &mut UfRegistry,
    function: &crate::core::GlobalId, _reach: NodeId, arguments: &[CoreVal])
    -> Result<PhysicalFrameToken, String> {
    if !uf.physical.enabled { return Ok(PhysicalFrameToken { scope: None }); }
    uf.physical.next_frame = uf.physical.next_frame.checked_add(1)
        .ok_or("physical source activation supply exhausted")?;
    let scope = uf.physical.next_frame;
    let mut brackets = Vec::new();
    let mut headers = Vec::new();
    let mut addresses = Vec::new();
    for argument in arguments {
        headers.clear();
        addresses.clear();
        physical_handles(argument, &mut headers, &mut addresses);
        for header in &headers {
            let cell = uf.physical.atomics.get(*header)
                .ok_or("frame argument has a foreign header generation")?;
            if cell.owner_bound.is_none() || brackets.contains(header) { continue; }
            let owner_payload = uf.physical.allocations.iter().any(|allocation|
                allocation.owner.is_some_and(|(owner, _)| owner == *header)
                && uf.physical.pointers.iter().any(|pointer|
                    pointer.generation == allocation.generation && addresses.contains(&pointer.value)));
            if owner_payload { brackets.push(*header); }
        }
    }
    let leases = uf.physical.atomics.iter().map(|cell| cell.held).collect();
    uf.physical.frame_entries.push(PhysicalFrameEntry { scope, leases, brackets, callback: false });
    uf.physical.frames.push((scope, function.clone()));
    Ok(PhysicalFrameToken { scope: Some(scope) })
}

fn enter_physical_callback(g: &mut SemGraph, uf: &mut UfRegistry,
    function: &crate::core::GlobalId, reach: NodeId, arguments: &[CoreVal])
    -> Result<PhysicalFrameToken, String> {
    let floor = uf.physical.frames.len();
    let token = enter_physical_frame(g, uf, function, reach, arguments)?;
    if token.scope.is_some() {
        uf.physical.frame_entries.last_mut().expect("entered actual callback").callback = true;
        uf.physical.callback_boundaries.push(floor);
    }
    Ok(token)
}

fn abort_physical_frame(uf: &mut UfRegistry, token: PhysicalFrameToken) -> Result<(), String> {
    if let Some(scope) = token.scope {
        if uf.physical.frames.last().map(|(active, _)| *active) != Some(scope)
            || uf.physical.frame_entries.last().map(|entry| entry.scope) != Some(scope) {
            return Err("physical frame stack does not match the actual failed activation".into());
        }
        if uf.physical.frame_entries.pop().expect("actual failed frame").callback {
            uf.physical.callback_boundaries.pop();
        }
        uf.physical.frames.pop();
    }
    Ok(())
}

fn exit_physical_frame(g: &mut SemGraph, uf: &mut UfRegistry,
    token: PhysicalFrameToken, reach: NodeId, result: &CoreVal) -> Result<(), String> {
    let Some(scope) = token.scope else { return Ok(()) };
    if uf.physical.frames.last().map(|(active, _)| *active) != Some(scope)
        || uf.physical.frame_entries.last().map(|entry| entry.scope) != Some(scope) {
        return Err("physical frame stack does not match the actual returning activation".into());
    }
    let entry = uf.physical.frame_entries.pop().expect("actual returning frame");
    let mut returned_addresses = Vec::new();
    let mut returned_headers = Vec::new();
    physical_escaping_values(uf, result, &mut returned_addresses, &mut returned_headers);
    for header in &entry.brackets {
        let held = uf.physical.atomics[*header].held;
        let baseline = entry.leases[*header];
        let balanced = g.bv_eq(held, baseline);
        physical_fault(g, uf, reach, balanced);
        if returned_headers.contains(header) {
            let invalid = g.bool_const(false);
            physical_fault(g, uf, reach, invalid);
        }
        for index in 0..uf.physical.pointers.len() {
            let pointer = &uf.physical.pointers[index];
            let escapes = returned_addresses.contains(&pointer.value)
                && uf.physical.allocations.iter().any(|allocation|
                    allocation.generation == pointer.generation
                    && allocation.owner.is_some_and(|(owner, _)| owner == *header));
            let provenance = pointer.reach;
            if escapes {
                let safe = g.not(provenance);
                physical_fault(g, uf, reach, safe);
            }
        }
    }
    if entry.callback { uf.physical.callback_boundaries.pop(); }
    uf.physical.frames.pop();
    Ok(())
}

// Only an actual private owner aggregate may carry its own addresses out.
// Merely returning an unrelated header beside a raw pointer is not a loan.
#[crate::grows_stack]
fn physical_contains_header(value: &CoreVal, index: usize) -> bool {
    match value {
        CoreVal::PhysicalAtomic(actual) => *actual == index,
        CoreVal::Aggregate { fields, .. } | CoreVal::NativeAggregate { fields, .. } =>
            fields.iter().any(|field| physical_contains_header(field, index)),
        CoreVal::Conditional { yes, no, .. } =>
            physical_contains_header(yes, index) || physical_contains_header(no, index),
        _ => false,
    }
}

#[crate::grows_stack]
fn physical_escaping_values(uf: &UfRegistry, value: &CoreVal,
    addresses: &mut Vec<NodeId>, headers: &mut Vec<usize>) {
    match value {
        CoreVal::Aggregate { constructor, fields, .. } => {
            if uf.physical.atomics.iter().enumerate().any(|(index, cell)|
                cell.owner_constructor.as_ref() == Some(constructor)
                && physical_contains_header(value, index)) {
                return;
            }
            for field in fields { physical_escaping_values(uf, field, addresses, headers); }
        }
        CoreVal::NativeAggregate { fields, .. } => {
            for field in fields { physical_escaping_values(uf, field, addresses, headers); }
        }
        CoreVal::PhysicalAtomic(index) => headers.push(*index),
        CoreVal::Scalar(address) => addresses.push(*address),
        CoreVal::Struct { fields, .. } =>
            addresses.extend(fields.iter().map(|(_, _, address)| *address)),
        CoreVal::Conditional { yes, no, .. } => {
            physical_escaping_values(uf, yes, addresses, headers);
            physical_escaping_values(uf, no, addresses, headers);
        }
        CoreVal::BoundFunction { captured, .. } => {
            for value in captured { physical_escaping_values(uf, value, addresses, headers); }
        }
        CoreVal::Dictionary { arguments, .. } => {
            for value in arguments { physical_escaping_values(uf, value, addresses, headers); }
        }
        _ => {}
    }
}

fn check_physical_pointer_store(g: &mut SemGraph, uf: &mut UfRegistry,
    reach: NodeId, destination: NodeId, value: NodeId) -> Result<(), String> {
    if !uf.physical.enabled { return Ok(()); }
    let sources: Vec<_> = uf.physical.pointers.iter().filter(|pointer| pointer.value == value)
        .map(|pointer| (pointer.generation, pointer.reach)).collect();
    for (generation, provenance) in sources {
        let Some((header, bound)) = uf.physical.allocations.iter().find(|allocation|
            allocation.generation == generation).and_then(|allocation| allocation.owner) else {
            continue;
        };
        let mut same_owner = g.bool_const(false);
        for pointer in uf.physical.pointers.iter().filter(|pointer| pointer.value == destination) {
            if uf.physical.allocations.iter().any(|allocation|
                allocation.generation == pointer.generation
                && allocation.owner.is_some_and(|(owner, _)| owner == header)) {
                same_owner = g.or(same_owner, pointer.reach);
            }
        }
        let active = g.and(reach, provenance);
        let active = g.and(active, bound);
        physical_fault(g, uf, active, same_owner);
    }
    Ok(())
}

// A Bubble returns the current activation. Its caller may still perform the
// actual enclosing bracket's release. Task acknowledgement is a distinct gate.
fn check_physical_abort_exit(g: &mut SemGraph, uf: &mut UfRegistry,
    reach: NodeId) -> Result<(), String> {
    if !uf.physical.enabled { return Ok(()); }
    let entry = uf.physical.frame_entries.last()
        .ok_or("cooperative abort has no actual activation boundary")?;
    let zero = g.bv_const(64, 0);
    for index in 0..uf.physical.atomics.len() {
        let cell = &uf.physical.atomics[index];
        let baseline = entry.leases.get(index).copied().unwrap_or(zero);
        let balanced = g.bv_eq(cell.held, baseline);
        let active = cell.owner_bound.map(|bound| g.and(reach, bound));
        if let Some(active) = active {
            let invalid = g.not(balanced);
            uf.faults.push(g.and(active, invalid));
        }
    }
    Ok(())
}

fn check_physical_task_ack(g: &mut SemGraph, uf: &mut UfRegistry,
    reach: NodeId) -> Result<(), String> {
    if !uf.physical.enabled { return Ok(()); }
    let zero = g.bv_const(64, 0);
    for index in 0..uf.physical.atomics.len() {
        let cell = &uf.physical.atomics[index];
        let released = g.bv_eq(cell.held, zero);
        let active = cell.owner_bound.map(|bound| g.and(reach, bound));
        if let Some(active) = active { physical_fault(g, uf, active, released); }
    }
    Ok(())
}

// This formula is checked at every actual transition. It does NOT license
// interference: the separate all-entry induction must first establish closure
// over the actual private owner, every transition, and every terminal callback
// path. No assumption of this invariant is inserted here.
fn physical_protocol_invariant(g: &mut SemGraph, value: NodeId, held: NodeId) -> NodeId {
    let maximum = g.bv_const(64, (1u128 << 63) - 1);
    let count = g.bv_and(value, maximum);
    let bounded = g.bv_ule(held, maximum);
    let accounted = g.bv_ule(held, count);
    g.and(bounded, accounted)
}

fn check_physical_protocol_step(g: &mut SemGraph, uf: &mut UfRegistry,
    index: usize, reach: NodeId, before: NodeId, after: NodeId, held_before: NodeId) {
    let cell = &uf.physical.atomics[index];
    let Some(bound) = cell.owner_bound else { return };
    let held_after = cell.held;
    let active = g.and(reach, bound);
    let before_valid = physical_protocol_invariant(g, before, held_before);
    physical_fault(g, uf, active, before_valid);
    let after_valid = physical_protocol_invariant(g, after, held_after);
    physical_fault(g, uf, active, after_valid);
    let retired = g.bv_const(64, 1u128 << 63);
    let old_retired = g.bv_and(before, retired);
    let new_retired = g.bv_and(after, retired);
    let maximum = g.bv_const(64, (1u128 << 63) - 1);
    let old_count = g.bv_and(before, maximum);
    let new_count = g.bv_and(after, maximum);
    let was_retired = g.bv_eq(old_retired, retired);
    let drains = g.bv_ule(new_count, old_count);
    let drains = g.implies(was_retired, drains);
    physical_fault(g, uf, active, drains);
    let retained_retirement = g.bv_ule(old_retired, new_retired);
    physical_fault(g, uf, active, retained_retirement);
}

/// A theorem target, not a permission or a caller-provided witness. The actual
/// private declaration, collector projection, base construction, complete
/// transition closure and all terminal paths must independently discharge it.
#[derive(Clone, Debug)]
pub struct CorePhysicalProtocolRequest {
    pub owner_constructor: crate::core::GlobalId,
}

#[derive(Clone, Debug)]
struct PhysicalPointerSlot {
    address: NodeId,
    generation: u64,
    reach: NodeId,
    memory_after: usize,
}

fn record_physical_pointer_store(g: &mut SemGraph, uf: &mut UfRegistry,
    dma: &DmaMem, reach: NodeId, destination: NodeId, value: NodeId, bits: u16)
    -> Result<(), String> {
    if !uf.physical.enabled || bits != 64 { return Ok(()); }
    if g.ty(destination) != SemTy::Bv(64) || g.ty(value) != SemTy::Bv(64) {
        return Err("pointer store requires the actual raw 64-bit operands".into());
    }
    // The real store must already have written these eight chronological byte
    // events. A caller cannot record an origin beside unrelated memory.
    let start = dma.writes.len().checked_sub(8)
        .ok_or("pointer store is not backed by eight actual memory writes")?;
    for (offset, write) in dma.writes[start..].iter().enumerate() {
        let DmaWrite::Byte { reach: written_reach, address, value: byte } = write else {
            return Err("pointer store is not the actual chronological scalar store".into());
        };
        let expected_address = if offset == 0 { destination } else {
            let delta = g.bv_const(64, offset as u128);
            g.bv_add(destination, delta)
        };
        let shifted = if offset == 0 { value } else {
            let shift = g.bv_const(64, (offset * 8) as u128);
            g.bv_lshr(value, shift)
        };
        let expected_byte = g.bv_trunc(shifted, 8);
        if *written_reach != reach || *address != expected_address || *byte != expected_byte {
            return Err("pointer origin differs from the actual scalar store operands".into());
        }
    }
    for index in 0..uf.physical.pointers.len() {
        let origin = &uf.physical.pointers[index];
        if origin.value != value { continue; }
        let generation = origin.generation;
        let active = g.and(reach, origin.reach);
        uf.physical.pointer_slots.push(PhysicalPointerSlot { address: destination,
            generation, reach: active, memory_after: dma.writes.len() });
        physical_event(uf, dma, active, "actual retained pointer byte store".into(),
            PhysicalEffect::PointerStore { address: destination, value,
                generation, memory_after: dma.writes.len() });
    }
    Ok(())
}

fn physical_write_hits_byte(g: &mut SemGraph, write: &DmaWrite, address: NodeId) -> NodeId {
    match write {
        DmaWrite::Byte { reach, address: written, .. } => {
            let same = dma_address_equal(g, address, *written);
            g.and(*reach, same)
        }
        DmaWrite::Fill { reach, base, count, .. } => {
            let offset = g.bv_sub(address, *base);
            let inside = g.bv_ult(offset, *count);
            g.and(*reach, inside)
        }
        DmaWrite::Copy { reach, destination, count, .. } => {
            let offset = g.bv_sub(address, *destination);
            let inside = g.bv_ult(offset, *count);
            g.and(*reach, inside)
        }
        // Byte values still come exclusively from the existing TvMemory.
        // A vector may destroy pointer representation; absent an exact
        // preserved-pointer theorem we conservatively withdraw provenance.
        DmaWrite::CorePrefix { reach, domain, .. } => {
            let offset = g.bv_sub(address, domain.base);
            let after_start = g.bv_ule(domain.start, offset);
            let before_end = g.bv_ult(offset, domain.end);
            let inside = g.and(after_start, before_end);
            g.and(*reach, inside)
        }
        DmaWrite::CoreInductionPrefix { domain, through, .. } => {
            let offset = g.bv_sub(address, domain.base);
            let after_start = g.bv_ule(domain.start, offset);
            let before_end = g.bv_ult(offset, *through);
            g.and(after_start, before_end)
        }
        DmaWrite::PhysicalVectorXor { reach, .. } |
        DmaWrite::RawVectorXor { reach, .. } |
        DmaWrite::InterferenceBarrier { reach } => *reach,
    }
}

fn observe_physical_pointer_load(g: &mut SemGraph, uf: &mut UfRegistry,
    dma: &DmaMem, reach: NodeId, address: NodeId, result: NodeId, bits: u16)
    -> Result<(), String> {
    if !uf.physical.enabled || bits != 64 { return Ok(()); }
    if g.ty(address) != SemTy::Bv(64) || g.ty(result) != SemTy::Bv(64) {
        return Err("pointer load requires the actual raw 64-bit operands".into());
    }
    for index in 0..uf.physical.pointer_slots.len() {
        let slot = &uf.physical.pointer_slots[index];
        if slot.memory_after > dma.writes.len() {
            return Err("pointer provenance belongs to another memory chronology".into());
        }
        let generation = slot.generation;
        let same = dma_address_equal(g, address, slot.address);
        let known = g.and(slot.reach, same);
        let mut known = g.and(reach, known);
        // This is a last-writer provenance check, not an equality test against
        // an allocation address and not a second byte-value evaluator.
        for write in &dma.writes[slot.memory_after..] {
            let mut overwritten = g.bool_const(false);
            for byte in 0..8 {
                let offset = g.bv_const(64, byte);
                let byte_address = g.bv_add(address, offset);
                let hit = physical_write_hits_byte(g, write, byte_address);
                overwritten = g.or(overwritten, hit);
            }
            let untouched = g.not(overwritten);
            known = g.and(known, untouched);
        }
        if let Some(origin) = uf.physical.pointers.iter_mut()
            .find(|origin| origin.value == result && origin.generation == generation) {
            origin.reach = g.or(origin.reach, known);
        } else {
            uf.physical.pointers.push(PhysicalPointerOrigin { value: result, generation, reach: known });
        }
        physical_event(uf, dma, known, "actual retained pointer byte load".into(),
            PhysicalEffect::PointerLoad { address, value: result, generation,
                memory_after: dma.writes.len() });
    }
    Ok(())
}

// These premises are local to a simultaneous-induction sub-obligation. They
// are never world facts of an ordinary physical execution. A successful entry
// lemma is conditional and cannot by itself license caller interference.
#[derive(Clone, Debug)]
struct PhysicalProtocolInduction {
    header: usize,
    entry: crate::core::GlobalId,
    premises: Vec<NodeId>,
    proofs: Vec<(crate::core::GlobalId, String, NodeId, super::TrustReceipt)>,
}

fn physical_protocol_interference(g: &mut SemGraph, uf: &mut UfRegistry,
    index: usize, reach: NodeId, memory: &mut DmaMem) -> Result<(), String> {
    if !uf.physical.protocol_induction.as_ref().is_some_and(|step| step.header == index) {
        return Ok(());
    }
    let cell = uf.physical.atomics.get(index)
        .ok_or("protocol induction has a foreign header generation")?;
    let previous = cell.value;
    let held = cell.held;
    let observed = physical_fresh(g, uf, "protocol_induction_observation", SemTy::Bv(64));
    let invariant = physical_protocol_invariant(g, observed, held);
    let retired = g.bv_const(64, 1u128 << 63);
    let mask = g.bv_const(64, (1u128 << 63) - 1);
    let old_retired = g.bv_and(previous, retired);
    let new_retired = g.bv_and(observed, retired);
    let monotone = g.bv_ule(old_retired, new_retired);
    let old_count = g.bv_and(previous, mask);
    let new_count = g.bv_and(observed, mask);
    let already_retired = g.bv_eq(old_retired, retired);
    let draining = g.bv_ule(new_count, old_count);
    let draining = g.implies(already_retired, draining);
    let relation = g.and(invariant, monotone);
    let relation = g.and(relation, draining);
    let premise = g.implies(reach, relation);
    // Unknown concurrent writers are NOT a new initial-memory function.
    // Preserve the actual journal and refuse any later reached byte read
    // until real framed writer transitions discharge this barrier.
    memory.writes.push(DmaWrite::InterferenceBarrier { reach });
    let inactive = g.not(reach);
    for slot in &mut uf.physical.pointer_slots {
        slot.reach = g.and(slot.reach, inactive);
    }
    memory.raw_epoch = memory.raw_epoch.checked_add(1)
        .ok_or("actual interference memory chronology exhausted")?;
    uf.physical.protocol_induction.as_mut().expect("active actual induction").premises.push(premise);
    uf.physical.atomics[index].value = g.ite(reach, observed, previous);
    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum PhysicalProtocolEntryPolicy {
    Acquire,
    Release,
    Retire,
    Bracket,
}

#[derive(Clone, Debug)]
struct PhysicalProtocolEntryLemma {
    definition: crate::core::GlobalId,
    constructor: crate::core::GlobalId,
    implementation: String,
    header_generation: u64,
    policy: PhysicalProtocolEntryPolicy,
    assumptions: NodeId,
    receipt: super::TrustReceipt,
    invocations: Vec<PhysicalProtocolInvocation>,
    header_loop: Option<PhysicalHeaderLoopSchema>,
}

#[derive(Clone, Debug)]
struct PhysicalHeaderLoopSchema {
    definition: crate::core::GlobalId,
    header_generation: u64,
    borrowed_slots: Vec<usize>,
}

fn physical_observed_entry_policy(events: &[PhysicalEvent], generation: u64)
    -> Result<PhysicalProtocolEntryPolicy, String> {
    use crate::sync_prim::AtomicOp;
    let (mut acquire, mut release, mut retire) = (false, false, false);
    for event in events {
        if let PhysicalEffect::Atomic { generation: actual, operation, .. } = &event.effect {
            if *actual != generation { continue; }
            match operation {
                AtomicOp::Load => {}
                AtomicOp::Cas => acquire = true,
                AtomicOp::FetchSub => release = true,
                AtomicOp::FetchOr => retire = true,
                _ => return Err("actual owner entry has an operation outside the retained-header protocol".into()),
            }
        }
    }
    Ok(match (acquire, release, retire) {
        (true, false, false) => PhysicalProtocolEntryPolicy::Acquire,
        (false, true, false) => PhysicalProtocolEntryPolicy::Release,
        (false, false, true) => PhysicalProtocolEntryPolicy::Retire,
        _ => PhysicalProtocolEntryPolicy::Bracket,
    })
}

#[crate::grows_stack]
fn physical_backedge_argument(g: &mut SemGraph, expected: &CoreVal, actual: &CoreVal)
    -> Result<NodeId, String> {
    match (expected, actual) {
        (CoreVal::Conditional { condition: a, yes: ya, no: na },
         CoreVal::Conditional { condition: b, yes: yb, no: nb }) if a == b => {
            // A saved choice retains the actual selector AND both producers.
            // Do not collapse equal-looking debug values, swap branches or
            // infer custody from a conditional result's outer ABI class.
            let yes = physical_backedge_argument(g, ya, yb)?;
            let no = physical_backedge_argument(g, na, nb)?;
            Ok(g.and(yes, no))
        }
        (CoreVal::PhysicalAtomic(a), CoreVal::PhysicalAtomic(b)) => Ok(g.bool_const(a == b)),
        (CoreVal::Function(a), CoreVal::Function(b)) => Ok(g.bool_const(a == b)),
        (CoreVal::Natural(a), CoreVal::Natural(b))
            if a.identity == b.identity && a.word == b.word && a.beyond == b.beyond =>
            Ok(g.bool_const(true)),
        (CoreVal::Dictionary { instance: a, arguments: ca, native: Some(pa) },
         CoreVal::Dictionary { instance: b, arguments: cb, native: Some(pb) })
            if a == b && pa.0 == pb.0 && ca.len() == cb.len() => {
            let mut same = g.bool_const(true);
            for (a, b) in ca.iter().zip(cb) {
                let argument = physical_backedge_argument(g, a, b)?;
                same = g.and(same, argument);
            }
            Ok(same)
        }
        (CoreVal::BoundFunction { name: a, block: pa, captured: ca },
         CoreVal::BoundFunction { name: b, block: pb, captured: cb })
            if a == b && pa == pb && ca.len() == cb.len() => {
            let mut same = g.bool_const(true);
            for (a, b) in ca.iter().zip(cb) {
                let capture = physical_backedge_argument(g, a, b)?;
                same = g.and(same, capture);
            }
            Ok(same)
        }
        (CoreVal::PhysicalTask(a), CoreVal::PhysicalTask(b))
        | (CoreVal::PhysicalScope(a), CoreVal::PhysicalScope(b)) => Ok(g.bool_const(a == b)),
        (CoreVal::NativeAggregate { origin: a, tag: ta, block: pa, fields: fa },
         CoreVal::NativeAggregate { origin: b, tag: tb, block: pb, fields: fb })
            if a == b && ta == tb && pa == pb && fa.len() == fb.len() => {
            let mut same = g.bool_const(true);
            for (a, b) in fa.iter().zip(fb) {
                let field = physical_backedge_argument(g, a, b)?;
                same = g.and(same, field);
            }
            Ok(same)
        }
        (CoreVal::Scalar(a), CoreVal::Scalar(b)) if g.ty(*a) == g.ty(*b) => {
            Ok(if g.ty(*a) == SemTy::Bool { g.iff(*a, *b) } else { g.bv_eq(*a, *b) })
        }
        (CoreVal::Aggregate { constructor: a, block: pa, fields: fa, .. },
         CoreVal::Aggregate { constructor: b, block: pb, fields: fb, .. })
            if a == b && pa == pb && fa.len() == fb.len() => {
            let mut same = g.bool_const(true);
            for (a, b) in fa.iter().zip(fb) {
                let field = physical_backedge_argument(g, a, b)?;
                same = g.and(same, field);
            }
            Ok(same)
        }
        (CoreVal::Struct { layout_id: a, fields: fa }, CoreVal::Struct { layout_id: b, fields: fb })
            if a == b && fa.len() == fb.len() => {
            let mut same = g.bool_const(true);
            for ((offset_a, bits_a, value_a), (offset_b, bits_b, value_b)) in fa.iter().zip(fb) {
                if offset_a != offset_b || bits_a != bits_b {
                    return Err("actual protocol backedge changes an unboxed field layout".into());
                }
                let field = g.bv_eq(*value_a, *value_b);
                same = g.and(same, field);
            }
            Ok(same)
        }
        _ => Err(format!("protocol saved/backedge value lacks its actual argument/capture projection: expected {expected:?}, actual {actual:?}")),
    }
}

/// Prove one conditional safety/linearization lemma over the real counted
/// body. This is not a family certificate: neither a successful receipt here
/// nor the theorem request licenses interference in a normal caller.
#[allow(clippy::too_many_arguments)]
fn prove_actual_physical_protocol_entry(g: &mut SemGraph, definition: &FnDef,
    arguments: &[CoreVal], header: usize, reach: NodeId, memory: &DmaMem,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'_>, word_bits: u16,
    registry: &mut UfRegistry) -> Result<PhysicalProtocolEntryLemma, String> {
    use super::{Checker, Prover, ProverOutcome, TrustTier};
    let production = pod.production
        .ok_or("protocol entry induction requires the actual post-count production view")?;
    let program = physical_counted_program(production)?;
    if !program.fns.iter().any(|actual| std::ptr::eq(actual, definition))
        || definition.arity() != arguments.len() {
        return Err("protocol entry does not borrow the actual counted definition and argument slots".into());
    }
    let origin = production.origins().origin(&definition.id)
        .ok_or("protocol entry has no actual collector decision")?;
    let cell = registry.physical.atomics.get(header)
        .ok_or("protocol entry has no actual retained header generation")?;
    let constructor = cell.owner_constructor.clone()
        .ok_or("protocol entry has no actual private owner/base construction")?;
    let bound = cell.owner_bound.ok_or("protocol entry has no actual owner binding")?;
    let retained = cell.retained;
    let generation = cell.generation;
    if registry.physical.protocol_induction.is_some() {
        return Err("nested protocol induction requires its actual independently checked entry summary".into());
    }
    let saved = registry.clone();
    let isolated_header = arguments.len() == 1
        && matches!(arguments[0], CoreVal::PhysicalAtomic(actual) if actual == header)
        && production.borrowed_parameters(&definition.id)
            .is_some_and(|modes| modes == [true]);
    let result = (|| {
        // A byte-free one-header schema is independent of the sampled caller.
        // Prove it over arbitrary LIVE native counts, not a vacuous prefix
        // reach or factory snapshot. This is a logical entry precondition;
        // nothing is installed as normal-world ownership permission.
        let reach = if isolated_header { g.bool_const(true) } else { reach };
        let bound = if isolated_header { g.bool_const(true) } else { bound };
        let retained = if isolated_header { g.bool_const(true) } else { retained };
        if isolated_header {
            registry.world_facts.clear();
            registry.calls.clear();
            let references = physical_fresh(g, registry, "generic_native_header_references", SemTy::Bv(64));
            let shared = physical_fresh(g, registry, "generic_native_header_shared", SemTy::Bool);
            let zero = g.bv_const(64, 0);
            let maximum = g.bv_const(64, (1u128 << 34) - 1);
            let positive = g.bv_ult(zero, references);
            let bounded = g.bv_ule(references, maximum);
            registry.physical.input_domain = Some(g.and(positive, bounded));
            registry.physical.atomics[header].references = references;
            registry.physical.atomics[header].shared = shared;
            registry.physical.atomics[header].retained = retained;
            registry.physical.atomics[header].owner_bound = Some(bound);
        }
        let entry_references = registry.physical.atomics[header].references;
        let value = physical_fresh(g, registry, "protocol_entry_value", SemTy::Bv(64));
        let held = physical_fresh(g, registry, "protocol_entry_local_pins", SemTy::Bv(64));
        registry.physical.atomics[header].value = value;
        registry.physical.atomics[header].held = held;
        registry.physical.protocol_induction = Some(PhysicalProtocolInduction {
            header, entry: definition.id.clone(), premises: Vec::new(), proofs: Vec::new() });
        let event_floor = registry.physical.events.len();
        let fault_floor = registry.faults.len();
        let frame = enter_physical_frame(g, registry, &definition.id, reach, arguments)?;
        let mut step_memory = memory.clone();
        let terminals = lower_actual_core_loop_step(g, definition, arguments, reach, &mut step_memory,
            primitives, definitions, signatures, inlinable, pod, word_bits, registry)?;
        let policy = physical_observed_entry_policy(&registry.physical.events[event_floor..], generation)?;
        let header_only = isolated_header
            && registry.physical.events[event_floor..].iter().all(|event| match event.effect {
                PhysicalEffect::Atomic { generation: actual, operation, .. } =>
                    actual == generation && matches!(operation, crate::sync_prim::AtomicOp::Load | crate::sync_prim::AtomicOp::Cas),
                PhysicalEffect::ReferenceCount { generation: actual, .. } => actual == generation,
                _ => false,
            });
        let invariant = physical_protocol_invariant(g, value, held);
        let domain = registry.physical.input_domain
            .ok_or("protocol induction has no actual caller input domain")?;
        let mut assumptions = g.and(domain, reach);
        assumptions = g.and(assumptions, bound);
        assumptions = g.and(assumptions, retained);
        assumptions = g.and(assumptions, invariant);
        let zero = g.bv_const(64, 0);
        let one = g.bv_const(64, 1);
        if matches!(policy, PhysicalProtocolEntryPolicy::Release) {
            let positive = g.bv_ult(zero, held);
            assumptions = g.and(assumptions, positive);
        }
        for premise in &registry.physical.protocol_induction.as_ref()
            .expect("actual entry induction").premises {
            assumptions = g.and(assumptions, *premise);
        }
        for fact in &registry.world_facts { assumptions = g.and(assumptions, *fact); }
        let congruence = registry.ackermann_axioms(g);
        assumptions = g.and(assumptions, congruence);
        let mut goal = g.bool_const(true);
        for terminal in &terminals {
            let final_cell = terminal.physical.atomics.get(header)
                .ok_or("protocol terminal lost the actual header generation")?;
            if final_cell.generation != generation {
                return Err("protocol terminal replaced its actual header generation".into());
            }
            let preserved = physical_protocol_invariant(g, final_cell.value, final_cell.held);
            let mut valid = preserved;
            if header_only {
                let same_references = g.bv_eq(final_cell.references, entry_references);
                let same_retention = g.iff(final_cell.retained, retained);
                valid = g.and(valid, same_references);
                valid = g.and(valid, same_retention);
            }
            match &terminal.target {
                CoreLoopTarget::Call(target) => {
                    if target != &definition.id || terminal.arguments.len() != arguments.len() {
                        return Err("protocol backedge has no actual same-entry induction hypothesis".into());
                    }
                    for (expected, actual) in arguments.iter().zip(&terminal.arguments) {
                        let same = physical_backedge_argument(g, expected, actual)?;
                        valid = g.and(valid, same);
                    }
                    let no_leak = g.bv_eq(final_cell.held, held);
                    valid = g.and(valid, no_leak);
                }
                CoreLoopTarget::Return(returned) => {
                    let balanced = match policy {
                        PhysicalProtocolEntryPolicy::Acquire => {
                            let returned = returned.as_scalar()?;
                            let success = coerce_bv(g, returned, SemTy::Bool)?;
                            let acquired = g.bv_add(held, one);
                            let expected = g.ite(success, acquired, held);
                            let canonical = if let SemTy::Bv(bits) = g.ty(returned) {
                                let zero = g.bv_const(bits, 0);
                                let one = g.bv_const(bits, 1);
                                let no = g.bv_eq(returned, zero);
                                let yes = g.bv_eq(returned, one);
                                g.or(no, yes)
                            } else { g.bool_const(true) };
                            let exact = g.bv_eq(final_cell.held, expected);
                            g.and(canonical, exact)
                        }
                        PhysicalProtocolEntryPolicy::Release => {
                            let expected = g.bv_sub(held, one);
                            g.bv_eq(final_cell.held, expected)
                        }
                        PhysicalProtocolEntryPolicy::Retire => {
                            let retired = g.bv_const(64, 1u128 << 63);
                            let bit = g.bv_and(final_cell.value, retired);
                            let closed = g.bv_eq(bit, retired);
                            let balanced = g.bv_eq(final_cell.held, held);
                            g.and(closed, balanced)
                        }
                        PhysicalProtocolEntryPolicy::Bracket => g.bv_eq(final_cell.held, held),
                    };
                    valid = g.and(valid, balanced);
                    // Finish each actual return in its own chronological
                    // snapshot. A merged dummy loop return is not an exit.
                    let pending = std::mem::replace(&mut registry.physical, terminal.physical.clone());
                    let extra_fault_floor = registry.faults.len();
                    let finished = exit_physical_frame(g, registry,
                        PhysicalFrameToken { scope: frame.scope }, terminal.reach, returned);
                    for fault in &registry.faults[extra_fault_floor..] {
                        let absent = g.not(*fault);
                        valid = g.and(valid, absent);
                    }
                    registry.faults.truncate(extra_fault_floor);
                    registry.physical = pending;
                    finished?;
                }
            }
            let mut winner = g.bool_const(false);
            for (_, won) in final_cell.reclaimers.iter()
                .skip(saved.physical.atomics[header].reclaimers.len()) {
                winner = g.or(winner, *won);
            }
            for allocation in &terminal.physical.allocations {
                if !allocation.owner.is_some_and(|(owner, _)| owner == header) { continue; }
                let previous = saved.physical.allocations.iter()
                    .find(|before| before.generation == allocation.generation)
                    .ok_or("protocol entry introduced an owner allocation outside its actual base")?;
                let delta = g.ite(winner, one, zero);
                let expected = g.bv_add(previous.reclaim_attempts, delta);
                let exact = g.bv_eq(allocation.reclaim_attempts, expected);
                valid = g.and(valid, exact);
            }
            for fault in terminal.faults.iter().skip(fault_floor) {
                let absent = g.not(*fault);
                valid = g.and(valid, absent);
            }
            let reached = g.implies(terminal.reach, valid);
            goal = g.and(goal, reached);
        }
        abort_physical_frame(registry, frame)?;
        let goal = g.implies(assumptions, goal);
        let parameters = g.nodes().iter().filter_map(|(operation, ty)| {
            if let super::sem::SemOp::Param { index, name, .. } = operation {
                Some(SemParam { index: *index, name: name.clone(), ty: *ty, signed: false })
            } else { None }
        }).collect();
        let implementation = physical_origin(format_args!("{:?}",
            (production.profile(), definition, origin.original(), origin.classes(),
             &program.borrowed, &program.lent_entries, &registry.physical.events[event_floor..])));
        let obligation = Obligation::new("actual counted protocol entry induction", implementation.clone(),
            ObligationKind::Refinement { description:
                "conditional all-terminal protocol invariant and actual CAS/retire/release linearization".into() },
            parameters, g.clone(), goal);
        let proof = match super::bitblast::CdclLratProver::default().prove(&obligation) {
            ProverOutcome::Proved(proof) => proof,
            ProverOutcome::Disproved(counterexample) =>
                return Err(format!("actual protocol entry counterexample: {counterexample:?}")),
            ProverOutcome::Unknown(reason) =>
                return Err(format!("actual protocol entry lacks an induction proof: {reason}")),
        };
        let receipt = super::bitblast::KernelLratChecker::default().check(&obligation, &proof)
            .map_err(|error| error.to_string())?;
        if receipt.tier != TrustTier::KernelCert || receipt.goal_hash != obligation.goal_hash {
            return Err("protocol entry receipt is not the exact kernel-checked actual body obligation".into());
        }
        let invocations = std::mem::take(&mut registry.physical_invocations);
        let header_loop = header_only.then(|| PhysicalHeaderLoopSchema {
            definition: definition.id.clone(), header_generation: generation, borrowed_slots: vec![0] });
        Ok(PhysicalProtocolEntryLemma { definition: definition.id.clone(), constructor,
            implementation, header_generation: generation, policy, assumptions, receipt,
            invocations, header_loop })
    })();
    // Keep global symbolic supplies fresh while restoring the exact caller
    // world. Candidate assumptions, effects and faults cannot escape as facts.
    let next_parameter = registry.next_param_idx;
    let next_generation = registry.allocation_serial;
    *registry = saved;
    registry.next_param_idx = registry.next_param_idx.max(next_parameter);
    registry.allocation_serial = registry.allocation_serial.max(next_generation);
    result
}

// Each record is made at the real evaluator call, with the actual expanded
// closure arguments. It owns semantic snapshots only; no IR body is copied.
#[derive(Clone, Debug)]
struct PhysicalProtocolInvocation {
    caller: crate::core::GlobalId,
    callee: crate::core::GlobalId,
    callsite: usize,
    site_identity: String,
    arguments: Vec<CoreVal>,
    reach: NodeId,
    callback: bool,
    memory: DmaMem,
    physical: PhysicalState,
    world_facts: Vec<NodeId>,
}

#[allow(clippy::too_many_arguments)]
fn record_physical_protocol_invocation(g: &mut SemGraph, registry: &mut UfRegistry,
    production: &crate::driver::CountedProgramView<'_>, caller: &FnDef, callsite: &Core,
    callee: &FnDef, arguments: &[CoreVal], reach: NodeId, callback: bool, memory: &DmaMem)
    -> Result<(), String> {
    if registry.physical.protocol_request.is_none() { return Ok(()); }
    let program = physical_counted_program(production)?;
    if !program.fns.iter().any(|actual| std::ptr::eq(actual, caller))
        || !program.fns.iter().any(|actual| std::ptr::eq(actual, callee))
        || arguments.len() != callee.arity() {
        return Err("protocol invocation is not the actual counted caller/callee/argument boundary".into());
    }
    if !matches!(callsite, Core::App(..) | Core::Global(..))
        || physical_find_core_site(&caller.body, callsite as *const Core as usize).is_none() {
        return Err("protocol invocation has no callsite in its actual counted caller".into());
    }
    let mut headers = Vec::new();
    let mut addresses = Vec::new();
    for argument in arguments { physical_handles(argument, &mut headers, &mut addresses); }
    if !headers.iter().any(|index| registry.physical.atomics.get(*index)
        .is_some_and(|cell| cell.owner_bound.is_some())) {
        return Ok(());
    }
    let caller_origin = production.origins().origin(&caller.id)
        .ok_or("protocol caller has no actual collector projection")?;
    let callee_origin = production.origins().origin(&callee.id)
        .ok_or("protocol callee has no actual collector projection")?;
    let site_identity = physical_origin(format_args!("{:?}",
        (production.profile(), &caller.id, callsite, &callee.id, &callee.repr,
         caller_origin.original(), caller_origin.classes(),
         callee_origin.original(), callee_origin.classes())));
    let _ = g;
    registry.physical_invocations.push(PhysicalProtocolInvocation {
        caller: caller.id.clone(), callee: callee.id.clone(), callsite: callsite as *const Core as usize,
        site_identity, arguments: arguments.to_vec(), reach, callback, memory: memory.clone(),
        physical: registry.physical.clone(), world_facts: registry.world_facts.clone() });
    Ok(())
}

fn begin_physical_protocol_request(registry: &mut UfRegistry,
    production: &crate::driver::CountedProgramView<'_>, request: &CorePhysicalProtocolRequest)
    -> Result<(), String> {
    physical_counted_program(production)?;
    if registry.physical.protocol_request.is_some() {
        return Err("one actual proof world cannot replace its selected protocol family".into());
    }
    let header = production.source_header();
    let declaration = header.declarations().find(|declaration|
        declaration.identity() == request.owner_constructor)
        .ok_or("protocol request has no original checked declaration")?;
    if !declaration.is_constructor() || declaration.is_exported().map_err(|error| error.to_string())? {
        return Err("protocol request does not select an actual private checked constructor".into());
    }
    let mut present = false;
    for origin in production.origins().entries() {
        if production.original_unit(origin.residual())? != &request.owner_constructor { continue; }
        let definition = production.program().fns.iter().find(|definition|
            &definition.id == origin.residual())
            .ok_or("protocol constructor copy is absent from the actual counted program")?;
        if definition.ctor.is_none() || definition.repr.params.len() != definition.arity() {
            return Err("protocol constructor copy lost its actual allocation/field ABI".into());
        }
        present = true;
    }
    if !present { return Err("protocol request has no actual collected constructor copy".into()); }
    registry.physical.protocol_request = Some(request.clone());
    Ok(())
}

// These are conditional audit results, NOT a concurrent protocol certificate.
// In particular, observed caller snapshots do not establish universal mutable
// memory, argument, callback-target or ownership-domain closure.
#[derive(Clone, Debug)]
struct PhysicalConditionalProtocolAudit {
    owner_constructor: crate::core::GlobalId,
    entries: Vec<PhysicalProtocolEntryLemma>,
}


#[allow(clippy::too_many_arguments)]
fn audit_actual_physical_protocol_entries(g: &mut SemGraph, registry: &mut UfRegistry,
    production: &crate::driver::CountedProgramView<'_>, pod: PodContext<'_>,
    word_bits: u16, _memory: &DmaMem,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>) -> Result<PhysicalConditionalProtocolAudit, String> {
    let request = registry.physical.protocol_request.as_ref()
        .ok_or("actual protocol closure has no selected theorem request")?.clone();
    let header = production.source_header();
    let constructor = header.declarations().find(|declaration|
        declaration.identity() == request.owner_constructor)
        .ok_or("actual protocol closure lost its original checked constructor")?;
    let owner_module = constructor.module().to_owned();
    let mut owner_type = &constructor.scheme().ty;
    while let Ty::Fun(_, _, _, result) | Ty::Pi { cod: result, .. } = owner_type {
        owner_type = result;
    }
    let owner_type = header.unifier().zonk(owner_type);
    let mut required = BTreeSet::new();
    for declaration in header.declarations() {
        if declaration.module() != owner_module
            || !declaration.is_exported().map_err(|error| error.to_string())?
            || !physical_protocol_type_contains(&header.unifier().zonk(&declaration.scheme().ty), &owner_type) {
            continue;
        }
        let identity = declaration.identity();
        let mut present = false;
        for origin in production.origins().entries() {
            if production.original_unit(origin.residual())? == &identity {
                required.insert(origin.residual().0.as_str());
                present = true;
            }
        }
        if !present {
            return Err(format!("actual protocol closure is missing collected exported entry {}", identity.0));
        }
    }
    if required.is_empty() {
        return Err("actual protocol family has no complete exported entry inventory".into());
    }
    let mut has_base = false;
    for event in &registry.physical.events {
        if let PhysicalEffect::Owner { constructor, .. } = &event.effect {
            has_base |= production.original_unit(constructor)? == &request.owner_constructor;
        }
    }
    if !has_base {
        return Err("actual protocol closure has no produced private owner/allocation base".into());
    }
    let original = registry.clone();
    let mut pending = std::mem::take(&mut registry.physical_invocations);
    let result = (|| {
        let mut entries = Vec::new();
        let mut covered = BTreeSet::new();
        while let Some(invocation) = pending.pop() {
            let definition = production.program().fns.iter().find(|definition|
                definition.id == invocation.callee)
                .ok_or("actual invocation target is absent from the counted program")?;
            let mut headers = Vec::new();
            let mut addresses = Vec::new();
            for argument in &invocation.arguments {
                physical_handles(argument, &mut headers, &mut addresses);
            }
            headers.sort_unstable();
            headers.dedup();
            for focus in headers {
                let cell = invocation.physical.atomics.get(focus)
                    .ok_or("actual invocation header generation is absent")?;
                let Some(constructor) = &cell.owner_constructor else { continue };
                if production.original_unit(constructor)? != &request.owner_constructor { continue; }
                registry.physical = invocation.physical.clone();
                registry.world_facts = invocation.world_facts.clone();
                registry.physical_invocations.clear();
                let lemma = prove_actual_physical_protocol_entry(g, definition, &invocation.arguments,
                    focus, invocation.reach, &invocation.memory, primitives, definitions,
                    signatures, inlinable, pod, word_bits, registry)?;
                covered.insert(definition.id.0.as_str());
                pending.extend(lemma.invocations.iter().cloned());
                entries.push(lemma);
            }
        }
        for identity in required {
            if !covered.contains(&identity) {
                return Err(format!("actual protocol entry {} has no complete invocation/caller-span proof", identity));
            }
        }
        Ok(PhysicalConditionalProtocolAudit { owner_constructor: request.owner_constructor, entries })
    })();
    let next_parameter = registry.next_param_idx;
    let next_generation = registry.allocation_serial;
    *registry = original;
    registry.next_param_idx = registry.next_param_idx.max(next_parameter);
    registry.allocation_serial = registry.allocation_serial.max(next_generation);
    result
}

struct PhysicalClosureCallToken {
    worker: crate::core::GlobalId,
    lent: Vec<(usize, Class)>,
}

// Exact effect of codegen::stub_take_saved: a positive unique heap closure
// transfers captures without a dup; a shared/debug closure duplicates saved
// counted words before dropping the parent. Incoming words are already owned.
#[allow(clippy::too_many_arguments)]
fn begin_physical_closure_call(g: &mut SemGraph, registry: &mut UfRegistry,
    closure: &CoreVal, worker: &FnDef, expanded: &[CoreVal], reach: NodeId,
    production: &crate::driver::CountedProgramView<'_>, memory: &DmaMem)
    -> Result<PhysicalClosureCallToken, String> {
    if !registry.physical.enabled {
        return Ok(PhysicalClosureCallToken { worker: worker.id.clone(), lent: Vec::new() });
    }
    let program = physical_counted_program(production)?;
    if !program.fns.iter().any(|actual| std::ptr::eq(actual, worker))
        || expanded.len() != worker.arity() || worker.repr.params.len() != worker.arity() {
        return Err("closure application has no actual saturated worker/parameter boundary".into());
    }
    if matches!(program.lent_entries.get(worker.id.0.as_str()), Some(crate::core::LentEntry::Imported { .. })) {
        return Err("closure application lacks the imported worker's actual body/cleanup proof".into());
    }
    take_physical_closure_saved(g, registry, closure, worker, expanded, reach, production, memory)?;
    let mut lent = Vec::new();
    if let Some(modes) = program.borrowed.get(worker.id.0.as_str()) {
        if modes.len() != worker.arity() {
            return Err("closure worker borrowed modes differ from its actual argument ABI".into());
        }
        for (slot, (borrowed, class)) in modes.iter().zip(&worker.repr.params).enumerate() {
            if *borrowed { lent.push((slot, *class)); }
        }
    }
    Ok(PhysicalClosureCallToken { worker: worker.id.clone(), lent })
}

#[allow(clippy::too_many_arguments)]
fn take_physical_closure_saved(g: &mut SemGraph, registry: &mut UfRegistry,
    closure: &CoreVal, worker: &FnDef, expanded: &[CoreVal], reach: NodeId,
    production: &crate::driver::CountedProgramView<'_>, memory: &DmaMem) -> Result<(), String> {
    let (captures, block) = match closure {
        CoreVal::Function(name) if name == &worker.id.0 => (&[][..], None),
        CoreVal::BoundFunction { name, captured, block } if name == &worker.id.0 =>
            (captured.as_slice(), *block),
        _ => return Err("closure application target differs from the actual closure producer".into()),
    };
    if captures.len() > expanded.len() {
        return Err("closure saved prefix exceeds the actual saturated argument frame".into());
    }
    for (saved, actual) in captures.iter().zip(expanded) {
        let same = physical_backedge_argument(g, saved, actual)?;
        physical_fault(g, registry, reach, same);
    }
    if let Some(index) = block {
        let parent = registry.physical.blocks.get(index)
            .ok_or("closure application has a foreign parent generation")?;
        let generation = parent.generation;
        let before = parent.references;
        let live = parent.live;
        let one = g.bv_const(64, 1);
        let unique_count = g.bv_eq(before, one);
        let local = g.not(parent.shared);
        let unique = if production.profile().rc_debug { g.bool_const(false) }
            else { g.and(unique_count, local) };
        let unique_reach = g.and(reach, unique);
        let not_unique = g.not(unique);
        let shared_reach = g.and(reach, not_unique);
        physical_fault(g, registry, reach, live);
        for (capture, class) in captures.iter().zip(&worker.repr.params) {
            physical_rc_step(g, registry, capture, *class, true, shared_reach, production, memory)?;
        }
        physical_rc_step(g, registry, closure, Class::Obj, false, shared_reach, production, memory)?;
        let zero = g.bv_const(64, 0);
        let references = registry.physical.blocks[index].references;
        registry.physical.blocks[index].references = g.ite(unique_reach, zero, references);
        let not_unique_reach = g.not(unique_reach);
        let live = registry.physical.blocks[index].live;
        registry.physical.blocks[index].live = g.and(live, not_unique_reach);
        let origin = physical_origin(format_args!("{:?}",
            (production.profile(), worker, &worker.repr.params[..captures.len()])));
        physical_event(registry, memory, reach, origin, PhysicalEffect::ApplyTransfer {
            generation, unique: unique_reach, worker: worker.id.clone() });
    } else if !captures.is_empty() {
        return Err("physical partial/dictionary closure lacks its actual parent allocation and apply transfer".into());
    }
    Ok(())
}

fn finish_physical_closure_call(g: &mut SemGraph, registry: &mut UfRegistry,
    token: PhysicalClosureCallToken, expanded: &[CoreVal], reach: NodeId,
    production: &crate::driver::CountedProgramView<'_>, memory: &DmaMem) -> Result<(), String> {
    let worker = production.program().fns.iter().find(|definition| definition.id == token.worker)
        .ok_or("closure cleanup lost its actual worker")?;
    if !registry.physical.enabled { return Ok(()); }
    if worker.arity() != expanded.len() {
        return Err("closure cleanup argument frame differs from the actual call".into());
    }
    // This is the combined effect of call_unit/drop_lent and an open owned
    // wrapper. The borrowed Core worker body itself does not release these
    // owned apply-frame words, including on an ordinary cancellation return.
    for (slot, class) in token.lent {
        physical_rc_step(g, registry, &expanded[slot], class, false, reach, production, memory)?;
    }
    Ok(())
}

// The canonical task publisher marks the complete counted closure graph
// before publishing it. A negative atomic count has the same magnitude, but
// must never be mistaken for codegen's positive unique-count fast path.
fn mark_physical_task_closure(g: &mut SemGraph, registry: &mut UfRegistry,
    closure: &CoreVal, reach: NodeId, production: &crate::driver::CountedProgramView<'_>,
    memory: &DmaMem) -> Result<(), String> {
    if !registry.physical.enabled { return Ok(()); }
    physical_counted_program(production)?;
    if registry.physical.runtime_archive.is_none() {
        return Err("task publication has no authenticated selected runtime artifact".into());
    }
    let mut initial = Vec::new();
    physical_counted_children(g, registry, closure, Class::Obj, reach, &mut initial)?;
    let false_node = g.bool_const(false);
    let mut blocks = vec![false_node; registry.physical.blocks.len()];
    let mut atomics = vec![false_node; registry.physical.atomics.len()];
    for child in initial {
        let mark = match child.handle {
            PhysicalCountedHandle::Atomic(index) => atomics.get_mut(index),
            PhysicalCountedHandle::Block(index) => blocks.get_mut(index),
        }.ok_or("task publication has a foreign captured generation")?;
        *mark = g.or(*mark, child.reach);
    }
    for index in (0..blocks.len()).rev() {
        let active = blocks[index];
        if matches!(g.op(active), super::sem::SemOp::BoolConst(false)) { continue; }
        let generation = registry.physical.blocks[index].generation;
        let live = registry.physical.blocks[index].live;
        physical_fault(g, registry, active, live);
        let block = &mut registry.physical.blocks[index];
        block.shared = g.or(block.shared, active);
        let shared = block.shared;
        for child in &block.children {
            let active = g.and(active, child.reach);
            match child.handle {
                PhysicalCountedHandle::Block(child_index) => {
                    if child_index >= index {
                        return Err("task marking requires its actual acyclic constructor/capture projection".into());
                    }
                    blocks[child_index] = g.or(blocks[child_index], active);
                }
                PhysicalCountedHandle::Atomic(child_index) =>
                    atomics[child_index] = g.or(atomics[child_index], active),
            }
        }
        physical_event(registry, memory, active, "actual task publication mark".into(),
            PhysicalEffect::MarkShared { generation, shared });
    }
    for (index, active) in atomics.into_iter().enumerate() {
        if matches!(g.op(active), super::sem::SemOp::BoolConst(false)) { continue; }
        let live = registry.physical.atomics[index].retained;
        physical_fault(g, registry, active, live);
        let cell = &mut registry.physical.atomics[index];
        cell.shared = g.or(cell.shared, active);
        let (generation, shared) = (cell.generation, cell.shared);
        physical_event(registry, memory, active, "actual task publication atomic mark".into(),
            PhysicalEffect::MarkShared { generation, shared });
    }
    Ok(())
}

#[derive(Clone, Debug)]
struct PhysicalClosureSource {
    caller: crate::core::GlobalId,
    local: LocalId,
}

fn bind_physical_closure_type(registry: &mut UfRegistry, block: usize,
    caller: &crate::core::GlobalId, local: LocalId,
    production: &crate::driver::CountedProgramView<'_>) -> Result<(), String> {
    if !registry.physical.enabled { return Ok(()); }
    let actual = production.definition(caller)?;
    if let Some(ty) = physical_partial_closure_alias(registry, block, caller, local, production)? {
        let ty = production.source_header().unifier().zonk(ty);
        if !matches!(ty, Ty::Fun(..) | Ty::Pi { .. } | Ty::Forall(_) | Ty::Qual(..)) {
            return Err("actual supplied application prefix does not return a checked function".into());
        }
        return Ok(());
    }
    let allocation = registry.physical.blocks.get_mut(block)
        .ok_or("actual closure binder has a foreign allocation generation")?;
    let worker_type = allocation.closure_worker.as_ref().and_then(|worker|
        production.original_unit(worker).ok()).and_then(|original|
        production.source_header().checked_closure_type(original).ok());
    let ty = match production.local_type(caller, local) {
        Ok(ty) => production.source_header().unifier().zonk(ty),
        Err(error) => {
            // rc::name_args_in introduces a runtime-only local. Its actual
            // lambda creator remains independent checked authority; do not
            // invent a SourceLocal edge from the called primitive's formal.
            let ty = worker_type.ok_or(error)?;
            let ty = production.source_header().unifier().zonk(ty);
            physical_callback_arrow(&ty)?;
            return Ok(());
        }
    };
    if !matches!(ty, Ty::Fun(..) | Ty::Pi { .. } | Ty::Forall(_) | Ty::Qual(..)) {
        return Err(format!("actual closure binder {} local {} is not a checked function: {ty:?}",
            actual.id.0, local.0));
    }
    if let Some(worker_type) = worker_type {
        let worker_type = production.source_header().unifier().zonk(worker_type);
        if worker_type != ty {
            return Err("actual lambda creator and mapped closure alias have different checked types".into());
        }
    }
    if let Some(previous) = &allocation.closure_source {
        let previous_ty = production.source_header().unifier()
            .zonk(production.local_type(&previous.caller, previous.local)?);
        if previous_ty != ty {
            return Err(format!("closure alias type/custody mismatch at {} local {} (previous {} local {})",
                caller.0, local.0, previous.caller.0, previous.local.0));
        }
    } else {
        allocation.closure_source = Some(PhysicalClosureSource { caller: caller.clone(), local });
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn grow_physical_closure(g: &mut SemGraph, registry: &mut UfRegistry,
    previous: &CoreVal, worker: &FnDef, merged: &[CoreVal], reach: NodeId,
    production: &crate::driver::CountedProgramView<'_>, memory: &DmaMem)
    -> Result<Option<usize>, String> {
    if !registry.physical.enabled { return Ok(None); }
    if !std::ptr::eq(production.definition(&worker.id)?, worker)
        || merged.len() >= worker.arity() {
        return Err("actual __apply grow requires a proper captured prefix of its actual worker".into());
    }
    // stub_grow allocates/copies the combined prefix before taking the old
    // saved words. The resulting block owns the incoming words and the saved
    // captures transferred (or duplicated) by the same apply ownership rule.
    let block = register_physical_closure(g, registry, worker, merged, reach,
        Some(production), memory)?;
    take_physical_closure_saved(g, registry, previous, worker, merged, reach, production, memory)?;
    Ok(block)
}

#[crate::grows_stack]
fn physical_protocol_type_contains(ty: &Ty, owner: &Ty) -> bool {
    if ty == owner { return true; }
    match ty {
        Ty::Fun(domain, _, _, result) | Ty::Pi { dom: domain, cod: result, .. } =>
            physical_protocol_type_contains(domain, owner) || physical_protocol_type_contains(result, owner),
        Ty::Adt(_, arguments) | Ty::Tuple(arguments) =>
            arguments.iter().any(|argument| physical_protocol_type_contains(argument, owner)),
        Ty::Forall(scheme) => physical_protocol_type_contains(&scheme.ty, owner),
        Ty::Qual(_, result) => physical_protocol_type_contains(result, owner),
        _ => false,
    }
}

fn prepare_core_physical_protocol(pod: PodContext<'_>, root: &FnDef,
    request: &CorePhysicalProtocolRequest, registry: &mut UfRegistry) -> Result<(), String> {
    let production = pod.production.ok_or("protocol preparation has no actual counted view")?;
    if !std::ptr::eq(production.definition(&root.id)?, root) {
        return Err("protocol root is not the actual counted definition".into());
    }
    begin_physical_protocol_request(registry, production, request)
}

#[allow(clippy::too_many_arguments)]
fn finish_core_physical_protocol(pod: PodContext<'_>, root: &FnDef,
    request: &CorePhysicalProtocolRequest, g: &mut SemGraph, memory: &DmaMem,
    registry: &mut UfRegistry,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>) -> Result<(), String> {
    let production = pod.production.ok_or("protocol closure has no actual counted view")?;
    if !std::ptr::eq(production.definition(&root.id)?, root)
        || registry.physical.protocol_request.as_ref().map(|selected| &selected.owner_constructor)
            != Some(&request.owner_constructor) {
        return Err("actual protocol closure does not match its prepared root/family".into());
    }
    // Observed caller snapshots cannot stand in for quantified argument,
    // ownership and callback domains. Fail at the concrete missing slot.
    for invocation in &registry.physical_invocations {
        let definition = production.definition(&invocation.callee)?;
        for (slot, argument) in invocation.arguments.iter().enumerate() {
            let ty = production.source_header().unifier()
                .zonk(production.parameter_type(&definition.id, slot)?);
            let closed = matches!(argument, CoreVal::PhysicalAtomic(_)) || matches!(ty, Ty::Unit);
            if !closed {
                return Err(format!("actual protocol domain is unclosed: caller {} -> {} at site {}, slot {} ({ty:?}); needs quantified actual ownership/capture/caller-buffer domain, not the observed argument snapshot",
                    invocation.caller.0, definition.id.0, invocation.callsite, slot));
            }
        }
        if invocation.callback {
            return Err(format!("actual callback domain is unclosed: caller {} -> {} at site {}; requires complete actual callback target/capture/exit inventory",
                invocation.caller.0, definition.id.0, invocation.callsite));
        }
    }
    let signatures = HashMap::new();
    let inlinable = HashSet::new();
    let word_bits = u16::try_from(production.profile().word_size)
        .map_err(|_| "protocol word width exceeds u16")?;
    let audit = audit_actual_physical_protocol_entries(g, registry, production, pod,
        word_bits, memory, primitives, definitions, &signatures, &inlinable)?;
    // These are conditional audits only. Preserve their exact assumptions;
    // neither a header safety schema nor observed snapshots close the public
    // ownership/capture/callback/mutable-memory domain.
    for entry in audit.entries {
        if let Some(names) = &mut registry.implementation_names { names.insert(entry.definition.0.to_string()); }
        physical_event(registry, memory, entry.assumptions, entry.implementation,
            PhysicalEffect::ProtocolAudit { definition: entry.definition,
                assumptions: entry.assumptions, receipt: entry.receipt });
    }
    Err(format!("actual protocol family {} still lacks complete all-entry ownership/capture/callback/mutable-memory closure; conditional entry audits grant no normal-world authority",
        audit.owner_constructor.0))
}

#[allow(clippy::too_many_arguments)]
fn lower_physical_protocol_recursive_call(g: &mut SemGraph, registry: &mut UfRegistry,
    production: &crate::driver::CountedProgramView<'_>, definition: &FnDef,
    arguments: &[CoreVal], reach: NodeId, memory: &mut DmaMem,
    primitives: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'_>, word_bits: u16)
    -> Result<Option<CoreVal>, String> {
    let Some(candidate) = registry.physical.protocol_induction.as_ref() else { return Ok(None) };
    if candidate.entry != definition.id { return Ok(None); }
    let header = candidate.header;
    if arguments.len() != 1
        || !matches!(arguments[0], CoreVal::PhysicalAtomic(actual) if actual == header) {
        return Ok(None);
    }
    if !std::ptr::eq(production.definition(&definition.id)?, definition) {
        return Err("recursive protocol call is not its actual counted body".into());
    }
    let outer = registry.physical.protocol_induction.take();
    let lemma = prove_actual_physical_protocol_entry(g, definition, arguments, header, reach,
        memory, primitives, definitions, signatures, inlinable, pod, word_bits, registry);
    registry.physical.protocol_induction = outer;
    let lemma = lemma?;
    if !matches!(lemma.policy, PhysicalProtocolEntryPolicy::Acquire) || lemma.header_loop.is_none() {
        return Err(format!("recursive entry {} lacks an actual same-entry conditional byte-free acquire/RC-preservation induction schema", definition.id.0));
    }
    physical_protocol_interference(g, registry, header, reach, memory)?;
    let before = registry.physical.atomics[header].value;
    let held = registry.physical.atomics[header].held;
    let success = physical_fresh(g, registry, "conditional_acquire_ih_return", SemTy::Bool);
    let one = g.bv_const(64, 1);
    let zero = g.bv_const(64, 0);
    let incremented = g.bv_add(held, one);
    let held_after = g.ite(success, incremented, held);
    let after = physical_fresh(g, registry, "conditional_acquire_ih_header", SemTy::Bv(64));
    let invariant = physical_protocol_invariant(g, after, held_after);
    let retired = g.bv_const(64, 1u128 << 63);
    let old_bit = g.bv_and(before, retired);
    let new_bit = g.bv_and(after, retired);
    let monotone = g.bv_ule(old_bit, new_bit);
    let closed = g.bv_eq(old_bit, retired);
    let failed = g.not(success);
    let refuses_closed = g.implies(closed, failed);
    let relation = g.and(invariant, monotone);
    let relation = g.and(relation, refuses_closed);
    let premise = g.implies(reach, relation);
    let candidate = registry.physical.protocol_induction.as_mut().expect("restored conditional induction");
    candidate.premises.push(premise);
    candidate.proofs.push((lemma.definition, lemma.implementation, lemma.assumptions, lemma.receipt));
    registry.physical.atomics[header].value = g.ite(reach, after, before);
    registry.physical.atomics[header].held = g.ite(reach, held_after, held);
    Ok(Some(CoreVal::Scalar(g.ite(success, one, zero))))
}

fn lower_physical_constructor(g: &mut SemGraph, registry: &mut UfRegistry,
    definition: &FnDef, arguments: &[CoreVal], reach: NodeId, memory: &DmaMem,
    pod: PodContext<'_>) -> Result<CoreVal, String> {
    if definition.arity() != arguments.len() || definition.repr.params.len() != arguments.len() {
        return Err("actual constructor operation differs from its runtime argument ABI".into());
    }
    if let Some(checked) = pod_checked_constructor(pod, &definition.id)? {
        if !std::ptr::eq(checked.definition(), definition) {
            return Err("constructor operation does not borrow its actual checked/counting definition".into());
        }
    } else if registry.physical.enabled {
        return Err("physical constructor operation lacks actual checked declaration provenance".into());
    }
    let value_operation = match definition.prim.as_ref() {
        Some(PrimOp::Value(operation @ ValOp::Construct { .. })) => Some(*operation),
        _ => match &definition.body {
            Core::App(head, _) => match head.as_ref() {
                Core::Prim(PrimOp::Value(operation @ ValOp::Construct { .. })) => Some(*operation),
                _ => None,
            },
            _ => None,
        },
    };
    if let Some(operation @ ValOp::Construct { layout, arity }) = value_operation {
        if definition.repr.value_result != Some(layout) || usize::from(arity) != arguments.len() {
            return Err("actual value constructor differs from its checked value-result layout/arity".into());
        }
        return lower_core_valop(g, operation, arguments, pod);
    }
    let (tag, fields) = definition.ctor.ok_or("actual boxed constructor operation has no constructor tag")?;
    if fields != arguments.len() {
        return Err("actual boxed constructor differs from its runtime field ABI".into());
    }
    let block = register_physical_block(g, registry, definition, arguments, reach,
        pod.production, memory)?;
    bind_physical_owner(g, registry, pod.source, &definition.id, arguments, reach,
        memory, pod.production)?;
    Ok(CoreVal::Aggregate { constructor: definition.id.clone(), tag,
        fields: arguments.to_vec(), block })
}

#[cfg(test)]
mod physical_reference_count_boundary_tests {
    use super::*;

    #[test]
    fn native_heap_counts_keep_local_frame_markers_and_shared_sign_boundary() {
        let mut graph = SemGraph::new();
        let local_maximum = (crate::codegen::block::RC_FRAME_RELEASED - 1) as u128;
        let shared_maximum = (-crate::codegen::block::RC_MIN) as u128;
        for (references, shared, increment, expected) in [
            (0, false, false, false),
            (1, false, false, true),
            (local_maximum - 1, false, true, true),
            (local_maximum, false, true, false),
            (local_maximum, false, false, true),
            (local_maximum + 1, false, false, false),
            (crate::codegen::block::RC_FRAME as u128, false, false, false),
            (local_maximum + 1, true, false, true),
            (shared_maximum - 1, true, true, true),
            (shared_maximum, true, true, false),
            (shared_maximum, true, false, true),
            (shared_maximum + 1, true, false, false),
        ] {
            let count = graph.bv_const(64, references);
            let shared = graph.bool_const(shared);
            let valid = physical_reference_count_domain(&mut graph, count, shared, increment);
            assert!(matches!(graph.op(valid), super::super::sem::SemOp::BoolConst(actual)
                if *actual == expected), "references={references}, increment={increment}");
        }
    }
}
