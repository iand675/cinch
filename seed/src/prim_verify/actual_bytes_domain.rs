// Included in the common Core evaluator. A producer receipt records an event
// in its existing DmaMem journal; it is not a second heap or an RC lease.
//
// In particular, Source Bytes is NOT synonymous with owned mutable bytes:
// PlatformOp::MapPackageBytes returns Result Bytes and its success payload is
// KIND_BYTES_MAPPED (core::PrimOp::sig, codegen's ret_result, abi.rs). A user
// can declare that checked intrinsic without importing a private library API.
// String's private backing is a different boundary: conversions copy, while
// ConstBytes itself calls cinch_bytes_from_data and materializes an owned copy.

use crate::runtime_abi::RuntimeBytesProducerOperation;

#[derive(Clone, Debug)]
struct ActualByteInputDomainReceipt {
    program: usize,
    source_unit: crate::core::GlobalId,
    source_site: usize,
    producer: RuntimeBytesProducerOperation,
    reference: NodeId,
    data: NodeId,
    length: NodeId,
    reach: NodeId,
    generation: u64,
    metadata_epoch: u64,
    journal_end: usize,
}


// There is deliberately no constructor taking a role, a kind number, an ABI
// class, a fingerprint, or a foreign symbol. The actual checked expression
// selects a producer; the opaque selected runtime authenticates its layout.
fn actual_byte_producer_site(pod: PodContext<'_>)
    -> Result<(crate::core::GlobalId, usize, RuntimeBytesProducerOperation), String> {
    let invocation = pod.invocation.ok_or("Bytes producer has no actual checked callsite")?;
    if !std::ptr::eq(pod_checked_definition(pod, &invocation.caller.id)?, invocation.caller) {
        return Err("Bytes producer belongs to another checked/counting Program".into());
    }
    let producer = match invocation.site {
        Core::ConstBytes(_) => RuntimeBytesProducerOperation::ConstBytesCopy,
        Core::App(head, _) => {
            let operation = match head.as_ref() {
                Core::Prim(operation) => Some(*operation),
                Core::Global(identity, _) => pod_checked_definition(pod, identity)?.prim,
                _ => None,
            };
            if operation != Some(PrimOp::Bytes(crate::core::BytesOp::New)) {
                return Err("actual expression is not an audited Bytes allocator".into());
            }
            RuntimeBytesProducerOperation::BytesNewZeroed
        }
        _ => return Err("actual expression is not an audited Bytes producer".into()),
    };
    let original = match pod.production {
        Some(view) => view.original_unit(&invocation.caller.id)?,
        None => &invocation.caller.id,
    };
    Ok((original.clone(), invocation.site as *const Core as usize, producer))
}

fn actual_byte_frame_domain(g: &mut SemGraph, abi: &crate::runtime_abi::RuntimeAbi<'_>,
    object: &ByteObject) -> NodeId {
    let header = g.bv_const(64, abi.header_bytes() as u128);
    let minimum = g.bv_ule(header, object.reference);
    let upper = g.bv_const(64, (u64::MAX - abi.bytes_payload_size() as u64) as u128);
    let maximum = g.bv_ule(object.reference, upper);
    let mask = g.bv_const(64, (abi.bytes_payload_align() - 1) as u128);
    let low = g.bv_and(object.reference, mask);
    let zero = g.bv_const(64, 0);
    let aligned = g.bv_eq(low, zero);
    let start = g.bv_sub(object.reference, header);
    let size = g.bv_const(64, (abi.header_bytes() + abi.bytes_payload_size()) as u128);
    let shape = g.bv_eq(object.block_size, size);
    let separated = disjoint_byte_extents(g, start, size, object.data, object.length);
    let extent = byte_extent_valid(g, object.data, object.length);
    let mut domain = g.and(minimum, maximum);
    for fact in [aligned, shape, separated, extent] { domain = g.and(domain, fact); }
    domain
}

fn record_actual_byte_producer(g: &mut SemGraph, dma: &DmaMem, uf: &mut UfRegistry,
    pod: PodContext<'_>, reference: NodeId, reach: NodeId) -> Result<(), String> {
    let abi = pod_runtime_abi(pod)?;
    let (source_unit, source_site, producer) = actual_byte_producer_site(pod)?;
    let descriptor = abi.bytes_producer(producer)?;
    let object = dma.objects.iter().rev().find(|object|
        object.reference == reference && object.metadata_epoch == dma.raw_epoch)
        .ok_or("actual Bytes producer has no object in the same chronological memory journal")?;
    let generation = object.allocation_serial
        .ok_or("actual Bytes producer has no allocation generation")?;
    let expected_kind = g.bv_const(64, descriptor.result_kind as u128);
    let actual_kind = g.bv_eq(object.kind, expected_kind);
    observation_requires(g, uf, reach, actual_kind);
    // The generation is necessary but not sufficient: the authenticated source
    // event above and the same journal's complete metadata initialization are
    // both required. Do not convert this receipt into writable/lifetime custody.
    let frame = actual_byte_frame_domain(g, &abi, object);
    uf.world_facts.push(g.implies(reach, frame));
    uf.byte_input_domains.push(ActualByteInputDomainReceipt {
        program: pod_actual_program(pod)? as *const Program as usize,
        source_unit, source_site, producer, reference, data: object.data, length: object.length,
        reach, generation, metadata_epoch: dma.raw_epoch, journal_end: dma.writes.len(),
    });
    Ok(())
}

fn register_actual_byte_input(g: &mut SemGraph, dma: &mut DmaMem, uf: &mut UfRegistry,
    pod: PodContext<'_>, root: &FnDef, slot: usize, reference: NodeId) -> Result<NodeId, String> {
    if !std::ptr::eq(pod_checked_definition(pod, &root.id)?, root) {
        return Err("Bytes input root is not the same actual checked/counting definition".into());
    }
    let ty = pod_checked_parameter_type(pod, root, slot)?
        .ok_or("Bytes input has no original checked parameter domain")?;
    if ty.as_ref() != &Ty::Bytes {
        return Err("Bytes input is not the actual original checked Bytes parameter".into());
    }
    // Existing aliases may be the SAME object. Never manufacture a fresh
    // allocation or pairwise-disjointness premise for universal parameters.
    let object = dma.objects.iter().rev().find(|object|
        object.reference == reference && object.metadata_epoch == dma.raw_epoch);
    let program = pod_actual_program(pod)? as *const Program as usize;
    let producer = object.and_then(|object| uf.byte_input_domains.iter().rev().find(|producer|
        producer.program == program && producer.reference == reference && producer.data == object.data
            && producer.length == object.length && Some(producer.generation) == object.allocation_serial
            && producer.metadata_epoch == dma.raw_epoch && producer.journal_end <= dma.writes.len()));
    let (Some(object), Some(producer)) = (object, producer) else {
        return Err(format!("open Source Bytes producer domain for `{}` parameter {slot}: no reached producer in the same memory journal; typed Bytes/readable runtime kind is not Owned, writable, or live-allocation evidence", root.id.0));
    };
    let abi = pod_runtime_abi(pod)?;
    let frame = actual_byte_frame_domain(g, &abi, object);
    let descriptor = abi.bytes_producer(producer.producer).map_err(|error|
        format!("Bytes producer `{}` at actual site {}: {error}", producer.source_unit.0, producer.source_site))?;
    let producer_reach = producer.reach;
    if uf.runtime_abi_hash.is_none() { uf.runtime_abi_hash = Some(*abi.implementation_hash()); }
    let kind = g.bv_const(64, descriptor.result_kind as u128);
    let actual_kind = g.bv_eq(object.kind, kind);
    let domain = g.and(frame, actual_kind);
    let domain = g.and(producer_reach, domain);
    Ok(domain)
}

fn lower_actual_const_bytes(g: &mut SemGraph, literal: &Core, reach: NodeId,
    dma: &mut DmaMem, pod: PodContext<'_>, uf: &mut UfRegistry) -> Result<CoreVal, String> {
    let Core::ConstBytes(bytes) = literal else { return Err("Bytes literal producer is not actual ConstBytes".into()) };
    let invocation = pod.invocation.ok_or("ConstBytes has no actual checked expression event")?;
    if !std::ptr::eq(invocation.site, literal) {
        return Err("ConstBytes payload belongs to another actual expression event".into());
    }
    require_byte_runtime(pod, uf)?;
    let abi = pod_runtime_abi(pod)?;
    let (_, _, producer) = actual_byte_producer_site(pod)?;
    if producer != RuntimeBytesProducerOperation::ConstBytesCopy { return Err("Bytes literal producer changed role".into()); }
    let descriptor = abi.bytes_producer(producer)?;
    let size = i64::try_from(bytes.len()).map_err(|_| "ConstBytes cannot return a runtime buffer of this length")?;
    let serial = uf.allocation_serial;
    uf.allocation_serial = serial.checked_add(1).ok_or("byte allocation event supply exhausted")?;
    let event = g.bv_const(64, serial as u128);
    let length = g.bv_const(64, size as u128);
    let reference = uf.record(g, "__runtime_const_bytes_header", &[length, event], SemTy::Bv(64));
    let data = uf.record(g, "__runtime_const_bytes_payload", &[length, event], SemTy::Bv(64));
    let kind = g.bv_const(64, descriptor.result_kind as u128);
    let block_size = g.bv_const(64, (abi.header_bytes() + abi.bytes_payload_size()) as u128);
    let object = ByteObject { reach, kind, metadata_epoch: dma.raw_epoch, reference, data, length,
        block_size, allocation_serial: Some(serial) };
    for prior in &dma.objects { fresh_object_separation(g, uf, &object, prior); }
    dma.objects.push(object);
    let header_size = g.bv_const(64, abi.header_bytes() as u128);
    let start = g.bv_sub(reference, header_size);
    let header = g.bv_const(64, crate::codegen::block::header(crate::codegen::block::RC_FRESH,
        descriptor.result_kind, (abi.bytes_payload_size() / 8) as u32) as u128);
    dma.store_byte_payload(g, reach, start, header, 64)?;
    let length_at = byte_offset(g, reference, abi.bytes_length_offset());
    dma.store_byte_payload(g, reach, length_at, length, 64)?;
    let data_at = byte_offset(g, reference, abi.bytes_data_offset());
    dma.store_byte_payload(g, reach, data_at, data, 64)?;
    for (index, byte) in bytes.iter().enumerate() {
        let at = byte_offset(g, data, index);
        let byte = g.bv_const(8, u128::from(*byte));
        dma.store_byte_payload(g, reach, at, byte, 8)?;
    }
    record_actual_byte_producer(g, dma, uf, pod, reference, reach)?;
    Ok(CoreVal::Bytes(reference))
}
