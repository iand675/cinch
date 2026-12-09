//! Runtime layout authority for checked-source physical observations.
//!
//! This descriptor authenticates layout and implementation identity only. It
//! does not manufacture an allocation, a live reference or writable permission.
//! Raw modular proofs do not need it and remain target-independent.

use crate::codegen::block;
use crate::core::TargetProfile;
use crate::source_carriers::CheckedCoreAssertionContext;
use sha2::{Digest, Sha256};

pub(crate) use cinch_bootstrap::bootstrap::runtime_abi_manifest as source_manifest;

/// A live direct primitive application borrowed from one actual counted
/// program. Private fields prevent an enum, synthetic definition or cloned node
/// from manufacturing emission authority. This grants no source type/custody.
pub struct CountedPrimitiveOccurrence<'a> {
    program: &'a crate::core::Program,
    profile: &'a TargetProfile,
    header: &'a crate::source_carriers::CheckedSourceHeader,
    origins: &'a crate::specialize::CollectorOrigins,
    caller: &'a crate::core::FnDef,
    site: &'a crate::core::Core,
    emission: crate::codegen::ConcurrentPrimitiveEmission,
    result: Option<crate::core::LocalId>,
}

impl<'a> CountedPrimitiveOccurrence<'a> {
    pub fn from_call(view: &crate::driver::CountedProgramView<'a>,
        caller: &'a crate::core::FnDef, site: &'a crate::core::Core) -> Result<Self, String> {
        if !std::ptr::eq(view.definition(&caller.id)?, caller) {
            return Err("primitive occurrence caller is not the actual counted definition".into());
        }
        let (emission, result) = crate::codegen::concurrent_call_emission(caller, site, view.profile())?;
        Ok(Self { program: view.program(), profile: view.profile(), header: view.source_header(),
            origins: view.origins(), caller, site, emission, result })
    }
    pub fn program(&self) -> &'a crate::core::Program { self.program }
    pub fn profile(&self) -> &'a TargetProfile { self.profile }
    pub fn header(&self) -> &'a crate::source_carriers::CheckedSourceHeader { self.header }
    pub fn caller(&self) -> &'a crate::core::FnDef { self.caller }
    pub fn site(&self) -> &'a crate::core::Core { self.site }
    pub fn args(&self) -> &'a [crate::core::Core] {
        let crate::core::Core::App(_, args) = self.site else { unreachable!("private witness retains a checked App") };
        args
    }
    #[crate::grows_stack]
    pub fn operation(&self) -> crate::core::ConcOp { self.emission.operation() }
    #[crate::grows_stack]
    pub fn parameter_class(&self, slot: usize) -> Option<crate::core::Class> { self.emission.parameter_class(slot) }
    pub fn consumes_parameter(&self, slot: usize) -> bool { self.emission.consumes(slot) }
    /// A source-call lookup must use this actual result edge and the original
    /// header's checked call record, never a builtin-spelled declaration guess.
    pub fn source_result(&self) -> Result<(&'a crate::core::GlobalId, crate::core::LocalId), String> {
        let local = self.result.ok_or("actual primitive occurrence has no retained result binding")?;
        self.origins.projection().source_local(&self.caller.id, local)
    }
}

#[derive(Clone)]
pub struct RuntimeAbi<'a> {
    profile: &'a TargetProfile,
    artifact: Option<&'a SelectedRuntimeArtifact>,
    implementation: [u8; 32],
}

impl<'a> RuntimeAbi<'a> {
    /// No caller-supplied offsets or fingerprints can enter this descriptor.
    /// Foreign targets require their own checked layout artifact; host offsets
    /// must never silently become facts about a selected 32-bit/foreign ABI.
    pub fn from_checked_source(source: &'a CheckedCoreAssertionContext<'a>) -> Result<Self, String> {
        Self::from_profile(source.target().ok_or("runtime layout requires an actual selected target")?, source.runtime_artifact())
    }

    /// Metadata for the actual counted program, retaining the original header's
    /// optional selected artifact. Physical queries still require that artifact.
    pub fn from_counted_program(view: &crate::driver::CountedProgramView<'a>) -> Result<Self, String> {
        Self::from_profile(view.profile(), view.source_header().runtime_artifact())
    }

    pub fn from_selected_runtime(profile: &'a TargetProfile, artifact: &'a SelectedRuntimeArtifact) -> Result<Self, String> {
        let abi = Self::from_profile(profile, Some(artifact))?;
        artifact.verify_for(&abi)?;
        Ok(abi)
    }

    fn from_profile(target: &'a TargetProfile, artifact: Option<&'a SelectedRuntimeArtifact>) -> Result<Self, String> {
        let native = TargetProfile::native();
        if target.triple != native.triple || target.arch != native.arch || target.os != native.os
            || target.libc != native.libc
            || target.word_size != usize::BITS || target.endian != native.endian {
            return Err(format!("physical runtime layout is unsupported for selected target {} ({}-bit, {} endian); no target layout artifact", target.triple, target.word_size, target.endian));
        }
        let mut hash = Sha256::new();
        source_manifest::feed(crate::interface::RUNTIME_ABI_VERSION,
            |source| Ok::<_, std::convert::Infallible>(source.embedded),
            |bytes| hash.update(bytes)).expect("embedded runtime inputs are infallible");
        Ok(Self { profile: target, artifact, implementation: hash.finalize().into() })
    }

    pub fn profile(&self) -> &'a TargetProfile { self.profile }
    pub fn implementation_hash(&self) -> &[u8; 32] { &self.implementation }

    /// Source/layout identity is insufficient for a native execution witness.
    /// Only the actual production builder's opaque artifact can pass this gate.
    pub fn physical_runtime(&self) -> Result<&'a SelectedRuntimeArtifact, String> {
        let artifact = self.artifact
            .ok_or("physical execution has no actual selected runtime build artifact")?;
        artifact.verify_for(self)?;
        Ok(artifact)
    }
    /// Select only a canonical audited operation from the actual retained C ABI.
    /// This does not assert that a call was reached or grant memory permission.
    pub fn foreign_operation(&self, unit: &str, plan: &crate::core::ForeignPlan)
        -> Result<Option<RuntimeForeignOperation>, String> {
        let Some(descriptor) = source_manifest::foreign_descriptor(&plan.symbol) else { return Ok(None) };
        self.physical_runtime()?;
        let scalar = |parameter: &crate::core::AbiParam| {
            parameter.class == crate::core::AbiClass::Scalar(crate::types::Scalar::I64)
                && parameter.width == descriptor.parameter_width
                && parameter.align == descriptor.parameter_align
                && parameter.signed == descriptor.parameter_signed
                && parameter.role == "value" && !parameter.nullable
                && parameter.allocator.is_empty() && parameter.pointee_align == 0
                && !parameter.by_value && parameter.fields.is_empty()
                && parameter.leaves.is_empty() && parameter.value_layout.is_none()
        };
        if plan.unit != unit || plan.export || plan.convention != "ccall" || plan.canon.is_some()
            || plan.blocking || !plan.deallocator.is_empty()
            || plan.params.len() != descriptor.arity || !plan.params.iter().all(scalar)
            || !scalar(&plan.result) {
            return Err("DMA foreign linkage differs from the audited actual C ABI".into());
        }
        Ok(Some(descriptor.operation))
    }

    /// The actual typed Source operation chooses this C ABI. A C symbol alone
    /// cannot recover a Source wrapper or turn a tagged Nat word into a value.
    pub fn builtin_cabi(&self, operation: RuntimeBuiltinOperation) -> Result<&'static RuntimeCAbiDescriptor, String> {
        self.physical_runtime()?;
        Ok(operation.descriptor().runtime.descriptor())
    }

    /// Classify the actual LLVM call's ABI, not its presence, linkage, Source
    /// wrapper or permission. Those remain obligations of the same execution.
    #[crate::grows_stack]
    pub fn cabi_leaf(&self, symbol: &str, parameters: &[&str], result: &str)
        -> Result<Option<&'static RuntimeCAbiDescriptor>, String> {
        self.physical_runtime()?;
        Ok(source_manifest::cabi_leaf(symbol, parameters, result))
    }

    /// Metadata for a producer selected by the actual captured Core event.
    /// This does not prove that the event happened or its result is writable.
    pub fn bytes_producer(&self, operation: RuntimeBytesProducerOperation)
        -> Result<&'static RuntimeBytesProducerDescriptor, String> {
        self.physical_runtime()?;
        Ok(operation.descriptor())
    }

    /// Audited native64 encoding metadata, not a valid-word or object witness.
    pub fn nat_word_format(&self) -> Result<&'static RuntimeNatWordFormat, String> {
        if self.profile.word_size != 64 {
            return Err("physical Nat word metadata requires the audited native64 profile".into());
        }
        self.physical_runtime()?;
        Ok(&source_manifest::nat_word_format::NATIVE)
    }

    /// Select only the actual checked primitive under the audited OS-thread
    /// runtime. This is metadata, not a callback, environment or custody proof.
    /// The caller must borrow this definition from the same production view
    /// and validate its original checked result/effect/capture authority.
    pub fn concurrent_operation(&self, definition: &crate::core::FnDef)
        -> Result<Option<crate::core::ConcOp>, String> {
        use crate::core::{ArtifactProfile, ConcOp, PrimOp};
        let Some(PrimOp::Conc(operation)) = definition.prim else { return Ok(None) };
        if !matches!(operation, ConcOp::WithScope | ConcOp::Spawn | ConcOp::JoinN(_)
            | ConcOp::PollCancel | ConcOp::IoSleep) { return Ok(None); }
        // Codegen chooses coop_tasks from the actual artifact, not the triple.
        if self.profile.artifact != ArtifactProfile::Native {
            return Err("physical task execution requires the audited native, non-cooperative artifact".into());
        }
        self.physical_runtime()?;
        let arity = match operation {
            ConcOp::JoinN(width) => width.checked_add(1).ok_or("task join arity overflow")?,
            _ => operation.arity(),
        };
        if definition.arity() != arity || definition.repr.params.len() != arity
            || definition.repr.params.iter().enumerate()
                .any(|(index, class)| *class != operation.parameter_class(index)) {
            return Err("actual task primitive differs from its canonical parameter ABI".into());
        }
        // withScope returns the actual callback's word. No class can supply
        // that callback's type or prove its returned object remains alive.
        if !matches!(definition.repr.result, Some(crate::repr::Class::Raw
            | crate::repr::Class::Obj | crate::repr::Class::TObj)) {
            return Err("actual task primitive has no resolved word result ABI".into());
        }
        Ok(Some(operation))
    }

    /// Select only this borrowed occurrence's actual native emitter and the
    /// SAME selected artifact/profile. This does not prove a callback scheme,
    /// reachability, an allocation, ownership, or writable memory permission.
    pub fn concurrent_occurrence(&self, occurrence: &CountedPrimitiveOccurrence<'_>)
        -> Result<Option<crate::core::ConcOp>, String> {
        use crate::core::ConcOp;
        let operation = occurrence.operation();
        if !matches!(operation, ConcOp::WithScope | ConcOp::Spawn | ConcOp::JoinN(_)
            | ConcOp::PollCancel | ConcOp::IoSleep) { return Ok(None); }
        if !std::ptr::eq(self.profile, occurrence.profile()) {
            return Err("concurrent occurrence belongs to another selected profile".into());
        }
        if occurrence.emission.cooperative() {
            return Err("physical task execution requires the audited native, non-cooperative artifact".into());
        }
        let selected = occurrence.header().runtime_artifact()
            .ok_or("actual counted primitive has no selected runtime artifact")?;
        let actual = self.physical_runtime()?;
        if !std::sync::Arc::ptr_eq(&actual.inner, &selected.inner) {
            return Err("concurrent occurrence belongs to another selected runtime attachment".into());
        }
        Ok(Some(operation))
    }

    pub fn join_layout(&self, definition: &crate::core::FnDef) -> Result<Option<JoinLayout>, String> {
        if !matches!(definition.prim, Some(crate::core::PrimOp::Conc(crate::core::ConcOp::JoinN(_)))) {
            return Ok(None);
        }
        Ok(self.concurrent_operation(definition)?.and_then(JoinLayout::from_selected_operation))
    }

    pub fn join_occurrence_layout(&self, occurrence: &CountedPrimitiveOccurrence<'_>) -> Result<Option<JoinLayout>, String> {
        Ok(self.concurrent_occurrence(occurrence)?.and_then(JoinLayout::from_selected_operation))
    }

    #[crate::grows_stack]
    pub fn header_bytes(&self) -> usize { source_manifest::bytes_layout::header_bytes() }
    pub fn bytes_length_offset(&self) -> usize { source_manifest::bytes_layout::length_offset() }
    pub fn bytes_data_offset(&self) -> usize { source_manifest::bytes_layout::data_offset() }
    pub fn bytes_payload_size(&self) -> usize { source_manifest::bytes_layout::payload_size() }
    pub fn bytes_payload_align(&self) -> usize { source_manifest::bytes_layout::payload_align() }
    pub fn bytes_view_owner_offset(&self) -> usize { source_manifest::bytes_layout::view_owner_offset() }
    pub fn bytes_view_payload_size(&self) -> usize { source_manifest::bytes_layout::view_payload_size() }

    /// Mirrors the actual as_bytes dispatch, not the nominal Bytes carrier.
    pub fn readable_bytes_kind(&self, kind: u8) -> bool {
        matches!(kind, block::KIND_BYTES | block::KIND_BYTES_STATIC | block::KIND_BYTES_MAPPED | block::KIND_BYTES_VIEW)
    }

    /// Mirrors as_bytes_mut. A readonly value has the defined ReadOnly fault;
    /// it is never promoted to writable by its source type or readable span.
    pub fn writable_bytes_kind(&self, kind: u8) -> bool { kind == block::KIND_BYTES }

    pub(crate) fn bytes_kind(&self) -> u8 { block::KIND_BYTES }
    pub(crate) fn bytes_readable_kinds(&self) -> [u8; 4] {
        [block::KIND_BYTES, block::KIND_BYTES_STATIC, block::KIND_BYTES_MAPPED, block::KIND_BYTES_VIEW]
    }
    pub(crate) fn header_kind_shift(&self) -> u32 { block::KIND_SHIFT }
    pub(crate) fn header_kind_mask(&self) -> u64 { (1u64 << block::KIND_BITS) - 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actual_shared_bytes_layout_is_used_without_a_replica() {
        assert_eq!(block::BYTES_LEN_OFFSET, std::mem::offset_of!(block::BytesPayload, len));
        assert_eq!(block::BYTES_DATA_OFFSET, std::mem::offset_of!(block::BytesPayload, data));
        assert_eq!(block::BYTES_PAYLOAD_SIZE, std::mem::size_of::<block::BytesPayload>());
        assert_eq!(block::BYTES_VIEW_OWNER_OFFSET, std::mem::offset_of!(block::BytesViewPayload, owner));
        assert_eq!(block::HEADER_BYTES, std::mem::size_of::<u64>());
        assert_eq!(source_manifest::bytes_layout::header_bytes(), block::HEADER_BYTES);
        assert_eq!(source_manifest::bytes_layout::length_offset(), block::BYTES_LEN_OFFSET);
        assert_eq!(source_manifest::bytes_layout::data_offset(), block::BYTES_DATA_OFFSET);
        assert_eq!(source_manifest::bytes_layout::payload_size(), block::BYTES_PAYLOAD_SIZE);
        assert_eq!(source_manifest::bytes_layout::payload_align(), block::BYTES_PAYLOAD_ALIGN);
    }
}

pub use cinch_bootstrap::runtime_build::{RuntimeArtifactAuthority, RuntimeBuildReceipt};
pub use source_manifest::{RuntimeForeignOperation, RuntimeBuiltinOperation, RuntimeCAbiDescriptor};
pub use source_manifest::{RuntimeBytesProducerOperation, RuntimeBytesProducerDescriptor};
pub use source_manifest::RuntimeNatWordFormat;
pub use source_manifest::RuntimeAllocatorDescriptor;

struct RuntimeArtifactInner {
    authority: RuntimeArtifactAuthority,
    profile_debug: String,
    archive_digest: [u8; 32],
    _build: Option<tempfile::TempDir>,
}

/// A checked-program adapter over the SAME canonical opaque runtime authority.
/// There is no constructor from a receipt, archive path or caller-supplied hash.
#[derive(Clone)]
pub struct SelectedRuntimeArtifact {
    inner: std::sync::Arc<RuntimeArtifactInner>,
}

impl SelectedRuntimeArtifact {
    pub fn from_authority(authority: &RuntimeArtifactAuthority,
        context: &CheckedCoreAssertionContext<'_>) -> Result<Self, String> {
        Self::from_authority_for_profile(authority,
            context.target().ok_or("runtime attachment has no actual selected profile")?)
    }

    pub fn from_authority_for_profile(authority: &RuntimeArtifactAuthority,
        profile: &TargetProfile) -> Result<Self, String> {
        Self::attach(authority.clone(), profile, None)
    }

    pub(crate) fn from_actual_build_for_profile(authority: RuntimeArtifactAuthority,
        profile: &TargetProfile, build: tempfile::TempDir) -> Result<Self, String> {
        Self::attach(authority, profile, Some(build))
    }

    fn attach(authority: RuntimeArtifactAuthority, profile: &TargetProfile,
        build: Option<tempfile::TempDir>) -> Result<Self, String> {
        let expected = authority.receipt().archive_sha256();
        if expected.len() != 64 { return Err("runtime authority has no exact archive identity".into()); }
        let mut archive_digest = [0u8; 32];
        for (index, byte) in archive_digest.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&expected[index * 2..index * 2 + 2], 16)
                .map_err(|error| error.to_string())?;
        }
        let artifact = Self { inner: std::sync::Arc::new(RuntimeArtifactInner {
            authority, profile_debug: format!("{profile:?}"), archive_digest, _build: build }) };
        artifact.verify_for(&RuntimeAbi::from_profile(profile, None)?)?;
        Ok(artifact)
    }

    pub fn authority(&self) -> &RuntimeArtifactAuthority { &self.inner.authority }
    #[crate::grows_stack]
    pub fn receipt(&self) -> &RuntimeBuildReceipt { self.authority().receipt() }
    #[crate::grows_stack]
    pub fn archive_path(&self) -> &std::path::Path { self.authority().archive_path() }
    pub fn archive_digest(&self) -> &[u8; 32] { &self.inner.archive_digest }

    pub fn verify_for(&self, abi: &RuntimeAbi<'_>) -> Result<(), String> {
        let profile = abi.profile();
        let (version, _, _, triple) = self.authority().physical_identity()
            .ok_or("runtime artifact has no audited native semantic/build-input authority")?;
        let receipt = self.receipt();
        if version != crate::interface::RUNTIME_ABI_VERSION || triple != profile.triple
            || receipt.implementation_sha256() != runtime_digest_hex(abi.implementation_hash())
            || receipt.profile().get_u64("word_size") != Some(profile.word_size as u64)
            || receipt.profile().get_str("endian") != Some(profile.endian.as_str())
            || receipt.profile().get_bool("reclaim") != Some(profile.reclaim)
            || receipt.target_cfg("target_arch") != Some(profile.arch.as_str())
            || receipt.target_cfg("target_pointer_width").and_then(|bits| bits.parse::<u32>().ok()) != Some(profile.word_size)
            || receipt.target_cfg("target_endian") != Some(profile.endian.as_str())
            || self.inner.profile_debug != format!("{profile:?}") {
            return Err("selected runtime artifact belongs to another actual implementation or profile".into());
        }
        Ok(())
    }
}


pub(crate) fn runtime_digest_hex(digest: &[u8; 32]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(64);
    for byte in digest { write!(text, "{byte:02x}").expect("infallible digest writer"); }
    text
}

#[derive(Clone, Copy, Debug)]
pub struct JoinLayout { layout: source_manifest::join_layout::Layout }
impl JoinLayout {
    /// Only metadata: callers authenticate their actual FnDef or borrowed
    /// primitive-emission occurrence before selecting this canonical shape.
    pub(crate) fn from_selected_operation(operation: crate::core::ConcOp) -> Option<Self> {
        let crate::core::ConcOp::JoinN(width) = operation else { return None };
        Some(Self { layout: source_manifest::join_layout::Layout::new(width) })
    }
    #[crate::grows_stack]
    pub fn width(self) -> usize { self.layout.width() }
    #[crate::grows_stack]
    pub fn tuple_tag(self) -> u64 { self.layout.tuple_tag() }
    #[crate::grows_stack]
    pub fn ok_tag(self) -> u64 { self.layout.ok_tag() }
    #[crate::grows_stack]
    pub fn ok_field_class(self) -> crate::repr::Class { native_join_class(self.layout.ok_field_class()) }
    #[crate::grows_stack]
    pub fn forwards_member_result(self) -> bool { self.layout.forwards_member_result() }
    #[crate::grows_stack]
    pub fn failure_forwards_member_result(self) -> bool { self.layout.failure_forwards_member_result() }
    pub fn reported_mask_bits(self) -> usize { source_manifest::join_layout::MASK_BITS }
    #[crate::grows_stack]
    pub fn mask_reports_slot(self, slot: usize) -> bool { self.layout.mask_reports_slot(slot) }
    #[crate::grows_stack]
    pub fn tuple_field_class(self, slot: usize, actual_runtime_mask: u64) -> Result<crate::repr::Class, String> {
        self.layout.tuple_field_class(slot, actual_runtime_mask).map(native_join_class)
            .ok_or_else(|| "JoinN tuple slot is outside the actual width".into())
    }
}

pub(crate) fn native_join_class(class: source_manifest::join_layout::FieldClass) -> crate::repr::Class {
    use source_manifest::join_layout::FieldClass;
    match class { FieldClass::Raw => crate::repr::Class::Raw,
        FieldClass::TObj => crate::repr::Class::TObj, FieldClass::Obj => crate::repr::Class::Obj }
}
