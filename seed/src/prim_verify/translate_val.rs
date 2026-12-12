//! Translation Validation (`Core` → `Core` optimizer & `Core` → emitted LLVM IR).
//!
//! Lowers pure scalar/branching, interprocedural, tail-recursive, and stack-aggregate
//! Cinch [`crate::core::FnDef`] bodies directly into the shared [`super::sem::SemGraph`]
//! and proves:
//! 1. **Optimizer validation (`validate_core_transform`):**
//!    `SemGraph(Core_before) == SemGraph(Core_after)` across `simplify::simplify`.
//! 2. **Codegen validation (`validate_core_vs_llvm`):**
//!    `SemGraph(Core) ⊑ SemGraph(emitted LLVM IR)` for `codegen::emit`, proving
//!    the emitted LLVM function is UB-free, poison-free, and bit-for-bit identical
//!    to the Core function with a kernel-checked LRAT proof, including:
//!    - Interprocedural calls (modeled body inlining; unresolved calls are rejected).
//!    - Tail-recursive / bounded loops (inductive loop-step bisimulation cutting the loop backedge).
//!    - Aggregate / `#[repr(C)]` / `#[repr(value)]` struct & `FixedArray` symbolic slot/GEP memory ops.
//! 3. **Perceus RC / drop-insertion safety (`validate_fn_rc_safety` / `validate_module_rc_safety`):**
//!    Audits emitted LLVM functions for balanced `@cinch.rc.dup.*` / `@cinch.rc.drop.*` /
//!    `@cinch_free` / `@cinch_frame_release` ownership across CFG paths, rejecting
//!    double-free, use-after-free, unbalanced branch drops, and RC leaks.
//!
//! TODO(verify-opt): Add Alive2-style LLVM IR-to-IR translation validation across
//! `opt -O2` / clang optimization passes (`validate_llvm_opt_pass`), comparing
//! pre-optimization and post-optimization LLVM IR modules for UB/poison refinement.

use super::llvm_ir::{
    lower_llvm_fragment, lower_llvm_fragment_with_uf_reach, UfCallHookReach, LLVM_SEMANTICS_ID,
};
use super::sem::{NodeId, Obligation, ObligationKind, SemGraph, SemParam, SemProgram, SemTy, SemVal};
use super::{Policy, SemError, VerificationStatus, VerifierEngine};
use crate::core::{
    BitOp, CmpOp, Core, CPat, FnDef, LocalId, PrimOp, Program, ValOp, ValueLayout, ValueLayoutKind,
};
use crate::repr::Class;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use sha2::{Digest, Sha256};
use crate::source_carriers::CheckedCoreAssertionContext;
use crate::types::{Scalar, Ty};
use std::borrow::Cow;

pub const CORE_TV_SEMANTICS_ID: &str = "cinch-core-tv@1";

/// Entry domain of an actual native production assertion. This does not change
/// any Source argument domain or grant runtime/physical-memory permission.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CoreActivationContract {
    #[default]
    AllAmbientStates,
    /// Conditional on a normal Source activation of the root. Every composed
    /// ordinary call must establish the same obligation from its current fiber.
    ExplicitNormalSourceCalls,
}

impl CoreActivationContract {
    fn description(self) -> &'static str {
        match self {
            Self::AllAmbientStates => "activation_contract=all_ambient_states (no idle entry assumption)",
            Self::ExplicitNormalSourceCalls =>
                "activation_contract=explicit_normal_source_calls (conditional on root fiber idle at entry; composed ordinary calls must establish current-fiber idle; all original Source arguments retained; no physical permission)",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TvFunctionReport {
    pub fn_name: String,
    pub stage: String,
    pub status: String,
    pub details: String,
}

fn class_to_sem_ty(class: &Class) -> Option<SemTy> {
    match class {
        Class::Raw => Some(SemTy::Bv(64)),
        Class::Wide => Some(SemTy::Bv(128)),
        _ => None,
    }
}

struct AuthorityHash(Sha256);
impl std::fmt::Write for AuthorityHash {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        self.0.update(text.as_bytes());
        Ok(())
    }
}

// Source argument identities of a real partial __apply allocation. Captured
// values remain solely in CoreVal and the existing counted closure ledger.
#[derive(Clone, Debug)]
struct PhysicalPartialApplication {
    program: usize,
    profile: usize,
    header: usize,
    archive: [u8; 32],
    callee: crate::core::GlobalId,
    creator: crate::core::GlobalId,
    creator_result: Option<LocalId>,
    supplied: usize,
    segments: Vec<PhysicalPartialSegment>,
}

#[derive(Clone, Debug)]
struct PhysicalPartialSegment {
    caller: crate::core::GlobalId,
    result: LocalId,
    start: usize,
    source_start: usize,
    supplied: usize,
}

fn physical_partial_source<'r>(registry: &'r UfRegistry, block: usize,
    view: &crate::driver::CountedProgramView<'_>) -> Result<Option<&'r PhysicalPartialApplication>, String> {
    let allocation = registry.physical.blocks.get(block)
        .ok_or("partial application has a foreign closure generation")?;
    let Some(source) = allocation.partial_source.as_ref() else { return Ok(None) };
    if source.program != view.program() as *const Program as usize
        || source.profile != view.profile() as *const crate::core::TargetProfile as usize
        || source.header != view.source_header() as *const _ as usize
        || registry.physical.runtime_archive != Some(source.archive)
        || allocation.closure_worker.as_ref() != Some(&source.callee)
        || source.supplied >= view.definition(&source.callee)?.arity() {
        return Err("partial application belongs to another actual program, worker, profile, or runtime".into());
    }
    let mut through = 0usize;
    for segment in &source.segments {
        if segment.start != through || segment.supplied == 0 {
            return Err("partial application has no complete ordered capture-prefix provenance".into());
        }
        through = through.checked_add(segment.supplied).ok_or("partial capture prefix overflow")?;
    }
    if through != source.supplied {
        return Err("partial application capture-prefix provenance differs from its allocation".into());
    }
    Ok(Some(source))
}

fn physical_segment_residual<'a>(segment: &PhysicalPartialSegment,
    view: &crate::driver::CountedProgramView<'a>) -> Result<&'a Ty, String> {
    let checked = view.checked_call_result(&segment.caller, segment.result)?;
    let through = segment.source_start.checked_add(segment.supplied)
        .ok_or("partial source arrow prefix overflow")?;
    let mut ty = checked.callee_type()?;
    for slot in 0..through {
        if slot < checked.implicit_prefix() { continue; }
        let (domain, result) = physical_callback_arrow(ty)?;
        if !view.source_header().unifier().conv_eq(domain, checked.parameter_type(slot)?) {
            return Err("partial source argument Gamma differs from its actual instantiated arrow".into());
        }
        ty = result;
    }
    Ok(ty)
}

fn physical_partial_closure_type<'a>(registry: &UfRegistry, block: usize,
    view: &crate::driver::CountedProgramView<'a>) -> Result<Option<&'a Ty>, String> {
    let Some(source) = physical_partial_source(registry, block, view)? else { return Ok(None) };
    let segment = source.segments.last().ok_or("partial application has no source creator")?;
    let residual = physical_segment_residual(segment, view)?;
    physical_callback_arrow(residual)?;
    Ok(Some(residual))
}

fn physical_partial_closure_alias<'a>(registry: &UfRegistry, block: usize,
    caller: &crate::core::GlobalId, local: LocalId,
    view: &crate::driver::CountedProgramView<'a>) -> Result<Option<&'a Ty>, String> {
    let Some(source) = physical_partial_source(registry, block, view)? else { return Ok(None) };
    let ty = physical_partial_closure_type(registry, block, view)?
        .ok_or("partial closure alias has no retained residual arrow")?;
    // Only the actual emitted creator binder may correspond to the WHOLE
    // source application's result. Ordinary aliases must retain their own Gamma.
    if caller != &source.creator || Some(local) != source.creator_result {
        let actual = view.local_type(caller, local)?;
        if !view.source_header().unifier().conv_eq(actual, ty) {
            return Err("partial closure alias Gamma differs from its actual residual arrow".into());
        }
    }
    Ok(Some(ty))
}

fn physical_partial_argument_matches(view: &crate::driver::CountedProgramView<'_>,
    caller: &FnDef, arguments: &[Core], checked: &crate::source_carriers::CheckedOrdinaryCall<'_>,
    source_start: usize) -> Result<(), String> {
    for (offset, argument) in arguments.iter().enumerate() {
        let slot = source_start.checked_add(offset).ok_or("partial argument slot overflow")?;
        // A genuine immediate Nat producer can meet this successful call's
        // actual Nat argument judgement without inventing a Source local.
        // Unknown/Meta Gamma, signed literals and boxed producers prove none.
        if matches!(argument, Core::ConstBig { nat: true, .. })
            && view.source_header().unifier().conv_eq(checked.parameter_type(slot)?, &Ty::Nat)
            && view.native_literal_immediate(caller, argument)?.is_some() {
            continue;
        }
        view.check_call_argument(caller, argument, checked, slot)?;
    }
    Ok(())
}

// A source application may be emitted as several __apply prefixes. First try
// the remainder of that SAME successful source call. A distinct source call
// must instead meet the actual retained residual arrow and its own real Gamma.
fn physical_partial_next_segment(registry: &UfRegistry, previous: Option<usize>,
    worker: &FnDef, supplied: usize, pod: PodContext<'_>) -> Result<PhysicalPartialSegment, String> {
    let view = pod.production.ok_or("partial application requires its actual counted view")?;
    let invocation = pod.invocation.ok_or("partial application has no actual creating callsite")?;
    if !std::ptr::eq(view.definition(&worker.id)?, worker) {
        return Err("partial worker is not the actual counted definition".into());
    }
    crate::codegen::emitted_call_result(invocation.caller, invocation.site)?;
    let Core::App(head, arguments) = invocation.site else {
        return Err("partial application creator is not a live actual application".into());
    };
    let previous = previous.map(|block| physical_partial_source(registry, block, view))
        .transpose()?.flatten();
    let start = previous.map_or(0, |source| source.supplied);
    if supplied != start.checked_add(arguments.len()).ok_or("partial supplied argument overflow")?
        || arguments.is_empty() || supplied > worker.arity() {
        return Err("partial supplied values differ from their actual captured/new argument telescope".into());
    }
    if let Some(previous) = previous {
        if previous.callee != worker.id { return Err("partial application changed its actual worker".into()); }
        let old = previous.segments.last().ok_or("partial application has no original source call")?;
        let checked = view.checked_call_result(&old.caller, old.result)?;
        let source_start = old.source_start.checked_add(old.supplied).ok_or("partial source slot overflow")?;
        if source_start.checked_add(arguments.len()).is_some_and(|end| end <= checked.runtime_arity())
            && physical_partial_argument_matches(view, invocation.caller, arguments, &checked, source_start).is_ok() {
            return Ok(PhysicalPartialSegment { caller: old.caller.clone(), result: old.result,
                start, source_start, supplied: arguments.len() });
        }
    }
    let (checked, result) = view.checked_call_at(invocation.caller, invocation.site)
        .map_err(|error| format!("partial worker={} supplied={} previous-prefix={start}: {error}", worker.id.0, supplied))?;
    if let Some(previous) = previous {
        let residual = physical_segment_residual(previous.segments.last()
            .ok_or("partial creator source is absent")?, view)?;
        if !view.source_header().unifier().conv_eq(residual, checked.callee_type()?) {
            let old = previous.segments.last().ok_or("partial creator source is absent")?;
            let original = view.checked_call_result(&old.caller, old.result)?;
            let next_slot = old.source_start.checked_add(old.supplied).ok_or("partial source slot overflow")?;
            let remainder = physical_partial_argument_matches(view, invocation.caller, arguments, &original, next_slot);
            return Err(format!("actual later application Gamma differs from retained partial closure arrow: worker={} caller={} site={:?} captured={} prior-caller={} prior-result={:?} next-source-slot={} retained-residual={residual:?} actual-callee={:?} old-remainder={remainder:?}",
                worker.id.0, invocation.caller.id.0, invocation.site, previous.supplied,
                old.caller.0, old.result, next_slot, checked.callee_type()?));
        }
        // The value dispatched by the existing evaluator is this exact block;
        // an indirect source target does not supply independent worker authority.
        if !matches!(checked.target(), crate::source_carriers::OrdinaryCallTarget::Indirect) {
            checked.require_callee(view.original_unit(&worker.id)?)?;
        }
    } else {
        checked.require_callee(view.original_unit(&worker.id)?)?;
        if let Core::Var(local) = head.as_ref() {
            let (input, lowered) = view.origins().projection().source_local(&invocation.caller.id, *local)?;
            if view.source_header().checked_local_origin(input, lowered)? != checked.original_callee() {
                return Err("partial creator does not retain its actual selected source callee".into());
            }
        }
        for slot in 0..arguments.len() {
            if view.call_parameter_slot(worker, slot)? != slot {
                return Err("partial creator lacks its ordered original runtime argument prefix".into());
            }
        }
    }
    physical_partial_argument_matches(view, invocation.caller, arguments, &checked, 0)?;
    let segment = PhysicalPartialSegment { caller: invocation.caller.id.clone(), result,
        start, source_start: 0, supplied: arguments.len() };
    // Check the actual instantiated arrows even when a whole source call was
    // split before its return-type binder. Never use that whole return type.
    physical_segment_residual(&segment, view)?;
    Ok(segment)
}

fn record_physical_partial_binding(registry: &mut UfRegistry,
    view: &crate::driver::CountedProgramView<'_>, segment: &PhysicalPartialSegment) -> Result<(), String> {
    use std::fmt::Write as _;
    let checked = view.checked_call_result(&segment.caller, segment.result)?;
    let mut binding = AuthorityHash(Sha256::new());
    write!(binding, "actual-partial-instantiation@1\0{:?}\0{:?}\0{:?}\0{:?}\0{:?}\0",
        (&segment.caller, segment.result, segment.start, segment.source_start, segment.supplied),
        checked.selected_method(), checked.original_result(), checked.callee_type()?,
        physical_segment_residual(segment, view)?).expect("infallible partial binding writer");
    for slot in segment.source_start..segment.source_start.checked_add(segment.supplied)
        .ok_or("partial binding slot overflow")? {
        write!(binding, "{:?}\0{:?}\0", checked.original_arguments().get(slot), checked.parameter_type(slot)?)
            .expect("infallible partial binding writer");
    }
    registry.ordinary_call_bindings.insert(binding.0.finalize().into());
    Ok(())
}

fn physical_partial_parameter<'a>(registry: &UfRegistry, block: usize,
    worker: &FnDef, slot: usize, pod: PodContext<'a>)
    -> Result<(crate::source_carriers::CheckedOrdinaryCall<'a>, usize), String> {
    let view = pod.production.ok_or("partial call parameter has no actual counted view")?;
    let source = physical_partial_source(registry, block, view)?
        .ok_or("partial call parameter has no actual source capture provenance")?;
    let segment;
    let selected = if slot < source.supplied {
        source.segments.iter().find(|segment| slot >= segment.start && slot - segment.start < segment.supplied)
            .ok_or("partial parameter is absent from its ordered saved prefix")?
    } else {
        segment = physical_partial_next_segment(registry, Some(block), worker, worker.arity(), pod)?;
        &segment
    };
    let original_slot = selected.source_start.checked_add(slot - selected.start)
        .ok_or("partial parameter source slot overflow")?;
    Ok((view.checked_call_result(&selected.caller, selected.result)?, original_slot))
}

#[derive(Clone, Copy, Debug)]
struct PhysicalNativeDictionaryOrigin(usize);

#[derive(Clone, Debug)]
struct PhysicalNativeDictionaryProducer {
    graph: u64,
    archive: [u8; 32],
    plan: crate::codegen::NativeDictionaryEmission,
    _program: usize,
    _caller: usize,
    _source_node: usize,
    _profile: usize,
    _artifact_attachment: usize,
}

fn record_physical_native_dictionary(g: &SemGraph, uf: &mut UfRegistry,
    pod: PodContext<'_>, site: &Core) -> Result<PhysicalNativeDictionaryOrigin, String> {
    let view = pod.production.ok_or("native dictionary requires actual counted producer context")?;
    let call = pod.invocation.ok_or("native dictionary has no actual producing definition")?;
    let caller = view.definition(&call.caller.id)?;
    if !std::ptr::eq(caller, call.caller) || !std::ptr::eq(call.site, site) {
        return Err("native dictionary does not borrow its actual counted caller/site".into());
    }
    let abi = pod_runtime_abi(pod)?;
    let artifact = abi.physical_runtime()?;
    let archive = *artifact.archive_digest();
    if uf.physical.runtime_archive != Some(archive) {
        return Err("native dictionary belongs to another selected runtime attachment".into());
    }
    let plan = crate::codegen::native_dictionary_emission(view.program(), caller, site,
        view.profile(), view.emit_modules()).map_err(|error| error.to_string())?;
    for (name, _) in plan.methods() {
        let method = view.program().fns.iter().find(|method| method.id.0 == *name)
            .ok_or("native dictionary method lost its actual counted definition")?;
        let original = view.original_unit(&method.id)?;
        if view.source_header().scheme(original).is_err() {
            view.source_header().checked_closure_type(original)?;
        }
    }
    let origin = PhysicalNativeDictionaryOrigin(uf.native_dictionary_producers.len());
    uf.native_dictionary_producers.push(PhysicalNativeDictionaryProducer {
        graph: g.arena_identity(), archive, plan,
        _program: view.program() as *const Program as usize,
        _caller: caller as *const FnDef as usize, _source_node: site as *const Core as usize,
        _profile: view.profile() as *const crate::core::TargetProfile as usize,
        _artifact_attachment: artifact as *const _ as usize });
    Ok(origin)
}

fn physical_dictionary_is_immortal(g: &SemGraph, uf: &UfRegistry, value: &CoreVal)
    -> Result<bool, String> {
    let CoreVal::Dictionary { instance, arguments, native: Some(origin) } = value else { return Ok(false) };
    let producer = uf.native_dictionary_producers.get(origin.0)
        .ok_or("native dictionary producer identity is absent")?;
    if producer.graph != g.arena_identity() || uf.physical.runtime_archive != Some(producer.archive)
        || producer.plan.instance() != instance {
        return Err("native dictionary producer belongs to another graph, instance, or runtime attachment".into());
    }
    if !producer.plan.immortal() {
        return Err("actual dynamic dictionary factory requires its reached allocation/capture ownership closure".into());
    }
    if !arguments.is_empty() || producer.plan.header_kind() != crate::codegen::block::KIND_DICT
        || producer.plan.fields().iter().any(|field| *field != Class::Obj)
        || producer.plan.fields().len() != producer.plan.methods().len()
        || producer.plan.storage().is_none() || producer.plan.pointer_bytes() != 8 {
        return Err("native static dictionary differs from its canonical storage/header/method plan".into());
    }
    // Both direct and factory routes retain the SAME actual immortal block.
    let _actual_caller_route_is_direct = producer.plan.direct_static();
    Ok(true)
}

#[derive(Clone, Debug)]
struct PhysicalNativeLiteralProducer {
    graph: u64,
    observation: NaturalObservation,
    archive: [u8; 32],
    emission: crate::codegen::NativeBigLiteralEmission,
    // These are actual borrowed producer identities, never name-derived keys.
    _program: usize,
    _caller: usize,
    _source_node: usize,
    _profile: usize,
    _artifact_attachment: usize,
}

fn record_physical_native_natural_literal(g: &SemGraph, uf: &mut UfRegistry,
    pod: PodContext<'_>, site: &Core, observation: &NaturalObservation) -> Result<(), String> {
    let invocation = pod.invocation.ok_or("native literal has no actual producing definition")?;
    let definition = pod_checked_definition(pod, &invocation.caller.id)?;
    if !std::ptr::eq(definition, invocation.caller) || !std::ptr::eq(invocation.site, site) {
        return Err("native literal does not borrow its actual checked/counting caller and site".into());
    }
    let profile = pod_checked_profile(pod)?;
    let abi = pod_runtime_abi(pod)?;
    let artifact = abi.physical_runtime()?;
    let archive = *artifact.archive_digest();
    if uf.physical.runtime_archive != Some(archive) {
        return Err("native literal belongs to another selected runtime attachment".into());
    }
    let emission = crate::codegen::native_big_literal_emission(definition, site, profile)?;
    if !emission.natural() {
        return Err("native natural producer is an actual signed-integer literal".into());
    }
    let producer = PhysicalNativeLiteralProducer { graph: g.arena_identity(),
        observation: observation.clone(), archive, emission,
        _program: pod_actual_program(pod)? as *const Program as usize,
        _caller: definition as *const FnDef as usize, _source_node: site as *const Core as usize,
        _profile: profile as *const crate::core::TargetProfile as usize,
        _artifact_attachment: artifact as *const _ as usize };
    if uf.native_literal_producers.insert(observation.identity, producer).is_some() {
        return Err("actual native literal reused an existing per-value observation identity".into());
    }
    Ok(())
}

fn physical_natural_literal_is_immediate(g: &SemGraph, uf: &UfRegistry,
    observation: &NaturalObservation) -> Result<bool, String> {
    let Some(producer) = uf.native_literal_producers.get(&observation.identity) else { return Ok(false) };
    if producer.graph != g.arena_identity() || producer.observation.word != observation.word
        || producer.observation.beyond != observation.beyond
        || uf.physical.runtime_archive != Some(producer.archive) {
        return Err("native literal producer belongs to another graph, value, or runtime attachment".into());
    }
    if producer.emission.immediate_word().is_none() {
        return Err("actual boxed natural literal requires its native allocation/ownership closure".into());
    }
    Ok(true)
}

/// Tracks uninterpreted pure scalar calls `(callee, args) -> fresh_param_node`
/// so Ackermann congruence axioms `(/\i a_i == b_i) => res_a == res_b` can be
/// conjoined into pure bit-vector LRAT obligations.
#[derive(Clone, Debug, Default)]
pub(crate) struct UfRegistry {
    pub(crate) next_param_idx: usize,
    pub(crate) calls: Vec<(String, Vec<NodeId>, SemTy, NodeId)>,
    implementation_names: Option<BTreeSet<String>>,
    faults: Vec<NodeId>,
    world_facts: Vec<NodeId>,
    runtime_abi_hash: Option<[u8; 32]>,
    allocation_serial: u64,
    core_steps: usize,
    byte_comparisons: Vec<ByteComparison>,
    byte_input_domains: Vec<ActualByteInputDomainReceipt>,
    physical: PhysicalState,
    physical_invocations: Vec<PhysicalProtocolInvocation>,
    ordinary_call_bindings: BTreeSet<[u8; 32]>,
    public_observations: BTreeSet<NodeId>,
    activation_exits: HashMap<u64, NodeId>,
    effect_control: Option<CoreEffectControl>,
    effect_control_observed: bool,
    activation_contract: CoreActivationContract,
    proof_site_results: Vec<NodeId>,
    proof_allocation_floor: Option<u64>,
    loop_cut: Option<CoreLoopCut>,
    loop_terminal: bool,
    natural_identity: u64,
    native_literal_producers: HashMap<u64, PhysicalNativeLiteralProducer>,
    native_dictionary_producers: Vec<PhysicalNativeDictionaryProducer>,
    natural_requirements: Vec<NodeId>,
    natural_checked: usize,
    core_loop_bindings: BTreeSet<String>,
    actual_vector_certificates: Vec<ActualVectorBodyCertificate>,
}

impl UfRegistry {
    #[crate::grows_stack]
    fn new(start_param_idx: usize) -> Self {
        Self {
            next_param_idx: start_param_idx,
            calls: Vec::new(),
            implementation_names: None,
            faults: Vec::new(),
            world_facts: Vec::new(),
            runtime_abi_hash: None,
            allocation_serial: 0,
            core_steps: 65_536,
            byte_comparisons: Vec::new(),
            byte_input_domains: Vec::new(),
            physical: PhysicalState::default(),
            physical_invocations: Vec::new(),
            ordinary_call_bindings: BTreeSet::new(),
            public_observations: BTreeSet::new(),
            activation_exits: HashMap::new(),
            effect_control: None,
            effect_control_observed: false,
            activation_contract: CoreActivationContract::AllAmbientStates,
            proof_site_results: Vec::new(),
            proof_allocation_floor: None,
            loop_cut: None,
            loop_terminal: false,
            natural_identity: 0,
            native_literal_producers: HashMap::new(),
            native_dictionary_producers: Vec::new(),
            natural_requirements: Vec::new(),
            natural_checked: 0,
            core_loop_bindings: BTreeSet::new(),
            actual_vector_certificates: Vec::new(),
        }
    }

    fn record(
        &mut self,
        g: &mut SemGraph,
        callee: &str,
        args: &[NodeId],
        ret_ty: SemTy,
    ) -> NodeId {
        // Exact structural reuse when same callee & identical NodeId args appear in same graph.
        for (c, prev_args, prev_ty, res) in &self.calls {
            if c == callee && prev_args.as_slice() == args && *prev_ty == ret_ty {
                return *res;
            }
        }
        let idx = self.next_param_idx;
        self.next_param_idx += 1;
        let pname = format!("uf_{idx}_{callee}");
        let node = g.param(idx, pname, ret_ty);
        self.calls.push((callee.to_string(), args.to_vec(), ret_ty, node));
        node
    }

    /// Conjoin Ackermann congruence axioms across every pair of calls to the same callee.
    fn ackermann_axioms(&self, g: &mut SemGraph) -> NodeId {
        let mut acc = g.bool_const(true);
        for i in 0..self.calls.len() {
            for j in (i + 1)..self.calls.len() {
                let (ref ca, ref aa, ta, ra) = self.calls[i];
                let (ref cb, ref ab, tb, rb) = self.calls[j];
                if ca != cb || aa.len() != ab.len() || ta != tb {
                    continue;
                }
                let mut same_args = g.bool_const(true);
                for (&x, &y) in aa.iter().zip(ab.iter()) {
                    let eq = match (g.ty(x), g.ty(y)) {
                        (SemTy::Bool, SemTy::Bool) => g.iff(x, y),
                        (SemTy::Bv(64), SemTy::Bv(64)) if ca == "__dma_init_byte" =>
                            dma_address_equal(g, x, y),
                        (SemTy::Bv(w1), SemTy::Bv(w2)) if w1 == w2 => g.bv_eq(x, y),
                        _ => g.bool_const(false),
                    };
                    same_args = g.and(same_args, eq);
                }
                if matches!(g.op(same_args), super::sem::SemOp::BoolConst(false)) {
                    continue;
                }
                let same_res = match ta {
                    SemTy::Bool => g.iff(ra, rb),
                    SemTy::Bv(_) => g.bv_eq(ra, rb),
                    SemTy::Fp(_) => g.bool_const(true),
                };
                let axiom = g.implies(same_args, same_res);
                acc = g.and(acc, axiom);
            }
        }
        acc
    }

    fn collect_sem_params(&self, g: &SemGraph) -> Vec<SemParam> {
        let mut out = Vec::new();
        for (_, _, ty, node) in &self.calls {
            if let super::sem::SemOp::Param { index, name, .. } = g.op(*node) {
                out.push(SemParam {
                    index: *index,
                    name: name.clone(),
                    ty: *ty,
                    signed: true,
                });
            }
        }
        out
    }
}

/// The width of a `raw-load-*` payload and whether it is signed, which decides
/// how the loaded value enters its slot.
fn dma_load_width(callee: &str) -> Option<(u16, bool)> {
    let clean = callee.strip_suffix(".llvm").unwrap_or(callee);
    let suf = clean.strip_prefix("prim/atomic.raw-load-")?;
    let (signed, width) = match suf.strip_prefix('u') {
        Some(width) => (false, width),
        None => (true, suf.strip_prefix('i')?),
    };
    let bits = match width {
        "8" => 8,
        "16" => 16,
        "32" => 32,
        "64" => 64,
        "128" => 128,
        _ => return None,
    };
    Some((bits, signed))
}

fn dma_store_width(callee: &str) -> Option<u16> {
    let clean = callee.strip_suffix(".llvm").unwrap_or(callee);
    let suf = clean.strip_prefix("prim/atomic.raw-store-")?;
    match suf {
        "u8" | "i8" => Some(8),
        "u16" | "i16" => Some(16),
        "u32" | "i32" => Some(32),
        "u64" | "i64" => Some(64),
        "u128" | "i128" => Some(128),
        _ => None,
    }
}

fn dma_address_parts(g: &SemGraph, mut address: NodeId) -> (NodeId, u64) {
    use super::sem::SemOp;
    let mut offset = 0u64;
    loop {
        let next = match g.op(address) {
            SemOp::BvAdd(a, b) => match (g.op(*a), g.op(*b)) {
                (_, SemOp::BvConst { width: 64, bits }) => Some((*a, *bits as u64, false)),
                (SemOp::BvConst { width: 64, bits }, _) => Some((*b, *bits as u64, false)),
                _ => None,
            },
            SemOp::BvSub(a, b) => match g.op(*b) {
                SemOp::BvConst { width: 64, bits } => Some((*a, *bits as u64, true)),
                _ => None,
            },
            _ => None,
        };
        let Some((base, delta, subtract)) = next else { return (address, offset) };
        offset = if subtract { offset.wrapping_sub(delta) } else { offset.wrapping_add(delta) };
        address = base;
    }
}

fn dma_address_equal(g: &mut SemGraph, a: NodeId, b: NodeId) -> NodeId {
    let (base_a, offset_a) = dma_address_parts(g, a);
    let (base_b, offset_b) = dma_address_parts(g, b);
    if base_a == base_b {
        g.bool_const(offset_a == offset_b)
    } else {
        g.bv_eq(a, b)
    }
}

/// One chronological byte world for Core, LLVM and Bytes observations.
/// A copy's source is read from the complete prestate, including overlap.
#[derive(Clone, Debug)]
enum DmaWrite {
    Byte { reach: NodeId, address: NodeId, value: NodeId },
    PhysicalVectorXor { reach: NodeId, base: NodeId, length: NodeId, capacity: NodeId,
        key: NodeId, certificate: super::vector_memory::VerifiedXorRegion, span: PhysicalSpanWitness },
    RawVectorXor { reach: NodeId, base: NodeId, length: NodeId, key: NodeId,
        certificate: super::vector_memory::VerifiedRawXorRegion, span: Option<PhysicalSpanWitness> },
    Fill { reach: NodeId, base: NodeId, count: NodeId, value: NodeId },
    Copy { reach: NodeId, destination: NodeId, source: NodeId, count: NodeId, prestate: usize },
    /// An actual concurrent transition whose byte-write frame is not closed.
    /// It is not a fresh heap: later reads must fail unless an actual overwrite
    /// establishes the observed byte independently of the earlier world.
    InterferenceBarrier { reach: NodeId },
    CorePrefix { reach: NodeId, domain: loop_prefix::RawCorePrefixDomain, arguments: Vec<NodeId>,
        certificate: CoreLoopCertificate, span: Option<PhysicalSpanWitness> },
    /// Definition of a LOCAL induction state, never a runtime write or an
    /// admitted recursive summary. Only its private proof arena may read it.
    CoreInductionPrefix { arena: u64,
        domain: loop_prefix::RawCorePrefixDomain, through: NodeId,
        key_mode: loop_prefix::PrefixKeyMode },
}

include!("core_loop_journal.rs");

impl DmaWrite {
    #[crate::grows_stack]
    fn remap(&self, nodes: &[NodeId]) -> Self {
        let n = |id: NodeId| nodes[id.0 as usize];
        match *self {
            Self::Byte { reach, address, value } =>
                Self::Byte { reach: n(reach), address: n(address), value: n(value) },
            Self::Fill { reach, base, count, value } =>
                Self::Fill { reach: n(reach), base: n(base), count: n(count), value: n(value) },
            Self::Copy { reach, destination, source, count, prestate } =>
                Self::Copy { reach: n(reach), destination: n(destination), source: n(source), count: n(count), prestate },
            Self::InterferenceBarrier { reach } => Self::InterferenceBarrier { reach: n(reach) },
            Self::PhysicalVectorXor { reach, base, length, capacity, key, ref certificate, ref span } =>
                Self::PhysicalVectorXor { reach: n(reach), base: n(base), length: n(length),
                    capacity: n(capacity), key: n(key), certificate: certificate.clone(), span: span.remap(nodes) },
            Self::RawVectorXor { reach, base, length, key, ref certificate, ref span } =>
                Self::RawVectorXor { reach: n(reach), base: n(base), length: n(length),
                    key: n(key), certificate: certificate.clone(), span: span.as_ref().map(|witness| witness.remap(nodes)) },
            Self::CorePrefix { reach, ref domain, ref arguments, ref certificate, ref span } =>
                Self::CorePrefix { reach: n(reach),
                    domain: loop_prefix::RawCorePrefixDomain { base: n(domain.base), start: n(domain.start),
                        end: n(domain.end), watched_address: n(domain.watched_address), key: n(domain.key),
                        object: domain.object.map(n) },
                    arguments: arguments.iter().copied().map(n).collect(), certificate: certificate.remap(nodes),
                    span: span.as_ref().map(|witness| witness.remap(nodes)) },
            Self::CoreInductionPrefix { arena, ref domain, through, key_mode } =>
                Self::CoreInductionPrefix { arena,
                    domain: loop_prefix::RawCorePrefixDomain { base: n(domain.base), start: n(domain.start),
                        end: n(domain.end), watched_address: n(domain.watched_address), key: n(domain.key),
                        object: domain.object.map(n) }, through: n(through), key_mode },
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct DmaMem {
    writes: CoreDmaJournal,
    objects: Vec<ByteObject>,
    raw_epoch: u64,
    induction_arenas: Vec<CoreInductionArena>,
}

impl DmaMem {
    pub(crate) fn store(&mut self, g: &mut SemGraph, cond: NodeId, addr: NodeId, val: NodeId, bits: u16) -> Result<(), String> {
        self.raw_epoch = self.raw_epoch.checked_add(1).ok_or("raw memory epoch supply exhausted")?;
        self.store_byte_payload(g, cond, addr, val, bits)
    }

    fn store_byte_payload(&mut self, g: &mut SemGraph, cond: NodeId, addr: NodeId, val: NodeId, bits: u16) -> Result<(), String> {
        let addr64 = coerce_bv(g, addr, SemTy::Bv(64))?;
        let v = coerce_bv(g, val, SemTy::Bv(bits))?;
        let nbytes = (bits / 8) as u64;
        for k in 0..nbytes {
            let byte_addr = if k == 0 {
                addr64
            } else {
                let off = g.bv_const(64, k as u128);
                g.bv_add(addr64, off)
            };
            let shifted = if k == 0 {
                v
            } else {
                let sh = g.bv_const(bits, (k * 8) as u128);
                g.bv_lshr(v, sh)
            };
            let byte_val = if bits == 8 { shifted } else { g.bv_trunc(shifted, 8) };
            self.writes.push(DmaWrite::Byte { reach: cond, address: byte_addr, value: byte_val });
        }
        Ok(())
    }

    pub(crate) fn read_byte(&self, g: &mut SemGraph, uf: &mut UfRegistry, addr64: NodeId) -> Result<NodeId, String> {
        self.read_byte_before(g, uf, addr64, self.writes.len())
    }

    #[crate::grows_stack]
    fn read_byte_before(&self, g: &mut SemGraph, uf: &mut UfRegistry, address: NodeId, before: usize) -> Result<NodeId, String> {
        check_physical_task_byte_observation(uf)?;
        let address = super::sem::normalize_modular64(g, address, None);
        let mut acc = uf.record(g, "__dma_init_byte", &[address], SemTy::Bv(8));
        let mut unavailable = g.bool_const(false);
        for event in &self.writes[..before] {
            let (hit, value) = match *event {
                DmaWrite::InterferenceBarrier { reach } => {
                    unavailable = g.or(unavailable, reach);
                    continue;
                }
                DmaWrite::CoreInductionPrefix { arena, ref domain, through, key_mode } => {
                    if !self.induction_arenas.iter().any(|owner| owner.identity == arena) {
                        return Err("a local induction state escaped its private proof arena".into());
                    }
                    let mut observed = domain.clone();
                    observed.watched_address = address;
                    acc = loop_prefix::candidate_prefix_byte(g, &observed, key_mode, acc, through);
                    // This is a read/modify definition of the current state:
                    // it cannot clear an unclosed interference barrier.
                    continue;
                }
                DmaWrite::Byte { reach, address: written, value } => {
                    let written = if g.ty(address) == SemTy::Bv(64) && g.ty(written) == SemTy::Bv(64) {
                        super::sem::normalize_modular64(g, written, None)
                    } else { written };
                    let same = dma_address_equal(g, address, written);
                    (g.and(reach, same), value)
                }
                DmaWrite::Fill { reach, base, count, value } => {
                    let index = g.bv_sub(address, base);
                    let index = super::sem::normalize_modular64(g, index, None);
                    let inside = g.bv_ult(index, count);
                    (g.and(reach, inside), value)
                }
                DmaWrite::Copy { reach, destination, source, count, prestate } => {
                    let index = g.bv_sub(address, destination);
                    let index = super::sem::normalize_modular64(g, index, None);
                    let inside = g.bv_ult(index, count);
                    let hit = g.and(reach, inside);
                    if matches!(g.op(hit), super::sem::SemOp::BoolConst(false)) { continue }
                    let source_address = g.bv_add(source, index);
                    (hit, self.read_byte_before(g, uf, source_address, prestate)?)
                }
                DmaWrite::PhysicalVectorXor { reach, base, length, capacity, key, ref certificate, .. } => {
                    acc = certificate.instantiate_byte(g, reach, base, length, capacity, key, address, acc).byte;
                    continue;
                }
                DmaWrite::RawVectorXor { reach, base, length, key, ref certificate, .. } => {
                    acc = certificate.instantiate_byte(g, reach, base, length, key, address, acc).byte;
                    continue;
                }
                DmaWrite::CorePrefix { reach, ref domain, ref arguments, ref certificate, .. } => {
                    let mut observation = domain.clone();
                    observation.watched_address = address;
                    acc = certificate.proof.instantiate_byte(g, reach, &observation, arguments, acc)
                        .expect("stored checked prefix argument carriers remain invariant").byte;
                    continue;
                }
            };
            let not_overwritten = g.not(hit);
            unavailable = g.and(unavailable, not_overwritten);
            acc = g.ite(hit, value, acc);
        }
        if !matches!(g.op(unavailable), super::sem::SemOp::BoolConst(false)) {
            return Err(format!("actual read at {address:?} crosses an unclosed concurrent byte-write frame"));
        }
        Ok(acc)
    }

    /// Total modular range effects; physical bounds/permissions are a distinct
    /// obligation of the authenticated primitive/caller, not granted here.
    fn fill(&mut self, g: &SemGraph, reach: NodeId, base: NodeId, count: NodeId, value: NodeId) -> Result<(), String> {
        if g.ty(reach) != SemTy::Bool || g.ty(base) != SemTy::Bv(64)
            || g.ty(count) != SemTy::Bv(64) || g.ty(value) != SemTy::Bv(8) {
            return Err("byte fill requires its exact Bool/Bv64/Bv64/Bv8 semantic carriers".into());
        }
        self.writes.push(DmaWrite::Fill { reach, base, count, value });
        Ok(())
    }

    fn copy(&mut self, g: &SemGraph, reach: NodeId, destination: NodeId, source: NodeId, count: NodeId) -> Result<(), String> {
        if g.ty(reach) != SemTy::Bool || [destination, source, count].iter().any(|id| g.ty(*id) != SemTy::Bv(64)) {
            return Err("byte copy requires its exact Bool/Bv64 semantic carriers".into());
        }
        let prestate = self.writes.len();
        self.writes.push(DmaWrite::Copy { reach, destination, source, count, prestate });
        Ok(())
    }

    pub(crate) fn load(&self, g: &mut SemGraph, uf: &mut UfRegistry, addr: NodeId, bits: u16) -> Result<NodeId, String> {
        let addr64 = coerce_bv(g, addr, SemTy::Bv(64))?;
        let nbytes = (bits / 8) as u64;
        let mut acc: Option<NodeId> = None;
        for k in 0..nbytes {
            let byte_addr = if k == 0 {
                addr64
            } else {
                let off = g.bv_const(64, k as u128);
                g.bv_add(addr64, off)
            };
            let b = self.read_byte(g, uf, byte_addr)?;
            let wide = if bits == 8 { b } else { g.bv_zext(b, bits) };
            let placed = if k == 0 {
                wide
            } else {
                let sh = g.bv_const(bits, (k * 8) as u128);
                g.bv_shl(wide, sh)
            };
            acc = Some(match acc {
                None => placed,
                Some(prev) => g.bv_or(prev, placed),
            });
        }
        Ok(acc.unwrap_or_else(|| g.bv_const(bits, 0)))
    }
}

/// Core TV value: either a scalar bitvector/bool or an unboxed `#[repr(C, value)]` POD struct
/// decomposed into its flat leaf scalar fields `(byte_offset, bit_width, node)`.
#[derive(crate::StackClone, Debug)]
enum CoreVal {
    Scalar(NodeId),
    Bytes(NodeId),
    PhysicalAtomic(usize),
    PhysicalTask(usize),
    PhysicalScope(usize),
    Mathematical { node: NodeId, natural: bool },
    Natural(NaturalObservation),
    Aggregate { constructor: crate::core::GlobalId, tag: usize, fields: Vec<CoreVal>, block: Option<usize> },
    NativeAggregate { origin: PhysicalNativeAggregateOrigin, tag: usize, fields: Vec<CoreVal>, block: Option<usize> },
    Conditional { condition: NodeId, yes: Box<CoreVal>, no: Box<CoreVal> },
    Function(String),
    BoundFunction { name: String, captured: Vec<CoreVal>, block: Option<usize> },
    Dictionary { instance: crate::core::GlobalId, arguments: Vec<CoreVal>, native: Option<PhysicalNativeDictionaryOrigin> },
    Struct {
        layout_id: u32,
        fields: Vec<(u64, u16, NodeId)>,
    },
}

impl CoreVal {
    fn as_scalar(&self) -> Result<NodeId, String> {
        match self {
            CoreVal::Scalar(n) => Ok(*n),
            CoreVal::Struct { layout_id, .. } => {
                Err(format!("expected scalar Core value, found POD struct layout #{layout_id}"))
            }
            CoreVal::Function(name) => Err(format!("function `{name}` used as a scalar in Core TV")),
            CoreVal::Bytes(_) => Err("a Bytes handle is not raw-pointer or scalar authority".into()),
            CoreVal::PhysicalAtomic(_) => Err("a retained atomic header is not a scalar pointer or writable span".into()),
            CoreVal::PhysicalTask(_) | CoreVal::PhysicalScope(_) => Err("an authenticated task/scope handle is not an arbitrary scalar word".into()),
            CoreVal::Mathematical { .. } | CoreVal::Natural(_) => Err("a mathematical value is not its tagged runtime word".into()),
            CoreVal::Aggregate { .. } | CoreVal::NativeAggregate { .. } => Err("an algebraic value is not a scalar".into()),
            CoreVal::Conditional { .. } => Err("a guarded algebraic value is not a scalar word".into()),
            CoreVal::BoundFunction { .. } | CoreVal::Dictionary { .. } =>
                Err("a checked dictionary or partial function is not a scalar".into()),
        }
    }
}

include!("byte_world.rs");
include!("actual_bytes_domain.rs");
include!("physical_lease.rs");
include!("proof_site.rs");
include!("binding_observer.rs");
include!("core_loop.rs");
include!("natural_observation.rs");

// Lexical continuations borrow the original checked body and its actual frame.
// The target is visible only in its rest, never in another function's frame.
struct CoreJoinTarget<'a> {
    id: crate::core::JoinId,
    params: &'a [(LocalId, Class)],
    body: &'a Core,
    env: &'a HashMap<LocalId, CoreVal>,
    outer: Option<&'a CoreJoinTarget<'a>>,
}

/// An actual expression borrowed from its actual checked/counting caller.
/// Selectors and synthesized calls are never runtime-site authority.
#[derive(Clone, Copy)]
struct CoreInvocation<'a> {
    caller: &'a FnDef,
    site: &'a Core,
    callback: bool,
    partial_application: Option<usize>,
}

/// A checked output judgement for ONE actual activation. Neither an ABI class
/// nor the shape of the returned value can construct this capability.
#[derive(Clone, Copy)]
struct CoreOutputContext<'a> {
    owner: &'a FnDef,
    ty: &'a Ty,
    authority: [u8; 32],
}

impl<'a> CoreOutputContext<'a> {
    fn checked(owner: &'a FnDef, ty: &'a Ty, producer: &'a FnDef,
        site: Option<&Core>, result: Option<LocalId>, parent: Option<Self>) -> Self {
        use std::fmt::Write as _;
        let mut identity = AuthorityHash(Sha256::new());
        write!(identity, "actual-activation-output@1\0{:?}\0{:?}\0{:?}\0{:?}\0{:?}\0{:?}\0",
            owner.id, ty, producer.id, site, result, parent.map(|context| context.authority))
            .expect("infallible output identity writer");
        Self { owner, ty, authority: identity.0.finalize().into() }
    }

    fn for_owner(self, owner: &FnDef) -> Result<Self, String> {
        if !std::ptr::eq(self.owner, owner) {
            return Err("output capability belongs to a different actual activation body".into());
        }
        Ok(self)
    }
}

#[derive(Clone, Copy)]
struct PodContext<'a> {
    layouts: &'a [ValueLayout],
    ctor_tags: &'a HashMap<String, u64>,
    source: Option<&'a CheckedCoreAssertionContext<'a>>,
    production: Option<&'a crate::driver::CountedProgramView<'a>>,
    invocation: Option<CoreInvocation<'a>>,
    proof_site: Option<&'a CoreProofSiteRequest>,
    proof_owner: Option<&'a crate::core::GlobalId>,
    joins: Option<&'a CoreJoinTarget<'a>>,
    output: Option<CoreOutputContext<'a>>,
}

fn validate_actual_core_loop_definition(pod: &PodContext<'_>, definition: &FnDef) -> Result<(), String> {
    if !std::ptr::eq(pod_checked_definition(*pod, &definition.id)?, definition) {
        return Err("loop cutpoint is not the borrowed actual checked/counting definition".into());
    }
    Ok(())
}

impl PodContext<'_> {
    fn has_checked_program(self) -> bool {
        self.source.is_some() || self.production.is_some()
    }

    fn same_checked_authority(self, other: Self) -> bool {
        match (self.source, self.production, other.source, other.production) {
            (Some(a), None, Some(b), None) => std::ptr::eq(a, b),
            (None, Some(a), None, Some(b)) => std::ptr::eq(a, b),
            _ => false,
        }
    }
}

fn pod_actual_program<'a>(pod: PodContext<'a>) -> Result<&'a crate::core::Program, String> {
    match (pod.source, pod.production) {
        (Some(source), None) => Ok(source.program()),
        (None, Some(production)) => Ok(production.program()),
        (None, None) => Err("the evaluator has no checked/counting Program authority".into()),
        (Some(_), Some(_)) => Err("the evaluator has two competing Program authorities".into()),
    }
}

fn pod_checked_definition<'a>(pod: PodContext<'a>, identity: &crate::core::GlobalId)
    -> Result<&'a FnDef, String> {
    match (pod.source, pod.production) {
        (Some(source), None) => source.definition(identity),
        (None, Some(production)) => production.definition(identity),
        _ => Err("an actual definition requires one checked/counting Program authority".into()),
    }
}

fn pod_checked_parameter_type<'a>(pod: PodContext<'a>, function: &FnDef, slot: usize)
    -> Result<Option<Cow<'a, Ty>>, String> {
    if pod.has_checked_program() && (function.ctor.is_some()
        || matches!(function.prim, Some(PrimOp::Value(ValOp::Construct { .. })))) {
        let constructor = pod_checked_constructor(pod, &function.id)?
            .ok_or("actual constructor parameter lacks its checked field declaration")?;
        let ty = constructor.runtime_field_type(slot).map_err(|error| error.to_string())?;
        return Ok(Some(pod_resolved_type(pod, ty)?));
    }
    let ty = match (pod.source, pod.production) {
        (Some(source), None) => source.parameter_type(&function.id, slot)?,
        (None, Some(production)) => production.parameter_type(&function.id, slot)?,
        (None, None) => return Ok(None),
        (Some(_), Some(_)) => return Err("a parameter has competing checked/counting authorities".into()),
    };
    Ok(Some(pod_resolved_type(pod, ty)?))
}

fn pod_resolved_type<'a>(pod: PodContext<'_>, ty: &'a Ty) -> Result<Cow<'a, Ty>, String> {
    let unifier = match (pod.source, pod.production) {
        (Some(source), None) => source.unifier(),
        (None, Some(production)) => production.source_header().unifier(),
        _ => return Err("a source carrier requires one actual checked type authority".into()),
    };
    Ok(match ty {
        Ty::Bool | Ty::Unit | Ty::Bytes | Ty::Prim(_) => Cow::Borrowed(ty),
        _ => Cow::Owned(unifier.zonk(ty)),
    })
}

fn pod_checked_constructor<'a>(pod: PodContext<'a>, identity: &crate::core::GlobalId)
    -> Result<Option<crate::check::CheckedConstructor<'a>>, String> {
    match (pod.source, pod.production) {
        (Some(source), None) => source.constructor(identity).map(Some),
        (None, Some(production)) => production.constructor(identity).map(Some),
        (None, None) => Ok(None),
        (Some(_), Some(_)) => Err("a constructor has competing checked/counting authorities".into()),
    }
}

fn pod_checked_value_record<'a>(pod: PodContext<'a>, identity: &str)
    -> Result<(u32, Vec<Cow<'a, Ty>>), String> {
    let (layout_id, field_tys) = match (pod.source, pod.production) {
        (Some(source), None) => source.value_record(identity)?,
        (None, Some(production)) => production.source_header().value_record(identity)?,
        (None, None) => return Err("a checked value record requires a checked/counting authority".into()),
        (Some(_), Some(_)) => return Err("a value record has competing checked/counting authorities".into()),
    };
    let resolved = field_tys
        .into_iter()
        .map(|ty| pod_resolved_type(pod, ty))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((layout_id, resolved))
}

fn pod_checked_profile(pod: PodContext<'_>) -> Result<&crate::core::TargetProfile, String> {
    match (pod.source, pod.production) {
        (Some(source), None) => source.target().ok_or("checked source has no selected target profile".into()),
        (None, Some(production)) => Ok(production.profile()),
        _ => Err("a selected profile requires one checked/counting Program authority".into()),
    }
}

fn pod_native_primitive_body_emission(pod: PodContext<'_>, primitive: &crate::core::PrimPlan,
    body_index: usize, required_isa: u64, runtime_variant: bool)
    -> Result<crate::codegen::NativePrimitiveBodyEmission, String> {
    let actual = if let Some(view) = pod.production {
        view.native_primitive_body_emission(primitive, body_index, required_isa, runtime_variant)?
    } else {
        crate::codegen::native_primitive_body_emission(pod_actual_program(pod)?, primitive,
            body_index, required_isa, runtime_variant, pod_checked_profile(pod)?)
            .map_err(|error| error.to_string())?
    };
    if !actual.preserves_streaming_boundary() {
        return Err("actual scalable streaming implementation lacks its emitted Never-inline boundary".into());
    }
    Ok(actual)
}

fn pod_checked_return_type<'a>(pod: PodContext<'a>, identity: &crate::core::GlobalId)
    -> Result<Cow<'a, Ty>, String> {
    let ty = match (pod.source, pod.production) {
        (Some(source), None) => source.return_type(identity)?,
        (None, Some(production)) => production.return_type(identity)?,
        _ => return Err("a return carrier requires one checked/counting type authority".into()),
    };
    pod_resolved_type(pod, ty)
}

fn pod_for_actual_call<'a>(pod: PodContext<'a>, site: &'a Core,
    definitions: &HashMap<String, &'a FnDef>, callback: bool)
    -> Result<PodContext<'a>, String> {
    if !pod.has_checked_program() {
        return Ok(PodContext { invocation: None, ..pod });
    }
    let owner = pod.proof_owner.ok_or("actual call has no checked/counting caller")?;
    let caller = *definitions.get(owner.0.as_str()).ok_or("actual call lost its borrowed caller body")?;
    if !std::ptr::eq(pod_checked_definition(pod, owner)?, caller) {
        return Err("runtime callsite caller is not the actual checked/counting definition".into());
    }
    Ok(PodContext { invocation: Some(CoreInvocation { caller, site, callback, partial_application: None }), ..pod })
}

fn record_checked_ordinary_instantiation(uf: &mut UfRegistry,
    view: &crate::driver::CountedProgramView<'_>, callee: &FnDef,
    checked: &crate::source_carriers::CheckedOrdinaryCall<'_>) -> Result<(), String> {
    use std::fmt::Write as _;
    let mut binding = AuthorityHash(Sha256::new());
    write!(binding, "checked-ordinary-instantiation@1\0{:?}\0{:?}\0{:?}\0{:?}\0{:?}\0",
        view.original_unit(&callee.id)?, checked.selected_method(),
        checked.original_result(), checked.callee_type()?, checked.return_type()?)
        .expect("infallible hash writer");
    for slot in 0..checked.runtime_arity() {
        write!(binding, "{:?}\0", checked.parameter_type(slot)?).expect("infallible hash writer");
    }
    uf.ordinary_call_bindings.insert(binding.0.finalize().into());
    Ok(())
}

// Route an existing checked output judgement through the actual return spine.
// Distinct emitted aliases need BOTH their genuine Source assignment identity
// and their independent Gamma judgements; a missing map proves no transport.
// A counted Let also transports its RHS result exactly: keep that lexical
// def-use edge even when a nested RHS has no separate Source alias-table row.
fn actual_core_returns_local(view: &crate::driver::CountedProgramView<'_>,
    owner: &FnDef, local: LocalId) -> bool {
    #[crate::grows_stack]
    fn tail(body: &Core, same_value: &dyn Fn(LocalId) -> bool) -> bool {
        match body {
            Core::Var(returned) => same_value(*returned),
            Core::Let(binding, _, value, rest) => tail(rest, &|returned|
                same_value(returned) || (returned == *binding && tail(value, same_value))),
            Core::If(_, yes, no) => tail(&yes.body, same_value) || tail(&no.body, same_value),
            Core::Case { alts, .. } => alts.iter().any(|alt| tail(&alt.body, same_value)),
            Core::Dup(_, _, rest) | Core::Drop(_, _, rest) => tail(rest, same_value),
            Core::Release(rel) => { let rest = &rel.body; tail(rest, same_value) },
            _ => false,
        }
    }
    let projected = |value| {
        let (unit, lowered) = view.origins().projection().source_local(&owner.id, value).ok()?;
        let original = view.source_header().checked_local_value_origin(unit, lowered).ok()?;
        let ty = view.local_type(&owner.id, value).ok()?;
        Some((unit, original, ty))
    };
    let target = projected(local);
    tail(&owner.body, &|returned| {
        if returned == local { return true; }
        let (Some((unit, original, ty)), Some((other_unit, other_original, other_ty))) =
            (target, projected(returned)) else { return false };
        unit == other_unit && original == other_original
            && view.source_header().unifier().conv_eq(ty, other_ty)
    })
}

fn native_output_is_unresolved(view: &crate::driver::CountedProgramView<'_>, ty: &Ty) -> bool {
    matches!(ty, Ty::Param(_) | Ty::Meta(_))
        && matches!(view.source_header().unifier().zonk(ty), Ty::Param(_) | Ty::Meta(_))
}

fn core_output_for_actual_call<'a>(pod: PodContext<'a>, callee: &'a FnDef,
    registry: &mut UfRegistry) -> Result<Option<CoreOutputContext<'a>>, String> {
    let Some(view) = pod.production else { return Ok(None) };
    let call = pod.invocation.ok_or("actual output projection has no invocation")?;
    if !std::ptr::eq(view.definition(&callee.id)?, callee)
        || !std::ptr::eq(view.definition(&call.caller.id)?, call.caller) {
        return Err("output projection does not borrow its actual counted caller/callee".into());
    }
    let result = crate::codegen::emitted_call_result(call.caller, call.site)?;
    let inherited = if let Some(output) = pod.output {
        let output = output.for_owner(call.caller)?;
        result.filter(|local| actual_core_returns_local(view, call.caller, *local))
            .map(|_| output)
    } else { None };
    let declared = view.return_type(&callee.id).ok()
        .filter(|ty| !native_output_is_unresolved(view, ty));
    if let Some(parent) = inherited {
        if declared.is_some_and(|ty| !view.source_header().unifier().conv_eq(ty, parent.ty)) {
            return Err("actual tail-call output differs from its independently checked result judgement".into());
        }
        return Ok(Some(CoreOutputContext::checked(callee, parent.ty, call.caller,
            Some(call.site), result, Some(parent))));
    }
    if let Some(ty) = declared {
        return Ok(Some(CoreOutputContext::checked(callee, ty, call.caller,
            Some(call.site), result, None)));
    }
    // Shared representation workers have no concrete declaration result.
    // Use only their actual saturated source-call judgement, when available.
    let ty = if let Some(block) = call.partial_application {
        let segment = physical_partial_next_segment(registry, Some(block), callee, callee.arity(), pod)?;
        let ty = physical_segment_residual(&segment, view)?;
        record_physical_partial_binding(registry, view, &segment)?;
        ty
    } else {
        let Ok(checked) = view.ordinary_call(call.caller, call.site, callee) else { return Ok(None) };
        record_checked_ordinary_instantiation(registry, view, callee, &checked)?;
        checked.return_type()?
    };
    Ok((!native_output_is_unresolved(view, ty)).then(||
        CoreOutputContext::checked(callee, ty, call.caller, Some(call.site), result, None)))
}


fn resolved_source_type<'a>(source: &CheckedCoreAssertionContext<'_>, ty: &'a Ty) -> Cow<'a, Ty> {
    match ty {
        Ty::Bool | Ty::Unit | Ty::Bytes | Ty::Prim(_) => Cow::Borrowed(ty),
        _ => Cow::Owned(source.unifier().zonk(ty)),
    }
}

// The builtin's region identity is checked Source evidence, not a numeric or
// heap capability. Transport its actual Raw ABI word without inspecting bits.
// Derive the constructor from the genuine declaration, never an ADT spelling;
// this overapproximates every word and introduces no hidden marker premise.
fn native_evidence_word_domain(g: &mut SemGraph, pod: PodContext<'_>,
    source_ty: &Ty, registry: &mut UfRegistry) -> Result<Option<NodeId>, String> {
    let Ty::Adt(candidate, arguments) = source_ty else { return Ok(None) };
    if candidate != "Runtime" || !matches!(arguments.as_slice(), [Ty::Region(_)]) { return Ok(None); }
    let Some(_view) = pod.production else { return Ok(None) };
    use std::fmt::Write as _;
    let mut identity = AuthorityHash(Sha256::new());
    write!(identity, "checked-source-evidence-word-transport@1\0<builtin>\0Runtime\0{:?}\0",
        source_ty)
        .expect("infallible evidence-domain hash writer");
    registry.ordinary_call_bindings.insert(identity.0.finalize().into());
    Ok(Some(g.bool_const(true)))
}

fn source_scalar_domain(
    g: &mut SemGraph,
    node: NodeId,
    source_ty: &Ty,
    word_bits: u16,
) -> Result<NodeId, String> {
    let SemTy::Bv(storage_bits) = g.ty(node) else {
        return Err("source scalar ABI parameter is not a bitvector".to_owned());
    };
    match source_ty {
        Ty::Bool => {
            let zero = g.bv_const(storage_bits, 0);
            let one = g.bv_const(storage_bits, 1);
            let is_false = g.bv_eq(node, zero);
            let is_true = g.bv_eq(node, one);
            Ok(g.or(is_false, is_true))
        }
        Ty::Unit => {
            let zero = g.bv_const(storage_bits, 0);
            Ok(g.bv_eq(node, zero))
        }
        Ty::Prim(scalar) => {
            if scalar.is_float() {
                return Err("floating source carriers require the IEEE semantic model".to_owned());
            }
            let bits = scalar.width_for(u32::from(word_bits)) as u16;
            if bits > storage_bits {
                return Err(format!("source {scalar:?} exceeds its {storage_bits}-bit ABI slot"));
            }
            let canonical = if bits == storage_bits {
                node
            } else {
                let low = g.bv_extract(node, bits - 1, 0);
                if scalar.is_signed() {
                    g.bv_sext(low, storage_bits)
                } else {
                    g.bv_zext(low, storage_bits)
                }
            };
            let mut domain = g.bv_eq(node, canonical);
            if *scalar == Scalar::Char {
                let limit = g.bv_const(storage_bits, 0x10ffff);
                let in_unicode = g.bv_ule(node, limit);
                let first_surrogate = g.bv_const(storage_bits, 0xd800);
                let last_surrogate = g.bv_const(storage_bits, 0xdfff);
                let below_surrogates = g.bv_ult(node, first_surrogate);
                let above_surrogates = g.bv_ult(last_surrogate, node);
                let not_surrogate = g.or(below_surrogates, above_surrogates);
                let valid_char = g.and(in_unicode, not_surrogate);
                domain = g.and(domain, valid_char);
            }
            Ok(domain)
        }
        _ => Err(format!("source type {source_ty:?} has no scalar carrier model")),
    }
}

#[crate::grows_stack]
fn flatten_pod_layout(layout: &ValueLayout, base_off: u64, out: &mut Vec<(u64, u16)>) -> bool {
    match &layout.kind {
        ValueLayoutKind::Scalar { is_float: true, .. } => false,
        ValueLayoutKind::Scalar { is_float: false, .. } => {
            let bits = match layout.size {
                0 => 64,
                1 => 8,
                2 => 16,
                4 => 32,
                8 => 64,
                16 => 128,
                _ => return false,
            };
            out.push((base_off, bits));
            true
        }
        ValueLayoutKind::Struct { fields } => {
            for f in fields {
                if !flatten_pod_layout(&f.layout, base_off + f.offset, out) {
                    return false;
                }
            }
            !out.is_empty()
        }
        ValueLayoutKind::Array { .. } => false,
    }
}

fn flatten_pod_layout_id(layouts: &[ValueLayout], layout_id: u32) -> Option<(u64, Vec<(u64, u16)>)> {
    let layout = layouts.get(layout_id as usize)?;
    let mut fields = Vec::new();
    if flatten_pod_layout(layout, 0, &mut fields) {
        Some((layout.size, fields))
    } else {
        None
    }
}

#[crate::grows_stack]
fn flatten_checked_pod_layout(
    pod: PodContext<'_>,
    layout: &ValueLayout,
    ty: &Ty,
    base_off: u64,
    word_bits: u16,
    out: &mut Vec<(u64, u16, Ty)>,
) -> Result<(), String> {
    let resolved = pod_resolved_type(pod, ty)?;
    match &layout.kind {
        ValueLayoutKind::Scalar { is_float: false, is_ptr: false, .. } => {
            let bits = match layout.size {
                0 => 64,
                1 => 8,
                2 => 16,
                4 => 32,
                8 => 64,
                16 => 128,
                s => return Err(format!("unsupported checked POD scalar size {s}")),
            };
            match resolved.as_ref() {
                Ty::Unit if layout.size == 0 => {}
                Ty::Bool if layout.size == 1 => {}
                Ty::Prim(scalar)
                    if !scalar.is_float()
                        && layout.size > 0
                        && (scalar.width_for(u32::from(word_bits)) as u16) == bits => {}
                _ => {
                    return Err(format!(
                        "checked POD scalar field type `{resolved:?}` does not match {}-byte layout",
                        layout.size
                    ));
                }
            }
            out.push((base_off, bits, resolved.into_owned()));
            Ok(())
        }
        ValueLayoutKind::Struct { fields } => {
            let Ty::Adt(sub_id, args) = resolved.as_ref() else {
                return Err(format!(
                    "checked POD struct field `{resolved:?}` is not a value record datatype"
                ));
            };
            if !args.is_empty() {
                return Err(format!(
                    "checked POD struct field `{sub_id}` must be monomorphic"
                ));
            }
            let (sub_lid, sub_field_tys) = pod_checked_value_record(pod, sub_id)?;
            let sub_layout = pod
                .layouts
                .get(sub_lid as usize)
                .ok_or_else(|| format!("unknown checked POD layout #{sub_lid}"))?;
            if sub_layout.size != layout.size || sub_layout.align != layout.align {
                return Err(format!(
                    "checked POD nested struct `{sub_id}` layout mismatch"
                ));
            }
            if fields.len() != sub_field_tys.len() {
                return Err(format!(
                    "checked POD nested struct `{sub_id}` field count mismatch ({} vs {})",
                    fields.len(),
                    sub_field_tys.len()
                ));
            }
            for (field, field_ty) in fields.iter().zip(sub_field_tys.iter()) {
                flatten_checked_pod_layout(
                    pod,
                    &field.layout,
                    field_ty.as_ref(),
                    base_off + field.offset,
                    word_bits,
                    out,
                )?;
            }
            Ok(())
        }
        _ => Err(format!("unsupported checked POD layout kind `{:?}`", layout.kind)),
    }
}

#[crate::grows_stack]
fn scan_val_param_layouts(expr: &Core, out: &mut HashMap<usize, u32>) {
    match expr {
        Core::App(head, args) => {
            if let Core::Prim(PrimOp::Value(ValOp::Proj { layout, .. })) = head.as_ref() {
                if let Some(Core::Var(LocalId(idx))) = args.first() {
                    out.entry(*idx).or_insert(*layout);
                }
            }
            scan_val_param_layouts(head, out);
            for a in args {
                scan_val_param_layouts(a, out);
            }
        }
        Core::Let(_, _, rhs, body) => {
            scan_val_param_layouts(rhs, out);
            scan_val_param_layouts(body, out);
        }
        Core::If(c, t, e) => {
            scan_val_param_layouts(c, out);
            scan_val_param_layouts(&t.body, out);
            scan_val_param_layouts(&e.body, out);
        }
        Core::Case { scrut, alts } => {
            scan_val_param_layouts(scrut, out);
            for alt in alts {
                scan_val_param_layouts(&alt.body, out);
            }
        }
        _ => {}
    }
}

fn format_pod_llvm_struct_ty(fields: &[(u64, u16)], total_bytes: u64) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut cur: u64 = 0;
    for &(off, bits) in fields {
        let sz = (bits / 8) as u64;
        while cur < off {
            parts.push("i8".to_string());
            cur += 1;
        }
        parts.push(format!("i{bits}"));
        cur += sz;
    }
    while cur < total_bytes {
        parts.push("i8".to_string());
        cur += 1;
    }
    format!("{{ {} }}", parts.join(", "))
}

/// Lower a pure scalar/branching `Core::FnDef` into a `SemProgram`.
pub fn lower_core_fn(
    f: &FnDef,
    prim_bodies: &PrimBodies,
) -> Result<SemProgram, String> {
    lower_core_fn_for_word_bits(f, prim_bodies, 64)
}

/// Parse scalar `define`/`declare ... @"<name>"(<scalar_params...>)` signatures from LLVM IR
/// so Core-side UF calls use exact LLVM parameter/return widths for Ackermann congruence.
fn extract_llvm_fn_sigs(ir: &str) -> HashMap<String, (Vec<SemTy>, SemTy)> {
    let mut sigs = HashMap::new();
    for line in ir.lines() {
        let trimmed = line.trim();
        let rest = if let Some(r) = trimmed.strip_prefix("define ") {
            r
        } else if let Some(r) = trimmed.strip_prefix("declare ") {
            r
        } else {
            continue;
        };
        let Some(at_q) = rest.find("@\"") else { continue };
        let ret_section = rest[..at_q].trim();
        let Some(ret_ty) = ret_section
            .split_whitespace()
            .rev()
            .find_map(parse_llvm_scalar_ty)
        else {
            continue;
        };
        let after_q = &rest[at_q + 2..];
        let Some(end_q) = after_q.find('"') else { continue };
        let name = &after_q[..end_q];
        let after_name = &after_q[end_q + 1..];
        let Some(lparen) = after_name.find('(') else { continue };
        let Some(rparen) = after_name.rfind(')') else { continue };
        let params_str = after_name[lparen + 1..rparen].trim();
        let mut p_tys = Vec::new();
        let mut ok = true;
        if !params_str.is_empty() {
            for item in params_str.split(',') {
                if let Some(st) = item.split_whitespace().find_map(parse_llvm_scalar_ty) {
                    p_tys.push(st);
                } else {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            sigs.insert(name.to_string(), (p_tys, ret_ty));
        }
    }
    sigs
}

fn record_uf_with_llvm_sig(
    g: &mut SemGraph,
    uf: &mut UfRegistry,
    callee: &str,
    arg_nodes: &[NodeId],
    default_ret: SemTy,
    llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
) -> Result<NodeId, String> {
    if let Some((sig_params, sig_ret)) = llvm_sigs.get(callee) {
        if sig_params.len() == arg_nodes.len() {
            let mut coerced_args = Vec::with_capacity(arg_nodes.len());
            for (&an, &pty) in arg_nodes.iter().zip(sig_params.iter()) {
                coerced_args.push(coerce_bv(g, an, pty)?);
            }
            let res = uf.record(g, callee, &coerced_args, *sig_ret);
            return match *sig_ret {
                SemTy::Bv(128) => Ok(res),
                SemTy::Bv(w) if w < 64 => Ok(g.bv_zext(res, 64)),
                _ => Ok(res),
            };
        }
    }
    if llvm_sigs.is_empty() {
        Ok(uf.record(g, callee, arg_nodes, default_ret))
    } else {
        Err(format!(
            "callee `{callee}` has no matching scalar LLVM signature for UF modeling"
        ))
    }
}

/// Compute the exact set of scalar `define @"<name>"` functions in `ir` that
/// `inline_direct_calls` will inline (straight-line / trivial-linear-chain bodies
/// with no conditional branches, switches, phis, or loops). Keeping Core and LLVM
/// inlining strictly synchronized ensures Ackermann UF congruence matches 1-to-1!
fn extract_inlinable_llvm_callees(ir: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let lines: Vec<&str> = ir.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if let Some(rest) = trimmed.strip_prefix("define ") {
            if let Some(at_q) = rest.find("@\"") {
                let ret_section = rest[..at_q].trim();
                let after_q = &rest[at_q + 2..];
                if let (Some(_ret_ty), Some(end_q)) = (
                    ret_section.split_whitespace().rev().find_map(parse_llvm_scalar_ty),
                    after_q.find('"'),
                ) {
                    let name = &after_q[..end_q];
                    let mut body = Vec::new();
                    let mut j = i + 1;
                    while j < lines.len() {
                        let bt = lines[j].trim();
                        if bt == "}" {
                            break;
                        }
                        if !bt.is_empty() && !bt.starts_with(';') {
                            body.push(bt);
                        }
                        j += 1;
                    }
                    // Check straight-line / trivial-linear-chain property matching `inline_direct_calls`.
                    let mut straight = true;
                    let mut saw_ret = false;
                    let mut k = 0;
                    while k < body.len() {
                        let t = body[k];
                        if t.starts_with("br i1 ")
                            || t.starts_with("switch ")
                            || t.contains("= phi ")
                            || t.starts_with("indirectbr ")
                            || t.starts_with("invoke ")
                        {
                            straight = false;
                            break;
                        }
                        if let Some(target) = t.strip_prefix("br label %") {
                            if let Some(&next) = body.get(k + 1) {
                                if next.strip_suffix(':') == Some(target.trim()) {
                                    k += 2;
                                    continue;
                                }
                            }
                            straight = false;
                            break;
                        }
                        if t.starts_with("ret ") {
                            saw_ret = true;
                        }
                        k += 1;
                    }
                    if straight
                        && saw_ret
                        && body.len() <= 48
                        && dma_load_width(name).is_none()
                        && dma_store_width(name).is_none()
                    {
                        out.insert(name.to_string());
                    }
                    i = j + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// Lower a pure scalar/branching `Core::FnDef` using `word_bits` (32 or 64) for `Usize`/`Isize`.
pub fn lower_core_fn_for_word_bits(
    f: &FnDef,
    prim_bodies: &PrimBodies,
    word_bits: u16,
) -> Result<SemProgram, String> {
    let mut uf = UfRegistry::new(f.params.len());
    let empty_sigs = HashMap::new();
    let empty_inl = HashSet::new();
    lower_core_fn_with_env(f, prim_bodies, &HashMap::new(), &empty_sigs, &empty_inl, word_bits, &mut uf, false)
}

/// Describes how one Core parameter is represented across Core TV and LLVM TV.
#[derive(Clone, Debug)]
enum CoreParamSpec {
    Scalar {
        param_idx: usize,
        ty: SemTy,
    },
    /// Two observations of an unbounded Nat, never a native ABI word.
    SourceNatural,
    Pod {
        total_bytes: u64,
        align: u64,
        /// `(byte_offset, bit_width, flat_sem_param_index)`
        fields: Vec<(u64, u16, usize)>,
        /// The actual caller-owned address for the indirect ABI, never an alloca.
        address_param: Option<usize>,
    },
}

struct CoreTvResult {
    prog: SemProgram,
    param_specs: Vec<CoreParamSpec>,
    /// When the Core function returns a `#[repr(C, value)]` POD struct:
    /// `(total_bytes, align, Vec<(byte_offset, bit_width)>)`.
    ret_pod: Option<(u64, u64, Vec<(u64, u16)>)>,
    dma: DmaMem,
    input_domain: NodeId,
}

#[allow(clippy::too_many_arguments)]
fn lower_core_fn_rich(
    f: &FnDef,
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>,
    llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable_callees: &HashSet<String>,
    pod: PodContext<'_>,
    word_bits: u16,
    uf: &mut UfRegistry,
    allow_uf: bool,
) -> Result<CoreTvResult, String> {
    let mut g = SemGraph::new();
    let mut params: Vec<(SemParam, NodeId)> = Vec::new();
    let mut env: HashMap<LocalId, CoreVal> = HashMap::new();
    let mut param_specs: Vec<CoreParamSpec> = Vec::with_capacity(f.params.len());
    let mut input_domain = g.bool_const(true);
    let mut dma = DmaMem::default();
    let mut byte_inputs = Vec::new();

    let mut inferred_layouts: HashMap<usize, u32> = HashMap::new();
    scan_val_param_layouts(&f.body, &mut inferred_layouts);

    let mut flat_idx = 0usize;
    for (idx, pname) in f.params.iter().enumerate() {
        let source_ty = pod_checked_parameter_type(pod, f, idx)?;
        let cls = match f.repr.params.get(idx) {
            Some(class) => class.clone(),
            None if !pod.has_checked_program() => Class::Raw,
            None => return Err(format!("checked source parameter {idx} of `{}` has no ABI slot class", f.id.0)),
        };
        if let Some(ty) = class_to_sem_ty(&cls) {
            let node = g.param(flat_idx, pname.clone(), ty);
            if let Some(source_ty) = &source_ty {
                let domain = source_scalar_domain(&mut g, node, source_ty, word_bits)?;
                input_domain = g.and(input_domain, domain);
            }
            params.push((
                SemParam {
                    index: flat_idx,
                    name: pname.clone(),
                    ty,
                    signed: source_ty.as_deref().map_or(true, |ty| matches!(ty, Ty::Prim(scalar) if scalar.is_signed())),
                },
                node,
            ));
            param_specs.push(CoreParamSpec::Scalar {
                param_idx: flat_idx,
                ty,
            });
            env.insert(LocalId(idx), CoreVal::Scalar(node));
            flat_idx += 1;
        } else if source_ty.as_deref() == Some(&Ty::Bytes) && cls == Class::Obj {
            let node = g.param(flat_idx, pname.clone(), SemTy::Bv(64));
            params.push((SemParam { index: flat_idx, name: pname.clone(), ty: SemTy::Bv(64), signed: false }, node));
            param_specs.push(CoreParamSpec::Scalar { param_idx: flat_idx, ty: SemTy::Bv(64) });
            env.insert(LocalId(idx), CoreVal::Bytes(node));
            byte_inputs.push((idx, node));
            flat_idx += 1;
        } else if source_ty.as_deref() == Some(&Ty::Nat) && matches!(cls, Class::Obj | Class::TObj) {
            let node = g.param(flat_idx, format!("{pname}_residue"), SemTy::Bv(64));
            let beyond = g.param(flat_idx + 1, format!("{pname}_beyond_word"), SemTy::Bool);
            params.push((SemParam { index: flat_idx, name: format!("{pname}_residue"), ty: SemTy::Bv(64), signed: false }, node));
            params.push((SemParam { index: flat_idx + 1, name: format!("{pname}_beyond_word"), ty: SemTy::Bool, signed: false }, beyond));
            let observed = new_natural_observation(&mut g, uf, node, beyond)?;
            g.bind_natural_witness(observed.identity, super::sem::NaturalWitnessSource::Root { source_slot: idx }, None);
            env.insert(LocalId(idx), CoreVal::Natural(observed));
            param_specs.push(CoreParamSpec::SourceNatural);
            flat_idx += 2;
        } else if let Class::Val { size, align } = cls {
            let (lid, total_bytes, flat_fields, leaf_tys) = if pod.has_checked_program() {
                let Some(source_ty) = &source_ty else {
                    return Err(format!(
                        "checked POD parameter {idx} of `{}` has no source type",
                        f.id.0
                    ));
                };
                let Ty::Adt(adt_id, args) = source_ty.as_ref() else {
                    return Err(format!(
                        "checked POD parameter {idx} of `{}` (`{:?}`) is not a monomorphic value record",
                        f.id.0,
                        source_ty.as_ref()
                    ));
                };
                if !args.is_empty() {
                    return Err(format!(
                        "checked POD parameter {idx} of `{}` (`{adt_id}`) must be monomorphic",
                        f.id.0
                    ));
                }
                let (lid, _) = pod_checked_value_record(pod, adt_id)?;
                if let Some(&inferred_lid) = inferred_layouts.get(&idx) {
                    if inferred_lid != lid {
                        return Err(format!(
                            "checked POD parameter {idx} of `{}` inferred layout #{inferred_lid} disagrees with retained layout #{lid}",
                            f.id.0
                        ));
                    }
                }
                let layout = pod.layouts.get(lid as usize).ok_or_else(|| {
                    format!(
                        "checked POD parameter {idx} of `{}` references unknown layout #{lid}",
                        f.id.0
                    )
                })?;
                if layout.size != u64::from(size) || layout.align != u64::from(align) {
                    return Err(format!(
                        "checked POD parameter {idx} of `{}` layout #{lid} ({}, {}) disagrees with ABI class Val {{ size: {size}, align: {align} }}",
                        f.id.0, layout.size, layout.align
                    ));
                }
                let mut typed_fields = Vec::new();
                flatten_checked_pod_layout(pod, layout, source_ty.as_ref(), 0, word_bits, &mut typed_fields)?;
                if typed_fields.is_empty() {
                    return Err(format!(
                        "unsupported empty checked POD layout #{lid} on `{}`",
                        f.id.0
                    ));
                }
                let mut flat_fields = Vec::with_capacity(typed_fields.len());
                let mut leaf_tys = Vec::with_capacity(typed_fields.len());
                for (off, bits, leaf_ty) in typed_fields {
                    flat_fields.push((off, bits));
                    leaf_tys.push(leaf_ty);
                }
                (lid, layout.size, flat_fields, Some(leaf_tys))
            } else {
                let layout_id = inferred_layouts.get(&idx).copied().or_else(|| {
                    let matches: Vec<usize> = pod
                        .layouts
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| {
                            l.size == u64::from(size)
                                && l.align == u64::from(align)
                                && matches!(l.kind, ValueLayoutKind::Struct { .. })
                        })
                        .map(|(i, _)| i)
                        .collect();
                    if matches.len() == 1 {
                        Some(matches[0] as u32)
                    } else {
                        None
                    }
                });
                let Some(lid) = layout_id else {
                    return Err(format!(
                        "non-scalar parameter class `Val {{ size: {size}, align: {align} }}` with unresolved layout on `{}`",
                        f.id.0
                    ));
                };
                let Some((total_bytes, flat_fields)) = flatten_pod_layout_id(pod.layouts, lid) else {
                    return Err(format!(
                        "unsupported non-POD layout #{lid} on `{}`",
                        f.id.0
                    ));
                };
                (lid, total_bytes, flat_fields, None)
            };
            let mut field_nodes = Vec::with_capacity(flat_fields.len());
            let mut spec_fields = Vec::with_capacity(flat_fields.len());
            for (fi, &(off, bits)) in flat_fields.iter().enumerate() {
                let fty = SemTy::Bv(bits);
                let fname = format!("{pname}_f{fi}");
                let node = g.param(flat_idx, fname.clone(), fty);
                let leaf_ty = leaf_tys.as_ref().map(|tys| &tys[fi]);
                if let Some(leaf_ty) = leaf_ty {
                    let domain = source_scalar_domain(&mut g, node, leaf_ty, word_bits)?;
                    input_domain = g.and(input_domain, domain);
                }
                params.push((
                    SemParam {
                        index: flat_idx,
                        name: fname,
                        ty: fty,
                        signed: leaf_ty.map_or(true, |ty| {
                            matches!(ty, Ty::Prim(scalar) if scalar.is_signed())
                        }),
                    },
                    node,
                ));
                field_nodes.push((off, bits, node));
                spec_fields.push((off, bits, flat_idx));
                flat_idx += 1;
            }
            // ABI padding is arbitrary input too. Zeroing it in the rewritten
            // parameter would hide codegen which accidentally observes padding.
            let mut end = 0;
            for &(off, bits) in flat_fields.iter().chain(std::iter::once(&(total_bytes, 0))) {
                for padding in end..off {
                    let name = format!("{pname}_padding{padding}");
                    let node = g.param(flat_idx, name.clone(), SemTy::Bv(8));
                    params.push((SemParam {
                        index: flat_idx, name, ty: SemTy::Bv(8), signed: false,
                    }, node));
                    spec_fields.push((padding, 8, flat_idx));
                    flat_idx += 1;
                }
                end = off + u64::from(bits / 8);
            }
            spec_fields.sort_unstable_by_key(|&(off, _, _)| off);
            let address_param = if size > 16 || align > 16 {
                let name = format!("{pname}_address");
                let node = g.param(flat_idx, name.clone(), SemTy::Bv(64));
                params.push((SemParam {
                    index: flat_idx, name, ty: SemTy::Bv(64), signed: false,
                }, node));
                let index = flat_idx;
                flat_idx += 1;
                Some(index)
            } else {
                None
            };
            param_specs.push(CoreParamSpec::Pod {
                total_bytes,
                align: u64::from(align),
                fields: spec_fields,
                address_param,
            });
            env.insert(
                LocalId(idx),
                CoreVal::Struct {
                    layout_id: lid,
                    fields: field_nodes,
                },
            );
        } else {
            return Err(format!(
                "non-scalar parameter class `{cls:?}` on `{}`",
                f.id.0
            ));
        }
    }

    // Reserve parameter indices above flattened params for UF calls.
    if uf.next_param_idx < flat_idx {
        uf.next_param_idx = flat_idx;
    }
    for (slot, reference) in byte_inputs {
        let valid = register_actual_byte_input(&mut g, &mut dma, uf, pod, f, slot, reference)?;
        input_domain = g.and(input_domain, valid);
    }
    // All indirect PODs inhabit the same initial byte-addressed memory as DMA.
    // Congruence relates aliased inputs without assuming their addresses differ.
    for spec in &param_specs {
        if let CoreParamSpec::Pod { fields, total_bytes, align, address_param: Some(index) } = spec {
            let address = params[*index].1;
            let zero = g.bv_const(64, 0);
            if *total_bytes != 0 {
                let is_null = g.bv_eq(address, zero);
                let nonnull = g.not(is_null);
                input_domain = g.and(input_domain, nonnull);
            }
            let mask = g.bv_const(64, u128::from(align.saturating_sub(1)));
            let low_bits = g.bv_and(address, mask);
            let aligned = g.bv_eq(low_bits, zero);
            let upper = g.bv_const(64, u128::from(u64::MAX - total_bytes.saturating_sub(1)));
            let in_bounds = g.bv_ule(address, upper);
            input_domain = g.and(input_domain, aligned);
            input_domain = g.and(input_domain, in_bounds);
            for &(offset, bits, field_index) in fields {
                let field = params[field_index].1;
                for byte in 0..u64::from(bits / 8) {
                    let delta = g.bv_const(64, u128::from(offset + byte));
                    let at = g.bv_add(address, delta);
                    let lo = (byte * 8) as u16;
                    let value = g.bv_extract(field, lo + 7, lo);
                    uf.calls.push(("__dma_init_byte".to_string(), vec![at], SemTy::Bv(8), value));
                }
            }
        }
    }

    uf.physical.input_domain = Some(input_domain);
    let true_cond = g.bool_const(true);
    if uf.activation_contract == CoreActivationContract::ExplicitNormalSourceCalls {
        // This is the explicitly selected conditional ROOT premise, not a
        // runtime initialization event. Never repeat it at a call or WithScope.
        if uf.effect_control.is_some() {
            return Err("normal Source root premise cannot overwrite an existing fiber state".into());
        }
        uf.effect_control = Some(CoreEffectControl { yielding: g.bool_const(false) });
    }
    let root_arguments = if uf.physical.enabled {
        (0..f.arity()).map(|slot| env.get(&LocalId(slot)).cloned()
            .ok_or("actual root activation lost a parameter")).collect::<Result<Vec<_>, _>>()?
    } else { Vec::new() };
    let root_frame = enter_physical_frame(&mut g, uf, &f.id, true_cond, &root_arguments)?;
    let mut visiting = HashSet::new();
    visiting.insert(f.id.0.to_string());
    let source_entry_domain = core_proof_entry_domain(
        &mut g, &env, true_cond, &mut dma, prim_bodies, all_fns, llvm_sigs,
        inlinable_callees, pod, &mut visiting, word_bits, uf)?;
    if uf.natural_checked != uf.natural_requirements.len() {
        let parameters: Vec<_> = params.iter().map(|(specification, _)| specification.clone()).collect();
        validate_natural_entry_observations(&mut g, uf, input_domain, &parameters)?;
    }
    input_domain = g.and(input_domain, source_entry_domain);
    let res_val = lower_core_val_ext(
        &mut g,
        &f.body,
        &env,
        true_cond,
        &mut dma,
        prim_bodies,
        all_fns,
        llvm_sigs,
        inlinable_callees,
        pod,
        &mut visiting,
        word_bits,
        uf,
        allow_uf,
    );
    let res_val = match res_val {
        Ok(result) => {
            exit_physical_frame(&mut g, uf, root_frame, true_cond, &result)?;
            result
        }
        Err(error) => { abort_physical_frame(uf, root_frame)?; return Err(error); }
    };
    let res_val = if pod.proof_site.is_some() {
        CoreVal::Scalar(g.bv_const(64, 1))
    } else { res_val };

    if uf.physical.enabled { finish_physical_leases(&mut g, uf); }
    let f_bool = g.bool_const(false);
    let mut core_ub = f_bool;
    for &fault in &uf.faults {
        core_ub = g.or(core_ub, fault);
    }
    match res_val {
        CoreVal::Scalar(res_node) => {
            let ret_ty = f
                .repr
                .result
                .as_ref()
                .and_then(class_to_sem_ty)
                .unwrap_or(SemTy::Bv(64));
            let coerced = coerce_bv(&mut g, res_node, ret_ty)?;
            Ok(CoreTvResult {
                prog: SemProgram {
                    semantics_id: CORE_TV_SEMANTICS_ID.to_string(),
                    graph: g,
                    params,
                    result: SemVal::Scalar {
                        val: coerced,
                        poison: f_bool,
                    },
                    ub_cond: core_ub,
                },
                param_specs,
                ret_pod: None,
                dma,
                input_domain,
            })
        }
        CoreVal::Struct { layout_id, fields } => {
            let layout = pod
                .layouts
                .get(layout_id as usize)
                .ok_or_else(|| format!("unknown return layout #{layout_id} on `{}`", f.id.0))?;
            let ret_meta: Vec<(u64, u16)> = fields.iter().map(|&(off, bits, _)| (off, bits)).collect();
            let tup_elems: Vec<SemVal> = fields
                .into_iter()
                .map(|(_, _, n)| SemVal::Scalar { val: n, poison: f_bool })
                .collect();
            Ok(CoreTvResult {
                prog: SemProgram {
                    semantics_id: CORE_TV_SEMANTICS_ID.to_string(),
                    graph: g,
                    params,
                    result: SemVal::Tuple(tup_elems),
                    ub_cond: core_ub,
                },
                param_specs,
                ret_pod: Some((layout.size, layout.align, ret_meta)),
                dma,
                input_domain,
            })
        }
        CoreVal::Function(name) => Err(format!("function-valued TV result `{name}` is unsupported")),
        CoreVal::Bytes(_) | CoreVal::PhysicalAtomic(_) | CoreVal::PhysicalTask(_) | CoreVal::PhysicalScope(_)
            | CoreVal::Mathematical { .. } | CoreVal::Natural(_) | CoreVal::Aggregate { .. }
            | CoreVal::NativeAggregate { .. } | CoreVal::Conditional { .. }
            | CoreVal::BoundFunction { .. } | CoreVal::Dictionary { .. } =>
            Err("source assertion requires a scalar result, not an observed heap/mathematical/function value".into()),
    }
}

#[crate::grows_stack]
fn ite_core_val(
    g: &mut SemGraph,
    cond: NodeId,
    tv: CoreVal,
    ev: CoreVal,
    uf: &mut UfRegistry,
) -> Result<CoreVal, String> {
    if let super::sem::SemOp::BoolConst(choice) = g.op(cond) {
        return Ok(if *choice { tv } else { ev });
    }
    match (tv, ev) {
        (CoreVal::Scalar(t), CoreVal::Scalar(e)) => {
            let ty = g.ty(t);
            let ec = coerce_bv(g, e, ty)?;
            let result = g.ite(cond, t, ec);
            observe_physical_conditional(g, uf, cond, t, ec, result);
            Ok(CoreVal::Scalar(result))
        }
        (CoreVal::Bytes(t), CoreVal::Bytes(e)) => Ok(CoreVal::Bytes(g.ite(cond, t, e))),
        (CoreVal::PhysicalAtomic(t), CoreVal::PhysicalAtomic(e)) if t == e => Ok(CoreVal::PhysicalAtomic(t)),
        (CoreVal::PhysicalTask(t), CoreVal::PhysicalTask(e)) if t == e => Ok(CoreVal::PhysicalTask(t)),
        (CoreVal::PhysicalScope(t), CoreVal::PhysicalScope(e)) if t == e => Ok(CoreVal::PhysicalScope(t)),
        (CoreVal::Mathematical { node: t, natural: a }, CoreVal::Mathematical { node: e, natural: b }) if a == b =>
            Ok(CoreVal::Mathematical { node: g.ite(cond, t, e), natural: a }),
        (a @ CoreVal::Natural(_), b @ (CoreVal::Natural(_) | CoreVal::Mathematical { natural: true, .. })) |
        (a @ CoreVal::Mathematical { natural: true, .. }, b @ CoreVal::Natural(_)) => {
            let a = natural_observation(g, uf, &a)?;
            let b = natural_observation(g, uf, &b)?;
            if a.identity == b.identity { return Ok(CoreVal::Natural(a)); }
            let word = g.ite(cond, a.word, b.word);
            let beyond = g.ite(cond, a.beyond, b.beyond);
            let observed = new_natural_observation(g, uf, word, beyond)?;
            g.bind_natural_witness(observed.identity, super::sem::NaturalWitnessSource::Choose {
                condition: cond, yes: a.identity, no: b.identity }, None);
            Ok(CoreVal::Natural(observed))
        }
        (CoreVal::Aggregate { constructor: a, tag: ta, fields: fa, block: ba },
         CoreVal::Aggregate { constructor: b, tag: tb, fields: fb, block: bb })
            if a == b && ta == tb && ba == bb && fa.len() == fb.len() => {
            let fields = fa.into_iter().zip(fb).map(|(a, b)| ite_core_val(g, cond, a, b, uf))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(CoreVal::Aggregate { constructor: a, tag: ta, fields, block: ba })
        }
        (
            CoreVal::Struct {
                layout_id: l1,
                fields: f1,
            },
            CoreVal::Struct {
                layout_id: l2,
                fields: f2,
            },
        ) if l1 == l2 && f1.len() == f2.len() => {
            let mut merged = Vec::with_capacity(f1.len());
            for ((off, bits, n1), (_, _, n2)) in f1.into_iter().zip(f2.into_iter()) {
                let n2c = coerce_bv(g, n2, SemTy::Bv(bits))?;
                let n1c = coerce_bv(g, n1, SemTy::Bv(bits))?;
                let result = g.ite(cond, n1c, n2c);
                observe_physical_conditional(g, uf, cond, n1c, n2c, result);
                merged.push((off, bits, result));
            }
            Ok(CoreVal::Struct {
                layout_id: l1,
                fields: merged,
            })
        }
        (CoreVal::NativeAggregate { origin: a, tag: ta, fields: fa, block: ba },
         CoreVal::NativeAggregate { origin: b, tag: tb, fields: fb, block: bb })
            if a == b && ta == tb && ba == bb && fa.len() == fb.len() => {
            let fields = fa.into_iter().zip(fb).map(|(a, b)| ite_core_val(g, cond, a, b, uf))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(CoreVal::NativeAggregate { origin: a, tag: ta, fields, block: ba })
        }
        (CoreVal::BoundFunction { name: a, captured: ca, block: ba },
         CoreVal::BoundFunction { name: b, captured: cb, block: bb })
            if a == b && ba == bb && ca.len() == cb.len() => {
            let captured = ca.into_iter().zip(cb).map(|(a, b)| ite_core_val(g, cond, a, b, uf))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(CoreVal::BoundFunction { name: a, captured, block: ba })
        }
        (yes, no) => Ok(CoreVal::Conditional { condition: cond, yes: Box::new(yes), no: Box::new(no) }),
    }
}

#[allow(clippy::too_many_arguments)]
fn lower_core_fn_with_env(
    f: &FnDef,
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>,
    llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable_callees: &HashSet<String>,
    word_bits: u16,
    uf: &mut UfRegistry,
    allow_uf: bool,
) -> Result<SemProgram, String> {
    let empty_tags = HashMap::new();
    let pod = PodContext {
        layouts: &[],
        ctor_tags: &empty_tags,
        source: None,
        production: None,
        invocation: None,
        proof_site: None,
        proof_owner: None,
        joins: None,
        output: None,
    };
    let res = lower_core_fn_rich(
        f,
        prim_bodies,
        all_fns,
        llvm_sigs,
        inlinable_callees,
        pod,
        word_bits,
        uf,
        allow_uf,
    )?;
    if !res.dma.writes.is_empty() || res.ret_pod.is_some() {
        return Err("non-scalar or DMA function requires rich Core TV".to_string());
    }
    Ok(res.prog)
}

fn coerce_bv(g: &mut SemGraph, node: NodeId, target: SemTy) -> Result<NodeId, String> {
    let cur = g.ty(node);
    if cur == target {
        return Ok(node);
    }
    match (cur, target) {
        (SemTy::Bool, SemTy::Bv(w)) => {
            let one = g.bv_const(w, 1);
            let zero = g.bv_const(w, 0);
            Ok(g.ite(node, one, zero))
        }
        (SemTy::Bv(w), SemTy::Bool) => {
            let zero = g.bv_const(w, 0);
            let eq = g.bv_eq(node, zero);
            Ok(g.not(eq))
        }
        (SemTy::Bv(fw), SemTy::Bv(tw)) if fw < tw => Ok(g.bv_zext(node, tw)),
        (SemTy::Bv(fw), SemTy::Bv(tw)) if fw > tw => Ok(g.bv_trunc(node, tw)),
        _ => Err(format!("cannot coerce {cur} to {target} in Core TV")),
    }
}

/// The canonical 64-bit slot word of `node`: a signed integer narrower than
/// the slot sign-extends and any other narrower scalar zero-extends, exactly
/// as codegen's `prim_res_bridge` and `Cross::widen` emit. Word and wide
/// values are their own slot.
fn slot_word(g: &mut SemGraph, node: NodeId, signed: bool) -> NodeId {
    match g.ty(node) {
        SemTy::Bv(bits) if bits < 64 => if signed { g.bv_sext(node, 64) } else { g.bv_zext(node, 64) },
        _ => node,
    }
}

/// Apply an inline prim body to slot words as codegen's prim wrapper does:
/// truncate each argument to its declared width, run the fragment, and widen
/// its result back into a slot. Returns that slot word and the fragment's
/// undefined-behaviour or poison condition. The application is recorded so a
/// countermodel can be replayed through the compile-time evaluator.
fn apply_prim_body(g: &mut SemGraph, body: &std::sync::Arc<PrimBody>, arguments: &[NodeId],
    reach: NodeId) -> Result<(NodeId, NodeId), String> {
    if body.params.len() != arguments.len() {
        return Err(format!("primitive `{}` argument arity mismatch", body.unit));
    }
    let sub = lower_llvm_fragment(&body.fragment, &body.params, body.result)
        .map_err(|error| format!("lowering callee `{}`: {error}", body.unit))?;
    let coerced = arguments.iter().zip(&body.params)
        .map(|(argument, parameter)| coerce_bv(g, *argument, parameter.ty))
        .collect::<Result<Vec<_>, _>>()?;
    let map = g.import_graph(&sub.graph, &coerced);
    let (value, poison) = sub.result.as_scalar()
        .ok_or_else(|| format!("non-scalar callee `{}`", body.unit))?;
    let fault = g.or(map[sub.ub_cond.0 as usize], map[poison.0 as usize]);
    let result = slot_word(g, map[value.0 as usize], body.result_signed());
    g.record_primitive_witness(body.clone(), arguments.to_vec(), result, fault, reach);
    Ok((result, fault))
}

#[allow(clippy::too_many_arguments)]
fn lower_core_expr_ext(
    g: &mut SemGraph,
    expr: &Core,
    env: &HashMap<LocalId, NodeId>,
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>,
    llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable_callees: &HashSet<String>,
    visiting: &mut HashSet<String>,
    word_bits: u16,
    uf: &mut UfRegistry,
    allow_uf: bool,
) -> Result<NodeId, String> {
    let val_env: HashMap<LocalId, CoreVal> = env
        .iter()
        .map(|(&k, &v)| (k, CoreVal::Scalar(v)))
        .collect();
    let empty_tags = HashMap::new();
    let pod = PodContext {
        layouts: &[],
        ctor_tags: &empty_tags,
        source: None,
        production: None,
        invocation: None,
        proof_site: None,
        proof_owner: None,
        joins: None,
        output: None,
    };
    let mut dma = DmaMem::default();
    let cond = g.bool_const(true);
    let out = lower_core_val_ext(
        g,
        expr,
        &val_env,
        cond,
        &mut dma,
        prim_bodies,
        all_fns,
        llvm_sigs,
        inlinable_callees,
        pod,
        visiting,
        word_bits,
        uf,
        allow_uf,
    )?;
    if !dma.writes.is_empty() {
        return Err("DMA writes are unsupported in pure scalar Core TV".to_string());
    }
    out.as_scalar()
}

#[allow(clippy::too_many_arguments)]
fn lower_core_val_ext_impl(
    g: &mut SemGraph,
    expr: &Core,
    env: &HashMap<LocalId, CoreVal>,
    cond: NodeId,
    dma: &mut DmaMem,
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>,
    llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable_callees: &HashSet<String>,
    pod: PodContext<'_>,
    visiting: &mut HashSet<String>,
    word_bits: u16,
    uf: &mut UfRegistry,
    allow_uf: bool,
) -> Result<CoreVal, String> {
    let cond = active_core_reach(g, uf, cond);
    if matches!(g.op(cond), super::sem::SemOp::BoolConst(false)) {
        return Ok(CoreVal::Scalar(g.bv_const(64, 0)));
    }
    uf.core_steps = uf.core_steps.checked_sub(1).ok_or("actual Core observation exceeded its reduction budget")?;
    match expr {
        Core::Int(n) => Ok(CoreVal::Scalar(g.bv_const(64, *n as u64 as u128))),
        Core::Wide(n) => Ok(CoreVal::Scalar(g.bv_const(128, **n))),
        Core::ConstBytes(_) => {
            let pod = pod_for_actual_call(pod, expr, all_fns, false)?;
            lower_actual_const_bytes(g, expr, cond, dma, pod, uf)
        }
        Core::Bool(b) => Ok(CoreVal::Scalar(g.bv_const(64, if *b { 1 } else { 0 }))),
        Core::Unit => Ok(CoreVal::Scalar(g.bv_const(64, 0))),
        Core::ConstBig { nat, digits } => {
            if *nat {
                let value = natural_literal(g, uf, digits)?;
                if uf.physical.enabled {
                    let pod = pod_for_actual_call(pod, expr, all_fns, false)?;
                    let CoreVal::Natural(observation) = &value else { unreachable!("actual natural literal observation") };
                    record_physical_native_natural_literal(g, uf, pod, expr, observation)?;
                }
                return Ok(value);
            }
            let value: i64 = digits.parse().map_err(|_| "mathematical literal exceeds this observation's proved finite representation")?;
            if *nat && value < 0 { return Err("negative natural literal in checked Core".into()); }
            Ok(CoreVal::Mathematical { node: g.bv_const(64, value as u64 as u128), natural: *nat })
        }
        Core::Var(lid) => env
            .get(lid)
            .cloned()
            .ok_or_else(|| format!("unbound local `{lid:?}` in Core TV")),
        Core::Ctor(gid, _) => {
            if let Some(constructor) = pod_checked_constructor(pod, gid)? {
                let definition = constructor.definition();
                return if definition.arity() == 0 {
                    lower_physical_constructor(g, uf, definition, &[], cond, dma, pod)
                } else { Ok(CoreVal::Function(gid.0.to_string())) };
            }
            if let Some(&tag) = pod.ctor_tags.get(gid.0.as_str()) {
                Ok(CoreVal::Scalar(g.bv_const(64, tag as u128)))
            } else {
                Err(format!("unsupported constructor `{}` in Core TV", gid.0))
            }
        }
        Core::Lam { fn_id, env: captures, .. } => {
            let definition = *all_fns.get(fn_id.0.as_str())
                .ok_or("actual lambda worker is absent from the borrowed Program")?;
            if pod.has_checked_program() && !std::ptr::eq(pod_checked_definition(pod, fn_id)?, definition) {
                return Err("lambda worker is not its actual checked/counting definition".into());
            }
            if captures.len() > definition.arity() { return Err("lambda capture prefix exceeds its actual worker".into()); }
            let mut captured = Vec::with_capacity(captures.len());
            for capture in captures {
                captured.push(lower_core_val_ext(g, capture, env, cond, dma, prim_bodies,
                    all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf)?);
            }
            let cond = active_core_reach(g, uf, cond);
            let block = register_physical_closure(g, uf, definition, &captured, cond, pod.production, dma)?;
            Ok(CoreVal::BoundFunction { name: fn_id.0.to_string(), captured, block })
        }
        Core::Dup(local, class, body) | Core::Drop(local, class, body) => {
            let value = env.get(local).ok_or("actual RC instruction has an unbound value")?;
            if uf.physical.enabled {
                let view = pod.production.ok_or("actual RC instruction requires post-count provenance")?;
                physical_rc_step(g, uf, value, *class, matches!(expr, Core::Dup(..)), cond, view, dma)?;
            }
            lower_core_val_ext(g, body, env, cond, dma, prim_bodies, all_fns, llvm_sigs,
                inlinable_callees, pod, visiting, word_bits, uf, allow_uf)
        }
        Core::Release(rel) => {
            let crate::core::CoreRelease { block, moved, rest, token, body  } = &**rel;
            if token.is_some() { return Err("actual reuse token requires its allocation/forwarded-address proof".into()); }
            if uf.physical.enabled {
                let view = pod.production.ok_or("actual Release requires post-count provenance")?;
                let value = env.get(block).ok_or("actual Release block is unbound")?;
                let fields = |bindings: &[(LocalId, Class)]| bindings.iter().map(|(local, class)|
                    env.get(local).map(|value| (value, *class))
                        .ok_or_else(|| "actual Release field is unbound".to_owned()))
                    .collect::<Result<Vec<_>, _>>();
                let moved = fields(moved)?;
                let rest = fields(rest)?;
                physical_rc_release(g, uf, value, &moved, &rest, false, cond, view, dma)?;
            }
            lower_core_val_ext(g, body, env, cond, dma, prim_bodies, all_fns, llvm_sigs,
                inlinable_callees, pod, visiting, word_bits, uf, allow_uf)
        }
        Core::Reuse { .. } => Err("actual Reuse requires its allocation/forwarded-address proof".into()),
        Core::Bubble => {
            check_physical_abort_exit(g, uf, cond)?;
            let scope = uf.physical.frames.last().map(|(scope, _)| *scope)
                .ok_or("cooperative abort requires an actual activation boundary")?;
            let previous = uf.activation_exits.get(&scope).copied().unwrap_or_else(|| g.bool_const(false));
            uf.activation_exits.insert(scope, g.or(previous, cond));
            zero_core_activation(g, pod)
        }
        Core::Zero(class) => {
            if class.is_param() { return Err("actual zero sentinel has an unresolved class".into()); }
            Ok(CoreVal::Scalar(g.bv_const(if *class == Class::Wide { 128 } else { 64 }, 0)))
        }
        Core::Fault => {
            uf.faults.push(cond);
            Ok(CoreVal::Scalar(g.bv_const(64, 0)))
        }
        Core::Proj(record, field) => {
            let value = lower_core_val_ext(g, record, env, cond, dma, prim_bodies, all_fns,
                llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf)?;
            let reach = active_core_reach(g, uf, cond);
            project_actual_core_field(g, uf, &value, field, reach, dma, pod)
        }
        Core::Global(gid, _) => {
            let thunk = is_core_thunk(&gid.0, prim_bodies, all_fns, llvm_sigs);
            if thunk {
                let pod = pod_for_actual_call(pod, expr, all_fns, false)?;
                lower_core_global_call(g, &gid.0, &[], cond, dma, prim_bodies, all_fns,
                    llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf)
            } else if all_fns.contains_key(gid.0.as_str()) || prim_bodies.contains_key(gid.0.as_str())
                || llvm_sigs.contains_key(gid.0.as_str()) {
                Ok(CoreVal::Function(gid.0.to_string()))
            } else {
                Err(format!("unresolved global value `{}` in Core TV", gid.0))
            }
        }
        Core::Join { id, params, body, rest } => {
            let target = CoreJoinTarget { id: *id, params, body, env, outer: pod.joins };
            lower_core_val_ext(g, rest, env, cond, dma, prim_bodies, all_fns, llvm_sigs,
                inlinable_callees, PodContext { joins: Some(&target), ..pod },
                visiting, word_bits, uf, allow_uf)
        }
        Core::Jump { id, args } => {
            let mut scope = pod.joins;
            let target = loop {
                let current = scope.ok_or("actual Core jump has no enclosing lexical target")?;
                if current.id == *id { break current; }
                scope = current.outer;
            };
            if target.params.len() != args.len() {
                return Err("actual Core jump arguments differ from its target ABI".into());
            }
            let target_pod = PodContext { joins: target.outer, ..pod };
            if args.is_empty() {
                return lower_core_val_ext(g, target.body, target.env, cond, dma,
                    prim_bodies, all_fns, llvm_sigs, inlinable_callees, target_pod,
                    visiting, word_bits, uf, allow_uf);
            }
            let mut next = target.env.clone();
            for ((local, class), argument) in target.params.iter().zip(args) {
                let value = lower_core_val_ext(g, argument, env, cond, dma, prim_bodies,
                    all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits,
                    uf, allow_uf)?;
                match (class_to_sem_ty(class), &value) {
                    (Some(expected), CoreVal::Scalar(node)) if g.ty(*node) == expected => {}
                    (None, _) if pod.has_checked_program() => {}
                    _ => return Err("actual Core jump value differs from its checked target carrier".into()),
                }
                next.insert(*local, value);
            }
            lower_core_val_ext(g, target.body, &next, cond, dma, prim_bodies, all_fns,
                llvm_sigs, inlinable_callees, target_pod, visiting, word_bits, uf, allow_uf)
        }
        Core::Let(lid, _cls, rhs, body) => {
            let previous_floor = uf.proof_allocation_floor;
            if is_erased_proof_root(pod, *lid)? {
                uf.proof_allocation_floor = previous_floor.or(Some(uf.allocation_serial));
            }
            let evaluated = lower_core_val_ext(
                g, rhs, env, cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf,
            );
            uf.proof_allocation_floor = previous_floor;
            let rv = evaluated?;
            if pod.production.is_some() {
                bind_physical_task_type(uf, &rv, *lid, pod)?;
            }
            if let (Some(view), CoreVal::BoundFunction { block: Some(block), .. }) = (pod.production, &rv) {
                bind_physical_closure_type(uf, *block,
                    pod.proof_owner.ok_or("actual closure binder has no caller")?, *lid, view)?;
            }
            let mut next = env.clone();
            next.insert(*lid, rv);
            check_core_proof_checkpoint(g, *lid, &next, cond, dma, prim_bodies,
                all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf)?;
            lower_core_val_ext(
                g, body, &next, cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf,
            )
        }
        Core::If(c_expr, then_b, else_b) => {
            let cv = lower_core_val_ext(
                g, c_expr, env, cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf,
            )?
            .as_scalar()?;
            let c_bool = coerce_bv(g, cv, SemTy::Bool)?;
            if let super::sem::SemOp::BoolConst(choice) = g.op(c_bool) {
                let selected = if *choice { &then_b.body } else { &else_b.body };
                return lower_core_val_ext(g, selected, env, cond, dma, prim_bodies, all_fns,
                    llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf);
            }
            let then_cond = g.and(cond, c_bool);
            let not_c = g.not(c_bool);
            let else_cond = g.and(cond, not_c);
            let tv = lower_core_val_ext(
                g, &then_b.body, env, then_cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf,
            )?;
            let ev = lower_core_val_ext(
                g, &else_b.body, env, else_cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf,
            )?;
            ite_core_val(g, c_bool, tv, ev, uf)
        }
        Core::Case { scrut, alts } => {
            let sv = lower_core_val_ext(
                g, scrut, env, cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf,
            )?;
            lower_core_case_value(g, sv, scrut, alts, env, cond, dma, prim_bodies, all_fns,
                llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf)
        }
        Core::InstDict(identity, arguments, _) => {
            let program = pod_actual_program(pod)?;
            let instance = program.instances.iter().find(|instance| instance.id == *identity)
                .ok_or_else(|| format!("unknown checked dictionary `{}`", identity.0))?;
            if arguments.len() != instance.subdict_count || instance.method_count != instance.methods.len() {
                return Err("checked dictionary runtime telescope differs from its declaration".into());
            }
            // Strict dictionary value fields are evaluated at construction, not
            // at projection. Do not silently delay those computations.
            if instance.methods.iter().any(|method| program.fns.iter().any(|definition|
                definition.id == *method && definition.arity() == instance.subdict_count + definition.repr.dictionary_values.len())) {
                return Err("strict dictionary value construction requires its actual field evaluation".into());
            }
            let mut values = Vec::with_capacity(arguments.len());
            for argument in arguments {
                values.push(lower_core_val_ext(g, argument, env, cond, dma, prim_bodies, all_fns,
                    llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf)?);
            }
            let native = if uf.physical.enabled {
                let pod = pod_for_actual_call(pod, expr, all_fns, false)?;
                Some(record_physical_native_dictionary(g, uf, pod, expr)?)
            } else { None };
            Ok(CoreVal::Dictionary { instance: identity.clone(), arguments: values, native })
        }
        Core::DictProj(dictionary, slot, _, _) => {
            let dictionary = lower_core_val_ext(g, dictionary, env, cond, dma, prim_bodies, all_fns,
                llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf)?;
            let CoreVal::Dictionary { instance, arguments, .. } = dictionary else {
                return Err("method projection needs an actual checked dictionary".into());
            };
            let program = pod_actual_program(pod)?;
            let instance = program.instances.iter().find(|declaration| declaration.id == instance)
                .ok_or("method projection lost its actual checked dictionary")?;
            let method = instance.methods.get(*slot).ok_or("checked dictionary method slot is out of range")?;
            Ok(CoreVal::BoundFunction { name: method.0.to_string(), captured: arguments, block: None })
        }
        Core::App(head, args) => {
            let dynamic_head = if !matches!(head.as_ref(),
                Core::Global(..) | Core::Ctor(..) | Core::Prim(..) | Core::Foreign(..) | Core::Var(..)) {
                Some(lower_core_val_ext(g, head, env, cond, dma, prim_bodies, all_fns,
                    llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf)?)
            } else { None };
            let mut arg_vals = Vec::with_capacity(args.len());
            for a in args {
                arg_vals.push(lower_core_val_ext(
                    g, a, env, cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf,
                )?);
            }
            let cond = active_core_reach(g, uf, cond);
            if matches!(g.op(cond), super::sem::SemOp::BoolConst(false)) {
                return Ok(CoreVal::Scalar(g.bv_const(64, 0)));
            }
            let callback = !matches!(head.as_ref(),
                Core::Global(..) | Core::Ctor(..) | Core::Prim(..) | Core::Foreign(..));
            let pod = pod_for_actual_call(pod, expr, all_fns, callback)?;
            match head.as_ref() {
                Core::Prim(PrimOp::Value(vop)) => lower_core_valop(g, *vop, &arg_vals, pod),
                Core::Prim(PrimOp::Bytes(operation)) => lower_byte_primitive(g, *operation, &arg_vals, cond, dma, pod, uf),
                Core::Prim(PrimOp::Nat(operation)) => lower_mathematical_primitive(g, Some(*operation), None, &arg_vals, cond, uf),
                Core::Prim(PrimOp::Int(operation)) => lower_mathematical_primitive(g, None, Some(*operation), &arg_vals, cond, uf),
                Core::Prim(PrimOp::Ev { op, class }) =>
                    lower_core_effect_control(g, *op, *class, &arg_vals, uf),
                Core::Prim(PrimOp::Atomic(operation)) => {
                    let definition = actual_core_primitive(pod, PrimOp::Atomic(*operation))?;
                    lower_physical_atomic(g, *operation, &arg_vals, cond, dma, pod.source, definition, uf, pod.production)
                }
                Core::Ctor(identity, _) => {
                    let constructor = pod_checked_constructor(pod, identity)?
                        .ok_or("constructor observation requires actual checked declaration authority")?;
                    if constructor.definition().arity() != arg_vals.len() {
                        return lower_core_closure_call(g, &CoreVal::Function(identity.0.to_string()), &arg_vals,
                            cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod,
                            visiting, word_bits, uf, allow_uf);
                    }
                    lower_physical_constructor(g, uf, constructor.definition(), &arg_vals, cond, dma, pod)
                }
                Core::Prim(PrimOp::Conc(operation)) => {
                    let view = pod.production.ok_or("actual builtin concurrency requires post-count occurrence provenance")?;
                    let invocation = pod.invocation.ok_or("actual builtin concurrency has no checked producing callsite")?;
                    let occurrence = crate::runtime_abi::CountedPrimitiveOccurrence::from_call(
                        view, invocation.caller, invocation.site)?;
                    if occurrence.operation() != *operation {
                        return Err("actual builtin occurrence differs from its evaluated operation".into());
                    }
                    lower_physical_concurrent_occurrence(g, &occurrence, &arg_vals, cond, dma, prim_bodies,
                        all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf)?
                        .ok_or_else(|| "actual concurrent occurrence has no audited native semantic model".into())
                }
                Core::Prim(op) => {
                    let arg_nodes: Result<Vec<NodeId>, String> =
                        arg_vals.iter().map(|v| v.as_scalar()).collect();
                    let arg_nodes = arg_nodes?;
                    let result = lower_core_primop(g, *op, &arg_nodes, word_bits)?;
                    observe_physical_scalar_result(g, uf, *op, &arg_nodes, result, cond);
                    Ok(CoreVal::Scalar(result))
                }
                Core::Global(gid, _) => lower_core_global_call(
                    g,
                    &gid.0,
                    &arg_vals,
                    cond,
                    dma,
                    prim_bodies,
                    all_fns,
                    llvm_sigs,
                    inlinable_callees,
                    pod,
                    visiting,
                    word_bits,
                    uf,
                    allow_uf,
                ),
                Core::Var(id) => lower_core_closure_call(g,
                    env.get(id).ok_or("actual application has an unbound local function")?, &arg_vals,
                    cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod,
                    visiting, word_bits, uf, allow_uf),
                Core::Foreign(fname) if uf.physical.enabled => {
                    lower_physical_foreign(g, fname, &arg_vals, cond, dma, pod, uf)?
                        .ok_or_else(|| format!("unmodeled actual foreign effect `{fname}` in physical execution"))
                }
                Core::Foreign(fname) if allow_uf => {
                    let arg_nodes: Result<Vec<NodeId>, String> =
                        arg_vals.iter().map(|v| v.as_scalar()).collect();
                    Ok(CoreVal::Scalar(record_uf_with_llvm_sig(
                        g,
                        uf,
                        fname,
                        &arg_nodes?,
                        SemTy::Bv(64),
                        llvm_sigs,
                    )?))
                }
                _ => lower_core_closure_call(g,
                    dynamic_head.as_ref().ok_or_else(|| format!("unsupported non-direct application in Core TV: {head:?}"))?,
                    &arg_vals, cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod,
                    visiting, word_bits, uf, allow_uf),
            }
        }
        _ => Err(format!(
            "unsupported Core node in scalar TV: {:?}",
            std::mem::discriminant(expr)
        )),
    }
}

fn lower_core_valop(
    g: &mut SemGraph,
    vop: ValOp,
    args: &[CoreVal],
    pod: PodContext<'_>,
) -> Result<CoreVal, String> {
    match vop {
        ValOp::Construct { layout, arity } => {
            let lay = pod
                .layouts
                .get(layout as usize)
                .ok_or_else(|| format!("unknown ValueLayout #{layout} in Core TV"))?;
            let ValueLayoutKind::Struct { fields: lfields } = &lay.kind else {
                return Err(format!("non-struct ValueLayout #{layout} in ValOp::Construct"));
            };
            if args.len() != arity as usize || lfields.len() != args.len() {
                return Err(format!(
                    "ValOp::Construct layout #{layout} field count mismatch ({} vs {})",
                    lfields.len(),
                    args.len()
                ));
            }
            let mut out_fields: Vec<(u64, u16, NodeId)> = Vec::new();
            for (lf, av) in lfields.iter().zip(args.iter()) {
                match (&lf.layout.kind, av) {
                    (ValueLayoutKind::Scalar { is_float: false, .. }, CoreVal::Scalar(n)) => {
                        let bits = match lf.layout.size {
                            0 => 64,
                            1 => 8,
                            2 => 16,
                            4 => 32,
                            8 => 64,
                            16 => 128,
                            s => return Err(format!("unsupported scalar field size {s} in POD struct")),
                        };
                        let coerced = coerce_bv(g, *n, SemTy::Bv(bits))?;
                        out_fields.push((lf.offset, bits, coerced));
                    }
                    (ValueLayoutKind::Struct { .. }, CoreVal::Struct { fields: sub, .. }) => {
                        for &(soff, sbits, snode) in sub {
                            out_fields.push((lf.offset + soff, sbits, snode));
                        }
                    }
                    _ => {
                        return Err(format!(
                            "unsupported field kind `{}` in ValOp::Construct layout #{layout}",
                            lf.name
                        ));
                    }
                }
            }
            Ok(CoreVal::Struct {
                layout_id: layout,
                fields: out_fields,
            })
        }
        ValOp::Proj {
            layout,
            field_layout,
            offset,
        } => {
            let Some(CoreVal::Struct { fields, .. }) = args.first() else {
                return Err(format!(
                    "ValOp::Proj on non-struct Core value (layout #{layout})"
                ));
            };
            let flay = pod
                .layouts
                .get(field_layout as usize)
                .ok_or_else(|| format!("unknown field ValueLayout #{field_layout} in Core TV"))?;
            match &flay.kind {
                ValueLayoutKind::Scalar { signed, is_float: false, .. } => {
                    let Some(&(_, _, node)) = fields.iter().find(|&&(off, _, _)| off == offset) else {
                        return Err(format!(
                            "ValOp::Proj offset {offset} not found in layout #{layout}"
                        ));
                    };
                    Ok(CoreVal::Scalar(slot_word(g, node, *signed)))
                }
                ValueLayoutKind::Struct { .. } => {
                    let end = offset + flay.size;
                    let sub: Vec<(u64, u16, NodeId)> = fields
                        .iter()
                        .filter(|&&(off, _, _)| off >= offset && off < end)
                        .map(|&(off, bits, n)| (off - offset, bits, n))
                        .collect();
                    Ok(CoreVal::Struct {
                        layout_id: field_layout,
                        fields: sub,
                    })
                }
                _ => Err(format!(
                    "unsupported ValOp::Proj field layout #{field_layout}"
                )),
            }
        }
        other => Err(format!("unsupported PrimOp `Value({other:?})` in Core TV")),
    }
}

fn active_core_reach(g: &mut SemGraph, uf: &UfRegistry, reach: NodeId) -> NodeId {
    let exited = uf.physical.frames.last().and_then(|(scope, _)| uf.activation_exits.get(scope)).copied();
    match exited { Some(exited) => { let active = g.not(exited); g.and(reach, active) }, None => reach }
}

fn zero_core_activation(g: &mut SemGraph, pod: PodContext<'_>) -> Result<CoreVal, String> {
    let owner = pod.proof_owner.ok_or("actual abort has no enclosing definition")?;
    let definition = pod_checked_definition(pod, owner)?;
    if let Some(layout) = definition.repr.value_result {
        let (_, fields) = flatten_pod_layout_id(pod.layouts, layout)
            .ok_or("actual abort result has an unsupported value layout")?;
        return Ok(CoreVal::Struct { layout_id: layout,
            fields: fields.into_iter().map(|(offset, bits)| (offset, bits, g.bv_const(bits, 0))).collect() });
    }
    let ty = definition.repr.result.as_ref().and_then(class_to_sem_ty).unwrap_or(SemTy::Bv(64));
    let SemTy::Bv(bits) = ty else { return Err("actual abort result requires an unsupported return carrier".into()) };
    Ok(CoreVal::Scalar(g.bv_const(bits, 0)))
}

fn actual_core_primitive<'a>(pod: PodContext<'a>, operation: PrimOp) -> Result<&'a FnDef, String> {
    let mut definitions = pod_actual_program(pod)?.fns.iter().filter(|definition| definition.prim == Some(operation));
    let definition = definitions.next().ok_or("actual Core operation has no checked primitive declaration")?;
    if definitions.next().is_some() {
        return Err("actual Core operation has ambiguous primitive-definition provenance".into());
    }
    if !std::ptr::eq(pod_checked_definition(pod, &definition.id)?, definition) {
        return Err("actual Core operation has another definition authority".into());
    }
    Ok(definition)
}

#[crate::grows_stack]
fn project_actual_core_field(g: &mut SemGraph, uf: &mut UfRegistry, value: &CoreVal,
    field: &crate::core::ProjField, reach: NodeId, memory: &DmaMem, pod: PodContext<'_>)
    -> Result<CoreVal, String> {
    let reach = active_core_reach(g, uf, reach);
    if matches!(g.op(reach), super::sem::SemOp::BoolConst(false)) {
        return Ok(CoreVal::Scalar(g.bv_const(64, 0)));
    }
    if let CoreVal::Conditional { condition, yes, no } = value {
        let yes_reach = g.and(reach, *condition);
        let not_condition = g.not(*condition);
        let no_reach = g.and(reach, not_condition);
        let yes = project_actual_core_field(g, uf, yes, field, yes_reach, memory, pod)?;
        let no = project_actual_core_field(g, uf, no, field, no_reach, memory, pod)?;
        return ite_core_val(g, *condition, yes, no, uf);
    }
    if field.mutable || field.access.is_some() {
        return Err("actual record projection requires its mutable or boundary-layout memory model".into());
    }
    let (fields, block) = match value {
        CoreVal::Aggregate { fields, block, .. } => (fields, block),
        CoreVal::NativeAggregate { fields, block, .. } => {
            validate_physical_native_aggregate(uf, value,
                pod.production.ok_or("native aggregate projection lost its actual production authority")?)?;
            (fields, block)
        }
        _ => return Err("actual uniform projection does not observe an algebraic block".into()),
    };
    let projected = fields.get(field.slot).ok_or("actual projection exceeds its constructor fields")?;
    if uf.physical.enabled {
        if let Some(block) = block {
            let live = uf.physical.blocks.get(*block).ok_or("actual projection has a foreign block generation")?.live;
            physical_fault(g, uf, reach, live);
        }
        physical_rc_step(g, uf, projected, field.class, true, reach,
            pod.production.ok_or("counted projection requires actual production provenance")?, memory)?;
    }
    Ok(projected.clone())
}

fn is_core_thunk(
    name: &str,
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>,
    llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
) -> bool {
    all_fns.get(name).is_some_and(|definition| definition.params.is_empty())
        || prim_bodies.get(name).is_some_and(|body| body.params.is_empty())
        || llvm_sigs.get(name).is_some_and(|(params, _)| params.is_empty())
}

#[allow(clippy::too_many_arguments)]
fn lower_core_global_call(
    g: &mut SemGraph,
    gid_name: &str,
    arg_vals: &[CoreVal],
    cond: NodeId,
    dma: &mut DmaMem,
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>,
    llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable_callees: &HashSet<String>,
    pod: PodContext<'_>,
    visiting: &mut HashSet<String>,
    word_bits: u16,
    uf: &mut UfRegistry,
    allow_uf: bool,
) -> Result<CoreVal, String> {
    lower_core_callable_call(g, gid_name, arg_vals, cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf, None)
}

#[allow(clippy::too_many_arguments)]
fn lower_core_callable_call(
    g: &mut SemGraph,
    gid_name: &str,
    arg_vals: &[CoreVal],
    cond: NodeId,
    dma: &mut DmaMem,
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>,
    llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable_callees: &HashSet<String>,
    pod: PodContext<'_>,
    visiting: &mut HashSet<String>,
    word_bits: u16,
    uf: &mut UfRegistry,
    allow_uf: bool,
    closure: Option<&CoreVal>,
) -> Result<CoreVal, String> {
    let cond = active_core_reach(g, uf, cond);
    if matches!(g.op(cond), super::sem::SemOp::BoolConst(false)) {
        return Ok(CoreVal::Scalar(g.bv_const(64, 0)));
    }
    let identity;
    let definition = if let Some(definition) = all_fns.get(gid_name) { Some(*definition) }
        else if uf.physical.enabled || closure.is_some() {
            identity = crate::core::GlobalId(gid_name.to_owned().into());
            Some(pod_checked_definition(pod, &identity)?)
        } else { None };
    if let Some(definition) = definition {
        if arg_vals.len() < definition.arity() {
            let block = if uf.physical.enabled {
                let view = pod.production.ok_or("physical partial application requires actual counted provenance")?;
                let previous = match closure {
                    Some(CoreVal::BoundFunction { block, .. }) => *block,
                    _ => None,
                };
                let segment = physical_partial_next_segment(uf, previous, definition, arg_vals.len(), pod)?;
                record_physical_partial_binding(uf, view, &segment)?;
                let mut source = if let Some(previous) = previous {
                    physical_partial_source(uf, previous, view)?.cloned()
                        .ok_or("partial closure grow has no retained actual argument-prefix provenance")?
                } else {
                    PhysicalPartialApplication {
                        program: view.program() as *const Program as usize,
                        profile: view.profile() as *const crate::core::TargetProfile as usize,
                        header: view.source_header() as *const _ as usize,
                        archive: uf.physical.runtime_archive.ok_or("partial closure has no selected runtime")?,
                        callee: definition.id.clone(),
                        creator: segment.caller.clone(), creator_result: None,
                        supplied: 0, segments: Vec::new(),
                    }
                };
                let invocation = pod.invocation.ok_or("actual partial creator lost its live callsite")?;
                source.creator = invocation.caller.id.clone();
                source.creator_result = crate::codegen::emitted_call_result(invocation.caller, invocation.site)?;
                source.supplied = arg_vals.len();
                source.segments.push(segment);
                let block = if let Some(closure) = closure {
                    grow_physical_closure(g, uf, closure, definition, arg_vals, cond, view, dma)?
                } else { register_physical_closure(g, uf, definition, arg_vals, cond, Some(view), dma)? };
                let index = block.ok_or("actual partial closure allocation was not recorded")?;
                uf.physical.blocks.get_mut(index).ok_or("partial closure allocation generation is absent")?
                    .partial_source = Some(source);
                block
            } else { None };
            return Ok(CoreVal::BoundFunction { name: gid_name.into(), captured: arg_vals.to_vec(), block });
        }
        if definition.prim.is_none() && definition.ctor.is_none() {
            require_normal_source_activation(g, uf, cond)?;
        }
        if let Some(result) = cut_actual_core_loop_call(g, definition, arg_vals, cond, dma, uf)? {
            if closure.is_some() && uf.physical.enabled {
                return Err("actual closure loop cut requires its apply-transfer induction boundary".into());
            }
            return Ok(result);
        }
    }
    if !uf.physical.enabled {
        return lower_core_global_call_impl(g, gid_name, arg_vals, cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf);
    }
    let definition = definition.ok_or("physical call has no actual checked/counting definition")?;
    let partial = match closure {
        Some(CoreVal::BoundFunction { captured, block: Some(block), .. }) => {
            let view = pod.production.ok_or("actual partial invocation has no counted view")?;
            match physical_partial_source(uf, *block, view)? {
                Some(source) => {
                    if source.supplied != captured.len() {
                        return Err("actual saved closure values differ from their source argument prefix".into());
                    }
                    let segment = physical_partial_next_segment(uf, Some(*block), definition, arg_vals.len(), pod)?;
                    record_physical_partial_binding(uf, view, &segment)?;
                    Some(*block)
                }
                None => None,
            }
        }
        _ => None,
    };
    let pod = if let Some(mut invocation) = pod.invocation {
        invocation.partial_application = partial;
        PodContext { invocation: Some(invocation), ..pod }
    } else { pod };
    let view = pod.production;
    if let Some(view) = view {
        let invocation = pod.invocation.ok_or("physical production call has no actual producing callsite")?;
        record_physical_protocol_invocation(g, uf, view, invocation.caller, invocation.site,
            definition, arg_vals, cond, invocation.callback, dma)?;
    }
    let ownership = if let Some(closure) = closure {
        Some(begin_physical_closure_call(g, uf, closure, definition, arg_vals, cond,
            view.ok_or("physical closure application requires actual counted provenance")?, dma)?)
    } else { None };
    let frame = if pod.invocation.is_some_and(|invocation| invocation.callback) {
        enter_physical_callback(g, uf, &definition.id, cond, arg_vals)?
    } else { enter_physical_frame(g, uf, &definition.id, cond, arg_vals)? };
    let scope = frame.scope;
    let result = if definition.ctor.is_some()
        || matches!(definition.prim, Some(PrimOp::Value(ValOp::Construct { .. }))) {
        lower_physical_constructor(g, uf, definition, arg_vals, cond, dma, pod)
    } else { lower_core_global_call_impl(g, gid_name, arg_vals, cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf) };
    match result {
        Ok(result) => {
            let cleanup = (|| {
                if let Some(ownership) = ownership {
                    finish_physical_closure_call(g, uf, ownership, arg_vals, cond,
                        view.ok_or("closure cleanup lost its actual counted provenance")?, dma)?;
                }
                Ok::<(), String>(())
            })();
            if let Err(error) = cleanup {
                abort_physical_frame(uf, frame)?;
                if let Some(scope) = scope { uf.activation_exits.remove(&scope); }
                return Err(error);
            }
            exit_physical_frame(g, uf, frame, cond, &result)?;
            if let Some(scope) = scope { uf.activation_exits.remove(&scope); }
            Ok(result)
        }
        Err(error) => {
            abort_physical_frame(uf, frame)?;
            if let Some(scope) = scope { uf.activation_exits.remove(&scope); }
            Err(error)
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[crate::grows_stack]
fn lower_core_closure_call(g: &mut SemGraph, closure: &CoreVal, arguments: &[CoreVal],
    reach: NodeId, memory: &mut DmaMem,
    primitives: &PrimBodies,
    definitions: &HashMap<String, &FnDef>, signatures: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'_>, visiting: &mut HashSet<String>,
    word_bits: u16, registry: &mut UfRegistry, allow_uf: bool) -> Result<CoreVal, String> {
    let reach = active_core_reach(g, registry, reach);
    if matches!(g.op(reach), super::sem::SemOp::BoolConst(false)) {
        return Ok(CoreVal::Scalar(g.bv_const(64, 0)));
    }
    if let CoreVal::Conditional { condition, yes, no } = closure {
        let yes_reach = g.and(reach, *condition);
        let not_condition = g.not(*condition);
        let no_reach = g.and(reach, not_condition);
        let yes = lower_core_closure_call(g, yes, arguments, yes_reach, memory, primitives,
            definitions, signatures, inlinable, pod, visiting, word_bits, registry, allow_uf)?;
        let no = lower_core_closure_call(g, no, arguments, no_reach, memory, primitives,
            definitions, signatures, inlinable, pod, visiting, word_bits, registry, allow_uf)?;
        return ite_core_val(g, *condition, yes, no, registry);
    }
    let (name, captures) = match closure {
        CoreVal::Function(name) => (name, &[][..]),
        CoreVal::BoundFunction { name, captured, .. } => (name, captured.as_slice()),
        _ => return Err("actual application does not have a resolved function/closure value".into()),
    };
    if captures.is_empty() {
        return lower_core_callable_call(g, name, arguments, reach, memory, primitives, definitions,
            signatures, inlinable, pod, visiting, word_bits, registry, allow_uf, Some(closure));
    }
    let mut expanded = Vec::with_capacity(captures.len() + arguments.len());
    expanded.extend_from_slice(captures);
    expanded.extend_from_slice(arguments);
    lower_core_callable_call(g, name, &expanded, reach, memory, primitives, definitions,
        signatures, inlinable, pod, visiting, word_bits, registry, allow_uf, Some(closure))
}

#[allow(clippy::too_many_arguments)]
fn lower_core_global_call_impl(
    g: &mut SemGraph,
    gid_name: &str,
    arg_vals: &[CoreVal],
    cond: NodeId,
    dma: &mut DmaMem,
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>,
    llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable_callees: &HashSet<String>,
    pod: PodContext<'_>,
    visiting: &mut HashSet<String>,
    word_bits: u16,
    uf: &mut UfRegistry,
    allow_uf: bool,
) -> Result<CoreVal, String> {
    if let Some(names) = &mut uf.implementation_names {
        if !names.contains(gid_name) {
            names.insert(gid_name.to_owned());
        }
    }
    if let Some(definition) = all_fns.get(gid_name) {
        if let Some(view) = pod.production {
            if let Some(result) = lower_physical_protocol_recursive_call(g, uf, view, definition,
                arg_vals, cond, dma, prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, word_bits)? {
                return Ok(result);
            }
        }
        if let Some(result) = lower_checked_core_loop_call(g, definition, arg_vals, cond, dma,
            prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, word_bits, uf)? {
            return Ok(result);
        }
    }
    if let Some(result) = lower_checked_vector_call(g, gid_name, arg_vals, cond, dma, pod, uf)? {
        return Ok(result);
    }
    if let Some(callee) = all_fns.get(gid_name).filter(|f| f.prim.is_some()) {
        if callee.params.len() != arg_vals.len() {
            return Err(format!("partial primitive application `{gid_name}` is unsupported"));
        }
        let op = callee.prim.expect("filtered primitive definition");
        if let PrimOp::Value(vop) = op {
            return lower_core_valop(g, vop, arg_vals, pod);
        }
        match op {
            PrimOp::Bytes(operation) => return lower_byte_primitive(g, operation, arg_vals, cond, dma, pod, uf),
            PrimOp::Nat(operation) => return lower_mathematical_primitive(g, Some(operation), None, arg_vals, cond, uf),
            PrimOp::Int(operation) => return lower_mathematical_primitive(g, None, Some(operation), arg_vals, cond, uf),
            PrimOp::Ev { op, class } => return lower_core_effect_control(g, op, class, arg_vals, uf),
            PrimOp::Conc(_) => {
                return lower_physical_concurrent_call(g, callee, arg_vals, cond, dma,
                    prim_bodies, all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf)?
                    .ok_or_else(|| "actual concurrent primitive has no audited native semantic model".into());
            }
            PrimOp::Atomic(operation) => {
                return lower_physical_atomic(g, operation, arg_vals, cond, dma, pod.source, callee, uf, pod.production);
            }
            _ => {}
        }
        let args: Result<Vec<NodeId>, String> = arg_vals.iter().map(CoreVal::as_scalar).collect();
        let args = args?;
        let result = lower_core_primop(g, op, &args, word_bits)?;
        observe_physical_scalar_result(g, uf, op, &args, result, cond);
        return Ok(CoreVal::Scalar(result));
    }
    // 1. Symbolic byte-addressed DMA loads & stores (`Prim.Atomic.raw-load-*` / `raw-store-*`).
    if let Some((bits, signed)) = dma_load_width(gid_name) {
        if arg_vals.len() != 1 {
            return Err(format!("DMA load `{gid_name}` expects 1 argument"));
        }
        let addr = arg_vals[0].as_scalar()?;
        if uf.physical.enabled {
            let origin = physical_raw_origin(pod.source, gid_name, bits, false, pod.production)?;
            check_physical_access(g, uf, dma, cond, addr, u64::from(bits / 8), false, &origin)?;
        }
        let loaded = dma.load(g, uf, addr, bits)?;
        observe_physical_pointer_load(g, uf, dma, cond, addr, loaded, bits)?;
        return Ok(CoreVal::Scalar(slot_word(g, loaded, signed)));
    }
    if let Some(bits) = dma_store_width(gid_name) {
        if arg_vals.len() != 2 {
            return Err(format!("DMA store `{gid_name}` expects 2 arguments"));
        }
        let addr = arg_vals[0].as_scalar()?;
        let val = arg_vals[1].as_scalar()?;
        check_physical_ghost_mutation(uf, addr)?;
        check_physical_pointer_store(g, uf, cond, addr, val)?;
        if uf.physical.enabled {
            let origin = physical_raw_origin(pod.source, gid_name, bits, true, pod.production)?;
            check_physical_access(g, uf, dma, cond, addr, u64::from(bits / 8), true, &origin)?;
        }
        dma.store(g, cond, addr, val, bits)?;
        record_physical_pointer_store(g, uf, dma, cond, addr, val, bits)?;
        return Ok(CoreVal::Scalar(g.bv_const(64, 0)));
    }

    let can_inline_in_llvm =
        !allow_uf || llvm_sigs.is_empty() || inlinable_callees.contains(gid_name);

    // 2. Scalar primitive bodies and named scalar globals (all args must be scalar).
    if arg_vals.iter().all(|v| matches!(v, CoreVal::Scalar(_))) {
        let arg_nodes: Vec<NodeId> = arg_vals.iter().map(|v| v.as_scalar().unwrap()).collect();
        if can_inline_in_llvm {
            if let Some(body) = prim_bodies.get(gid_name) {
                let (out, fault) = apply_prim_body(g, body, &arg_nodes, cond)?;
                let reached = g.and(cond, fault);
                if !matches!(g.op(reached), super::sem::SemOp::BoolConst(false)) {
                    uf.faults.push(reached);
                }
                return Ok(CoreVal::Scalar(out));
            }
            if gid_name.starts_with("<builtin>.") && !all_fns.contains_key(gid_name) {
                if let Ok(named) = lower_named_scalar_global(g, gid_name, &arg_nodes, word_bits) {
                    return Ok(CoreVal::Scalar(named));
                }
            }
        }
    }

    // 3. Same-module callee inlining (supports scalar AND POD struct args/returns, including 0-arg constants!).
    if let Some(&callee_fn) = all_fns.get(gid_name) {
        let structural_values = pod.has_checked_program()
            && arg_vals.iter().any(|value| matches!(value, CoreVal::Aggregate { .. }));
        // A real callback can invoke the same sequencing combinator while its
        // caller is still active. Unfold that actual counted invocation, not a
        // name-based recursive summary. Keep the finite frame/reduction bounds
        // and the independent self-tail-loop induction gate.
        let actual_reentry = uf.physical.enabled && pod.production.is_some()
            && pod.invocation.is_some() && uf.physical.frames.len() < 32;
        if (can_inline_in_llvm || callee_fn.params.is_empty())
            && visiting.len() < 32
            && (structural_values || ((!visiting.contains(gid_name) || actual_reentry)
                && !core_has_self_tail_call(&callee_fn.body, gid_name)))
            && callee_fn.params.len() == arg_vals.len()
        {
            let mut sub_env = HashMap::new();
            let mut params_ok = true;
            for (i, av) in arg_vals.iter().enumerate() {
                let pcls = match callee_fn.repr.params.get(i) {
                    Some(class) => class.clone(),
                    None if !pod.has_checked_program() => Class::Raw,
                    None => return Err(format!("checked source callee `{gid_name}` parameter {i} has no ABI class")),
                };
                if let (Class::Raw, CoreVal::Scalar(argument), Some(view)) = (&pcls, av, pod.production) {
                    if view.is_dead_scalar_parameter(callee_fn, i)? {
                        // The actual shape producer owns this dead ABI slot.
                        // Its strict argument is still evaluated and coerced;
                        // no source type/domain or resource permission exists.
                        coerce_bv(g, *argument, SemTy::Bv(64))?;
                        continue;
                    }
                }
                let mut source_ty = pod_checked_parameter_type(pod, callee_fn, i)
                    .map_err(|error| format!("actual callee `{gid_name}` parameter {i}: {error}"))?;
                if matches!(source_ty.as_deref(), Some(Ty::Param(_)))
                    && matches!(av, CoreVal::PhysicalTask(_) | CoreVal::PhysicalScope(_)
                        | CoreVal::NativeAggregate { .. } | CoreVal::Conditional { .. }) {
                    let view = pod.production.ok_or("generic native carrier requires its actual counted call")?;
                    let call = pod.invocation.ok_or("generic native carrier has no actual callsite")?;
                    let (checked, original_slot) = if let Some(block) = call.partial_application {
                        physical_partial_parameter(uf, block, callee_fn, i, pod)?
                    } else {
                        (view.ordinary_call(call.caller, call.site, callee_fn)?,
                            view.call_parameter_slot(callee_fn, i)?)
                    };
                    let ty = checked.parameter_type(original_slot)?;
                    record_checked_ordinary_instantiation(uf, view, callee_fn, &checked)?;
                    source_ty = Some(pod_resolved_type(pod, ty)?);
                }
                match (class_to_sem_ty(&pcls), av) {
                    (Some(pty), CoreVal::Scalar(an)) => {
                        let argument = coerce_bv(g, *an, pty)?;
                        if let Some(source_ty) = &source_ty {
                            let evidence_domain = if pcls == Class::Raw {
                                native_evidence_word_domain(g, pod, source_ty, uf)?
                            } else { None };
                            let domain = match evidence_domain {
                                Some(domain) => domain,
                                None => source_scalar_domain(g, argument, source_ty, word_bits)?,
                            };
                            let invalid = g.not(domain);
                            let reachable_fault = g.and(cond, invalid);
                            uf.faults.push(reachable_fault);
                        }
                        sub_env.insert(LocalId(i), CoreVal::Scalar(argument));
                    }
                    (Some(_), value @ (CoreVal::PhysicalTask(_) | CoreVal::PhysicalScope(_) | CoreVal::Conditional { .. }))
                        if pcls == Class::Raw && match (source_ty.as_deref(), pod.production) {
                            (Some(ty), Some(view)) => validate_physical_task_parameter(uf, value, ty, view)?,
                            _ => false,
                        } => {
                        sub_env.insert(LocalId(i), av.clone());
                    }
                    (Some(_) | None, value @ (CoreVal::NativeAggregate { .. } | CoreVal::Conditional { .. }))
                        if matches!(pcls, Class::Raw | Class::Obj) && match (source_ty.as_deref(), pod.production) {
                            (Some(ty), Some(view)) => checked_physical_native_parameter(uf, value, ty, view)?,
                            _ => false,
                        } => {
                        sub_env.insert(LocalId(i), av.clone());
                    }
                    (Some(_), value @ (CoreVal::Aggregate { .. } | CoreVal::Conditional { .. }))
                        if pcls == Class::Raw && source_ty.as_deref().map(|ty|
                            checked_raw_aggregate_carrier(pod, value, ty)).transpose()?.unwrap_or(false) => {
                        sub_env.insert(LocalId(i), av.clone());
                    }
                    (None, CoreVal::BoundFunction { .. } | CoreVal::Function(_) | CoreVal::Conditional { .. })
                        if pcls == Class::Obj && matches!(source_ty.as_deref(), Some(Ty::Fun(..)) | Some(Ty::Pi { .. })) => {
                        sub_env.insert(LocalId(i), av.clone());
                    }
                    (None, CoreVal::Bytes(_)) if pcls == Class::Obj && source_ty.as_deref() == Some(&Ty::Bytes) => {
                        sub_env.insert(LocalId(i), av.clone());
                    }
                    (None, CoreVal::PhysicalAtomic(_)) if pcls == Class::Obj
                        && source_ty.as_deref() == Some(&Ty::Adt("AtomicCell".into(), Vec::new())) => {
                        sub_env.insert(LocalId(i), av.clone());
                    }
                    (None, CoreVal::Mathematical { natural, .. }) if matches!(pcls, Class::Obj | Class::TObj)
                        && matches!((source_ty.as_deref(), natural), (Some(Ty::Nat), true) | (Some(Ty::Int), false)) => {
                        sub_env.insert(LocalId(i), av.clone());
                    }
                    (None, CoreVal::Natural(_)) if matches!(pcls, Class::Obj | Class::TObj)
                        && source_ty.as_deref() == Some(&Ty::Nat) => {
                        sub_env.insert(LocalId(i), av.clone());
                    }
                    (None, CoreVal::Aggregate { .. } | CoreVal::Conditional { .. }) if pcls == Class::Obj && matches!(source_ty.as_deref(), Some(Ty::Adt(..)) | Some(Ty::Tuple(_))) => {
                        sub_env.insert(LocalId(i), av.clone());
                    }
                    (None, CoreVal::Struct { .. }) if matches!(pcls, Class::Val { .. }) => {
                        sub_env.insert(LocalId(i), av.clone());
                    }
                    _ => {
                        if uf.physical.enabled {
                            return Err(format!("physical callee `{gid_name}` parameter {i} cannot transport {av:?} under checked source type {source_ty:?} and ABI class {pcls:?}; concrete call-instantiation provenance is required"));
                        }
                        params_ok = false;
                        break;
                    }
                }
            }
            if params_ok {
                let output = core_output_for_actual_call(pod, callee_fn, uf)?;
                let newly_visiting = visiting.insert(gid_name.to_string());
                let inline_res = lower_core_val_ext(
                    g,
                    &callee_fn.body,
                    &sub_env,
                    cond,
                    dma,
                    prim_bodies,
                    all_fns,
                    llvm_sigs,
                    inlinable_callees,
                    PodContext { proof_owner: Some(&callee_fn.id), joins: None, output, ..pod },
                    visiting,
                    word_bits,
                    uf,
                    allow_uf,
                );
                if newly_visiting { visiting.remove(gid_name); }
                let inlined = match inline_res {
                    Ok(inlined) => Some(inlined),
                    Err(reason) if !allow_uf || uf.physical.enabled => return Err(format!(
                        "in `{gid_name}` [activation output {:?}; caller output {:?}; actual caller/result {:?}]: {reason}",
                        output.map(|context| (&context.owner.id, context.ty)),
                        pod.output.map(|context| (&context.owner.id, context.ty)),
                        pod.invocation.map(|call| (&call.caller.id,
                            crate::codegen::emitted_call_result(call.caller, call.site))))),
                    Err(_) => None,
                };
                if let Some(inlined) = inlined {
                    return match inlined {
                        CoreVal::Scalar(sn) => {
                            let rty = callee_fn
                                .repr
                                .result
                                .as_ref()
                                .and_then(class_to_sem_ty)
                                .unwrap_or(SemTy::Bv(64));
                            Ok(CoreVal::Scalar(coerce_bv(g, sn, rty)?))
                        }
                        other => Ok(other),
                    };
                }
            }
        }
        if allow_uf && arg_vals.iter().all(|v| matches!(v, CoreVal::Scalar(_))) {
            let arg_nodes: Vec<NodeId> = arg_vals.iter().map(|v| v.as_scalar().unwrap()).collect();
            let rty = callee_fn
                .repr
                .result
                .as_ref()
                .and_then(class_to_sem_ty)
                .unwrap_or(SemTy::Bv(64));
            return Ok(CoreVal::Scalar(record_uf_with_llvm_sig(
                g, uf, gid_name, &arg_nodes, rty, llvm_sigs,
            )?));
        }
        return Err(format!("callee `{gid_name}` could not be inlined in Core TV"));
    }

    if allow_uf && arg_vals.iter().all(|v| matches!(v, CoreVal::Scalar(_))) {
        let arg_nodes: Vec<NodeId> = arg_vals.iter().map(|v| v.as_scalar().unwrap()).collect();
        if gid_name.starts_with("prim/atomic.")
            || gid_name.starts_with("prim/memory.")
            || gid_name.starts_with("prim/os.")
            || gid_name.starts_with("prim/io.")
            || gid_name.starts_with("prim/time.")
        {
            Err(format!("impure primitive `{gid_name}` is outside pure scalar Core TV"))
        } else {
            Ok(CoreVal::Scalar(record_uf_with_llvm_sig(
                g,
                uf,
                gid_name,
                &arg_nodes,
                SemTy::Bv(64),
                llvm_sigs,
            )?))
        }
    } else {
        Err(format!("callee `{gid_name}` is not a modeled pure scalar op in Core TV"))
    }
}

/// Fiber-local control shares the actual evaluator. Only the explicitly
/// selected root contract or an authenticated fresh fiber supplies idle.
#[derive(Clone, Copy, Debug)]
struct CoreEffectControl {
    yielding: NodeId,
}

fn core_effect_control(g: &mut SemGraph, uf: &mut UfRegistry) -> Result<CoreEffectControl, String> {
    if let Some(state) = uf.effect_control { return Ok(state); }
    let actor = if let Some(index) = uf.physical.active_task {
        uf.physical.tasks.get(index).ok_or("effect control has a foreign task activation")?;
        u64::try_from(index).ok().and_then(|index| index.checked_add(1))
            .ok_or("effect-control actor identity is not representable")?
    } else { 0 };
    let actor = g.bv_const(64, u128::from(actor));
    let yielding = uf.record(g, "__native_effect_initial_yielding", &[actor], SemTy::Bool);
    let state = CoreEffectControl { yielding };
    uf.effect_control = Some(state);
    Ok(state)
}

fn require_normal_source_activation(g: &mut SemGraph, uf: &mut UfRegistry,
    reach: NodeId) -> Result<(), String> {
    if uf.activation_contract == CoreActivationContract::ExplicitNormalSourceCalls {
        let state = core_effect_control(g, uf)?;
        // An obligation, NOT an assumption or reset. Pending/unknown callers
        // cannot compose a conditional callee proof into a successful report.
        let fault = g.and(reach, state.yielding);
        uf.faults.push(fault);
    }
    Ok(())
}

fn lower_core_effect_control(g: &mut SemGraph, operation: crate::core::EvOp,
    class: Class, arguments: &[CoreVal], uf: &mut UfRegistry) -> Result<CoreVal, String> {
    use crate::core::EvOp;
    match operation {
        EvOp::IsYielding => {
            // The checked effect lowering inserts Int(0), as specified by
            // EvOp::arity. The canonical emitter consumes no runtime operand;
            // it does not license ignoring an arbitrary Core argument here.
            if arguments.len() != operation.arity() || class != Class::Raw
                || !matches!(arguments, [CoreVal::Scalar(dummy)] if matches!(g.op(*dummy),
                    super::sem::SemOp::BvConst { width: 64, bits: 0 })) {
                return Err("actual IsYielding requires its single canonical Core Unit/0 operand".into());
            }
            let state = core_effect_control(g, uf)?;
            uf.effect_control_observed = true;
            let one = g.bv_const(64, 1);
            let zero = g.bv_const(64, 0);
            Ok(CoreVal::Scalar(g.ite(state.yielding, one, zero)))
        }
        _ => Err(format!("actual native effect operation {operation:?} has no closed control transition")),
    }
}

fn lower_core_primop(g: &mut SemGraph, op: PrimOp, args: &[NodeId], word_bits: u16) -> Result<NodeId, String> {
    match op {
        PrimOp::Conv { from, to, mode: crate::core::ConvMode::Wrapping } => {
            if from.is_float() || to.is_float() || args.len() != 1
                || !matches!(g.ty(args[0]), SemTy::Bv(_)) {
                return Err("wrapping integer conversion requires its actual bitvector carrier".into());
            }
            let source_width = from.width_for(word_bits as u32) as u16;
            let target_width = to.width_for(word_bits as u32) as u16;
            let source = coerce_bv(g, args[0], SemTy::Bv(source_width))?;
            let result = if target_width < source_width {
                g.bv_trunc(source, target_width)
            } else if target_width > source_width {
                if from.is_signed() { g.bv_sext(source, target_width) }
                else { g.bv_zext(source, target_width) }
            } else { source };
            Ok(slot_word(g, result, to.is_signed()))
        }
        PrimOp::Rotate { ty, right } => {
            if ty.is_float() || args.len() != 2
                || args.iter().any(|node| !matches!(g.ty(*node), SemTy::Bv(_))) {
                return Err("integer rotation requires its actual bitvector carriers".into());
            }
            let width = ty.width_for(word_bits as u32) as u16;
            let value = coerce_bv(g, args[0], SemTy::Bv(width))?;
            let count = coerce_bv(g, args[1], SemTy::Bv(width))?;
            let mask = g.bv_const(width, (width - 1) as u128);
            let count = g.bv_and(count, mask);
            let zero = g.bv_const(width, 0);
            let negative = g.bv_sub(zero, count);
            let complement = g.bv_and(negative, mask);
            let (primary, secondary) = if right {
                (g.bv_lshr(value, count), g.bv_shl(value, complement))
            } else {
                (g.bv_shl(value, count), g.bv_lshr(value, complement))
            };
            let result = g.bv_or(primary, secondary);
            Ok(slot_word(g, result, ty.is_signed()))
        }
        PrimOp::Arith { ty, op: aop, mode: crate::core::ArithMode::Wrapping } => {
            if ty.is_float() {
                return Err("floating arithmetic cannot use the bitvector scalar model".to_owned());
            }
            let w = ty.width_for(word_bits as u32) as u16;
            let a = coerce_bv(g, args[0], SemTy::Bv(w))?;
            let b = coerce_bv(g, args[1], SemTy::Bv(w))?;
            let r = match aop {
                crate::core::ArithOp::Add => g.bv_add(a, b),
                crate::core::ArithOp::Sub => g.bv_sub(a, b),
                crate::core::ArithOp::Mul => g.bv_mul(a, b),
            };
            Ok(slot_word(g, r, ty.is_signed()))
        }
        PrimOp::Bit { ty, op: bop } => {
            if ty.is_float() {
                return Err("floating values cannot use bitvector logical operations".to_owned());
            }
            let w = ty.width_for(word_bits as u32) as u16;
            let a = coerce_bv(g, args[0], SemTy::Bv(w))?;
            let b = coerce_bv(g, args[1], SemTy::Bv(w))?;
            let r = match bop {
                BitOp::And => g.bv_and(a, b),
                BitOp::Or => g.bv_or(a, b),
                BitOp::Xor => g.bv_xor(a, b),
            };
            Ok(slot_word(g, r, ty.is_signed()))
        }
        PrimOp::Cmp { ty, op: cop } => {
            if ty.is_float() {
                return Err("floating comparisons cannot use bitvector ordering".to_owned());
            }
            let w = ty.width_for(word_bits as u32) as u16;
            let a = coerce_bv(g, args[0], SemTy::Bv(w))?;
            let b = coerce_bv(g, args[1], SemTy::Bv(w))?;
            let signed = ty.is_signed();
            let c = match cop {
                CmpOp::Eq => g.bv_eq(a, b),
                CmpOp::Ne => { let e = g.bv_eq(a, b); g.not(e) }
                CmpOp::Lt => if signed { g.bv_slt(a, b) } else { g.bv_ult(a, b) },
                CmpOp::Le => if signed { g.bv_sle(a, b) } else { g.bv_ule(a, b) },
                CmpOp::Gt => if signed { g.bv_slt(b, a) } else { g.bv_ult(b, a) },
                CmpOp::Ge => if signed { g.bv_sle(b, a) } else { g.bv_ule(b, a) },
            };
            coerce_bv(g, c, SemTy::Bv(64))
        }
        PrimOp::EqBool => {
            let a = coerce_bv(g, args[0], SemTy::Bool)?;
            let b = coerce_bv(g, args[1], SemTy::Bool)?;
            let c = g.iff(a, b);
            coerce_bv(g, c, SemTy::Bv(64))
        }
        PrimOp::NeBool => {
            let a = coerce_bv(g, args[0], SemTy::Bool)?;
            let b = coerce_bv(g, args[1], SemTy::Bool)?;
            let c = g.xor(a, b);
            coerce_bv(g, c, SemTy::Bv(64))
        }
        other => Err(format!("unsupported PrimOp `{other:?}` in Core TV")),
    }
}

fn lower_named_scalar_global(
    g: &mut SemGraph,
    name: &str,
    args: &[NodeId],
    word_bits: u16,
) -> Result<NodeId, String> {
    let base = name.rsplit('.').next().unwrap_or(name);
    let parse_w = |suf: &str| -> Option<(u16, bool)> {
        match suf {
            "i8" => Some((8, true)),
            "i16" => Some((16, true)),
            "i32" => Some((32, true)),
            "i64" => Some((64, true)),
            "i128" => Some((128, true)),
            "u8" => Some((8, false)),
            "u16" => Some((16, false)),
            "u32" => Some((32, false)),
            "u64" => Some((64, false)),
            "u128" => Some((128, false)),
            "usize" => Some((word_bits, false)),
            "isize" => Some((word_bits, true)),
            _ => None,
        }
    };
    if args.len() == 2 {
        for (prefix, kind) in [
            ("wrapping-add-", "add"),
            ("wrapping-sub-", "sub"),
            ("wrapping-mul-", "mul"),
            ("bit-and-", "and"),
            ("bit-or-", "or"),
            ("bit-xor-", "xor"),
            ("eq-", "eq"),
            ("ne-", "ne"),
            ("lt-", "lt"),
            ("le-", "le"),
            ("gt-", "gt"),
            ("ge-", "ge"),
        ] {
            if let Some(suf) = base.strip_prefix(prefix) {
                if let Some((w, signed)) = parse_w(suf) {
                    let a = coerce_bv(g, args[0], SemTy::Bv(w))?;
                    let b = coerce_bv(g, args[1], SemTy::Bv(w))?;
                    let r = match kind {
                        "add" => g.bv_add(a, b),
                        "sub" => g.bv_sub(a, b),
                        "mul" => g.bv_mul(a, b),
                        "and" => g.bv_and(a, b),
                        "or" => g.bv_or(a, b),
                        "xor" => g.bv_xor(a, b),
                        "eq" => g.bv_eq(a, b),
                        "ne" => { let e = g.bv_eq(a, b); g.not(e) }
                        "lt" => if signed { g.bv_slt(a, b) } else { g.bv_ult(a, b) },
                        "le" => if signed { g.bv_sle(a, b) } else { g.bv_ule(a, b) },
                        "gt" => if signed { g.bv_slt(b, a) } else { g.bv_ult(b, a) },
                        "ge" => if signed { g.bv_sle(b, a) } else { g.bv_ule(b, a) },
                        _ => unreachable!(),
                    };
                    return match g.ty(r) {
                        SemTy::Bool => coerce_bv(g, r, SemTy::Bv(64)),
                        _ => Ok(slot_word(g, r, signed)),
                    };
                }
            }
        }
    }
    Err(format!("callee `{name}` is not a modeled pure scalar op in Core TV"))
}

/// Build an `Obligation` proving `SemGraph(Core_before) == SemGraph(Core_after)`
/// (validating an optimizer pass such as `simplify::simplify`).
pub fn build_core_transform_obligation(
    before: &FnDef,
    after: &FnDef,
    prim_bodies: &PrimBodies,
    stage: &str,
) -> Result<Obligation, String> {
    build_core_transform_obligation_for_word_bits(before, after, prim_bodies, stage, 64)
}

/// Target-width-aware version of [`build_core_transform_obligation`].
pub fn build_core_transform_obligation_for_word_bits(
    before: &FnDef,
    after: &FnDef,
    prim_bodies: &PrimBodies,
    stage: &str,
    word_bits: u16,
) -> Result<Obligation, String> {
    let pa = lower_core_fn_for_word_bits(before, prim_bodies, word_bits)?;
    let pb = lower_core_fn_for_word_bits(after, prim_bodies, word_bits)?;
    let (va, _) = pa.result.as_scalar().ok_or("non-scalar before")?;
    let (vb, _) = pb.result.as_scalar().ok_or("non-scalar after")?;

    let mut g = pa.graph.clone();
    let pnodes: Vec<NodeId> = pa.params.iter().map(|(_, n)| *n).collect();
    let map_b = g.import_graph(&pb.graph, &pnodes);
    let vb_m = map_b[vb.0 as usize];
    let goal = g.bv_eq(va, vb_m);
    let sem_params: Vec<SemParam> = pa.params.into_iter().map(|(p, _)| p).collect();
    Ok(Obligation::new(
        format!("{}::tv({stage})", before.id.0),
        CORE_TV_SEMANTICS_ID,
        ObligationKind::TranslationVal {
            fn_name: before.id.0.to_string(),
            stage: stage.to_string(),
        },
        sem_params,
        g,
        goal,
    ))
}

/// Extract one `define ... @"<unit>"(...) { ... }` function body from emitted LLVM IR,
/// recursively inline direct calls to other scalar `define`s in the same module (e.g.
/// prim wrappers and `.llvm` bodies), and perform exact acyclic SSA `mem2reg` over
/// non-escaping local `alloca` slots so `llvm-sem@21.1` can formally verify the real
/// codegen output without weakening its pure-SSA soundness boundary.
pub fn extract_emitted_llvm_fn(ir: &str, unit_name: &str) -> Option<(Vec<SemParam>, SemTy, String)> {
    let (params, ret_ty, raw_lines) = extract_raw_llvm_fn(ir, unit_name)?;
    let mut counter = 0usize;
    let inlined = inline_direct_calls(ir, raw_lines, &mut counter, 0).ok()?;
    let ssa_lines = acyclic_mem2reg(inlined).ok()?;
    Some((params, ret_ty, ssa_lines.join("\n")))
}

fn find_matching_rparen(s: &str, lparen: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, ch) in s[lparen..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(lparen + idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_raw_llvm_body(ir: &str, unit_name: &str) -> Option<(Vec<String>, String, Vec<String>)> {
    let needle = format!("@\"{unit_name}\"(");
    let mut lines = ir.lines();
    let header = lines.find(|l| l.starts_with("define ") && l.contains(&needle))?;
    let at_pos = header.find(&needle)?;
    let lparen = at_pos + needle.len() - 1;
    let rparen = find_matching_rparen(header, lparen)?;
    let ret_section = header["define ".len()..at_pos].trim().to_string();
    let raw_params = split_top_level_commas(&header[lparen + 1..rparen]);
    let mut body = Vec::new();
    for raw in lines {
        let line = raw.trim();
        if line == "}" { break; }
        if line.is_empty() || line.starts_with(';') { continue; }
        let line = line.split(", !prof").next()?;
        body.push(line.to_string());
    }
    Some((raw_params, ret_section, body))
}

fn extract_raw_llvm_fn(ir: &str, unit_name: &str) -> Option<(Vec<SemParam>, SemTy, Vec<String>)> {
    let (raw_params, ret_section, body) = extract_raw_llvm_body(ir, unit_name)?;
    let names = raw_params.iter().enumerate()
        .map(|(index, item)| Some((item.split_whitespace().last()?.to_string(), format!("%{index}"))))
        .collect::<Option<HashMap<_, _>>>()?;
    let body = body.iter().map(|line| rename_llvm_locals(line, &names)).collect();
    let ret_ty = ret_section.split_whitespace().rev().find_map(parse_llvm_scalar_ty)?;
    let params = raw_params.iter().enumerate().map(|(index, item)| {
        Some(SemParam {
            index, name: format!("p{index}"),
            ty: item.split_whitespace().find_map(parse_llvm_scalar_ty)?,
            signed: true,
        })
    }).collect::<Option<Vec<_>>>()?;
    Some((params, ret_ty, body))
}

// Simultaneous token substitution avoids capturing caller arguments which happen
// to share a callee's local name. Quoted global symbols are not local operands.
fn rename_llvm_locals(text: &str, names: &HashMap<String, String>) -> String {
    if names.is_empty() { return text.to_string(); }
    if let Some(label) = text.strip_suffix(':') {
        if let Some(mapped) = names.get(&format!("%{label}")) {
            return format!("{}:", mapped.trim_start_matches('%'));
        }
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut start = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                i += if bytes[i] == b'\\' { 3.min(bytes.len() - i) } else { 1 };
            }
            i += usize::from(i < bytes.len());
        } else if bytes[i] == b'%' {
            let token = i;
            i += 1;
            if bytes.get(i) == Some(&b'"') {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 3.min(bytes.len() - i) } else { 1 };
                }
                i += usize::from(i < bytes.len());
            } else {
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric()
                    || matches!(bytes[i], b'_' | b'.' | b'$' | b'-')) { i += 1; }
            }
            if let Some(mapped) = names.get(&text[token..i]) {
                out.push_str(&text[start..token]);
                out.push_str(mapped);
                start = i;
            }
        } else { i += 1; }
    }
    out.push_str(&text[start..]);
    out
}

/// Inline straight-line (or trivial linear-chain) direct calls `%dst = call <ty> @"<callee>"(<args...>)`
/// whose definition is present in the same emitted LLVM IR module.
#[crate::grows_stack]
fn inline_direct_calls(
    ir: &str,
    lines: Vec<String>,
    counter: &mut usize,
    depth: usize,
) -> Result<Vec<String>, String> {
    if depth > 32 { return Err("call inlining depth exceeded in TV".to_string()); }
    let mut out = Vec::with_capacity(lines.len());
    let mut aliases = HashMap::new();
    let mut redirected_edges = HashMap::new();
    let mut source_block = "entry".to_string();
    for raw in lines {
        let line = rename_llvm_locals(&raw, &aliases);
        if let Some(label) = line.strip_suffix(':') { source_block = label.to_string(); }
        let Some((dst, ret_ty, callee, args)) = parse_direct_quoted_call(&line) else {
            out.push(line); continue;
        };
        if dma_load_width(&callee).is_some() || dma_store_width(&callee).is_some() {
            out.push(line); continue;
        }
        let Some((params, callee_ret, body)) = extract_raw_llvm_body(ir, &callee) else {
            out.push(line); continue;
        };
        if params.len() != args.len() || !callee_ret.ends_with(&ret_ty) {
            return Err(format!("call ABI mismatch while inlining `{callee}`"));
        }
        let body = flatten_trivial_linear_cfg(inline_direct_calls(ir, body, counter, depth + 1)?);
        let id = *counter;
        *counter += 1;
        let mut names: HashMap<_, _> = params.iter().zip(args)
            .map(|(param, value)| (param.split_whitespace().last().unwrap().to_string(), value)).collect();
        for (index, inst) in body.iter().enumerate() {
            if let Some(label) = inst.strip_suffix(':') {
                names.insert(format!("%{label}"), format!("%tv.in{id}.b{index}"));
            } else if let Some((local, _)) = inst.split_once(" = ") {
                names.insert(local.to_string(), format!("%tv.in{id}.v{index}"));
            }
        }
        let body: Vec<_> = body.iter().map(|line| rename_llvm_locals(line, &names)).collect();
        let has_cfg = body.iter().any(|line| line.ends_with(':') || line.starts_with("br ")
            || line.starts_with("switch ") || line.contains(" = phi "));
        if !has_cfg {
            let mut returned = false;
            for inst in body {
                if let Some(value) = inst.strip_prefix("ret ") {
                    if returned { return Err("multiple returns in a straight-line callee".to_string()); }
                    returned = true;
                    if let Some(dst) = &dst {
                        aliases.insert(dst.clone(), value.split_whitespace().last()
                            .ok_or("missing callee return operand")?.to_string());
                    }
                } else { out.push(inst); }
            }
            if !returned { return Err(format!("callee `{callee}` has no return")); }
            continue;
        }
        let entry = body.first().and_then(|line| line.strip_suffix(':'))
            .map(str::to_string).unwrap_or_else(|| format!("tv.in{id}.entry"));
        let continuation = format!("tv.in{id}.continue");
        out.push(format!("br label %{entry}"));
        if !body.first().is_some_and(|line| line.ends_with(':')) {
            out.push(format!("{entry}:"));
        }
        let mut block = entry;
        let mut returns = Vec::new();
        for inst in body {
            if let Some(label) = inst.strip_suffix(':') {
                block = label.to_string();
                out.push(inst);
            } else if let Some(value) = inst.strip_prefix("ret ") {
                if dst.is_some() {
                    let value = value.split_whitespace().last().ok_or("missing callee return operand")?;
                    returns.push(format!("[ {value}, %{block} ]"));
                }
                out.push(format!("br label %{continuation}"));
            } else { out.push(inst); }
        }
        out.push(format!("{continuation}:"));
        if let Some(dst) = dst {
            if returns.is_empty() { return Err(format!("callee `{callee}` has no returning path")); }
            out.push(format!("{dst} = phi {ret_ty} {}", returns.join(", ")));
        }
        redirected_edges.insert(format!("%{source_block}"), format!("%{continuation}"));
    }
    for line in &mut out {
        if line.contains(" = phi ") { *line = rename_llvm_locals(line, &redirected_edges); }
    }
    Ok(out)
}

/// Flatten a trivial linear basic-block chain (`entry: ...; br label %bb0; bb0: ...; ret ...`)
/// with no conditional branches or phis into a single basic block for clean inlining.
fn flatten_trivial_linear_cfg(lines: Vec<String>) -> Vec<String> {
    if lines.iter().any(|l| {
        let t = l.trim();
        t.starts_with("br i1 ") || t.starts_with("switch ") || t.contains("= phi ")
    }) {
        return lines;
    }
    // Check that every `br label %X` immediately precedes `X:`
    let mut out = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim();
        if let Some(target) = t.strip_prefix("br label %") {
            if let Some(next) = lines.get(i + 1) {
                if next.trim().strip_suffix(':') == Some(target.trim()) {
                    i += 2;
                    continue;
                }
            }
            return lines;
        }
        if t.ends_with(':') && out.is_empty() {
            i += 1;
            continue;
        }
        out.push(lines[i].clone());
        i += 1;
    }
    out
}

fn parse_direct_quoted_call(line: &str) -> Option<(Option<String>, String, String, Vec<String>)> {
    let (dst, rhs) = match line.split_once('=') {
        Some((lhs, rhs)) if lhs.trim().starts_with('%') => (Some(lhs.trim().to_string()), rhs.trim()),
        None => (None, line.trim()),
        _ => return None,
    };
    let rhs = rhs.strip_prefix("musttail ").or_else(|| rhs.strip_prefix("notail "))
        .or_else(|| rhs.strip_prefix("tail ")).unwrap_or(rhs).strip_prefix("call ")?;
    let at_q = rhs.find("@\"")?;
    let ret_section = rhs[..at_q].trim();
    let ret_ty = if let Some(start) = ret_section.find('{') {
        ret_section[start..].to_string()
    } else { ret_section.split_whitespace().last()?.to_string() };
    let after_q = &rhs[at_q + 2..];
    let end_q = after_q.find('"')?;
    let callee = after_q[..end_q].to_string();
    let rest = &after_q[end_q + 1..];
    let lparen = rest.find('(')?;
    let rparen = find_matching_rparen(rest, lparen)?;
    let args = split_top_level_commas(&rest[lparen + 1..rparen]).iter()
        .map(|item| item.split_whitespace().last().map(str::to_string))
        .collect::<Option<Vec<_>>>()?;
    Some((dst, ret_ty, callee, args))
}

/// Layout of a local stack `alloca` slot (scalar, `FixedArray` `[N x T]`, or
/// `#[repr(C)]` / `#[repr(value)]` struct `{ T0, T1, ... }`).
#[derive(Clone, Debug)]
struct StackSlotLayout {
    total_bytes: i64,
    /// Map from constant byte offset -> LLVM scalar type string (e.g. `"i64"`).
    cells: HashMap<i64, String>,
    /// Element stride for `[N x T]` arrays, or struct field offsets for `{ T0, T1, ... }`.
    array_elem: Option<(String, i64, i64)>,
    struct_fields: Vec<(i64, String)>,
}

fn llvm_scalar_size_bytes(ty: &str) -> Option<i64> {
    match ty.trim() {
        "i1" | "i8" => Some(1),
        "i16" => Some(2),
        "i32" | "float" => Some(4),
        "i64" | "double" | "ptr" => Some(8),
        "i128" => Some(16),
        _ => None,
    }
}

fn parse_alloca_layout(rhs_after_alloca: &str) -> Option<StackSlotLayout> {
    let trimmed = rhs_after_alloca.trim();
    // 1. Struct: `alloca { i64, i32, i32 }[, align ...]`
    if let Some(after_lb) = trimmed.strip_prefix('{') {
        let rb = after_lb.find('}')?;
        let inner = &after_lb[..rb];
        let mut offset: i64 = 0;
        let mut cells = HashMap::new();
        let mut struct_fields = Vec::new();
        for part in inner.split(',') {
            let fty = part.trim();
            if fty.is_empty() {
                continue;
            }
            let sz = llvm_scalar_size_bytes(fty)?;
            // Natural C alignment (up to 16 bytes)
            let align = sz.min(16);
            if align > 1 {
                offset = (offset + align - 1) / align * align;
            }
            cells.insert(offset, fty.to_string());
            struct_fields.push((offset, fty.to_string()));
            offset += sz;
        }
        return Some(StackSlotLayout {
            total_bytes: offset.max(1),
            cells,
            array_elem: None,
            struct_fields,
        });
    }
    // 2. FixedArray: `alloca [N x i64][, align ...]`
    if let Some(after_lb) = trimmed.strip_prefix('[') {
        let rb = after_lb.find(']')?;
        let inner = &after_lb[..rb];
        let (cnt_str, ety_str) = inner.split_once(" x ")?;
        let count: i64 = cnt_str.trim().parse().ok()?;
        let ety = ety_str.trim();
        let esz = llvm_scalar_size_bytes(ety)?;
        if !(0..=1024).contains(&count) {
            return None;
        }
        let mut cells = HashMap::new();
        for i in 0..count {
            cells.insert(i * esz, ety.to_string());
        }
        return Some(StackSlotLayout {
            total_bytes: (count * esz).max(1),
            cells,
            array_elem: Some((ety.to_string(), esz, count)),
            struct_fields: Vec::new(),
        });
    }
    // 3. Scalar: `alloca i64[, align ...]`
    let ty = trimmed
        .split(|c: char| c.is_whitespace() || c == ',')
        .next()
        .unwrap_or("");
    let sz = llvm_scalar_size_bytes(ty)?;
    if parse_llvm_scalar_ty(ty).is_none() {
        return None;
    }
    let mut cells = HashMap::new();
    cells.insert(0, ty.to_string());
    Some(StackSlotLayout {
        total_bytes: sz,
        cells,
        array_elem: None,
        struct_fields: Vec::new(),
    })
}

/// Resolve `%dst = getelementptr [inbounds] <ty>, ptr %base, <iW idx0>[, <iW idx1>, ...]`
/// into `(base_slot, byte_offset)` when all indices are compile-time constants.
fn parse_const_gep(
    rhs: &str,
    slot_layouts: &HashMap<String, StackSlotLayout>,
    ptr_map: &HashMap<String, (String, i64)>,
) -> Option<Result<(String, i64), String>> {
    let rest = rhs.strip_prefix("getelementptr ")?.trim();
    let rest = rest.strip_prefix("inbounds ").unwrap_or(rest).trim();
    // Split `<ty>, ptr %base, idx0, ...` respecting `{ ... }` and `[ ... ]`.
    let parts = split_top_level_commas(rest);
    if parts.len() < 3 {
        return None;
    }
    let gep_ty = parts[0].trim();
    let ptr_part = parts[1].trim().strip_prefix("ptr ")?.trim();
    let (base_slot, base_off) = ptr_map.get(ptr_part)?.clone();
    let layout = slot_layouts.get(&base_slot)?;

    let mut idxs = Vec::new();
    for p in &parts[2..] {
        let toks: Vec<&str> = p.split_whitespace().collect();
        if toks.len() < 2 {
            return None;
        }
        let iv: i64 = toks[1].parse().ok()?;
        idxs.push(iv);
    }

    let delta: i64 = if gep_ty.starts_with('{') {
        let g_layout = parse_alloca_layout(gep_ty)?;
        let outer = idxs[0] * g_layout.total_bytes;
        if idxs.len() >= 2 {
            let fidx = idxs[1];
            if fidx < 0 || (fidx as usize) >= g_layout.struct_fields.len() {
                return Some(Err(format!(
                    "out-of-bounds struct GEP field index {fidx} on `{base_slot}`"
                )));
            }
            outer + g_layout.struct_fields[fidx as usize].0
        } else {
            outer
        }
    } else if gep_ty.starts_with('[') {
        let g_layout = parse_alloca_layout(gep_ty)?;
        let outer = idxs[0] * g_layout.total_bytes;
        if idxs.len() >= 2 {
            let (_, esz, cnt) = g_layout.array_elem?;
            let eidx = idxs[1];
            if eidx < 0 || eidx >= cnt {
                return Some(Err(format!(
                    "out-of-bounds FixedArray GEP index {eidx} (len {cnt}) on `{base_slot}`"
                )));
            }
            outer + eidx * esz
        } else {
            outer
        }
    } else {
        let esz = llvm_scalar_size_bytes(gep_ty)?;
        idxs[0] * esz
    };

    let new_off = base_off + delta;
    if new_off < 0 || new_off >= layout.total_bytes {
        return Some(Err(format!(
            "out-of-bounds stack GEP offset {new_off} on `{base_slot}` (size {} bytes)",
            layout.total_bytes
        )));
    }
    Some(Ok((base_slot, new_off)))
}

fn split_top_level_commas(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    for ch in s.chars() {
        match ch {
            '{' | '[' | '(' | '<' => {
                depth += 1;
                cur.push(ch);
            }
            '}' | ']' | ')' | '>' => {
                depth -= 1;
                cur.push(ch);
            }
            ',' if depth == 0 => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// Exact acyclic SSA promotion & symbolic stack memory forwarding (`mem2reg`) over
/// non-escaping local `alloca` slots (scalars, `FixedArray` `[N x T]`, and
/// `#[repr(C)]`/`#[repr(value)]` structs `{ T0, T1, ... }`), with constant GEP
/// offset resolution and bounds/alignment well-definedness checks.
fn acyclic_mem2reg(lines: Vec<String>) -> Result<Vec<String>, String> {
    #[derive(Clone)]
    struct Block {
        label: String,
        lines: Vec<String>,
    }

    let mut blocks: Vec<Block> = Vec::new();
    let mut cur_label = "entry".to_string();
    let mut cur_lines: Vec<String> = Vec::new();
    let mut saw_label = false;

    for l in lines {
        let t = l.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(lbl) = t.strip_suffix(':') {
            let lbl = lbl.trim();
            if !lbl.is_empty() && !lbl.contains(char::is_whitespace) {
                if saw_label || !cur_lines.is_empty() {
                    blocks.push(Block {
                        label: cur_label,
                        lines: std::mem::take(&mut cur_lines),
                    });
                }
                cur_label = lbl.to_string();
                saw_label = true;
                continue;
            }
        }
        cur_lines.push(t.to_string());
    }
    blocks.push(Block {
        label: cur_label,
        lines: cur_lines,
    });

    // Identify local scalar/array/struct allocas and build their byte-offset cell tables.
    let mut slot_layouts: HashMap<String, StackSlotLayout> = HashMap::new();
    let mut cell_tys: HashMap<(String, i64), String> = HashMap::new();
    for b in &blocks {
        for l in &b.lines {
            if let Some((lhs, rhs)) = l.split_once('=') {
                let reg = lhs.trim();
                let rhs = rhs.trim();
                if let Some(rest) = rhs.strip_prefix("alloca ") {
                    if let Some(layout) = parse_alloca_layout(rest) {
                        for (&off, ty) in &layout.cells {
                            cell_tys.insert((reg.to_string(), off), ty.clone());
                        }
                        slot_layouts.insert(reg.to_string(), layout);
                    }
                }
            }
        }
    }
    if slot_layouts.is_empty() {
        let mut flat = Vec::new();
        for (i, b) in blocks.iter().enumerate() {
            if blocks.len() > 1 || i > 0 {
                flat.push(format!("{}:", b.label));
            }
            flat.extend(b.lines.iter().cloned());
        }
        return Ok(flat);
    }

    // Build label -> block index map and successor edges, then compute topological order.
    let label_to_idx: HashMap<String, usize> = blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (b.label.clone(), i))
        .collect();
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); blocks.len()];
    let mut succs: Vec<Vec<usize>> = vec![Vec::new(); blocks.len()];
    for (bi, b) in blocks.iter().enumerate() {
        if let Some(term) = b.lines.last() {
            for target in parse_branch_targets(term) {
                if let Some(&ti) = label_to_idx.get(&target) {
                    succs[bi].push(ti);
                    preds[ti].push(bi);
                }
            }
        }
    }
    // Kahn's topological sort (also verifies acyclicity!).
    let mut indeg: Vec<usize> = preds.iter().map(|p| p.len()).collect();
    let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    for (i, &d) in indeg.iter().enumerate() {
        if d == 0 {
            queue.push_back(i);
        }
    }
    let mut topo = Vec::with_capacity(blocks.len());
    while let Some(u) = queue.pop_front() {
        topo.push(u);
        for &v in &succs[u] {
            indeg[v] -= 1;
            if indeg[v] == 0 {
                queue.push_back(v);
            }
        }
    }
    if topo.len() != blocks.len() {
        return Err("cyclic CFG encountered during TV mem2reg".to_string());
    }

    // Walk blocks in topological order, promoting stack cells `(slot, offset)` to SSA / phi.
    let mut ptr_map: HashMap<String, (String, i64)> = HashMap::new();
    for sname in slot_layouts.keys() {
        ptr_map.insert(sname.clone(), (sname.clone(), 0));
    }
    let mut out_slots: Vec<HashMap<(String, i64), String>> = vec![HashMap::new(); blocks.len()];
    let mut emitted_blocks: Vec<(String, Vec<String>)> = vec![(String::new(), Vec::new()); blocks.len()];
    let mut aliases: Vec<(String, String)> = Vec::new();
    let mut phi_counter = 0usize;

    for &bi in &topo {
        let b = &blocks[bi];
        let mut cur_slots: HashMap<(String, i64), String> = HashMap::new();
        let mut new_lines: Vec<String> = Vec::new();

        if preds[bi].len() == 1 {
            cur_slots = out_slots[preds[bi][0]].clone();
        } else if preds[bi].len() > 1 {
            let mut keys: Vec<(String, i64)> = cell_tys.keys().cloned().collect();
            keys.sort();
            for key in keys {
                let mut incoming: Vec<(String, String)> = Vec::new();
                for &pi in &preds[bi] {
                    if let Some(val) = out_slots[pi].get(&key) {
                        incoming.push((val.clone(), blocks[pi].label.clone()));
                    }
                }
                if incoming.len() == preds[bi].len() {
                    let first_val = &incoming[0].0;
                    if incoming.iter().all(|(v, _)| v == first_val) {
                        cur_slots.insert(key, first_val.clone());
                    } else {
                        let ty = &cell_tys[&key];
                        let phi_reg = format!("%m2r_{phi_counter}");
                        phi_counter += 1;
                        let pairs: Vec<String> = incoming
                            .iter()
                            .map(|(v, lbl)| format!("[ {v}, %{lbl} ]"))
                            .collect();
                        new_lines.push(format!("{phi_reg} = phi {ty} {}", pairs.join(", ")));
                        cur_slots.insert(key, phi_reg);
                    }
                }
            }
        }

        for raw_l in &b.lines {
            let mut l = raw_l.clone();
            for (from, to) in &aliases {
                l = replace_llvm_reg(&l, from, to);
            }
            if let Some((lhs, rhs)) = l.split_once('=') {
                let reg = lhs.trim();
                let rhs_t = rhs.trim();
                if rhs_t.starts_with("alloca ") && slot_layouts.contains_key(reg) {
                    continue;
                }
                if rhs_t.starts_with("getelementptr ") {
                    if let Some(gep_res) = parse_const_gep(rhs_t, &slot_layouts, &ptr_map) {
                        let (base_slot, off) = gep_res?;
                        ptr_map.insert(reg.to_string(), (base_slot, off));
                        continue;
                    }
                }
                if let Some((load_ty, ptr_reg, align_opt)) = parse_load_inst(rhs_t) {
                    if let Some((base_slot, off)) = ptr_map.get(&ptr_reg).cloned() {
                        let layout = &slot_layouts[&base_slot];
                        if load_ty == "{ i64, i64 }" {
                            // Pack bytes [off..off+8) and [off+8..off+16) from sub-field cells into `{ i64, i64 }`.
                            let mut build_word = |word_base: i64| -> String {
                                let mut acc: Option<String> = None;
                                let mut sub_keys: Vec<(i64, String)> = layout
                                    .cells
                                    .iter()
                                    .filter(|&(&coff, _)| coff >= word_base && coff < word_base + 8)
                                    .map(|(&coff, cty)| (coff, cty.clone()))
                                    .collect();
                                sub_keys.sort_by_key(|(c, _)| *c);
                                for (coff, cty) in sub_keys {
                                    let cval = cur_slots
                                        .get(&(base_slot.clone(), coff))
                                        .cloned()
                                        .unwrap_or_else(|| "0".to_string());
                                    let bit_sh = (coff - word_base) * 8;
                                    let w64 = if cty == "i64" {
                                        cval
                                    } else {
                                        let r = format!("%m2r_z{phi_counter}");
                                        phi_counter += 1;
                                        new_lines.push(format!("{r} = zext {cty} {cval} to i64"));
                                        r
                                    };
                                    let shifted = if bit_sh == 0 {
                                        w64
                                    } else {
                                        let r = format!("%m2r_sh{phi_counter}");
                                        phi_counter += 1;
                                        new_lines.push(format!("{r} = shl i64 {w64}, {bit_sh}"));
                                        r
                                    };
                                    acc = Some(match acc {
                                        None => shifted,
                                        Some(prev) => {
                                            let r = format!("%m2r_or{phi_counter}");
                                            phi_counter += 1;
                                            new_lines.push(format!("{r} = or i64 {prev}, {shifted}"));
                                            r
                                        }
                                    });
                                }
                                acc.unwrap_or_else(|| "0".to_string())
                            };
                            let w0 = build_word(off);
                            let w1 = build_word(off + 8);
                            let p0 = format!("%m2r_p0_{phi_counter}");
                            phi_counter += 1;
                            new_lines.push(format!("{p0} = insertvalue {{ i64, i64 }} zeroinitializer, i64 {w0}, 0"));
                            new_lines.push(format!("{reg} = insertvalue {{ i64, i64 }} {p0}, i64 {w1}, 1"));
                            continue;
                        }
                        let sz = llvm_scalar_size_bytes(&load_ty).unwrap_or(8);
                        if off < 0 || off + sz > layout.total_bytes {
                            return Err(format!(
                                "out-of-bounds stack load at offset {off} (+{sz}) on `{base_slot}` (size {})",
                                layout.total_bytes
                            ));
                        }
                        if let Some(al) = align_opt {
                            if !al.is_power_of_two() || (off as usize) % al != 0 {
                                return Err(format!(
                                    "misaligned stack load align {al} at offset {off} on `{base_slot}`"
                                ));
                            }
                        }
                        let exact_cell_ty = layout.cells.get(&off).map(|s| s.as_str());
                        if exact_cell_ty == Some(load_ty.as_str()) {
                            if let Some(val) = cur_slots.get(&(base_slot.clone(), off)) {
                                aliases.push((reg.to_string(), val.clone()));
                                continue;
                            }
                        }
                        if sz > 1 && exact_cell_ty.is_some_and(|cty| cty != load_ty.as_str()) {
                            // Pack sub-fields / byte cells in [off..off+sz) into `load_ty` (little-endian).
                            let mut sub_keys: Vec<(i64, String)> = layout
                                .cells
                                .iter()
                                .filter(|&(&coff, _)| coff >= off && coff < off + sz)
                                .map(|(&coff, cty)| (coff, cty.clone()))
                                .collect();
                            sub_keys.sort_by_key(|(c, _)| *c);
                            if !sub_keys.is_empty() {
                                let mut acc: Option<String> = None;
                                for (coff, cty) in sub_keys {
                                    let cval = cur_slots
                                        .get(&(base_slot.clone(), coff))
                                        .cloned()
                                        .unwrap_or_else(|| "0".to_string());
                                    let bit_sh = (coff - off) * 8;
                                    let wid = if cty == load_ty {
                                        cval
                                    } else {
                                        let r = format!("%m2r_z{phi_counter}");
                                        phi_counter += 1;
                                        new_lines.push(format!("{r} = zext {cty} {cval} to {load_ty}"));
                                        r
                                    };
                                    let shifted = if bit_sh == 0 {
                                        wid
                                    } else {
                                        let r = format!("%m2r_sh{phi_counter}");
                                        phi_counter += 1;
                                        new_lines.push(format!("{r} = shl {load_ty} {wid}, {bit_sh}"));
                                        r
                                    };
                                    acc = Some(match acc {
                                        None => shifted,
                                        Some(prev) => {
                                            let r = format!("%m2r_or{phi_counter}");
                                            phi_counter += 1;
                                            new_lines.push(format!("{r} = or {load_ty} {prev}, {shifted}"));
                                            r
                                        }
                                    });
                                }
                                let final_v = acc.unwrap_or_else(|| "0".to_string());
                                aliases.push((reg.to_string(), final_v));
                                continue;
                            }
                        }
                        if let Some(val) = cur_slots.get(&(base_slot.clone(), off)) {
                            aliases.push((reg.to_string(), val.clone()));
                            continue;
                        }
                    }
                }
            }
            if let Some((store_ty, val, ptr_reg, align_opt)) = parse_store_inst(&l) {
                if let Some((base_slot, off)) = ptr_map.get(&ptr_reg).cloned() {
                    let layout = &slot_layouts[&base_slot];
                    if store_ty == "{ i64, i64 }" {
                        let w0 = format!("%m2r_e0_{phi_counter}");
                        let w1 = format!("%m2r_e1_{phi_counter}");
                        phi_counter += 1;
                        new_lines.push(format!("{w0} = extractvalue {{ i64, i64 }} {val}, 0"));
                        new_lines.push(format!("{w1} = extractvalue {{ i64, i64 }} {val}, 1"));
                        let mut sub_keys: Vec<(i64, String)> = layout
                            .cells
                            .iter()
                            .filter(|&(&coff, _)| coff >= off && coff < off + 16)
                            .map(|(&coff, cty)| (coff, cty.clone()))
                            .collect();
                        sub_keys.sort_by_key(|(c, _)| *c);
                        for (coff, cty) in sub_keys {
                            let (word_reg, word_base) = if coff < off + 8 { (&w0, off) } else { (&w1, off + 8) };
                            let bit_sh = (coff - word_base) * 8;
                            let shifted = if bit_sh == 0 {
                                word_reg.clone()
                            } else {
                                let r = format!("%m2r_ls{phi_counter}");
                                phi_counter += 1;
                                new_lines.push(format!("{r} = lshr i64 {word_reg}, {bit_sh}"));
                                r
                            };
                            let slice = if cty == "i64" {
                                shifted
                            } else {
                                let r = format!("%m2r_tr{phi_counter}");
                                phi_counter += 1;
                                new_lines.push(format!("{r} = trunc i64 {shifted} to {cty}"));
                                r
                            };
                            cur_slots.insert((base_slot.clone(), coff), slice);
                        }
                        continue;
                    }
                    let sz = llvm_scalar_size_bytes(&store_ty).unwrap_or(8);
                    if off < 0 || off + sz > layout.total_bytes {
                        return Err(format!(
                            "out-of-bounds stack store at offset {off} (+{sz}) on `{base_slot}` (size {})",
                            layout.total_bytes
                        ));
                    }
                    if let Some(al) = align_opt {
                        if !al.is_power_of_two() || (off as usize) % al != 0 {
                            return Err(format!(
                                "misaligned stack store align {al} at offset {off} on `{base_slot}`"
                            ));
                        }
                    }
                    if sz > 1
                        && layout.cells.get(&off).is_some_and(|cty| cty != &store_ty)
                    {
                        let mut sub_keys: Vec<(i64, String)> = layout
                            .cells
                            .iter()
                            .filter(|&(&coff, _)| coff >= off && coff < off + sz)
                            .map(|(&coff, cty)| (coff, cty.clone()))
                            .collect();
                        sub_keys.sort_by_key(|(c, _)| *c);
                        for (coff, cty) in sub_keys {
                            let bit_sh = (coff - off) * 8;
                            let shifted = if bit_sh == 0 {
                                val.clone()
                            } else {
                                let r = format!("%m2r_ls{phi_counter}");
                                phi_counter += 1;
                                new_lines.push(format!("{r} = lshr {store_ty} {val}, {bit_sh}"));
                                r
                            };
                            let slice = if cty == store_ty {
                                shifted
                            } else {
                                let r = format!("%m2r_tr{phi_counter}");
                                phi_counter += 1;
                                new_lines.push(format!("{r} = trunc {store_ty} {shifted} to {cty}"));
                                r
                            };
                            cur_slots.insert((base_slot.clone(), coff), slice);
                        }
                        continue;
                    }
                    cell_tys.entry((base_slot.clone(), off)).or_insert(store_ty);
                    cur_slots.insert((base_slot, off), val);
                    continue;
                }
            }
            if l.starts_with("call void @llvm.memset.") {
                if let (Some(lp), Some(rp)) = (l.find('('), l.rfind(')')) {
                    let args = split_top_level_commas(&l[lp + 1..rp]);
                    if args.len() >= 3 {
                        if let Some(dst_ptr) = args[0].trim().strip_prefix("ptr ") {
                            let dst_reg = dst_ptr.split_whitespace().last().unwrap_or("");
                            let fill_val = args[1].split_whitespace().last().unwrap_or("");
                            if fill_val == "0" {
                                if let Some((dst_slot, dst_off)) = ptr_map.get(dst_reg).cloned() {
                                    let len: i64 = args[2].split_whitespace().last().and_then(|s| s.parse().ok()).unwrap_or(0);
                                    if let Some(layout) = slot_layouts.get(&dst_slot) {
                                        for &coff in layout.cells.keys() {
                                            if coff >= dst_off && coff < dst_off + len {
                                                cur_slots.insert((dst_slot.clone(), coff), "0".to_string());
                                            }
                                        }
                                        continue;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if l.starts_with("call void @llvm.memcpy.") {
                if let (Some(lp), Some(rp)) = (l.find('('), l.rfind(')')) {
                    let args = split_top_level_commas(&l[lp + 1..rp]);
                    if args.len() >= 3 {
                        if let (Some(dp), Some(sp)) = (
                            args[0].trim().strip_prefix("ptr "),
                            args[1].trim().strip_prefix("ptr "),
                        ) {
                            let dst_reg = dp.split_whitespace().last().unwrap_or("");
                            let src_reg = sp.split_whitespace().last().unwrap_or("");
                            let len: i64 = args[2].split_whitespace().last().and_then(|s| s.parse().ok()).unwrap_or(0);
                            if let (Some((dst_slot, dst_off)), Some((src_slot, src_off))) =
                                (ptr_map.get(dst_reg).cloned(), ptr_map.get(src_reg).cloned())
                            {
                                if let Some(src_layout) = slot_layouts.get(&src_slot) {
                                    let copies: Vec<(i64, String)> = src_layout
                                        .cells
                                        .keys()
                                        .filter(|&&coff| coff >= src_off && coff < src_off + len)
                                        .filter_map(|&coff| {
                                            cur_slots
                                                .get(&(src_slot.clone(), coff))
                                                .map(|v| (dst_off + (coff - src_off), v.clone()))
                                        })
                                        .collect();
                                    for (target_off, val) in copies {
                                        cur_slots.insert((dst_slot.clone(), target_off), val);
                                    }
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
            new_lines.push(l);
        }

        out_slots[bi] = cur_slots;
        emitted_blocks[bi] = (b.label.clone(), new_lines);
    }

    // Emit blocks in topological order so `lower_llvm_fragment`'s forward-only invariant holds!
    let mut flat = Vec::new();
    for &bi in &topo {
        let (ref lbl, ref blines) = emitted_blocks[bi];
        flat.push(format!("{lbl}:"));
        flat.extend(blines.iter().cloned());
    }
    Ok(flat)
}

fn parse_align_opt(line: &str) -> Option<usize> {
    let toks: Vec<&str> = line
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty())
        .collect();
    for i in 0..toks.len() {
        if toks[i] == "align" {
            return toks.get(i + 1).and_then(|s| s.parse::<usize>().ok());
        }
    }
    None
}

fn parse_load_inst(rhs: &str) -> Option<(String, String, Option<usize>)> {
    let rest = rhs.strip_prefix("load ")?;
    let parts = split_top_level_commas(rest);
    if parts.len() < 2 {
        return None;
    }
    let ty = parts[0].trim().to_string();
    let ptr_t = parts[1].trim().strip_prefix("ptr ")?;
    let slot = ptr_t
        .split(|c: char| c.is_whitespace() || c == ',')
        .next()?
        .to_string();
    Some((ty, slot, parse_align_opt(rhs)))
}

fn parse_store_inst(line: &str) -> Option<(String, String, String, Option<usize>)> {
    let rest = line.trim().strip_prefix("store ")?;
    let parts = split_top_level_commas(rest);
    if parts.len() < 2 {
        return None;
    }
    let val_part = parts[0].trim();
    let (ty, val) = if let Some(rb) = val_part.rfind('}') {
        (val_part[..=rb].trim().to_string(), val_part[rb + 1..].trim().to_string())
    } else {
        let vparts: Vec<&str> = val_part.split_whitespace().collect();
        if vparts.len() < 2 {
            return None;
        }
        (vparts[0].to_string(), vparts[1].to_string())
    };
    if val.is_empty() {
        return None;
    }
    let ptr_t = parts[1].trim().strip_prefix("ptr ")?;
    let slot = ptr_t
        .split(|c: char| c.is_whitespace() || c == ',')
        .next()?
        .to_string();
    Some((ty, val, slot, parse_align_opt(line)))
}

fn parse_branch_targets(term: &str) -> Vec<String> {
    let mut out = Vec::new();
    let t = term.trim();
    if !t.starts_with("br ") {
        return out;
    }
    for tok in t.split(|c: char| c.is_whitespace() || c == ',') {
        if let Some(lbl) = tok.strip_prefix('%') {
            if t.contains(&format!("label %{lbl}")) {
                out.push(lbl.to_string());
            }
        }
    }
    out
}

fn parse_llvm_scalar_ty(w: &str) -> Option<SemTy> {
    match w {
        "i8" => Some(SemTy::Bv(8)),
        "i16" => Some(SemTy::Bv(16)),
        "i32" => Some(SemTy::Bv(32)),
        "i64" => Some(SemTy::Bv(64)),
        "i128" => Some(SemTy::Bv(128)),
        _ => None,
    }
}

fn replace_llvm_reg(line: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let fbytes = from.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(fbytes) {
            let after = i + fbytes.len();
            let boundary = after >= bytes.len()
                || !matches!(bytes[after], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.');
            if boundary {
                out.push_str(to);
                i = after;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

/// Build an `Obligation` proving `SemGraph(Core) ⊑ SemGraph(emitted LLVM IR)` for one function.
pub fn build_core_vs_llvm_obligation(
    f: &FnDef,
    ir: &str,
    prim_bodies: &PrimBodies,
) -> Result<Obligation, String> {
    build_core_vs_llvm_obligation_for_word_bits(f, ir, prim_bodies, 64)
}

/// Target-width-aware version of [`build_core_vs_llvm_obligation`].
pub fn build_core_vs_llvm_obligation_for_word_bits(
    f: &FnDef,
    ir: &str,
    prim_bodies: &PrimBodies,
    word_bits: u16,
) -> Result<Obligation, String> {
    build_core_vs_llvm_obligation_with_fns(f, ir, prim_bodies, &HashMap::new(), word_bits)
}

/// Keep indirect POD pointers in caller memory instead of materializing disjoint
/// virtual allocas. Constant in-object GEPs and scalar accesses become the same
/// modeled raw loads/stores used by source DMA operations.
fn rewrite_indirect_pod_accesses(
    lines: Vec<String>,
    mut pointers: HashMap<String, (String, u64, u64)>,
) -> Result<Vec<String>, String> {
    if pointers.is_empty() {
        return Ok(lines);
    }
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        if let Some((dst, rhs)) = line.split_once(" = ") {
            if let Some(rest) = rhs.strip_prefix("getelementptr ") {
                let parts = split_top_level_commas(rest.strip_prefix("inbounds ").unwrap_or(rest));
                if let Some(base) = parts.get(1).and_then(|p| p.trim().strip_prefix("ptr ")) {
                    if let Some((address, old_offset, size)) = pointers.get(base).cloned() {
                        let first = parts.get(2).and_then(|p| p.split_whitespace().last())
                            .and_then(|p| p.parse::<u64>().ok())
                            .ok_or("symbolic or negative indirect POD GEP")?;
                        let offset = if parts.len() == 3 {
                            let stride = llvm_scalar_size_bytes(parts[0].trim())
                                .ok_or("unsupported indirect POD GEP element")? as u64;
                            first.checked_mul(stride).ok_or("indirect POD GEP overflow")?
                        } else if parts.len() == 4 && first == 0 {
                            let field = parts[3].split_whitespace().last()
                                .and_then(|p| p.parse::<usize>().ok())
                                .ok_or("nonconstant indirect POD struct GEP")?;
                            let layout = parse_alloca_layout(&parts[0])
                                .ok_or("unsupported indirect POD struct GEP")?;
                            layout.struct_fields.get(field).ok_or("indirect POD field outside layout")?.0 as u64
                        } else {
                            return Err("unsupported indirect POD GEP indices".to_string());
                        };
                        let at = old_offset.checked_add(offset).filter(|at| *at <= size)
                            .ok_or("indirect POD GEP outside argument")?;
                        out.push(format!("{dst} = add i64 {address}, {offset}"));
                        pointers.insert(dst.to_string(), (dst.to_string(), at, size));
                        continue;
                    }
                }
            }
            if let Some((ty, ptr, _)) = parse_load_inst(rhs) {
                if let Some((address, offset, size)) = pointers.get(&ptr) {
                    let bytes = llvm_scalar_size_bytes(&ty)
                        .ok_or("unsupported indirect POD load type")? as u64;
                    if offset.checked_add(bytes).is_none_or(|end| end > *size) {
                        return Err("indirect POD load outside argument".to_string());
                    }
                    out.push(format!("{dst} = call {ty} @\"prim/atomic.raw-load-u{}\"(i64 {address})", bytes * 8));
                    continue;
                }
            }
            if let Some(rest) = rhs.strip_prefix("ptrtoint ptr ") {
                if let Some((ptr, ty)) = rest.split_once(" to ") {
                    if let Some((address, _, _)) = pointers.get(ptr) {
                        if ty != "i64" {
                            return Err("unsupported indirect POD pointer width".to_string());
                        }
                        out.push(format!("{dst} = add i64 {address}, 0"));
                        continue;
                    }
                }
            }
        }
        if let Some((ty, value, ptr, _)) = parse_store_inst(&line) {
            if pointers.contains_key(&ptr) {
                // The live indirect value ABI marks this parameter readonly.
                // A store through the argument itself is not a valid lowering.
                return Err(format!("LLVM store {ty} {value} mutates readonly POD argument"));
            }
        }
        out.push(line);
    }
    Ok(out)
}

/// Extract and SSA-normalize an emitted LLVM function matching a `CoreTvResult`'s
/// parameter and return ABIs (including `void` Unit returns, `sret` indirect POD struct
/// returns, `ptr` indirect POD struct params, `{ i64, i64 }` SmallPair POD params/returns,
/// and `i64` SmallWord POD params/returns).
fn extract_emitted_llvm_fn_for_core(
    ir: &str,
    unit_name: &str,
    core_res: &CoreTvResult,
) -> Result<(Vec<SemParam>, SemTy, String), String> {
    let needle = format!("@\"{unit_name}\"(");
    let mut lines = ir.lines();
    let header = lines
        .find(|l| l.starts_with("define ") && l.contains(&needle))
        .ok_or_else(|| format!("emitted LLVM IR has no `define` for `{unit_name}`"))?;
    let at_pos = header.find(&needle).ok_or("missing function name")?;
    let lparen = at_pos + needle.len() - 1;
    let rparen = find_matching_rparen(header, lparen).ok_or("malformed LLVM define header")?;
    let ret_section = header["define ".len()..at_pos].trim();
    let params_str = &header[lparen + 1..rparen];
    let raw_params: Vec<String> = if params_str.trim().is_empty() {
        Vec::new()
    } else {
        split_top_level_commas(params_str)
    };

    // Detect `sret(...)` hidden output pointer parameter.
    let mut sret_reg: Option<String> = None;
    let mut llvm_arg_start = 0usize;
    if let Some(first) = raw_params.first() {
        if first.contains("sret(") {
            sret_reg = first.split_whitespace().last().map(|s| s.to_string());
            llvm_arg_start = 1;
        }
    }
    let visible_llvm_params = &raw_params[llvm_arg_start..];
    if visible_llvm_params.len() != core_res.param_specs.len() {
        return Err(format!(
            "arity mismatch between Core ({}) and LLVM ({}) for `{unit_name}`",
            core_res.param_specs.len(),
            visible_llvm_params.len()
        ));
    }

    // Collect raw function body lines.
    let mut raw_body: Vec<String> = Vec::new();
    for raw in lines {
        let trimmed = raw.trim();
        if trimmed == "}" {
            break;
        }
        if trimmed.is_empty() || trimmed.starts_with(';') {
            continue;
        }
        let clean = if let Some(pos) = trimmed.find(", !prof") {
            trimmed[..pos].trim().to_string()
        } else {
            trimmed.to_string()
        };
        raw_body.push(clean);
    }

    // Build flattened scalar `SemParam` list and prologue/renaming rules for POD parameters.
    let mut flat_params: Vec<SemParam> = Vec::new();
    let mut renames: Vec<(String, String)> = Vec::new();
    let mut prologue: Vec<String> = Vec::new();
    let mut tmp_id = 0usize;
    let mut indirect_pointers = HashMap::new();

    for (spec, raw_p) in core_res.param_specs.iter().zip(visible_llvm_params.iter()) {
        let pname = raw_p.split_whitespace().last().unwrap_or("");
        match spec {
            CoreParamSpec::SourceNatural => return Err(
                "unbounded source Nat observations require the actual tagged runtime ABI translation proof".into()),
            CoreParamSpec::Scalar { param_idx, ty } => {
                let llvm_ty = raw_p
                    .split_whitespace()
                    .find_map(parse_llvm_scalar_ty)
                    .unwrap_or(*ty);
                let target_reg = format!("%{param_idx}");
                if pname.starts_with('%') && pname != target_reg {
                    renames.push((pname.to_string(), target_reg));
                }
                flat_params.push(SemParam {
                    index: *param_idx,
                    name: format!("p{param_idx}"),
                    ty: llvm_ty,
                    signed: true,
                });
            }
            CoreParamSpec::Pod {
                total_bytes,
                fields,
                address_param,
                ..
            } => {
                for &(off, bits, fidx) in fields {
                    flat_params.push(SemParam {
                        index: fidx,
                        name: format!("p{fidx}_off{off}"),
                        ty: SemTy::Bv(bits),
                        signed: true,
                    });
                }
                if raw_p.trim_start().starts_with("ptr ") {
                    let index = address_param.ok_or("indirect POD ABI lacks its address parameter")?;
                    let address = format!("%{index}");
                    flat_params.push(SemParam {
                        index,
                        name: format!("p{index}_address"),
                        ty: SemTy::Bv(64),
                        signed: false,
                    });
                    indirect_pointers.insert(pname.to_string(), (address, 0, *total_bytes));
                } else if raw_p.trim_start().starts_with("{ i64, i64 }") {
                    // SmallPair POD parameter: pack field params into `{ i64, i64 }`.
                    let mut pack_word = |word_base: u64| -> String {
                        let mut acc: Option<String> = None;
                        for &(off, bits, fidx) in fields {
                            if off >= word_base && off < word_base + 8 {
                                let w64 = if bits == 64 {
                                    format!("%{fidx}")
                                } else {
                                    let z = format!("%__pod_z{tmp_id}");
                                    tmp_id += 1;
                                    prologue.push(format!("{z} = zext i{bits} %{fidx} to i64"));
                                    z
                                };
                                let sh = (off - word_base) * 8;
                                let placed = if sh == 0 {
                                    w64
                                } else {
                                    let s = format!("%__pod_sh{tmp_id}");
                                    tmp_id += 1;
                                    prologue.push(format!("{s} = shl i64 {w64}, {sh}"));
                                    s
                                };
                                acc = Some(match acc {
                                    None => placed,
                                    Some(prev) => {
                                        let o = format!("%__pod_or{tmp_id}");
                                        tmp_id += 1;
                                        prologue.push(format!("{o} = or i64 {prev}, {placed}"));
                                        o
                                    }
                                });
                            }
                        }
                        acc.unwrap_or_else(|| "0".to_string())
                    };
                    let w0 = pack_word(0);
                    let w1 = pack_word(8);
                    let p0 = format!("%__pod_pair0_{tmp_id}");
                    tmp_id += 1;
                    prologue.push(format!("{p0} = insertvalue {{ i64, i64 }} zeroinitializer, i64 {w0}, 0"));
                    prologue.push(format!("{pname} = insertvalue {{ i64, i64 }} {p0}, i64 {w1}, 1"));
                } else {
                    // SmallWord (`i64`) POD parameter: pack field params into `i64`.
                    let mut acc: Option<String> = None;
                    for &(off, bits, fidx) in fields {
                        if off < 8 {
                            let w64 = if bits == 64 {
                                format!("%{fidx}")
                            } else {
                                let z = format!("%__pod_z{tmp_id}");
                                tmp_id += 1;
                                prologue.push(format!("{z} = zext i{bits} %{fidx} to i64"));
                                z
                            };
                            let sh = off * 8;
                            let placed = if sh == 0 {
                                w64
                            } else {
                                let s = format!("%__pod_sh{tmp_id}");
                                tmp_id += 1;
                                prologue.push(format!("{s} = shl i64 {w64}, {sh}"));
                                s
                            };
                            acc = Some(match acc {
                                None => placed,
                                Some(prev) => {
                                    let o = format!("%__pod_or{tmp_id}");
                                    tmp_id += 1;
                                    prologue.push(format!("{o} = or i64 {prev}, {placed}"));
                                    o
                                }
                            });
                        }
                    }
                    let packed = acc.unwrap_or_else(|| "0".to_string());
                    prologue.push(format!("{pname} = add i64 {packed}, 0"));
                }
            }
        }
    }
    flat_params.sort_unstable_by_key(|param| param.index);

    // Handle `sret` virtual output slot if present.
    if let (Some(ref sret), Some((ret_bytes, _, ref ret_fields))) = (&sret_reg, &core_res.ret_pod) {
        let sret_ty = format_pod_llvm_struct_ty(ret_fields, *ret_bytes);
        prologue.push(format!("{sret} = alloca {sret_ty}"));
    }

    // Apply parameter renames, inject prologue at entry, and rewrite returns to match Core TV.
    let mut rewritten: Vec<String> = Vec::with_capacity(raw_body.len() + prologue.len() + 8);
    let mut injected = false;
    let is_void_ret = ret_section.split_whitespace().last() == Some("void");
    let is_small_pair_ret = ret_section.ends_with("{ i64, i64 }");

    let ret_tuple_ty_str = core_res.ret_pod.as_ref().map(|(_, _, fs)| {
        let parts: Vec<String> = fs.iter().map(|&(_, bits)| format!("i{bits}")).collect();
        format!("{{ {} }}", parts.join(", "))
    });

    for raw_l in raw_body {
        let mut l = raw_l;
        for (from, to) in &renames {
            l = replace_llvm_reg(&l, from, to);
        }
        if !injected && l.ends_with(':') {
            rewritten.push(l);
            rewritten.extend(prologue.iter().cloned());
            injected = true;
            continue;
        }
        if !injected {
            rewritten.push("entry:".to_string());
            rewritten.extend(prologue.iter().cloned());
            injected = true;
        }
        if l == "ret void" {
            if let (Some(ref sret), Some((_, _, ref ret_fields)), Some(ref tup_ty)) =
                (&sret_reg, &core_res.ret_pod, &ret_tuple_ty_str)
            {
                let mut cur = "zeroinitializer".to_string();
                for (fi, &(off, bits)) in ret_fields.iter().enumerate() {
                    let ptr = if off == 0 {
                        sret.clone()
                    } else {
                        let gp = format!("%__sret_p{tmp_id}");
                        tmp_id += 1;
                        rewritten.push(format!("{gp} = getelementptr inbounds i8, ptr {sret}, i64 {off}"));
                        gp
                    };
                    let ld = format!("%__sret_v{tmp_id}");
                    tmp_id += 1;
                    rewritten.push(format!("{ld} = load i{bits}, ptr {ptr}"));
                    let nxt = format!("%__sret_t{tmp_id}");
                    tmp_id += 1;
                    rewritten.push(format!("{nxt} = insertvalue {tup_ty} {cur}, i{bits} {ld}, {fi}"));
                    cur = nxt;
                }
                rewritten.push(format!("ret {tup_ty} {cur}"));
                continue;
            } else if is_void_ret && core_res.ret_pod.is_none() {
                rewritten.push("ret i64 0".to_string());
                continue;
            }
        } else if let Some(after_ret) = l.strip_prefix("ret ") {
            if let (Some((_, _, ref ret_fields)), Some(ref tup_ty)) =
                (&core_res.ret_pod, &ret_tuple_ty_str)
            {
                if is_small_pair_ret {
                    if let Some(rv) = after_ret.trim().strip_prefix("{ i64, i64 } ") {
                        let rv = rv.trim();
                        let w0 = format!("%__rp_w0_{tmp_id}");
                        let w1 = format!("%__rp_w1_{tmp_id}");
                        tmp_id += 1;
                        rewritten.push(format!("{w0} = extractvalue {{ i64, i64 }} {rv}, 0"));
                        rewritten.push(format!("{w1} = extractvalue {{ i64, i64 }} {rv}, 1"));
                        let mut cur = "zeroinitializer".to_string();
                        for (fi, &(off, bits)) in ret_fields.iter().enumerate() {
                            let (wreg, wbase) = if off < 8 { (&w0, 0u64) } else { (&w1, 8u64) };
                            let sh = (off - wbase) * 8;
                            let shifted = if sh == 0 {
                                wreg.clone()
                            } else {
                                let r = format!("%__rp_sh{tmp_id}");
                                tmp_id += 1;
                                rewritten.push(format!("{r} = lshr i64 {wreg}, {sh}"));
                                r
                            };
                            let slice = if bits == 64 {
                                shifted
                            } else {
                                let r = format!("%__rp_tr{tmp_id}");
                                tmp_id += 1;
                                rewritten.push(format!("{r} = trunc i64 {shifted} to i{bits}"));
                                r
                            };
                            let nxt = format!("%__rp_t{tmp_id}");
                            tmp_id += 1;
                            rewritten.push(format!("{nxt} = insertvalue {tup_ty} {cur}, i{bits} {slice}, {fi}"));
                            cur = nxt;
                        }
                        rewritten.push(format!("ret {tup_ty} {cur}"));
                        continue;
                    }
                } else if let Some(rv) = after_ret.trim().strip_prefix("i64 ") {
                    let rv = rv.trim();
                    let mut cur = "zeroinitializer".to_string();
                    for (fi, &(off, bits)) in ret_fields.iter().enumerate() {
                        let sh = off * 8;
                        let shifted = if sh == 0 {
                            rv.to_string()
                        } else {
                            let r = format!("%__rw_sh{tmp_id}");
                            tmp_id += 1;
                            rewritten.push(format!("{r} = lshr i64 {rv}, {sh}"));
                            r
                        };
                        let slice = if bits == 64 {
                            shifted
                        } else {
                            let r = format!("%__rw_tr{tmp_id}");
                            tmp_id += 1;
                            rewritten.push(format!("{r} = trunc i64 {shifted} to i{bits}"));
                            r
                        };
                        let nxt = format!("%__rw_t{tmp_id}");
                        tmp_id += 1;
                        rewritten.push(format!("{nxt} = insertvalue {tup_ty} {cur}, i{bits} {slice}, {fi}"));
                        cur = nxt;
                    }
                    rewritten.push(format!("ret {tup_ty} {cur}"));
                    continue;
                }
            }
        }
        rewritten.push(l);
    }

    let mut counter = 0usize;
    let inlined = inline_direct_calls(ir, rewritten, &mut counter, 0)?;
    let memory_lines = rewrite_indirect_pod_accesses(inlined, indirect_pointers)?;
    let ssa_lines = acyclic_mem2reg(memory_lines)?;
    let ret_ty = if core_res.ret_pod.is_some() || is_void_ret {
        SemTy::Bv(64)
    } else {
        ret_section
            .split_whitespace()
            .rev()
            .find_map(parse_llvm_scalar_ty)
            .ok_or_else(|| format!("unsupported LLVM return type `{ret_section}` on `{unit_name}`"))?
    };
    Ok((flat_params, ret_ty, ssa_lines.join("\n")))
}

/// Prove the result of an actual checked, possibly effectful Core trace is one.
/// Stores remain in the threaded byte memory and affect every subsequent read.
/// The semantic identity binds the actual bodies, ABI and layout environment,
/// including writes not reachable from the final Boolean expression.
pub fn build_core_assertion_obligation(
    program: &Program,
    function_name: &str,
    word_bits: u16,
) -> Result<Obligation, String> {
    build_core_assertion_obligation_impl(program, function_name, word_bits, None, None, false, &[], None, None,
        CoreActivationContract::AllAmbientStates)
}

/// Prove a source assertion using the carrier table retained by the same check.
/// Missing parameter mappings and unsupported carriers are errors, never a
/// fallback to the untyped ABI domain.
pub fn build_core_assertion_obligation_with_context(
    context: &CheckedCoreAssertionContext<'_>,
    function_name: &str,
) -> Result<Obligation, String> {
    let target = context.target().ok_or("checked source context has no target profile")?;
    let word_bits = u16::try_from(target.word_size)
        .map_err(|_| "checked source target word size exceeds u16".to_owned())?;
    build_core_assertion_obligation_impl(context.program(), function_name, word_bits, Some(context), None, false, &[], None, None,
        CoreActivationContract::AllAmbientStates)
}

/// Prove an assertion in the actual post-count execution, retaining the original
/// checked types and the selected runtime artifact through the production view.
/// Without a request this does not assert universal concurrent protocol closure.
/// A protocol request is a theorem to discharge, not an interference permission.
/// The activation contract is explicit and is bound into the obligation/report.
/// Normal Source entry is conditional, never inferred from an object-root name.
pub fn build_core_physical_assertion_obligation_with_production(
    view: &crate::driver::CountedProgramView<'_>,
    identity: &crate::core::GlobalId,
    request: Option<&CorePhysicalProtocolRequest>,
    activation_contract: CoreActivationContract,
) -> Result<Obligation, String> {
    let word_bits = u16::try_from(view.profile().word_size)
        .map_err(|_| "physical production target word size exceeds u16".to_owned())?;
    build_core_assertion_obligation_impl(view.program(), &identity.0, word_bits,
        None, Some(view), true, &[], None, request, activation_contract)
}

fn build_core_assertion_obligation_impl(
    program: &Program,
    function_name: &str,
    word_bits: u16,
    source: Option<&CheckedCoreAssertionContext<'_>>,
    production: Option<&crate::driver::CountedProgramView<'_>>,
    physical: bool,
    vectors: &[CoreVectorProofRequest],
    proof_site: Option<&CoreProofSiteRequest>,
    protocol_request: Option<&CorePhysicalProtocolRequest>,
    activation_contract: CoreActivationContract,
) -> Result<Obligation, String> {
    if !matches!(word_bits, 32 | 64) {
        return Err(format!("unsupported Core assertion word size {word_bits}"));
    }
    if source.is_some() && production.is_some() {
        return Err("one assertion cannot mix original and production execution views".into());
    }
    if let Some(view) = production {
        if !std::ptr::eq(view.program(), program) || view.profile().word_size != u32::from(word_bits) {
            return Err("production assertion does not borrow its actual program and target".into());
        }
    }
    let all_fns: HashMap<String, &FnDef> = program.fns.iter()
        .filter(|f| f.ctor.is_none()).map(|f| (f.id.0.to_string(), f)).collect();
    let f = all_fns.get(function_name)
        .ok_or_else(|| format!("Core assertion function `{function_name}` is absent"))?;
    if f.prim.is_some() {
        return Err("Core assertion entry must have an actual checked Core body".to_owned());
    }
    if let Some(source) = source {
        if !std::ptr::eq(source.definition(&f.id)?, *f) {
            return Err("source assertion body is not the authenticated checked definition".to_owned());
        }
    }
    if let Some(view) = production {
        if !std::ptr::eq(view.definition(&f.id)?, *f) {
            return Err("production assertion body is not the actual counted definition".into());
        }
        view.original_unit(&f.id)?;
    }
    let prim_bodies = collect_program_prim_bodies(program);
    let ctor_tags: HashMap<String, u64> = program.fns.iter().filter_map(|f| match f.ctor {
        Some((tag, 0)) => Some((f.id.0.to_string(), tag as u64)),
        _ => None,
    }).collect();
    let pod = PodContext { layouts: &program.value_layouts, ctor_tags: &ctor_tags, source,
        production, invocation: None, proof_site, proof_owner: Some(&f.id), joins: None,
        output: production.map(|view| view.return_type(&f.id).map(|ty|
            CoreOutputContext::checked(f, ty, f, None, None, None))).transpose()? };
    let source_result_type = if let Some(context) = source {
        Some(resolved_source_type(context, context.return_type(&f.id)?))
    } else if let Some(view) = production {
        Some(pod_resolved_type(pod, view.return_type(&f.id)?)?)
    } else {
        None
    };
    if proof_site.is_none() && source_result_type.as_deref().is_some_and(|ty| !matches!(ty, Ty::Bool | Ty::Prim(Scalar::U32))) {
        return Err("checked source assertion must return Bool or U32 at its actual closure stage".to_owned());
    }
    let mut uf = UfRegistry::new(f.params.len());
    uf.activation_contract = activation_contract;
    uf.physical.enabled = physical;
    uf.physical.vector_requests = vectors.to_vec();
    if proof_site.is_some_and(|request| request.logical) {
        uf.proof_allocation_floor = Some(uf.allocation_serial);
    }
    if physical {
        physical_runtime_authority(source, production, &mut uf)?;
    }
    if let Some(request) = protocol_request {
        prepare_core_physical_protocol(pod, f, request, &mut uf)?;
    }
    uf.implementation_names = Some(BTreeSet::new());
    let lowered = lower_core_fn_rich(f, &prim_bodies, &all_fns, &HashMap::new(),
        &HashSet::new(), pod, word_bits, &mut uf, false)?;
    let (returned, poison) = lowered.prog.result.as_scalar()
        .ok_or("Core assertion must return Bool or a scalar one/zero claim")?;
    let mut g = lowered.prog.graph;
    if let Some(request) = protocol_request {
        finish_core_physical_protocol(pod, f, request, &mut g, &lowered.dma, &mut uf,
            &prim_bodies, &all_fns)?;
    }
    let truth = if proof_site.is_some() {
        if uf.proof_site_results.is_empty() {
            return Err("source proof checkpoint is absent from the actual checked lowered body".into());
        }
        uf.proof_site_results.iter().fold(g.bool_const(true), |all, site| g.and(all, *site))
    } else {
        match g.ty(returned) {
            SemTy::Bool => returned,
            SemTy::Bv(bits) => {
                let one = g.bv_const(bits, 1);
                g.bv_eq(returned, one)
            }
            _ => return Err("Core assertion result is not a Boolean or integer".to_owned()),
        }
    };
    add_byte_observer_axioms(&mut g, &lowered.dma, &mut uf)?;
    let congruence = uf.ackermann_axioms(&mut g);
    let assumptions = g.and(lowered.input_domain, congruence);
    let assumptions = uf.world_facts.iter().fold(assumptions, |all, fact| g.and(all, *fact));
    let no_ub = g.not(lowered.prog.ub_cond);
    let clean = g.not(poison);
    let defined = g.and(no_ub, clean);
    let assertion = if proof_site.is_some() { truth } else { g.and(defined, truth) };
    let goal = g.implies(assumptions, assertion);
    let mut params: Vec<SemParam> = lowered.prog.params.into_iter().map(|(p, _)| p).collect();
    params.extend(uf.collect_sem_params(&g));
    validate_natural_observations(&mut g, &mut uf, assumptions, &params)?;

    // Reuse the compiler's span-free checked-body identity projection. Stream
    // it into SHA-256 rather than allocate copies of transitive Core trees.
    use std::fmt::Write as _;
    let mut authority = AuthorityHash(Sha256::new());
    write!(authority, "cinch-checked-core-memory-assert@1\0{word_bits}\0{}\0",
        crate::interface::RUNTIME_ABI_VERSION).expect("infallible hash writer");
    write!(authority, "{:?}\0", (&f.id, &f.params, &f.body, &f.repr, &f.meta))
        .expect("infallible hash writer");
    write!(authority, "runtime-byte-world@1\0{:?}\0", uf.runtime_abi_hash).expect("infallible hash writer");
    write!(authority, "actual-core-prefix-certificates@1\0{:?}\0", uf.core_loop_bindings)
        .expect("infallible hash writer");
    write!(authority, "actual-native-activation-contract@1\0{}\0", activation_contract.description())
        .expect("infallible hash writer");
    if let Some(request) = proof_site {
        write!(authority, "checked-source-proof-site@1\0{:?}\0", request).expect("infallible hash writer");
    }
    if physical {
        write!(authority, "{}\0", physical_execution_identity(&uf.physical)).expect("infallible hash writer");
    }
    if let Some(source) = source {
        write!(authority, "checked-source-context@1\0{:?}\0{:?}\0{:?}\0",
            source.target(), source.scheme(&f.id)?, source_result_type).expect("infallible hash writer");
        for slot in 0..f.params.len() {
            write!(authority, "{:?}\0", pod_checked_parameter_type(pod, f, slot)?
                .ok_or("assertion root lost its actual checked parameter type")?)
                .expect("infallible hash writer");
        }
    }
    if let Some(view) = production {
        write!(authority, "checked-production-context@1\0{:?}\0{:?}\0{:?}\0{:?}\0",
            view.profile(), view.original_unit(&f.id)?, view.scheme(&f.id)?, source_result_type)
            .expect("infallible hash writer");
        if let Some(boundary) = view.boundary() {
            write!(authority, "open-count-boundary@1\0{:?}\0",
                (boundary.modules, boundary.imported, boundary.closed))
                .expect("infallible hash writer");
        } else {
            write!(authority, "closed-count-boundary@1\0").expect("infallible hash writer");
        }
        write!(authority, "{:?}\0{:?}\0", view.borrowed_parameters(&f.id), view.lent_entry(&f.id))
            .expect("infallible hash writer");
        for slot in 0..f.params.len() {
            write!(authority, "{:?}\0", pod_checked_parameter_type(pod, f, slot)?
                .ok_or("production assertion parameter lost its checked source type")?)
                .expect("infallible hash writer");
        }
    }
    if let Some(request) = protocol_request {
        write!(authority, "checked-production-protocol@1\0{:?}\0", request)
            .expect("infallible hash writer");
    }
    write!(authority, "checked-ordinary-call-bindings@1\0{:?}\0", uf.ordinary_call_bindings)
        .expect("infallible hash writer");
    // Bind canonical native storage plans, never process-local pointer values.
    for producer in &uf.native_dictionary_producers {
        write!(authority, "actual-native-dictionary-plan@1\0{:?}\0{:?}\0",
            producer.archive, producer.plan).expect("infallible hash writer");
    }
    let mut literal_producers: Vec<_> = uf.native_literal_producers.values().collect();
    literal_producers.sort_unstable_by_key(|producer| producer.observation.identity);
    for producer in literal_producers {
        write!(authority, "actual-native-literal-plan@1\0{:?}\0{:?}\0{:?}\0",
            producer.archive, producer.observation, producer.emission)
            .expect("infallible hash writer");
    }
    let names = uf.implementation_names.as_ref().expect("assertion records its implementation");
    for name in names {
        if let Some(callee) = all_fns.get(name) {
            write!(authority, "{:?}\0",
                (&callee.id, &callee.params, &callee.body, &callee.prim, &callee.repr, &callee.meta))
                .expect("infallible hash writer");
            if let Some(view) = production {
                if !std::ptr::eq(view.definition(&callee.id)?, *callee) {
                    return Err("reached implementation is not its actual counted definition".into());
                }
                // Lifted workers have real capture/local origins, not an
                // independently checked declaration scheme of their own.
                write!(authority, "checked-production-callee@1\0{:?}\0{:?}\0{:?}\0",
                    view.original_unit(&callee.id)?, view.borrowed_parameters(&callee.id),
                    view.lent_entry(&callee.id)).expect("infallible hash writer");
                for slot in 0..callee.params.len() {
                    if view.is_dead_scalar_parameter(callee, slot)? {
                        write!(authority, "actual-dead-scalar-placeholder@1:{slot}\0")
                            .expect("infallible hash writer");
                        continue;
                    }
                    write!(authority, "{:?}\0", pod_checked_parameter_type(pod, callee, slot)?
                        .ok_or("reached production parameter lost its checked source type")?)
                        .expect("infallible hash writer");
                }
            }
            if let Some(source) = source {
                if callee.prim.is_none() {
                    if callee.meta.prim_body {
                        let mut primitives = program.prims.iter().filter(|primitive| primitive.unit == *name);
                        let primitive = primitives.next()
                            .ok_or("reached inline primitive has no actual checked plan")?;
                        if primitives.next().is_some() {
                            return Err("reached inline primitive has duplicate actual plans".into());
                        }
                        let mut declarations = source.declarations()
                            .filter_map(|value| value.inline_primitive())
                            .filter(|declaration| declaration.unit() == name);
                        let declaration = declarations.next()
                            .ok_or("reached inline primitive has no actual checked declaration")?;
                        for alias in declarations {
                            if alias.arity() != declaration.arity()
                                || alias.immarg() != declaration.immarg()
                                || alias.scheme() != declaration.scheme() {
                                return Err("inline primitive declarations disagree on their actual unit authority".into());
                            }
                        }
                        if !callee.meta.prim_body || callee.ctor.is_some()
                            || declaration.arity() != primitive.arity
                            || primitive.args.len() != primitive.arity
                            || callee.params.len() != primitive.arity
                            || callee.repr.params.len() != primitive.arity
                            || declaration.immarg().iter().any(|slot| *slot >= primitive.arity) {
                            return Err("reached inline primitive declaration differs from its actual checked ABI".into());
                        }
                        let selected = primitive.bodies.get(primitive.selected)
                            .ok_or("reached inline primitive selected body is absent")?;
                        if selected.family == "llvm" {
                            let body = prim_bodies.get(name)
                                .ok_or("reached selected LLVM primitive has no checked scalar payload")?;
                            if body.fragment != selected.fragment
                                || body.params.len() != primitive.arity
                                || body.params.iter().zip(&primitive.args).enumerate().any(|(slot, (parameter, abi))|
                                    parameter.index != slot
                                        || prim_abi_to_sem_ty(abi) != Some((parameter.ty, parameter.signed)))
                                || prim_abi_to_sem_ty(&primitive.res) != Some((body.result, body.result_signed())) {
                                return Err("reached selected LLVM primitive differs from its actual checked signature or body".into());
                            }
                        }
                        write!(authority, "checked-inline-primitive@1\0{:?}\0{:?}\0{:?}\0{:?}\0",
                            declaration.unit(), declaration.arity(), declaration.immarg(), declaration.scheme())
                            .expect("infallible hash writer");
                    } else {
                        write!(authority, "{:?}\0", source.scheme(&callee.id)?)
                            .expect("infallible hash writer");
                        for slot in 0..callee.params.len() {
                            write!(authority, "{:?}\0", pod_checked_parameter_type(pod, callee, slot)?
                                .ok_or("assertion callee lost its actual checked parameter type")?)
                                .expect("infallible hash writer");
                        }
                    }
                }
            }
        } else if let Some(source) = source {
            if let Some((operation, scheme)) = source.index_primitive(name)? {
                write!(authority, "checked-index-primitive@1\0{:?}\0{:?}\0", operation, scheme)
                    .expect("infallible hash writer");
            }
        } else if let Some(view) = production {
            if let Some((operation, scheme)) = view.source_header().index_primitive(name)? {
                write!(authority, "checked-index-primitive@1\0{:?}\0{:?}\0", operation, scheme)
                    .expect("infallible hash writer");
            }
        }
    }
    for prim in &program.prims {
        if names.contains(&prim.unit) {
            write!(authority, "{:?}\0", prim).expect("infallible hash writer");
        }
    }
    let mut tags: Vec<_> = ctor_tags.iter().collect();
    tags.sort_unstable_by(|(a, _), (b, _)| a.cmp(b));
    write!(authority, "{:?}\0", (&program.value_layouts, &program.plans, &program.foreigns, tags))
        .expect("infallible hash writer");
    // Existing logical heap/closure/task producers model normal successful
    // allocation. Qualify that model explicitly; raw DMA success/failure and
    // every representation, memory, ownership and cancellation check remain.
    let resource_assumption = if physical && (!uf.physical.blocks.is_empty()
        || !uf.physical.task_scopes.is_empty() || !uf.physical.tasks.is_empty()) {
        Some("ResourceModel=explicit_unbounded_resources (logical; only genuine OOM after valid representable requests excluded; invalid arguments/layout/overflow, cancellation, lifetime and RC obligations retained; no physical permission)")
    } else { None };
    if let Some(assumption) = resource_assumption {
        write!(authority, "logical-resource-assumption@1\0{assumption}\0")
            .expect("infallible hash writer");
    }
    let effect_model = uf.effect_control_observed.then_some("EffectControl=stateful_actor_local (WithScope preserves ambient state; fresh child fibers start independently idle; scheduler saves/restores each fiber state)");
    if let Some(model) = effect_model {
        write!(authority, "actual-native-effect-control@1\0{model}\0")
            .expect("infallible hash writer");
    }
    let body_hash = format!("{:x}", authority.0.finalize());
    let mut description = if let Some(request) = proof_site {
        format!("actual checked Core `{function_name}` entails `{}` at strict source binder {:?}",
            request.goal, request.original_marker)
    } else { format!("actual checked Core `{function_name}` returns one") };
    write!(description, "; {}", activation_contract.description()).expect("infallible description writer");
    if let Some(assumption) = resource_assumption {
        write!(description, "; {assumption}").expect("infallible description writer");
    }
    if let Some(model) = effect_model {
        write!(description, "; {model}").expect("infallible description writer");
    }
    Ok(Obligation::new(
        format!("{function_name}::{}", if proof_site.is_some() {
            "checked-source-proof-site"
        } else { "checked-core-memory-assertion" }),
        format!("cinch-checked-core-memory-assert@1+{CORE_TV_SEMANTICS_ID}+{LLVM_SEMANTICS_ID}:{body_hash}"),
        ObligationKind::Refinement { description },
        params, g, goal,
    ))
}

/// Interprocedural & tail-loop aware Core→LLVM translation-validation obligation builder.
///
/// - When `f` is self-tail-recursive, delegates to [`build_tail_loop_bisimulation_obligation`]
///   which proves inductive loop-step bisimulation for arbitrary iteration counts via LRAT.
/// - Supports same-module scalar/POD callee inlining, `#[repr(C, value)]` POD structs,
///   enum `Case` dispatch, symbolic byte-addressed DMA loads/stores, AND Ackermann
///   address congruence for the common initial byte memory. Opaque callees are rejected.
pub fn build_core_vs_llvm_obligation_with_fns(
    f: &FnDef,
    ir: &str,
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>,
    word_bits: u16,
) -> Result<Obligation, String> {
    let llvm_sigs = extract_llvm_fn_sigs(ir);
    let inlinable = extract_inlinable_llvm_callees(ir);
    let empty_tags = HashMap::new();
    let pod = PodContext {
        layouts: &[],
        ctor_tags: &empty_tags,
        source: None,
        production: None,
        invocation: None,
        proof_site: None,
        proof_owner: None,
        joins: None,
        output: None,
    };
    build_core_vs_llvm_obligation_with_sigs(f, ir, prim_bodies, all_fns, &llvm_sigs, &inlinable, pod, word_bits)
}

#[allow(clippy::too_many_arguments)]
fn build_core_vs_llvm_obligation_with_sigs(
    f: &FnDef,
    ir: &str,
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>,
    llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable_callees: &HashSet<String>,
    pod: PodContext<'_>,
    word_bits: u16,
) -> Result<Obligation, String> {
    if core_has_self_tail_call(&f.body, &f.id.0) {
        return build_tail_loop_bisimulation_obligation(f, ir, prim_bodies, all_fns, word_bits);
    }

    let mut uf_core = UfRegistry::new(f.params.len());
    let core_res = lower_core_fn_rich(
        f,
        prim_bodies,
        all_fns,
        llvm_sigs,
        inlinable_callees,
        pod,
        word_bits,
        &mut uf_core,
        false,
    )?;
    let (llvm_params, llvm_ret, llvm_frag) =
        extract_emitted_llvm_fn_for_core(ir, &f.id.0, &core_res)?;
    if llvm_params.len() != core_res.prog.params.len() {
        return Err(format!(
            "arity mismatch between Core ({}) and LLVM ({}) for `{}`",
            core_res.prog.params.len(),
            llvm_params.len(),
            f.id.0
        ));
    }

    let mut uf_llvm = UfRegistry::new(uf_core.next_param_idx);
    let mut llvm_dma = DmaMem::default();
    let llvm_prog = {
        let mut cb = |g: &mut SemGraph,
                      callee: &str,
                      args: &[NodeId],
                      rty: SemTy,
                      reach: NodeId|
         -> Result<NodeId, SemError> {
            if let Some((bits, signed)) = dma_load_width(callee) {
                if args.len() != 1 {
                    return Err(SemError::Unsupported(format!("DMA load `{callee}` expects 1 arg")));
                }
                let loaded = llvm_dma
                    .load(g, &mut uf_llvm, args[0], bits)
                    .map_err(SemError::Unsupported)?;
                let slot = slot_word(g, loaded, signed);
                return coerce_bv(g, slot, rty).map_err(SemError::Unsupported);
            }
            if let Some(bits) = dma_store_width(callee) {
                if args.len() != 2 {
                    return Err(SemError::Unsupported(format!("DMA store `{callee}` expects 2 args")));
                }
                llvm_dma
                    .store(g, reach, args[0], args[1], bits)
                    .map_err(SemError::Unsupported)?;
                return Ok(g.bv_const(64, 0));
            }
            Err(SemError::Unsupported(format!(
                "callee `{callee}` has no modeled body; opaque calls cannot establish TV"
            )))
        };
        let mut hook: Option<UfCallHookReach<'_>> = Some(&mut cb);
        lower_llvm_fragment_with_uf_reach(&llvm_frag, &llvm_params, llvm_ret, &mut hook)
            .map_err(|e| format!("lowering emitted LLVM for `{}`: {e}", f.id.0))?
    };

    let mut g = core_res.prog.graph.clone();
    let mut pnodes: Vec<NodeId> = Vec::with_capacity(core_res.prog.params.len());
    for ((_, cn), lp) in core_res.prog.params.iter().zip(llvm_params.iter()) {
        pnodes.push(coerce_bv(&mut g, *cn, lp.ty)?);
    }
    let map_l = import_graph_preserving_extra_params(&mut g, &llvm_prog.graph, &pnodes);
    let ub_l = map_l[llvm_prog.ub_cond.0 as usize];

    // Merge Core and LLVM UF calls into one registry (including `__dma_init_byte` reads!)
    // and conjoin Ackermann congruence axioms.
    let mut merged_uf = uf_core.clone();
    merged_uf.next_param_idx = uf_llvm.next_param_idx;
    for (callee, args, rty, res_node) in uf_llvm.calls {
        let mapped_args: Vec<NodeId> = args.into_iter().map(|a| map_l[a.0 as usize]).collect();
        let mapped_res = map_l[res_node.0 as usize];
        merged_uf.calls.push((callee, mapped_args, rty, mapped_res));
    }

    // Compare return value: either scalar or field-by-field POD struct tuple!
    let mut ret_poison = g.bool_const(false);
    let ret_eq = match (&core_res.prog.result, &llvm_prog.result) {
        (SemVal::Scalar { val: vc, .. }, SemVal::Scalar { val: vl, poison: pl }) => {
            let vl_m = map_l[vl.0 as usize];
            let pl_m = map_l[pl.0 as usize];
            ret_poison = g.or(ret_poison, pl_m);
            let vl_ty = g.ty(vl_m);
            let vc_cmp = coerce_bv(&mut g, *vc, vl_ty)?;
            g.bv_eq(vc_cmp, vl_m)
        }
        (SemVal::Tuple(cs), SemVal::Tuple(ls)) if cs.len() == ls.len() => {
            let mut acc = g.bool_const(true);
            for (c_el, l_el) in cs.iter().zip(ls.iter()) {
                let (vc, _) = c_el.as_scalar().ok_or("nested non-scalar Core tuple field")?;
                let (vl, pl) = l_el.as_scalar().ok_or("nested non-scalar LLVM tuple field")?;
                let vl_m = map_l[vl.0 as usize];
                let pl_m = map_l[pl.0 as usize];
                ret_poison = g.or(ret_poison, pl_m);
                let vl_ty = g.ty(vl_m);
                let vc_cmp = coerce_bv(&mut g, vc, vl_ty)?;
                let feq = g.bv_eq(vc_cmp, vl_m);
                acc = g.and(acc, feq);
            }
            acc
        }
        _ => {
            return Err(format!(
                "return shape mismatch between Core and LLVM for `{}`",
                f.id.0
            ));
        }
    };

    // Compare final symbolic byte-addressed DMA memory at EVERY written address across Core & LLVM!
    let mut dma_eq = g.bool_const(true);
    let mut memory_params = Vec::new();
    if !core_res.dma.writes.is_empty() || !llvm_dma.writes.is_empty() {
        let mapped_llvm_dma = DmaMem {
            writes: llvm_dma
                .writes
                .iter()
                .map(|event| event.remap(&map_l))
                .collect(),
            objects: Vec::new(),
            raw_epoch: llvm_dma.raw_epoch,
            induction_arenas: Vec::new(),
        };
        let mut check_addrs: Vec<NodeId> = Vec::new();
        let ranged = core_res.dma.writes.iter().chain(&mapped_llvm_dma.writes)
            .any(|event| !matches!(event, DmaWrite::Byte { .. }));
        if ranged {
            let index = merged_uf.next_param_idx;
            merged_uf.next_param_idx += 1;
            let watch = g.param(index, "dma-poststate-watch", SemTy::Bv(64));
            memory_params.push(SemParam { index, name: "dma-poststate-watch".into(), ty: SemTy::Bv(64), signed: false });
            check_addrs.push(watch);
        } else {
            for event in core_res.dma.writes.iter().chain(&mapped_llvm_dma.writes) {
                if let DmaWrite::Byte { address, .. } = event {
                    if !check_addrs.contains(address) { check_addrs.push(*address); }
                }
            }
        }
        for addr in check_addrs {
            let c_byte = core_res.dma.read_byte(&mut g, &mut merged_uf, addr)?;
            let l_byte = mapped_llvm_dma.read_byte(&mut g, &mut merged_uf, addr)?;
            let beq = g.bv_eq(c_byte, l_byte);
            dma_eq = g.and(dma_eq, beq);
        }
    }

    let uf_axioms = merged_uf.ackermann_axioms(&mut g);

    let not_ub = g.not(ub_l);
    let not_p = g.not(ret_poison);
    let wd = g.and(not_ub, not_p);
    let eq_all = g.and(ret_eq, dma_eq);
    let body_goal = g.and(wd, eq_all);
    let assumptions = g.and(core_res.input_domain, uf_axioms);
    let goal = g.implies(assumptions, body_goal);
    let mut sem_params: Vec<SemParam> = core_res.prog.params.into_iter().map(|(p, _)| p).collect();
    sem_params.extend(merged_uf.collect_sem_params(&g));
    sem_params.extend(memory_params);
    Ok(Obligation::new(
        format!("{}::tv(core->llvm)", f.id.0),
        format!("{CORE_TV_SEMANTICS_ID}+{LLVM_SEMANTICS_ID}"),
        ObligationKind::TranslationVal {
            fn_name: f.id.0.to_string(),
            stage: "core->llvm".to_string(),
        },
        sem_params,
        g,
        goal,
    ))
}

/// Import `src` graph into `dst`, substituting parameter indices `< param_nodes.len()`
/// with `param_nodes[index]` and preserving higher-index UF parameters verbatim.
fn import_graph_preserving_extra_params(
    dst: &mut SemGraph,
    src: &SemGraph,
    param_nodes: &[NodeId],
) -> Vec<NodeId> {
    use super::sem::SemOp;
    let mut map: Vec<NodeId> = Vec::with_capacity(src.len());
    for (op, _ty) in src.nodes() {
        let m = |id: NodeId| map[id.0 as usize];
        let mapped = match op {
            SemOp::Param { index, name, ty } => {
                if *index < param_nodes.len() {
                    param_nodes[*index]
                } else {
                    dst.param(*index, name.clone(), *ty)
                }
            }
            SemOp::BoolConst(b) => dst.bool_const(*b),
            SemOp::BvConst { width, bits } => dst.bv_const(*width, *bits),
            SemOp::FpConst { fmt, bits } => dst.fp_const(*fmt, *bits),
            SemOp::Not(a) => dst.not(m(*a)),
            SemOp::And(a, b) => dst.and(m(*a), m(*b)),
            SemOp::Or(a, b) => dst.or(m(*a), m(*b)),
            SemOp::Xor(a, b) => dst.xor(m(*a), m(*b)),
            SemOp::Iff(a, b) => dst.iff(m(*a), m(*b)),
            SemOp::Implies(a, b) => dst.implies(m(*a), m(*b)),
            SemOp::Ite(c, t, e) => dst.ite(m(*c), m(*t), m(*e)),
            SemOp::BvNot(a) => dst.bv_not(m(*a)),
            SemOp::BvNeg(a) => dst.bv_neg(m(*a)),
            SemOp::BvExtract { x, hi, lo } => dst.bv_extract(m(*x), *hi, *lo),
            SemOp::BvConcat(a, b) => dst.bv_concat(m(*a), m(*b)),
            SemOp::BvZExt { x, to } => dst.bv_zext(m(*x), *to),
            SemOp::BvSExt { x, to } => dst.bv_sext(m(*x), *to),
            SemOp::BvBitReverse(a) => dst.bv_bitreverse(m(*a)),
            SemOp::BvBSwap(a) => dst.bv_bswap(m(*a)),
            SemOp::BvCtPop(a) => dst.bv_ctpop(m(*a)),
            SemOp::BvCtlz(a) => dst.bv_ctlz(m(*a)),
            SemOp::BvCttz(a) => dst.bv_cttz(m(*a)),
            SemOp::BvAdd(a, b) => dst.bv_add(m(*a), m(*b)),
            SemOp::BvSub(a, b) => dst.bv_sub(m(*a), m(*b)),
            SemOp::BvMul(a, b) => dst.bv_mul(m(*a), m(*b)),
            SemOp::BvUDiv(a, b) => dst.bv_udiv(m(*a), m(*b)),
            SemOp::BvURem(a, b) => dst.bv_urem(m(*a), m(*b)),
            SemOp::BvSDiv(a, b) => dst.bv_sdiv(m(*a), m(*b)),
            SemOp::BvSRem(a, b) => dst.bv_srem(m(*a), m(*b)),
            SemOp::BvAnd(a, b) => dst.bv_and(m(*a), m(*b)),
            SemOp::BvOr(a, b) => dst.bv_or(m(*a), m(*b)),
            SemOp::BvXor(a, b) => dst.bv_xor(m(*a), m(*b)),
            SemOp::BvShl(a, b) => dst.bv_shl(m(*a), m(*b)),
            SemOp::BvLShr(a, b) => dst.bv_lshr(m(*a), m(*b)),
            SemOp::BvAShr(a, b) => dst.bv_ashr(m(*a), m(*b)),
            SemOp::BvFshl(a, b, s) => dst.bv_fshl(m(*a), m(*b), m(*s)),
            SemOp::BvFshr(a, b, s) => dst.bv_fshr(m(*a), m(*b), m(*s)),
            SemOp::BvEq(a, b) => dst.bv_eq(m(*a), m(*b)),
            SemOp::BvULt(a, b) => dst.bv_ult(m(*a), m(*b)),
            SemOp::BvULe(a, b) => dst.bv_ule(m(*a), m(*b)),
            SemOp::BvSLt(a, b) => dst.bv_slt(m(*a), m(*b)),
            SemOp::BvSLe(a, b) => dst.bv_sle(m(*a), m(*b)),
            SemOp::FpNeg(a) => dst.fp_neg(m(*a)),
            SemOp::FpAdd(a, b) => dst.fp_add(m(*a), m(*b)),
            SemOp::FpSub(a, b) => dst.fp_sub(m(*a), m(*b)),
            SemOp::FpMul(a, b) => dst.fp_mul(m(*a), m(*b)),
            SemOp::FpDiv(a, b) => dst.fp_div(m(*a), m(*b)),
            SemOp::FpCmp(p, a, b) => dst.fp_cmp(*p, m(*a), m(*b)),
            SemOp::FpToBvBits(a) => dst.fp_to_bv_bits(m(*a)),
            SemOp::BvBitsToFp(f, a) => dst.bv_bits_to_fp(*f, m(*a)),
            SemOp::BvToFpSigned(f, a) => dst.bv_to_fp_signed(*f, m(*a)),
            SemOp::BvToFpUnsigned(f, a) => dst.bv_to_fp_unsigned(*f, m(*a)),
            SemOp::FpToBvSigned(w, a) => dst.fp_to_bv_signed(*w, m(*a)),
            SemOp::FpToBvUnsigned(w, a) => dst.fp_to_bv_unsigned(*w, m(*a)),
            SemOp::FpToFp(f, a) => dst.fp_to_fp(*f, m(*a)),
            SemOp::FpUnary(u, a) => dst.fp_unary(*u, m(*a)),
            SemOp::FpCopySign(a, b) => dst.fp_copysign(m(*a), m(*b)),
            SemOp::FpFitsSigned(w, a) => dst.fp_fits_signed(*w, m(*a)),
            SemOp::FpFitsUnsigned(w, a) => dst.fp_fits_unsigned(*w, m(*a)),
            SemOp::FpIsNaN(a) => dst.fp_is_nan(m(*a)),
            SemOp::FpIsFinite(a) => dst.fp_is_finite(m(*a)),
            SemOp::BvClmul(a, b) => dst.bv_clmul(m(*a), m(*b)),
            SemOp::AesCore(k, a) => dst.aes_core(*k, m(*a)),
            SemOp::BvShuffle16(tbl, idx) => dst.bv_shuffle16(m(*tbl), m(*idx)),
            SemOp::BvCrc32c { acc, data, data_bits } => dst.bv_crc32c(m(*acc), m(*data), *data_bits),
        };
        map.push(mapped);
    }
    map
}

// =========================================================================
// Tail-Recursive Loop-Step Bisimulation (Inductive Loop Translation Validation)
// =========================================================================

#[crate::grows_stack]
fn core_has_self_tail_call(expr: &Core, self_id: &str) -> bool {
    match expr {
        Core::Let(_, _, _, body) => core_has_self_tail_call(body, self_id),
        Core::If(_, th, el) => {
            core_has_self_tail_call(&th.body, self_id) || core_has_self_tail_call(&el.body, self_id)
        }
        Core::App(head, _) => matches!(head.as_ref(), Core::Global(gid, _) if gid.0 == self_id),
        _ => false,
    }
}

struct CoreStep {
    done: NodeId,
    ret_val: NodeId,
    next_args: Vec<NodeId>,
}

#[allow(clippy::too_many_arguments)]
#[crate::grows_stack]
fn lower_core_tail_step(
    g: &mut SemGraph,
    expr: &Core,
    env: &HashMap<LocalId, NodeId>,
    self_id: &str,
    ret_ty: SemTy,
    param_tys: &[SemTy],
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>,
    llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable_callees: &HashSet<String>,
    word_bits: u16,
    uf: &mut UfRegistry,
) -> Result<CoreStep, String> {
    let mut visiting = HashSet::new();
    visiting.insert(self_id.to_string());
    match expr {
        Core::Let(lid, _, rhs, body) => {
            let rv = lower_core_expr_ext(
                g, rhs, env, prim_bodies, all_fns, llvm_sigs, inlinable_callees, &mut visiting, word_bits, uf, true,
            )?;
            let mut next = env.clone();
            next.insert(*lid, rv);
            lower_core_tail_step(
                g, body, &next, self_id, ret_ty, param_tys, prim_bodies, all_fns, llvm_sigs, inlinable_callees, word_bits, uf,
            )
        }
        Core::If(cond, th, el) => {
            let cv = lower_core_expr_ext(
                g, cond, env, prim_bodies, all_fns, llvm_sigs, inlinable_callees, &mut visiting, word_bits, uf, true,
            )?;
            let cb = coerce_bv(g, cv, SemTy::Bool)?;
            let ts = lower_core_tail_step(
                g, &th.body, env, self_id, ret_ty, param_tys, prim_bodies, all_fns, llvm_sigs, inlinable_callees, word_bits, uf,
            )?;
            let es = lower_core_tail_step(
                g, &el.body, env, self_id, ret_ty, param_tys, prim_bodies, all_fns, llvm_sigs, inlinable_callees, word_bits, uf,
            )?;
            let done = g.ite(cb, ts.done, es.done);
            let ret_val = g.ite(cb, ts.ret_val, es.ret_val);
            let mut next_args = Vec::with_capacity(param_tys.len());
            for (t_a, e_a) in ts.next_args.into_iter().zip(es.next_args.into_iter()) {
                next_args.push(g.ite(cb, t_a, e_a));
            }
            Ok(CoreStep { done, ret_val, next_args })
        }
        Core::App(head, args)
            if matches!(head.as_ref(), Core::Global(gid, _) if gid.0 == self_id) =>
        {
            if args.len() != param_tys.len() {
                return Err(format!("self-tail-call arity mismatch on `{self_id}`"));
            }
            let mut next_args = Vec::with_capacity(args.len());
            for (a, &pty) in args.iter().zip(param_tys.iter()) {
                let v = lower_core_expr_ext(
                    g, a, env, prim_bodies, all_fns, llvm_sigs, inlinable_callees, &mut visiting, word_bits, uf, true,
                )?;
                next_args.push(coerce_bv(g, v, pty)?);
            }
            let ret_zero = match ret_ty {
                SemTy::Bv(w) => g.bv_const(w, 0),
                _ => g.bv_const(64, 0),
            };
            Ok(CoreStep {
                done: g.bool_const(false),
                ret_val: ret_zero,
                next_args,
            })
        }
        other => {
            let rv = lower_core_expr_ext(
                g, other, env, prim_bodies, all_fns, llvm_sigs, inlinable_callees, &mut visiting, word_bits, uf, true,
            )?;
            let coerced = coerce_bv(g, rv, ret_ty)?;
            let next_zeros = param_tys
                .iter()
                .map(|&pty| match pty {
                    SemTy::Bv(w) => g.bv_const(w, 0),
                    _ => g.bv_const(64, 0),
                })
                .collect();
            Ok(CoreStep {
                done: g.bool_const(true),
                ret_val: coerced,
                next_args: next_zeros,
            })
        }
    }
}

fn sem_ty_to_llvm_str(ty: SemTy) -> String {
    match ty {
        SemTy::Bool => "i1".to_string(),
        SemTy::Bv(w) => format!("i{w}"),
        SemTy::Fp(super::sem::FpFmt::F32) => "float".to_string(),
        SemTy::Fp(super::sem::FpFmt::F64) => "double".to_string(),
    }
}

/// Cut the unique loop backedge `br label %header` in a tail-recursive LLVM function into
/// an acyclic single-step function returning `{ i1 done, <ret_ty> ret, <p0_ty> next0, ... }`.
/// Supports both alloca-slot parameter loops (Cinch seed codegen) and SSA `phi`-header loops.
fn extract_llvm_tail_loop_step(
    ir: &str,
    unit_name: &str,
) -> Result<(Vec<SemParam>, SemTy, String), String> {
    let (params, ret_ty, raw_lines) = extract_raw_llvm_fn(ir, unit_name)
        .ok_or_else(|| format!("emitted LLVM IR has no scalar `define` for `{unit_name}`"))?;
    let mut counter = 0usize;
    let inlined = inline_direct_calls(ir, raw_lines, &mut counter, 0)?;

    // Parse blocks to locate backedge `br label %header` and entry parameter slots/phis.
    let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
    let mut cur_lbl = "entry".to_string();
    let mut cur_ls: Vec<String> = Vec::new();
    let mut saw_lbl = false;
    for l in &inlined {
        let t = l.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(lbl) = t.strip_suffix(':') {
            if !lbl.contains(char::is_whitespace) {
                if saw_lbl || !cur_ls.is_empty() {
                    blocks.push((cur_lbl, std::mem::take(&mut cur_ls)));
                }
                cur_lbl = lbl.to_string();
                saw_lbl = true;
                continue;
            }
        }
        cur_ls.push(t.to_string());
    }
    blocks.push((cur_lbl, cur_ls));

    let lbl_idx: HashMap<String, usize> = blocks
        .iter()
        .enumerate()
        .map(|(i, (l, _))| (l.clone(), i))
        .collect();

    // Find backedge `(latch_idx -> header_idx)` where `header_idx <= latch_idx`.
    let mut backedge_header: Option<String> = None;
    for (bi, (_, ls)) in blocks.iter().enumerate() {
        if let Some(last) = ls.last() {
            if let Some(target) = last.trim().strip_prefix("br label %") {
                let target = target.trim();
                if let Some(&hi) = lbl_idx.get(target) {
                    if hi <= bi {
                        backedge_header = Some(target.to_string());
                        break;
                    }
                }
            }
        }
    }
    let header_lbl = backedge_header
        .ok_or_else(|| format!("no tail-loop backedge found in emitted LLVM for `{unit_name}`"))?;

    // Build step-tuple type `{ i1, <ret_ty>, <p0_ty>, ... }`.
    let ret_ty_s = sem_ty_to_llvm_str(ret_ty);
    let mut tuple_tys = vec!["i1".to_string(), ret_ty_s.clone()];
    for p in &params {
        tuple_tys.push(sem_ty_to_llvm_str(p.ty));
    }
    let step_struct_ty = format!("{{ {} }}", tuple_tys.join(", "));

    // Detect entry parameter alloca slots: `store <ty> %i, ptr %slot_i` in entry block.
    let mut param_slots: Vec<Option<String>> = vec![None; params.len()];
    if let Some((_, entry_ls)) = blocks.first() {
        for l in entry_ls {
            if let Some((_, val, slot, _)) = parse_store_inst(l) {
                if let Some(num) = val.strip_prefix('%').and_then(|s| s.parse::<usize>().ok()) {
                    if num < params.len() {
                        param_slots[num] = Some(slot);
                    }
                }
            }
        }
    }

    // Also check SSA `phi`-header loops: `header: %v = phi <ty> [ %i, %entry ], [ %next, %latch ]`.
    let mut phi_backedge_vals: Vec<Option<(String, String)>> = vec![None; params.len()];
    let mut header_phi_replacements: Vec<(String, String)> = Vec::new();
    let header_pos = lbl_idx[&header_lbl];
    for l in &blocks[header_pos].1 {
        if let Some((lhs, rhs)) = l.split_once('=') {
            let reg = lhs.trim();
            let rhs_t = rhs.trim();
            if rhs_t.starts_with("phi ") {
                if let Some(lb) = rhs_t.find('[') {
                    let pairs_str = &rhs_t[lb..];
                    let mut entry_val: Option<String> = None;
                    let mut latch_val: Option<String> = None;
                    for seg in pairs_str.split('[').skip(1) {
                        if let Some(rb) = seg.find(']') {
                            if let Some((v, bl)) = seg[..rb].rsplit_once(',') {
                                let v = v.trim().to_string();
                                let bl = bl.trim().trim_start_matches('%');
                                if let Some(&bi) = lbl_idx.get(bl) {
                                    if bi < header_pos {
                                        entry_val = Some(v);
                                    } else {
                                        latch_val = Some(v);
                                    }
                                }
                            }
                        }
                    }
                    if let (Some(ev), Some(lv)) = (entry_val, latch_val) {
                        if let Some(num) =
                            ev.strip_prefix('%').and_then(|s| s.parse::<usize>().ok())
                        {
                            if num < params.len() {
                                phi_backedge_vals[num] = Some((ev.clone(), lv));
                                header_phi_replacements.push((reg.to_string(), ev));
                            }
                        }
                    }
                }
            }
        }
    }

    let use_alloca_slots = param_slots.iter().all(|s| s.is_some());
    let use_phi_loop = !use_alloca_slots && phi_backedge_vals.iter().all(|s| s.is_some());
    if !use_alloca_slots && !use_phi_loop {
        return Err(format!(
            "cannot map loop-carried parameter state in `{unit_name}`"
        ));
    }

    // Rewrite blocks into an acyclic single-step fragment returning `step_struct_ty`:
    // - Each `ret <ty> <val>` becomes building `{ 1, <val>, 0, ... }` and returning it.
    // - Each backedge `br label %header` becomes loading/packing `{ 0, 0, next0, next1, ... }` and returning it.
    let mut rewritten: Vec<String> = Vec::new();
    let mut tmp_id = 0usize;
    for (bi, (blbl, blines)) in blocks.iter().enumerate() {
        rewritten.push(format!("{blbl}:"));
        for raw_l in blines {
            let mut l = raw_l.clone();
            if use_phi_loop && bi == header_pos && l.contains("= phi ") {
                if let Some((lhs, _)) = l.split_once('=') {
                    let reg = lhs.trim();
                    if header_phi_replacements.iter().any(|(r, _)| r == reg) {
                        continue;
                    }
                }
            }
            for (from, to) in &header_phi_replacements {
                l = replace_llvm_reg(&l, from, to);
            }
            if let Some(rest) = l.strip_prefix("ret ") {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 2 {
                    let rv = parts[1];
                    let t0 = format!("%__step_r{tmp_id}_0");
                    let t1 = format!("%__step_r{tmp_id}_1");
                    tmp_id += 1;
                    rewritten.push(format!(
                        "{t0} = insertvalue {step_struct_ty} zeroinitializer, i1 1, 0"
                    ));
                    rewritten.push(format!(
                        "{t1} = insertvalue {step_struct_ty} {t0}, {ret_ty_s} {rv}, 1"
                    ));
                    rewritten.push(format!("ret {step_struct_ty} {t1}"));
                    continue;
                }
            }
            if let Some(target) = l.strip_prefix("br label %") {
                if target.trim() == header_lbl && header_pos <= bi {
                    let mut cur = format!("%__step_c{tmp_id}_0");
                    tmp_id += 1;
                    rewritten.push(format!(
                        "{cur} = insertvalue {step_struct_ty} zeroinitializer, i1 0, 0"
                    ));
                    for (pi, p) in params.iter().enumerate() {
                        let pty_s = sem_ty_to_llvm_str(p.ty);
                        let next_val = if use_alloca_slots {
                            let slot = param_slots[pi].as_ref().unwrap();
                            let ld = format!("%__step_ld{tmp_id}");
                            tmp_id += 1;
                            rewritten.push(format!("{ld} = load {pty_s}, ptr {slot}"));
                            ld
                        } else {
                            let (_, lv) = phi_backedge_vals[pi].as_ref().unwrap();
                            let mut lv_r = lv.clone();
                            for (from, to) in &header_phi_replacements {
                                lv_r = replace_llvm_reg(&lv_r, from, to);
                            }
                            lv_r
                        };
                        let nxt = format!("%__step_c{tmp_id}_{}", pi + 2);
                        tmp_id += 1;
                        rewritten.push(format!(
                            "{nxt} = insertvalue {step_struct_ty} {cur}, {pty_s} {next_val}, {}",
                            pi + 2
                        ));
                        cur = nxt;
                    }
                    rewritten.push(format!("ret {step_struct_ty} {cur}"));
                    continue;
                }
            }
            rewritten.push(l);
        }
    }

    let ssa = acyclic_mem2reg(rewritten)?;
    Ok((params, ret_ty, ssa.join("\n")))
}

/// Build an inductive loop-step bisimulation `Obligation` for a self-tail-recursive scalar
/// function `f`, proving that one iteration of the emitted LLVM loop is UB-free, poison-free,
/// and bit-for-bit identical (termination flag, return value, and next loop-carried state) to
/// `Core` — soundly covering arbitrary iteration counts `0..∞` via kernel-checked LRAT!
pub fn build_tail_loop_bisimulation_obligation(
    f: &FnDef,
    ir: &str,
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>,
    word_bits: u16,
) -> Result<Obligation, String> {
    let mut g = SemGraph::new();
    let mut params = Vec::with_capacity(f.params.len());
    let mut param_tys = Vec::with_capacity(f.params.len());
    let mut env: HashMap<LocalId, NodeId> = HashMap::new();
    for (idx, pname) in f.params.iter().enumerate() {
        let cls = f.repr.params.get(idx).cloned().unwrap_or(Class::Raw);
        let ty = class_to_sem_ty(&cls)
            .ok_or_else(|| format!("non-scalar parameter class `{cls:?}` on `{}`", f.id.0))?;
        let node = g.param(idx, pname.clone(), ty);
        params.push((
            SemParam { index: idx, name: pname.clone(), ty, signed: true },
            node,
        ));
        param_tys.push(ty);
        env.insert(LocalId(idx), node);
    }
    let ret_ty = f
        .repr
        .result
        .as_ref()
        .and_then(class_to_sem_ty)
        .unwrap_or(SemTy::Bv(64));

    let mut uf = UfRegistry::new(f.params.len());
    let llvm_sigs = extract_llvm_fn_sigs(ir);
    let inlinable = extract_inlinable_llvm_callees(ir);
    let core_step = lower_core_tail_step(
        &mut g,
        &f.body,
        &env,
        &f.id.0,
        ret_ty,
        &param_tys,
        prim_bodies,
        all_fns,
        &llvm_sigs,
        &inlinable,
        word_bits,
        &mut uf,
    )?;

    let (llvm_params, llvm_ret, step_frag) = extract_llvm_tail_loop_step(ir, &f.id.0)?;
    if llvm_params.len() != params.len() {
        return Err(format!("tail-loop arity mismatch on `{}`", f.id.0));
    }
    let llvm_prog = lower_llvm_fragment(&step_frag, &llvm_params, llvm_ret)
        .map_err(|e| format!("lowering tail-loop step LLVM for `{}`: {e}", f.id.0))?;
    let SemVal::Tuple(ref fields) = llvm_prog.result else {
        return Err(format!("tail-loop step did not produce tuple on `{}`", f.id.0));
    };
    if fields.len() != 2 + params.len() {
        return Err(format!("tail-loop step tuple arity mismatch on `{}`", f.id.0));
    }

    let mut pnodes: Vec<NodeId> = Vec::with_capacity(params.len());
    for ((_, cn), lp) in params.iter().zip(llvm_params.iter()) {
        pnodes.push(coerce_bv(&mut g, *cn, lp.ty)?);
    }
    let map_l = import_graph_preserving_extra_params(&mut g, &llvm_prog.graph, &pnodes);
    let ub_l = map_l[llvm_prog.ub_cond.0 as usize];

    let (done_l_raw, done_lp) = fields[0].as_scalar().ok_or("non-scalar step done")?;
    let (ret_l_raw, ret_lp) = fields[1].as_scalar().ok_or("non-scalar step ret")?;
    let done_l = coerce_bv(&mut g, map_l[done_l_raw.0 as usize], SemTy::Bool)?;
    let ret_l = map_l[ret_l_raw.0 as usize];
    let mut any_poison = g.or(map_l[done_lp.0 as usize], map_l[ret_lp.0 as usize]);

    let mut next_eq = g.bool_const(true);
    for (i, &nc) in core_step.next_args.iter().enumerate() {
        let (nl_raw, nl_p) = fields[2 + i].as_scalar().ok_or("non-scalar step next")?;
        let nl = map_l[nl_raw.0 as usize];
        any_poison = g.or(any_poison, map_l[nl_p.0 as usize]);
        let nl_ty = g.ty(nl);
        let nc_c = coerce_bv(&mut g, nc, nl_ty)?;
        let eq_i = g.bv_eq(nc_c, nl);
        next_eq = g.and(next_eq, eq_i);
    }

    let same_done = g.iff(core_step.done, done_l);
    let ret_l_ty = g.ty(ret_l);
    let ret_c_cmp = coerce_bv(&mut g, core_step.ret_val, ret_l_ty)?;
    let same_ret = g.bv_eq(ret_c_cmp, ret_l);
    let when_done = g.implies(core_step.done, same_ret);
    let not_done = g.not(core_step.done);
    let when_cont = g.implies(not_done, next_eq);

    let not_ub = g.not(ub_l);
    let not_p = g.not(any_poison);
    let wd = g.and(not_ub, not_p);
    let branches_ok = g.and(when_done, when_cont);
    let step_ok = g.and(same_done, branches_ok);
    let goal = g.and(wd, step_ok);

    let sem_params: Vec<SemParam> = params.into_iter().map(|(p, _)| p).collect();
    Ok(Obligation::new(
        format!("{}::tv(core->llvm:loop-step)", f.id.0),
        format!("{CORE_TV_SEMANTICS_ID}+{LLVM_SEMANTICS_ID}"),
        ObligationKind::TranslationVal {
            fn_name: f.id.0.to_string(),
            stage: "core->llvm(loop-step)".to_string(),
        },
        sem_params,
        g,
        goal,
    ))
}

// =========================================================================
// Aggregate / `#[repr(C)]` / `FixedArray` Symbolic Memory Equivalence
// =========================================================================

/// Prove two LLVM fragments using local `#[repr(C)]` / `#[repr(value)]` struct or
/// `FixedArray` stack `alloca`/`getelementptr`/`load`/`store` operations are bounds-safe,
/// alignment-safe, UB/poison-free, and bit-for-bit identical via LRAT.
pub fn validate_llvm_memory_equiv(
    fn_name: &str,
    frag_before: &str,
    frag_after: &str,
    params: &[SemParam],
    ret_ty: SemTy,
) -> Result<Obligation, String> {
    let before_lines: Vec<String> = frag_before.lines().map(|s| s.trim().to_string()).collect();
    let after_lines: Vec<String> = frag_after.lines().map(|s| s.trim().to_string()).collect();
    let ssa_before = acyclic_mem2reg(before_lines)?.join("\n");
    let ssa_after = acyclic_mem2reg(after_lines)?.join("\n");

    let prog_a = lower_llvm_fragment(&ssa_before, params, ret_ty)
        .map_err(|e| format!("memory TV lhs `{fn_name}`: {e}"))?;
    let prog_b = lower_llvm_fragment(&ssa_after, params, ret_ty)
        .map_err(|e| format!("memory TV rhs `{fn_name}`: {e}"))?;

    let (va, pa) = prog_a.result.as_scalar().ok_or("non-scalar memory TV lhs")?;
    let (vb, pb) = prog_b.result.as_scalar().ok_or("non-scalar memory TV rhs")?;
    let mut g = prog_a.graph.clone();
    let pnodes: Vec<NodeId> = prog_a.params.iter().map(|(_, n)| *n).collect();
    let map_b = g.import_graph(&prog_b.graph, &pnodes);

    let ub_a = prog_a.ub_cond;
    let ub_b = map_b[prog_b.ub_cond.0 as usize];
    let vb_m = map_b[vb.0 as usize];
    let pb_m = map_b[pb.0 as usize];

    let not_ub_a = g.not(ub_a);
    let not_ub_b = g.not(ub_b);
    let not_ub = g.and(not_ub_a, not_ub_b);
    let not_pa = g.not(pa);
    let not_pb = g.not(pb_m);
    let not_p = g.and(not_pa, not_pb);
    let wd = g.and(not_ub, not_p);
    let eq = g.bv_eq(va, vb_m);
    let goal = g.and(wd, eq);
    Ok(Obligation::new(
        format!("{fn_name}::tv(mem-agg)"),
        LLVM_SEMANTICS_ID,
        ObligationKind::TranslationVal {
            fn_name: fn_name.to_string(),
            stage: "llvm-mem-agg".to_string(),
        },
        params.to_vec(),
        g,
        goal,
    ))
}

// =========================================================================
// Perceus RC / Drop-Insertion Safety Validator (`stage: "rc-safety"`)
// =========================================================================

fn classify_rc_call(line: &str) -> Option<(&'static str, String)> {
    let trimmed = line.trim();
    if !trimmed.contains("call ") {
        return None;
    }
    let kind = if trimmed.contains("@cinch.rc.dup.obj(")
        || trimmed.contains("@\"cinch.rc.dup.obj\"(")
        || trimmed.contains("@cinch.rc.dup.tobj(")
        || trimmed.contains("@\"cinch.rc.dup.tobj\"(")
        || trimmed.contains("@cinch_dup(")
        || trimmed.contains("@cinch_dup_mt(")
    {
        "dup"
    } else if trimmed.contains("@cinch.rc.drop.obj(")
        || trimmed.contains("@\"cinch.rc.drop.obj\"(")
        || trimmed.contains("@cinch.rc.drop.tobj(")
        || trimmed.contains("@\"cinch.rc.drop.tobj\"(")
        || trimmed.contains("@cinch_drop(")
        || trimmed.contains("@cinch_drop_slow(")
        || trimmed.contains("@cinch_drop_mt(")
        || trimmed.contains("@cinch_free(")
        || trimmed.contains("@cinch_frame_release(")
    {
        "drop"
    } else {
        return None;
    };
    let lparen = trimmed.find('(')?;
    let rparen = trimmed.rfind(')')?;
    let arg_str = trimmed[lparen + 1..rparen].trim();
    let first_arg = arg_str.split(',').next()?.trim();
    let reg = first_arg.split_whitespace().last()?.to_string();
    Some((kind, reg))
}

/// Audit a single emitted LLVM function for Perceus RC / drop-insertion safety:
/// verifies balanced `@cinch.rc.dup.*` / `@cinch.rc.drop.*` / `@cinch_free` /
/// `@cinch_frame_release` ownership across CFG paths, rejecting double-free,
/// use-after-free, unbalanced branch drops, and RC leaks.
pub fn validate_fn_rc_safety(fn_name: &str, ir: &str) -> Result<TvFunctionReport, String> {
    let needle = format!("@\"{fn_name}\"(");
    let mut lines = ir.lines();
    let header = lines
        .find(|l| l.starts_with("define ") && l.contains(&needle))
        .ok_or_else(|| format!("emitted LLVM IR has no `define` for `{fn_name}`"))?;

    let at_pos = header.find(&needle).unwrap_or(0);
    let lparen = at_pos + needle.len().saturating_sub(1);
    let rparen = find_matching_rparen(header, lparen).unwrap_or(header.len());
    let mut param_regs: Vec<String> = Vec::new();
    if lparen < rparen {
        for item in header[lparen + 1..rparen].split(',') {
            if let Some(p) = item.split_whitespace().last() {
                if p.starts_with('%') {
                    param_regs.push(p.to_string());
                }
            }
        }
    }

    // Parse blocks inside the function body.
    let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
    let mut cur_lbl = "entry".to_string();
    let mut cur_ls: Vec<String> = Vec::new();
    let mut saw_lbl = false;
    for raw in lines {
        let t = raw.trim();
        if t == "}" {
            break;
        }
        if t.is_empty() || t.starts_with(';') {
            continue;
        }
        if let Some(lbl) = t.strip_suffix(':') {
            if !lbl.contains(char::is_whitespace) {
                if saw_lbl || !cur_ls.is_empty() {
                    blocks.push((cur_lbl, std::mem::take(&mut cur_ls)));
                }
                cur_lbl = lbl.to_string();
                saw_lbl = true;
                continue;
            }
        }
        cur_ls.push(t.to_string());
    }
    blocks.push((cur_lbl, cur_ls));

    // Check if the function uses any Perceus RC ops.
    let mut total_dups = 0usize;
    let mut total_drops = 0usize;
    for (_, ls) in &blocks {
        for l in ls {
            if let Some((k, _)) = classify_rc_call(l) {
                if k == "dup" {
                    total_dups += 1;
                } else {
                    total_drops += 1;
                }
            }
        }
    }
    if total_dups == 0 && total_drops == 0 {
        return Err("no Perceus RC operations in function".to_string());
    }

    // Build CFG predecessor edges and topological order (skipping backedges for initial pass).
    let lbl_idx: HashMap<String, usize> = blocks
        .iter()
        .enumerate()
        .map(|(i, (l, _))| (l.clone(), i))
        .collect();
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); blocks.len()];
    for (bi, (_, ls)) in blocks.iter().enumerate() {
        if let Some(term) = ls.last() {
            for target in parse_branch_targets(term) {
                if let Some(&ti) = lbl_idx.get(&target) {
                    if ti > bi {
                        preds[ti].push(bi);
                    }
                }
            }
        }
    }

    // Abstract state per block exit using an ownership-count interval `[lo, hi]`
    // per canonical handle:
    // - `lo` is the minimum remaining local refcount (assuming every non-RC call consumes 1 ref),
    // - `hi` is the maximum remaining local refcount (assuming every non-RC call borrows 0 refs).
    // This soundly catches definite double-free (`hi <= 0` on drop), definite use-after-free
    // (`hi <= 0` on dup/use/ret), definite RC leaks (`lo > 0` at ret), and definite unbalanced
    // branch drops (`hi1 == 0 && lo2 > 0`) with zero false positives across borrowed vs owned calls!
    #[derive(Clone, Default)]
    struct RcState {
        reg_handle: HashMap<String, String>,
        slot_handle: HashMap<String, String>,
        rc: HashMap<String, (i32, i32)>,
        touched: HashSet<String>,
    }

    let mut init = RcState::default();
    for p in &param_regs {
        init.reg_handle.insert(p.clone(), p.clone());
        init.rc.insert(p.clone(), (1, 1));
    }

    // Collect local stack `alloca` registers so we distinguish local slot aliases
    // (`store %h, ptr %alloca_slot`) from heap field stores (`store %h, ptr %gep` -> ownership transfer).
    let mut local_allocas: HashSet<String> = HashSet::new();
    for (_, ls) in &blocks {
        for l in ls {
            if let Some((lhs, rhs)) = l.split_once('=') {
                if rhs.trim().starts_with("alloca ") {
                    local_allocas.insert(lhs.trim().to_string());
                }
            }
        }
    }

    let mut exit_states: Vec<Option<RcState>> = vec![None; blocks.len()];
    let mut violations: Vec<String> = Vec::new();

    for bi in 0..blocks.len() {
        let mut st = if bi == 0 {
            init.clone()
        } else {
            let mut merged: Option<RcState> = None;
            for &pi in &preds[bi] {
                if let Some(ref ps) = exit_states[pi] {
                    match &mut merged {
                        None => merged = Some(ps.clone()),
                        Some(m) => {
                            for h in m.touched.union(&ps.touched) {
                                let (lo1, hi1) = m.rc.get(h).copied().unwrap_or((1, 1));
                                let (lo2, hi2) = ps.rc.get(h).copied().unwrap_or((1, 1));
                                if (hi1 == 0 && lo2 > 0) || (hi2 == 0 && lo1 > 0) {
                                    violations.push(format!(
                                        "block `{}`: unbalanced branch RC on `{h}` ([{lo1},{hi1}] vs [{lo2},{hi2}])",
                                        blocks[bi].0
                                    ));
                                }
                                m.rc.insert(h.clone(), (lo1.min(lo2), hi1.max(hi2)));
                            }
                            for (k, v) in &ps.reg_handle {
                                m.reg_handle.entry(k.clone()).or_insert_with(|| v.clone());
                            }
                            for (k, v) in &ps.slot_handle {
                                m.slot_handle.entry(k.clone()).or_insert_with(|| v.clone());
                            }
                            for h in &ps.touched {
                                m.touched.insert(h.clone());
                            }
                        }
                    }
                }
            }
            merged.unwrap_or_else(|| init.clone())
        };

        for line in &blocks[bi].1 {
            if let Some((kind, arg_reg)) = classify_rc_call(line) {
                let was_tracked = st.reg_handle.contains_key(&arg_reg);
                let handle = st
                    .reg_handle
                    .get(&arg_reg)
                    .cloned()
                    .unwrap_or_else(|| {
                        st.reg_handle.insert(arg_reg.clone(), arg_reg.clone());
                        arg_reg.clone()
                    });
                st.touched.insert(handle.clone());
                // An untracked register (e.g. loaded from a static global dictionary or borrowed field)
                // holds 0 local refs prior to `dup` (`(0, 1)`), or 1 ref prior to `drop` (`(1, 1)`).
                let init_rc = if !was_tracked && kind == "dup" { (0, 1) } else { (1, 1) };
                let (lo, hi) = st.rc.entry(handle.clone()).or_insert(init_rc);
                if kind == "dup" {
                    if *hi <= 0 {
                        violations.push(format!(
                            "block `{}`: use-after-free on `dup` of `{handle}` (rc=[{},{}])",
                            blocks[bi].0, *lo, *hi
                        ));
                    } else {
                        *lo += 1;
                        *hi += 1;
                    }
                } else if *hi <= 0 {
                    violations.push(format!(
                        "block `{}`: double-free / over-release on `drop` of `{handle}` (rc=[{},{}])",
                        blocks[bi].0, *lo, *hi
                    ));
                } else {
                    *lo = (*lo - 1).max(0);
                    *hi -= 1;
                }
                continue;
            }

            if let Some((_, val, slot, _)) = parse_store_inst(line) {
                if let Some(h) = st.reg_handle.get(&val).cloned() {
                    if st.touched.contains(&h) && st.rc.get(&h).map(|(_, hi)| *hi).unwrap_or(1) <= 0 {
                        violations.push(format!(
                            "block `{}`: use-after-free storing dropped handle `{h}` into `{slot}`",
                            blocks[bi].0
                        ));
                    }
                    if local_allocas.contains(&slot) {
                        st.slot_handle.insert(slot, h);
                    } else if st.touched.contains(&h) {
                        // Storing into a heap object / closure field transfers 1 ownership unit.
                        let (lo, _) = st.rc.entry(h).or_insert((1, 1));
                        *lo = (*lo - 1).max(0);
                    }
                }
                continue;
            }

            // Void non-RC call (`call void @foo(...)`): check args for use-after-free and allow ownership transfer.
            if !line.contains('=') && line.contains("call ") {
                if let (Some(lp), Some(rp)) = (line.find('('), line.rfind(')')) {
                    for item in line[lp + 1..rp].split(',') {
                        if let Some(arg) = item.split_whitespace().last() {
                            if let Some(h) = st.reg_handle.get(arg).cloned() {
                                if st.touched.contains(&h) {
                                    let (lo, hi) = st.rc.entry(h.clone()).or_insert((1, 1));
                                    if *hi <= 0 {
                                        violations.push(format!(
                                            "block `{}`: use-after-free passing dropped handle `{h}` to call",
                                            blocks[bi].0
                                        ));
                                    } else {
                                        *lo = (*lo - 1).max(0);
                                    }
                                }
                            }
                        }
                    }
                }
                continue;
            }

            if let Some(rest) = line.strip_prefix("ret ") {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 2 {
                    let rreg = parts[1];
                    if let Some(h) = st.reg_handle.get(rreg).cloned() {
                        if st.touched.contains(&h) {
                            let (lo, hi) = st.rc.entry(h.clone()).or_insert((1, 1));
                            if *hi <= 0 {
                                violations.push(format!(
                                    "block `{}`: use-after-free returning dropped handle `{h}`",
                                    blocks[bi].0
                                ));
                            } else {
                                *lo = (*lo - 1).max(0);
                                *hi -= 1;
                            }
                        }
                    }
                }
                for h in &st.touched {
                    let (lo, _) = st.rc.get(h).copied().unwrap_or((0, 0));
                    if lo > 0 {
                        violations.push(format!(
                            "block `{}`: RC leak on `{h}` at `ret` (remaining min rc={lo})",
                            blocks[bi].0
                        ));
                    }
                }
                continue;
            }

            if let Some((lhs, rhs)) = line.split_once('=') {
                let dst = lhs.trim().to_string();
                let rhs_t = rhs.trim();
                if let Some((_, slot, _)) = parse_load_inst(rhs_t) {
                    if let Some(h) = st.slot_handle.get(&slot).cloned() {
                        st.reg_handle.insert(dst, h);
                    }
                    continue;
                }
                if rhs_t.starts_with("inttoptr ") || rhs_t.starts_with("bitcast ") {
                    let toks: Vec<&str> = rhs_t.split_whitespace().collect();
                    if let Some(&src) = toks.get(2) {
                        if let Some(h) = st.reg_handle.get(src).cloned() {
                            if st.touched.contains(&h)
                                && st.rc.get(&h).map(|(_, hi)| *hi).unwrap_or(1) <= 0
                            {
                                violations.push(format!(
                                    "block `{}`: use-after-free dereferencing dropped handle `{h}`",
                                    blocks[bi].0
                                ));
                            }
                            st.reg_handle.insert(dst, h);
                        }
                    }
                    continue;
                }
                if rhs_t.contains("call ") {
                    if let (Some(lp), Some(rp)) = (rhs_t.find('('), rhs_t.rfind(')')) {
                        for item in rhs_t[lp + 1..rp].split(',') {
                            if let Some(arg) = item.split_whitespace().last() {
                                if let Some(h) = st.reg_handle.get(arg).cloned() {
                                    if st.touched.contains(&h) {
                                        let (lo, hi) = st.rc.entry(h.clone()).or_insert((1, 1));
                                        if *hi <= 0 {
                                            violations.push(format!(
                                                "block `{}`: use-after-free passing dropped handle `{h}` to call",
                                                blocks[bi].0
                                            ));
                                        } else {
                                            // Callee may consume 1 owned ref OR borrow 0 refs.
                                            *lo = (*lo - 1).max(0);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    st.reg_handle.insert(dst.clone(), dst.clone());
                    st.rc.insert(dst, (1, 1));
                    continue;
                }
            }
        }

        exit_states[bi] = Some(st);
    }

    if violations.is_empty() {
        Ok(TvFunctionReport {
            fn_name: fn_name.to_string(),
            stage: "rc-safety".to_string(),
            status: "verified".to_string(),
            details: format!(
                "balanced Perceus RC across {} block(s) ({total_dups} dup, {total_drops} drop)",
                blocks.len()
            ),
        })
    } else {
        Ok(TvFunctionReport {
            fn_name: fn_name.to_string(),
            stage: "rc-safety".to_string(),
            status: "disproved".to_string(),
            details: violations.join("; "),
        })
    }
}

/// Audit all emitted LLVM functions matching `user_module_prefix` that perform Perceus RC ops.
pub fn validate_module_rc_safety(ir: &str, user_module_prefix: &str) -> Vec<TvFunctionReport> {
    let mut reports = Vec::new();
    for line in ir.lines() {
        if !line.starts_with("define ") {
            continue;
        }
        let Some(at_q) = line.find("@\"") else { continue };
        let after = &line[at_q + 2..];
        let Some(end_q) = after.find('"') else { continue };
        let fname = &after[..end_q];
        if !fname.starts_with(user_module_prefix)
            || fname.ends_with(".app")
            || fname.ends_with(".exit")
            || fname.ends_with(".wrap")
        {
            continue;
        }
        if let Ok(rep) = validate_fn_rc_safety(fname, ir) {
            reports.push(rep);
        }
    }
    reports
}

/// One selected inline `llvm` prim body and the checked ABI that carries it
/// between canonical slots. These are the `PrimPlan` fields codegen's
/// `prim_arg_bridge`/`prim_res_bridge` and the compile-time evaluator read.
#[derive(Debug)]
pub struct PrimBody {
    pub unit: String,
    /// The fragment's parameters at their declared widths and signedness.
    pub params: Vec<SemParam>,
    /// The fragment's declared result width.
    pub result: SemTy,
    pub abi_args: Vec<crate::core::PrimAbiTy>,
    pub abi_result: crate::core::PrimAbiTy,
    pub result_bool: bool,
    pub fragment: String,
}

impl PrimBody {
    /// `fragment` run under `plan`'s ABI, or `None` unless every argument and
    /// the result is an integer scalar.
    pub fn from_plan(plan: &crate::core::PrimPlan, fragment: &str) -> Option<Self> {
        let params = plan.args.iter().enumerate()
            .map(|(index, abi)| prim_abi_to_sem_ty(abi)
                .map(|(ty, signed)| SemParam { index, name: format!("p{index}"), ty, signed }))
            .collect::<Option<Vec<_>>>()?;
        let (result, _) = prim_abi_to_sem_ty(&plan.res)?;
        Some(Self { unit: plan.unit.clone(), params, result, abi_args: plan.args.clone(),
            abi_result: plan.res.clone(), result_bool: plan.res_bool, fragment: fragment.to_owned() })
    }

    /// Whether a result narrower than the slot sign-extends into it.
    pub fn result_signed(&self) -> bool {
        matches!(self.abi_result, crate::core::PrimAbiTy::Int { signed: true, .. })
    }
}

/// Selected inline `llvm` prim bodies by unit name.
pub type PrimBodies = HashMap<String, std::sync::Arc<PrimBody>>;

/// Extract selected `llvm` prim bodies from a checked `Program` for inlining during Core TV.
pub fn collect_program_prim_bodies(program: &Program) -> PrimBodies {
    program.prims.iter().filter_map(|plan| {
        let body = plan.bodies.get(plan.selected).filter(|body| body.family == "llvm" && !body.trusted)?;
        let body = PrimBody::from_plan(plan, &body.fragment)?;
        Some((plan.unit.clone(), std::sync::Arc::new(body)))
    }).collect()
}

fn prim_abi_to_sem_ty(ty: &crate::core::PrimAbiTy) -> Option<(SemTy, bool)> {
    use crate::core::PrimAbiTy;
    match ty {
        PrimAbiTy::Int { bits, signed } => Some((SemTy::Bv(*bits as u16), *signed)),
        PrimAbiTy::F32 | PrimAbiTy::F64 | PrimAbiTy::Ptr | PrimAbiTy::Unit => None,
    }
}

/// Validate all pure scalar, interprocedural, tail-recursive, and RC-managed user functions
/// in a `Program` against emitted LLVM IR (returning per-function verification reports).
pub fn validate_program_codegen(
    program: &Program,
    ir: &str,
    user_module_prefix: &str,
) -> Vec<TvFunctionReport> {
    validate_program_codegen_for_word_bits(program, ir, user_module_prefix, 64)
}

/// Target-width-aware version of [`validate_program_codegen`].
pub fn validate_program_codegen_for_word_bits(
    program: &Program,
    ir: &str,
    user_module_prefix: &str,
    word_bits: u16,
) -> Vec<TvFunctionReport> {
    let prim_bodies = collect_program_prim_bodies(program);
    let llvm_sigs = extract_llvm_fn_sigs(ir);
    let inlinable = extract_inlinable_llvm_callees(ir);
    let all_fns: HashMap<String, &FnDef> = program
        .fns
        .iter()
        .filter(|f| f.ctor.is_none())
        .map(|f| (f.id.0.to_string(), f))
        .collect();
    let ctor_tags: HashMap<String, u64> = program
        .fns
        .iter()
        .filter_map(|f| match f.ctor {
            Some((tag, 0)) => Some((f.id.0.to_string(), tag as u64)),
            _ => None,
        })
        .collect();
    let pod = PodContext {
        layouts: &program.value_layouts,
        ctor_tags: &ctor_tags,
        source: None,
        production: None,
        invocation: None,
        proof_site: None,
        proof_owner: None,
        joins: None,
        output: None,
    };
    let mut engine = VerifierEngine::default_engine(Policy::jpl_strict());
    let mut reports = Vec::new();
    for f in &program.fns {
        if !f.id.0.starts_with(user_module_prefix) || f.prim.is_some() || f.ctor.is_some() {
            continue;
        }
        let stage_name = if core_has_self_tail_call(&f.body, &f.id.0) {
            "core->llvm(loop-step)"
        } else {
            "core->llvm"
        };
        match build_core_vs_llvm_obligation_with_sigs(f, ir, &prim_bodies, &all_fns, &llvm_sigs, &inlinable, pod, word_bits) {
            Ok(ob) => {
                let rep = engine.verify(&ob);
                let (status, details) = match rep.status {
                    VerificationStatus::Verified { receipt, .. } => {
                        ("verified".to_string(), format!("{}: {}", receipt.checker_id, receipt.details))
                    }
                    VerificationStatus::Disproved { counterexample, .. } => {
                        ("disproved".to_string(), counterexample.summary)
                    }
                    VerificationStatus::RejectedByPolicy { reason, .. } => {
                        ("rejected".to_string(), reason)
                    }
                    VerificationStatus::Unverified { reasons } => {
                        ("open".to_string(), reasons.join("; "))
                    }
                };
                reports.push(TvFunctionReport {
                    fn_name: f.id.0.to_string(),
                    stage: stage_name.to_string(),
                    status,
                    details,
                });
            }
            Err(reason) => {
                reports.push(TvFunctionReport {
                    fn_name: f.id.0.to_string(),
                    stage: stage_name.to_string(),
                    status: "skipped".to_string(),
                    details: reason,
                });
            }
        }
    }
    reports.extend(validate_module_rc_safety(ir, user_module_prefix));
    reports
}

#[cfg(test)]
mod source_context_tests {
    use super::*;
    #[test]
    fn native_conditional_saved_values_preserve_both_branch_identities() {
        let mut graph = SemGraph::new();
        let condition = graph.param(0, "actual-choice", SemTy::Bool);
        let choice = |condition, yes, no| CoreVal::Conditional {
            condition, yes: Box::new(CoreVal::PhysicalTask(yes)),
            no: Box::new(CoreVal::PhysicalTask(no)),
        };
        let original = choice(condition, 0, 1);
        let same = physical_backedge_argument(&mut graph, &original, &choice(condition, 0, 1)).unwrap();
        assert!(matches!(graph.op(same), super::super::sem::SemOp::BoolConst(true)));
        for changed in [choice(condition, 1, 0), choice(condition, 0, 2)] {
            let same = physical_backedge_argument(&mut graph, &original, &changed).unwrap();
            assert!(matches!(graph.op(same), super::super::sem::SemOp::BoolConst(false)));
        }
        let other_condition = graph.not(condition);
        assert!(physical_backedge_argument(&mut graph, &original, &choice(other_condition, 0, 1)).is_err());
        let wrong_producer = CoreVal::Conditional { condition,
            yes: Box::new(CoreVal::PhysicalScope(0)), no: Box::new(CoreVal::PhysicalTask(1)) };
        assert!(physical_backedge_argument(&mut graph, &original, &wrong_producer).is_err());
    }


    #[test]
    fn native_effect_query_preserves_symbolic_ambient_control() {
        use crate::core::EvOp;
        let mut graph = SemGraph::new();
        let mut registry = UfRegistry::new(0);
        let dummy = CoreVal::Scalar(graph.bv_const(64, 0));
        let first = lower_core_effect_control(&mut graph, EvOp::IsYielding,
            Class::Raw, std::slice::from_ref(&dummy), &mut registry).unwrap().as_scalar().unwrap();
        let state = registry.effect_control.unwrap();
        assert!(matches!(graph.op(state.yielding), super::super::sem::SemOp::Param { .. }));
        assert!(matches!(graph.op(first), super::super::sem::SemOp::Ite(flag, _, _)
            if *flag == state.yielding));
        assert!(registry.world_facts.is_empty(), "a query cannot assume initial idle");
        let again = lower_core_effect_control(&mut graph, EvOp::IsYielding,
            Class::Raw, std::slice::from_ref(&dummy), &mut registry).unwrap().as_scalar().unwrap();
        assert_eq!(first, again, "queries observe the same fiber state");
        assert_eq!(registry.calls.len(), 1, "do not mint a fresh query result");
        assert!(lower_core_effect_control(&mut graph, EvOp::IsYielding,
            Class::Raw, &[], &mut registry).is_err());
        let invalid = CoreVal::Scalar(graph.bv_const(64, 1));
        assert!(lower_core_effect_control(&mut graph, EvOp::IsYielding,
            Class::Raw, &[invalid], &mut registry).is_err());
        assert!(lower_core_effect_control(&mut graph, EvOp::IsYielding,
            Class::Obj, &[dummy], &mut registry).is_err());
    }

    #[test]
    fn same_world_interference_keeps_history_but_refuses_a_later_unclosed_read() {
        let mut graph = SemGraph::new();
        let mut registry = UfRegistry::new(0);
        let mut memory = DmaMem::default();
        let reach = graph.bool_const(true);
        let address = graph.bv_const(64, 4096);
        let old = graph.bv_const(8, 77);
        memory.store(&mut graph, reach, address, old, 8).unwrap();
        let prestate = memory.writes.len();
        let saved = memory.read_byte(&mut graph, &mut registry, address).unwrap();
        memory.writes.push(DmaWrite::InterferenceBarrier { reach });
        assert!(memory.read_byte(&mut graph, &mut registry, address).is_err());
        assert!(registry.calls.iter().all(|(name, _, _, _)| name == "__dma_init_byte"),
            "a barrier cannot create a fresh memory function");
        assert_eq!(saved, old, "the already captured scalar remains its historical value");
        assert_eq!(memory.read_byte_before(&mut graph, &mut registry, address, prestate).unwrap(), saved);
        assert_eq!(memory.writes.len(), prestate + 1, "interference never deletes the earlier world");
    }

    #[test]
    fn same_world_interference_false_transition_preserves_the_existing_world() {
        let mut graph = SemGraph::new();
        let mut registry = UfRegistry::new(0);
        let mut memory = DmaMem::default();
        let address = graph.bv_const(64, 8192);
        let before = memory.read_byte(&mut graph, &mut registry, address).unwrap();
        let reach = graph.bool_const(false);
        memory.writes.push(DmaWrite::InterferenceBarrier { reach });
        assert_eq!(memory.read_byte(&mut graph, &mut registry, address).unwrap(), before);
    }

    #[test]
    fn same_world_interference_actual_overwrite_restores_only_that_byte() {
        let mut graph = SemGraph::new();
        let mut registry = UfRegistry::new(0);
        let mut memory = DmaMem::default();
        let reach = graph.bool_const(true);
        memory.writes.push(DmaWrite::InterferenceBarrier { reach });
        let address = graph.bv_const(64, 12288);
        let value = graph.bv_const(8, 42);
        memory.store(&mut graph, reach, address, value, 8).unwrap();
        assert_eq!(memory.read_byte(&mut graph, &mut registry, address).unwrap(), value);
        let other = graph.bv_const(64, 12289);
        assert!(memory.read_byte(&mut graph, &mut registry, other).is_err());
    }

    fn prove_domain(
        ty: Ty,
        word_bits: u16,
        property: impl FnOnce(&mut SemGraph, NodeId) -> NodeId,
    ) -> VerificationStatus {
        let mut graph = SemGraph::new();
        let value = graph.param(0, "source-slot", SemTy::Bv(64));
        let domain = source_scalar_domain(&mut graph, value, &ty, word_bits).unwrap();
        let property = property(&mut graph, value);
        let goal = graph.implies(domain, property);
        let obligation = Obligation::new(
            "actual-source-carrier-domain", CORE_TV_SEMANTICS_ID,
            ObligationKind::Refinement { description: format!("source carrier {ty:?}") },
            vec![SemParam { index: 0, name: "source-slot".into(), ty: SemTy::Bv(64), signed: false }],
            graph, goal,
        );
        VerifierEngine::default_engine(Policy::jpl_strict()).verify(&obligation).status
    }

    #[test]
    fn actual_scalar_domains_have_real_kernel_proofs_and_counterexamples() {
        let unsigned = prove_domain(Ty::Prim(Scalar::U8), 64, |g, value| {
            let maximum = g.bv_const(64, 255);
            g.bv_ule(value, maximum)
        });
        assert!(matches!(unsigned, VerificationStatus::Verified { .. }), "{unsigned:?}");
        let wrong_unsigned = prove_domain(Ty::Prim(Scalar::U8), 64, |g, value| {
            let wrong_maximum = g.bv_const(64, 254);
            g.bv_ule(value, wrong_maximum)
        });
        assert!(matches!(wrong_unsigned, VerificationStatus::Disproved { .. }), "{wrong_unsigned:?}");
        let signed = prove_domain(Ty::Prim(Scalar::I8), 64, |g, value| {
            let zero = g.bv_const(64, 0);
            let result = lower_core_primop(g, PrimOp::Arith {
                ty: Scalar::I8, op: crate::core::ArithOp::Add,
                mode: crate::core::ArithMode::Wrapping,
            }, &[value, zero], 64).unwrap();
            g.bv_eq(result, value)
        });
        assert!(matches!(signed, VerificationStatus::Verified { .. }), "{signed:?}");
        let wrong_signed = prove_domain(Ty::Prim(Scalar::I8), 64, |g, value| {
            let low = g.bv_extract(value, 7, 0);
            let unsigned = g.bv_zext(low, 64);
            g.bv_eq(value, unsigned)
        });
        assert!(matches!(wrong_signed, VerificationStatus::Disproved { .. }), "{wrong_signed:?}");
    }

    #[test]
    fn pointer_sized_scalar_domains_use_the_selected_target() {
        for word_bits in [32, 64] {
            let status = prove_domain(Ty::Prim(Scalar::Usize), word_bits, |g, value| {
                let maximum = g.bv_const(64, u128::from(u32::MAX));
                g.bv_ule(value, maximum)
            });
            if word_bits == 32 {
                assert!(matches!(status, VerificationStatus::Verified { .. }), "{status:?}");
            } else {
                assert!(matches!(status, VerificationStatus::Disproved { .. }), "{status:?}");
            }
        }
    }

    #[test]
    fn unicode_and_unknown_carriers_are_not_raw_words() {
        let status = prove_domain(Ty::Prim(Scalar::Char), 64, |g, value| {
            let first = g.bv_const(64, 0xd800);
            let last = g.bv_const(64, 0xdfff);
            let below = g.bv_ult(value, first);
            let above = g.bv_ult(last, value);
            g.or(below, above)
        });
        assert!(matches!(status, VerificationStatus::Verified { .. }), "{status:?}");
        let mut graph = SemGraph::new();
        let value = graph.param(0, "not-a-byte-authority", SemTy::Bv(64));
        for ty in [Ty::Bytes, Ty::Adt("Pretend.U8".into(), Vec::new()), Ty::Prim(Scalar::F32)] {
            assert!(source_scalar_domain(&mut graph, value, &ty, 64).is_err(), "{ty:?}");
        }
        assert!(lower_core_primop(&mut graph, PrimOp::Cmp {
            ty: Scalar::F32, op: CmpOp::Eq,
        }, &[value, value], 64).is_err());
    }

    #[test]
    fn same_checked_source_context_drives_assertions_and_rejects_missing_authorities() {
        // Elaborating the complete embedded prelude uses the compiler's large
        // stack; keep this fixture independent of the test runner's stack.
        std::thread::Builder::new().stack_size(64 * 1024 * 1024)
            .spawn(assert_source_context).unwrap().join().unwrap();
    }

    fn assert_source_context() {
        let prelude = crate::driver::parse_prelude(&[]).unwrap();
        let check = |source: &str| {
            let parsed = crate::driver::parse_source(source, "Main.cinch",
                &prelude.base, &prelude.exported_fixities).unwrap();
            crate::check::check_program_multi_full_with_source(&prelude.modules, &parsed.modules,
                &HashMap::new(), &crate::check::StagingCx::default(), &[],
                &crate::core::TargetProfile::native()).unwrap().0
        };
        let checked = check(concat!(
            "module Main where\n",
            "  one :: Bool -> U32\n  one flag = 1\n",
            "  forward :: Bool -> U32\n  forward flag = one flag\n",
            "  wrong :: Bool -> U32\n  wrong flag = 0\n",
            "  wrongResult :: Bool -> U64\n  wrongResult flag = 1\n",
            "  bytesClaim :: Bytes -> U32\n  bytesClaim buffer = 1\n",
            "  data Impostor where\n    IZero :: Impostor\n    ISucc :: Impostor -> Impostor\n",
            "  impostorClaim :: Impostor -> U32\n  impostorClaim buffer = 1\n",
            "  mixed :: I64 -> I64 %0 -> U32 -> U32\n  mixed first _ last = last\n",
        ));
        let context = checked.context();
        let mut engine = VerifierEngine::default_engine(Policy::jpl_strict());
        let original = build_core_assertion_obligation_with_context(&context, "Main.one").unwrap();
        for name in ["Main.one", "Main.forward"] {
            let obligation = build_core_assertion_obligation_with_context(&context, name).unwrap();
            let status = engine.verify(&obligation).status;
            assert!(matches!(status, VerificationStatus::Verified { .. }), "{name}: {status:?}");
        }
        let wrong = build_core_assertion_obligation_with_context(&context, "Main.wrong").unwrap();
        let status = engine.verify(&wrong).status;
        assert!(matches!(status, VerificationStatus::Disproved { .. }), "{status:?}");
        for name in ["Main.wrongResult", "Main.bytesClaim", "Main.impostorClaim", "Main.mixed"] {
            assert!(build_core_assertion_obligation_with_context(&context, name).is_err(), "{name}");
        }
        let different_carrier = check("module Main where\n  one :: U8 -> U32\n  one flag = 1\n");
        let changed = build_core_assertion_obligation_with_context(&different_carrier.context(), "Main.one").unwrap();
        assert_ne!(original.semantics_id, changed.semantics_id,
            "unused source parameters still bind the actual carrier authority");

        // Execute the real checked caller body without introducing a new root
        // premise. The current actor state must discharge the callee contract.
        let definitions: HashMap<_, _> = context.program().fns.iter()
            .map(|definition| (definition.id.0.to_string(), definition)).collect();
        let caller = context.definition(&crate::core::GlobalId("Main.forward".into())).unwrap();
        let primitives = collect_program_prim_bodies(context.program());
        let tags = HashMap::new();
        let pod = PodContext { layouts: &context.program().value_layouts, ctor_tags: &tags,
            source: Some(&context), production: None, invocation: None,
            proof_site: None, proof_owner: Some(&caller.id), joins: None, output: None };
        let output_type = context.return_type(&caller.id).unwrap();
        let output = CoreOutputContext::checked(caller, output_type, caller, None, None, None);
        assert!(output.for_owner(caller).is_ok());
        let copied_owner: FnDef = caller.clone();
        assert!(output.for_owner(&copied_owner).is_err(),
            "an equal-looking copied body is not this output activation");
        let other_owner = context.definition(&crate::core::GlobalId("Main.one".into())).unwrap();
        assert!(output.for_owner(other_owner).is_err());
        let transported = CoreOutputContext::checked(caller, output_type, caller,
            Some(&caller.body), Some(LocalId(0)), Some(output));
        assert_ne!(output.authority, transported.authority,
            "actual call-result transport participates in output authority");
        for (pending, reached, verified) in [
            (Some(false), true, true), (Some(true), true, false),
            (None, true, false), (Some(true), false, true),
        ] {
            let mut graph = SemGraph::new();
            let argument = graph.param(0, "all-original-Bool", SemTy::Bv(64));
            let mut registry = UfRegistry::new(1);
            registry.activation_contract = CoreActivationContract::ExplicitNormalSourceCalls;
            registry.effect_control = pending.map(|flag|
                CoreEffectControl { yielding: graph.bool_const(flag) });
            let before = core_effect_control(&mut graph, &mut registry).unwrap();
            let environment = HashMap::from([(LocalId(0), CoreVal::Scalar(argument))]);
            let reach = graph.bool_const(reached);
            let returned = lower_core_val_ext(&mut graph, &caller.body, &environment, reach,
                &mut DmaMem::default(), &primitives, &definitions, &HashMap::new(),
                &HashSet::new(), pod, &mut HashSet::new(), 64, &mut registry, false).unwrap();
            assert_eq!(registry.effect_control.unwrap().yielding, before.yielding,
                "composition must not reset or replace the caller fiber");
            assert!(registry.world_facts.is_empty(), "callee entry is never assumed");
            let one = graph.bv_const(64, 1);
            let result = graph.bv_eq(returned.as_scalar().unwrap(), one);
            let result = graph.implies(reach, result);
            let safe = registry.faults.iter().fold(result, |safe, fault| {
                let no_fault = graph.not(*fault);
                graph.and(safe, no_fault)
            });
            let domain = source_scalar_domain(&mut graph, argument, &Ty::Bool, 64).unwrap();
            let goal = graph.implies(domain, safe);
            let mut params = vec![SemParam { index: 0, name: "all-original-Bool".into(),
                ty: SemTy::Bv(64), signed: false }];
            params.extend(registry.collect_sem_params(&graph));
            let obligation = Obligation::new("actual-normal-source-call-composition",
                CORE_TV_SEMANTICS_ID, ObligationKind::Refinement {
                    description: "actual checked caller must establish normal callee activation".into(),
                }, params, graph, goal);
            let status = engine.verify(&obligation).status;
            assert_eq!(matches!(status, VerificationStatus::Verified { .. }), verified,
                "pending={pending:?}, reached={reached}: {status:?}");
            if !verified {
                assert!(matches!(status, VerificationStatus::Disproved { .. }), "{status:?}");
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[crate::grows_stack]
fn lower_core_case_value(
    g: &mut SemGraph, value: CoreVal, scrutinee: &Core, alts: &[crate::core::CAlt<Core>],
    env: &HashMap<LocalId, CoreVal>, cond: NodeId, dma: &mut DmaMem,
    prim_bodies: &PrimBodies,
    all_fns: &HashMap<String, &FnDef>, llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable_callees: &HashSet<String>, pod: PodContext<'_>,
    visiting: &mut HashSet<String>, word_bits: u16, uf: &mut UfRegistry, allow_uf: bool,
) -> Result<CoreVal, String> {
    let cond = active_core_reach(g, uf, cond);
    if matches!(g.op(cond), super::sem::SemOp::BoolConst(false)) {
        return Ok(CoreVal::Scalar(g.bv_const(64, 0)));
    }
    let value = match value {
        CoreVal::Conditional { condition, yes, no } => {
            let yes_reach = g.and(cond, condition);
            let inverse = g.not(condition);
            let no_reach = g.and(cond, inverse);
            let yes = lower_core_case_value(g, *yes, scrutinee, alts, env, yes_reach, dma, prim_bodies,
                all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf)?;
            let no = lower_core_case_value(g, *no, scrutinee, alts, env, no_reach, dma, prim_bodies,
                all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf)?;
            return ite_core_val(g, condition, yes, no, uf);
        }
        value => value,
    };
    let aggregate = match &value {
        CoreVal::Aggregate { tag, fields, block, .. } => Some((*tag, fields, *block)),
        CoreVal::NativeAggregate { tag, fields, block, .. } => {
            validate_physical_native_aggregate(uf, &value,
                pod.production.ok_or("native aggregate case lost its actual production authority")?)?;
            Some((*tag, fields, *block))
        }
        _ => None,
    };
    if let Some((tag, fields, block)) = aggregate {
        if uf.physical.enabled {
            if let Some(block) = block {
                let live = uf.physical.blocks.get(block).ok_or("actual case has a foreign block generation")?.live;
                physical_fault(g, uf, cond, live);
            }
        }
        for alt in alts {
            let mut next = env.clone();
            match &alt.pat {
                CPat::Wild => {}
                CPat::Var(id, _) => { next.insert(*id, value.clone()); }
                CPat::Con { tag: expected, fields: binders, classes }
                    if *expected == tag && binders.len() == fields.len() && classes.len() == fields.len() => {
                    for (id, value) in binders.iter().zip(fields) { next.insert(*id, value.clone()); }
                }
                _ => continue,
            }
            return lower_core_val_ext(g, &alt.body, &next, cond, dma, prim_bodies,
                all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf);
        }
        return Err("actual known constructor has no matching checked Core alternative".into());
    }
    let value = value.as_scalar()?;
    let ty = g.ty(value);
    let SemTy::Bv(width) = ty else {
        return Err(format!("non-bitvector case scrutinee type {ty} in Core TV"));
    };
    if alts.is_empty() { return Err("empty case in Core TV".into()); }
    let mut remaining = cond;
    let mut arms = Vec::with_capacity(alts.len());
    for alt in alts {
        match &alt.pat {
            CPat::Wild => {
                let result = lower_core_val_ext(g, &alt.body, env, remaining, dma, prim_bodies,
                    all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf)?;
                arms.push((None, result));
                break;
            }
            CPat::Var(id, _) => {
                let mut next = env.clone();
                next.insert(*id, CoreVal::Scalar(value));
                let result = lower_core_val_ext(g, &alt.body, &next, remaining, dma, prim_bodies,
                    all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf)?;
                arms.push((None, result));
                break;
            }
            CPat::Con { tag, fields, .. } if fields.is_empty() => {
                let tag = g.bv_const(width, *tag as u128);
                let matches = g.bv_eq(value, tag);
                let reached = g.and(remaining, matches);
                let other = g.not(matches);
                remaining = g.and(remaining, other);
                let result = lower_core_val_ext(g, &alt.body, env, reached, dma, prim_bodies,
                    all_fns, llvm_sigs, inlinable_callees, pod, visiting, word_bits, uf, allow_uf)?;
                arms.push((Some(matches), result));
            }
            other => {
                let reach_inner = match g.op(remaining) {
                    super::sem::SemOp::Not(node) => Some(g.op(*node)),
                    _ => None,
                };
                let owner_body = pod.proof_owner.and_then(|owner| all_fns.get(owner.0.as_str()))
                    .map(|definition| &definition.body);
                return Err(format!("unsupported case pattern `{other:?}` for actual scalar {:?} under reach {:?} (inner {:?}); actual scrutinee {scrutinee:?}; owner {:?}; frame {:?}; invocation {:?}; effect {:?}; actual owner body {owner_body:?} in Core TV",
                    g.op(value), g.op(remaining), reach_inner, pod.proof_owner,
                    uf.physical.frames.last(), pod.invocation.map(|invocation|
                        (&invocation.caller.id, invocation.site)),
                    uf.effect_control.map(|state| (state.yielding, g.op(state.yielding)))));
            }
        }
    }
    let mut arms = arms.into_iter().rev();
    let (_, mut result) = arms.next().ok_or("no lowered case arms in Core TV")?;
    for (matches, value) in arms {
        if let Some(matches) = matches { result = ite_core_val(g, matches, value, result, uf)?; }
    }
    Ok(result)
}

#[crate::grows_stack]
fn checked_raw_aggregate_carrier(pod: PodContext<'_>, value: &CoreVal, expected: &Ty) -> Result<bool, String> {
    match value {
        CoreVal::Conditional { yes, no, .. } =>
            Ok(checked_raw_aggregate_carrier(pod, yes, expected)?
                && checked_raw_aggregate_carrier(pod, no, expected)?),
        CoreVal::Aggregate { constructor, fields, .. } if fields.is_empty() => {
            let constructor = pod_checked_constructor(pod, constructor)?
                .ok_or("raw constructor has no actual checked declaration")?;
            if constructor.definition().repr.result != Some(Class::Raw) { return Ok(false); }
            let mut result = &constructor.scheme().ty;
            while let Ty::Fun(_, _, _, next) | Ty::Pi { cod: next, .. } = result { result = next; }
            Ok(pod_resolved_type(pod, result)?.as_ref() == expected)
        }
        _ => Ok(false),
    }
}

#[cfg(test)]
mod primitive_slot_tests {
    use super::*;
    use crate::core::{PrimAbiTy, Value};
    use crate::prim_verify::sem::eval_node;

    /// Canonical slot words for one integer argument: edge values of its
    /// declared width, sign-extended into the slot when it is signed.
    fn slot_samples(abi: &PrimAbiTy) -> Vec<u64> {
        let PrimAbiTy::Int { bits, signed } = *abi else { return Vec::new() };
        let mask = if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 };
        let mut samples: Vec<u64> = [0, 1, 2, 7, 31, 0x80, mask >> 1, (mask >> 1) + 1, mask - 1, mask,
            0x5555_5555_5555_5555, 0xaaaa_aaaa_aaaa_aaaa]
            .iter()
            .map(|&raw| {
                let value = raw & mask;
                if signed && bits < 64 && (value >> (bits - 1)) & 1 == 1 { value | !mask } else { value }
            })
            .collect();
        samples.sort_unstable();
        samples.dedup();
        samples
    }

    #[test]
    fn every_inline_machine_primitive_model_matches_the_compile_time_evaluator() {
        let program = crate::driver::check_sources("main: Int\nmain = 0\n", "<primitive-slot-audit>")
            .expect("check the prelude");
        let bodies = collect_program_prim_bodies(&program);
        let mut audited = BTreeSet::new();
        let mut compared = BTreeSet::new();
        let mut mismatches = Vec::new();
        for plan in program.prims.iter().filter(|plan| plan.pure && plan.unit.starts_with("prim/machine.")) {
            let Some(body) = bodies.get(&plan.unit) else { continue };
            if body.abi_args.iter().chain(std::iter::once(&body.abi_result))
                .any(|abi| !matches!(abi, PrimAbiTy::Int { bits, .. } if *bits <= 64)) {
                continue;
            }
            audited.insert(body.unit.clone());
            let mut inputs: Vec<Vec<u64>> = vec![Vec::new()];
            for abi in &body.abi_args {
                inputs = inputs.into_iter().flat_map(|prefix| slot_samples(abi).into_iter().map(move |word| {
                    let mut next = prefix.clone();
                    next.push(word);
                    next
                })).collect();
            }
            for words in inputs {
                let values: Vec<_> = words.iter().map(|&word| Value::Word(word as i64)).collect();
                let expected = match crate::check::eval_llvm_prim_fragment(&body.unit, &body.abi_args,
                    &body.abi_result, body.result_bool, &body.fragment, &values) {
                    Ok(Value::Word(word)) => word as u64,
                    Ok(Value::Bool(truth)) => u64::from(truth),
                    _ => continue,
                };
                let mut graph = SemGraph::new();
                let arguments: Vec<_> = words.iter().map(|&word| graph.bv_const(64, u128::from(word))).collect();
                let reach = graph.bool_const(true);
                let (result, fault) = apply_prim_body(&mut graph, body, &arguments, reach)
                    .unwrap_or_else(|error| panic!("the kernel cannot apply `{}`: {error}", body.unit));
                if eval_node(&graph, fault, &[]).as_bool() {
                    continue;
                }
                compared.insert(body.unit.clone());
                let (_, modeled) = eval_node(&graph, result, &[]).as_bv();
                if modeled as u64 != expected {
                    mismatches.push(format!("{} {words:x?}: kernel {modeled:#x}, evaluator {expected:#x}", body.unit));
                }
            }
        }
        assert!(mismatches.is_empty(), "kernel primitive slots disagree with the compile-time evaluator:\n{}",
            mismatches.join("\n"));
        let uncompared: Vec<_> = audited.difference(&compared).collect();
        assert!(uncompared.is_empty(), "no sample reached these integer primitives: {uncompared:?}");
        assert!(compared.contains("prim/machine.wrapping-u32-to-i32"), "the audit reaches the machine primitives");
    }

    #[test]
    fn a_countermodel_the_compile_time_evaluator_contradicts_is_not_validated() {
        let signed32 = PrimAbiTy::Int { bits: 32, signed: true };
        let body = std::sync::Arc::new(PrimBody {
            unit: "probe.wrapping-add-i32".into(),
            params: (0..2).map(|index| SemParam { index, name: format!("p{index}"), ty: SemTy::Bv(32), signed: true }).collect(),
            result: SemTy::Bv(32),
            abi_args: vec![signed32.clone(), signed32.clone()],
            abi_result: signed32,
            result_bool: false,
            fragment: "%r = add i32 %0, %1\nret i32 %r".into(),
        });
        // `add x 0 == x` over a sign-extended I32 slot, once with the sum's
        // slot modeled by sign extension and once by zero extension.
        let verify = |zero_extended: bool| {
            let mut graph = SemGraph::new();
            let x = graph.param(0, "x", SemTy::Bv(64));
            let zero = graph.bv_const(64, 0);
            let sum = graph.bv_trunc(x, 32);
            let slot = if zero_extended { graph.bv_zext(sum, 64) } else { graph.bv_sext(sum, 64) };
            let reach = graph.bool_const(true);
            let fault = graph.bool_const(false);
            graph.record_primitive_witness(body.clone(), vec![x, zero], slot, fault, reach);
            let domain = source_scalar_domain(&mut graph, x, &Ty::Prim(Scalar::I32), 64).unwrap();
            let equal = graph.bv_eq(slot, x);
            let goal = graph.implies(domain, equal);
            let obligation = Obligation::new("primitive-witness-replay", CORE_TV_SEMANTICS_ID,
                ObligationKind::Refinement { description: "add x 0 == x".into() },
                vec![SemParam { index: 0, name: "x".into(), ty: SemTy::Bv(64), signed: true }], graph, goal);
            VerifierEngine::default_engine(Policy::jpl_strict()).verify(&obligation).status
        };
        assert!(matches!(verify(false), VerificationStatus::Verified { .. }), "the evaluator's own model proves the identity");
        match verify(true) {
            VerificationStatus::Disproved { counterexample, .. } => {
                assert!(!counterexample.validated, "a zero-extended signed slot is no counterexample: {counterexample:?}");
                assert!(counterexample.summary.contains("disagrees with the compile-time evaluator"),
                    "the summary names the model defect: {counterexample:?}");
            }
            other => panic!("the misread slot must yield a refused countermodel: {other:?}"),
        }
    }

    #[test]
    fn checked_pod_record_input_proof_constrains_scalar_field_domains() {
        let ok_src = r#"
#[repr(C, value)]
data InnerPod = {
  flag: Bool,
  byte: U8,

}

#[repr(C, value)]
data OuterPod = {
  inner: InnerPod,
  signed-tag: I16,
  word: U32,

}

pod-flag: OuterPod -> Bool
pod-flag p = p.inner.flag

pod-byte: OuterPod -> U8
pod-byte p = p.inner.byte

pod-tag: OuterPod -> I16
pod-tag p = p.signed-tag

pod-word: OuterPod -> U32
pod-word p = p.word

proof pod-domain-holds: (p: OuterPod) ->
  (Eq (pod-flag p) True || Eq (pod-flag p) False)
  && Eq (le-u8 (pod-byte p) 255) True
  && Eq (ge-i16 (pod-tag p) (-32768)) True
  && Eq (le-u32 (pod-word p) 4294967295) True
pod-domain-holds p = by bv_decide

main: Int
main = 0
"#;
        crate::driver::check_sources(ok_src, "<pod-domain-ok>")
            .expect("checked POD input with Bool/U8/I16/U32 fields must verify via bv_decide");

        let bad_src = r#"
#[repr(C, value)]
data SmallPod = {
  signed-tag: I16,
  word: U32,

}

small-tag: SmallPod -> I16
small-tag p = p.signed-tag

proof pod-false-bound: (p: SmallPod) -> Eq (ge-i16 (small-tag p) 0) True
pod-false-bound p = by bv_decide

main: Int
main = 0
"#;
        assert!(
            crate::driver::check_sources(bad_src, "<pod-domain-bad>").is_err(),
            "negative I16 value in POD record must disprove non-negative claim"
        );
    }
}
