//! Source-bound, watched-byte induction for the LLVM vector DMA subset.
//!
//! A loop is cut at its phi, never executed a bounded number of times. Each
//! edge between cutpoints proves the prefix invariant, the actual memory
//! transition, access bounds, and a strictly decreasing remaining-byte rank.
//! The arbitrary input byte is an induction variable, not an initial-memory UF.
//! Only `certify` can manufacture the capability consumed by shared DMA memory.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use sha2::{Digest, Sha256};
use super::bitblast::KernelLratChecker;
use super::sem::{NodeId, Obligation, ObligationKind, SemGraph, SemOp, SemParam, SemTy};
use super::{Checker, Evidence, TrustReceipt, TrustTier};

const SEMANTICS: &str = "cinch-vector-memory@1;llvm-sem@21.1";
const RAW_SEMANTICS: &str = "cinch-vector-memory-raw-modular@1;llvm-sem@21.1;total-modular64";
pub const RAW_MODULAR_MEMORY_DOMAIN_ID: &str = "cinch-total-modular64-byte-memory@1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MemorySemantics { PhysicalSpan, RawModular }
impl MemorySemantics {
    fn semantics_id(self) -> &'static str {
        match self { Self::PhysicalSpan => SEMANTICS, Self::RawModular => RAW_SEMANTICS }
    }
}
type Result<T, E = String> = std::result::Result<T, E>;

/// The theorem is about architectural traces, not speculative/cache timing.
/// Integer add/sub/bitwise/shift/select, vector XOR and public-address memory
/// instructions must have operand-independent latency on the selected CPU.
/// Vscale and streaming mode remain public and constant during the call.
pub const VECTOR_EXECUTION_ASSUMPTIONS: &str =
    "architectural-trace;fixed-latency-integer-vector;public-stable-vscale;no-speculative-timing-claim";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteOrder { Little, Big }

/// The specification is independent of function names and CPU feature names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrefixPolicy {
    Fixed { bytes: u64, minimum_length: u64 },
    Scalable { minimum_length: u64, streaming: bool },
}

/// Supplied by the selected primitive/LLVM implementation adapter, not inferred
/// from a symbol spelling. All fields participate in the certificate identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VectorAbi {
    pub target_triple: String,
    pub data_layout: String,
    pub byte_order: ByteOrder,
    pub pointer_bits: u16,
    pub argument_bits: [u16; 3],
    pub result_bits: u16,
    pub streaming_body_attribute: bool,
    pub policy: PrefixPolicy,
    pub selected_primitive_payload: String,
    /// Root-authenticated domain/provenance schema, not a scalar bounds claim.
    pub memory_domain_identity: String,
}

impl VectorAbi {
    fn validate(&self) -> Result<()> {
        if self.pointer_bits != 64 || self.argument_bits != [64, 64, 32] || self.result_bits != 64 {
            return Err("vector DMA requires the actual (i64,i64,i32)->i64 ABI".into());
        }
        if self.target_triple.is_empty() || self.data_layout.is_empty() || self.selected_primitive_payload.is_empty() || self.memory_domain_identity.is_empty() {
            return Err("missing selected target/layout/primitive payload/memory domain identity".into());
        }
        let expected_layout = match self.byte_order { ByteOrder::Little => 'e', ByteOrder::Big => 'E' };
        if !self.data_layout.starts_with(expected_layout) {
            return Err("byte order disagrees with the actual LLVM data layout".into());
        }
        match self.policy {
            PrefixPolicy::Fixed { bytes, minimum_length } => {
                if !matches!(bytes, 32 | 64) || minimum_length != bytes || self.streaming_body_attribute {
                    return Err("unsupported fixed-vector policy or streaming attribute".into());
                }
            }
            PrefixPolicy::Scalable { minimum_length, streaming } => {
                if !matches!(minimum_length, 64 | 256) || streaming != self.streaming_body_attribute {
                    return Err("scalable VL and actual streaming-body attribute disagree".into());
                }
            }
        }
        Ok(())
    }

    fn minimum(&self) -> u64 {
        match self.policy {
            PrefixPolicy::Fixed { minimum_length, .. } | PrefixPolicy::Scalable { minimum_length, .. } => minimum_length,
        }
    }
}

fn identity(body: &str, abi: &VectorAbi, semantics: MemorySemantics) -> String {
    let mut h = Sha256::new();
    let policy = match abi.policy {
        PrefixPolicy::Fixed { bytes, minimum_length } => format!("fixed:{bytes}:{minimum_length}"),
        PrefixPolicy::Scalable { minimum_length, streaming } => format!("scalable:{minimum_length}:{streaming}"),
    };
    let order = match abi.byte_order { ByteOrder::Little => "little", ByteOrder::Big => "big" };
    let pointer = abi.pointer_bits.to_string();
    let result = abi.result_bits.to_string();
    let streaming = abi.streaming_body_attribute.to_string();
    for part in [semantics.semantics_id(), body, &abi.target_triple, &abi.data_layout, order,
        &pointer, "64,64,32", &result, &streaming, &policy,
        &abi.selected_primitive_payload, "vscale:1:16", &abi.memory_domain_identity] {
        let part = part.as_bytes();
        h.update((part.len() as u64).to_le_bytes());
        h.update(part);
    }
    format!("{:x}", h.finalize())
}

/// Shared proof metadata, not a physical or raw memory capability.
struct VectorProofPlan {
    binding: String,
    abi: VectorAbi,
    obligations: Vec<Obligation>,
    cutpoints: Vec<String>,
    domain: MemorySemantics,
}

impl VectorProofPlan {
    fn certify(&self, evidence: &[Evidence]) -> Result<Arc<CertifiedRegion>> {
        if evidence.len() != self.obligations.len() {
            return Err("one strict LRAT certificate is required per vector obligation".into());
        }
        let checker = KernelLratChecker::default();
        let mut receipts = Vec::with_capacity(evidence.len());
        for (goal, proof) in self.obligations.iter().zip(evidence) {
            let receipt = checker.check(goal, proof).map_err(|e| e.to_string())?;
            if receipt.tier != TrustTier::KernelCert || receipt.goal_hash != goal.goal_hash {
                return Err("vector certificate did not produce a goal-bound kernel receipt".into());
            }
            receipts.push(receipt);
        }
        Ok(Arc::new(CertifiedRegion {
            binding: self.binding.clone(), abi: self.abi.clone(), receipts, domain: self.domain,
        }))
    }

    /// Mandatory containment admission, independent of Default/Lax/Off modes.
    /// Cached bytes are not receipts: the kernel reconstructs and checks each
    /// exact obligation once before any cyclic edge can be admitted.
    fn certify_with_store(&self, store: &mut super::EvidenceStore,
        replay_only: bool) -> Result<Arc<CertifiedRegion>> {
        use super::{Prover, ProverOutcome};
        let prover = super::bitblast::CdclLratProver::default();
        let checker = KernelLratChecker::default();
        let mut receipts = Vec::with_capacity(self.obligations.len());
        for goal in &self.obligations {
            let cached = store.get_checked(&goal.goal_hash, super::bitblast::LRAT_FORMAT_ID)?;
            let (proof, is_new) = match cached {
                Some(proof) => (proof, false),
                None if replay_only => return Err(format!("replay-only: missing strict vector LRAT certificate for {}", goal.goal_hash)),
                None => match prover.prove(goal) {
                    ProverOutcome::Proved(proof) => (proof, true),
                    ProverOutcome::Disproved(counterexample) =>
                        return Err(format!("{}: vector loop counterexample: {} {:?}", goal.name, counterexample.summary, counterexample.inputs)),
                    ProverOutcome::Unknown(reason) =>
                        return Err(format!("{}: vector loop has no strict LRAT proof: {reason}", goal.name)),
                },
            };
            let receipt = checker.check(goal, &proof).map_err(|e| e.to_string())?;
            if receipt.tier != TrustTier::KernelCert || receipt.goal_hash != goal.goal_hash {
                return Err("vector containment certificate is not a goal-bound KernelCert".into());
            }
            if is_new { store.put(&goal.goal_hash, &proof); }
            receipts.push(receipt);
        }
        Ok(Arc::new(CertifiedRegion {
            binding: self.binding.clone(), abi: self.abi.clone(), receipts, domain: self.domain,
        }))
    }
}

/// Conditional physical-span proof; it does not issue live allocation authority.
pub struct VectorMemoryPlan { inner: VectorProofPlan }
impl VectorMemoryPlan {
    pub fn obligations(&self) -> &[Obligation] { &self.inner.obligations }
    pub fn binding(&self) -> &str { &self.inner.binding }
    pub fn cutpoints(&self) -> &[String] { &self.inner.cutpoints }
    #[crate::grows_stack]
    pub fn certify(&self, evidence: &[Evidence]) -> Result<VerifiedXorRegion> {
        Ok(VerifiedXorRegion { inner: self.inner.certify(evidence)? })
    }
    pub(crate) fn certify_with_store(&self, store: &mut super::EvidenceStore,
        replay_only: bool) -> Result<VerifiedXorRegion> {
        Ok(VerifiedXorRegion { inner: self.inner.certify_with_store(store, replay_only)? })
    }
}

/// Unconditional total-modular64 state theorem. Its evidence, binding and type
/// cannot authorize the physical-span API or manufacture an allocation witness.
pub struct RawVectorMemoryPlan { inner: VectorProofPlan }
impl RawVectorMemoryPlan {
    pub fn obligations(&self) -> &[Obligation] { &self.inner.obligations }
    pub fn binding(&self) -> &str { &self.inner.binding }
    pub fn cutpoints(&self) -> &[String] { &self.inner.cutpoints }
    #[crate::grows_stack]
    pub fn certify(&self, evidence: &[Evidence]) -> Result<VerifiedRawXorRegion> {
        Ok(VerifiedRawXorRegion { inner: self.inner.certify(evidence)? })
    }
    pub(crate) fn certify_with_store(&self, store: &mut super::EvidenceStore,
        replay_only: bool) -> Result<VerifiedRawXorRegion> {
        Ok(VerifiedRawXorRegion { inner: self.inner.certify_with_store(store, replay_only)? })
    }
}

#[derive(Debug)]
struct CertifiedRegion { binding: String, abi: VectorAbi, receipts: Vec<TrustReceipt>, domain: MemorySemantics }

/// Sealed authority for a chronological XOR-region entry in the ONE shared
/// DmaMem/TvMemory. It is not a memory implementation and creates no UF.
#[derive(Clone, Debug)]
pub struct VerifiedXorRegion { inner: Arc<CertifiedRegion> }

impl VerifiedXorRegion {
    pub fn binding(&self) -> &str { &self.inner.binding }
    pub fn receipts(&self) -> &[TrustReceipt] { &self.inner.receipts }
    pub fn memory_domain_identity(&self) -> &str { &self.inner.abi.memory_domain_identity }
    pub fn matches(&self, actual_body: &str, actual_abi: &VectorAbi) -> bool {
        self.inner.domain == MemorySemantics::PhysicalSpan && self.inner.abi == *actual_abi &&
            self.inner.binding == identity(actual_body, actual_abi, MemorySemantics::PhysicalSpan)
    }
    #[crate::grows_stack]
    pub fn processed_prefix(&self, g: &mut SemGraph, length: NodeId) -> NodeId {
        processed_prefix(g, length, &self.inner.abi)
    }
    /// Produces a CONDITIONAL arithmetic application, not allocation authority.
    /// Before physical chronological append, the root must prove the returned
    /// scalar domain AND consume its own live owner/allocation-or-borrow epoch
    /// span witness matching `memory_domain_identity`. Bounds alone never
    /// establish allocation or lifetime. `previous` is the SAME incoming
    /// DmaMem/TvMemory read; content writes do not invalidate the lifetime epoch.
    pub fn instantiate_byte(&self, g: &mut SemGraph, reach: NodeId, base: NodeId,
        length: NodeId, capacity: NodeId, key: NodeId, address: NodeId,
        previous: NodeId) -> RegionByteApplication {
        let domain = valid_span(g, base, length, capacity);
        let required_domain = g.implies(reach, domain);
        let count = self.processed_prefix(g, length);
        let relative = g.bv_sub(address, base);
        let in_range = g.bv_ult(relative, count);
        let hit = g.and(reach, in_range);
        let mask = key_byte(g, key, relative);
        let changed = g.bv_xor(previous, mask);
        let byte = g.ite(hit, changed, previous);
        RegionByteApplication { required_domain, returned_prefix: count, byte }
    }
}

/// Conditional graph data only. Root owns live allocation/lifetime authority
/// and must discharge the scalar premise without narrowing a raw modular law.
pub struct RegionByteApplication {
    pub required_domain: NodeId,
    pub returned_prefix: NodeId,
    pub byte: NodeId,
}

/// A separate raw state capability. There is deliberately no conversion to
/// VerifiedXorRegion and no span/owner/lifetime method.
#[derive(Clone, Debug)]
pub struct VerifiedRawXorRegion { inner: Arc<CertifiedRegion> }
impl VerifiedRawXorRegion {
    pub fn binding(&self) -> &str { &self.inner.binding }
    pub fn receipts(&self) -> &[TrustReceipt] { &self.inner.receipts }
    pub fn memory_domain_identity(&self) -> &'static str { RAW_MODULAR_MEMORY_DOMAIN_ID }
    pub fn matches(&self, actual_body: &str, actual_abi: &VectorAbi) -> bool {
        let abi = raw_abi(actual_abi);
        self.inner.domain == MemorySemantics::RawModular && self.inner.abi == abi &&
            self.inner.binding == identity(actual_body, &abi, MemorySemantics::RawModular)
    }
    #[crate::grows_stack]
    pub fn processed_prefix(&self, g: &mut SemGraph, length: NodeId) -> NodeId {
        processed_prefix(g, length, &self.inner.abi)
    }
    /// `previous` is the accumulated byte from the SAME chronological DmaMem
    /// reader. Both subtraction and address arithmetic are modular Bv(64).
    /// There is no capacity, no no-wrap premise and no physical UB claim.
    pub fn instantiate_byte(&self, g: &mut SemGraph, reach: NodeId, base: NodeId,
        length: NodeId, key: NodeId, address: NodeId, previous: NodeId) -> RawRegionByteApplication {
        let count = self.processed_prefix(g, length);
        let relative = g.bv_sub(address, base);
        let in_range = g.bv_ult(relative, count);
        let hit = g.and(reach, in_range);
        let mask = key_byte(g, key, relative);
        let changed = g.bv_xor(previous, mask);
        let byte = g.ite(hit, changed, previous);
        RawRegionByteApplication { returned_prefix: count, byte }
    }
}
pub struct RawRegionByteApplication { pub returned_prefix: NodeId, pub byte: NodeId }

fn raw_abi(abi: &VectorAbi) -> VectorAbi {
    let mut raw = abi.clone();
    raw.memory_domain_identity = RAW_MODULAR_MEMORY_DOMAIN_ID.into();
    raw
}

fn processed_prefix(g: &mut SemGraph, length: NodeId, abi: &VectorAbi) -> NodeId {
    let min = g.bv_const(64, abi.minimum() as u128);
    let small = g.bv_ult(length, min);
    let count = match abi.policy {
        PrefixPolicy::Fixed { bytes, .. } => {
            let mask = g.bv_const(64, (0u64.wrapping_sub(bytes)) as u128);
            g.bv_and(length, mask)
        }
        PrefixPolicy::Scalable { .. } => length,
    };
    let zero = g.bv_const(64, 0);
    g.ite(small, zero, count)
}

/// Logical network-order phase is independent of the target byte order.
pub fn key_byte(g: &mut SemGraph, key: NodeId, byte_index: NodeId) -> NodeId {
    let three = g.bv_const(64, 3);
    let lane = g.bv_and(byte_index, three);
    let lane32 = g.bv_trunc(lane, 32);
    let three32 = g.bv_const(32, 3);
    let shift = g.bv_shl(lane32, three32);
    let shifted = g.bv_lshr(key, shift);
    g.bv_trunc(shifted, 8)
}

/// Prefix relation exported for the general Core recursive-cutpoint adapter.
/// The adapter must prove this at entry, every actual recursive call, and exit;
/// this function itself grants no authority and does not erase MVar effects.
pub fn prefix_byte(g: &mut SemGraph, initial: NodeId, key: NodeId,
    watched_index: NodeId, prefix: NodeId) -> NodeId {
    let inside = g.bv_ult(watched_index, prefix);
    let mask = key_byte(g, key, watched_index);
    let changed = g.bv_xor(initial, mask);
    g.ite(inside, changed, initial)
}

/// Valid mathematical address span. This excludes pointer/counter wraparound.
pub fn valid_span(g: &mut SemGraph, base: NodeId, length: NodeId, capacity: NodeId) -> NodeId {
    let fits = g.bv_ule(length, capacity);
    let max = g.bv_const(64, u64::MAX as u128);
    let space = g.bv_sub(max, base);
    let no_wrap = g.bv_ule(capacity, space);
    g.and(fits, no_wrap)
}

#[derive(crate::StackClone, Debug, PartialEq, Eq)]
enum Ty { Int(u16), Ptr, Vector { scalable: bool, lanes: u64, bits: u16 }, Void }
impl Ty {
    fn vector_bytes(&self) -> Result<(bool, u64)> {
        match *self {
            Ty::Vector { scalable, lanes, bits } if bits >= 8 && bits % 8 == 0 =>
                Ok((scalable, lanes.checked_mul((bits / 8) as u64).ok_or("vector size overflow")?)),
            _ => Err("expected byte-addressable vector".into()),
        }
    }
}

#[derive(crate::StackClone, Debug)]
enum Operand { Name(String), Number(i128), Poison, Zero }
#[derive(crate::StackClone, Debug)]
enum Inst {
    Binary(String, Ty, Operand, Operand),
    Compare(String, Ty, Operand, Operand),
    Trunc(Ty, Operand, Ty),
    Cast(Ty, Operand, Ty),
    Pointer(Ty, Operand),
    Insert(Ty, Operand, Ty, Operand, u64),
    Shuffle(Ty, Operand, Ty, Operand, Ty),
    Select(Operand, Ty, Operand, Operand),
    Phi(Vec<(Operand, String)>),
    Load(Ty, Operand),
    Store(Ty, Operand, Operand),
    Call(Ty, String, Vec<(Ty, Operand)>),
}
#[derive(crate::StackClone, Debug)]
enum Term { Branch(Option<Operand>, String, Option<String>), Return(Ty, Operand) }
#[derive(Clone, Debug)]
struct Block { name: String, instructions: Vec<(Option<String>, Inst)>, term: Term }
#[derive(Clone, Debug)]
struct Cfg { blocks: Vec<Block>, labels: BTreeMap<String, usize>, cuts: Vec<usize> }

struct Tokens { items: Vec<String>, at: usize }
impl Tokens {
    #[crate::grows_stack]
    fn new(line: &str) -> Self {
        let mut items = Vec::new();
        let mut word = String::new();
        for c in line.chars() {
            if c.is_whitespace() || "<>,[]()=:".contains(c) {
                if !word.is_empty() { items.push(std::mem::take(&mut word)); }
                if !c.is_whitespace() { items.push(c.to_string()); }
            } else { word.push(c); }
        }
        if !word.is_empty() { items.push(word); }
        Self { items, at: 0 }
    }
    fn peek(&self) -> &str { self.items.get(self.at).map(String::as_str).unwrap_or("") }
    fn pop(&mut self) -> Result<String> {
        let value = self.items.get(self.at).cloned().ok_or("unexpected end of LLVM instruction")?;
        self.at += 1;
        Ok(value)
    }
    fn eat(&mut self, value: &str) -> bool {
        if self.peek() == value { self.at += 1; true } else { false }
    }
    fn need(&mut self, value: &str) -> Result<()> {
        if self.eat(value) { Ok(()) } else { Err(format!("expected {value}, got {}", self.peek())) }
    }
    fn finish(&self) -> Result<()> {
        if self.at == self.items.len() { Ok(()) } else { Err(format!("unchecked LLVM tokens: {:?}", &self.items[self.at..])) }
    }
    #[crate::grows_stack]
    fn number(&mut self) -> Result<u64> { self.pop()?.parse().map_err(|_| "expected unsigned LLVM literal".into()) }
    #[crate::grows_stack]
    fn ty(&mut self) -> Result<Ty> {
        if self.eat("<") {
            let scalable = self.eat("vscale");
            if scalable { self.need("x")?; }
            let lanes = self.number()?;
            self.need("x")?;
            let bits = match self.ty()? { Ty::Int(n) => n, _ => return Err("non-integer vector".into()) };
            self.need(">")?;
            if lanes == 0 || lanes > 64 || !matches!(bits, 1 | 8 | 32) { return Err("unsupported vector type".into()); }
            Ok(Ty::Vector { scalable, lanes, bits })
        } else {
            let t = self.pop()?;
            match t.as_str() {
                "ptr" => Ok(Ty::Ptr), "void" => Ok(Ty::Void),
                _ => {
                    let n: u16 = t.strip_prefix('i').ok_or("unsupported LLVM type")?.parse().map_err(|_| "invalid integer type")?;
                    if matches!(n, 1 | 8 | 16 | 32 | 64 | 128) { Ok(Ty::Int(n)) } else { Err("unsupported integer width".into()) }
                }
            }
        }
    }
    #[crate::grows_stack]
    fn operand(&mut self) -> Result<Operand> {
        let s = self.pop()?;
        if s.starts_with('%') { Ok(Operand::Name(s)) } else {
            match s.as_str() {
                "poison" => Ok(Operand::Poison), "zeroinitializer" => Ok(Operand::Zero),
                _ => s.parse().map(Operand::Number).map_err(|_| format!("unsupported operand {s}")),
            }
        }
    }
    #[crate::grows_stack]
    fn typed(&mut self) -> Result<(Ty, Operand)> { Ok((self.ty()?, self.operand()?)) }
    fn label(&mut self) -> Result<String> {
        self.need("label")?;
        let label = self.pop()?;
        Ok(label.strip_prefix('%').ok_or("invalid block reference")?.into())
    }
    #[crate::grows_stack]
    fn alignment(&mut self) -> Result<()> {
        self.need(",")?; self.need("align")?;
        if self.number()? == 1 { Ok(()) } else { Err("only byte-aligned DMA accesses are supported".into()) }
    }
}

#[crate::grows_stack]
fn parse_instruction(t: &mut Tokens) -> Result<Inst> {
    let op = t.pop()?;
    Ok(match op.as_str() {
        "add" | "sub" | "and" | "xor" | "shl" | "lshr" => {
            let ty = t.ty()?; let a = t.operand()?; t.need(",")?; let b = t.operand()?;
            Inst::Binary(op, ty, a, b)
        }
        "icmp" => {
            let predicate = t.pop()?;
            if !matches!(predicate.as_str(), "eq" | "ult" | "ule" | "uge" | "ugt") { return Err("unsupported icmp predicate".into()); }
            let ty = t.ty()?; let a = t.operand()?; t.need(",")?; let b = t.operand()?;
            Inst::Compare(predicate, ty, a, b)
        }
        "trunc" | "bitcast" => {
            let (ty, a) = t.typed()?; t.need("to")?; let to = t.ty()?;
            if op == "trunc" { Inst::Trunc(ty, a, to) } else { Inst::Cast(ty, a, to) }
        }
        "inttoptr" => {
            let (ty, a) = t.typed()?; t.need("to")?; t.need("ptr")?; Inst::Pointer(ty, a)
        }
        "insertelement" => {
            let (ty, v) = t.typed()?; t.need(",")?; let (et, e) = t.typed()?;
            t.need(",")?; t.need("i64")?; let lane = t.number()?;
            Inst::Insert(ty, v, et, e, lane)
        }
        "shufflevector" => {
            let (ty, a) = t.typed()?; t.need(",")?; let (bt, b) = t.typed()?;
            t.need(",")?; let mt = t.ty()?; t.need("zeroinitializer")?;
            Inst::Shuffle(ty, a, bt, b, mt)
        }
        "select" => {
            t.need("i1")?; let c = t.operand()?; t.need(",")?;
            let (ty, a) = t.typed()?; t.need(",")?; let (bt, b) = t.typed()?;
            if ty != bt { return Err("select arm type mismatch".into()); }
            Inst::Select(c, ty, a, b)
        }
        "phi" => {
            t.need("i64")?; let mut incoming = Vec::new();
            loop {
                t.need("[")?; let a = t.operand()?; t.need(",")?;
                let label = t.pop()?; let label = label.strip_prefix('%').ok_or("invalid phi predecessor")?.into();
                t.need("]")?; incoming.push((a, label));
                if !t.eat(",") { break; }
            }
            Inst::Phi(incoming)
        }
        "load" => {
            let ty = t.ty()?; t.need(",")?; t.need("ptr")?; let p = t.operand()?; t.alignment()?;
            Inst::Load(ty, p)
        }
        "store" => {
            let (ty, v) = t.typed()?; t.need(",")?; t.need("ptr")?; let p = t.operand()?; t.alignment()?;
            Inst::Store(ty, v, p)
        }
        "call" => {
            let ty = t.ty()?; let name = t.pop()?; t.need("(")?; let mut args = Vec::new();
            if !t.eat(")") {
                loop { args.push(t.typed()?); if t.eat(")") { break; } t.need(",")?; }
            }
            Inst::Call(ty, name, args)
        }
        _ => return Err(format!("unsupported LLVM operation {op}")),
    })
}

#[crate::grows_stack]
fn parse(body: &str) -> Result<Cfg> {
    let mut blocks = Vec::new();
    let mut name = "$entry".to_string();
    let mut instructions = Vec::new();
    let mut term = None;
    let mut definitions: BTreeSet<String> = ["%0", "%1", "%2"].into_iter().map(str::to_string).collect();
    for line in body.lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        if line.is_empty() { continue; }
        if let Some(label) = line.strip_suffix(':') {
            let previous = term.take().ok_or("block missing terminator")?;
            blocks.push(Block { name, instructions: std::mem::take(&mut instructions), term: previous });
            name = label.to_string();
            continue;
        }
        if term.is_some() { return Err("instruction after terminator".into()); }
        let mut t = Tokens::new(line);
        if t.eat("br") {
            let target = if t.eat("i1") {
                let c = t.operand()?; t.need(",")?; let yes = t.label()?;
                t.need(",")?; let no = t.label()?; Term::Branch(Some(c), yes, Some(no))
            } else { Term::Branch(None, t.label()?, None) };
            t.finish()?; term = Some(target); continue;
        }
        if t.eat("ret") {
            let ty = t.ty()?;
            let value = if ty == Ty::Void { Operand::Zero } else { t.operand()? };
            t.finish()?;
            term = Some(Term::Return(ty, value)); continue;
        }
        let dest = if t.peek().starts_with('%') {
            let dest = t.pop()?; t.need("=")?;
            if !definitions.insert(dest.clone()) { return Err("duplicate SSA definition".into()); }
            Some(dest)
        } else { None };
        let inst = parse_instruction(&mut t)?; t.finish()?;
        let has_value = !matches!(inst, Inst::Store(..) | Inst::Call(Ty::Void, ..));
        if has_value != dest.is_some() { return Err("SSA result/void instruction mismatch".into()); }
        instructions.push((dest, inst));
    }
    blocks.push(Block { name, instructions, term: term.ok_or("missing final terminator")? });
    let mut labels = BTreeMap::new();
    for (i, b) in blocks.iter().enumerate() {
        if labels.insert(b.name.clone(), i).is_some() { return Err("duplicate block label".into()); }
    }
    let mut predecessors: Vec<BTreeSet<String>> = vec![BTreeSet::new(); blocks.len()];
    for b in &blocks {
        if let Term::Branch(_, yes, no) = &b.term {
            for label in std::iter::once(yes).chain(no.iter()) {
                let target = *labels.get(label).ok_or("branch to missing block")?;
                predecessors[target].insert(b.name.clone());
            }
        }
    }
    let mut cuts = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        let mut phi_seen = false;
        for (n, (_, inst)) in b.instructions.iter().enumerate() {
            if let Inst::Phi(incoming) = inst {
                if n != 0 || phi_seen || incoming.len() != 2 { return Err("only single two-edge prefix phis are supported".into()); }
                phi_seen = true;
                let parents: BTreeSet<_> = incoming.iter().map(|(_, p)| p.clone()).collect();
                if parents.len() != incoming.len() || parents != predecessors[i] { return Err("phi predecessor mismatch".into()); }
                cuts.push(i);
            }
        }
    }
    if cuts.len() > 2 { return Err("at most two prefix cutpoints are supported".into()); }
    Ok(Cfg { blocks, labels, cuts })
}

#[derive(crate::StackClone, Debug)]
struct Vector { ty: Ty, expr: Arc<VectorExpr> }
#[derive(Clone, Debug)]
enum VectorExpr {
    Poison, Zero,
    Insert(Vector, NodeId, u64),
    RepeatFirst(Vector),
    Reinterpret(Vector),
    Scalar(NodeId),
    Xor(Vector, Vector),
    Load { address: NodeId, byte: NodeId, active: Option<(NodeId, NodeId)> },
}
#[derive(crate::StackClone, Debug)]
enum Value { Scalar(Ty, NodeId), Vector(Vector), Mask(Ty, NodeId, NodeId) }
impl Value {
    #[crate::grows_stack]
    fn ty(&self) -> &Ty {
        match self { Self::Scalar(ty, _) | Self::Mask(ty, ..) => ty, Self::Vector(v) => &v.ty }
    }
    fn scalar(&self) -> Result<NodeId> {
        match self { Self::Scalar(_, n) => Ok(*n), _ => Err("expected scalar operand".into()) }
    }
    fn vector(&self) -> Result<Vector> {
        match self { Self::Vector(v) => Ok(v.clone()), _ => Err("expected vector operand".into()) }
    }
}

#[derive(Clone)]
struct State {
    env: BTreeMap<String, Value>,
    reach: NodeId,
    byte: NodeId,
    processed: NodeId,
    checks: NodeId,
    origin: Option<usize>,
    origin_index: Option<NodeId>,
    visited: BTreeSet<usize>,
}

struct Builder {
    cfg: Cfg, abi: VectorAbi, binding: String,
    domain: MemorySemantics,
    g: SemGraph, params: Vec<SemParam>, goals: Vec<Obligation>,
    base: NodeId, length: NodeId, key: NodeId,
    watch: NodeId, watch_address: NodeId, initial: NodeId, scale: NodeId, probe: NodeId,
    target: NodeId, validity: NodeId,
    seeds: BTreeMap<usize, State>, covered: BTreeSet<usize>,
    public_cutpoints: BTreeSet<NodeId>,
    normal_forms: BTreeMap<NodeId, NodeId>,
    emitted: BTreeSet<(NodeId, NodeId)>,
    stores: usize,
}
impl Builder {
    #[crate::grows_stack]
    fn param(g: &mut SemGraph, params: &mut Vec<SemParam>, name: &str, bits: u16) -> NodeId {
        let index = params.len();
        let ty = SemTy::Bv(bits);
        params.push(SemParam { index, name: name.into(), ty, signed: false });
        g.param(index, name, ty)
    }
    #[crate::grows_stack]
    fn new(cfg: Cfg, abi: VectorAbi, binding: String, domain: MemorySemantics) -> Self {
        let mut g = SemGraph::new(); let mut params = Vec::new();
        let base = Self::param(&mut g, &mut params, "base", 64);
        let length = Self::param(&mut g, &mut params, "length", 64);
        let key = Self::param(&mut g, &mut params, "phase_key", 32);
        let capacity = if domain == MemorySemantics::PhysicalSpan {
            Some(Self::param(&mut g, &mut params, "capacity", 64))
        } else { None };
        let (watch, watch_address) = if domain == MemorySemantics::RawModular {
            let address = Self::param(&mut g, &mut params, "watched_address", 64);
            (g.bv_sub(address, base), address)
        } else {
            let index = Self::param(&mut g, &mut params, "watched_index", 64);
            (index, g.bv_add(base, index))
        };
        let initial = Self::param(&mut g, &mut params, "arbitrary_initial_byte", 8);
        let scalable = matches!(abi.policy, PrefixPolicy::Scalable { .. });
        let scale = if domain == MemorySemantics::RawModular && !scalable {
            g.bv_const(64, 1)
        } else { Self::param(&mut g, &mut params, "architectural_vscale", 64) };
        let probe = Self::param(&mut g, &mut params, "arbitrary_access_lane", 64);
        let mut validity = match capacity {
            Some(capacity) => valid_span(&mut g, base, length, capacity),
            None => g.bool_const(true),
        };
        if domain == MemorySemantics::PhysicalSpan || scalable {
            let one = g.bv_const(64, 1); let sixteen = g.bv_const(64, 16);
            let positive = g.bv_ule(one, scale); let bounded = g.bv_ule(scale, sixteen);
            let vl_valid = g.and(positive, bounded); validity = g.and(validity, vl_valid);
        }
        let target = processed_prefix(&mut g, length, &abi);
        Self { cfg, abi, binding, domain, g, params, goals: Vec::new(), base, length, key,
            watch, watch_address, initial, scale, probe, target, validity, seeds: BTreeMap::new(),
            covered: BTreeSet::new(), public_cutpoints: BTreeSet::new(),
            normal_forms: BTreeMap::new(), emitted: BTreeSet::new(), stores: 0 }
    }
    /// Exact Bv(64) constant multiplication, including modular overflow.
    /// LLVM vector element counts are constants; emitting a generic multiply
    /// would needlessly leave the strict bit-blaster's supported arithmetic.
    fn scaled_width(g: &mut SemGraph, scale: NodeId, mut bytes: u64) -> Result<NodeId> {
        let mut product: Option<NodeId> = None;
        while bytes != 0 {
            let shift_bits = bytes.trailing_zeros();
            let term = if shift_bits == 0 { scale } else {
                let shift = g.bv_const(64, shift_bits as u128);
                g.bv_shl(scale, shift)
            };
            product = Some(match product { Some(previous) => g.bv_add(previous, term), None => term });
            bytes &= bytes - 1;
        }
        product.ok_or_else(|| "zero-sized scalable vector".into())
    }

    fn width(&mut self, ty: &Ty) -> Result<NodeId> {
        let (scalable, bytes) = ty.vector_bytes()?;
        if scalable { Self::scaled_width(&mut self.g, self.scale, bytes) }
        else { Ok(self.g.bv_const(64, bytes as u128)) }
    }

    /// Canonical linear arithmetic in Z/(2^64). This only cancels/reassociates
    /// actual SSA add/sub and constant shifts; it adds no range assumptions.
    /// In particular (base+watch)-(base+index) becomes watch-index even when
    /// the physical address wraps. LLVM shift definedness is checked separately.
    fn normalize64(&mut self, node: NodeId) -> NodeId {
        if let Some(&normal) = self.normal_forms.get(&node) { return normal; }
        let basis = if self.domain == MemorySemantics::RawModular {
            Some((self.watch_address, self.base, self.watch))
        } else { None };
        let normal = Self::normalize64_in_graph(&mut self.g, node, basis);
        self.normal_forms.insert(node, normal);
        self.normal_forms.insert(normal, normal);
        normal
    }
    fn normalize64_in_graph(g: &mut SemGraph, node: NodeId,
        basis: Option<(NodeId, NodeId, NodeId)>) -> NodeId {
        super::sem::normalize_modular64(g, node, basis)
    }
    fn add64(&mut self, a: NodeId, b: NodeId) -> NodeId {
        let node = self.g.bv_add(a, b); self.normalize64(node)
    }
    fn sub64(&mut self, a: NodeId, b: NodeId) -> NodeId {
        let node = self.g.bv_sub(a, b); self.normalize64(node)
    }
    #[crate::grows_stack]
    fn operand(&mut self, env: &BTreeMap<String, Value>, ty: &Ty, operand: &Operand) -> Result<Value> {
        let value = match operand {
            Operand::Name(name) => env.get(name).cloned().ok_or_else(|| format!("undefined/non-dominating SSA value {name}"))?,
            Operand::Number(n) => {
                let bits = match ty { Ty::Int(n) => *n, _ => return Err("non-integer literal".into()) };
                let node = if bits == 1 {
                    match *n { 0 => self.g.bool_const(false), 1 | -1 => self.g.bool_const(true),
                        _ => return Err("unsupported noncanonical i1 literal".into()) }
                } else { self.g.bv_const(bits, *n as u128) };
                Value::Scalar(ty.clone(), node)
            }
            Operand::Poison | Operand::Zero => {
                if !matches!(ty, Ty::Vector { .. }) { return Err("scalar poison/aggregate constant unsupported".into()); }
                Value::Vector(Vector { ty: ty.clone(), expr: Arc::new(if matches!(operand, Operand::Poison) { VectorExpr::Poison } else { VectorExpr::Zero }) })
            }
        };
        if value.ty() != ty { return Err("SSA operand type mismatch".into()); }
        Ok(value)
    }
    #[crate::grows_stack]
    fn scalar(&mut self, state: &State, ty: &Ty, operand: &Operand) -> Result<NodeId> {
        self.operand(&state.env, ty, operand)?.scalar()
    }
    fn check(&mut self, state: &mut State, check: NodeId) { state.checks = self.g.and(state.checks, check); }
    fn require_public(&self, node: NodeId, address: bool) -> Result<()> {
        let mut pending = vec![node];
        let mut seen = BTreeSet::new();
        while let Some(node) = pending.pop() {
            if !seen.insert(node) { continue; }
            match self.g.op(node) {
                SemOp::Param { .. } if node == self.length || node == self.scale ||
                    self.public_cutpoints.contains(&node) || (address && node == self.base) => (),
                SemOp::Param { .. } => return Err("secret/data-dependent branch, lane mask, pointer or loop progress".into()),
                op => pending.extend(op.children()),
            }
        }
        Ok(())
    }
    fn active(&mut self, range: Option<(NodeId, NodeId)>, lane: NodeId) -> NodeId {
        if let Some((_, end)) = range {
            // The intrinsic interpreter rejects every nonzero start.
            self.g.bv_ult(lane, end)
        } else { self.g.bool_const(true) }
    }
    fn mask(&mut self, state: &State, ty: &Ty, operand: &Operand) -> Result<(NodeId, NodeId)> {
        match self.operand(&state.env, ty, operand)? {
            Value::Mask(_, start, end) => Ok((start, end)), _ => Err("expected active-lane mask".into()),
        }
    }
    /// Quantifies ALL accessed lanes, even when the watched byte is outside.
    fn access(&mut self, state: &mut State, address: NodeId, ty: &Ty, mask: Option<(NodeId, NodeId)>) -> Result<()> {
        if !matches!(ty, Ty::Vector { bits: 8, .. }) { return Err("only actual i8 vector memory accesses supported".into()); }
        self.require_public(address, true)?;
        let width = self.width(ty)?;
        let in_vector = self.g.bv_ult(self.probe, width);
        let active = self.active(mask, self.probe);
        let accessed = self.g.and(in_vector, active);
        let rel = self.sub64(address, self.base);
        let in_span = self.g.bv_ult(rel, self.length);
        let remaining = self.sub64(self.length, rel);
        let lane_fits = self.g.bv_ult(self.probe, remaining);
        let mut valid = self.g.and(in_span, lane_fits);
        if self.domain == MemorySemantics::PhysicalSpan {
            let after_base = self.g.bv_ule(self.base, address);
            valid = self.g.and(after_base, valid);
        }
        let safe = self.g.implies(accessed, valid);
        self.check(state, safe);
        Ok(())
    }
    fn scalar_byte(&mut self, scalar: NodeId, byte: NodeId) -> NodeId {
        let bits = self.g.bv_width(scalar);
        let byte = if self.abi.byte_order == ByteOrder::Big {
            let last = self.g.bv_const(64, (bits / 8 - 1) as u128); self.g.bv_sub(last, byte)
        } else { byte };
        let shift = if bits < 64 { self.g.bv_trunc(byte, bits) } else { byte };
        let three = self.g.bv_const(bits, 3);
        let shift = self.g.bv_shl(shift, three);
        let value = self.g.bv_lshr(scalar, shift);
        self.g.bv_trunc(value, 8)
    }
    /// Returns the byte and its definedness/address-equality premise. The
    /// premise is proved under the actual store hit, never assumed.
    #[crate::grows_stack]
    fn byte_at(&mut self, vector: &Vector, index: NodeId, watched_address: NodeId) -> Result<(NodeId, NodeId)> {
        let yes = self.g.bool_const(true);
        Ok(match vector.expr.as_ref() {
            VectorExpr::Poison => (self.g.bv_const(8, 0), self.g.bool_const(false)),
            VectorExpr::Zero => (self.g.bv_const(8, 0), yes),
            VectorExpr::Scalar(value) => (self.scalar_byte(*value, index), yes),
            VectorExpr::Reinterpret(source) => self.byte_at(source, index, watched_address)?,
            VectorExpr::RepeatFirst(source) => {
                let bits = match source.ty { Ty::Vector { bits, .. } => bits, _ => unreachable!() };
                let bytes = (bits / 8) as u64;
                if !bytes.is_power_of_two() { return Err("non-power-of-two splat element size".into()); }
                let mask = self.g.bv_const(64, (bytes - 1) as u128);
                let inside = self.g.bv_and(index, mask);
                self.byte_at(source, inside, watched_address)?
            }
            VectorExpr::Insert(source, value, lane) => {
                let bits = self.g.bv_width(*value);
                let bytes = (bits / 8) as u64;
                if !bytes.is_power_of_two() { return Err("non-power-of-two inserted element size".into()); }
                let shift = self.g.bv_const(64, bytes.trailing_zeros() as u128);
                let element = self.g.bv_lshr(index, shift);
                let wanted = self.g.bv_const(64, *lane as u128);
                let selected = self.g.bv_eq(element, wanted);
                let mask = self.g.bv_const(64, (bytes - 1) as u128);
                let within = self.g.bv_and(index, mask);
                let inserted = self.scalar_byte(*value, within);
                let (old, old_safe) = self.byte_at(source, index, watched_address)?;
                let safe = self.g.or(selected, old_safe);
                (self.g.ite(selected, inserted, old), safe)
            }
            VectorExpr::Xor(a, b) => {
                let (a, sa) = self.byte_at(a, index, watched_address)?;
                let (b, sb) = self.byte_at(b, index, watched_address)?;
                (self.g.bv_xor(a, b), self.g.and(sa, sb))
            }
            VectorExpr::Load { address, byte, active } => {
                let source_address = self.add64(*address, index);
                let watched_address = self.normalize64(watched_address);
                let same = self.g.bv_eq(source_address, watched_address);
                let active = self.active(*active, index);
                let safe = self.g.implies(active, same);
                let zero = self.g.bv_const(8, 0);
                (self.g.ite(active, *byte, zero), safe)
            }
        })
    }
    fn store(&mut self, state: &mut State, ty: &Ty, value: &Operand, pointer: &Operand,
        mask: Option<(NodeId, NodeId)>) -> Result<()> {
        let address = self.scalar(state, &Ty::Ptr, pointer)?;
        self.access(state, address, ty, mask)?;
        let vector = self.operand(&state.env, ty, value)?.vector()?;
        let watched_address = self.watch_address;
        let lane = self.sub64(watched_address, address);
        let width = self.width(ty)?;
        let in_vector = self.g.bv_ult(lane, width);
        let active = self.active(mask, lane);
        let hit = self.g.and(in_vector, active);
        let (byte, safe) = self.byte_at(&vector, lane, watched_address)?;
        let safe = self.g.implies(hit, safe); self.check(state, safe);
        let actual = self.g.ite(hit, byte, state.byte);
        let rel = self.sub64(address, self.base);
        let count = match mask {
            Some((_, end)) => {
                let full = self.g.bv_ule(width, end);
                self.g.ite(full, width, end)
            }
            None => width,
        };
        let end = self.add64(rel, count);
        let contiguous = self.g.bv_eq(rel, state.processed);
        let ordered = self.g.bv_ule(state.processed, end);
        let bounded = self.g.bv_ule(end, self.target);
        let advance = self.g.and(ordered, bounded);
        let advance = self.g.and(contiguous, advance);
        let store = self.stores; self.stores += 1;
        // These are independently checked scalar lemmas, not extra input
        // premises. The sealed plan requires their evidence before the later
        // frame rewrite can become authority.
        self.record_components(format!("actual-store-{store}:contiguous-bounded-progress"), state.reach, advance);
        state.reach = self.g.and(state.reach, advance);
        self.record_components(format!("actual-store-{store}:defined-access-and-value"), state.reach, state.checks);
        state.checks = self.g.bool_const(true);
        let expected = prefix_byte(&mut self.g, self.initial, self.key, self.watch, end);
        let frame = self.g.bv_eq(actual, expected);
        let before = self.g.bv_ult(self.watch, state.processed);
        let through = self.g.bv_ult(self.watch, end);
        let not_before = self.g.not(before);
        let middle = self.g.and(not_before, through);
        let after = self.g.not(through);
        let first_two = self.g.or(before, middle);
        let coverage = self.g.or(first_two, after);
        self.record_components(format!("actual-store-{store}:watched-partition-coverage"), state.reach, coverage);
        for (part, region) in [before, middle, after].into_iter().enumerate() {
            let reach = self.g.and(state.reach, region);
            self.record_components(format!("actual-store-{store}:byte-frame-part-{part}"), reach, frame);
        }
        // Proof-directed DAG cut: all actual load snapshots and the actual
        // stored value occurred in the frame goals above. Only after recording
        // their exhaustive obligations do later instructions use this equal
        // canonical prefix. No instruction/write or watched byte is omitted.
        state.byte = expected;
        state.processed = end;
        Ok(())
    }
    fn execute(&mut self, state: &mut State, inst: &Inst) -> Result<Option<Value>> {
        let value = match inst {
            Inst::Binary(op, ty, a, b) => {
                let a = self.operand(&state.env, ty, a)?; let b = self.operand(&state.env, ty, b)?;
                if matches!(ty, Ty::Vector { bits: 8, .. }) && op == "xor" {
                    Value::Vector(Vector { ty: ty.clone(), expr: Arc::new(VectorExpr::Xor(a.vector()?, b.vector()?)) })
                } else {
                    if !matches!(ty, Ty::Int(8 | 32 | 64)) { return Err("unsupported binary type".into()); }
                    let a = a.scalar()?; let b = b.scalar()?;
                    if op == "shl" || op == "lshr" {
                        let bits = self.g.bv_width(a); let limit = self.g.bv_const(bits, bits as u128);
                        let safe = self.g.bv_ult(b, limit); self.check(state, safe);
                    }
                    let n = match op.as_str() {
                        "add" => self.g.bv_add(a, b), "sub" => self.g.bv_sub(a, b),
                        "and" => self.g.bv_and(a, b), "xor" => self.g.bv_xor(a, b),
                        "shl" => self.g.bv_shl(a, b), "lshr" => self.g.bv_lshr(a, b),
                        _ => return Err("unsupported binary".into()),
                    };
                    let n = if self.g.ty(n) == SemTy::Bv(64) { self.normalize64(n) } else { n };
                    Value::Scalar(ty.clone(), n)
                }
            }
            Inst::Compare(op, ty, a, b) => {
                if !matches!(ty, Ty::Int(8 | 32 | 64)) { return Err("unsupported comparison type".into()); }
                let a = self.scalar(state, ty, a)?; let b = self.scalar(state, ty, b)?;
                let n = match op.as_str() {
                    "eq" => self.g.bv_eq(a, b), "ult" => self.g.bv_ult(a, b), "ule" => self.g.bv_ule(a, b),
                    "uge" => self.g.bv_ule(b, a), "ugt" => self.g.bv_ult(b, a), _ => unreachable!(),
                };
                Value::Scalar(Ty::Int(1), n)
            }
            Inst::Trunc(from, a, to) => {
                let (f, t) = match (from, to) { (Ty::Int(f), Ty::Int(t)) if f > t && *t >= 8 => (*f, *t), _ => return Err("unsupported truncation".into()) };
                let a = self.scalar(state, &Ty::Int(f), a)?;
                Value::Scalar(to.clone(), self.g.bv_trunc(a, t))
            }
            Inst::Pointer(ty, a) => {
                if *ty != Ty::Int(64) { return Err("non-64-bit inttoptr".into()); }
                Value::Scalar(Ty::Ptr, self.scalar(state, ty, a)?)
            }
            Inst::Insert(ty, source, et, element, lane) => {
                match (ty, et) {
                    (Ty::Vector { lanes, bits, .. }, Ty::Int(eb)) if bits == eb && *bits >= 8 && lane < lanes => (),
                    _ => return Err("invalid vector insertion".into()),
                }
                let source = self.operand(&state.env, ty, source)?.vector()?;
                let element = self.scalar(state, et, element)?;
                Value::Vector(Vector { ty: ty.clone(), expr: Arc::new(VectorExpr::Insert(source, element, *lane)) })
            }
            Inst::Shuffle(ty, source, other_ty, other, mask_ty) => {
                let result_ty = match (ty, mask_ty) {
                    (Ty::Vector { scalable, bits, .. }, Ty::Vector { scalable: ms, lanes, bits: 32 }) if scalable == ms =>
                        Ty::Vector { scalable: *scalable, lanes: *lanes, bits: *bits },
                    _ => return Err("unsupported shuffle shape".into()),
                };
                if ty != other_ty || !matches!(other, Operand::Poison) { return Err("only explicit zero-index splat shuffle supported".into()); }
                let source = self.operand(&state.env, ty, source)?.vector()?;
                Value::Vector(Vector { ty: result_ty, expr: Arc::new(VectorExpr::RepeatFirst(source)) })
            }
            Inst::Cast(from, a, to) => {
                let a = self.operand(&state.env, from, a)?;
                match (from, to) {
                    (Ty::Vector { scalable: false, .. }, Ty::Int(bits)) => {
                        let (_, bytes) = from.vector_bytes()?;
                        if bytes * 8 != *bits as u64 { return Err("bitcast width mismatch".into()); }
                        let source = a.vector()?; let mut packed = self.g.bv_const(*bits, 0);
                        for i in 0..bytes {
                            let index = self.g.bv_const(64, i as u128);
                            let watched = self.g.bv_const(64, 0);
                            let (byte, safe) = self.byte_at(&source, index, watched)?; self.check(state, safe);
                            let byte = self.g.bv_zext(byte, *bits);
                            let shift = if self.abi.byte_order == ByteOrder::Little { i } else { bytes - 1 - i } * 8;
                            let shift = self.g.bv_const(*bits, shift as u128);
                            let byte = self.g.bv_shl(byte, shift); packed = self.g.bv_or(packed, byte);
                        }
                        Value::Scalar(to.clone(), packed)
                    }
                    (Ty::Vector { .. }, Ty::Vector { .. }) => {
                        if from.vector_bytes()? != to.vector_bytes()? { return Err("vector bitcast size mismatch".into()); }
                        Value::Vector(Vector { ty: to.clone(), expr: Arc::new(VectorExpr::Reinterpret(a.vector()?)) })
                    }
                    (Ty::Int(bits), Ty::Vector { scalable: false, .. }) => {
                        if to.vector_bytes()?.1 * 8 != *bits as u64 { return Err("bitcast width mismatch".into()); }
                        Value::Vector(Vector { ty: to.clone(), expr: Arc::new(VectorExpr::Scalar(a.scalar()?)) })
                    }
                    _ => return Err("unsupported bitcast".into()),
                }
            }
            Inst::Select(c, ty, a, b) => {
                let c = self.scalar(state, &Ty::Int(1), c)?;
                let a = self.scalar(state, ty, a)?; let b = self.scalar(state, ty, b)?;
                Value::Scalar(ty.clone(), self.g.ite(c, a, b))
            }
            Inst::Load(ty, pointer) => {
                let address = self.scalar(state, &Ty::Ptr, pointer)?; self.access(state, address, ty, None)?;
                Value::Vector(Vector { ty: ty.clone(), expr: Arc::new(VectorExpr::Load { address, byte: state.byte, active: None }) })
            }
            Inst::Store(ty, value, pointer) => { self.store(state, ty, value, pointer, None)?; return Ok(None); }
            Inst::Call(ty, name, args) => {
                match name.as_str() {
                    "@llvm.vscale.i64" if *ty == Ty::Int(64) && args.is_empty() => {
                        if !matches!(self.abi.policy, PrefixPolicy::Scalable { .. }) { return Err("vscale in fixed-vector policy".into()); }
                        Value::Scalar(Ty::Int(64), self.scale)
                    }
                    "@llvm.get.active.lane.mask.nxv16i1.i64" => {
                        let expected = Ty::Vector { scalable: true, lanes: 16, bits: 1 };
                        if *ty != expected || args.len() != 2 || args.iter().any(|(t, _)| *t != Ty::Int(64)) { return Err("active-lane intrinsic signature mismatch".into()); }
                        let start = self.scalar(state, &args[0].0, &args[0].1)?;
                        let end = self.scalar(state, &args[1].0, &args[1].1)?;
                        if !matches!(self.g.op(start), SemOp::BvConst { bits: 0, .. }) {
                            return Err("only exact zero-start active-lane masks are supported".into());
                        }
                        self.require_public(end, false)?;
                        Value::Mask(expected, start, end)
                    }
                    "@llvm.masked.load.nxv16i8.p0" => {
                        let vt = Ty::Vector { scalable: true, lanes: 16, bits: 8 };
                        let mt = Ty::Vector { scalable: true, lanes: 16, bits: 1 };
                        if *ty != vt || args.len() != 4 || args[0].0 != Ty::Ptr || args[1].0 != Ty::Int(32) || args[2].0 != mt || args[3].0 != vt || !matches!(args[1].1, Operand::Number(1)) || !matches!(args[3].1, Operand::Zero) {
                            return Err("unsupported masked-load ABI/passthrough/alignment".into());
                        }
                        let address = self.scalar(state, &Ty::Ptr, &args[0].1)?;
                        let mask = self.mask(state, &mt, &args[2].1)?;
                        self.access(state, address, &vt, Some(mask))?;
                        Value::Vector(Vector { ty: vt, expr: Arc::new(VectorExpr::Load { address, byte: state.byte, active: Some(mask) }) })
                    }
                    "@llvm.masked.store.nxv16i8.p0" => {
                        let vt = Ty::Vector { scalable: true, lanes: 16, bits: 8 };
                        let mt = Ty::Vector { scalable: true, lanes: 16, bits: 1 };
                        if *ty != Ty::Void || args.len() != 4 || args[0].0 != vt || args[1].0 != Ty::Ptr || args[2].0 != Ty::Int(32) || args[3].0 != mt || !matches!(args[2].1, Operand::Number(1)) {
                            return Err("unsupported masked-store ABI/alignment".into());
                        }
                        let mask = self.mask(state, &mt, &args[3].1)?;
                        self.store(state, &vt, &args[0].1, &args[1].1, Some(mask))?;
                        return Ok(None);
                    }
                    _ => return Err(format!("unsupported vector intrinsic {name}")),
                }
            }
            Inst::Phi(..) => return Err("phi must be handled at an inductive cutpoint".into()),
        };
        Ok(Some(value))
    }
    fn invariant(&mut self, cut: usize, index: NodeId) -> NodeId {
        let bounded = self.g.bv_ule(index, self.target);
        let alignment = match self.abi.policy { PrefixPolicy::Fixed { bytes, .. } => bytes, _ => 4 };
        let mask = self.g.bv_const(64, (alignment - 1) as u128);
        let low = self.g.bv_and(index, mask); let zero = self.g.bv_const(64, 0);
        let aligned = self.g.bv_eq(low, zero);
        // The last predicated tail may end at an unaligned byte length.
        let aligned = if self.cfg.cuts.len() == 2 && cut == self.cfg.cuts[1] {
            let finished = self.g.bv_eq(index, self.target); self.g.or(aligned, finished)
        } else { aligned };
        let minimum = self.g.bv_const(64, self.abi.minimum() as u128);
        let active = self.g.bv_ule(minimum, self.length);
        let bounded = self.g.and(bounded, active);
        self.g.and(bounded, aligned)
    }
    fn depends_on(&self, node: NodeId, parameter: NodeId) -> bool {
        let mut pending = vec![node]; let mut seen = BTreeSet::new();
        while let Some(node) = pending.pop() {
            if node == parameter { return true; }
            if seen.insert(node) { pending.extend(self.g.op(node).children()); }
        }
        false
    }
    fn record_goal(&mut self, name: String, reach: NodeId, property: NodeId) {
        if matches!(self.g.op(property), SemOp::BoolConst(true)) ||
            !self.emitted.insert((reach, property)) { return; }
        let goal = self.g.implies(reach, property);
        let id = format!("{}:{}", self.domain.semantics_id(), self.binding);
        self.goals.push(Obligation::new(name.clone(), id,
            ObligationKind::TranslationVal { fn_name: self.binding.clone(), stage: name },
            self.params.clone(), self.g.clone(), goal));
    }
    /// A conjunction of conditional goals is exactly the original goal.
    /// Architectural vscale has sixteen exhaustive values, but every byte,
    /// length, pointer, phase and loop counter remains universally 64-bit.
    fn record_components(&mut self, name: String, reach: NodeId, property: NodeId) {
        let mut pending = vec![(reach, property)]; let mut component = 0;
        while let Some((reach, property)) = pending.pop() {
            match self.g.op(property).clone() {
                SemOp::And(a, b) => { pending.push((reach, b)); pending.push((reach, a)); }
                SemOp::Implies(condition, property) => {
                    let reach = self.g.and(reach, condition); pending.push((reach, property));
                }
                _ => {
                    let label = format!("{name}:component-{component}"); component += 1;
                    if matches!(self.abi.policy, PrefixPolicy::Scalable { .. }) &&
                        self.depends_on(property, self.scale) {
                        for scale in 1..=16 {
                            let value = self.g.bv_const(64, scale);
                            let case = self.g.bv_eq(self.scale, value);
                            let reach = self.g.and(reach, case);
                            self.record_goal(format!("{label}:vscale-{scale}"), reach, property);
                        }
                    } else { self.record_goal(label, reach, property); }
                }
            }
        }
    }
    fn emit(&mut self, name: String, state: &State, property: NodeId) {
        let property = self.g.and(state.checks, property);
        self.record_components(name, state.reach, property);
    }
    #[crate::grows_stack]
    fn arrive(&mut self, block: usize, predecessor: &str, mut state: State) -> Result<()> {
        if !self.cfg.cuts.contains(&block) { return self.walk(block, state, false); }
        let inst = self.cfg.blocks[block].instructions[0].clone();
        let incoming = match inst.1 { Inst::Phi(incoming) => incoming, _ => unreachable!() };
        let operand = &incoming.iter().find(|(_, p)| p == predecessor).ok_or("missing phi edge")?.0;
        let next = self.scalar(&state, &Ty::Int(64), operand)?;
        self.require_public(next, false)?;
        let mut property = self.invariant(block, next);
        let expected = prefix_byte(&mut self.g, self.initial, self.key, self.watch, next);
        let memory = self.g.bv_eq(state.byte, expected); property = self.g.and(property, memory);
        if let Some(origin) = state.origin {
            if block == origin {
                let progressed = self.g.bv_ult(state.origin_index.unwrap(), next);
                property = self.g.and(property, progressed);
            } else if block < origin {
                return Err("cross-cutpoint cycle is not a supported prefix loop".into());
            }
        }
        let name = format!("{}->{}:prefix-memory-bounds-rank", predecessor, self.cfg.blocks[block].name);
        self.emit(name, &state, property);
        if !self.seeds.contains_key(&block) {
            let index = Self::param(&mut self.g, &mut self.params, &format!("cutpoint_{block}_index"), 64);
            self.public_cutpoints.insert(index);
            let invariant = self.invariant(block, index);
            let active_min = self.g.bv_const(64, self.abi.minimum() as u128);
            let active = self.g.bv_ule(active_min, self.length);
            let valid = self.g.and(self.validity, active);
            state.reach = self.g.and(valid, invariant);
            state.byte = prefix_byte(&mut self.g, self.initial, self.key, self.watch, index);
            state.processed = index;
            state.checks = self.g.bool_const(true);
            state.origin = Some(block); state.origin_index = Some(index); state.visited.clear();
            state.env.insert(inst.0.ok_or("phi without result")?, Value::Scalar(Ty::Int(64), index));
            self.seeds.insert(block, state);
        }
        Ok(())
    }
    #[crate::grows_stack]
    fn walk(&mut self, block: usize, mut state: State, skip_phi: bool) -> Result<()> {
        if !state.visited.insert(block) { return Err("cycle without an inductive phi cutpoint".into()); }
        self.covered.insert(block);
        let b = self.cfg.blocks[block].clone();
        for (n, (name, inst)) in b.instructions.iter().enumerate() {
            if skip_phi && n == 0 { continue; }
            let value = self.execute(&mut state, inst)?;
            if let (Some(name), Some(value)) = (name, value) { state.env.insert(name.clone(), value); }
        }
        match b.term {
            Term::Return(ty, value) => {
                if ty != Ty::Int(64) { return Err("vector prefix has a non-U64 actual return".into()); }
                let actual = self.scalar(&state, &Ty::Int(64), &value)?;
                let count = self.g.bv_eq(actual, self.target);
                let expected = prefix_byte(&mut self.g, self.initial, self.key, self.watch, self.target);
                let memory = self.g.bv_eq(state.byte, expected);
                let property = self.g.and(count, memory);
                self.emit(format!("{}:exit-return-and-frame", b.name), &state, property);
            }
            Term::Branch(condition, yes, no) => {
                if let Some(condition) = condition {
                    let c = self.scalar(&state, &Ty::Int(1), &condition)?;
                    self.require_public(c, false)?;
                    let mut false_state = state.clone();
                    state.reach = self.g.and(state.reach, c);
                    let nc = self.g.not(c); false_state.reach = self.g.and(false_state.reach, nc);
                    let yes = self.cfg.labels[&yes]; let no = self.cfg.labels[&no.ok_or("missing false edge")?];
                    self.arrive(yes, &b.name, state)?; self.arrive(no, &b.name, false_state)?;
                } else {
                    let target = self.cfg.labels[&yes]; self.arrive(target, &b.name, state)?;
                }
            }
        }
        Ok(())
    }
    fn build(mut self) -> Result<VectorProofPlan> {
        match self.abi.policy {
            PrefixPolicy::Fixed { .. } if self.cfg.cuts.len() != 1 => return Err("fixed policy needs exactly one loop cutpoint".into()),
            PrefixPolicy::Scalable { .. } if self.cfg.cuts.len() != 2 => return Err("scalable policy needs bulk and tail cutpoints".into()),
            _ => (),
        }
        let mut env = BTreeMap::new();
        env.insert("%0".into(), Value::Scalar(Ty::Int(64), self.base));
        env.insert("%1".into(), Value::Scalar(Ty::Int(64), self.length));
        env.insert("%2".into(), Value::Scalar(Ty::Int(32), self.key));
        let checks = self.g.bool_const(true);
        let processed = self.g.bv_const(64, 0);
        let state = State { env, reach: self.validity, byte: self.initial, processed, checks,
            origin: None, origin_index: None, visited: BTreeSet::new() };
        if matches!(self.abi.policy, PrefixPolicy::Scalable { .. }) {
            let mut covered = self.g.bool_const(false);
            for scale in 1..=16 {
                let value = self.g.bv_const(64, scale);
                let case = self.g.bv_eq(self.scale, value);
                covered = self.g.or(covered, case);
            }
            self.record_goal("architectural-vscale-partition-complete".into(), self.validity, covered);
        }
        self.walk(0, state, false)?;
        let cuts = self.cfg.cuts.clone();
        for cut in &cuts {
            let state = self.seeds.get(cut).cloned().ok_or("unreachable inductive cutpoint")?;
            self.walk(*cut, state, true)?;
        }
        if self.covered.len() != self.cfg.blocks.len() { return Err("uninterpreted/unreachable LLVM block".into()); }
        let cutpoints = cuts.iter().map(|i| self.cfg.blocks[*i].name.clone()).collect();
        Ok(VectorProofPlan { binding: self.binding, abi: self.abi, obligations: self.goals, cutpoints, domain: self.domain })
    }
}

/// Interpret the actual selected LLVM body and construct universal obligations.
/// `body` is the text INSIDE one `unsafe llvm` block, not its feature guard.
/// Unknown operations, ABI shapes, non-prefix cycles and unvisited code fail closed.
pub fn plan_vector_memory(body: &str, abi: &VectorAbi) -> Result<VectorMemoryPlan> {
    abi.validate()?;
    if abi.memory_domain_identity == RAW_MODULAR_MEMORY_DOMAIN_ID {
        return Err("raw modular state evidence cannot enter the physical-span proof API".into());
    }
    let cfg = parse(body)?;
    let inner = Builder::new(cfg, abi.clone(), identity(body, abi, MemorySemantics::PhysicalSpan), MemorySemantics::PhysicalSpan).build()?;
    Ok(VectorMemoryPlan { inner })
}

/// Interpret the SAME actual SSA body over total modular64 bytes. All watches,
/// bases and lengths are arbitrary Bv(64); no capacity or nonwrapping-span
/// premise is introduced. Vscale retains its public architectural 1..16 domain.
pub fn plan_raw_vector_memory(body: &str, abi: &VectorAbi) -> Result<RawVectorMemoryPlan> {
    let abi = raw_abi(abi);
    abi.validate()?;
    let cfg = parse(body)?;
    let binding = identity(body, &abi, MemorySemantics::RawModular);
    let inner = Builder::new(cfg, abi, binding, MemorySemantics::RawModular).build()?;
    Ok(RawVectorMemoryPlan { inner })
}

/// Non-authoritative cache partitioning. Root must authenticate canonical
/// owner/allocation/borrow/base/cap provenance before supplying these bytes.
/// Content writes change the snapshot key, not the live-allocation instance.
pub fn vector_span_instantiation_key(proof_binding: &str, authenticated_provenance: &[u8]) -> String {
    framed_hash(&[b"cinch-vector-span-instantiation@1;physical-live-span",
        proof_binding.as_bytes(), authenticated_provenance])
}

pub fn vector_span_snapshot_key(instance_key: &str, content_epoch: &[u8]) -> String {
    framed_hash(&[b"cinch-vector-span-snapshot@1;content-epoch",
        instance_key.as_bytes(), content_epoch])
}

fn framed_hash(fields: &[&[u8]]) -> String {
    let mut hash = Sha256::new();
    for field in fields {
        hash.update((field.len() as u64).to_le_bytes()); hash.update(field);
    }
    format!("{:x}", hash.finalize())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimitiveBodySelection { Selected, RuntimeVariant { body_index: usize } }

/// Actual emitter facts supplied by its exact implementation-unit mapping.
/// Feature strings establish the ISA/mode context, never the memory theorem.
pub struct PrimitiveEmissionContext<'a> {
    pub profile: &'a crate::core::TargetProfile,
    pub data_layout: &'a str,
    pub llvm_features: &'a str,
    pub streaming_body_attribute: bool,
    pub memory_domain_identity: &'a str,
}

pub struct SelectedPrimitiveVectorPlan {
    pub actual_abi: VectorAbi,
    pub exact_unit: String,
    pub body_index: usize,
    pub required_isa: u64,
    pub plan: VectorMemoryPlan,
}

pub struct SelectedRawPrimitiveVectorPlan {
    pub actual_abi: VectorAbi,
    pub exact_unit: String,
    pub body_index: usize,
    pub required_isa: u64,
    pub plan: RawVectorMemoryPlan,
}

/// Bind a leaf proof to the actual checked Program.prims ABI and selected
/// implementation. No rendered type, basename, CPU-name summary or fabricated
/// ordinary-Core width map is consulted. This does NOT issue a live span witness.
pub fn plan_selected_primitive(program: &crate::core::Program, exact_unit: &str,
    selection: PrimitiveBodySelection, context: &PrimitiveEmissionContext<'_>,
    specification: PrefixPolicy) -> Result<SelectedPrimitiveVectorPlan> {
    let (body, actual_abi, body_index, required_isa) =
        selected_primitive_source(program, exact_unit, selection, context, specification)?;
    let plan = plan_vector_memory(&body.fragment, &actual_abi)?;
    Ok(SelectedPrimitiveVectorPlan { actual_abi, exact_unit: exact_unit.into(),
        body_index, required_isa, plan })
}

/// Actual selected primitive metadata with total-modular64 memory semantics.
/// No physical plan, span premise or allocation witness is manufactured.
pub fn plan_raw_selected_primitive(program: &crate::core::Program, exact_unit: &str,
    selection: PrimitiveBodySelection, context: &PrimitiveEmissionContext<'_>,
    specification: PrefixPolicy) -> Result<SelectedRawPrimitiveVectorPlan> {
    let (body, abi, body_index, required_isa) =
        selected_primitive_source(program, exact_unit, selection, context, specification)?;
    let actual_abi = raw_abi(&abi);
    let plan = plan_raw_vector_memory(&body.fragment, &actual_abi)?;
    Ok(SelectedRawPrimitiveVectorPlan { actual_abi, exact_unit: exact_unit.into(),
        body_index, required_isa, plan })
}

/// A proposed contract is not authority: Prefix plans still require every
/// existing universal LRAT goal. Zero is evaluation of the complete parsed
/// one-block return, not a memory summary for an unknown implementation.
/// Recognize a complete, straight-line scalar load/store body, including its
/// actual SSA operand links, checked machine ABI and byte alignment. This is
/// an existing byte-world operation, not a primitive-name classifier.
pub(crate) fn actual_scalar_memory_effect(primitive: &crate::core::PrimPlan) -> Result<Option<(u16, bool)>> {
    use crate::core::PrimAbiTy as A;
    if primitive.pure || !primitive.runtime_variants.is_empty() || primitive.args.first() != Some(&A::Int { bits: 64, signed: true }) {
        return Ok(None);
    }
    let (bits, write) = match (primitive.args.as_slice(), &primitive.res) {
        ([_], A::Int { bits, signed: false }) => (*bits, false),
        ([_, A::Int { bits, signed: false }], A::Unit) => (*bits, true),
        _ => return Ok(None),
    };
    let bits = u16::try_from(bits).map_err(|_| "scalar memory width exceeds the native semantics")?;
    if !matches!(bits, 8 | 16 | 32 | 64 | 128) { return Ok(None); }
    let body = primitive.bodies.get(primitive.selected).ok_or("actual scalar memory body is absent")?;
    if body.family != "llvm" { return Ok(None); }
    let Ok(cfg) = parse(&body.fragment) else { return Ok(None); };
    let [block] = cfg.blocks.as_slice() else { return Ok(None); };
    let [first, second] = block.instructions.as_slice() else { return Ok(None); };
    let (Some(pointer), Inst::Pointer(Ty::Int(64), Operand::Name(argument))) = first else { return Ok(None); };
    if argument != "%0" { return Ok(None); }
    let valid = if write {
        matches!((&second.0, &second.1, &block.term),
            (None, Inst::Store(Ty::Int(width), Operand::Name(value), Operand::Name(address)), Term::Return(Ty::Void, Operand::Zero))
            if *width == bits && value == "%1" && address == pointer)
    } else {
        matches!((&second.0, &second.1, &block.term),
            (Some(value), Inst::Load(Ty::Int(width), Operand::Name(address)), Term::Return(Ty::Int(returned), Operand::Name(result)))
            if *width == bits && *returned == bits && result == value && address == pointer)
    };
    Ok(valid.then_some((bits, write)))
}

pub(crate) enum InferredRawPrimitivePlan {
    Prefix(SelectedRawPrimitiveVectorPlan),
    Zero { actual_abi: VectorAbi, body_index: usize, required_isa: u64 },
}

fn propose_prefix_policy(cfg: &Cfg, streaming: bool) -> Result<Option<PrefixPolicy>> {
    if cfg.blocks.len() == 1 && cfg.blocks[0].instructions.is_empty()
        && matches!(cfg.blocks[0].term, Term::Return(Ty::Int(64), Operand::Number(0))) {
        return Ok(None);
    }
    let mut shapes = BTreeSet::new();
    for block in &cfg.blocks {
        for (_, instruction) in &block.instructions {
            match instruction {
                Inst::Load(ty @ Ty::Vector { .. }, _) | Inst::Store(ty @ Ty::Vector { .. }, _, _) => {
                    shapes.insert(ty.vector_bytes()?);
                }
                Inst::Call(ty, name, arguments)
                    if name.starts_with("@llvm.masked.load.") || name.starts_with("@llvm.masked.store.") => {
                    if matches!(ty, Ty::Vector { bits: 8.., .. }) { shapes.insert(ty.vector_bytes()?); }
                    for (ty, _) in arguments {
                        if matches!(ty, Ty::Vector { bits: 8.., .. }) { shapes.insert(ty.vector_bytes()?); }
                    }
                }
                _ => {}
            }
        }
    }
    if shapes.len() != 1 { return Err("actual vector memory operations have no unique vector shape".into()); }
    let (scalable, bytes) = *shapes.first().expect("one parsed vector memory shape");
    if !scalable {
        return Ok(Some(PrefixPolicy::Fixed { bytes, minimum_length: bytes }));
    }
    let mut thresholds = BTreeSet::new();
    for (_, instruction) in &cfg.blocks[0].instructions {
        if let Inst::Compare(predicate, Ty::Int(64), Operand::Name(parameter), Operand::Number(minimum)) = instruction {
            if parameter == "%1" && matches!(predicate.as_str(), "ult" | "uge") && matches!(*minimum, 64 | 256) {
                thresholds.insert(*minimum as u64);
            }
        }
    }
    if thresholds.len() != 1 { return Err("actual scalable entry has no unique length threshold".into()); }
    Ok(Some(PrefixPolicy::Scalable { minimum_length: *thresholds.first().expect("one actual threshold"), streaming }))
}

/// Parse the SAME actual body once, infer only a candidate, and use the same
/// canonical ABI/payload projection and existing watched-byte proof Builder.
pub(crate) fn plan_inferred_raw_selected_primitive(program: &crate::core::Program, exact_unit: &str,
    selection: PrimitiveBodySelection, context: &PrimitiveEmissionContext<'_>) -> Result<InferredRawPrimitivePlan> {
    let mut parsed = None;
    let mut zero = false;
    let (body, abi, body_index, required_isa) = selected_primitive_source_with_policy(
        program, exact_unit, selection, context, |body, _| {
            let cfg = parse(&body.fragment)?;
            let policy = propose_prefix_policy(&cfg, context.streaming_body_attribute)?;
            zero = policy.is_none();
            parsed = Some(cfg);
            Ok(policy.unwrap_or(PrefixPolicy::Fixed { bytes: 32, minimum_length: 32 }))
        })?;
    let abi = raw_abi(&abi);
    abi.validate()?;
    if zero { return Ok(InferredRawPrimitivePlan::Zero { actual_abi: abi, body_index, required_isa }); }
    let binding = identity(&body.fragment, &abi, MemorySemantics::RawModular);
    let inner = Builder::new(parsed.expect("actual body parsed once"), abi.clone(), binding,
        MemorySemantics::RawModular).build()?;
    Ok(InferredRawPrimitivePlan::Prefix(SelectedRawPrimitiveVectorPlan {
        actual_abi: abi, exact_unit: exact_unit.into(), body_index, required_isa,
        plan: RawVectorMemoryPlan { inner } }))
}

fn selected_primitive_source<'a>(program: &'a crate::core::Program, exact_unit: &str,
    selection: PrimitiveBodySelection, context: &PrimitiveEmissionContext<'_>,
    specification: PrefixPolicy) -> Result<(&'a crate::core::PrimBodyPlan, VectorAbi, usize, u64)> {
    selected_primitive_source_with_policy(program, exact_unit, selection, context, |_, _| Ok(specification))
}

fn selected_primitive_source_with_policy<'a>(program: &'a crate::core::Program, exact_unit: &str,
    selection: PrimitiveBodySelection, context: &PrimitiveEmissionContext<'_>,
    propose: impl FnOnce(&crate::core::PrimBodyPlan, u64) -> Result<PrefixPolicy>)
    -> Result<(&'a crate::core::PrimBodyPlan, VectorAbi, usize, u64)> {
    use crate::core::PrimAbiTy;
    let mut plans = program.prims.iter().filter(|p| p.unit == exact_unit);
    let primitive = plans.next().ok_or("exact selected primitive unit is absent")?;
    if plans.next().is_some() { return Err("ambiguous checked primitive unit".into()); }
    let mut definitions = program.fns.iter().filter(|f| f.id.0 == exact_unit);
    let definition = definitions.next().ok_or("primitive has no matching actual FnDef")?;
    if definitions.next().is_some() || definition.arity() != 3 || primitive.arity != 3 ||
        primitive.pure || primitive.res_bool || primitive.identity.is_empty() {
        return Err("primitive envelope is ambiguous, effect-erased or has incorrect arity".into());
    }
    let expected_args = [
        PrimAbiTy::Int { bits: 64, signed: true },
        PrimAbiTy::Int { bits: 64, signed: false },
        PrimAbiTy::Int { bits: 32, signed: false },
    ];
    if primitive.args.as_slice() != expected_args.as_slice() ||
        primitive.res != (PrimAbiTy::Int { bits: 64, signed: false }) {
        return Err("actual checked primitive ABI is not effectful (I64,U64,U32)->U64".into());
    }
    let (body_index, required_isa, expected_features) = match selection {
        PrimitiveBodySelection::Selected => (primitive.selected, primitive.required_isa,
            crate::isa::llvm_target_features(&context.profile.arch, primitive.required_isa).unwrap_or_default()),
        PrimitiveBodySelection::RuntimeVariant { body_index } => {
            let mut variants = primitive.runtime_variants.iter().filter(|v| v.body_index == body_index);
            let variant = variants.next().ok_or("body is not an actual retained runtime variant")?;
            if variants.next().is_some() { return Err("ambiguous runtime primitive variant".into()); }
            (body_index, variant.required_isa, variant.llvm_features.clone())
        }
    };
    let body = primitive.bodies.get(body_index).ok_or("selected primitive body index is invalid")?;
    let specification = propose(body, required_isa)?;
    if body.family != "llvm" || context.profile.word_size != 64 {
        return Err("selected vector body is not LLVM with a 64-bit target ABI".into());
    }
    let actual_features: BTreeSet<_> = context.llvm_features.split(',').filter(|s| !s.is_empty()).collect();
    for feature in expected_features.split(',').filter(|s| !s.is_empty()) {
        if !actual_features.contains(feature) { return Err("actual emitted ISA attributes omit a checked variant requirement".into()); }
    }
    let scalable = matches!(specification, PrefixPolicy::Scalable { .. });
    let actual_streaming = scalable && required_isa & (crate::isa::ISA_ARM_SME | crate::isa::ISA_ARM_SME2) != 0;
    if context.streaming_body_attribute != actual_streaming {
        return Err("actual selected SME/scalable implementation has incorrect streaming-body mode".into());
    }
    if scalable && required_isa & (crate::isa::ISA_ARM_SVE | crate::isa::ISA_ARM_SVE2 |
        crate::isa::ISA_ARM_SME | crate::isa::ISA_ARM_SME2) == 0 {
        return Err("scalable primitive lacks an actual checked vector ISA requirement".into());
    }
    let order = match context.profile.endian.as_str() {
        "little" => ByteOrder::Little, "big" => ByteOrder::Big,
        _ => return Err("unknown actual target endian".into()),
    };
    let body_number = body_index.to_string();
    let required = required_isa.to_string();
    let streaming = context.streaming_body_attribute.to_string();
    let payload = framed_hash(&[b"cinch-selected-vector-primitive@1", exact_unit.as_bytes(),
        primitive.identity.as_bytes(), body_number.as_bytes(), body.family.as_bytes(),
        b"i64:signed,i64:unsigned,i32:unsigned->i64:unsigned;effectful",
        required.as_bytes(), context.llvm_features.as_bytes(), streaming.as_bytes(),
        body.trust_id.as_bytes()]);
    let actual_abi = VectorAbi {
        target_triple: context.profile.triple.clone(), data_layout: context.data_layout.into(),
        byte_order: order, pointer_bits: 64, argument_bits: [64, 64, 32], result_bits: 64,
        streaming_body_attribute: context.streaming_body_attribute,
        policy: specification, selected_primitive_payload: payload,
        memory_domain_identity: context.memory_domain_identity.into(),
    };
    Ok((body, actual_abi, body_index, required_isa))
}

#[cfg(test)]
mod scale_width_tests {
    use super::*;
    use super::super::sem::{eval_node, ConcreteVal};

    #[test]
    fn constant_vector_widths_preserve_all_64_bits_and_modular_overflow() {
        for bytes in [1u64, 3, 4, 12, 16, 24, 64, 256] {
            let mut graph = SemGraph::new();
            let scale = graph.param(0, "vscale", SemTy::Bv(64));
            let product = Builder::scaled_width(&mut graph, scale, bytes).unwrap();
            assert_eq!(graph.ty(product), SemTy::Bv(64));
            assert!(graph.nodes().iter().all(|(operation, _)| !matches!(operation, SemOp::BvMul(..))));
            for value in [0u64, 1, 3, 16, 1u64 << 63, u64::MAX] {
                let actual = eval_node(&graph, product, &[ConcreteVal::Bv { width: 64, bits: value as u128 }]);
                assert_eq!(actual.as_bv(), (64, value.wrapping_mul(bytes) as u128));
            }
        }
    }

    #[test]
    fn address_ring_normalization_preserves_carries_wrap_and_raw_watch_basis() {
        let mut g = SemGraph::new();
        let base = g.param(0, "base", SemTy::Bv(64));
        let index = g.param(1, "index", SemTy::Bv(64));
        let absolute = g.param(2, "absolute_watch", SemTy::Bv(64));
        let scale = g.param(3, "vscale", SemTy::Bv(64));
        let watch = g.bv_sub(absolute, base);
        let shift = g.bv_const(64, 4); let width = g.bv_shl(scale, shift);
        let first = g.bv_add(base, index); let second = g.bv_add(first, width);
        let original = g.bv_sub(absolute, second);
        let normalized = Builder::normalize64_in_graph(&mut g, original, Some((absolute, base, watch)));
        let expected = g.bv_add(index, width);
        let expected = Builder::normalize64_in_graph(&mut g, expected, None);
        let expected = g.bv_sub(watch, expected);
        assert_eq!(normalized, expected, "the raw watch subtraction must be shared, not re-expanded");
        let load_address = g.bv_add(second, normalized);
        let load_address = Builder::normalize64_in_graph(&mut g, load_address, Some((absolute, base, watch)));
        let canonical_watch = Builder::normalize64_in_graph(&mut g, absolute, Some((absolute, base, watch)));
        assert_eq!(load_address, canonical_watch);
        for b in [0u64, 1, 1u64 << 63, u64::MAX - 15, u64::MAX] {
            for i in [0u64, 32, 1u64 << 63, u64::MAX] {
                for a in [0u64, 3, 1u64 << 63, u64::MAX] {
                    for s in [0u64, 1, 3, 16, 1u64 << 63, u64::MAX] {
                        let args = [b, i, a, s].map(|bits| ConcreteVal::Bv { width: 64, bits: bits as u128 });
                        let expected = a.wrapping_sub(b.wrapping_add(i).wrapping_add(s.wrapping_shl(4)));
                        assert_eq!(eval_node(&g, original, &args).as_bv(), (64, expected as u128));
                        assert_eq!(eval_node(&g, normalized, &args).as_bv(), (64, expected as u128));
                    }
                }
            }
        }
    }
}
