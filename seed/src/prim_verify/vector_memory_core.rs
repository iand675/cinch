//! Strong-induction boundary for the existing checked-Core memory evaluator.
//!
//! This module does not evaluate Core. The crate-private bridge lowers the
//! actual authenticated body once, stopping at terminal recursive calls. All
//! memory snapshots and initial reads belong to that same evaluator/registry.
//! A recursive hypothesis is admitted only after the independently checked
//! smaller-rank, argument-link, memory-prefix and access obligations. Transfer
//! calls require an already checked, exact-body-bound lower-stage certificate.

use std::collections::BTreeSet;
use std::sync::Arc;
use sha2::{Digest, Sha256};
use crate::core::FnDef;
use super::bitblast::KernelLratChecker;
use super::sem::{NodeId, Obligation, ObligationKind, SemGraph, SemOp, SemParam, SemTy};
use super::vector_memory::{key_byte, valid_span, ByteOrder, RAW_MODULAR_MEMORY_DOMAIN_ID};
use super::{Checker, Evidence, TrustReceipt, TrustTier};

type Result<T, E = String> = std::result::Result<T, E>;
const SEMANTICS: &str = "cinch-core-memory-prefix-strong-induction@1";
const RAW_SEMANTICS: &str = "cinch-core-memory-prefix-raw-modular@1;total-modular64";
pub(crate) const BYTE_OBJECT_MEMORY_DOMAIN_ID: &str =
    "cinch-source-bytes/current-producer-journal@1;logical-modular64";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CoreMemorySemantics { PhysicalSpan, RawModular, ByteObject }
impl CoreMemorySemantics {
    fn semantics_id(self) -> &'static str {
        match self {
            Self::PhysicalSpan => SEMANTICS, Self::RawModular => RAW_SEMANTICS,
            Self::ByteObject => BYTE_OBJECT_MEMORY_DOMAIN_ID,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixKeyMode {
    /// Raw remaining-count and Engine.Mask byte-position loops carry the key
    /// rotated by their progress from this invocation's original start.
    Rotating,
    /// Prim.Wide byte tails select the key by the absolute byte index.
    AbsoluteIndex,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrefixFormalRole {
    Pointer, Base, Object, Index { signed: bool }, Remaining, End, Key, WideKey,
    LastFullStart { bytes: u64 },
}

/// Widths must come from checked source types/ABI metadata, never Class::Raw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrefixFormal { pub role: PrefixFormalRole, pub bits: u16 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefixReturn { Unit, PhaseKey, ProcessedCount }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorePrefixAbi {
    pub typed_context_identity: String,
    pub actual_source_payload: String,
    pub memory_domain_identity: String,
    pub target_triple: String,
    pub data_layout: String,
    pub byte_order: ByteOrder,
    pub word_bits: u16,
    pub formals: Vec<PrefixFormal>,
    pub key_mode: PrefixKeyMode,
    pub result: PrefixReturn,
    /// Only acyclic, already-certified stage transfers may keep the same rank.
    pub stage: u16,
    /// A caller obligation, including Prim.Wide vec16's required idx % 4 == 0.
    pub entry_alignment: u64,
}

#[derive(Clone, Debug)]
pub struct CorePrefixDomain {
    pub base: NodeId,
    pub capacity: NodeId,
    pub start: NodeId,
    pub end: NodeId,
    pub watched_index: NodeId,
    /// The key at this invocation's original start, or the absolute-index key.
    pub key: NodeId,
    /// Actual object identity for Bytes loops. Raw DMA callers use None.
    pub object: Option<NodeId>,
}

/// Total modular64 byte-memory inputs, with an absolute watched address.
/// There is deliberately no capacity, object allocation or lifetime witness.
#[derive(Clone, Debug)]
pub struct RawCorePrefixDomain {
    pub base: NodeId,
    pub start: NodeId,
    pub end: NodeId,
    pub watched_address: NodeId,
    pub key: NodeId,
    /// An actual checked Bytes carrier, never a physical span witness.
    pub object: Option<NodeId>,
}

/// A conditional theorem about one reached source producer in the caller's
/// existing graph and journal. None of these nodes is a physical lease.
#[derive(Clone, Debug)]
pub(crate) struct CoreByteObjectScope {
    pub object: NodeId,
    pub data: NodeId,
    pub length: NodeId,
    pub producer_domain: NodeId,
    pub writable: NodeId,
    pub write_permission: NodeId,
}

impl CoreByteObjectScope {
    pub(crate) fn requirements(&self, g: &mut SemGraph, domain: &RawCorePrefixDomain) -> Result<NodeId> {
        let object = domain.object.ok_or("scoped Bytes theorem lost its actual object")?;
        let same_object = g.bv_eq(object, self.object);
        let same_data = g.bv_eq(domain.base, self.data);
        let in_object = g.bv_ule(domain.end, self.length);
        let writes = g.bv_ult(domain.start, domain.end);
        let allowed = g.and(self.writable, self.write_permission);
        let mutation = g.implies(writes, allowed);
        Ok(conjunction(g, [self.producer_domain, same_object, same_data, in_object, mutation]))
    }

    fn remap(&self, nodes: &[NodeId]) -> Self {
        let n = |id: NodeId| nodes[id.0 as usize];
        Self { object: n(self.object), data: n(self.data), length: n(self.length),
            producer_domain: n(self.producer_domain), writable: n(self.writable),
            write_permission: n(self.write_permission) }
    }
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) enum CorePrefixProofDomain {
    Physical(CorePrefixDomain),
    Raw(RawCorePrefixDomain),
    ByteObject { logical: RawCorePrefixDomain, scope: CoreByteObjectScope },
}

#[derive(Clone)]
struct LogicalPrefixDomain {
    base: NodeId,
    capacity: Option<NodeId>,
    start: NodeId,
    end: NodeId,
    watched_index: NodeId,
    watched_parameter: NodeId,
    watched_address: NodeId,
    key: NodeId,
    object: Option<NodeId>,
}
impl LogicalPrefixDomain {
    fn physical(g: &mut SemGraph, d: &CorePrefixDomain) -> Self {
        Self { base: d.base, capacity: Some(d.capacity), start: d.start, end: d.end,
            watched_index: d.watched_index, watched_parameter: d.watched_index,
            watched_address: g.bv_add(d.base, d.watched_index), key: d.key, object: d.object }
    }
    fn raw(g: &mut SemGraph, d: &RawCorePrefixDomain) -> Self {
        let relative = g.bv_sub(d.watched_address, d.base);
        let relative = super::sem::normalize_modular64(g, relative, None);
        Self { base: d.base, capacity: None, start: d.start, end: d.end,
            watched_index: relative, watched_parameter: d.watched_address,
            watched_address: d.watched_address, key: d.key, object: d.object }
    }
}
impl CorePrefixProofDomain {
    fn semantics(&self) -> CoreMemorySemantics {
        match self {
            Self::Physical(_) => CoreMemorySemantics::PhysicalSpan,
            Self::Raw(_) => CoreMemorySemantics::RawModular,
            Self::ByteObject { .. } => CoreMemorySemantics::ByteObject,
        }
    }
    fn logical(&self, g: &mut SemGraph) -> LogicalPrefixDomain {
        match self {
            Self::Physical(d) => LogicalPrefixDomain::physical(g, d),
            Self::Raw(d) | Self::ByteObject { logical: d, .. } => LogicalPrefixDomain::raw(g, d),
        }
    }
}

/// One graph and the very same incoming memory/UF registry used by the root TV
/// obligation. No helper is allowed to manufacture a second initial memory.
pub(crate) struct CoreStepContext<M, U, A> {
    pub graph: SemGraph,
    pub params: Vec<SemParam>,
    pub domain: CorePrefixProofDomain,
    pub actual_arguments: Vec<NodeId>,
    pub incoming_memory: M,
    pub registry: U,
    pub authenticated_context: A,
    /// Classification originates in the checked ABI/contract environment.
    pub public_parameters: BTreeSet<usize>,
}

#[allow(dead_code)]
pub(crate) struct CoreStepInput {
    pub domain: CorePrefixProofDomain,
    pub entry_premise: NodeId,
    pub initial_watched_byte: NodeId,
    pub current_index: NodeId,
}

/// An access event emitted at every actual payload read/write, including
/// accesses on paths that have no in-capacity watched byte. Object-header
/// accesses remain subject to the general evaluator's allocation/layout checks.
pub(crate) struct PrefixMemoryAccess {
    pub reach: NodeId,
    pub address: NodeId,
    pub bytes: NodeId,
}

pub(crate) enum CorePrefixTerminal<'a> {
    Return { value: NodeId },
    /// Borrow the exact checked callee: a certificate never owns a body clone.
    TailCall { definition: &'a FnDef, abi: CorePrefixAbi, certificate: Option<CorePrefixDependency> },
}

#[allow(dead_code)]
pub(crate) enum CorePrefixDependency {
    Physical(VerifiedCorePrefix),
    Raw(VerifiedRawCorePrefix),
    ByteObject(VerifiedByteObjectCorePrefix),
}
impl CorePrefixDependency {
    #[crate::grows_stack]
    fn matches(&self, definition: &FnDef, abi: &CorePrefixAbi, semantics: CoreMemorySemantics) -> bool {
        match self {
            Self::Physical(cert) => semantics == CoreMemorySemantics::PhysicalSpan && cert.matches(definition, abi),
            Self::Raw(cert) => semantics == CoreMemorySemantics::RawModular && cert.matches(definition, abi),
            Self::ByteObject(cert) => semantics == CoreMemorySemantics::ByteObject && cert.matches(definition, abi),
        }
    }
}

pub(crate) struct CorePrefixPath<'a, M> {
    pub reach: NodeId,
    /// Actual recursive call operands, or current formals on a base-case return.
    pub actual_arguments: Vec<NodeId>,
    pub memory: M,
    pub terminal: CorePrefixTerminal<'a>,
    pub no_ub: NodeId,
}

pub(crate) struct CoreStepReport<'a, M> {
    /// Must equal the binding computed from the FnDef passed to lower_body_once.
    pub interpreted_binding: String,
    pub paths: Vec<CorePrefixPath<'a, M>>,
    pub accesses: Vec<PrefixMemoryAccess>,
    /// Every actual branch condition, address, mask, width and indirect target.
    pub public_trace: Vec<NodeId>,
    pub no_ub: NodeId,
}

/// Only the existing general evaluator implements this crate-private seam.
/// `lower_body_once` must visit every live instruction/branch, reject unknown
/// operations, forbid work after a cut tail call, and never substitute a UF for
/// an unproved call. It returns all actual terminal guards; the helper proves
/// those guards are complete and disjoint. It must not assume entry_premise
/// when constructing arithmetic, alias or fault expressions.
pub(crate) trait CorePrefixLowering<'a> {
    type Memory: Clone;
    type Registry;
    type AuthenticatedContext;
    /// Must authenticate every role/width against the retained SAME Checker
    /// schemes/local types/unifier and checked Program. No Raw/name inference.
    fn validate_typed_context(&mut self, definition: &FnDef, abi: &CorePrefixAbi,
        context: &Self::AuthenticatedContext) -> Result<()>;
    /// Reject a specialized/concrete incoming snapshot. The induction family
    /// must range over unrestricted incoming bytes in the SAME shared reader,
    /// not gain a reusable theorem from an earlier constant store.
    fn validate_universal_memory(&mut self, memory: &Self::Memory,
        registry: &Self::Registry) -> Result<()>;
    fn read_byte(&mut self, graph: &mut SemGraph, memory: &Self::Memory,
        registry: &mut Self::Registry, address: NodeId) -> Result<NodeId>;
    fn lower_body_once(&mut self, definition: &FnDef, abi: &CorePrefixAbi,
        input: &CoreStepInput, context: &mut CoreStepContext<Self::Memory, Self::Registry, Self::AuthenticatedContext>)
        -> Result<CoreStepReport<'a, Self::Memory>>;
    /// Register all shared-memory UF parameters and return only their ordinary
    /// congruence axioms, never an arbitrary user-provided semantic assumption.
    fn finish_parameters(&mut self, context: &mut CoreStepContext<Self::Memory, Self::Registry, Self::AuthenticatedContext>) -> Result<NodeId>;
}

fn validate_abi(definition: &FnDef, abi: &CorePrefixAbi) -> Result<()> {
    if abi.word_bits != 64 || abi.formals.len() != definition.arity() ||
        abi.typed_context_identity.is_empty() || abi.actual_source_payload.is_empty() ||
        abi.target_triple.is_empty() || abi.data_layout.is_empty() || abi.memory_domain_identity.is_empty() ||
        !abi.entry_alignment.is_power_of_two() || abi.entry_alignment > 128 {
        return Err("missing/unsupported authenticated Core prefix ABI".into());
    }
    let endian = if abi.byte_order == ByteOrder::Little { 'e' } else { 'E' };
    if !abi.data_layout.starts_with(endian) || definition.prim.is_some() || definition.ctor.is_some() {
        return Err("Core prefix definition is not an ordinary body in the selected layout".into());
    }
    let mut roles = BTreeSet::new();
    for slot in &abi.formals {
        let role = format!("{:?}", slot.role);
        if !roles.insert(role) || !matches!(slot.bits, 8 | 32 | 64 | 128) {
            return Err("duplicate role or unsupported typed formal width".into());
        }
        match slot.role {
            PrefixFormalRole::Key if slot.bits != 32 => return Err("Core key requires actual U32 type".into()),
            PrefixFormalRole::WideKey if slot.bits != 128 => return Err("Core vector key requires actual U128 type".into()),
            PrefixFormalRole::Remaining if !matches!(slot.bits, 32 | 64) => return Err("remaining count requires U32/U64 type".into()),
            PrefixFormalRole::Pointer | PrefixFormalRole::Base | PrefixFormalRole::Object |
                PrefixFormalRole::Index { .. } | PrefixFormalRole::End | PrefixFormalRole::LastFullStart { .. }
                if slot.bits != 64 => return Err("pointer/index/end requires actual 64-bit type".into()),
            _ => (),
        }
    }
    let indices = abi.formals.iter().filter(|s| matches!(s.role, PrefixFormalRole::Index { .. } | PrefixFormalRole::Remaining)).count();
    if indices != 1 || !abi.formals.iter().any(|s| s.role == PrefixFormalRole::Key) {
        return Err("Core prefix ABI needs exactly one index/remaining and one key role".into());
    }
    Ok(())
}

/// Conservative native binding: actual Core body, representation, metadata and
/// full typed world/source/ABI context. Renaming requires a new proof, not trust.
pub(crate) fn core_prefix_binding(definition: &FnDef, abi: &CorePrefixAbi) -> String {
    let mut hash = Sha256::new();
    let semantics = if abi.memory_domain_identity == RAW_MODULAR_MEMORY_DOMAIN_ID { RAW_SEMANTICS } else { SEMANTICS };
    for field in [semantics.to_string(), format!("{definition:?}"), format!("{abi:?}")] {
        hash.update((field.len() as u64).to_le_bytes()); hash.update(field.as_bytes());
    }
    format!("{:x}", hash.finalize())
}

pub fn rotate_prefix_key(g: &mut SemGraph, key: NodeId, advance: NodeId) -> NodeId {
    // Exactly four values of the two-bit byte lane, not loop iterations.
    // Constant shifts avoid hiding the real step's rotation composition
    // behind nested symbolic barrel shifters.
    let selector = g.bv_extract(advance, 1, 0);
    let mut result = key;
    for lane in (1..4).rev() {
        let shift = g.bv_const(32, lane * 8);
        let inverse = g.bv_const(32, 32 - lane * 8);
        let right = g.bv_lshr(key, shift);
        let left = g.bv_shl(key, inverse);
        let rotated = g.bv_or(right, left);
        let choice = g.bv_const(2, lane);
        let selected = g.bv_eq(selector, choice);
        result = g.ite(selected, rotated, result);
    }
    result
}

fn splat_key(g: &mut SemGraph, key: NodeId) -> NodeId {
    let pair = g.bv_concat(key, key); g.bv_concat(pair, pair)
}
fn as64(g: &mut SemGraph, node: NodeId) -> Result<NodeId> {
    match g.ty(node) {
        SemTy::Bv(64) => Ok(node), SemTy::Bv(n) if n < 64 => Ok(g.bv_zext(node, 64)),
        _ => Err("expected a checked integer no wider than 64 bits".into()),
    }
}
fn conjunction(g: &mut SemGraph, checks: impl IntoIterator<Item = NodeId>) -> NodeId {
    let mut result = g.bool_const(true);
    for check in checks { result = g.and(result, check); }
    result
}
/// Exact requirement factoring: every returned clause remains mandatory.
/// Boolean guards and each byte of a word equality are preserved, without
/// coupling independent metadata bytes in one SAT conflict budget.
fn independent_boolean_requirements(g: &mut SemGraph, root: NodeId) -> Vec<NodeId> {
    let always = g.bool_const(true);
    let mut pending = vec![(always, root, false)];
    let mut clauses = Vec::new();
    while let Some((guard, node, negative)) = pending.pop() {
        match *g.op(node) {
            SemOp::Not(inner) => pending.push((guard, inner, !negative)),
            SemOp::And(left, right) if !negative => {
                pending.push((guard, right, false));
                pending.push((guard, left, false));
            }
            SemOp::Or(left, right) if negative => {
                pending.push((guard, right, true));
                pending.push((guard, left, true));
            }
            SemOp::Implies(left, right) if !negative => {
                let reached = g.and(guard, left);
                pending.push((reached, right, false));
            }
            SemOp::And(left, right) if negative => {
                let reached = g.and(guard, left);
                pending.push((reached, right, true));
            }
            SemOp::Implies(left, right) if negative => {
                pending.push((guard, right, true));
                pending.push((guard, left, false));
            }
            // Metadata loads are assembled from chronological byte reads.
            // Equality of the whole word is exactly the conjunction of its
            // byte equalities; every byte remains a mandatory kernel goal.
            SemOp::BvEq(left, right) if !negative && matches!(g.ty(left), SemTy::Bv(width) if width > 8) => {
                let SemTy::Bv(width) = g.ty(left) else { unreachable!() };
                for lo in (0..width).step_by(8) {
                    let hi = (lo + 7).min(width - 1);
                    let a = g.bv_extract(left, hi, lo);
                    let b = g.bv_extract(right, hi, lo);
                    let byte_equal = g.bv_eq(a, b);
                    clauses.push(g.implies(guard, byte_equal));
                }
            }
            _ => {
                let literal = if negative { g.not(node) } else { node };
                clauses.push(g.implies(guard, literal));
            }
        }
    }
    clauses
}

fn domain_premise(g: &mut SemGraph, domain: &LogicalPrefixDomain, abi: &CorePrefixAbi) -> NodeId {
    let ordered = g.bv_ule(domain.start, domain.end);
    let mask = g.bv_const(64, (abi.entry_alignment - 1) as u128);
    let low = g.bv_and(domain.start, mask); let zero = g.bv_const(64, 0);
    let alignment = g.bv_eq(low, zero);
    let logical = conjunction(g, [ordered, alignment]);
    match domain.capacity {
        Some(capacity) => {
            let fits = valid_span(g, domain.base, domain.end, capacity);
            g.and(fits, logical)
        }
        None => logical,
    }
}
fn expected_byte(g: &mut SemGraph, domain: &LogicalPrefixDomain, abi: &CorePrefixAbi,
    initial: NodeId, through: NodeId) -> NodeId {
    expected_byte_for_mode(g, domain, abi.key_mode, initial, through)
}

/// Pure DEFINITION of a candidate cutpoint state. This grants no loop truth,
/// allocation, lifetime, or runtime memory authority.
pub(crate) fn candidate_prefix_byte(g: &mut SemGraph, domain: &RawCorePrefixDomain,
    key_mode: PrefixKeyMode, initial: NodeId, through: NodeId) -> NodeId {
    let logical = LogicalPrefixDomain::raw(g, domain);
    expected_byte_for_mode(g, &logical, key_mode, initial, through)
}

fn expected_byte_for_mode(g: &mut SemGraph, domain: &LogicalPrefixDomain,
    key_mode: PrefixKeyMode, initial: NodeId, through: NodeId) -> NodeId {
    let at_start = g.bv_ule(domain.start, domain.watched_index);
    let before_end = g.bv_ult(domain.watched_index, through);
    let hit = g.and(at_start, before_end);
    let key_index = match key_mode {
        PrefixKeyMode::Rotating => g.bv_sub(domain.watched_index, domain.start),
        PrefixKeyMode::AbsoluteIndex => domain.watched_index,
    };
    let mask = key_byte(g, domain.key, key_index);
    let changed = g.bv_xor(initial, mask); g.ite(hit, changed, initial)
}

struct LinkedState { index: NodeId, remaining: NodeId, premise: NodeId }
fn link_arguments(g: &mut SemGraph, domain: &LogicalPrefixDomain, abi: &CorePrefixAbi,
    arguments: &[NodeId]) -> Result<LinkedState> {
    if arguments.len() != abi.formals.len() { return Err("actual call argument/typed role mismatch".into()); }
    for (slot, &node) in abi.formals.iter().zip(arguments) {
        if g.ty(node) != SemTy::Bv(slot.bits) { return Err("actual argument was not coerced using its checked ABI width".into()); }
    }
    let index_slot = abi.formals.iter().position(|slot| matches!(slot.role, PrefixFormalRole::Index { .. } | PrefixFormalRole::Remaining)).ok_or("missing progress role")?;
    let count = as64(g, arguments[index_slot])?;
    let (index, remaining) = if abi.formals[index_slot].role == PrefixFormalRole::Remaining {
        (g.bv_sub(domain.end, count), count)
    } else { (count, g.bv_sub(domain.end, count)) };
    let mut checks = Vec::new();
    checks.push(g.bv_ule(domain.start, index)); checks.push(g.bv_ule(index, domain.end));
    let advance = g.bv_sub(index, domain.start);
    let key = match abi.key_mode {
        PrefixKeyMode::Rotating => rotate_prefix_key(g, domain.key, advance),
        PrefixKeyMode::AbsoluteIndex => domain.key,
    };
    let pointer = g.bv_add(domain.base, index);
    for (slot, &actual) in abi.formals.iter().zip(arguments) {
        let expected = match slot.role {
            PrefixFormalRole::Pointer => Some(pointer), PrefixFormalRole::Base => Some(domain.base),
            PrefixFormalRole::Object => Some(domain.object.ok_or("Bytes loop is missing its actual object identity")?),
            PrefixFormalRole::End => Some(domain.end), PrefixFormalRole::Key => Some(key),
            PrefixFormalRole::WideKey => Some(splat_key(g, key)),
            PrefixFormalRole::LastFullStart { bytes } => {
                if !bytes.is_power_of_two() || bytes > 128 { return Err("unsupported last-full-start width".into()); }
                let width = g.bv_const(64, bytes as u128);
                checks.push(g.bv_ule(width, domain.end)); Some(g.bv_sub(domain.end, width))
            }
            PrefixFormalRole::Index { signed: true } => {
                let maximum = g.bv_const(64, i64::MAX as u128); checks.push(g.bv_ule(actual, maximum)); None
            }
            PrefixFormalRole::Index { signed: false } | PrefixFormalRole::Remaining => None,
        };
        if let Some(expected) = expected { checks.push(g.bv_eq(actual, expected)); }
    }
    Ok(LinkedState { index, remaining, premise: conjunction(g, checks) })
}

fn public_expression(g: &SemGraph, node: NodeId, public: &BTreeSet<usize>) -> Result<()> {
    let mut pending = vec![node]; let mut seen = BTreeSet::new();
    while let Some(node) = pending.pop() {
        if !seen.insert(node) { continue; }
        match g.op(node) {
            SemOp::Param { index, .. } if !public.contains(index) => return Err("secret/data-dependent Core branch, address, mask or progress".into()),
            op => pending.extend(op.children()),
        }
    }
    Ok(())
}

struct CoreProofPlan { binding: String, abi: CorePrefixAbi, obligations: Vec<Obligation>, domain: CoreMemorySemantics }
impl CoreProofPlan {
    fn certify(&self, evidence: &[Evidence]) -> Result<Arc<CorePrefixCertificate>> {
        if evidence.len() != self.obligations.len() { return Err("missing Core induction LRAT certificate".into()); }
        let checker = KernelLratChecker::default(); let mut receipts = Vec::new();
        for (goal, evidence) in self.obligations.iter().zip(evidence) {
            let receipt = checker.check(goal, evidence).map_err(|e| e.to_string())?;
            if receipt.tier != TrustTier::KernelCert || receipt.goal_hash != goal.goal_hash { return Err("Core induction requires strict goal-bound KernelCert".into()); }
            receipts.push(receipt);
        }
        Ok(Arc::new(CorePrefixCertificate { binding: self.binding.clone(), abi: self.abi.clone(), receipts, domain: self.domain }))
    }
}
pub struct CorePrefixPlan { inner: CoreProofPlan }
impl CorePrefixPlan {
    pub fn binding(&self) -> &str { &self.inner.binding }
    pub fn obligations(&self) -> &[Obligation] { &self.inner.obligations }
    #[crate::grows_stack]
    pub(crate) fn certify(&self, evidence: &[Evidence]) -> Result<VerifiedCorePrefix> {
        Ok(VerifiedCorePrefix { inner: self.inner.certify(evidence)? })
    }
}
pub struct RawCorePrefixPlan { inner: CoreProofPlan }
impl RawCorePrefixPlan {
    pub fn binding(&self) -> &str { &self.inner.binding }
    pub fn obligations(&self) -> &[Obligation] { &self.inner.obligations }
    #[crate::grows_stack]
    pub(crate) fn certify(&self, evidence: &[Evidence]) -> Result<VerifiedRawCorePrefix> {
        Ok(VerifiedRawCorePrefix { inner: self.inner.certify(evidence)? })
    }
}

pub(crate) struct ByteObjectCorePrefixPlan {
    inner: CoreProofPlan,
    scope: CoreByteObjectScope,
}
impl ByteObjectCorePrefixPlan {
    pub(crate) fn obligations(&self) -> &[Obligation] { &self.inner.obligations }
    #[crate::grows_stack]
    pub(crate) fn certify(&self, evidence: &[Evidence]) -> Result<VerifiedByteObjectCorePrefix> {
        Ok(VerifiedByteObjectCorePrefix { inner: self.inner.certify(evidence)?, scope: self.scope.clone() })
    }
}

#[derive(Clone)]
pub(crate) struct VerifiedByteObjectCorePrefix {
    inner: Arc<CorePrefixCertificate>,
    scope: CoreByteObjectScope,
}
impl VerifiedByteObjectCorePrefix {
    pub(crate) fn binding(&self) -> &str { &self.inner.binding }
    fn matches(&self, definition: &FnDef, abi: &CorePrefixAbi) -> bool {
        self.inner.domain == CoreMemorySemantics::ByteObject &&
            abi.memory_domain_identity == BYTE_OBJECT_MEMORY_DOMAIN_ID &&
            self.inner.abi == *abi && self.inner.binding == core_prefix_binding(definition, abi)
    }
    pub(crate) fn instantiate_byte(&self, g: &mut SemGraph, reach: NodeId,
        domain: &RawCorePrefixDomain, arguments: &[NodeId], previous: NodeId)
        -> Result<RawCorePrefixApplication> {
        let mut application = instantiate_logical_prefix(g, &self.inner.abi, reach, domain, arguments, previous)?;
        let scope = self.scope.requirements(g, domain)?;
        let required = g.implies(reach, scope);
        application.required_arguments = g.and(application.required_arguments, required);
        Ok(application)
    }
    #[crate::grows_stack]
    pub(crate) fn remap(&self, nodes: &[NodeId]) -> Self {
        Self { inner: self.inner.clone(), scope: self.scope.remap(nodes) }
    }
}
struct CorePrefixCertificate { binding: String, abi: CorePrefixAbi, receipts: Vec<TrustReceipt>, domain: CoreMemorySemantics }
#[derive(Clone)]
pub struct VerifiedCorePrefix { inner: Arc<CorePrefixCertificate> }
impl VerifiedCorePrefix {
    pub fn binding(&self) -> &str { &self.inner.binding }
    pub fn receipts(&self) -> &[TrustReceipt] { &self.inner.receipts }
    pub fn memory_domain_identity(&self) -> &str { &self.inner.abi.memory_domain_identity }
    pub fn matches(&self, actual_definition: &FnDef, actual_abi: &CorePrefixAbi) -> bool {
        self.inner.domain == CoreMemorySemantics::PhysicalSpan &&
            self.inner.abi == *actual_abi && self.inner.binding == core_prefix_binding(actual_definition, actual_abi)
    }
    /// Returns CONDITIONAL arithmetic premises including alignment, splat and
    /// actual argument links. Physical shared-memory append additionally needs
    /// Root's live owner/allocation-or-borrow epoch witness matching the bound
    /// memory domain. A scalar inequality is not allocation/lifetime authority.
    pub fn instantiate_byte(&self, g: &mut SemGraph, reach: NodeId,
        domain: &CorePrefixDomain, actual_arguments: &[NodeId], previous: NodeId)
        -> Result<CorePrefixApplication> {
        let logical = LogicalPrefixDomain::physical(g, domain);
        let state = link_arguments(g, &logical, &self.inner.abi, actual_arguments)?;
        let domain_valid = domain_premise(g, &logical, &self.inner.abi);
        let at_start = g.bv_eq(state.index, domain.start);
        let premise = conjunction(g, [domain_valid, state.premise, at_start]);
        let required_domain = g.implies(reach, premise);
        let changed = expected_byte(g, &logical, &self.inner.abi, previous, domain.end);
        let byte = g.ite(reach, changed, previous);
        let returned = match self.inner.abi.result {
            PrefixReturn::Unit => g.bv_const(64, 0),
            PrefixReturn::ProcessedCount => g.bv_sub(domain.end, domain.start),
            PrefixReturn::PhaseKey => {
                let advance = g.bv_sub(domain.end, domain.start); rotate_prefix_key(g, domain.key, advance)
            }
        };
        Ok(CorePrefixApplication { required_domain, byte, returned })
    }
}
pub struct CorePrefixApplication { pub required_domain: NodeId, pub byte: NodeId, pub returned: NodeId }

/// Logical modular-memory authority only. It cannot be converted into a
/// VerifiedCorePrefix or a physical allocation/lifetime witness.
#[derive(Clone)]
pub struct VerifiedRawCorePrefix { inner: Arc<CorePrefixCertificate> }
impl VerifiedRawCorePrefix {
    pub fn binding(&self) -> &str { &self.inner.binding }
    pub fn receipts(&self) -> &[TrustReceipt] { &self.inner.receipts }
    pub fn memory_domain_identity(&self) -> &'static str { RAW_MODULAR_MEMORY_DOMAIN_ID }
    pub fn matches(&self, actual_definition: &FnDef, actual_abi: &CorePrefixAbi) -> bool {
        let abi = raw_core_abi(actual_abi);
        self.inner.domain == CoreMemorySemantics::RawModular &&
            self.inner.abi == abi && self.inner.binding == core_prefix_binding(actual_definition, &abi)
    }
    /// Only actual typed argument, key/splat, alignment and logical progress
    /// links are returned. The caller must prove them under the real reach
    /// guard. There is NO capacity, base-order or nonwrapping-span premise.
    pub fn instantiate_byte(&self, g: &mut SemGraph, reach: NodeId,
        domain: &RawCorePrefixDomain, actual_arguments: &[NodeId], previous: NodeId)
        -> Result<RawCorePrefixApplication> {
        instantiate_logical_prefix(g, &self.inner.abi, reach, domain, actual_arguments, previous)
    }
}
pub struct RawCorePrefixApplication { pub required_arguments: NodeId, pub byte: NodeId, pub returned: NodeId }

fn instantiate_logical_prefix(g: &mut SemGraph, abi: &CorePrefixAbi, reach: NodeId,
    domain: &RawCorePrefixDomain, arguments: &[NodeId], previous: NodeId)
    -> Result<RawCorePrefixApplication> {
    let logical = LogicalPrefixDomain::raw(g, domain);
    let state = link_arguments(g, &logical, abi, arguments)?;
    let arguments_valid = domain_premise(g, &logical, abi);
    let at_start = g.bv_eq(state.index, domain.start);
    let premise = conjunction(g, [arguments_valid, state.premise, at_start]);
    let required_arguments = g.implies(reach, premise);
    let changed = expected_byte(g, &logical, abi, previous, domain.end);
    let byte = g.ite(reach, changed, previous);
    let returned = match abi.result {
        PrefixReturn::Unit => g.bv_const(64, 0),
        PrefixReturn::ProcessedCount => g.bv_sub(domain.end, domain.start),
        PrefixReturn::PhaseKey => {
            let count = g.bv_sub(domain.end, domain.start);
            rotate_prefix_key(g, domain.key, count)
        }
    };
    Ok(RawCorePrefixApplication { required_arguments, byte, returned })
}

fn raw_core_abi(abi: &CorePrefixAbi) -> CorePrefixAbi {
    let mut raw = abi.clone();
    raw.memory_domain_identity = RAW_MODULAR_MEMORY_DOMAIN_ID.into();
    raw
}

/// Root general-engine entry for the conditional physical-span theorem.
#[allow(dead_code)]
pub(crate) fn build_core_prefix_plan<'a, L: CorePrefixLowering<'a>>(definition: &FnDef,
    abi: &CorePrefixAbi, lowering: &mut L,
    context: CoreStepContext<L::Memory, L::Registry, L::AuthenticatedContext>) -> Result<CorePrefixPlan> {
    if context.domain.semantics() != CoreMemorySemantics::PhysicalSpan ||
        abi.memory_domain_identity == RAW_MODULAR_MEMORY_DOMAIN_ID {
        return Err("raw modular state evidence cannot enter the physical Core prefix API".into());
    }
    Ok(CorePrefixPlan { inner: build_core_prefix_plan_inner(definition, abi, lowering, context)? })
}

/// The SAME existing evaluator and memory reader, with raw modular semantics.
pub(crate) fn build_raw_core_prefix_plan<'a, L: CorePrefixLowering<'a>>(definition: &FnDef,
    abi: &CorePrefixAbi, lowering: &mut L,
    context: CoreStepContext<L::Memory, L::Registry, L::AuthenticatedContext>) -> Result<RawCorePrefixPlan> {
    if context.domain.semantics() != CoreMemorySemantics::RawModular {
        return Err("raw Core prefix proof requires the explicit modular domain type".into());
    }
    let abi = raw_core_abi(abi);
    if abi.formals.iter().any(|slot| slot.role == PrefixFormalRole::Object) {
        return Err("raw modular DMA authority does not establish a Bytes object allocation".into());
    }
    Ok(RawCorePrefixPlan { inner: build_core_prefix_plan_inner(definition, &abi, lowering, context)? })
}

/// Unlike Raw DMA, this theorem retains the actual reached source producer
/// scope. Its caller must prove that scope again at every real application.
pub(crate) fn build_byte_object_core_prefix_plan<'a, L: CorePrefixLowering<'a>>(
    definition: &FnDef, abi: &CorePrefixAbi, lowering: &mut L,
    context: CoreStepContext<L::Memory, L::Registry, L::AuthenticatedContext>)
    -> Result<ByteObjectCorePrefixPlan> {
    let CorePrefixProofDomain::ByteObject { logical, scope } = &context.domain else {
        return Err("scoped Bytes induction requires its actual caller journal".into());
    };
    if abi.memory_domain_identity != BYTE_OBJECT_MEMORY_DOMAIN_ID ||
        logical.object != Some(scope.object) ||
        abi.formals.iter().filter(|formal| formal.role == PrefixFormalRole::Object).count() != 1 {
        return Err("scoped Bytes induction changed its source object domain".into());
    }
    let scope = scope.clone();
    Ok(ByteObjectCorePrefixPlan { inner: build_core_prefix_plan_inner(definition, abi, lowering, context)?, scope })
}

fn build_core_prefix_plan_inner<'a, L: CorePrefixLowering<'a>>(definition: &FnDef,
    abi: &CorePrefixAbi, lowering: &mut L,
    mut context: CoreStepContext<L::Memory, L::Registry, L::AuthenticatedContext>) -> Result<CoreProofPlan> {
    validate_abi(definition, abi)?;
    lowering.validate_typed_context(definition, abi, &context.authenticated_context)?;
    lowering.validate_universal_memory(&context.incoming_memory, &context.registry)?;
    // A reusable induction certificate cannot be proved on length zero or on
    // correlated/specialized inputs and subsequently instantiated at any length.
    let mut logical_parameters = BTreeSet::new();
    let semantics = context.domain.semantics();
    let d = context.domain.logical(&mut context.graph);
    for (node, bits) in [(d.base, 64), (d.start, 64), (d.end, 64),
        (d.watched_parameter, 64), (d.key, 32)].into_iter().chain(d.capacity.map(|node| (node, 64))) {
        if matches!(&context.domain, CorePrefixProofDomain::ByteObject { scope, .. }
            if node == d.base && node == scope.data) {
            continue;
        }
        match context.graph.op(node) {
            SemOp::Param { index, ty: SemTy::Bv(width), .. }
                if *width == bits && logical_parameters.insert(*index) => (),
            _ => return Err("Core induction requires independent universal logical domain parameters".into()),
        }
    }
    if let Some(object) = d.object {
        if let CorePrefixProofDomain::ByteObject { scope, .. } = &context.domain {
            if object != scope.object { return Err("Bytes induction changed the reached caller object".into()); }
        } else {
            match context.graph.op(object) {
                SemOp::Param { index, ty: SemTy::Bv(64), .. } if logical_parameters.insert(*index) => (),
                _ => return Err("Core Bytes induction requires an independent universal object parameter".into()),
            }
        }
    }
    let mut formal_parameters = BTreeSet::new();
    for (&argument, slot) in context.actual_arguments.iter().zip(&abi.formals) {
        if slot.role == PrefixFormalRole::Object &&
            matches!(&context.domain, CorePrefixProofDomain::ByteObject { scope, .. } if argument == scope.object) {
            continue;
        }
        match context.graph.op(argument) {
            SemOp::Param { index, ty: SemTy::Bv(width), .. } if *width == slot.bits &&
                !logical_parameters.contains(index) && formal_parameters.insert(*index) => (),
            _ => return Err("Core induction requires independent universal typed formal parameters".into()),
        }
        if matches!(slot.role, PrefixFormalRole::Key | PrefixFormalRole::WideKey) {
            if let SemOp::Param { index, .. } = context.graph.op(argument) {
                if context.public_parameters.contains(index) {
                    return Err("secret Core key formal was classified as public".into());
                }
            }
        }
    }
    if let SemOp::Param { index, .. } = context.graph.op(d.key) {
        if context.public_parameters.contains(index) { return Err("logical key was classified as public".into()); }
    }
    let binding = core_prefix_binding(definition, abi);
    let domain = d;
    let watched_address = domain.watched_address;
    let initial = lowering.read_byte(&mut context.graph, &context.incoming_memory, &mut context.registry, watched_address)?;
    let entry = link_arguments(&mut context.graph, &domain, abi, &context.actual_arguments)?;
    let valid = domain_premise(&mut context.graph, &domain, abi);
    let at_start = context.graph.bv_eq(entry.index, domain.start);
    let entry_premise = if semantics == CoreMemorySemantics::ByteObject {
        // Local-state IH ranges over EVERY current cutpoint, not just the
        // invocation's start. The actual call still separately proves at_start.
        conjunction(&mut context.graph, [valid, entry.premise])
    } else { conjunction(&mut context.graph, [valid, entry.premise, at_start]) };
    let input = CoreStepInput { domain: context.domain.clone(), entry_premise,
        initial_watched_byte: initial, current_index: entry.index };
    let report = lowering.lower_body_once(definition, abi, &input, &mut context)?;
    if report.interpreted_binding != binding || report.paths.is_empty() {
        return Err("Core evaluator did not lower the bound body with complete terminal paths".into());
    }
    for &observation in &report.public_trace { public_expression(&context.graph, observation, &context.public_parameters)?; }
    let mut properties = Vec::new();
    if semantics == CoreMemorySemantics::ByteObject {
        let at_entry = expected_byte(&mut context.graph, &domain, abi, initial, domain.start);
        properties.push(("actual-scoped-IH-entry-identity".into(), context.graph.bv_eq(at_entry, initial)));
    }
    for (n, property) in independent_boolean_requirements(&mut context.graph, report.no_ub).into_iter().enumerate() {
        properties.push((format!("actual-body-no-ub-{n}"), property));
    }
    for (n, access) in report.accesses.iter().enumerate() {
        public_expression(&context.graph, access.address, &context.public_parameters)?;
        public_expression(&context.graph, access.bytes, &context.public_parameters)?;
        let g = &mut context.graph;
        let relative = g.bv_sub(access.address, domain.base);
        let after_start = g.bv_ule(domain.start, relative);
        let before_end = g.bv_ule(relative, domain.end);
        let left = g.bv_sub(domain.end, relative);
        let fits = g.bv_ule(access.bytes, left);
        let mut bounds = conjunction(g, [after_start, before_end, fits]);
        if semantics == CoreMemorySemantics::PhysicalSpan {
            let after_base = g.bv_ule(domain.base, access.address);
            bounds = g.and(after_base, bounds);
        }
        properties.push((format!("actual-access-{n}-bounds"), g.implies(access.reach, bounds)));
    }
    let mut covered = context.graph.bool_const(false);
    for (n, path) in report.paths.iter().enumerate() {
        public_expression(&context.graph, path.reach, &context.public_parameters)?;
        covered = context.graph.or(covered, path.reach);
        let (callee_abi, is_self) = match &path.terminal {
            CorePrefixTerminal::Return { .. } => (abi, false),
            CorePrefixTerminal::TailCall { definition: callee, abi: callee_abi, certificate } => {
                validate_abi(callee, callee_abi)?;
                if callee_abi.typed_context_identity != abi.typed_context_identity ||
                    callee_abi.actual_source_payload != abi.actual_source_payload ||
                    callee_abi.byte_order != abi.byte_order || callee_abi.key_mode != abi.key_mode ||
                    callee_abi.memory_domain_identity != abi.memory_domain_identity ||
                    callee_abi.target_triple != abi.target_triple || callee_abi.data_layout != abi.data_layout ||
                    callee_abi.result != abi.result {
                    return Err("Core cutpoint changed actual source/layout/key context".into());
                }
                let is_self = core_prefix_binding(callee, callee_abi) == binding;
                if !is_self && !certificate.as_ref().is_some_and(|cert| cert.matches(callee, callee_abi, semantics) && callee_abi.stage < abi.stage) {
                    return Err("stage transfer requires an already-certified exact lower-stage body".into());
                }
                (callee_abi, is_self)
            }
        };
        let actual_byte = lowering.read_byte(&mut context.graph, &path.memory, &mut context.registry, watched_address)?;
        if let CorePrefixTerminal::TailCall { certificate: Some(CorePrefixDependency::ByteObject(cert)), .. } = &path.terminal {
            let CorePrefixProofDomain::ByteObject { logical, .. } = &context.domain else {
                return Err("scoped Bytes dependency escaped its caller memory domain".into());
            };
            let required = cert.scope.requirements(&mut context.graph, logical)?;
            properties.push((format!("terminal-{n}-actual-producer-scope"),
                context.graph.implies(path.reach, required)));
        }
        let mut checks = vec![path.no_ub];
        match &path.terminal {
            CorePrefixTerminal::Return { value } => {
                // Returning does not mutate the entry's formal parameters.
                // Prove the actual exit memory directly at the complete end;
                // inventing an updated index here would conceal early exits.
                let expected = expected_byte(&mut context.graph, &domain, abi, initial, domain.end);
                checks.push(context.graph.bv_eq(actual_byte, expected));
                let returned = match abi.result {
                    PrefixReturn::Unit => context.graph.bv_const(64, 0),
                    PrefixReturn::ProcessedCount => context.graph.bv_sub(domain.end, domain.start),
                    PrefixReturn::PhaseKey => {
                        let count = context.graph.bv_sub(domain.end, domain.start);
                        rotate_prefix_key(&mut context.graph, domain.key, count)
                    }
                };
                if context.graph.ty(*value) != context.graph.ty(returned) { return Err("Core terminal return has incorrect actual ABI width".into()); }
                checks.push(context.graph.bv_eq(*value, returned));
            }
            CorePrefixTerminal::TailCall { .. } => {
                let state = link_arguments(&mut context.graph, &domain, callee_abi, &path.actual_arguments)?;
                public_expression(&context.graph, state.index, &context.public_parameters)?;
                public_expression(&context.graph, state.remaining, &context.public_parameters)?;
                let expected = expected_byte(&mut context.graph, &domain, abi, initial, state.index);
                checks.push(context.graph.bv_eq(actual_byte, expected));
                checks.push(state.premise);
                if is_self { checks.push(context.graph.bv_ult(state.remaining, entry.remaining)); }
                else { checks.push(context.graph.bv_ule(state.remaining, entry.remaining)); }
                let next_alignment = context.graph.bv_const(64, (callee_abi.entry_alignment - 1) as u128);
                let low = context.graph.bv_and(state.index, next_alignment);
                let zero = context.graph.bv_const(64, 0); checks.push(context.graph.bv_eq(low, zero));
                let mut suffix_domain = domain.clone();
                suffix_domain.start = state.index;
                if abi.key_mode == PrefixKeyMode::Rotating {
                    let advance = context.graph.bv_sub(state.index, domain.start);
                    suffix_domain.key = rotate_prefix_key(&mut context.graph, domain.key, advance);
                }
                let after_ih = expected_byte(&mut context.graph, &suffix_domain, callee_abi, actual_byte, domain.end);
                let complete = expected_byte(&mut context.graph, &domain, abi, initial, domain.end);
                checks.push(context.graph.bv_eq(after_ih, complete));
            }
        }
        // Keep every real path requirement, but certify its independent
        // entry/step/exit/frame/progress clauses separately. One large Boolean
        // conjunction needlessly couples unrelated arithmetic and memory cones.
        for (requirement, property) in checks.into_iter().enumerate() {
            for (part, property) in independent_boolean_requirements(&mut context.graph, property).into_iter().enumerate() {
                properties.push((format!("terminal-{n}-entry-step-exit-memory-rank-{requirement}-{part}"),
                    context.graph.implies(path.reach, property)));
            }
        }
        for previous in &report.paths[..n] {
            let both = context.graph.and(previous.reach, path.reach);
            properties.push((format!("terminal-{n}-disjoint"), context.graph.not(both)));
        }
    }
    properties.push(("actual-body-terminal-coverage".into(), covered));
    let congruence = lowering.finish_parameters(&mut context)?;
    let mut premise = context.graph.and(entry_premise, congruence);
    if let CorePrefixProofDomain::ByteObject { logical, scope } = &context.domain {
        let producer = scope.requirements(&mut context.graph, logical)?;
        premise = context.graph.and(premise, producer);
    }
    let mut obligations = Vec::with_capacity(properties.len());
    for (stage, property) in properties {
        let goal = context.graph.implies(premise, property);
        obligations.push(Obligation::new(stage.clone(), format!("{}:{binding}", semantics.semantics_id()),
            ObligationKind::TranslationVal { fn_name: binding.clone(), stage },
            context.params.clone(), context.graph.clone(), goal));
    }
    Ok(CoreProofPlan { binding, abi: abi.clone(), obligations, domain: semantics })
}

#[cfg(test)]
mod boolean_requirement_factoring_tests {
    use super::*;

    #[test]
    fn every_factored_guarded_requirement_is_exactly_equivalent() {
        let mut graph = SemGraph::new();
        let parameters = (0..3).map(|index| SemParam { index, name: format!("p{index}"),
            ty: SemTy::Bool, signed: false }).collect::<Vec<_>>();
        let nodes = parameters.iter().map(|parameter|
            graph.param(parameter.index, parameter.name.clone(), parameter.ty)).collect::<Vec<_>>();
        let [a, b, c] = nodes.as_slice() else { unreachable!() };
        let pair = graph.and(*b, *c);
        let missing = graph.not(pair);
        let fault = graph.and(*a, missing);
        let no_fault = graph.not(fault);
        let either = graph.or(*a, *b);
        let neither = graph.not(either);
        let guarded = graph.implies(*a, pair);
        let not_guarded = graph.not(guarded);
        for root in [pair, no_fault, neither, guarded, not_guarded] {
            let clauses = independent_boolean_requirements(&mut graph, root);
            let required = conjunction(&mut graph, clauses);
            let equivalent = graph.iff(root, required);
            let obligation = Obligation::new("exact-Boolean-factoring", "core-prefix-Boolean-factoring@1",
                ObligationKind::TranslationVal { fn_name: "actual-requirements".into(), stage: "factoring".into() },
                parameters.clone(), graph.clone(), equivalent);
            let status = super::super::VerifierEngine::default_engine(super::super::Policy::jpl_strict())
                .verify(&obligation).status;
            assert!(matches!(status, super::super::VerificationStatus::Verified { .. }), "{status:?}");
        }
    }
}
