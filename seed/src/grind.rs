//! Congruence closure (E-graph with proof-forest explanations), bounded
//! propositional case-splitting, bounded e-class polynomial ring congruence
//! (inspired by Philip Zucker's "Gauss and Groebner E-graphs" / "E-Graphs
//! Modulo Theories", philipzucker.com, and Nieuwenhuis & Oliveras "Proof-Producing
//! Congruence Closure"), and Nelson-Oppen theory combination with linear integer
//! arithmetic for the `grind` tactic.
//!
//! Every discharged goal returns the exact subset of scoped evidence item
//! indices (`0..num_ev_items`) that justified the derivation so that mutable
//! evidence invalidation (`stale evidence`) remains sound.

use std::collections::{HashMap, HashSet};
use crate::omega::{omega_entails, OmegaCert, OmegaCitation, OmegaProof};

#[path = "grind_ematch.rs"]
mod ematch;

/// Compact stack-allocated bitset covering IDs `0..1024` with zero heap
/// allocations, spilling into `extra` only if an ID reaches `>= 1024`.
#[derive(Clone, Debug)]
struct BitSet {
    inline: [u64; 16],
    extra: Vec<u64>,
}

impl BitSet {
    #[inline(always)]
    #[crate::grows_stack]
    fn new() -> Self {
        Self { inline: [0; 16], extra: Vec::new() }
    }

    #[inline(always)]
    fn insert(&mut self, id: usize) -> bool {
        let word = id >> 6;
        let bit = 1u64 << (id & 63);
        if word < 16 {
            let old = self.inline[word];
            if (old & bit) != 0 {
                return false;
            }
            self.inline[word] = old | bit;
            true
        } else {
            let idx = word - 16;
            if idx >= self.extra.len() {
                self.extra.resize(idx + 1, 0);
            }
            let old = self.extra[idx];
            if (old & bit) != 0 {
                return false;
            }
            self.extra[idx] = old | bit;
            true
        }
    }

    #[inline(always)]
    fn clear_bit(&mut self, id: usize) {
        let word = id >> 6;
        let bit = 1u64 << (id & 63);
        if word < 16 {
            self.inline[word] &= !bit;
        } else {
            let idx = word - 16;
            if idx < self.extra.len() {
                self.extra[idx] &= !bit;
            }
        }
    }

    #[inline(always)]
    fn contains(&self, id: usize) -> bool {
        let word = id >> 6;
        let bit = 1u64 << (id & 63);
        if word < 16 {
            (self.inline[word] & bit) != 0
        } else {
            self.extra.get(word - 16).is_some_and(|&w| (w & bit) != 0)
        }
    }

    #[inline(always)]
    fn is_empty(&self) -> bool {
        let mut or_all = 0u64;
        for &w in &self.inline {
            or_all |= w;
        }
        if or_all != 0 {
            return false;
        }
        for &w in &self.extra {
            if w != 0 {
                return false;
            }
        }
        true
    }
}

#[inline(always)]
fn var_bit64(v: NodeId) -> u64 {
    1u64 << v.min(63)
}

use crate::types::{
    linear_entails, ITerm, IdxCmp, IdxOp, IntSort, PTerm, PredFn, Sorts, Ty,
};

type NodeId = usize;
type HypId = usize;

/// Constructor metadata `(owner_type_identity, runtime_arity)` returned by a
/// caller-supplied lookup callback for free inductive data constructors.
pub type CtorInfo = (String, usize);

/// Sentinel hypothesis id for temporary refutation assumptions (never returned
/// in final explanations).
const SENTINEL_HYP: HypId = usize::MAX;

/// Hard caps to guarantee fast, deterministic termination.
const MAX_NODES: usize = 1024;
const MAX_CC_ROUNDS: usize = 64;
/// Generous convergence safety cap for the fixed-point Nelson-Oppen loop
/// (each continuing round strictly reduces the number of e-classes).
const MAX_NO_ROUNDS: usize = 64;
const MAX_SIMPLEX_PIVOTS: usize = 512;
const MAX_BUCKET_PROBES: usize = 512;
const MAX_FALLBACK_PROBES: usize = 256;
/// Cap on Presburger (`omega`) fallback probes during a single
/// `propagate_la_equalities` round so candidate equality sharing stays bounded.
const MAX_OMEGA_PROBES: usize = 64;
const MAX_SPLIT_DEPTH: usize = 4;
const MAX_SPLIT_BRANCHES: usize = 32;
const MAX_POLY_TERMS: usize = 24;
const MAX_POLY_RULES: usize = 32;
const MAX_MONO_RULES: usize = 16;
const MAX_POLY_REDUCE_STEPS: usize = 16;
const MAX_SPOLY_PAIRS: usize = 12;
const MAX_SPOLY_DEG: usize = 4;
const MAX_POLY_WORKLIST: usize = 48;
const MAX_MONO_LEMMAS: usize = 64;
const MAX_EMATCH_ROUNDS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum ENode {
    Const(i128),
    /// Algebraic data constructor (nullary or n-ary) with its owner type
    /// identity (for `noConfusion` disjointness) and canonical constructor name
    /// (for injectivity and congruence).
    Ctor {
        owner: String,
        name: String,
        args: Vec<NodeId>,
    },
    Atom(usize),
    Bin(IdxOp, NodeId, NodeId),
    App(NodeId, Vec<NodeId>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
struct PackedBin {
    id: u16,
    a: u16,
    b: u16,
    op: u8, // 0 = Add, 1 = Sub, 2 = Mul
    _pad: u8,
}

#[inline(always)]
fn op_to_tag(op: IdxOp) -> u8 {
    match op {
        IdxOp::Add => 0,
        IdxOp::Sub => 1,
        IdxOp::Mul => 2,
    }
}

#[inline(always)]
fn pack_bin_sig(op: u8, fa: usize, fb: usize) -> u64 {
    ((op as u64) << 32) | (((fa as u64) & 0xFFFF) << 16) | ((fb as u64) & 0xFFFF)
}

#[derive(Clone, Copy)]
#[repr(C)]
struct EpochSlot {
    key: u64,
    val: u16,
    epoch: u16,
}

const EMPTY_EPOCH_SLOT: EpochSlot = EpochSlot { key: 0, val: 0, epoch: 0 };

/// Open-addressed flat hash table cleared in O(1) via `u16` epoch stamping,
/// using inline stack storage for `cap <= 32` (`<= 8` nodes) to avoid heap allocs.
struct EpochTable {
    inline: [EpochSlot; 32],
    heap: Vec<EpochSlot>,
    mask: usize,
    shift: u32,
    epoch: u16,
}

impl EpochTable {
    fn with_power_of_two(cap: usize) -> Self {
        let cap = cap.max(32).next_power_of_two();
        let shift = 64 - cap.trailing_zeros();
        let heap = if cap > 32 {
            vec![EMPTY_EPOCH_SLOT; cap]
        } else {
            Vec::new()
        };
        Self {
            inline: [EMPTY_EPOCH_SLOT; 32],
            heap,
            mask: cap - 1,
            shift,
            epoch: 1,
        }
    }

    #[inline(always)]
    fn capacity(&self) -> usize {
        self.mask + 1
    }

    #[inline(always)]
    fn clear(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            if self.heap.is_empty() {
                self.inline.fill(EMPTY_EPOCH_SLOT);
            } else {
                self.heap.fill(EMPTY_EPOCH_SLOT);
            }
            self.epoch = 1;
        }
    }

    #[inline(always)]
    fn insert_or_get(&mut self, key: u64, val: u16) -> Option<u16> {
        let slots = if self.heap.is_empty() {
            &mut self.inline[..]
        } else {
            self.heap.as_mut_slice()
        };
        let mut idx = (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> self.shift) as usize & self.mask;
        loop {
            let slot = &mut slots[idx];
            if slot.epoch != self.epoch {
                *slot = EpochSlot { key, val, epoch: self.epoch };
                return None;
            }
            if slot.key == key {
                return Some(slot.val);
            }
            idx = (idx + 1) & self.mask;
        }
    }
}

#[derive(Clone, Debug)]
enum Just {
    Axiom,
    Hyp(HypId),
    Linear(Vec<HypId>),
    Congr(NodeId, NodeId),
    /// Constructor injectivity: `a_i == b_i` justified by `C(a_1..a_k) == C(b_1..b_k)`.
    Inj(NodeId, NodeId),
    Eval(Vec<(NodeId, NodeId)>),
    Poly(Vec<(NodeId, NodeId)>, Vec<HypId>),
}

#[derive(Clone)]
struct EGraph<'a> {
    nodes: Vec<ENode>,
    node_terms: Vec<ITerm>,
    intern_map: HashMap<ENode, NodeId>,
    atoms: Vec<ITerm>,
    uf_parent: Vec<u16>,
    /// Uncompressed spanning forest of merge justifications split into a 2-byte
    /// parent index (`u16::MAX` = root) and side justification array so ancestor
    /// stamping in `explain()` touches only dense 2-byte parent entries.
    proof_parent: Vec<u16>,
    proof_just: Vec<Option<Just>>,
    const_nodes: Vec<NodeId>,
    ctor_nodes: Vec<NodeId>,
    bin_nodes: Vec<PackedBin>,
    app_nodes: Vec<u16>,
    has_bin: bool,
    has_app: bool,
    unfolded_apps: BitSet,
    ctor_info: &'a dyn Fn(&str) -> Option<CtorInfo>,
}

fn iterm_node_count(t: &ITerm, cap: usize) -> usize {
    let mut total = 1usize;
    let mut stack = vec![t];
    while let Some(cur) = stack.pop() {
        if total > cap {
            return total;
        }
        match cur {
            ITerm::Bin(_, a, b) => {
                total += 2;
                stack.push(a);
                stack.push(b);
            }
            ITerm::App(f, args) => {
                total += 1 + args.len();
                stack.push(f);
                for a in args {
                    stack.push(a);
                }
            }
            ITerm::Lam(_, body) => {
                total += 1;
                stack.push(body);
            }
            ITerm::Inst(call) => {
                for d in &call.dictionaries {
                    total += 1;
                    stack.push(d);
                }
                for a in &call.arguments {
                    match a {
                        crate::types::IndexArgument::Value { value, .. }
                        | crate::types::IndexArgument::Evidence(value) => {
                            total += 1;
                            stack.push(value);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    total
}

#[derive(Clone, Debug, Default)]
struct SmallWitness {
    inline: [u32; 4],
    len: u8,
    overflow: Option<Box<Vec<(NodeId, NodeId)>>>,
}

impl SmallWitness {
    #[inline(always)]
    fn new() -> Self {
        Self { inline: [0; 4], len: 0, overflow: None }
    }

    #[inline(always)]
    fn from_pair(a: NodeId, b: NodeId) -> Self {
        let mut s = Self::new();
        s.push(a, b);
        s
    }

    #[inline]
    fn contains_packed(&self, packed: u32) -> bool {
        let n = self.len as usize;
        for i in 0..n {
            if self.inline[i] == packed {
                return true;
            }
        }
        false
    }

    #[inline]
    #[crate::grows_stack]
    fn push(&mut self, a: NodeId, b: NodeId) {
        if a == b {
            return;
        }
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        if lo <= 0xFFFF && hi <= 0xFFFF {
            let packed = ((lo as u32) << 16) | (hi as u32);
            if self.contains_packed(packed) {
                return;
            }
            let n = self.len as usize;
            if n < 4 {
                self.inline[n] = packed;
                self.len += 1;
                return;
            }
        }
        let ov = self.overflow.get_or_insert_with(|| Box::new(Vec::with_capacity(4)));
        if !ov.contains(&(lo, hi)) {
            ov.push((lo, hi));
        }
    }

    fn merge(&self, other: &Self) -> Self {
        let mut out = self.clone();
        out.merge_from(other);
        out
    }

    fn merge_from(&mut self, other: &Self) {
        for i in 0..(other.len as usize) {
            let p = other.inline[i];
            let lo = (p >> 16) as usize;
            let hi = (p & 0xFFFF) as usize;
            self.push(lo, hi);
        }
        if let Some(ref ov) = other.overflow {
            for &(lo, hi) in ov.iter() {
                self.push(lo, hi);
            }
        }
    }

    fn to_vec(&self) -> Vec<(NodeId, NodeId)> {
        let ov_len = self.overflow.as_ref().map_or(0, |v| v.len());
        let mut out = Vec::with_capacity(self.len as usize + ov_len);
        for i in 0..(self.len as usize) {
            let p = self.inline[i];
            out.push(((p >> 16) as usize, (p & 0xFFFF) as usize));
        }
        if let Some(ref ov) = self.overflow {
            out.extend_from_slice(ov);
        }
        out
    }
}

/// MSB-first deglex-packed monomial (`Packed(u64)`) for `deg <= 4` and `v < 32768`:
/// - bits `63..60`: `deg` (`0..=4`)
/// - bits `59..45`: `v0`
/// - bits `44..30`: `v1`
/// - bits `29..15`: `v2`
/// - bits `14..0`:  `v3`
/// Unused lanes are 0, so `u64::cmp` equals exact deglex comparison.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum GMono {
    Packed(u64),
    Big(Box<Vec<NodeId>>),
}

#[inline(always)]
fn unpack_packed_mono(w: u64) -> ([u16; 4], usize) {
    let deg = (w >> 60) as usize;
    let arr = [
        ((w >> 45) & 0x7FFF) as u16,
        ((w >> 30) & 0x7FFF) as u16,
        ((w >> 15) & 0x7FFF) as u16,
        (w & 0x7FFF) as u16,
    ];
    (arr, deg)
}

#[inline(always)]
fn pack_packed_mono(arr: &[u16; 4], deg: usize) -> u64 {
    debug_assert!(deg <= 4);
    ((deg as u64) << 60)
        | (if deg > 0 { (arr[0] as u64) << 45 } else { 0 })
        | (if deg > 1 { (arr[1] as u64) << 30 } else { 0 })
        | (if deg > 2 { (arr[2] as u64) << 15 } else { 0 })
        | (if deg > 3 { arr[3] as u64 } else { 0 })
}

impl GMono {
    #[inline(always)]
    fn single(v: NodeId) -> Self {
        if v < 0x8000 {
            Self::Packed((1u64 << 60) | ((v as u64) << 45))
        } else {
            Self::Big(Box::new(vec![v]))
        }
    }

    #[inline(always)]
    #[crate::grows_stack]
    fn len(&self) -> usize {
        match self {
            Self::Packed(w) => (*w >> 60) as usize,
            Self::Big(v) => v.len(),
        }
    }

    #[inline(always)]
    #[crate::grows_stack]
    fn is_empty(&self) -> bool {
        match self {
            Self::Packed(w) => (*w >> 60) == 0,
            Self::Big(v) => v.is_empty(),
        }
    }

    #[inline(always)]
    fn single_var(&self) -> Option<NodeId> {
        match self {
            Self::Packed(w) => {
                if (*w >> 60) == 1 {
                    Some(((*w >> 45) & 0x7FFF) as usize)
                } else {
                    None
                }
            }
            Self::Big(v) => if v.len() == 1 { Some(v[0]) } else { None },
        }
    }

    #[inline]
    #[crate::grows_stack]
    fn contains(&self, var: NodeId) -> bool {
        match self {
            Self::Packed(w) => {
                let deg = (*w >> 60) as usize;
                if var >= 0x8000 || deg == 0 {
                    return false;
                }
                let v = var as u16;
                let (arr, _) = unpack_packed_mono(*w);
                match deg {
                    1 => arr[0] == v,
                    2 => arr[0] == v || arr[1] == v,
                    3 => arr[0] == v || arr[1] == v || arr[2] == v,
                    _ => arr[0] == v || arr[1] == v || arr[2] == v || arr[3] == v,
                }
            }
            Self::Big(v) => v.contains(&var),
        }
    }

    #[inline]
    fn var_mask(&self) -> u64 {
        match self {
            Self::Packed(w) => {
                let (arr, deg) = unpack_packed_mono(*w);
                let mut mask = 0u64;
                for &x in &arr[..deg] {
                    mask |= var_bit64(x as usize);
                }
                mask
            }
            Self::Big(v) => {
                let mut mask = 0u64;
                for &x in v.iter() {
                    mask |= var_bit64(x);
                }
                mask
            }
        }
    }

    #[inline(always)]
    fn cmp_deglex(&self, other: &Self) -> std::cmp::Ordering {
        match (self, other) {
            (Self::Packed(a), Self::Packed(b)) => a.cmp(b),
            _ => {
                let la = self.len();
                let lb = other.len();
                la.cmp(&lb).then_with(|| self.cmp_lex(other, la))
            }
        }
    }

    fn cmp_lex(&self, other: &Self, len: usize) -> std::cmp::Ordering {
        for i in 0..len {
            let a = self.get_unchecked(i);
            let b = other.get_unchecked(i);
            match a.cmp(&b) {
                std::cmp::Ordering::Equal => {}
                ord => return ord,
            }
        }
        std::cmp::Ordering::Equal
    }

    #[inline(always)]
    fn get_unchecked(&self, idx: usize) -> NodeId {
        match self {
            Self::Packed(w) => ((w >> (45 - idx * 15)) & 0x7FFF) as usize,
            Self::Big(v) => v[idx],
        }
    }

    fn from_sorted_slice(slice: &[NodeId]) -> Self {
        if slice.len() <= 4 && slice.iter().all(|&v| v < 0x8000) {
            let mut w = (slice.len() as u64) << 60;
            for (idx, &v) in slice.iter().enumerate() {
                w |= (v as u64) << (45 - idx * 15);
            }
            Self::Packed(w)
        } else {
            Self::Big(Box::new(slice.to_vec()))
        }
    }

    fn from_sorted_vec(v: Vec<NodeId>) -> Self {
        if v.len() <= 4 && v.iter().all(|&x| x < 0x8000) {
            Self::from_sorted_slice(&v)
        } else {
            Self::Big(Box::new(v))
        }
    }

    #[inline]
    fn count_var(&self, var: NodeId) -> usize {
        match self {
            Self::Packed(w) => {
                if var >= 0x8000 {
                    return 0;
                }
                let (arr, deg) = unpack_packed_mono(*w);
                let v = var as u16;
                let mut c = 0;
                for &x in &arr[..deg] {
                    if x == v {
                        c += 1;
                    }
                }
                c
            }
            Self::Big(v) => v.iter().filter(|&&x| x == var).count(),
        }
    }

    #[inline]
    fn remove_all_var(&self, var: NodeId) -> Self {
        match self {
            Self::Packed(w) => {
                if var >= 0x8000 {
                    return self.clone();
                }
                let (arr, deg) = unpack_packed_mono(*w);
                let v = var as u16;
                let mut out = [0u16; 4];
                let mut olen = 0;
                for &x in &arr[..deg] {
                    if x != v {
                        out[olen] = x;
                        olen += 1;
                    }
                }
                Self::Packed(pack_packed_mono(&out, olen))
            }
            Self::Big(v) => {
                let rem: Vec<NodeId> = v.iter().copied().filter(|&x| x != var).collect();
                Self::from_sorted_vec(rem)
            }
        }
    }
}

fn mul_gmono(a: &GMono, b: &GMono) -> GMono {
    if let (GMono::Packed(wa), GMono::Packed(wb)) = (a, b) {
        let da = (*wa >> 60) as usize;
        if da == 0 {
            return GMono::Packed(*wb);
        }
        let db = (*wb >> 60) as usize;
        if db == 0 {
            return GMono::Packed(*wa);
        }
        let (aa, _) = unpack_packed_mono(*wa);
        let (bb, _) = unpack_packed_mono(*wb);
        let total = da + db;
        if total <= 4 {
            let mut out = [0u16; 4];
            let (mut i, mut j, mut k) = (0, 0, 0);
            while i < da && j < db {
                if aa[i] <= bb[j] {
                    out[k] = aa[i];
                    i += 1;
                } else {
                    out[k] = bb[j];
                    j += 1;
                }
                k += 1;
            }
            while i < da {
                out[k] = aa[i];
                i += 1;
                k += 1;
            }
            while j < db {
                out[k] = bb[j];
                j += 1;
                k += 1;
            }
            return GMono::Packed(pack_packed_mono(&out, total));
        }
        let mut out = Vec::with_capacity(total);
        let (mut i, mut j) = (0, 0);
        while i < da && j < db {
            if aa[i] <= bb[j] {
                out.push(aa[i] as usize);
                i += 1;
            } else {
                out.push(bb[j] as usize);
                j += 1;
            }
        }
        while i < da {
            out.push(aa[i] as usize);
            i += 1;
        }
        while j < db {
            out.push(bb[j] as usize);
            j += 1;
        }
        return GMono::Big(Box::new(out));
    }
    let la = a.len();
    let lb = b.len();
    let mut out = Vec::with_capacity(la + lb);
    let (mut i, mut j) = (0, 0);
    while i < la && j < lb {
        let va = a.get_unchecked(i);
        let vb = b.get_unchecked(j);
        if va <= vb {
            out.push(va);
            i += 1;
        } else {
            out.push(vb);
            j += 1;
        }
    }
    while i < la {
        out.push(a.get_unchecked(i));
        i += 1;
    }
    while j < lb {
        out.push(b.get_unchecked(j));
        j += 1;
    }
    GMono::from_sorted_vec(out)
}

fn push_extra_hyps_slice(lo: &mut u64, hi: &mut Option<Box<Vec<HypId>>>, src: &[HypId]) {
    for &h in src {
        if h < 64 {
            *lo |= 1u64 << h;
        } else {
            push_opt_hyps_slice(hi, &[h]);
        }
    }
}

fn merge_extra_hyps(
    dst_lo: &mut u64,
    dst_hi: &mut Option<Box<Vec<HypId>>>,
    src_lo: u64,
    src_hi: &Option<Box<Vec<HypId>>>,
) {
    *dst_lo |= src_lo;
    if let Some(src_vec) = src_hi {
        push_opt_hyps_slice(dst_hi, src_vec);
    }
}

fn collect_extra_hyps(lo: u64, hi: &Option<Box<Vec<HypId>>>) -> Vec<HypId> {
    let hi_len = hi.as_ref().map_or(0, |v| v.len());
    let mut out = Vec::with_capacity(lo.count_ones() as usize + hi_len);
    let mut m = lo;
    while m != 0 {
        let b = m.trailing_zeros() as usize;
        out.push(b);
        m &= m - 1;
    }
    if let Some(hv) = hi {
        merge_hyps(&mut out, hv);
    }
    out
}

fn push_opt_hyps_slice(dst: &mut Option<Box<Vec<HypId>>>, src: &[HypId]) {
    if src.is_empty() {
        return;
    }
    match dst {
        Some(v) => merge_hyps(v, src),
        None => {
            let mut v = Vec::with_capacity(src.len());
            merge_hyps(&mut v, src);
            if !v.is_empty() {
                *dst = Some(Box::new(v));
            }
        }
    }
}

#[derive(Clone, Debug)]
struct GPoly {
    constant: i128,
    terms: Vec<(GMono, i128)>,
    witness: SmallWitness,
    extra_hyps_lo: u64,
    extra_hyps_hi: Option<Box<Vec<HypId>>>,
    var_mask: u64,
}

impl GPoly {
    fn from_const(c: i128, witness: SmallWitness) -> Self {
        Self {
            constant: c,
            terms: Vec::new(),
            witness,
            extra_hyps_lo: 0,
            extra_hyps_hi: None,
            var_mask: 0,
        }
    }

    fn from_var(v: NodeId, witness: SmallWitness) -> Self {
        Self {
            constant: 0,
            terms: vec![(GMono::single(v), 1)],
            witness,
            extra_hyps_lo: 0,
            extra_hyps_hi: None,
            var_mask: var_bit64(v),
        }
    }

    #[inline]
    fn recompute_var_mask(&mut self) {
        let mut mask = 0u64;
        for (m, _) in &self.terms {
            mask |= m.var_mask();
        }
        self.var_mask = mask;
    }

    fn total_parts(&self) -> usize {
        self.terms.len() + usize::from(self.constant != 0)
    }

    fn add_term(&mut self, mono: GMono, coeff: i128) -> Option<()> {
        if coeff == 0 {
            return Some(());
        }
        if mono.is_empty() {
            self.constant = self.constant.checked_add(coeff)?;
            return Some(());
        }
        match self.terms.binary_search_by(|(m, _)| m.cmp_deglex(&mono)) {
            Ok(pos) => {
                let next = self.terms[pos].1.checked_add(coeff)?;
                if next == 0 {
                    self.terms.remove(pos);
                    self.recompute_var_mask();
                } else {
                    self.terms[pos].1 = next;
                }
            }
            Err(pos) => {
                self.var_mask |= mono.var_mask();
                self.terms.insert(pos, (mono, coeff));
            }
        }
        Some(())
    }

    fn add_signed(&self, other: &Self, sign: i128) -> Option<Self> {
        let other_const = other.constant.checked_mul(sign)?;
        let constant = self.constant.checked_add(other_const)?;
        let witness = self.witness.merge(&other.witness);
        let mut extra_lo = self.extra_hyps_lo;
        let mut extra_hi = self.extra_hyps_hi.clone();
        merge_extra_hyps(&mut extra_lo, &mut extra_hi, other.extra_hyps_lo, &other.extra_hyps_hi);
        let a = &self.terms;
        let b = &other.terms;
        if b.is_empty() {
            return Some(Self {
                constant,
                terms: a.clone(),
                witness,
                extra_hyps_lo: extra_lo,
                extra_hyps_hi: extra_hi,
                var_mask: self.var_mask,
            });
        }
        if a.is_empty() && sign == 1 {
            return Some(Self {
                constant,
                terms: b.clone(),
                witness,
                extra_hyps_lo: extra_lo,
                extra_hyps_hi: extra_hi,
                var_mask: other.var_mask,
            });
        }
        let mut terms = Vec::with_capacity(a.len() + b.len());
        let mut var_mask = 0u64;
        let mut i = 0;
        let mut j = 0;
        while i < a.len() && j < b.len() {
            match a[i].0.cmp_deglex(&b[j].0) {
                std::cmp::Ordering::Less => {
                    var_mask |= a[i].0.var_mask();
                    terms.push(a[i].clone());
                    i += 1;
                }
                std::cmp::Ordering::Greater => {
                    let c2 = b[j].1.checked_mul(sign)?;
                    if c2 != 0 {
                        var_mask |= b[j].0.var_mask();
                        terms.push((b[j].0.clone(), c2));
                    }
                    j += 1;
                }
                std::cmp::Ordering::Equal => {
                    let c2 = b[j].1.checked_mul(sign)?;
                    let sum = a[i].1.checked_add(c2)?;
                    if sum != 0 {
                        var_mask |= a[i].0.var_mask();
                        terms.push((a[i].0.clone(), sum));
                    }
                    i += 1;
                    j += 1;
                }
            }
        }
        while i < a.len() {
            var_mask |= a[i].0.var_mask();
            terms.push(a[i].clone());
            i += 1;
        }
        while j < b.len() {
            let c2 = b[j].1.checked_mul(sign)?;
            if c2 != 0 {
                var_mask |= b[j].0.var_mask();
                terms.push((b[j].0.clone(), c2));
            }
            j += 1;
        }
        if terms.len() > MAX_POLY_TERMS {
            return None;
        }
        Some(Self {
            constant,
            terms,
            witness,
            extra_hyps_lo: extra_lo,
            extra_hyps_hi: extra_hi,
            var_mask,
        })
    }

    fn add(&self, other: &Self) -> Option<Self> {
        self.add_signed(other, 1)
    }

    fn scale(&self, factor: i128) -> Option<Self> {
        if factor == 0 {
            let mut z = Self::from_const(0, self.witness.clone());
            z.extra_hyps_lo = self.extra_hyps_lo;
            z.extra_hyps_hi = self.extra_hyps_hi.clone();
            return Some(z);
        }
        let constant = self.constant.checked_mul(factor)?;
        let mut terms = Vec::with_capacity(self.terms.len());
        for (m, c) in &self.terms {
            terms.push((m.clone(), c.checked_mul(factor)?));
        }
        Some(Self {
            constant,
            terms,
            witness: self.witness.clone(),
            extra_hyps_lo: self.extra_hyps_lo,
            extra_hyps_hi: self.extra_hyps_hi.clone(),
            var_mask: self.var_mask,
        })
    }

    fn sub(&self, other: &Self) -> Option<Self> {
        self.add_signed(other, -1)
    }

    fn mul(&self, other: &Self) -> Option<Self> {
        if self.total_parts().saturating_mul(other.total_parts()) > MAX_POLY_TERMS * 4 {
            return None;
        }
        let mut out = Self::from_const(
            self.constant.checked_mul(other.constant)?,
            self.witness.merge(&other.witness),
        );
        out.extra_hyps_lo = self.extra_hyps_lo;
        out.extra_hyps_hi = self.extra_hyps_hi.clone();
        merge_extra_hyps(&mut out.extra_hyps_lo, &mut out.extra_hyps_hi, other.extra_hyps_lo, &other.extra_hyps_hi);
        if self.constant != 0 {
            for (m, c) in &other.terms {
                out.add_term(m.clone(), self.constant.checked_mul(*c)?)?;
            }
        }
        if other.constant != 0 {
            for (m, c) in &self.terms {
                out.add_term(m.clone(), c.checked_mul(other.constant)?)?;
            }
        }
        for (m1, c1) in &self.terms {
            for (m2, c2) in &other.terms {
                let coeff = c1.checked_mul(*c2)?;
                out.add_term(mul_gmono(m1, m2), coeff)?;
            }
        }
        if out.terms.len() > MAX_POLY_TERMS {
            return None;
        }
        Some(out)
    }

    fn subst_var(&self, var: NodeId, rhs: &Self) -> Option<Self> {
        if (self.var_mask & var_bit64(var)) == 0 {
            return Some(self.clone());
        }
        if var >= 63 && !self.terms.iter().any(|(m, _)| m.contains(var)) {
            return Some(self.clone());
        }
        let mut out = Self::from_const(
            self.constant,
            self.witness.merge(&rhs.witness),
        );
        out.extra_hyps_lo = self.extra_hyps_lo;
        out.extra_hyps_hi = self.extra_hyps_hi.clone();
        merge_extra_hyps(&mut out.extra_hyps_lo, &mut out.extra_hyps_hi, rhs.extra_hyps_lo, &rhs.extra_hyps_hi);
        for (m, c) in &self.terms {
            let count = m.count_var(var);
            if count == 0 {
                out.add_term(m.clone(), *c)?;
                if out.terms.len() > MAX_POLY_TERMS {
                    return None;
                }
                continue;
            }
            let rem_mono = m.remove_all_var(var);
            let mut factor = if rem_mono.is_empty() {
                Self::from_const(*c, SmallWitness::new())
            } else {
                let mask = rem_mono.var_mask();
                Self {
                    constant: 0,
                    terms: vec![(rem_mono, *c)],
                    witness: SmallWitness::new(),
                    extra_hyps_lo: 0,
                    extra_hyps_hi: None,
                    var_mask: mask,
                }
            };
            for _ in 0..count {
                factor = factor.mul(rhs)?;
            }
            out = out.add(&factor)?;
        }
        Some(out)
    }
}

/// Sorted multiset division: returns `m / d` iff every variable of `d` occurs
/// in `m` with at least the same multiplicity.
fn mono_div(m: &GMono, d: &GMono) -> Option<GMono> {
    if let (GMono::Packed(wm), GMono::Packed(wd)) = (m, d) {
        let lm = (*wm >> 60) as usize;
        let ld = (*wd >> 60) as usize;
        if ld > lm {
            return None;
        }
        if ld == 0 {
            return Some(GMono::Packed(*wm));
        }
        let (ms, _) = unpack_packed_mono(*wm);
        let (ds, _) = unpack_packed_mono(*wd);
        let mut buf = [0u16; 4];
        let (mut i, mut j, mut ql) = (0, 0, 0);
        while i < lm && j < ld {
            if ms[i] == ds[j] {
                i += 1;
                j += 1;
            } else if ms[i] < ds[j] {
                buf[ql] = ms[i];
                ql += 1;
                i += 1;
            } else {
                return None;
            }
        }
        if j < ld {
            return None;
        }
        while i < lm {
            buf[ql] = ms[i];
            ql += 1;
            i += 1;
        }
        return Some(GMono::Packed(pack_packed_mono(&buf, ql)));
    }
    let lm = m.len();
    let ld = d.len();
    if ld > lm {
        return None;
    }
    if ld == 0 {
        return Some(m.clone());
    }
    let mut q = Vec::with_capacity(lm - ld);
    let (mut i, mut j) = (0, 0);
    while i < lm && j < ld {
        let vm = m.get_unchecked(i);
        let vd = d.get_unchecked(j);
        if vm == vd {
            i += 1;
            j += 1;
        } else if vm < vd {
            q.push(vm);
            i += 1;
        } else {
            return None;
        }
    }
    if j < ld {
        return None;
    }
    while i < lm {
        q.push(m.get_unchecked(i));
        i += 1;
    }
    Some(GMono::from_sorted_vec(q))
}

/// Sorted multiset GCD for bounded Buchberger S-polynomial critical pairs.
fn mono_gcd(a: &GMono, b: &GMono) -> GMono {
    if let (GMono::Packed(wa), GMono::Packed(wb)) = (a, b) {
        let la = (*wa >> 60) as usize;
        let lb = (*wb >> 60) as usize;
        if la == 0 || lb == 0 {
            return GMono::Packed(0);
        }
        let (aa, _) = unpack_packed_mono(*wa);
        let (bb, _) = unpack_packed_mono(*wb);
        let mut out = [0u16; 4];
        let (mut i, mut j, mut olen) = (0, 0, 0);
        while i < la && j < lb {
            if aa[i] == bb[j] {
                out[olen] = aa[i];
                olen += 1;
                i += 1;
                j += 1;
            } else if aa[i] < bb[j] {
                i += 1;
            } else {
                j += 1;
            }
        }
        return GMono::Packed(pack_packed_mono(&out, olen));
    }
    let la = a.len();
    let lb = b.len();
    let mut out = Vec::with_capacity(la.min(lb));
    let (mut i, mut j) = (0, 0);
    while i < la && j < lb {
        let va = a.get_unchecked(i);
        let vb = b.get_unchecked(j);
        if va == vb {
            out.push(va);
            i += 1;
            j += 1;
        } else if va < vb {
            i += 1;
        } else {
            j += 1;
        }
    }
    GMono::from_sorted_vec(out)
}

fn shift_poly(p: &GPoly, q: &GMono) -> Option<GPoly> {
    if q.is_empty() {
        return Some(p.clone());
    }
    let mut out = GPoly::from_const(0, p.witness.clone());
    out.extra_hyps_lo = p.extra_hyps_lo;
    out.extra_hyps_hi = p.extra_hyps_hi.clone();
    if p.constant != 0 {
        out.add_term(q.clone(), p.constant)?;
    }
    for (m, c) in &p.terms {
        out.add_term(mul_gmono(m, q), *c)?;
    }
    if out.terms.len() > MAX_POLY_TERMS {
        return None;
    }
    Some(out)
}

fn strip_one_var(m: &GMono, var: NodeId) -> Option<GMono> {
    if let GMono::Packed(w) = m {
        if var >= 0x8000 {
            return None;
        }
        let (arr, deg) = unpack_packed_mono(*w);
        let v = var as u16;
        let mut pos = None;
        for i in 0..deg {
            if arr[i] == v {
                pos = Some(i);
                break;
            }
        }
        let pos = pos?;
        let mut out = [0u16; 4];
        let mut olen = 0;
        for i in 0..deg {
            if i != pos {
                out[olen] = arr[i];
                olen += 1;
            }
        }
        return Some(GMono::Packed(pack_packed_mono(&out, olen)));
    }
    if let GMono::Big(ms) = m {
        let pos = ms.iter().position(|&v| v == var)?;
        let mut v = Vec::with_capacity(ms.len() - 1);
        v.extend_from_slice(&ms[..pos]);
        v.extend_from_slice(&ms[pos + 1..]);
        Some(GMono::from_sorted_vec(v))
    } else {
        None
    }
}

fn reduce_poly_mono(p: &GPoly, mono_rules: &[(GMono, u64, i128, GPoly)]) -> Option<GPoly> {
    if mono_rules.is_empty() {
        return Some(p.clone());
    }
    let mut cur = p.clone();
    for _ in 0..MAX_POLY_REDUCE_STEPS {
        let mut hit: Option<(usize, GMono, i128, &GPoly)> = None;
        for (idx, (m, c)) in cur.terms.iter().enumerate().rev() {
            if m.is_empty() {
                break;
            }
            for (lm, lm_mask, lc, rhs) in mono_rules {
                if (cur.var_mask & *lm_mask) != *lm_mask {
                    continue;
                }
                if *lc != 1 && *c % *lc != 0 {
                    continue;
                }
                if let Some(q) = mono_div(m, lm) {
                    hit = Some((idx, q, *lc, rhs));
                    break;
                }
            }
            if hit.is_some() {
                break;
            }
        }
        let Some((idx, q, lc, rhs)) = hit else {
            return Some(cur);
        };
        let (_, raw_coeff) = cur.terms.remove(idx);
        let coeff = if lc == 1 { raw_coeff } else { raw_coeff / lc };
        cur.recompute_var_mask();
        cur.witness.merge_from(&rhs.witness);
        merge_extra_hyps(&mut cur.extra_hyps_lo, &mut cur.extra_hyps_hi, rhs.extra_hyps_lo, &rhs.extra_hyps_hi);
        if rhs.constant != 0 {
            cur.add_term(q.clone(), coeff.checked_mul(rhs.constant)?)?;
        }
        for (rm, rc) in &rhs.terms {
            let scaled = coeff.checked_mul(*rc)?;
            let prod = if q.is_empty() {
                rm.clone()
            } else {
                mul_gmono(&q, rm)
            };
            cur.add_term(prod, scaled)?;
        }
        if cur.terms.len() > MAX_POLY_TERMS {
            return None;
        }
    }
    Some(cur)
}

fn poly_needs_rules(
    p: &GPoly,
    pivot_bits: &BitSet,
    pivot_mask64: u64,
    mono_rules: &[(GMono, u64, i128, GPoly)],
) -> bool {
    let hit64 = p.var_mask & pivot_mask64;
    if hit64 != 0 {
        if (hit64 & !(1u64 << 63)) != 0 {
            return true;
        }
        for (m, _) in &p.terms {
            match m {
                GMono::Packed(w) => {
                    let (arr, deg) = unpack_packed_mono(*w);
                    if arr[..deg].iter().any(|&v| v >= 63 && pivot_bits.contains(v as usize)) {
                        return true;
                    }
                }
                GMono::Big(v) => {
                    if v.iter().any(|&x| x >= 63 && pivot_bits.contains(x)) {
                        return true;
                    }
                }
            }
        }
    }
    if !mono_rules.is_empty() && !p.terms.is_empty() {
        for (lm, lm_mask, lc, _) in mono_rules {
            if (p.var_mask & *lm_mask) != *lm_mask {
                continue;
            }
            if p.terms.iter().any(|(m, c)| {
                (*lc == 1 || *c % *lc == 0) && mono_div(m, lm).is_some()
            }) {
                return true;
            }
        }
    }
    false
}

fn apply_poly_rules(
    p: &GPoly,
    rules: &[(NodeId, GPoly)],
    mono_rules: &[(GMono, u64, i128, GPoly)],
) -> Option<GPoly> {
    if rules.is_empty() && mono_rules.is_empty() {
        return Some(p.clone());
    }
    let mut cur = p.clone();
    for (var, rhs) in rules {
        cur = cur.subst_var(*var, rhs)?;
    }
    if mono_rules.is_empty() {
        Some(cur)
    } else {
        reduce_poly_mono(&cur, mono_rules)
    }
}

#[inline(always)]
fn small_vis_contains(vis: &[u32; 16], len: usize, key: u32) -> bool {
    if len == 0 {
        return false;
    }
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    unsafe {
        use std::arch::aarch64::{vceqq_u32, vdupq_n_u32, vld1q_u32, vmaxvq_u32, vorrq_u32};
        let target = vdupq_n_u32(key);
        let c0 = vceqq_u32(vld1q_u32(vis.as_ptr()), target);
        if len <= 4 {
            return vmaxvq_u32(c0) != 0;
        }
        let c1 = vceqq_u32(vld1q_u32(vis.as_ptr().add(4)), target);
        let c01 = vorrq_u32(c0, c1);
        if len <= 8 {
            return vmaxvq_u32(c01) != 0;
        }
        let c2 = vceqq_u32(vld1q_u32(vis.as_ptr().add(8)), target);
        let c3 = vceqq_u32(vld1q_u32(vis.as_ptr().add(12)), target);
        let c23 = vorrq_u32(c2, c3);
        vmaxvq_u32(vorrq_u32(c01, c23)) != 0
    }
    #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
    {
        vis[..len].contains(&key)
    }
}

impl<'a> EGraph<'a> {
    #[crate::grows_stack]
    fn new(ctor_info: &'a dyn Fn(&str) -> Option<CtorInfo>) -> Self {
        Self {
            nodes: Vec::new(),
            node_terms: Vec::new(),
            intern_map: HashMap::new(),
            atoms: Vec::new(),
            uf_parent: Vec::new(),
            proof_parent: Vec::new(),
            proof_just: Vec::new(),
            const_nodes: Vec::new(),
            ctor_nodes: Vec::new(),
            bin_nodes: Vec::new(),
            app_nodes: Vec::new(),
            has_bin: false,
            has_app: false,
            unfolded_apps: BitSet::new(),
            ctor_info,
        }
    }

    fn alloc(&mut self, enode: ENode, term: ITerm) -> NodeId {
        if let Some(&id) = self.intern_map.get(&enode) {
            return id;
        }
        let id = self.nodes.len();
        match &enode {
            ENode::Const(_) => self.const_nodes.push(id),
            ENode::Ctor { .. } => self.ctor_nodes.push(id),
            ENode::Bin(op, a, b) => {
                self.has_bin = true;
                self.bin_nodes.push(PackedBin {
                    id: id as u16,
                    a: *a as u16,
                    b: *b as u16,
                    op: op_to_tag(*op),
                    _pad: 0,
                });
            }
            ENode::App(_, _) => {
                self.has_app = true;
                self.app_nodes.push(id as u16);
            }
            ENode::Atom(_) => {}
        }
        self.nodes.push(enode.clone());
        self.node_terms.push(term);
        self.uf_parent.push(id as u16);
        self.proof_parent.push(u16::MAX);
        self.proof_just.push(None);
        self.intern_map.insert(enode, id);
        id
    }

    fn intern_atom(&mut self, t: &ITerm) -> NodeId {
        let atom_id = match self.atoms.iter().position(|existing| existing == t) {
            Some(i) => i,
            None => {
                let i = self.atoms.len();
                self.atoms.push(t.clone());
                i
            }
        };
        self.alloc(ENode::Atom(atom_id), t.clone())
    }

    fn intern_const(&mut self, n: i128) -> NodeId {
        let term = ITerm::Num(n.to_string().into());
        self.alloc(ENode::Const(n), term)
    }

    fn intern_ctor(&mut self, owner: String, name: String, args: Vec<NodeId>, term: ITerm) -> NodeId {
        self.alloc(ENode::Ctor { owner, name, args }, term)
    }

    fn ctor_name(s: &str) -> Option<&'static str> {
        if matches!(
            s,
            "True" | "ctor:True" | "ctor:Bool.True" | "data/core.True" | "b.True"
        ) || s.ends_with(".True")
        {
            Some("Bool.True")
        } else if matches!(
            s,
            "False" | "ctor:False" | "ctor:Bool.False" | "data/core.False" | "b.False"
        ) || s.ends_with(".False")
        {
            Some("Bool.False")
        } else {
            None
        }
    }

    /// Resolve a constructor head and arity to `(owner_type_id, canonical_ctor_name)`.
    fn resolve_ctor(&self, s: &str, arity: usize) -> Option<(String, String)> {
        if arity == 0 {
            if let Some(cname) = Self::ctor_name(s) {
                return Some(("Bool".to_string(), cname.to_string()));
            }
        }
        let clean = s.strip_prefix("ctor:").unwrap_or(s);
        if let Some((owner, expected_arity)) = (self.ctor_info)(clean) {
            if expected_arity == arity {
                return Some((owner, clean.to_string()));
            }
        }
        // Built-in promoted constructor owners for unit tests / standalone calls
        // that pass `&|_| None`.
        match (clean, arity) {
            ("data/core.Nil", 0) => Some(("data/core.List".to_string(), clean.to_string())),
            ("data/core.Cons", 2) => Some(("data/core.List".to_string(), clean.to_string())),
            ("data/core.None" | "data/option.None", 0) => {
                Some(("data/core.Option".to_string(), "data/core.None".to_string()))
            }
            ("data/core.Some" | "data/option.Some", 1) => {
                Some(("data/core.Option".to_string(), "data/core.Some".to_string()))
            }
            ("data/core.Ok", 1) | ("data/core.Err", 1) => {
                Some(("data/core.Result".to_string(), clean.to_string()))
            }
            _ => None,
        }
    }

    #[crate::grows_stack]
    fn flatten_app<'b>(f: &'b ITerm, args: &'b [ITerm]) -> (&'b ITerm, Vec<ITerm>) {
        match f {
            ITerm::App(inner_f, inner_args) => {
                let (head, mut all) = Self::flatten_app(inner_f, inner_args);
                all.extend(args.iter().cloned());
                (head, all)
            }
            other => (other, args.to_vec()),
        }
    }

    fn head_ctor_str(head: &ITerm) -> Option<&str> {
        match head {
            ITerm::Var(s) | ITerm::Fn(s) => Some(s.as_str()),
            ITerm::Inst(inst)
                if inst.dictionaries.is_empty() && inst.arguments.is_empty() =>
            {
                match &inst.head {
                    crate::types::IndexHead::Function(id) => Some(id.as_str()),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    #[crate::grows_stack]
    fn intern(&mut self, t: &ITerm) -> NodeId {
        let norm = t.normalize();
        if self.nodes.len() >= MAX_NODES {
            return self.intern_atom(&norm);
        }
        match &norm {
            ITerm::Num(s) => {
                if let Ok(n) = s.as_str().parse::<i128>() {
                    self.intern_const(n)
                } else {
                    self.intern_atom(&norm)
                }
            }
            ITerm::Var(s) | ITerm::Fn(s) => {
                if let Some((owner, cname)) = self.resolve_ctor(s.as_str(), 0) {
                    self.intern_ctor(owner, cname, Vec::new(), norm.clone())
                } else {
                    self.intern_atom(&norm)
                }
            }
            ITerm::Inst(inst) if inst.arguments.is_empty() => {
                if let crate::types::IndexHead::Function(id) = &inst.head {
                    if let Some((owner, cname)) = self.resolve_ctor(id.as_str(), 0) {
                        return self.intern_ctor(owner, cname, Vec::new(), norm.clone());
                    }
                }
                self.intern_atom(&norm)
            }
            ITerm::TyFamily(fam, args) => {
                if args.is_empty() {
                    if let Some((owner, cname)) = self.resolve_ctor(fam.as_str(), 0) {
                        return self.intern_ctor(owner, cname, Vec::new(), norm.clone());
                    }
                }
                // Treat type-family applications with index arguments as
                // congruence-eligible applications (or constructor applications
                // when promoted from a data constructor).
                let mut child_ids = Vec::with_capacity(args.len());
                let mut all_idx = !args.is_empty();
                for arg in args {
                    match arg {
                        Ty::Idx(it) => child_ids.push(self.intern(it)),
                        Ty::Param(v) => child_ids.push(self.intern(&ITerm::Var(v.clone().into()))),
                        _ => {
                            all_idx = false;
                            break;
                        }
                    }
                }
                if all_idx {
                    let head_name = fam
                        .as_str()
                        .strip_prefix("fn:")
                        .unwrap_or(fam.as_str());
                    if let Some((owner, cname)) = self.resolve_ctor(head_name, child_ids.len()) {
                        let ctor_term = ITerm::App(
                            Box::new(ITerm::Fn(cname.clone().into())),
                            child_ids
                                .iter()
                                .map(|&id| self.node_terms[id].clone())
                                .collect(),
                        );
                        return self.intern_ctor(owner, cname, child_ids, ctor_term);
                    }
                    let head_term = ITerm::Fn(head_name.to_string().into());
                    let head_id = self.intern_atom(&head_term);
                    let app_term = ITerm::App(
                        Box::new(head_term),
                        child_ids
                            .iter()
                            .map(|&id| self.node_terms[id].clone())
                            .collect(),
                    );
                    self.alloc(ENode::App(head_id, child_ids), app_term)
                } else {
                    self.intern_atom(&norm)
                }
            }
            ITerm::Bin(op, a, b) => {
                let ia = self.intern(a);
                let ib = self.intern(b);
                let id = self.alloc(ENode::Bin(*op, ia, ib), norm.clone());
                self.apply_bin_axioms(id, *op, ia, ib);
                id
            }
            ITerm::App(f, args) => {
                let (head, flat_args) = Self::flatten_app(f, args);
                if flat_args.is_empty() {
                    return self.intern(head);
                }
                if let Some(head_str) = Self::head_ctor_str(head) {
                    if let Some((owner, cname)) = self.resolve_ctor(head_str, flat_args.len()) {
                        let arg_ids: Vec<NodeId> =
                            flat_args.iter().map(|a| self.intern(a)).collect();
                        let canonical_term = ITerm::App(
                            Box::new(ITerm::Fn(cname.clone().into())),
                            arg_ids.iter().map(|&a| self.node_terms[a].clone()).collect(),
                        );
                        return self.intern_ctor(owner, cname, arg_ids, canonical_term);
                    }
                }
                let f_id = self.intern(head);
                let arg_ids: Vec<NodeId> = flat_args.iter().map(|a| self.intern(a)).collect();
                let canonical_term = ITerm::App(
                    Box::new(self.node_terms[f_id].clone()),
                    arg_ids.iter().map(|&a| self.node_terms[a].clone()).collect(),
                );
                self.alloc(ENode::App(f_id, arg_ids), canonical_term)
            }
            _ => self.intern_atom(&norm),
        }
    }

    fn apply_bin_axioms(&mut self, id: NodeId, op: IdxOp, ia: NodeId, ib: NodeId) {
        let ca = match self.nodes[ia] {
            ENode::Const(x) => Some(x),
            _ => None,
        };
        let cb = match self.nodes[ib] {
            ENode::Const(y) => Some(y),
            _ => None,
        };
        if let (Some(x), Some(y)) = (ca, cb) {
            let folded = match op {
                IdxOp::Add => x.checked_add(y),
                IdxOp::Sub => x.checked_sub(y),
                IdxOp::Mul => x.checked_mul(y),
            };
            if let Some(z) = folded {
                let nz = self.intern_const(z);
                self.merge(id, nz, Just::Axiom);
                return;
            }
        }
        match op {
            IdxOp::Add => {
                if cb == Some(0) {
                    self.merge(id, ia, Just::Axiom);
                } else if ca == Some(0) {
                    self.merge(id, ib, Just::Axiom);
                }
            }
            IdxOp::Sub => {
                if cb == Some(0) {
                    self.merge(id, ia, Just::Axiom);
                } else if ia == ib {
                    let z = self.intern_const(0);
                    self.merge(id, z, Just::Axiom);
                }
            }
            IdxOp::Mul => {
                if cb == Some(1) {
                    self.merge(id, ia, Just::Axiom);
                } else if ca == Some(1) {
                    self.merge(id, ib, Just::Axiom);
                } else if cb == Some(0) || ca == Some(0) {
                    let z = self.intern_const(0);
                    self.merge(id, z, Just::Axiom);
                }
            }
        }
    }

    #[inline(always)]
    fn find(&self, mut x: NodeId) -> NodeId {
        while (self.uf_parent[x] as usize) != x {
            x = self.uf_parent[x] as usize;
        }
        x
    }

    #[inline(always)]
    fn rep_rank(&self, id: NodeId) -> u8 {
        match &self.nodes[id] {
            ENode::Const(_) => 0,
            ENode::Ctor { args, .. } if args.is_empty() => 1,
            ENode::Atom(_) => 2,
            ENode::Ctor { .. } | ENode::App(_, _) => 3,
            ENode::Bin(_, _, _) => 4,
        }
    }

    /// Re-root `u` in the proof forest so `proof_parent[u]` becomes `u16::MAX`,
    /// preserving all undirected proof edges and their justifications without
    /// cloning `Just` payloads.
    fn reroot_proof_tree(&mut self, u: NodeId) {
        let mut chain: Vec<(NodeId, NodeId, Option<Just>)> = Vec::new();
        let mut cur = u;
        loop {
            let p = self.proof_parent[cur];
            if p == u16::MAX {
                break;
            }
            let parent = p as usize;
            let just = self.proof_just[cur].take();
            chain.push((cur, parent, just));
            cur = parent;
        }
        self.proof_parent[u] = u16::MAX;
        self.proof_just[u] = None;
        for (child, parent, just) in chain {
            self.proof_parent[parent] = child as u16;
            self.proof_just[parent] = just;
        }
    }

    fn merge(&mut self, u: NodeId, v: NodeId, just: Just) -> bool {
        let ru = self.find(u);
        let rv = self.find(v);
        if ru == rv {
            return false;
        }
        // Maintain the proof forest spanning tree.
        self.reroot_proof_tree(u);
        self.proof_parent[u] = v as u16;
        self.proof_just[u] = Some(just);
        // Union in UF, preferring simpler canonical representatives.
        let keep_u = (self.rep_rank(ru), ru) <= (self.rep_rank(rv), rv);
        if keep_u {
            self.uf_parent[rv] = ru as u16;
        } else {
            self.uf_parent[ru] = rv as u16;
        }
        true
    }

    fn record_just(
        &self,
        just: &Just,
        out: &mut Vec<HypId>,
        stack: &mut Vec<(NodeId, NodeId)>,
    ) {
        match just {
            Just::Axiom => {}
            Just::Hyp(h) => push_hyp(out, *h),
            Just::Linear(hs) => {
                for &h in hs {
                    push_hyp(out, h);
                }
            }
            Just::Congr(p, q) => match (&self.nodes[*p], &self.nodes[*q]) {
                (ENode::Bin(_, a1, b1), ENode::Bin(_, a2, b2)) => {
                    stack.push((*a1, *a2));
                    stack.push((*b1, *b2));
                }
                (ENode::App(f1, args1), ENode::App(f2, args2)) => {
                    stack.push((*f1, *f2));
                    for (&a1, &a2) in args1.iter().zip(args2.iter()) {
                        stack.push((a1, a2));
                    }
                }
                (
                    ENode::Ctor { args: args1, .. },
                    ENode::Ctor { args: args2, .. },
                ) => {
                    for (&a1, &a2) in args1.iter().zip(args2.iter()) {
                        stack.push((a1, a2));
                    }
                }
                _ => {}
            },
            Just::Inj(p, q) => {
                stack.push((*p, *q));
            }
            Just::Eval(pairs) => {
                for &(a, b) in pairs {
                    stack.push((a, b));
                }
            }
            Just::Poly(pairs, hyps) => {
                for &h in hyps {
                    push_hyp(out, h);
                }
                for &(a, b) in pairs {
                    stack.push((a, b));
                }
            }
        }
    }

    fn explain(&self, u: NodeId, v: NodeId, out: &mut Vec<HypId>) {
        if u == v {
            return;
        }
        let n = self.nodes.len();
        let mut stamp_buf = [0u16; 64];
        let mut stamp_vec: Vec<u16> = Vec::new();
        let stamps: &mut [u16] = if n <= 64 {
            &mut stamp_buf[..n]
        } else {
            stamp_vec.resize(n, 0);
            stamp_vec.as_mut_slice()
        };
        let mut epoch: u16 = 0;

        let mut stack: Vec<(NodeId, NodeId)> = Vec::with_capacity(8);
        stack.push((u, v));
        // Sentinel `u32::MAX` allows unmasked SIMD compare across inactive lanes.
        let mut small_vis = [u32::MAX; 16];
        let mut small_len: usize = 0;
        let mut big_vis: Option<HashSet<(NodeId, NodeId)>> = None;

        while let Some((x, y)) = stack.pop() {
            if x == y {
                continue;
            }
            let (lo, hi) = if x < y { (x, y) } else { (y, x) };
            if let Some(ref mut vis) = big_vis {
                if !vis.insert((lo, hi)) {
                    continue;
                }
            } else if lo < 0xFFFF && hi < 0xFFFF {
                let pkey = ((lo as u32) << 16) | (hi as u32);
                if small_vis_contains(&small_vis, small_len, pkey) {
                    continue;
                } else if small_len < 16 {
                    small_vis[small_len] = pkey;
                    small_len += 1;
                } else {
                    let mut vis: HashSet<(NodeId, NodeId)> = HashSet::with_capacity(32);
                    for &p in &small_vis {
                        vis.insert(((p >> 16) as usize, (p & 0xFFFF) as usize));
                    }
                    vis.insert((lo, hi));
                    big_vis = Some(vis);
                }
            } else {
                let mut vis: HashSet<(NodeId, NodeId)> = HashSet::with_capacity(32);
                for &p in &small_vis[..small_len] {
                    vis.insert(((p >> 16) as usize, (p & 0xFFFF) as usize));
                }
                vis.insert((lo, hi));
                big_vis = Some(vis);
            }

            if epoch == u16::MAX {
                stamps.fill(0);
                epoch = 1;
            } else {
                epoch += 1;
            }

            // Stamp ancestors of `x` up to its proof-tree root using dense 2-byte parents.
            let mut cur = x;
            stamps[cur] = epoch;
            loop {
                let p = self.proof_parent[cur];
                if p == u16::MAX {
                    break;
                }
                cur = p as usize;
                stamps[cur] = epoch;
            }

            // Walk up from `y` to the lowest common ancestor, recording edges inline.
            let mut lca = y;
            while stamps[lca] != epoch {
                let p = self.proof_parent[lca];
                if p == u16::MAX {
                    return;
                }
                if let Some(ref just) = self.proof_just[lca] {
                    self.record_just(just, out, &mut stack);
                } else {
                    return;
                }
                lca = p as usize;
            }

            // Walk up from `x` to `lca`, recording edges inline.
            let mut cx = x;
            while cx != lca {
                let p = self.proof_parent[cx];
                if p == u16::MAX {
                    return;
                }
                if let Some(ref just) = self.proof_just[cx] {
                    self.record_just(just, out, &mut stack);
                } else {
                    return;
                }
                cx = p as usize;
            }
        }
    }

    fn class_const(&self, root: NodeId) -> Option<(i128, NodeId)> {
        let r = self.find(root);
        match self.nodes.get(r) {
            Some(ENode::Const(c)) => Some((*c, r)),
            _ => None,
        }
    }

    fn propagate(
        &mut self,
        eval_app: &dyn Fn(&ITerm) -> Option<ITerm>,
        facts: &[Fact],
        sorts: &Sorts,
    ) {
        let mut poly_dirty = true;
        let mut bin_sig_table: Option<EpochTable> = None;
        let mut comm_sig_table: Option<EpochTable> = None;
        for round in 0..MAX_CC_ROUNDS {
            let mut changed = false;

            // 1. Congruence on App and Ctor nodes, plus Constructor Injectivity.
            let mut merges: Vec<(NodeId, NodeId, Just)> = Vec::new();
            if self.has_app {
                let mut app_sigs: HashMap<(NodeId, Vec<NodeId>), NodeId> =
                    HashMap::with_capacity(self.app_nodes.len());
                for &id16 in &self.app_nodes {
                    let id = id16 as usize;
                    if let ENode::App(f, args) = &self.nodes[id] {
                        let sig = (
                            self.find(*f),
                            args.iter().map(|&a| self.find(a)).collect::<Vec<_>>(),
                        );
                        if let Some(&prev) = app_sigs.get(&sig) {
                            if self.find(id) != self.find(prev) {
                                merges.push((id, prev, Just::Congr(id, prev)));
                            }
                        } else {
                            app_sigs.insert(sig, id);
                        }
                    }
                }
            }
            if !self.ctor_nodes.is_empty() {
                let mut ctor_sigs: HashMap<(&str, Vec<NodeId>), NodeId> =
                    HashMap::with_capacity(self.ctor_nodes.len());
                let mut ctor_by_class: HashMap<(NodeId, &str, usize), NodeId> =
                    HashMap::with_capacity(self.ctor_nodes.len());
                for &id in &self.ctor_nodes {
                    if let ENode::Ctor { name, args, .. } = &self.nodes[id] {
                        if args.is_empty() {
                            continue;
                        }
                        let fargs: Vec<NodeId> = args.iter().map(|&a| self.find(a)).collect();
                        let sig = (name.as_str(), fargs);
                        if let Some(&prev) = ctor_sigs.get(&sig) {
                            if self.find(id) != self.find(prev) {
                                merges.push((id, prev, Just::Congr(id, prev)));
                            }
                        } else {
                            ctor_sigs.insert(sig, id);
                        }
                        // Constructor injectivity: if C(a_1..a_k) == C(b_1..b_k) in the
                        // same e-class, propagate a_i == b_i with Just::Inj(id, prev).
                        let key = (self.find(id), name.as_str(), args.len());
                        if let Some(&prev) = ctor_by_class.get(&key) {
                            if let ENode::Ctor { args: prev_args, .. } = &self.nodes[prev] {
                                for (&a1, &a2) in args.iter().zip(prev_args.iter()) {
                                    if self.find(a1) != self.find(a2) {
                                        merges.push((a1, a2, Just::Inj(id, prev)));
                                    }
                                }
                            }
                        } else {
                            ctor_by_class.insert(key, id);
                        }
                    }
                }
            }

            // 2. Congruence (including commutativity for + and *) on SoA PackedBin nodes
            //    using epoch-cleared flat hash tables with collision-free u64 keys.
            if self.has_bin {
                let need = (self.bin_nodes.len() * 4).clamp(32, 4096).next_power_of_two();
                let bin_tbl = match bin_sig_table {
                    Some(ref mut t) if t.capacity() >= need => {
                        t.clear();
                        t
                    }
                    _ => bin_sig_table.insert(EpochTable::with_power_of_two(need)),
                };
                let comm_tbl = match comm_sig_table {
                    Some(ref mut t) if t.capacity() >= need => {
                        t.clear();
                        t
                    }
                    _ => comm_sig_table.insert(EpochTable::with_power_of_two(need)),
                };
                for idx in 0..self.bin_nodes.len() {
                    let pb = self.bin_nodes[idx];
                    let id = pb.id as usize;
                    let a = pb.a as usize;
                    let b = pb.b as usize;
                    let fa = self.find(a);
                    let fb = self.find(b);
                    let sig = pack_bin_sig(pb.op, fa, fb);
                    if let Some(prev16) = bin_tbl.insert_or_get(sig, pb.id) {
                        let prev = prev16 as usize;
                        if self.find(id) != self.find(prev) {
                            merges.push((id, prev, Just::Congr(id, prev)));
                        }
                    }
                    if pb.op != 1 {
                        let (lo, hi) = if fa <= fb { (fa, fb) } else { (fb, fa) };
                        let csig = pack_bin_sig(pb.op, lo, hi);
                        if let Some(prev16) = comm_tbl.insert_or_get(csig, pb.id) {
                            let prev = prev16 as usize;
                            if self.find(id) != self.find(prev) {
                                if let ENode::Bin(_, c, d) = self.nodes[prev] {
                                    let just = if self.find(a) == self.find(c) && self.find(b) == self.find(d) {
                                        Just::Congr(id, prev)
                                    } else {
                                        Just::Eval(vec![(a, d), (b, c)])
                                    };
                                    merges.push((id, prev, just));
                                }
                            }
                        }
                    }
                }
            }

            let mut poly_relevant_merge = round == 0;
            let mut bin_classes = BitSet::new();
            let mut bin_classes_ready = false;
            let track_merge = |eg: &EGraph, bin_classes: &mut BitSet, ready: &mut bool, u: NodeId, v: NodeId| -> bool {
                if !*ready {
                    *ready = true;
                    for &pb in &eg.bin_nodes {
                        bin_classes.insert(eg.find(pb.id as usize));
                        bin_classes.insert(eg.find(pb.a as usize));
                        bin_classes.insert(eg.find(pb.b as usize));
                    }
                    for &nid in &eg.const_nodes {
                        bin_classes.insert(eg.find(nid));
                    }
                }
                bin_classes.contains(eg.find(u)) || bin_classes.contains(eg.find(v))
            };

            for (u, v, j) in merges {
                if self.find(u) != self.find(v) {
                    if !poly_relevant_merge && track_merge(self, &mut bin_classes, &mut bin_classes_ready, u, v) {
                        poly_relevant_merge = true;
                    }
                    if self.merge(u, v, j) {
                        changed = true;
                    }
                }
            }

            // 3. Constant folding & arithmetic identity propagation through SoA App/Bin lists.
            let mut eval_merges: Vec<(NodeId, NodeId, Just)> = Vec::new();
            let mut const_evals: Vec<(NodeId, i128, Just)> = Vec::new();
            let mut app_evals: Vec<(NodeId, ITerm, Just)> = Vec::new();
            if self.has_app && self.nodes.len() < MAX_NODES {
                for idx in 0..self.app_nodes.len() {
                    let id = self.app_nodes[idx] as usize;
                    if let ENode::App(f, args) = &self.nodes[id] {
                        if args.is_empty() {
                            continue;
                        }
                        let mut const_args: Vec<ITerm> = Vec::with_capacity(args.len());
                        let mut pairs: Vec<(NodeId, NodeId)> = Vec::with_capacity(args.len());
                        let mut all_const = true;
                        for &a in args {
                            if let Some((c, nc)) = self.class_const(self.find(a)) {
                                const_args.push(ITerm::Num(c.to_string().into()));
                                pairs.push((a, nc));
                            } else {
                                all_const = false;
                                break;
                            }
                        }
                        if all_const {
                            let concrete = ITerm::App(
                                Box::new(self.node_terms[*f].clone()),
                                const_args,
                            );
                            if let Some(reduced) = eval_app(&concrete) {
                                let already = self
                                    .lookup(&reduced)
                                    .is_some_and(|rid| self.find(rid) == self.find(id));
                                if !already {
                                    app_evals.push((id, reduced, Just::Eval(pairs)));
                                }
                            }
                        } else if !self.unfolded_apps.contains(id) {
                            self.unfolded_apps.insert(id);
                            let mut sym_args: Vec<ITerm> = Vec::with_capacity(args.len());
                            let mut sym_pairs: Vec<(NodeId, NodeId)> = Vec::with_capacity(args.len());
                            for &a in args {
                                let rep = self.find(a);
                                if let Some((c, nc)) = self.class_const(rep) {
                                    sym_args.push(ITerm::Num(c.to_string().into()));
                                    sym_pairs.push((a, nc));
                                } else {
                                    sym_args.push(self.node_terms[rep].clone());
                                    if rep != a {
                                        sym_pairs.push((a, rep));
                                    }
                                }
                            }
                            let sym_app = ITerm::App(
                                Box::new(self.node_terms[*f].clone()),
                                sym_args,
                            );
                            if let Some(reduced) = eval_app(&sym_app) {
                                if reduced != sym_app && iterm_node_count(&reduced, 49) <= 48 {
                                    let already = self
                                        .lookup(&reduced)
                                        .is_some_and(|rid| self.find(rid) == self.find(id));
                                    if !already {
                                        app_evals.push((id, reduced, Just::Eval(sym_pairs)));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if self.has_bin {
                for idx in 0..self.bin_nodes.len() {
                    let pb = self.bin_nodes[idx];
                    let id = pb.id as usize;
                    let a = pb.a as usize;
                    let b = pb.b as usize;
                    let fa = self.find(a);
                    let fb = self.find(b);
                    let ca = self.class_const(fa);
                    let cb = self.class_const(fb);
                    if let (Some((x, na)), Some((y, nb))) = (ca, cb) {
                        let folded = match pb.op {
                            0 => x.checked_add(y),
                            1 => x.checked_sub(y),
                            _ => x.checked_mul(y),
                        };
                        if let Some(z) = folded {
                            if self.class_const(self.find(id)).map(|(c, _)| c) != Some(z)
                                && self.nodes.len() < MAX_NODES
                            {
                                const_evals.push((id, z, Just::Eval(vec![(a, na), (b, nb)])));
                            }
                        }
                        continue;
                    }
                    match pb.op {
                        0 => {
                            if let Some((0, nb)) = cb {
                                if self.find(id) != fa {
                                    eval_merges.push((id, a, Just::Eval(vec![(b, nb)])));
                                }
                            } else if let Some((0, na)) = ca {
                                if self.find(id) != fb {
                                    eval_merges.push((id, b, Just::Eval(vec![(a, na)])));
                                }
                            }
                        }
                        1 => {
                            if let Some((0, nb)) = cb {
                                if self.find(id) != fa {
                                    eval_merges.push((id, a, Just::Eval(vec![(b, nb)])));
                                }
                            } else if fa == fb {
                                if self.class_const(self.find(id)).map(|(c, _)| c) != Some(0)
                                    && self.nodes.len() < MAX_NODES
                                {
                                    const_evals.push((id, 0, Just::Eval(vec![(a, b)])));
                                }
                            }
                        }
                        _ => {
                            if let Some((1, nb)) = cb {
                                if self.find(id) != fa {
                                    eval_merges.push((id, a, Just::Eval(vec![(b, nb)])));
                                }
                            } else if let Some((1, na)) = ca {
                                if self.find(id) != fb {
                                    eval_merges.push((id, b, Just::Eval(vec![(a, na)])));
                                }
                            } else if let Some((0, nb)) = cb {
                                if self.class_const(self.find(id)).map(|(c, _)| c) != Some(0)
                                    && self.nodes.len() < MAX_NODES
                                {
                                    const_evals.push((id, 0, Just::Eval(vec![(b, nb)])));
                                }
                            } else if let Some((0, na)) = ca {
                                if self.class_const(self.find(id)).map(|(c, _)| c) != Some(0)
                                    && self.nodes.len() < MAX_NODES
                                {
                                    const_evals.push((id, 0, Just::Eval(vec![(a, na)])));
                                }
                            }
                        }
                    }
                }
            }

            for (u, v, j) in eval_merges {
                if self.find(u) != self.find(v) {
                    if !poly_relevant_merge && track_merge(self, &mut bin_classes, &mut bin_classes_ready, u, v) {
                        poly_relevant_merge = true;
                    }
                    if self.merge(u, v, j) {
                        changed = true;
                    }
                }
            }
            for (u, z, j) in const_evals {
                let nz = self.intern_const(z);
                if self.find(u) != self.find(nz) {
                    if !poly_relevant_merge && track_merge(self, &mut bin_classes, &mut bin_classes_ready, u, nz) {
                        poly_relevant_merge = true;
                    }
                    if self.merge(u, nz, j) {
                        changed = true;
                    }
                }
            }
            for (u, reduced, j) in app_evals {
                let rid = self.intern(&reduced);
                if self.find(u) != self.find(rid) {
                    poly_relevant_merge = true;
                    if self.merge(u, rid, j) {
                        changed = true;
                    }
                }
            }

            // 4. E-class modulo bounded multivariate polynomials (ring congruence
            //    + triangularized unit-variable substitution + bounded Buchberger S-polys
            //    and nonzero factor cancellation with exact proof-forest witnesses).
            if self.has_bin && (poly_dirty || poly_relevant_merge) {
                poly_dirty = false;
                if self.propagate_polynomials(facts, sorts) {
                    changed = true;
                }
            } else {
                poly_dirty = false;
            }

            if !changed {
                break;
            }
        }
    }

    fn collect_nonzero_nodes(&self, facts: &[Fact], sorts: &Sorts) -> (BitSet, Vec<(NodeId, Vec<HypId>)>) {
        let mut bits = BitSet::new();
        let mut deps: Vec<(NodeId, Vec<HypId>)> = Vec::new();
        let mut record = |eg: &EGraph, t_id: NodeId, f_opt: Option<&Fact>, extra_id: Option<(NodeId, NodeId)>| {
            let root = eg.find(t_id);
            if bits.insert(root) {
                let mut d = Vec::new();
                if let Some(f) = f_opt {
                    push_fact_deps(&mut d, f);
                }
                eg.explain(t_id, root, &mut d);
                if let Some((x, y)) = extra_id {
                    eg.explain(x, y, &mut d);
                }
                deps.push((root, d));
            }
        };

        for (id, node) in self.nodes.iter().enumerate() {
            if let ENode::Const(c) = *node {
                if c != 0 {
                    record(self, id, None, None);
                }
            } else if let Some(IntSort::Bounded(lo, hi)) = sorts.term(&self.node_terms[id]) {
                if lo >= 1 || hi <= -1 {
                    record(self, id, None, None);
                }
            }
        }

        for f in facts {
            let PTerm::Cmp(op, a, b) = &f.prop else { continue };
            let (Some(ia), Some(ib)) = (self.lookup(a), self.lookup(b)) else { continue };
            let ra = self.find(ia);
            let rb = self.find(ib);
            match op {
                IdxCmp::Ne => {
                    if let Some((0, nb)) = self.class_const(rb) {
                        record(self, ia, Some(f), Some((ib, nb)));
                    }
                    if let Some((0, na)) = self.class_const(ra) {
                        record(self, ib, Some(f), Some((ia, na)));
                    }
                }
                IdxCmp::Gt => {
                    if let Some((k, nb)) = self.class_const(rb) {
                        if k >= 0 {
                            record(self, ia, Some(f), Some((ib, nb)));
                        }
                    }
                    if let Some((k, na)) = self.class_const(ra) {
                        if k <= 0 {
                            record(self, ib, Some(f), Some((ia, na)));
                        }
                    }
                }
                IdxCmp::Ge => {
                    if let Some((k, nb)) = self.class_const(rb) {
                        if k >= 1 {
                            record(self, ia, Some(f), Some((ib, nb)));
                        }
                    }
                    if let Some((k, na)) = self.class_const(ra) {
                        if k <= -1 {
                            record(self, ib, Some(f), Some((ia, na)));
                        }
                    }
                }
                IdxCmp::Lt => {
                    if let Some((k, nb)) = self.class_const(rb) {
                        if k <= 0 {
                            record(self, ia, Some(f), Some((ib, nb)));
                        }
                    }
                    if let Some((k, na)) = self.class_const(ra) {
                        if k >= 0 {
                            record(self, ib, Some(f), Some((ia, na)));
                        }
                    }
                }
                IdxCmp::Le => {
                    if let Some((k, nb)) = self.class_const(rb) {
                        if k <= -1 {
                            record(self, ia, Some(f), Some((ib, nb)));
                        }
                    }
                    if let Some((k, na)) = self.class_const(ra) {
                        if k >= 1 {
                            record(self, ib, Some(f), Some((ia, na)));
                        }
                    }
                }
                IdxCmp::Eq => {}
            }
        }
        (bits, deps)
    }

    fn cancel_nonzero_factors(
        &self,
        diff: &mut GPoly,
        facts: &[Fact],
        sorts: &Sorts,
        nz_cache: &mut Option<(BitSet, Vec<(NodeId, Vec<HypId>)>)>,
    ) -> bool {
        let mut stripped_any = false;
        for _ in 0..4 {
            if diff.constant != 0
                || diff.terms.is_empty()
                || (diff.terms.len() == 1 && diff.terms[0].0.len() <= 1)
            {
                break;
            }
            let mut common_mask = !0u64;
            for (m, _) in &diff.terms {
                common_mask &= m.var_mask();
                if common_mask == 0 {
                    break;
                }
            }
            if common_mask == 0 {
                break;
            }
            let (nz_bits, nz_deps) = nz_cache.get_or_insert_with(|| self.collect_nonzero_nodes(facts, sorts));
            let first_mono = &diff.terms[0].0;
            let first_len = first_mono.len();
            let mut chosen: Option<(NodeId, NodeId)> = None;
            let mut prev_var = usize::MAX;
            for idx in 0..first_len {
                let v = first_mono.get_unchecked(idx);
                if v == prev_var {
                    continue;
                }
                prev_var = v;
                let rv = self.find(v);
                if nz_bits.contains(rv) && diff.terms[1..].iter().all(|(m, _)| m.contains(v)) {
                    chosen = Some((v, rv));
                    break;
                }
            }
            let Some((v, rv)) = chosen else {
                break;
            };
            let mut new_const = diff.constant;
            let mut new_terms: Vec<(GMono, i128)> = Vec::with_capacity(diff.terms.len());
            let mut ok = true;
            for (m, c) in &diff.terms {
                if m.len() == 1 {
                    let Some(nc) = new_const.checked_add(*c) else {
                        ok = false;
                        break;
                    };
                    new_const = nc;
                } else if let Some(qm) = strip_one_var(m, v) {
                    new_terms.push((qm, *c));
                } else {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
            let mut exp = Vec::new();
            self.explain(v, rv, &mut exp);
            push_extra_hyps_slice(&mut diff.extra_hyps_lo, &mut diff.extra_hyps_hi, &exp);
            if let Some((_, d)) = nz_deps.iter().find(|(r, _)| *r == rv) {
                push_extra_hyps_slice(&mut diff.extra_hyps_lo, &mut diff.extra_hyps_hi, d);
            }
            diff.constant = new_const;
            diff.terms = new_terms;
            diff.recompute_var_mask();
            stripped_any = true;
        }
        stripped_any
    }

    fn propagate_polynomials(&mut self, facts: &[Fact], sorts: &Sorts) -> bool {
        let n = self.nodes.len();
        let mut raw: Vec<GPoly> = Vec::with_capacity(n);
        for id in 0..n {
            let poly = match &self.nodes[id] {
                ENode::Const(c) => GPoly::from_const(*c, SmallWitness::new()),
                ENode::Bin(op, a, b) => {
                    let combined = match op {
                        IdxOp::Add => raw[*a].add(&raw[*b]),
                        IdxOp::Sub => raw[*a].sub(&raw[*b]),
                        IdxOp::Mul => raw[*a].mul(&raw[*b]),
                    };
                    combined.unwrap_or_else(|| self.fallback_node_poly(id))
                }
                ENode::Ctor { .. } | ENode::Atom(_) | ENode::App(_, _) => self.fallback_node_poly(id),
            };
            raw.push(poly);
        }

        let mut nz_cache: Option<(BitSet, Vec<(NodeId, Vec<HypId>)>)> = None;

        // Extract an inter-reduced, acyclic system of unit-coefficient linear
        // polynomial substitutions plus bounded deglex nonlinear rules and
        // bounded Buchberger S-polynomials.
        let mut rules: Vec<(NodeId, GPoly)> = Vec::new();
        let mut mono_rules: Vec<(GMono, u64, i128, GPoly)> = Vec::new();
        let mut pivot_bits = BitSet::new();
        let mut pivot_mask64: u64 = 0;
        let mut contra: Option<(i128, SmallWitness, u64, Option<Box<Vec<HypId>>>)> = None;
        let mut pending: Vec<GPoly> = Vec::new();

        let process_poly_eq = |eg: &EGraph,
                               mut diff: GPoly,
                               rules: &mut Vec<(NodeId, GPoly)>,
                               mono_rules: &mut Vec<(GMono, u64, i128, GPoly)>,
                               pivot_bits: &mut BitSet,
                               pivot_mask64: &mut u64,
                               contra: &mut Option<(i128, SmallWitness, u64, Option<Box<Vec<HypId>>>)>,
                               pending: &mut Vec<GPoly>,
                               nz_cache: &mut Option<(BitSet, Vec<(NodeId, Vec<HypId>)>)>| {
            if eg.cancel_nonzero_factors(&mut diff, facts, sorts, nz_cache)
                && (!rules.is_empty() || !mono_rules.is_empty())
            {
                let Some(re_red) = apply_poly_rules(&diff, rules, mono_rules) else {
                    return;
                };
                diff = re_red;
            }
            if diff.terms.is_empty() {
                if diff.constant != 0 && contra.is_none() {
                    *contra = Some((diff.constant, diff.witness, diff.extra_hyps_lo, diff.extra_hyps_hi));
                }
                return;
            }

            // Content-GCD normalization and integer divisibility check.
            let mut g: u128 = 0;
            for (_, c) in &diff.terms {
                g = gcd_u128(g, c.unsigned_abs());
                if g == 1 {
                    break;
                }
            }
            if g > 1 {
                if diff.constant.unsigned_abs() % g != 0 {
                    if contra.is_none() {
                        *contra = Some((1, diff.witness, diff.extra_hyps_lo, diff.extra_hyps_hi));
                    }
                    return;
                }
                if let Ok(gd) = i128::try_from(g) {
                    if let Some(nc) = diff.constant.checked_div(gd) {
                        let mut divided = Vec::with_capacity(diff.terms.len());
                        let mut div_ok = true;
                        for (m, c) in &diff.terms {
                            if let Some(dc) = c.checked_div(gd) {
                                divided.push((m.clone(), dc));
                            } else {
                                div_ok = false;
                                break;
                            }
                        }
                        if div_ok {
                            diff.constant = nc;
                            diff.terms = divided;
                            diff.recompute_var_mask();
                        }
                    }
                }
            }

            // 1. Try orienting a purely linear unit-coefficient (±1) variable.
            let mut oriented_linear = false;
            if rules.len() < MAX_POLY_RULES {
                let mut best: Option<(u8, NodeId, i128)> = None;
                for (mono, coeff) in &diff.terms {
                    if let Some(v) = mono.single_var() {
                        if *coeff == 1 || *coeff == -1 {
                            let linear_only = diff.terms.iter().all(|(m, _)| {
                                m.single_var() == Some(v) || !m.contains(v)
                            });
                            if linear_only {
                                let key = (eg.rep_rank(v), v);
                                if best.is_none_or(|(br, bv, _)| key > (br, bv)) {
                                    best = Some((key.0, key.1, *coeff));
                                }
                            }
                        }
                    }
                }
                if let Some((_, pivot, coeff)) = best {
                    let filtered: Vec<(GMono, i128)> = diff
                        .terms
                        .iter()
                        .filter(|(m, _)| m.single_var() != Some(pivot))
                        .cloned()
                        .collect();
                    let mut rest = GPoly {
                        constant: diff.constant,
                        terms: filtered,
                        witness: diff.witness.clone(),
                        extra_hyps_lo: diff.extra_hyps_lo,
                        extra_hyps_hi: diff.extra_hyps_hi.clone(),
                        var_mask: 0,
                    };
                    rest.recompute_var_mask();
                    if let Some(rhs) = rest.scale(-coeff) {
                        if rhs.terms.len() <= MAX_POLY_TERMS {
                            // Back-substitute into existing rules to keep the system inter-reduced
                            // and cycle-free; abort this rule if any existing RHS would exceed caps.
                            let mut next_rules = Vec::with_capacity(rules.len() + 1);
                            let mut ok = true;
                            for (k, k_rhs) in rules.iter() {
                                if let Some(updated) = k_rhs.subst_var(pivot, &rhs) {
                                    next_rules.push((*k, updated));
                                } else {
                                    ok = false;
                                    break;
                                }
                            }
                            if ok {
                                // Also re-queue any existing nonlinear rule whose LM or RHS
                                // mentions `pivot` so the new linear rule eliminates it cleanly.
                                let pmask = var_bit64(pivot);
                                let mut kept_monos: Vec<(GMono, u64, i128, GPoly)> =
                                    Vec::with_capacity(mono_rules.len());
                                for (lm, lm_mask, lc, mrhs) in mono_rules.drain(..) {
                                    let mentions_pivot = lm.contains(pivot)
                                        || ((mrhs.var_mask & pmask) != 0
                                            && (pivot < 63 || mrhs.terms.iter().any(|(m, _)| m.contains(pivot))));
                                    if mentions_pivot && pending.len() < MAX_POLY_WORKLIST {
                                        let lm_poly = GPoly {
                                            constant: 0,
                                            terms: vec![(lm.clone(), lc)],
                                            witness: mrhs.witness.clone(),
                                            extra_hyps_lo: mrhs.extra_hyps_lo,
                                            extra_hyps_hi: mrhs.extra_hyps_hi.clone(),
                                            var_mask: lm_mask,
                                        };
                                        let rhs_clean = GPoly {
                                            constant: mrhs.constant,
                                            terms: mrhs.terms.clone(),
                                            witness: SmallWitness::new(),
                                            extra_hyps_lo: 0,
                                            extra_hyps_hi: None,
                                            var_mask: mrhs.var_mask,
                                        };
                                        if let Some(requeued) = lm_poly.sub(&rhs_clean) {
                                            pending.push(requeued);
                                            continue;
                                        }
                                    }
                                    kept_monos.push((lm, lm_mask, lc, mrhs));
                                }
                                *mono_rules = kept_monos;
                                pivot_bits.insert(pivot);
                                *pivot_mask64 |= pmask;
                                next_rules.push((pivot, rhs));
                                *rules = next_rules;
                                oriented_linear = true;
                            }
                        }
                    }
                }
            }

            // 2. Fallback: orient a (possibly non-monic, 1 <= |lc| <= 1024) nonlinear or
            //    non-unit degree-1 leading term under deglex order, inter-reducing existing rules.
            if !oriented_linear && mono_rules.len() < MAX_MONO_RULES {
                if let Some((lm, raw_lc)) = diff.terms.last() {
                    let abs_lc = raw_lc.abs();
                    let lm_len = lm.len();
                    let eligible_coeff = (lm_len >= 2 && (1..=1024).contains(&abs_lc))
                        || (lm_len == 1 && (2..=1024).contains(&abs_lc));
                    if eligible_coeff
                        && !mono_rules
                            .iter()
                            .any(|(em, _, elc, _)| abs_lc % *elc == 0 && mono_div(lm, em).is_some())
                    {
                        let lm_owned = lm.clone();
                        let lm_mask = lm_owned.var_mask();
                        let rhs_scale = if *raw_lc > 0 { -1 } else { 1 };
                        diff.terms.pop();
                        diff.recompute_var_mask();
                        if let Some(rhs) = diff.scale(rhs_scale) {
                            if rhs.terms.len() <= MAX_POLY_TERMS {
                                let mut kept_monos: Vec<(GMono, u64, i128, GPoly)> =
                                    Vec::with_capacity(mono_rules.len() + 1);
                                for (em, em_mask, elc, erhs) in mono_rules.drain(..) {
                                    let subsumed =
                                        elc % abs_lc == 0 && mono_div(&em, &lm_owned).is_some();
                                    let rhs_hit = (erhs.var_mask & lm_mask) == lm_mask
                                        && erhs.terms.iter().any(|(m, c)| {
                                            (abs_lc == 1 || *c % abs_lc == 0)
                                                && mono_div(m, &lm_owned).is_some()
                                        });
                                    if (subsumed || rhs_hit) && pending.len() < MAX_POLY_WORKLIST {
                                        let em_poly = GPoly {
                                            constant: 0,
                                            terms: vec![(em.clone(), elc)],
                                            witness: erhs.witness.clone(),
                                            extra_hyps_lo: erhs.extra_hyps_lo,
                                            extra_hyps_hi: erhs.extra_hyps_hi.clone(),
                                            var_mask: em_mask,
                                        };
                                        let rhs_clean = GPoly {
                                            constant: erhs.constant,
                                            terms: erhs.terms.clone(),
                                            witness: SmallWitness::new(),
                                            extra_hyps_lo: 0,
                                            extra_hyps_hi: None,
                                            var_mask: erhs.var_mask,
                                        };
                                        if let Some(requeued) = em_poly.sub(&rhs_clean) {
                                            pending.push(requeued);
                                            continue;
                                        }
                                    }
                                    kept_monos.push((em, em_mask, elc, erhs));
                                }
                                kept_monos.push((lm_owned, lm_mask, abs_lc, rhs));
                                *mono_rules = kept_monos;
                            }
                        }
                    }
                }
            }
        };

        let drain_pending = |eg: &EGraph,
                             rules: &mut Vec<(NodeId, GPoly)>,
                             mono_rules: &mut Vec<(GMono, u64, i128, GPoly)>,
                             pivot_bits: &mut BitSet,
                             pivot_mask64: &mut u64,
                             contra: &mut Option<(i128, SmallWitness, u64, Option<Box<Vec<HypId>>>)>,
                             pending: &mut Vec<GPoly>,
                             nz_cache: &mut Option<(BitSet, Vec<(NodeId, Vec<HypId>)>)>| {
            while let Some(eq) = pending.pop() {
                if let Some(red) = apply_poly_rules(&eq, rules, mono_rules) {
                    process_poly_eq(
                        eg,
                        red,
                        rules,
                        mono_rules,
                        pivot_bits,
                        pivot_mask64,
                        contra,
                        pending,
                        nz_cache,
                    );
                }
            }
        };

        for id in 0..n {
            let rep = self.find(id);
            if id == rep {
                continue;
            }
            if rules.is_empty()
                && mono_rules.is_empty()
                && raw[id].constant == raw[rep].constant
                && raw[id].terms == raw[rep].terms
            {
                continue;
            }
            let Some(pu) = apply_poly_rules(&raw[id], &rules, &mono_rules) else {
                continue;
            };
            let Some(pv) = apply_poly_rules(&raw[rep], &rules, &mono_rules) else {
                continue;
            };
            let Some(mut diff) = pu.sub(&pv) else {
                continue;
            };
            diff.witness.push(id, rep);
            process_poly_eq(
                self,
                diff,
                &mut rules,
                &mut mono_rules,
                &mut pivot_bits,
                &mut pivot_mask64,
                &mut contra,
                &mut pending,
                &mut nz_cache,
            );
            drain_pending(
                self,
                &mut rules,
                &mut mono_rules,
                &mut pivot_bits,
                &mut pivot_mask64,
                &mut contra,
                &mut pending,
                &mut nz_cache,
            );
        }

        // Bounded Buchberger S-polynomial completion across overlapping nonlinear rules.
        if mono_rules.len() >= 2 {
            let mut spoly_pairs = 0usize;
            let mut seen_spoly: Vec<(GMono, GMono)> = Vec::new();
            while spoly_pairs < MAX_SPOLY_PAIRS {
                let mut picked: Option<(usize, usize, GMono)> = None;
                'search: for i in 0..mono_rules.len() {
                    let (ref lm_i, mask_i, _, _) = mono_rules[i];
                    for j in (i + 1)..mono_rules.len() {
                        let (ref lm_j, mask_j, _, _) = mono_rules[j];
                        if (mask_i & mask_j) == 0 {
                            continue;
                        }
                        let g = mono_gcd(lm_i, lm_j);
                        let glen = g.len();
                        if glen == 0 {
                            continue;
                        }
                        if lm_i.len() + lm_j.len() - glen > MAX_SPOLY_DEG {
                            continue;
                        }
                        let key = if lm_i.cmp_deglex(lm_j) != std::cmp::Ordering::Greater {
                            (lm_i.clone(), lm_j.clone())
                        } else {
                            (lm_j.clone(), lm_i.clone())
                        };
                        if seen_spoly.contains(&key) {
                            continue;
                        }
                        picked = Some((i, j, g));
                        break 'search;
                    }
                }
                let Some((i, j, g)) = picked else {
                    break;
                };
                let (ref lm_i, _, lc_i, ref rhs_i) = mono_rules[i];
                let (ref lm_j, _, lc_j, ref rhs_j) = mono_rules[j];
                let key = if lm_i.cmp_deglex(lm_j) != std::cmp::Ordering::Greater {
                    (lm_i.clone(), lm_j.clone())
                } else {
                    (lm_j.clone(), lm_i.clone())
                };
                seen_spoly.push(key);
                spoly_pairs += 1;

                let Some(q1) = mono_div(lm_j, &g) else { continue };
                let Some(q2) = mono_div(lm_i, &g) else { continue };
                let d = gcd_u128(lc_i as u128, lc_j as u128) as i128;
                let m_i = lc_j / d;
                let m_j = lc_i / d;
                let Some(s1_raw) = shift_poly(rhs_j, &q2) else { continue };
                let Some(s2_raw) = shift_poly(rhs_i, &q1) else { continue };
                let Some(s1) = (if m_j == 1 { Some(s1_raw) } else { s1_raw.scale(m_j) }) else { continue };
                let Some(s2) = (if m_i == 1 { Some(s2_raw) } else { s2_raw.scale(m_i) }) else { continue };
                let Some(spoly) = s1.sub(&s2) else { continue };
                if pending.len() < MAX_POLY_WORKLIST {
                    pending.push(spoly);
                    drain_pending(
                        self,
                        &mut rules,
                        &mut mono_rules,
                        &mut pivot_bits,
                        &mut pivot_mask64,
                        &mut contra,
                        &mut pending,
                        &mut nz_cache,
                    );
                }
            }
        }

        let make_just = |w: SmallWitness, extra_lo: u64, extra_hi: Option<Box<Vec<HypId>>>| -> Just {
            let w_vec = w.to_vec();
            if extra_lo == 0 && extra_hi.as_ref().is_none_or(|v| v.is_empty()) {
                Just::Eval(w_vec)
            } else {
                Just::Poly(w_vec, collect_extra_hyps(extra_lo, &extra_hi))
            }
        };

        let mut changed = false;
        if let Some((c, w, elo, ehi)) = contra {
            if self.nodes.len() + 2 <= MAX_NODES {
                let n0 = self.intern_const(0);
                let nc = self.intern_const(c);
                if self.merge(n0, nc, make_just(w, elo, ehi)) {
                    changed = true;
                }
            }
        }

        let any_rules = !rules.is_empty() || !mono_rules.is_empty();
        let mut substituted: Vec<Option<GPoly>> = if any_rules {
            vec![None; n]
        } else {
            Vec::new()
        };
        if any_rules {
            for (id, p) in raw.iter().enumerate() {
                if poly_needs_rules(p, &pivot_bits, pivot_mask64, &mono_rules) {
                    substituted[id] = apply_poly_rules(p, &rules, &mono_rules);
                }
            }
        }
        let mut poly_sigs: HashMap<(i128, &[(GMono, i128)]), NodeId> =
            HashMap::with_capacity(n);
        let mut poly_merges: Vec<(NodeId, NodeId, Just)> = Vec::new();
        let mut const_evals: Vec<(NodeId, i128, Just)> = Vec::new();

        for id in 0..n {
            let canon: &GPoly = if !any_rules {
                &raw[id]
            } else if let Some(ref p) = substituted[id] {
                p
            } else if !poly_needs_rules(&raw[id], &pivot_bits, pivot_mask64, &mono_rules) {
                &raw[id]
            } else {
                continue;
            };
            if canon.terms.is_empty()
                && self.class_const(self.find(id)).map(|(k, _)| k) != Some(canon.constant)
                && self.nodes.len() < MAX_NODES
            {
                const_evals.push((
                    id,
                    canon.constant,
                    make_just(canon.witness.clone(), canon.extra_hyps_lo, canon.extra_hyps_hi.clone()),
                ));
            }
            let key = (canon.constant, canon.terms.as_slice());
            if let Some(&prev_id) = poly_sigs.get(&key) {
                if self.find(id) != self.find(prev_id) {
                    let prev_poly: &GPoly = if !any_rules {
                        &raw[prev_id]
                    } else if let Some(ref p) = substituted[prev_id] {
                        p
                    } else {
                        &raw[prev_id]
                    };
                    let w = canon.witness.merge(&prev_poly.witness);
                    let mut elo = canon.extra_hyps_lo;
                    let mut ehi = canon.extra_hyps_hi.clone();
                    merge_extra_hyps(&mut elo, &mut ehi, prev_poly.extra_hyps_lo, &prev_poly.extra_hyps_hi);
                    poly_merges.push((id, prev_id, make_just(w, elo, ehi)));
                }
            } else {
                poly_sigs.insert(key, id);
            }
        }

        for (u, v, j) in poly_merges {
            if self.merge(u, v, j) {
                changed = true;
            }
        }
        for (u, z, j) in const_evals {
            if self.nodes.len() >= MAX_NODES {
                break;
            }
            let nz = self.intern_const(z);
            if self.merge(u, nz, j) {
                changed = true;
            }
        }
        changed
    }

    fn fallback_node_poly(&self, id: NodeId) -> GPoly {
        let r = self.find(id);
        if let Some((c, nc)) = self.class_const(r) {
            GPoly::from_const(c, SmallWitness::from_pair(id, nc))
        } else {
            GPoly::from_var(r, SmallWitness::from_pair(id, r))
        }
    }

    /// Detect directed constructor-subterm cycles across e-classes (`x == C(... x ...)`),
    /// returning the minimal set of hypothesis IDs linking the cycle edges.
    fn find_ctor_cycle(&self) -> Option<Vec<HypId>> {
        if self.ctor_nodes.is_empty() {
            return None;
        }
        let mut adj: HashMap<NodeId, Vec<(NodeId, NodeId, NodeId)>> = HashMap::new();
        for &id in &self.ctor_nodes {
            if let ENode::Ctor { args, .. } = &self.nodes[id] {
                if args.is_empty() {
                    continue;
                }
                let rep = self.find(id);
                for &child in args {
                    let child_rep = self.find(child);
                    if child_rep == rep {
                        let mut used = Vec::new();
                        self.explain(child, id, &mut used);
                        return Some(used);
                    }
                    adj.entry(rep).or_default().push((id, child, child_rep));
                }
            }
        }
        if adj.is_empty() {
            return None;
        }
        let mut state: HashMap<NodeId, u8> = HashMap::new();
        let mut roots: Vec<NodeId> = adj.keys().copied().collect();
        roots.sort_unstable();
        for start in roots {
            if state.contains_key(&start) {
                continue;
            }
            let mut frames: Vec<(NodeId, usize)> = vec![(start, 0)];
            let mut path_reps: Vec<NodeId> = vec![start];
            let mut path_edges: Vec<(NodeId, NodeId)> = Vec::new();
            state.insert(start, 1);
            while let Some((rep, idx)) = frames.last_mut() {
                let cur_rep = *rep;
                let edge_opt = adj.get(&cur_rep).and_then(|es| es.get(*idx)).copied();
                if let Some((u, c, next_rep)) = edge_opt {
                    *idx += 1;
                    match state.get(&next_rep).copied().unwrap_or(0) {
                        0 => {
                            if adj.contains_key(&next_rep) {
                                state.insert(next_rep, 1);
                                path_reps.push(next_rep);
                                path_edges.push((u, c));
                                frames.push((next_rep, 0));
                            }
                        }
                        1 => {
                            if let Some(pos) = path_reps.iter().position(|&r| r == next_rep) {
                                let mut cycle: Vec<(NodeId, NodeId)> = path_edges[pos..].to_vec();
                                cycle.push((u, c));
                                let mut used = Vec::new();
                                for k in 0..cycle.len() {
                                    let c_k = cycle[k].1;
                                    let u_next = cycle[(k + 1) % cycle.len()].0;
                                    self.explain(c_k, u_next, &mut used);
                                }
                                return Some(used);
                            }
                        }
                        _ => {}
                    }
                } else {
                    state.insert(cur_rep, 2);
                    frames.pop();
                    path_reps.pop();
                    if !path_edges.is_empty() {
                        path_edges.pop();
                    }
                }
            }
        }
        None
    }

    fn find_const_contradiction(&self) -> Option<Vec<HypId>> {
        for &id in &self.const_nodes {
            let root = self.find(id);
            if root != id {
                if let (ENode::Const(c0), ENode::Const(c)) = (&self.nodes[root], &self.nodes[id]) {
                    if c0 != c {
                        let mut used = Vec::new();
                        self.explain(root, id, &mut used);
                        return Some(used);
                    }
                }
            }
        }
        if !self.ctor_nodes.is_empty() {
            let mut class_ctor: HashMap<(NodeId, &str), (&str, NodeId)> =
                HashMap::with_capacity(self.ctor_nodes.len());
            for &id in &self.ctor_nodes {
                let root = self.find(id);
                if let ENode::Ctor { owner, name, .. } = &self.nodes[id] {
                    // `noConfusion`: distinct constructors of the same algebraic datatype
                    // cannot reside in the same equivalence class.
                    if let Some(&(name0, n0)) = class_ctor.get(&(root, owner.as_str())) {
                        if name0 != name.as_str() {
                            let mut used = Vec::new();
                            self.explain(n0, id, &mut used);
                            return Some(used);
                        }
                    } else {
                        class_ctor.insert((root, owner.as_str()), (name.as_str(), id));
                    }
                }
            }
            if let Some(used) = self.find_ctor_cycle() {
                return Some(used);
            }
        }
        None
    }

    /// Look up the already-interned `NodeId` of `t` without mutating the graph.
    #[crate::grows_stack]
    fn lookup(&self, t: &ITerm) -> Option<NodeId> {
        let norm = t.normalize();
        match &norm {
            ITerm::Num(s) => {
                if let Ok(n) = s.as_str().parse::<i128>() {
                    self.intern_map.get(&ENode::Const(n)).copied()
                } else {
                    self.lookup_atom(&norm)
                }
            }
            ITerm::Var(s) | ITerm::Fn(s) => {
                if let Some((owner, cname)) = self.resolve_ctor(s.as_str(), 0) {
                    self.intern_map
                        .get(&ENode::Ctor {
                            owner,
                            name: cname,
                            args: Vec::new(),
                        })
                        .copied()
                } else {
                    self.lookup_atom(&norm)
                }
            }
            ITerm::Inst(inst) if inst.arguments.is_empty() => {
                if let crate::types::IndexHead::Function(id) = &inst.head {
                    if let Some((owner, cname)) = self.resolve_ctor(id.as_str(), 0) {
                        return self
                            .intern_map
                            .get(&ENode::Ctor {
                                owner,
                                name: cname,
                                args: Vec::new(),
                            })
                            .copied();
                    }
                }
                self.lookup_atom(&norm)
            }
            ITerm::TyFamily(fam, args) => {
                if args.is_empty() {
                    if let Some((owner, cname)) = self.resolve_ctor(fam.as_str(), 0) {
                        return self
                            .intern_map
                            .get(&ENode::Ctor {
                                owner,
                                name: cname,
                                args: Vec::new(),
                            })
                            .copied();
                    }
                }
                let mut child_ids = Vec::with_capacity(args.len());
                let mut all_idx = !args.is_empty();
                for arg in args {
                    match arg {
                        Ty::Idx(it) => child_ids.push(self.lookup(it)?),
                        Ty::Param(v) => child_ids.push(self.lookup(&ITerm::Var(v.clone().into()))?),
                        _ => {
                            all_idx = false;
                            break;
                        }
                    }
                }
                if all_idx {
                    let head_name = fam.as_str().strip_prefix("fn:").unwrap_or(fam.as_str());
                    if let Some((owner, cname)) = self.resolve_ctor(head_name, child_ids.len()) {
                        return self
                            .intern_map
                            .get(&ENode::Ctor {
                                owner,
                                name: cname,
                                args: child_ids,
                            })
                            .copied();
                    }
                    let head_term = ITerm::Fn(head_name.to_string().into());
                    let head_id = self.lookup_atom(&head_term)?;
                    self.intern_map.get(&ENode::App(head_id, child_ids)).copied()
                } else {
                    self.lookup_atom(&norm)
                }
            }
            ITerm::Bin(op, a, b) => {
                let ia = self.lookup(a)?;
                let ib = self.lookup(b)?;
                self.intern_map.get(&ENode::Bin(*op, ia, ib)).copied()
            }
            ITerm::App(f, args) => {
                let (head, flat_args) = Self::flatten_app(f, args);
                if flat_args.is_empty() {
                    return self.lookup(head);
                }
                if let Some(head_str) = Self::head_ctor_str(head) {
                    if let Some((owner, cname)) = self.resolve_ctor(head_str, flat_args.len()) {
                        let mut arg_ids = Vec::with_capacity(flat_args.len());
                        for a in &flat_args {
                            arg_ids.push(self.lookup(a)?);
                        }
                        return self
                            .intern_map
                            .get(&ENode::Ctor {
                                owner,
                                name: cname,
                                args: arg_ids,
                            })
                            .copied();
                    }
                }
                let f_id = self.lookup(head)?;
                let mut arg_ids = Vec::with_capacity(flat_args.len());
                for a in &flat_args {
                    arg_ids.push(self.lookup(a)?);
                }
                self.intern_map.get(&ENode::App(f_id, arg_ids)).copied()
            }
            _ => self.lookup_atom(&norm),
        }
    }

    fn lookup_atom(&self, t: &ITerm) -> Option<NodeId> {
        let idx = self.atoms.iter().position(|existing| existing == t)?;
        self.intern_map.get(&ENode::Atom(idx)).copied()
    }

    /// Rewrite an `ITerm` to e-graph canonical representatives for linear
    /// arithmetic while preserving linear `Bin` structure (`+`, `-`, `const * x`).
    /// Appends every hypothesis index justifying the rewrites to `used`.
    #[crate::grows_stack]
    fn rewrite_term_for_la(&self, t: &ITerm, used: &mut Vec<HypId>) -> ITerm {
        let norm = t.normalize();
        match &norm {
            ITerm::Bin(op, a, b) => {
                let keep_linear = match op {
                    IdxOp::Add | IdxOp::Sub => true,
                    IdxOp::Mul => {
                        let la = self.lookup(a).and_then(|id| self.class_const(self.find(id)));
                        let lb = self.lookup(b).and_then(|id| self.class_const(self.find(id)));
                        la.is_some() || lb.is_some()
                    }
                };
                if keep_linear {
                    let ra = self.rewrite_term_for_la(a, used);
                    let rb = self.rewrite_term_for_la(b, used);
                    return ITerm::Bin(*op, Box::new(ra), Box::new(rb)).normalize();
                }
                self.rewrite_opaque_node(&norm, used)
            }
            _ => self.rewrite_opaque_node(&norm, used),
        }
    }

    fn rewrite_opaque_node(&self, t: &ITerm, used: &mut Vec<HypId>) -> ITerm {
        let Some(id) = self.lookup(t) else {
            return t.clone();
        };
        let rep = self.find(id);
        if rep != id {
            self.explain(id, rep, used);
        }
        self.node_terms[rep].clone()
    }

    #[crate::grows_stack]
    fn rewrite_prop_for_la(&self, p: &PTerm, used: &mut Vec<HypId>) -> PTerm {
        match p {
            PTerm::Cmp(op, a, b) => PTerm::Cmp(
                *op,
                Box::new(self.rewrite_term_for_la(a, used)),
                Box::new(self.rewrite_term_for_la(b, used)),
            ),
            PTerm::Eq(a, b) => PTerm::Cmp(
                IdxCmp::Eq,
                Box::new(self.rewrite_term_for_la(a, used)),
                Box::new(self.rewrite_term_for_la(b, used)),
            ),
            PTerm::Not(q) => PTerm::Not(Box::new(self.rewrite_prop_for_la(q, used))),
            PTerm::And(a, b) => PTerm::And(
                Box::new(self.rewrite_prop_for_la(a, used)),
                Box::new(self.rewrite_prop_for_la(b, used)),
            ),
            PTerm::Or(a, b) => PTerm::Or(
                Box::new(self.rewrite_prop_for_la(a, used)),
                Box::new(self.rewrite_prop_for_la(b, used)),
            ),
            PTerm::Pred(pf, a) => {
                PTerm::Pred(*pf, Box::new(self.rewrite_term_for_la(a, used)))
            }
            other => other.clone(),
        }
    }

    /// Check if two propositions are congruent modulo the E-graph, collecting
    /// the exact explanations for operand equivalences.
    #[crate::grows_stack]
    fn props_congruent(&self, a: &PTerm, b: &PTerm, used: &mut Vec<HypId>) -> bool {
        if a == b {
            return true;
        }
        match (a, b) {
            (PTerm::Lit(x), PTerm::Lit(y)) => x == y,
            (PTerm::Var(x), PTerm::Var(y)) => x == y,
            (PTerm::Eq(l1, r1), PTerm::Eq(l2, r2))
            | (PTerm::Eq(l1, r1), PTerm::Cmp(IdxCmp::Eq, l2, r2))
            | (PTerm::Cmp(IdxCmp::Eq, l1, r1), PTerm::Eq(l2, r2))
            | (PTerm::Cmp(IdxCmp::Eq, l1, r1), PTerm::Cmp(IdxCmp::Eq, l2, r2)) => {
                self.pair_equiv_sym(l1, r1, l2, r2, used)
            }
            (PTerm::Bisim(t1, l1, r1), PTerm::Bisim(t2, l2, r2)) if t1 == t2 => {
                self.pair_equiv(l1, r1, l2, r2, used)
            }
            (PTerm::Cmp(IdxCmp::Ne, l1, r1), PTerm::Cmp(IdxCmp::Ne, l2, r2)) => {
                self.pair_equiv_sym(l1, r1, l2, r2, used)
            }
            (PTerm::Cmp(op1, l1, r1), PTerm::Cmp(op2, l2, r2)) => {
                if op1 == op2 {
                    self.pair_equiv(l1, r1, l2, r2, used)
                } else if flip_cmp_args(*op1) == *op2 {
                    self.pair_equiv(l1, r1, r2, l2, used)
                } else {
                    false
                }
            }
            (PTerm::Pred(p1, a1), PTerm::Pred(p2, a2)) if p1 == p2 => {
                self.terms_equiv(a1, a2, used)
            }
            (PTerm::Not(x), PTerm::Not(y)) => self.props_congruent(x, y, used),
            (PTerm::And(a1, b1), PTerm::And(a2, b2))
            | (PTerm::Or(a1, b1), PTerm::Or(a2, b2)) => {
                let mut tmp = Vec::new();
                if self.props_congruent(a1, a2, &mut tmp) && self.props_congruent(b1, b2, &mut tmp) {
                    for h in tmp {
                        push_hyp(used, h);
                    }
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    fn terms_equiv(&self, a: &ITerm, b: &ITerm, used: &mut Vec<HypId>) -> bool {
        if a.normalize() == b.normalize() {
            return true;
        }
        let (Some(ia), Some(ib)) = (self.lookup(a), self.lookup(b)) else {
            return false;
        };
        if self.find(ia) == self.find(ib) {
            self.explain(ia, ib, used);
            true
        } else {
            false
        }
    }

    fn pair_equiv(
        &self,
        l1: &ITerm,
        r1: &ITerm,
        l2: &ITerm,
        r2: &ITerm,
        used: &mut Vec<HypId>,
    ) -> bool {
        let mut tmp = Vec::new();
        if self.terms_equiv(l1, l2, &mut tmp) && self.terms_equiv(r1, r2, &mut tmp) {
            for h in tmp {
                push_hyp(used, h);
            }
            true
        } else {
            false
        }
    }

    fn pair_equiv_sym(
        &self,
        l1: &ITerm,
        r1: &ITerm,
        l2: &ITerm,
        r2: &ITerm,
        used: &mut Vec<HypId>,
    ) -> bool {
        self.pair_equiv(l1, r1, l2, r2, used) || self.pair_equiv(l1, r1, r2, l2, used)
    }
}

fn push_hyp(out: &mut Vec<HypId>, h: HypId) {
    if h != SENTINEL_HYP && !out.contains(&h) {
        out.push(h);
    }
}

fn merge_hyps(dst: &mut Vec<HypId>, src: &[HypId]) {
    for &h in src {
        push_hyp(dst, h);
    }
}

fn neg_cmp(op: IdxCmp) -> IdxCmp {
    match op {
        IdxCmp::Lt => IdxCmp::Ge,
        IdxCmp::Le => IdxCmp::Gt,
        IdxCmp::Gt => IdxCmp::Le,
        IdxCmp::Ge => IdxCmp::Lt,
        IdxCmp::Eq => IdxCmp::Ne,
        IdxCmp::Ne => IdxCmp::Eq,
    }
}

fn flip_cmp_args(op: IdxCmp) -> IdxCmp {
    match op {
        IdxCmp::Lt => IdxCmp::Gt,
        IdxCmp::Le => IdxCmp::Ge,
        IdxCmp::Gt => IdxCmp::Lt,
        IdxCmp::Ge => IdxCmp::Le,
        IdxCmp::Eq => IdxCmp::Eq,
        IdxCmp::Ne => IdxCmp::Ne,
    }
}

/// Normalize propositional negations (De Morgan, double negation, comparison
/// negation) into a clean NNF-like form.
#[crate::grows_stack]
fn normalize_prop(p: &PTerm) -> PTerm {
    match p {
        PTerm::Not(inner) => match inner.as_ref() {
            PTerm::Lit(b) => PTerm::Lit(!b),
            PTerm::Not(x) => normalize_prop(x),
            PTerm::Cmp(op, a, b) => PTerm::Cmp(neg_cmp(*op), a.clone(), b.clone()),
            PTerm::Eq(a, b) => PTerm::Cmp(IdxCmp::Ne, a.clone(), b.clone()),
            PTerm::And(a, b) => PTerm::Or(
                Box::new(normalize_prop(&PTerm::Not(a.clone()))),
                Box::new(normalize_prop(&PTerm::Not(b.clone()))),
            ),
            PTerm::Or(a, b) => PTerm::And(
                Box::new(normalize_prop(&PTerm::Not(a.clone()))),
                Box::new(normalize_prop(&PTerm::Not(b.clone()))),
            ),
            other => PTerm::Not(Box::new(normalize_prop(other))),
        },
        PTerm::And(a, b) => PTerm::And(Box::new(normalize_prop(a)), Box::new(normalize_prop(b))),
        PTerm::Or(a, b) => PTerm::Or(Box::new(normalize_prop(a)), Box::new(normalize_prop(b))),
        other => other.clone(),
    }
}

#[derive(crate::StackClone, Debug)]
struct Fact {
    hyp: HypId,
    extra_deps: Vec<HypId>,
    prop: PTerm,
}

fn push_fact_deps(out: &mut Vec<HypId>, f: &Fact) {
    push_hyp(out, f.hyp);
    merge_hyps(out, &f.extra_deps);
}

fn fact_just(f: &Fact) -> Just {
    if f.extra_deps.is_empty() {
        Just::Hyp(f.hyp)
    } else {
        let mut d = Vec::with_capacity(1 + f.extra_deps.len());
        push_fact_deps(&mut d, f);
        Just::Linear(d)
    }
}

fn flatten_fact(hyp: HypId, prop: &PTerm, out: &mut Vec<Fact>) {
    flatten_fact_with_deps(hyp, &[], prop, out);
}

#[crate::grows_stack]
fn flatten_fact_with_deps(hyp: HypId, extra_deps: &[HypId], prop: &PTerm, out: &mut Vec<Fact>) {
    let norm = normalize_prop(prop);
    match &norm {
        PTerm::Lit(true) => {}
        PTerm::And(a, b) => {
            flatten_fact_with_deps(hyp, extra_deps, a, out);
            flatten_fact_with_deps(hyp, extra_deps, b, out);
        }
        PTerm::Pred(PredFn::NonZero, a) => {
            out.push(Fact { hyp, extra_deps: extra_deps.to_vec(), prop: norm.clone() });
            out.push(Fact {
                hyp,
                extra_deps: extra_deps.to_vec(),
                prop: PTerm::Cmp(IdxCmp::Ne, a.clone(), Box::new(ITerm::Num("0".into()))),
            });
        }
        PTerm::Not(inner) => {
            if let PTerm::Pred(PredFn::NonZero, a) = inner.as_ref() {
                out.push(Fact { hyp, extra_deps: extra_deps.to_vec(), prop: norm.clone() });
                out.push(Fact {
                    hyp,
                    extra_deps: extra_deps.to_vec(),
                    prop: PTerm::Cmp(IdxCmp::Eq, a.clone(), Box::new(ITerm::Num("0".into()))),
                });
            } else {
                out.push(Fact { hyp, extra_deps: extra_deps.to_vec(), prop: norm });
            }
        }
        _ => out.push(Fact { hyp, extra_deps: extra_deps.to_vec(), prop: norm }),
    }
}

#[crate::grows_stack]
fn intern_prop_terms(eg: &mut EGraph, p: &PTerm) {
    match p {
        PTerm::Cmp(_, a, b) | PTerm::Eq(a, b) | PTerm::Bisim(_, a, b) => {
            eg.intern(a);
            eg.intern(b);
        }
        PTerm::Pred(PredFn::NonZero, a) => {
            eg.intern(a);
            eg.intern_const(0);
        }
        PTerm::Pred(_, a) => {
            eg.intern(a);
        }
        PTerm::Not(q) => intern_prop_terms(eg, q),
        PTerm::And(a, b) | PTerm::Or(a, b) | PTerm::Iff(a, b) => {
            intern_prop_terms(eg, a);
            intern_prop_terms(eg, b);
        }
        PTerm::Implies(..) => {}
        PTerm::Exists(_, _, body) => intern_prop_terms(eg, body),
        PTerm::Forall(..) => {}
        PTerm::App(_, args) => {
            for a in args {
                eg.intern(a);
            }
        }
        PTerm::Lit(_) | PTerm::Var(_) | PTerm::MVar(_) => {}
    }
}

/// Simple affine decomposition of an `ITerm`: `const_val + sum(coeff * term)`.
#[derive(Clone, Debug)]
struct Affine {
    terms: Vec<(ITerm, i128)>,
    constant: i128,
}

impl Affine {
    fn add_term(&mut self, key: ITerm, coeff: i128) {
        if coeff == 0 {
            return;
        }
        if let Some(pos) = self.terms.iter().position(|(k, _)| k == &key) {
            self.terms[pos].1 = self.terms[pos].1.saturating_add(coeff);
            if self.terms[pos].1 == 0 {
                self.terms.remove(pos);
            }
        } else {
            self.terms.push((key, coeff));
        }
    }

    fn scale(&self, factor: i128) -> Self {
        if factor == 0 {
            return Affine { terms: Vec::new(), constant: 0 };
        }
        Affine {
            terms: self
                .terms
                .iter()
                .filter_map(|(k, c)| {
                    let nc = c.checked_mul(factor)?;
                    (nc != 0).then(|| (k.clone(), nc))
                })
                .collect(),
            constant: self.constant.saturating_mul(factor),
        }
    }

    fn add(&self, other: &Self) -> Self {
        let mut out = self.clone();
        out.constant = out.constant.saturating_add(other.constant);
        for (k, c) in &other.terms {
            out.add_term(k.clone(), *c);
        }
        out
    }

    #[crate::grows_stack]
    fn of_term(t: &ITerm) -> Self {
        let norm = t.normalize();
        match &norm {
            ITerm::Num(s) => {
                if let Ok(n) = s.as_str().parse::<i128>() {
                    return Affine { terms: Vec::new(), constant: n };
                }
                Affine { terms: vec![(norm, 1)], constant: 0 }
            }
            ITerm::Bin(IdxOp::Add, a, b) => Self::of_term(a).add(&Self::of_term(b)),
            ITerm::Bin(IdxOp::Sub, a, b) => Self::of_term(a).add(&Self::of_term(b).scale(-1)),
            ITerm::Bin(IdxOp::Mul, a, b) => {
                let fa = Self::of_term(a);
                let fb = Self::of_term(b);
                if fa.terms.is_empty() {
                    fb.scale(fa.constant)
                } else if fb.terms.is_empty() {
                    fa.scale(fb.constant)
                } else {
                    Affine { terms: vec![(norm, 1)], constant: 0 }
                }
            }
            _ => Affine { terms: vec![(norm, 1)], constant: 0 },
        }
    }
}

/// Assert an equality `a == b` (justified by `just`) into `eg`, plus affine-derived
/// atomic equalities such as `x + 1 == y + 1 => x == y` and `x + 2 == 5 => x == 3`.
fn assert_equality_deps(eg: &mut EGraph, just: Just, a: &ITerm, b: &ITerm) {
    let ia = eg.intern(a);
    let ib = eg.intern(b);
    eg.merge(ia, ib, just.clone());

    let diff = Affine::of_term(a).add(&Affine::of_term(b).scale(-1));
    match diff.terms.as_slice() {
        [] => {
            if diff.constant != 0 {
                let n0 = eg.intern_const(0);
                let nc = eg.intern_const(diff.constant);
                eg.merge(n0, nc, just);
            }
        }
        [(t, c)] => {
            if *c != 0 && (-diff.constant) % *c == 0 {
                let val = (-diff.constant) / *c;
                let it = eg.intern(t);
                let iv = eg.intern_const(val);
                eg.merge(it, iv, just);
            }
        }
        [(t1, c1), (t2, c2)] => {
            if diff.constant == 0 && *c1 != 0 && *c1 == -*c2 {
                let i1 = eg.intern(t1);
                let i2 = eg.intern(t2);
                eg.merge(i1, i2, just);
            }
        }
        _ => {}
    }
}

fn eval_cmp_i128(op: IdxCmp, a: i128, b: i128) -> bool {
    match op {
        IdxCmp::Lt => a < b,
        IdxCmp::Le => a <= b,
        IdxCmp::Gt => a > b,
        IdxCmp::Ge => a >= b,
        IdxCmp::Eq => a == b,
        IdxCmp::Ne => a != b,
    }
}

fn check_cc_contradiction(eg: &EGraph, facts: &[Fact]) -> Option<Vec<HypId>> {
    // 1. Direct `False` hypothesis.
    for f in facts {
        if matches!(f.prop, PTerm::Lit(false)) {
            let mut used = Vec::new();
            push_fact_deps(&mut used, f);
            return Some(used);
        }
    }
    // 2. Distinct constants or constructors in the same e-class.
    if let Some(used) = eg.find_const_contradiction() {
        return Some(used);
    }
    // 3. Disequality hypothesis whose two sides are now equivalent, or
    //    comparison whose both sides evaluate to contradictory constants.
    for f in facts {
        if let PTerm::Cmp(op, a, b) = &f.prop {
            if let (Some(ia), Some(ib)) = (eg.lookup(a), eg.lookup(b)) {
                let ra = eg.find(ia);
                let rb = eg.find(ib);
                if *op == IdxCmp::Ne && ra == rb {
                    let mut used = Vec::new();
                    push_fact_deps(&mut used, f);
                    eg.explain(ia, ib, &mut used);
                    return Some(used);
                }
                if let (Some((ca, na)), Some((cb, nb))) = (eg.class_const(ra), eg.class_const(rb)) {
                    if !eval_cmp_i128(*op, ca, cb) {
                        let mut used = Vec::new();
                        push_fact_deps(&mut used, f);
                        eg.explain(ia, na, &mut used);
                        eg.explain(ib, nb, &mut used);
                        return Some(used);
                    }
                }
            }
        }
    }
    // 4. Complementary propositions `p` and `Not q` congruent under the E-graph.
    for (i, f1) in facts.iter().enumerate() {
        if let PTerm::Not(inner) = &f1.prop {
            for (j, f2) in facts.iter().enumerate() {
                if i == j {
                    continue;
                }
                let mut used = Vec::new();
                if eg.props_congruent(inner, &f2.prop, &mut used) {
                    push_fact_deps(&mut used, f1);
                    push_fact_deps(&mut used, f2);
                    return Some(used);
                }
            }
        }
    }
    None
}

#[crate::grows_stack]
fn check_cc_goal(
    eg: &EGraph,
    facts: &[Fact],
    goal: &PTerm,
    sorts: &Sorts,
    eval_app: &dyn Fn(&ITerm) -> Option<ITerm>,
) -> Option<Vec<HypId>> {
    match goal {
        PTerm::Lit(true) => return Some(Vec::new()),
        PTerm::Eq(a, b) | PTerm::Cmp(IdxCmp::Eq, a, b) => {
            if a.normalize() == b.normalize() {
                return Some(Vec::new());
            }
            if let (Some(ia), Some(ib)) = (eg.lookup(a), eg.lookup(b)) {
                if eg.find(ia) == eg.find(ib) {
                    let mut used = Vec::new();
                    eg.explain(ia, ib, &mut used);
                    return Some(used);
                }
            }
        }
        PTerm::Cmp(IdxCmp::Ne, a, b) => {
            if let (Some(ia), Some(ib)) = (eg.lookup(a), eg.lookup(b)) {
                let ra = eg.find(ia);
                let rb = eg.find(ib);
                // Distinct constants in the two e-classes.
                if let (Some((ca, na)), Some((cb, nb))) = (eg.class_const(ra), eg.class_const(rb)) {
                    if ca != cb {
                        let mut used = Vec::new();
                        eg.explain(ia, na, &mut used);
                        eg.explain(ib, nb, &mut used);
                        return Some(used);
                    }
                }
                // Refutation: assume `a == b` with sentinel, propagate CC, check contradiction.
                if ra != rb {
                    let mut trial = eg.clone();
                    trial.merge(ia, ib, Just::Hyp(SENTINEL_HYP));
                    trial.propagate(eval_app, facts, sorts);
                    if let Some(used) = check_cc_contradiction(&trial, facts) {
                        return Some(used);
                    }
                }
            }
        }
        PTerm::Cmp(op, a, b) => {
            if let (Some(ia), Some(ib)) = (eg.lookup(a), eg.lookup(b)) {
                let ra = eg.find(ia);
                let rb = eg.find(ib);
                if let (Some((ca, na)), Some((cb, nb))) = (eg.class_const(ra), eg.class_const(rb)) {
                    if eval_cmp_i128(*op, ca, cb) {
                        let mut used = Vec::new();
                        eg.explain(ia, na, &mut used);
                        eg.explain(ib, nb, &mut used);
                        return Some(used);
                    }
                }
                if matches!(op, IdxCmp::Le | IdxCmp::Ge) && ra == rb {
                    let mut used = Vec::new();
                    eg.explain(ia, ib, &mut used);
                    return Some(used);
                }
            }
        }
        PTerm::Pred(PredFn::NonZero, a) => {
            let zero = ITerm::Num("0".into());
            let ne_goal = PTerm::Cmp(IdxCmp::Ne, a.clone(), Box::new(zero));
            if let Some(used) = check_cc_goal(eg, facts, &ne_goal, sorts, eval_app) {
                return Some(used);
            }
        }
        PTerm::And(a, b) => {
            if let Some(mut u1) = check_cc_goal(eg, facts, a, sorts, eval_app) {
                if let Some(u2) = check_cc_goal(eg, facts, b, sorts, eval_app) {
                    merge_hyps(&mut u1, &u2);
                    return Some(u1);
                }
            }
        }
        _ => {}
    }

    // Check if any hypothesis is congruent to the goal under the E-graph.
    for f in facts {
        let mut used = Vec::new();
        if eg.props_congruent(&f.prop, goal, &mut used) {
            push_fact_deps(&mut used, f);
            return Some(used);
        }
    }
    None
}

#[inline(always)]
fn grind_mix64(mut x: u64) -> u64 {
    x = x.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^ (x >> 31)
}

#[inline(always)]
fn grind_hash_combine(h: u64, v: u64) -> u64 {
    grind_mix64(h ^ v.wrapping_add(0x9E37_79B9_7F4A_7C15))
}

#[inline]
fn grind_hash_bytes(h: u64, bytes: &[u8]) -> u64 {
    let mut acc = grind_hash_combine(h, bytes.len() as u64);
    for &b in bytes {
        acc = acc.wrapping_mul(0x100_0000_01B3) ^ (b as u64);
    }
    grind_mix64(acc)
}

#[crate::grows_stack]
fn grind_hash_iterm(t: &ITerm) -> u64 {
    match t {
        ITerm::Var(s) => grind_hash_bytes(0x5641_5201, s.as_str().as_bytes()),
        ITerm::LocalValue(id) => grind_hash_combine(0x4C4F_4302, id.0 as u64),
        ITerm::Evidence(ev) => match ev {
            crate::types::IndexEvidence::Parameter(s) => grind_hash_bytes(0x4556_5003, s.as_bytes()),
            crate::types::IndexEvidence::Local(n) => grind_hash_combine(0x4556_4C04, *n as u64),
        },
        ITerm::Num(s) => grind_hash_bytes(0x4E55_4D05, s.as_str().as_bytes()),
        ITerm::Fn(s) => grind_hash_bytes(0x464E_0006, s.as_str().as_bytes()),
        ITerm::Bin(op, a, b) => {
            let tag = match op {
                IdxOp::Add => 0u64,
                IdxOp::Sub => 1,
                IdxOp::Mul => 2,
            };
            let h = grind_hash_combine(0x4249_4E07 ^ tag, grind_hash_iterm(a));
            grind_hash_combine(h, grind_hash_iterm(b))
        }
        ITerm::App(f, args) => {
            let mut h = grind_hash_combine(0x4150_5008, grind_hash_iterm(f));
            h = grind_hash_combine(h, args.len() as u64);
            for a in args {
                h = grind_hash_combine(h, grind_hash_iterm(a));
            }
            h
        }
        ITerm::Lam(v, body) => {
            let h = grind_hash_bytes(0x4C41_4D09, v.as_str().as_bytes());
            grind_hash_combine(h, grind_hash_iterm(body))
        }
        ITerm::Inst(call) => {
            let mut h = match &call.head {
                crate::types::IndexHead::Function(s) => grind_hash_bytes(0x494E_530A, s.as_bytes()),
                crate::types::IndexHead::Dictionary(s) => grind_hash_bytes(0x494E_440A, s.as_bytes()),
                crate::types::IndexHead::Marker => 0x494E_4D0A,
                crate::types::IndexHead::DeclarationPending(id) => grind_hash_combine(0x494E_500A, *id as u64),
            };
            h = grind_hash_combine(h, call.arguments.len() as u64);
            for d in &call.dictionaries {
                h = grind_hash_combine(h, grind_hash_iterm(d));
            }
            h
        }
        ITerm::TyFamily(fam, args) => {
            let h = grind_hash_bytes(0x5459_460B, fam.as_str().as_bytes());
            grind_hash_combine(h, args.len() as u64)
        }
        ITerm::MVar(m) => grind_hash_combine(0x4D56_410C, *m as u64),
        ITerm::Proj(base, field) => {
            let h = grind_hash_bytes(0x5052_4F0D, field.as_str().as_bytes());
            grind_hash_combine(h, grind_hash_iterm(base))
        }
        ITerm::Force(inner) => grind_hash_combine(0x464F_520E, grind_hash_iterm(inner)),
        ITerm::Delay(inner) => grind_hash_combine(0x4445_4C0F, grind_hash_iterm(inner)),
        ITerm::Codata(name, fields) => {
            let mut h = grind_hash_bytes(0x434F_4410, name.as_str().as_bytes());
            h = grind_hash_combine(h, fields.len() as u64);
            for (k, v) in fields {
                h = grind_hash_bytes(h, k.as_str().as_bytes());
                h = grind_hash_combine(h, grind_hash_iterm(v));
            }
            h
        }
    }
}

#[crate::grows_stack]
fn grind_hash_pterm(p: &PTerm) -> u64 {
    match p {
        PTerm::Lit(b) => grind_hash_combine(0x504C_4901, u64::from(*b)),
        PTerm::Cmp(op, a, b) => {
            let tag = match op {
                IdxCmp::Le => 0u64,
                IdxCmp::Lt => 1,
                IdxCmp::Ge => 2,
                IdxCmp::Gt => 3,
                IdxCmp::Eq => 4,
                IdxCmp::Ne => 5,
            };
            let h = grind_hash_combine(0x5043_4D02 ^ tag, grind_hash_iterm(a));
            grind_hash_combine(h, grind_hash_iterm(b))
        }
        PTerm::Eq(a, b) => {
            let h = grind_hash_combine(0x5045_5103, grind_hash_iterm(a));
            grind_hash_combine(h, grind_hash_iterm(b))
        }
        PTerm::Bisim(_, a, b) => {
            let h = grind_hash_combine(0x5042_4908, grind_hash_iterm(a));
            grind_hash_combine(h, grind_hash_iterm(b))
        }
        PTerm::Not(q) => grind_hash_combine(0x504E_4F04, grind_hash_pterm(q)),
        PTerm::And(a, b) => {
            let h = grind_hash_combine(0x5041_4E05, grind_hash_pterm(a));
            grind_hash_combine(h, grind_hash_pterm(b))
        }
        PTerm::Implies(a, b) => {
            let h = grind_hash_combine(0x5049_4D09, grind_hash_pterm(a));
            grind_hash_combine(h, grind_hash_pterm(b))
        }
        PTerm::Iff(a, b) => {
            let h = grind_hash_combine(0x5049_460A, grind_hash_pterm(a));
            grind_hash_combine(h, grind_hash_pterm(b))
        }
        PTerm::Forall(x, _, body) => {
            let h = grind_hash_bytes(0x5046_410B, x.as_bytes());
            grind_hash_combine(h, grind_hash_pterm(body))
        }
        PTerm::Exists(x, _, body) => {
            let h = grind_hash_bytes(0x5045_580C, x.as_bytes());
            grind_hash_combine(h, grind_hash_pterm(body))
        }
        PTerm::App(name, args) => {
            let mut h = grind_hash_bytes(0x5041_500D, name.as_bytes());
            for a in args {
                h = grind_hash_combine(h, grind_hash_iterm(a));
            }
            h
        }
        PTerm::Or(a, b) => {
            let h = grind_hash_combine(0x504F_5206, grind_hash_pterm(a));
            grind_hash_combine(h, grind_hash_pterm(b))
        }
        PTerm::Pred(pf, a) => {
            let tag = match pf {
                PredFn::NotNull => 0u64,
                PredFn::NonZero => 1,
                PredFn::Ascii => 2,
                PredFn::Ordered => 3,
                PredFn::NotNaN => 4,
                PredFn::Finite => 5,
                PredFn::Positive => 6,
                PredFn::NonNegative => 7,
            };
            grind_hash_combine(0x5050_5207 ^ tag, grind_hash_iterm(a))
        }
        PTerm::Var(v) => grind_hash_bytes(0x5056_4108, v.as_bytes()),
        PTerm::MVar(m) => grind_hash_combine(0x504D_5609, *m as u64),
    }
}

/// Hybrid small-buffer + intrusive hash-chain index for `PTerm` deduplication
/// with zero heap allocation for `<= 16` hypotheses.
struct PTermIndex {
    inline_hashes: [u64; 16],
    head: Option<HashMap<u64, usize>>,
    next: Vec<Option<usize>>,
}

impl PTermIndex {
    #[inline]
    #[crate::grows_stack]
    fn new(_cap: usize) -> Self {
        Self {
            inline_hashes: [0; 16],
            head: None,
            next: Vec::new(),
        }
    }

    fn insert_unique(&mut self, p: PTerm, hyps: &mut Vec<PTerm>) -> Option<usize> {
        let h = grind_hash_pterm(&p);
        if self.head.is_none() {
            let n = hyps.len();
            if n < 16 {
                for i in 0..n {
                    if self.inline_hashes[i] == h && hyps[i] == p {
                        return None;
                    }
                }
                self.inline_hashes[n] = h;
                hyps.push(p);
                return Some(n);
            }
            let mut head = HashMap::with_capacity(32);
            let mut next = Vec::with_capacity(32);
            for i in 0..16 {
                let prev = head.insert(self.inline_hashes[i], i);
                next.push(prev);
            }
            self.head = Some(head);
            self.next = next;
        }
        let head = self.head.as_mut().unwrap();
        let mut cur = head.get(&h).copied();
        while let Some(idx) = cur {
            if hyps[idx] == p {
                return None;
            }
            cur = self.next[idx];
        }
        let idx = hyps.len();
        hyps.push(p);
        let prev = head.insert(h, idx);
        self.next.push(prev);
        Some(idx)
    }
}

/// Hybrid small-buffer + intrusive hash-chain index for `ITerm` deduplication
/// with zero heap allocation for `<= 16` variables.
#[derive(Clone, Debug)]
struct ITermIndex {
    inline_hashes: [u64; 16],
    head: Option<HashMap<u64, usize>>,
    next: Vec<Option<usize>>,
}

impl ITermIndex {
    #[inline]
    #[crate::grows_stack]
    fn new(_cap: usize) -> Self {
        Self {
            inline_hashes: [0; 16],
            head: None,
            next: Vec::new(),
        }
    }

    fn get_or_insert(&mut self, t: &ITerm, vars: &mut Vec<ITerm>) -> usize {
        let h = grind_hash_iterm(t);
        if self.head.is_none() {
            let n = vars.len();
            if n < 16 {
                for i in 0..n {
                    if self.inline_hashes[i] == h && &vars[i] == t {
                        return i;
                    }
                }
                self.inline_hashes[n] = h;
                vars.push(t.clone());
                return n;
            }
            let mut head = HashMap::with_capacity(32);
            let mut next = Vec::with_capacity(32);
            for i in 0..16 {
                let prev = head.insert(self.inline_hashes[i], i);
                next.push(prev);
            }
            self.head = Some(head);
            self.next = next;
        }
        let head = self.head.as_mut().unwrap();
        let mut cur = head.get(&h).copied();
        while let Some(idx) = cur {
            if &vars[idx] == t {
                return idx;
            }
            cur = self.next[idx];
        }
        let idx = vars.len();
        vars.push(t.clone());
        let prev = head.insert(h, idx);
        self.next.push(prev);
        idx
    }

    fn find(&self, t: &ITerm, vars: &[ITerm]) -> Option<usize> {
        let h = grind_hash_iterm(t);
        let Some(ref head) = self.head else {
            let n = vars.len();
            for i in 0..n {
                if self.inline_hashes[i] == h && &vars[i] == t {
                    return Some(i);
                }
            }
            return None;
        };
        let mut cur = head.get(&h).copied();
        while let Some(idx) = cur {
            if &vars[idx] == t {
                return Some(idx);
            }
            cur = self.next[idx];
        }
        None
    }
}

/// Build rewritten linear arithmetic hypotheses and their exact provenance.
fn build_la_context(
    eg: &EGraph,
    facts: &[Fact],
    sorts: &Sorts,
) -> (Vec<PTerm>, Vec<Vec<HypId>>) {
    let mut hyps: Vec<PTerm> = Vec::with_capacity(facts.len());
    let mut deps: Vec<Vec<HypId>> = Vec::with_capacity(facts.len());
    let mut hyp_idx = PTermIndex::new(facts.len().max(16));

    // 1. Rewrite every hypothesis fact to canonical E-graph representatives.
    for f in facts {
        if matches!(f.prop, PTerm::Forall(..) | PTerm::Implies(..)) {
            continue;
        }
        let mut used = Vec::new();
        push_fact_deps(&mut used, f);
        let rewritten = eg.rewrite_prop_for_la(&f.prop, &mut used);
        if hyp_idx.insert_unique(rewritten, &mut hyps).is_some() {
            deps.push(used);
        }
    }

    // 2. Bridge equalities for `Bin` nodes whose LA-rewritten form differs from
    //    their canonical representative's LA-rewritten form (e.g. `k == f b + 1`,
    //    `a + b == 5`, or `a * b + a * c == a * (b + c)`).
    for pb in &eg.bin_nodes {
        let id = pb.id as usize;
        let rep = eg.find(id);
        if rep != id {
            let mut used = Vec::new();
            eg.explain(id, rep, &mut used);
            let lhs = eg.rewrite_term_for_la(&eg.node_terms[id], &mut used);
            let rhs = eg.rewrite_term_for_la(&eg.node_terms[rep], &mut used);
            if lhs.normalize() != rhs.normalize() {
                let diff = Affine::of_term(&lhs).add(&Affine::of_term(&rhs).scale(-1));
                if !diff.terms.is_empty() || diff.constant != 0 {
                    let eq = PTerm::Cmp(IdxCmp::Eq, Box::new(lhs), Box::new(rhs));
                    if hyp_idx.insert_unique(eq, &mut hyps).is_some() {
                        deps.push(used);
                    }
                }
            }
        }
    }

    // 3. Preserve sort-domain bounds when a sorted term is rewritten to a
    // differently sorted canonical representative (e.g. `Nat` merged with `Int`).
    for (id, term) in eg.node_terms.iter().enumerate() {
        let rep = eg.find(id);
        if rep == id {
            continue;
        }
        let Some(sort) = sorts.term(term) else { continue };
        let rep_term = &eg.node_terms[rep];
        if sorts.term(rep_term) == Some(sort) {
            continue;
        }
        let mut used = Vec::new();
        eg.explain(id, rep, &mut used);
        match sort {
            IntSort::Nat | IntSort::WideUnsigned => {
                let bound = PTerm::Cmp(
                    IdxCmp::Ge,
                    Box::new(rep_term.clone()),
                    Box::new(ITerm::Num("0".into())),
                );
                if hyp_idx.insert_unique(bound, &mut hyps).is_some() {
                    deps.push(used);
                }
            }
            IntSort::Bounded(lo, hi) => {
                let b1 = PTerm::Cmp(
                    IdxCmp::Ge,
                    Box::new(rep_term.clone()),
                    Box::new(ITerm::Num(lo.to_string().into())),
                );
                let b2 = PTerm::Cmp(
                    IdxCmp::Le,
                    Box::new(rep_term.clone()),
                    Box::new(ITerm::Num(hi.to_string().into())),
                );
                if hyp_idx.insert_unique(b1, &mut hyps).is_some() {
                    deps.push(used.clone());
                }
                if hyp_idx.insert_unique(b2, &mut hyps).is_some() {
                    deps.push(used);
                }
            }
            IntSort::Int | IntSort::WideSigned => {}
        }
    }

    // 4. E-graph-triggered product monotonicity lemmas for 2D/strided bounds.
    emit_product_monotonicity_lemmas(eg, facts, sorts, &mut hyps, &mut deps, &mut hyp_idx);

    (hyps, deps)
}

fn extract_term_offset(eg: &EGraph, t: &ITerm) -> Option<(NodeId, i128)> {
    if let ITerm::Bin(op, lhs, rhs) = t {
        match op {
            IdxOp::Add => {
                if let ITerm::Num(s) = rhs.as_ref() {
                    if let (Some(id), Ok(k)) = (eg.lookup(lhs), s.parse::<i128>()) {
                        return Some((id, k));
                    }
                }
                if let ITerm::Num(s) = lhs.as_ref() {
                    if let (Some(id), Ok(k)) = (eg.lookup(rhs), s.parse::<i128>()) {
                        return Some((id, k));
                    }
                }
            }
            IdxOp::Sub => {
                if let ITerm::Num(s) = rhs.as_ref() {
                    if let (Some(id), Ok(k)) = (eg.lookup(lhs), s.parse::<i128>()) {
                        return Some((id, -k));
                    }
                }
            }
            IdxOp::Mul => {}
        }
    }
    eg.lookup(t).map(|id| (id, 0))
}

#[crate::grows_stack]
fn peel_scalar_node(
    eg: &EGraph,
    id: NodeId,
    depth: u8,
    deps: &mut Vec<HypId>,
) -> (i128, NodeId) {
    if depth == 0 {
        return (1, id);
    }
    match eg.nodes[id] {
        ENode::Bin(IdxOp::Mul, x, y) => {
            let rx = eg.find(x);
            if let Some((k, nk)) = eg.class_const(rx) {
                if k != 0 {
                    let mut d = Vec::new();
                    eg.explain(x, nk, &mut d);
                    let (k2, base) = peel_scalar_node(eg, y, depth - 1, deps);
                    if let Some(prod) = k.checked_mul(k2) {
                        if prod.abs() <= 1024 {
                            merge_hyps(deps, &d);
                            return (prod, base);
                        }
                    }
                }
            }
            let ry = eg.find(y);
            if let Some((k, nk)) = eg.class_const(ry) {
                if k != 0 {
                    let mut d = Vec::new();
                    eg.explain(y, nk, &mut d);
                    let (k2, base) = peel_scalar_node(eg, x, depth - 1, deps);
                    if let Some(prod) = k.checked_mul(k2) {
                        if prod.abs() <= 1024 {
                            merge_hyps(deps, &d);
                            return (prod, base);
                        }
                    }
                }
            }
            (1, id)
        }
        ENode::Bin(IdxOp::Sub, x, y) => {
            let rx = eg.find(x);
            if let Some((0, nx)) = eg.class_const(rx) {
                let mut d = Vec::new();
                eg.explain(x, nx, &mut d);
                let (k2, base) = peel_scalar_node(eg, y, depth - 1, deps);
                if let Some(negk) = k2.checked_neg() {
                    merge_hyps(deps, &d);
                    return (negk, base);
                }
            }
            (1, id)
        }
        _ => (1, id),
    }
}

const SIGN_NONNEG: u8 = 1 << 0;
const SIGN_POS: u8 = 1 << 1;
const SIGN_NONPOS: u8 = 1 << 2;
const SIGN_NEG: u8 = 1 << 3;
const SIGN_NZ: u8 = 1 << 4;

fn emit_product_monotonicity_lemmas(
    eg: &EGraph,
    facts: &[Fact],
    sorts: &Sorts,
    hyps: &mut Vec<PTerm>,
    deps: &mut Vec<Vec<HypId>>,
    hyp_idx: &mut PTermIndex,
) {
    let mut muls: Vec<(NodeId, i128, NodeId, NodeId, NodeId, NodeId, Vec<HypId>)> = Vec::new();
    for pb in &eg.bin_nodes {
        if pb.op != 2 {
            continue;
        }
        let id = pb.id as usize;
        let a = pb.a as usize;
        let b = pb.b as usize;
        let ra = eg.find(a);
        let rb = eg.find(b);
        if eg.class_const(ra).is_none() && eg.class_const(rb).is_none() {
            let mut pdeps_opt: Option<Vec<HypId>> = None;
            let (ka, ba) = if matches!(eg.nodes[a], ENode::Bin(IdxOp::Mul | IdxOp::Sub, _, _)) {
                let mut d = Vec::new();
                let res = peel_scalar_node(eg, a, 4, &mut d);
                if !d.is_empty() {
                    pdeps_opt = Some(d);
                }
                res
            } else {
                (1, a)
            };
            let (kb, bb) = if matches!(eg.nodes[b], ENode::Bin(IdxOp::Mul | IdxOp::Sub, _, _)) {
                let mut d = Vec::new();
                let res = peel_scalar_node(eg, b, 4, &mut d);
                if !d.is_empty() {
                    let slot = pdeps_opt.get_or_insert_with(Vec::new);
                    merge_hyps(slot, &d);
                }
                res
            } else {
                (1, b)
            };
            if let Some(scale) = ka.checked_mul(kb) {
                if scale != 0 && scale.abs() <= 1024 {
                    muls.push((id, scale, ba, bb, eg.find(ba), eg.find(bb), pdeps_opt.unwrap_or_default()));
                }
            }
        }
    }
    if muls.is_empty() {
        return;
    }

    let n_nodes = eg.nodes.len();
    let mut sign_buf = [0u8; 64];
    let mut sign_vec: Vec<u8> = Vec::new();
    let mut signs: &mut [u8] = if n_nodes <= 64 {
        &mut sign_buf[..n_nodes]
    } else {
        sign_vec.resize(n_nodes, 0u8);
        sign_vec.as_mut_slice()
    };
    let mut nonneg_deps: Vec<(NodeId, Vec<HypId>)> = Vec::new();
    let mut pos_deps: Vec<(NodeId, Vec<HypId>)> = Vec::new();
    let mut nonpos_deps: Vec<(NodeId, Vec<HypId>)> = Vec::new();
    let mut neg_deps: Vec<(NodeId, Vec<HypId>)> = Vec::new();
    let mut nz_deps: Vec<(NodeId, Vec<HypId>)> = Vec::new();

    #[inline]
    fn record_sign(
        signs: &mut [u8],
        flag: u8,
        table: &mut Vec<(NodeId, Vec<HypId>)>,
        root: NodeId,
        d: Vec<HypId>,
    ) {
        if (signs[root] & flag) == 0 {
            signs[root] |= flag;
            if !d.is_empty() {
                table.push((root, d));
            }
        }
    }
    #[inline]
    fn find_dep(table: &[(NodeId, Vec<HypId>)], root: NodeId) -> &[HypId] {
        for (r, d) in table {
            if *r == root {
                return d.as_slice();
            }
        }
        &[]
    }

    for (id, node) in eg.nodes.iter().enumerate() {
        let root = eg.find(id);
        if let ENode::Const(c) = *node {
            let mut d = Vec::new();
            eg.explain(id, root, &mut d);
            if c != 0 {
                record_sign(&mut signs, SIGN_NZ, &mut nz_deps, root, d.clone());
            }
            if c >= 0 {
                if c >= 1 {
                    record_sign(&mut signs, SIGN_POS, &mut pos_deps, root, d.clone());
                }
                record_sign(&mut signs, SIGN_NONNEG, &mut nonneg_deps, root, d);
            } else {
                record_sign(&mut signs, SIGN_NEG, &mut neg_deps, root, d.clone());
                record_sign(&mut signs, SIGN_NONPOS, &mut nonpos_deps, root, d);
            }
        } else if let Some(sort) = sorts.term(&eg.node_terms[id]) {
            match sort {
                IntSort::Nat | IntSort::WideUnsigned => {
                    let mut d = Vec::new();
                    eg.explain(id, root, &mut d);
                    record_sign(&mut signs, SIGN_NONNEG, &mut nonneg_deps, root, d);
                }
                IntSort::Bounded(lo, hi) => {
                    let mut d = Vec::new();
                    eg.explain(id, root, &mut d);
                    if lo >= 0 {
                        if lo >= 1 {
                            record_sign(&mut signs, SIGN_POS, &mut pos_deps, root, d.clone());
                            record_sign(&mut signs, SIGN_NZ, &mut nz_deps, root, d.clone());
                        }
                        record_sign(&mut signs, SIGN_NONNEG, &mut nonneg_deps, root, d.clone());
                    }
                    if hi <= 0 {
                        if hi <= -1 {
                            record_sign(&mut signs, SIGN_NEG, &mut neg_deps, root, d.clone());
                            record_sign(&mut signs, SIGN_NZ, &mut nz_deps, root, d.clone());
                        }
                        record_sign(&mut signs, SIGN_NONPOS, &mut nonpos_deps, root, d);
                    }
                }
                _ => {}
            }
        }
    }

    const MAX_ORD_EDGES: usize = 64;
    let mut ords: Vec<(NodeId, NodeId, i128, Vec<HypId>)> = Vec::new();
    let push_ord = |ords: &mut Vec<(NodeId, NodeId, i128, Vec<HypId>)>, x: NodeId, y: NodeId, delta: i128, od: Vec<HypId>| {
        if x == y && delta == 0 {
            return;
        }
        if ords.len() >= MAX_ORD_EDGES {
            return;
        }
        if let Some(existing) = ords.iter_mut().find(|(ox, oy, _, _)| *ox == x && *oy == y) {
            if delta > existing.2 {
                existing.2 = delta;
                existing.3 = od;
            }
            return;
        }
        ords.push((x, y, delta, od));
    };

    for f in facts {
        let PTerm::Cmp(op, a, b) = &f.prop else { continue };
        if *op == IdxCmp::Ne {
            if let (Some(ia), Some(ib)) = (eg.lookup(a), eg.lookup(b)) {
                let ra = eg.find(ia);
                let rb = eg.find(ib);
                if let Some((0, nb)) = eg.class_const(rb) {
                    let mut d = Vec::new();
                    push_fact_deps(&mut d, f);
                    eg.explain(ia, ra, &mut d);
                    eg.explain(ib, nb, &mut d);
                    record_sign(&mut signs, SIGN_NZ, &mut nz_deps, ra, d);
                }
                if let Some((0, na)) = eg.class_const(ra) {
                    let mut d = Vec::new();
                    push_fact_deps(&mut d, f);
                    eg.explain(ib, rb, &mut d);
                    eg.explain(ia, na, &mut d);
                    record_sign(&mut signs, SIGN_NZ, &mut nz_deps, rb, d);
                }
            }
            continue;
        }

        if let (Some(ia), Some(ib)) = (eg.lookup(a), eg.lookup(b)) {
            let ra = eg.find(ia);
            let rb = eg.find(ib);

            let check_const_bounds = |t_id: NodeId,
                                      rt: NodeId,
                                      c_rep: NodeId,
                                      is_lower: bool,
                                      strict_delta: i128,
                                      signs: &mut [u8],
                                      nonneg_deps: &mut Vec<(NodeId, Vec<HypId>)>,
                                      pos_deps: &mut Vec<(NodeId, Vec<HypId>)>,
                                      nonpos_deps: &mut Vec<(NodeId, Vec<HypId>)>,
                                      neg_deps: &mut Vec<(NodeId, Vec<HypId>)>,
                                      nz_deps: &mut Vec<(NodeId, Vec<HypId>)>| {
                if let Some((k, nk)) = eg.class_const(c_rep) {
                    let eff = if is_lower { k + strict_delta } else { k - strict_delta };
                    let mut d = Vec::new();
                    push_fact_deps(&mut d, f);
                    eg.explain(t_id, rt, &mut d);
                    eg.explain(c_rep, nk, &mut d);
                    if is_lower && eff >= 0 {
                        if eff >= 1 {
                            record_sign(signs, SIGN_POS, pos_deps, rt, d.clone());
                            record_sign(signs, SIGN_NZ, nz_deps, rt, d.clone());
                        }
                        record_sign(signs, SIGN_NONNEG, nonneg_deps, rt, d);
                    } else if !is_lower && eff <= 0 {
                        if eff <= -1 {
                            record_sign(signs, SIGN_NEG, neg_deps, rt, d.clone());
                            record_sign(signs, SIGN_NZ, nz_deps, rt, d.clone());
                        }
                        record_sign(signs, SIGN_NONPOS, nonpos_deps, rt, d);
                    }
                }
            };

            match op {
                IdxCmp::Ge => {
                    check_const_bounds(ia, ra, rb, true, 0, &mut signs, &mut nonneg_deps, &mut pos_deps, &mut nonpos_deps, &mut neg_deps, &mut nz_deps);
                    check_const_bounds(ib, rb, ra, false, 0, &mut signs, &mut nonneg_deps, &mut pos_deps, &mut nonpos_deps, &mut neg_deps, &mut nz_deps);
                }
                IdxCmp::Gt => {
                    check_const_bounds(ia, ra, rb, true, 1, &mut signs, &mut nonneg_deps, &mut pos_deps, &mut nonpos_deps, &mut neg_deps, &mut nz_deps);
                    check_const_bounds(ib, rb, ra, false, 1, &mut signs, &mut nonneg_deps, &mut pos_deps, &mut nonpos_deps, &mut neg_deps, &mut nz_deps);
                }
                IdxCmp::Le => {
                    check_const_bounds(ib, rb, ra, true, 0, &mut signs, &mut nonneg_deps, &mut pos_deps, &mut nonpos_deps, &mut neg_deps, &mut nz_deps);
                    check_const_bounds(ia, ra, rb, false, 0, &mut signs, &mut nonneg_deps, &mut pos_deps, &mut nonpos_deps, &mut neg_deps, &mut nz_deps);
                }
                IdxCmp::Lt => {
                    check_const_bounds(ib, rb, ra, true, 1, &mut signs, &mut nonneg_deps, &mut pos_deps, &mut nonpos_deps, &mut neg_deps, &mut nz_deps);
                    check_const_bounds(ia, ra, rb, false, 1, &mut signs, &mut nonneg_deps, &mut pos_deps, &mut nonpos_deps, &mut neg_deps, &mut nz_deps);
                }
                _ => {}
            }

            let mut od = Vec::new();
            push_fact_deps(&mut od, f);
            eg.explain(ia, ra, &mut od);
            eg.explain(ib, rb, &mut od);
            match op {
                IdxCmp::Le if ra != rb => push_ord(&mut ords, ra, rb, 0, od),
                IdxCmp::Lt => push_ord(&mut ords, ra, rb, 1, od),
                IdxCmp::Ge if ra != rb => push_ord(&mut ords, rb, ra, 0, od),
                IdxCmp::Gt => push_ord(&mut ords, rb, ra, 1, od),
                _ => {}
            }
        }

        // Affine offset comparisons e.g. `i + 1 <= rows` -> `(ri, r_rows, delta=1)`.
        if matches!(a.as_ref(), ITerm::Bin(IdxOp::Add | IdxOp::Sub, _, _))
            || matches!(b.as_ref(), ITerm::Bin(IdxOp::Add | IdxOp::Sub, _, _))
        {
            if let (Some((ta, ca)), Some((tb, cb))) = (extract_term_offset(eg, a), extract_term_offset(eg, b)) {
                if ca != 0 || cb != 0 {
                    let rta = eg.find(ta);
                    let rtb = eg.find(tb);
                    let mut od = Vec::new();
                    push_fact_deps(&mut od, f);
                    eg.explain(ta, rta, &mut od);
                    eg.explain(tb, rtb, &mut od);
                    match op {
                        IdxCmp::Le => {
                            if let Some(diff) = cb.checked_sub(ca) {
                                if diff <= 0 {
                                    push_ord(&mut ords, rta, rtb, i128::from(diff < 0), od);
                                }
                            }
                        }
                        IdxCmp::Lt => {
                            if let Some(diff) = cb.checked_sub(ca) {
                                if diff <= 1 {
                                    push_ord(&mut ords, rta, rtb, i128::from(diff < 1), od);
                                }
                            }
                        }
                        IdxCmp::Ge => {
                            if let Some(diff) = ca.checked_sub(cb) {
                                if diff <= 0 {
                                    push_ord(&mut ords, rtb, rta, i128::from(diff < 0), od);
                                }
                            }
                        }
                        IdxCmp::Gt => {
                            if let Some(diff) = ca.checked_sub(cb) {
                                if diff <= 1 {
                                    push_ord(&mut ords, rtb, rta, i128::from(diff < 1), od);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    // Bounded transitive sign & ordering propagation (up to 4 passes, cap 64 edges).
    if !ords.is_empty() {
        for _ in 0..4 {
            let mut any = false;
            let cur_len = ords.len();
            for idx in 0..cur_len {
                let (x, y, delta, ref od) = ords[idx];
                let sx = signs[x];
                if (sx & SIGN_NONNEG) != 0 {
                    if (signs[y] & SIGN_NONNEG) == 0 {
                        let mut d = find_dep(&nonneg_deps, x).to_vec();
                        merge_hyps(&mut d, od);
                        record_sign(&mut signs, SIGN_NONNEG, &mut nonneg_deps, y, d);
                        any = true;
                    }
                    if (delta >= 1 || (sx & SIGN_POS) != 0) && (signs[y] & SIGN_POS) == 0 {
                        let mut d = if (sx & SIGN_POS) != 0 {
                            find_dep(&pos_deps, x).to_vec()
                        } else {
                            find_dep(&nonneg_deps, x).to_vec()
                        };
                        merge_hyps(&mut d, od);
                        record_sign(&mut signs, SIGN_POS, &mut pos_deps, y, d.clone());
                        record_sign(&mut signs, SIGN_NZ, &mut nz_deps, y, d);
                        any = true;
                    }
                } else if (sx & SIGN_POS) != 0 && (signs[y] & SIGN_POS) == 0 {
                    let mut d = find_dep(&pos_deps, x).to_vec();
                    merge_hyps(&mut d, od);
                    record_sign(&mut signs, SIGN_POS, &mut pos_deps, y, d.clone());
                    record_sign(&mut signs, SIGN_NONNEG, &mut nonneg_deps, y, d.clone());
                    record_sign(&mut signs, SIGN_NZ, &mut nz_deps, y, d);
                    any = true;
                }
                let sy = signs[y];
                if (sy & SIGN_NONPOS) != 0 {
                    if (signs[x] & SIGN_NONPOS) == 0 {
                        let mut d = find_dep(&nonpos_deps, y).to_vec();
                        merge_hyps(&mut d, od);
                        record_sign(&mut signs, SIGN_NONPOS, &mut nonpos_deps, x, d);
                        any = true;
                    }
                    if (delta >= 1 || (sy & SIGN_NEG) != 0) && (signs[x] & SIGN_NEG) == 0 {
                        let mut d = if (sy & SIGN_NEG) != 0 {
                            find_dep(&neg_deps, y).to_vec()
                        } else {
                            find_dep(&nonpos_deps, y).to_vec()
                        };
                        merge_hyps(&mut d, od);
                        record_sign(&mut signs, SIGN_NEG, &mut neg_deps, x, d.clone());
                        record_sign(&mut signs, SIGN_NZ, &mut nz_deps, x, d);
                        any = true;
                    }
                } else if (sy & SIGN_NEG) != 0 && (signs[x] & SIGN_NEG) == 0 {
                    let mut d = find_dep(&neg_deps, y).to_vec();
                    merge_hyps(&mut d, od);
                    record_sign(&mut signs, SIGN_NEG, &mut neg_deps, x, d.clone());
                    record_sign(&mut signs, SIGN_NONPOS, &mut nonpos_deps, x, d.clone());
                    record_sign(&mut signs, SIGN_NZ, &mut nz_deps, x, d);
                    any = true;
                }
            }
            if ords.len() < MAX_ORD_EDGES {
                let mut new_edges: Vec<(NodeId, NodeId, i128, Vec<HypId>)> = Vec::new();
                for i in 0..ords.len() {
                    let (x, y, d1, ref dep1) = ords[i];
                    for j in 0..ords.len() {
                        let (y2, z, d2, ref dep2) = ords[j];
                        if y != y2 || x == z {
                            continue;
                        }
                        let nd = (d1 + d2).min(1);
                        if !ords.iter().any(|(ox, oy, od_d, _)| *ox == x && *oy == z && *od_d >= nd)
                            && !new_edges.iter().any(|(ox, oy, od_d, _)| *ox == x && *oy == z && *od_d >= nd)
                        {
                            let mut merged = dep1.clone();
                            merge_hyps(&mut merged, dep2);
                            new_edges.push((x, z, nd, merged));
                            if ords.len() + new_edges.len() >= MAX_ORD_EDGES {
                                break;
                            }
                        }
                    }
                    if ords.len() + new_edges.len() >= MAX_ORD_EDGES {
                        break;
                    }
                }
                if !new_edges.is_empty() {
                    any = true;
                    for (x, z, d, dep) in new_edges {
                        push_ord(&mut ords, x, z, d, dep);
                    }
                }
            }
            if !any {
                break;
            }
        }
    }

    let mut emitted = 0usize;
    #[inline]
    fn push_lemma(
        hyps: &mut Vec<PTerm>,
        deps: &mut Vec<Vec<HypId>>,
        hyp_idx: &mut PTermIndex,
        emitted: &mut usize,
        lemma: PTerm,
        lemma_deps: Vec<HypId>,
    ) {
        if *emitted < MAX_MONO_LEMMAS && hyp_idx.insert_unique(lemma, hyps).is_some() {
            deps.push(lemma_deps);
            *emitted += 1;
        }
    }

    // Rule M0: Squares `k * (x * x)` and scalar-peeled AM-GM `2 * (a * b) <= s * (a * a + b * b)`.
    let mut squares: Vec<(NodeId, NodeId, NodeId, NodeId, Vec<HypId>)> = Vec::new();
    for (m, scale, ba, bb, rba, rbb, pdeps) in &muls {
        let (m, scale, ba, bb, rba, rbb) = (*m, *scale, *ba, *bb, *rba, *rbb);
        if rba == rbb {
            if scale == 1 {
                squares.push((m, ba, bb, rba, pdeps.clone()));
            }
            if emitted >= MAX_MONO_LEMMAS {
                continue;
            }
            let mut sq_d = pdeps.clone();
            eg.explain(ba, rba, &mut sq_d);
            eg.explain(bb, rba, &mut sq_d);
            let rm = eg.rewrite_term_for_la(&eg.node_terms[m], &mut sq_d);
            let cmp0 = if scale > 0 { IdxCmp::Ge } else { IdxCmp::Le };
            push_lemma(
                hyps,
                deps,
                hyp_idx,
                &mut emitted,
                PTerm::Cmp(cmp0, Box::new(rm.clone()), Box::new(ITerm::Num("0".into()))),
                sq_d.clone(),
            );
            if (signs[rba] & SIGN_NZ) != 0 && emitted < MAX_MONO_LEMMAS {
                let mut nz_sq_d = sq_d;
                merge_hyps(&mut nz_sq_d, find_dep(&nz_deps, rba));
                push_lemma(
                    hyps,
                    deps,
                    hyp_idx,
                    &mut emitted,
                    PTerm::Cmp(cmp0, Box::new(rm), Box::new(ITerm::Num(scale.to_string().into()))),
                    nz_sq_d,
                );
            }
        }
    }
    if squares.len() >= 2 && emitted < MAX_MONO_LEMMAS {
        let scale_sum = |k: i128, sum_sq: ITerm| -> ITerm {
            if k == 1 {
                sum_sq
            } else {
                ITerm::Bin(IdxOp::Mul, Box::new(ITerm::Num(k.to_string().into())), Box::new(sum_sq))
            }
        };
        for i in 0..squares.len() {
            let (maa, a1, a2, rx, ref sq_da) = squares[i];
            for j in (i + 1)..squares.len() {
                if emitted >= MAX_MONO_LEMMAS {
                    break;
                }
                let (mbb, b1, b2, ry, ref sq_db) = squares[j];
                if rx == ry {
                    continue;
                }
                for (mab, scale, ab_l, ab_r, rab_l, rab_r, pdeps) in &muls {
                    if emitted >= MAX_MONO_LEMMAS {
                        break;
                    }
                    let abs_s = scale.abs();
                    if abs_s == 0 || abs_s > 16 {
                        continue;
                    }
                    let (ax_node, by_node) = if *rab_l == rx && *rab_r == ry {
                        (*ab_l, *ab_r)
                    } else if *rab_l == ry && *rab_r == rx {
                        (*ab_r, *ab_l)
                    } else {
                        continue;
                    };
                    let mut ad = sq_da.clone();
                    merge_hyps(&mut ad, sq_db);
                    merge_hyps(&mut ad, pdeps);
                    eg.explain(a1, rx, &mut ad);
                    eg.explain(a2, rx, &mut ad);
                    eg.explain(b1, ry, &mut ad);
                    eg.explain(b2, ry, &mut ad);
                    eg.explain(ax_node, rx, &mut ad);
                    eg.explain(by_node, ry, &mut ad);
                    let raa = eg.rewrite_term_for_la(&eg.node_terms[maa], &mut ad);
                    let rbb = eg.rewrite_term_for_la(&eg.node_terms[mbb], &mut ad);
                    let rab = eg.rewrite_term_for_la(&eg.node_terms[*mab], &mut ad);
                    let sum_sq = ITerm::Bin(IdxOp::Add, Box::new(raa), Box::new(rbb));
                    if abs_s % 2 == 0 {
                        let rhs = scale_sum(abs_s / 2, sum_sq);
                        push_lemma(
                            hyps,
                            deps,
                            hyp_idx,
                            &mut emitted,
                            PTerm::Cmp(IdxCmp::Le, Box::new(rab.clone()), Box::new(rhs.clone())),
                            ad.clone(),
                        );
                        let pos_sum = ITerm::Bin(IdxOp::Add, Box::new(rhs), Box::new(rab));
                        push_lemma(
                            hyps,
                            deps,
                            hyp_idx,
                            &mut emitted,
                            PTerm::Cmp(IdxCmp::Ge, Box::new(pos_sum), Box::new(ITerm::Num("0".into()))),
                            ad,
                        );
                    } else {
                        let two_ab = ITerm::Bin(IdxOp::Mul, Box::new(ITerm::Num("2".into())), Box::new(rab));
                        let rhs = scale_sum(abs_s, sum_sq);
                        push_lemma(
                            hyps,
                            deps,
                            hyp_idx,
                            &mut emitted,
                            PTerm::Cmp(IdxCmp::Le, Box::new(two_ab.clone()), Box::new(rhs.clone())),
                            ad.clone(),
                        );
                        let pos_sum = ITerm::Bin(IdxOp::Add, Box::new(rhs), Box::new(two_ab));
                        push_lemma(
                            hyps,
                            deps,
                            hyp_idx,
                            &mut emitted,
                            PTerm::Cmp(IdxCmp::Ge, Box::new(pos_sum), Box::new(ITerm::Num("0".into()))),
                            ad,
                        );
                    }
                }
            }
        }
    }

    // Rule M2 (signed & scalar-peeled): single-product bounds from same-sign or opposite-sign factors.
    for (m, scale, a, b, ra, rb, pdeps) in &muls {
        if emitted >= MAX_MONO_LEMMAS {
            break;
        }
        let (m, scale, a, b, ra, rb) = (*m, *scale, *a, *b, *ra, *rb);
        let sa = signs[ra];
        let sb = signs[rb];
        let nn_a = (sa & SIGN_NONNEG) != 0;
        let nn_b = (sb & SIGN_NONNEG) != 0;
        let np_a = (sa & SIGN_NONPOS) != 0;
        let np_b = (sb & SIGN_NONPOS) != 0;
        let same_nn = nn_a && nn_b;
        let same_np = np_a && np_b;
        let opp_a = nn_a && np_b;
        let opp_b = np_a && nn_b;
        if !same_nn && !same_np && !opp_a && !opp_b {
            continue;
        }

        let mut base_d = pdeps.clone();
        if same_nn {
            merge_hyps(&mut base_d, find_dep(&nonneg_deps, ra));
            merge_hyps(&mut base_d, find_dep(&nonneg_deps, rb));
        } else if same_np {
            merge_hyps(&mut base_d, find_dep(&nonpos_deps, ra));
            merge_hyps(&mut base_d, find_dep(&nonpos_deps, rb));
        } else if opp_a {
            merge_hyps(&mut base_d, find_dep(&nonneg_deps, ra));
            merge_hyps(&mut base_d, find_dep(&nonpos_deps, rb));
        } else {
            merge_hyps(&mut base_d, find_dep(&nonpos_deps, ra));
            merge_hyps(&mut base_d, find_dep(&nonneg_deps, rb));
        }
        eg.explain(a, ra, &mut base_d);
        eg.explain(b, rb, &mut base_d);
        let rm = eg.rewrite_term_for_la(&eg.node_terms[m], &mut base_d);

        let same_sign = same_nn || same_np;
        let expect_nonneg = (scale > 0 && same_sign) || (scale < 0 && !same_sign);
        let cmp0 = if expect_nonneg { IdxCmp::Ge } else { IdxCmp::Le };
        push_lemma(
            hyps,
            deps,
            hyp_idx,
            &mut emitted,
            PTerm::Cmp(cmp0, Box::new(rm.clone()), Box::new(ITerm::Num("0".into()))),
            base_d.clone(),
        );

        let pa = (sa & SIGN_POS) != 0;
        let pb = (sb & SIGN_POS) != 0;
        let nga = (sa & SIGN_NEG) != 0;
        let ngb = (sb & SIGN_NEG) != 0;
        let strict = if same_nn {
            pa && pb
        } else if same_np {
            nga && ngb
        } else if opp_a {
            pa && ngb
        } else {
            nga && pb
        };
        if strict {
            let mut sd = base_d.clone();
            if same_nn {
                merge_hyps(&mut sd, find_dep(&pos_deps, ra));
                merge_hyps(&mut sd, find_dep(&pos_deps, rb));
            } else if same_np {
                merge_hyps(&mut sd, find_dep(&neg_deps, ra));
                merge_hyps(&mut sd, find_dep(&neg_deps, rb));
            } else if opp_a {
                merge_hyps(&mut sd, find_dep(&pos_deps, ra));
                merge_hyps(&mut sd, find_dep(&neg_deps, rb));
            } else {
                merge_hyps(&mut sd, find_dep(&neg_deps, ra));
                merge_hyps(&mut sd, find_dep(&pos_deps, rb));
            }
            let bound = if expect_nonneg { scale.abs() } else { -scale.abs() };
            push_lemma(
                hyps,
                deps,
                hyp_idx,
                &mut emitted,
                PTerm::Cmp(cmp0, Box::new(rm.clone()), Box::new(ITerm::Num(bound.to_string().into()))),
                sd,
            );
        }

        if scale == 1 && same_nn && (pa || pb) {
            if pa && pb {
                let mut d_ra = base_d.clone();
                merge_hyps(&mut d_ra, find_dep(&pos_deps, ra));
                merge_hyps(&mut d_ra, find_dep(&pos_deps, rb));
                let mut d_rb = d_ra.clone();
                let rew_a = eg.rewrite_term_for_la(&eg.node_terms[ra], &mut d_ra);
                push_lemma(hyps, deps, hyp_idx, &mut emitted, PTerm::Cmp(IdxCmp::Ge, Box::new(rm.clone()), Box::new(rew_a)), d_ra);
                let rew_b = eg.rewrite_term_for_la(&eg.node_terms[rb], &mut d_rb);
                push_lemma(hyps, deps, hyp_idx, &mut emitted, PTerm::Cmp(IdxCmp::Ge, Box::new(rm), Box::new(rew_b)), d_rb);
            } else if pb {
                let mut pd = base_d;
                merge_hyps(&mut pd, find_dep(&pos_deps, rb));
                let rew_a = eg.rewrite_term_for_la(&eg.node_terms[ra], &mut pd);
                push_lemma(hyps, deps, hyp_idx, &mut emitted, PTerm::Cmp(IdxCmp::Ge, Box::new(rm), Box::new(rew_a)), pd);
            } else if pa {
                let mut pd = base_d;
                merge_hyps(&mut pd, find_dep(&pos_deps, ra));
                let rew_b = eg.rewrite_term_for_la(&eg.node_terms[rb], &mut pd);
                push_lemma(hyps, deps, hyp_idx, &mut emitted, PTerm::Cmp(IdxCmp::Ge, Box::new(rm), Box::new(rew_b)), pd);
            }
        }
    }

    if muls.len() < 2 || ords.is_empty() || emitted >= MAX_MONO_LEMMAS {
        return;
    }

    // Rule M1 (signed & scalar-peeled): shared non-negative OR non-positive factor comparison.
    let scale_term = |k: i128, t: ITerm| -> ITerm {
        if k == 1 {
            t
        } else {
            ITerm::Bin(IdxOp::Mul, Box::new(ITerm::Num(k.to_string().into())), Box::new(t))
        }
    };
    for i in 0..muls.len() {
        if emitted >= MAX_MONO_LEMMAS {
            break;
        }
        let (m1, scale1, a1, b1, ra1, rb1, ref pd1) = muls[i];
        for j in 0..muls.len() {
            if i == j || emitted >= MAX_MONO_LEMMAS {
                continue;
            }
            let (m2, scale2, a2, b2, ra2, rb2, ref pd2) = muls[j];
            if scale1 != scale2 {
                continue;
            }
            let s = scale1;
            let alignments = [
                (a1, ra1, b1, rb1, a2, ra2, b2, rb2),
                (a1, ra1, b1, rb1, b2, rb2, a2, ra2),
                (b1, rb1, a1, ra1, a2, ra2, b2, rb2),
                (b1, rb1, a1, ra1, b2, rb2, a2, ra2),
            ];
            for (fa1, rfa1, x1, rx1, fa2, rfa2, x2, rx2) in alignments {
                if rfa1 != rfa2 || rx1 == rx2 {
                    continue;
                }
                let z = rfa1;
                let sz = signs[z];
                let z_nn = (sz & SIGN_NONNEG) != 0;
                let z_np = (sz & SIGN_NONPOS) != 0;
                if !z_nn && !z_np {
                    continue;
                }
                for (ox, oy, delta, ord_deps) in &ords {
                    if *ox != rx1 || *oy != rx2 || emitted >= MAX_MONO_LEMMAS {
                        continue;
                    }
                    let mut base = pd1.clone();
                    merge_hyps(&mut base, pd2);
                    merge_hyps(&mut base, ord_deps);
                    eg.explain(fa1, z, &mut base);
                    eg.explain(fa2, z, &mut base);
                    eg.explain(x1, rx1, &mut base);
                    eg.explain(x2, rx2, &mut base);
                    let rm1 = eg.rewrite_term_for_la(&eg.node_terms[m1], &mut base);
                    let rm2 = eg.rewrite_term_for_la(&eg.node_terms[m2], &mut base);
                    let rz = if *delta != 0 {
                        Some(eg.rewrite_term_for_la(&eg.node_terms[z], &mut base))
                    } else {
                        None
                    };
                    if z_nn {
                        let mut used = base.clone();
                        merge_hyps(&mut used, find_dep(&nonneg_deps, z));
                        if s > 0 {
                            if *delta == 0 {
                                push_lemma(hyps, deps, hyp_idx, &mut emitted, PTerm::Cmp(IdxCmp::Le, Box::new(rm1.clone()), Box::new(rm2.clone())), used);
                            } else if let Some(ref rz_t) = rz {
                                let step = scale_term(s, rz_t.clone());
                                let lhs = ITerm::Bin(IdxOp::Add, Box::new(rm1.clone()), Box::new(step));
                                push_lemma(hyps, deps, hyp_idx, &mut emitted, PTerm::Cmp(IdxCmp::Le, Box::new(lhs), Box::new(rm2.clone())), used);
                            }
                        } else if *delta == 0 {
                            push_lemma(hyps, deps, hyp_idx, &mut emitted, PTerm::Cmp(IdxCmp::Le, Box::new(rm2.clone()), Box::new(rm1.clone())), used);
                        } else if let Some(ref rz_t) = rz {
                            let step = scale_term(-s, rz_t.clone());
                            let lhs = ITerm::Bin(IdxOp::Add, Box::new(rm2.clone()), Box::new(step));
                            push_lemma(hyps, deps, hyp_idx, &mut emitted, PTerm::Cmp(IdxCmp::Le, Box::new(lhs), Box::new(rm1.clone())), used);
                        }
                    }
                    if z_np && emitted < MAX_MONO_LEMMAS {
                        let mut used = base;
                        merge_hyps(&mut used, find_dep(&nonpos_deps, z));
                        if s > 0 {
                            if *delta == 0 {
                                push_lemma(hyps, deps, hyp_idx, &mut emitted, PTerm::Cmp(IdxCmp::Le, Box::new(rm2), Box::new(rm1)), used);
                            } else if let Some(rz_t) = rz {
                                let step = scale_term(s, rz_t);
                                let rhs = ITerm::Bin(IdxOp::Add, Box::new(rm1), Box::new(step));
                                push_lemma(hyps, deps, hyp_idx, &mut emitted, PTerm::Cmp(IdxCmp::Le, Box::new(rm2), Box::new(rhs)), used);
                            }
                        } else if *delta == 0 {
                            push_lemma(hyps, deps, hyp_idx, &mut emitted, PTerm::Cmp(IdxCmp::Le, Box::new(rm1), Box::new(rm2)), used);
                        } else if let Some(rz_t) = rz {
                            let step = scale_term(-s, rz_t);
                            let rhs = ITerm::Bin(IdxOp::Add, Box::new(rm2), Box::new(step));
                            push_lemma(hyps, deps, hyp_idx, &mut emitted, PTerm::Cmp(IdxCmp::Le, Box::new(rm1), Box::new(rhs)), used);
                        }
                    }
                }
            }
        }
    }

    // Rule M3: two-sided bilinear monotonicity `0 <= x1 <= x2, 0 <= y1 <= y2 |- s*x1*y1 <= s*x2*y2`.
    for i in 0..muls.len() {
        if emitted >= MAX_MONO_LEMMAS {
            break;
        }
        let (m1, scale1, a1, b1, ra1, rb1, ref pd1) = muls[i];
        if scale1 <= 0 {
            continue;
        }
        for j in 0..muls.len() {
            if i == j || emitted >= MAX_MONO_LEMMAS {
                continue;
            }
            let (m2, scale2, a2, b2, ra2, rb2, ref pd2) = muls[j];
            if scale1 != scale2 {
                continue;
            }
            for (x2_node, rx2, y2_node, ry2) in [(a2, ra2, b2, rb2), (b2, rb2, a2, ra2)] {
                if ra1 == rx2 || rb1 == ry2 || emitted >= MAX_MONO_LEMMAS {
                    continue;
                }
                let cond_x = ((signs[ra1] & SIGN_NONNEG) != 0) && ((signs[ry2] & SIGN_NONNEG) != 0);
                let cond_y = ((signs[rb1] & SIGN_NONNEG) != 0) && ((signs[rx2] & SIGN_NONNEG) != 0);
                if !cond_x && !cond_y {
                    continue;
                }
                let Some((_, _, d1, ref dep1)) = ords.iter().find(|(ox, oy, _, _)| *ox == ra1 && *oy == rx2) else {
                    continue;
                };
                let Some((_, _, d2, ref dep2)) = ords.iter().find(|(ox, oy, _, _)| *ox == rb1 && *oy == ry2) else {
                    continue;
                };
                let mut used = pd1.clone();
                merge_hyps(&mut used, pd2);
                merge_hyps(&mut used, dep1);
                merge_hyps(&mut used, dep2);
                if cond_x {
                    merge_hyps(&mut used, find_dep(&nonneg_deps, ra1));
                    merge_hyps(&mut used, find_dep(&nonneg_deps, ry2));
                } else {
                    merge_hyps(&mut used, find_dep(&nonneg_deps, rb1));
                    merge_hyps(&mut used, find_dep(&nonneg_deps, rx2));
                }
                eg.explain(a1, ra1, &mut used);
                eg.explain(b1, rb1, &mut used);
                eg.explain(x2_node, rx2, &mut used);
                eg.explain(y2_node, ry2, &mut used);
                let rm1 = eg.rewrite_term_for_la(&eg.node_terms[m1], &mut used);
                let rm2 = eg.rewrite_term_for_la(&eg.node_terms[m2], &mut used);
                let nn_x1 = (signs[ra1] & SIGN_NONNEG) != 0;
                let nn_y1 = (signs[rb1] & SIGN_NONNEG) != 0;
                let lhs = if scale1 == 1 && *d1 == 1 && *d2 == 1 && nn_x1 && nn_y1 {
                    merge_hyps(&mut used, find_dep(&nonneg_deps, ra1));
                    merge_hyps(&mut used, find_dep(&nonneg_deps, rb1));
                    let rx_t = eg.rewrite_term_for_la(&eg.node_terms[ra1], &mut used);
                    let ry_t = eg.rewrite_term_for_la(&eg.node_terms[rb1], &mut used);
                    let plus_xy = ITerm::Bin(
                        IdxOp::Add,
                        Box::new(rm1),
                        Box::new(ITerm::Bin(IdxOp::Add, Box::new(rx_t), Box::new(ry_t))),
                    );
                    ITerm::Bin(IdxOp::Add, Box::new(plus_xy), Box::new(ITerm::Num("1".into())))
                } else if scale1 == 1 && *d1 == 1 && nn_y1 {
                    merge_hyps(&mut used, find_dep(&nonneg_deps, rb1));
                    let ry_t = eg.rewrite_term_for_la(&eg.node_terms[rb1], &mut used);
                    ITerm::Bin(IdxOp::Add, Box::new(rm1), Box::new(ry_t))
                } else if scale1 == 1 && *d2 == 1 && nn_x1 {
                    merge_hyps(&mut used, find_dep(&nonneg_deps, ra1));
                    let rx_t = eg.rewrite_term_for_la(&eg.node_terms[ra1], &mut used);
                    ITerm::Bin(IdxOp::Add, Box::new(rm1), Box::new(rx_t))
                } else {
                    rm1
                };
                push_lemma(
                    hyps,
                    deps,
                    hyp_idx,
                    &mut emitted,
                    PTerm::Cmp(IdxCmp::Le, Box::new(lhs), Box::new(rm2)),
                    used,
                );
            }
        }
    }
}

#[crate::grows_stack]
fn omega_proof_uses_negated_goal(proof: &OmegaProof) -> bool {
    fn visit_cit(c: &OmegaCitation) -> bool {
        matches!(c, OmegaCitation::NegatedGoal(_))
    }
    #[crate::grows_stack]
    fn visit_cert(cert: &OmegaCert) -> bool {
        match cert {
            OmegaCert::Farkas(ws) => ws.iter().any(|(_, c)| visit_cit(c)),
            OmegaCert::Split { on, left, right } => {
                visit_cit(on) || visit_cert(left) || visit_cert(right)
            }
            OmegaCert::GcdCut { weights, cont, .. } => {
                weights.iter().any(|(_, c)| visit_cit(c)) || visit_cert(cont)
            }
            OmegaCert::IntSplit { le_cert, ge_cert, .. } => {
                visit_cert(le_cert) || visit_cert(ge_cert)
            }
        }
    }
    match proof {
        OmegaProof::Trivial => true,
        OmegaProof::Conjunction(a, b) => {
            omega_proof_uses_negated_goal(a) || omega_proof_uses_negated_goal(b)
        }
        OmegaProof::Refutation(c) => visit_cert(c),
    }
}

fn run_la_fast(
    hyps: &[PTerm],
    deps: &[Vec<HypId>],
    goal: &PTerm,
    goal_deps: &[HypId],
    sorts: &Sorts,
) -> Option<Vec<HypId>> {
    let proofs = linear_entails(hyps, goal, sorts)?;
    let mut used = Vec::new();
    merge_hyps(&mut used, goal_deps);
    for idx in proofs.iter().flat_map(|p| p.hyps_used()) {
        if let Some(d) = deps.get(idx) {
            merge_hyps(&mut used, d);
        }
    }
    Some(used)
}

fn run_la_omega(
    hyps: &[PTerm],
    deps: &[Vec<HypId>],
    goal: &PTerm,
    goal_deps: &[HypId],
    sorts: &Sorts,
) -> Option<Vec<HypId>> {
    let proof = omega_entails(hyps, goal, sorts)?;
    let mut used = Vec::new();
    if omega_proof_uses_negated_goal(&proof) {
        merge_hyps(&mut used, goal_deps);
    }
    for idx in proof.hyps_used() {
        if let Some(d) = deps.get(idx) {
            merge_hyps(&mut used, d);
        }
    }
    Some(used)
}

fn run_la_probe(
    hyps: &[PTerm],
    deps: &[Vec<HypId>],
    goal: &PTerm,
    goal_deps: &[HypId],
    sorts: &Sorts,
    omega_probes: &mut usize,
) -> Option<Vec<HypId>> {
    if let Some(used) = run_la_fast(hyps, deps, goal, goal_deps, sorts) {
        return Some(used);
    }
    if *omega_probes >= MAX_OMEGA_PROBES {
        return None;
    }
    *omega_probes += 1;
    run_la_omega(hyps, deps, goal, goal_deps, sorts)
}

#[crate::grows_stack]
fn collect_prop_terms(p: &PTerm, out: &mut Vec<ITerm>) {
    #[crate::grows_stack]
    fn visit_idx(t: &ITerm, out: &mut Vec<ITerm>) {
        let n = t.normalize();
        if !out.contains(&n) {
            out.push(n.clone());
        }
        match n {
            ITerm::Bin(_, a, b) => {
                visit_idx(&a, out);
                visit_idx(&b, out);
            }
            ITerm::App(f, args) => {
                visit_idx(&f, out);
                for a in args {
                    visit_idx(&a, out);
                }
            }
            _ => {}
        }
    }
    match p {
        PTerm::Cmp(_, a, b) | PTerm::Eq(a, b) => {
            visit_idx(a, out);
            visit_idx(b, out);
        }
        PTerm::Pred(_, a) => visit_idx(a, out),
        PTerm::Not(q) => collect_prop_terms(q, out),
        PTerm::And(a, b) | PTerm::Or(a, b) => {
            collect_prop_terms(a, out);
            collect_prop_terms(b, out);
        }
        _ => {}
    }
}

// ============================================================================
// Exact-Rational Arithmetic, Zero-Weight SCC Extraction, and Simplex MBTC
// ============================================================================

#[inline]
fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    if a == 0 {
        return b;
    }
    if b == 0 {
        return a;
    }
    let shift = (a | b).trailing_zeros();
    a >>= a.trailing_zeros();
    loop {
        b >>= b.trailing_zeros();
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        b -= a;
        if b == 0 {
            return a << shift;
        }
    }
}

#[inline]
fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    if (a | b) <= u64::MAX as u128 {
        return gcd_u64(a as u64, b as u64) as u128;
    }
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

fn floor_div_i128(a: i128, b: i128) -> Option<i128> {
    if b <= 0 {
        return None;
    }
    let q = a.checked_div(b)?;
    let r = a.checked_rem(b)?;
    if r < 0 {
        q.checked_sub(1)
    } else {
        Some(q)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rat {
    num: i128,
    den: i128,
}

impl Rat {
    #[inline]
    fn new(mut num: i128, mut den: i128) -> Option<Self> {
        if den == 0 {
            return None;
        }
        if den == 1 {
            return Some(Self { num, den: 1 });
        }
        if num == 0 {
            return Some(Self { num: 0, den: 1 });
        }
        if den < 0 {
            num = num.checked_neg()?;
            den = den.checked_neg()?;
            if den == 1 {
                return Some(Self { num, den: 1 });
            }
        }
        let g = gcd_u128(num.unsigned_abs(), den.unsigned_abs()) as i128;
        Some(Self { num: num / g, den: den / g })
    }

    #[inline(always)]
    fn from_int(n: i128) -> Self {
        Self { num: n, den: 1 }
    }

    #[inline(always)]
    fn zero() -> Self {
        Self { num: 0, den: 1 }
    }

    #[inline(always)]
    fn is_zero(self) -> bool {
        self.num == 0
    }

    #[inline(always)]
    fn is_pos(self) -> bool {
        self.num > 0
    }

    #[inline(always)]
    fn is_neg(self) -> bool {
        self.num < 0
    }

    #[inline(always)]
    fn neg(self) -> Option<Self> {
        Some(Self { num: self.num.checked_neg()?, den: self.den })
    }

    #[inline]
    #[crate::grows_stack]
    fn checked_add(self, rhs: Self) -> Option<Self> {
        if self.den == 1 && rhs.den == 1 {
            return Some(Self { num: self.num.checked_add(rhs.num)?, den: 1 });
        }
        if self.den == rhs.den {
            let num = self.num.checked_add(rhs.num)?;
            return Self::new(num, self.den);
        }
        let g = gcd_u128(self.den.unsigned_abs(), rhs.den.unsigned_abs()) as i128;
        let a = self.num.checked_mul(rhs.den / g)?;
        let b = rhs.num.checked_mul(self.den / g)?;
        let num = a.checked_add(b)?;
        let den = (self.den / g).checked_mul(rhs.den)?;
        Self::new(num, den)
    }

    #[inline]
    #[crate::grows_stack]
    fn checked_sub(self, rhs: Self) -> Option<Self> {
        if self.den == 1 && rhs.den == 1 {
            return Some(Self { num: self.num.checked_sub(rhs.num)?, den: 1 });
        }
        self.checked_add(rhs.neg()?)
    }

    #[inline]
    #[crate::grows_stack]
    fn checked_mul(self, rhs: Self) -> Option<Self> {
        if self.num == 0 || rhs.num == 0 {
            return Some(Self::zero());
        }
        if self.den == 1 && rhs.den == 1 {
            return Some(Self { num: self.num.checked_mul(rhs.num)?, den: 1 });
        }
        let g1 = gcd_u128(self.num.unsigned_abs(), rhs.den.unsigned_abs()) as i128;
        let g2 = gcd_u128(rhs.num.unsigned_abs(), self.den.unsigned_abs()) as i128;
        let num = (self.num / g1).checked_mul(rhs.num / g2)?;
        let den = (self.den / g2).checked_mul(rhs.den / g1)?;
        Self::new(num, den)
    }

    #[inline]
    fn checked_div(self, rhs: Self) -> Option<Self> {
        if rhs.num == 0 {
            return None;
        }
        self.checked_mul(Self::new(rhs.den, rhs.num)?)
    }

    #[crate::grows_stack]
    fn cmp_exact(self, rhs: Self) -> std::cmp::Ordering {
        if self.den == rhs.den {
            return self.num.cmp(&rhs.num);
        }
        if let (Some(lhs), Some(r)) = (self.num.checked_mul(rhs.den), rhs.num.checked_mul(self.den))
        {
            return lhs.cmp(&r);
        }
        // Fallback via floor integer part + positive remainder comparison.
        let q1 = floor_div_i128(self.num, self.den).unwrap_or(0);
        let q2 = floor_div_i128(rhs.num, rhs.den).unwrap_or(0);
        match q1.cmp(&q2) {
            std::cmp::Ordering::Equal => {
                let r1 = (self.num - q1 * self.den) as f64 / self.den as f64;
                let r2 = (rhs.num - q2 * rhs.den) as f64 / rhs.den as f64;
                r1.total_cmp(&r2)
            }
            ord => ord,
        }
    }

    /// Returns true iff `|rhs - self| < 1` (assuming `rhs >= self`, checks `rhs - self < 1`).
    #[inline]
    fn diff_lt_one(self, rhs: Self) -> bool {
        if self.den == 1 && rhs.den == 1 {
            return rhs.num == self.num;
        }
        match rhs.checked_sub(self) {
            Some(d) => d.num.unsigned_abs() < d.den.unsigned_abs(),
            // On overflow, conservatively return true so we never unsoundly prune.
            None => true,
        }
    }

    fn as_int(self) -> Option<i128> {
        (self.den == 1).then_some(self.num)
    }
}

impl Ord for Rat {
    #[crate::grows_stack]
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.cmp_exact(*other)
    }
}

impl PartialOrd for Rat {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Linear constraint `sum(coeff_i * term_i) <= rhs` (with `is_eq` for `==`).
#[derive(Clone, Debug)]
struct LinConstraint {
    terms: Vec<(ITerm, i128)>,
    rhs: i128,
    is_eq: bool,
}

#[crate::grows_stack]
fn collect_lin_constraints(p: &PTerm, out: &mut Vec<LinConstraint>) {
    match p {
        PTerm::And(a, b) => {
            collect_lin_constraints(a, out);
            collect_lin_constraints(b, out);
        }
        PTerm::Eq(a, b) => {
            let diff = Affine::of_term(a).add(&Affine::of_term(b).scale(-1));
            if let Some(rhs) = diff.constant.checked_neg() {
                out.push(LinConstraint { terms: diff.terms, rhs, is_eq: true });
            }
        }
        PTerm::Cmp(op, a, b) => {
            let push_le = |l: &ITerm, r: &ITerm, delta: i128, is_eq: bool, out: &mut Vec<LinConstraint>| {
                let diff = Affine::of_term(l).add(&Affine::of_term(r).scale(-1));
                if let Some(rhs) = diff.constant.checked_neg().and_then(|v| v.checked_add(delta)) {
                    out.push(LinConstraint { terms: diff.terms, rhs, is_eq });
                }
            };
            match op {
                IdxCmp::Le => push_le(a, b, 0, false, out),
                IdxCmp::Lt => push_le(a, b, -1, false, out),
                IdxCmp::Ge => push_le(b, a, 0, false, out),
                IdxCmp::Gt => push_le(b, a, -1, false, out),
                IdxCmp::Eq => push_le(a, b, 0, true, out),
                IdxCmp::Ne => {}
            }
        }
        _ => {}
    }
}

enum DiffEq {
    VarVar(ITerm, ITerm),
    VarConst(ITerm, i128),
}

enum DiffSccOutcome {
    Unsat,
    Eqs(Vec<DiffEq>),
}

/// Fast path O(V*E + V+E): extract 2-variable difference inequalities and
/// constant bounds, compute Bellman-Ford shortest-path potentials, and extract
/// all tight equalities from zero-weight strongly connected components.
fn extract_diff_scc_equalities(
    constraints: &[LinConstraint],
    sorts: &Sorts,
) -> DiffSccOutcome {
    let mut vars: Vec<ITerm> = Vec::new();
    let mut var_idx = ITermIndex::new(constraints.len().max(16));

    // Directed edge `(src, dst, weight)` represents `dst - src <= weight`.
    let mut edges: Vec<(usize, usize, i128)> = Vec::new();
    let add_le_terms = |terms: &[(ITerm, i128)], rhs: i128, vars: &mut Vec<ITerm>, var_idx: &mut ITermIndex, edges: &mut Vec<(usize, usize, i128)>| {
        match terms {
            [] => {
                if rhs < 0 {
                    edges.push((0, 0, rhs));
                }
            }
            [(t, c)] if *c != 0 => {
                let v = var_idx.get_or_insert(t, vars) + 1;
                if *c > 0 {
                    if let Some(ub) = floor_div_i128(rhs, *c) {
                        edges.push((0, v, ub));
                    }
                } else if let Some(neg_rhs) = rhs.checked_neg() {
                    if let Some(lb) = floor_div_i128(neg_rhs, -*c) {
                        if let Some(w) = lb.checked_neg() {
                            edges.push((v, 0, w));
                        }
                    }
                }
            }
            [(t1, c1), (t2, c2)] if *c1 != 0 && *c1 == -*c2 => {
                let v1 = var_idx.get_or_insert(t1, vars) + 1;
                let v2 = var_idx.get_or_insert(t2, vars) + 1;
                if *c1 > 0 {
                    if let Some(w) = floor_div_i128(rhs, *c1) {
                        edges.push((v2, v1, w));
                    }
                } else if let Some(w) = floor_div_i128(rhs, -*c1) {
                    edges.push((v1, v2, w));
                }
            }
            _ => {}
        }
    };

    for c in constraints {
        add_le_terms(&c.terms, c.rhs, &mut vars, &mut var_idx, &mut edges);
        if c.is_eq {
            if let Some(neg_rhs) = c.rhs.checked_neg() {
                let neg_terms: Option<Vec<(ITerm, i128)>> = c
                    .terms
                    .iter()
                    .map(|(t, k)| Some((t.clone(), k.checked_neg()?)))
                    .collect();
                if let Some(nt) = neg_terms {
                    add_le_terms(&nt, neg_rhs, &mut vars, &mut var_idx, &mut edges);
                }
            }
        }
    }

    if vars.is_empty() {
        return DiffSccOutcome::Eqs(Vec::new());
    }

    // Add sort-domain bounds for every variable present in the difference graph.
    for (idx, t) in vars.iter().enumerate() {
        let v = idx + 1;
        match sorts.term(t) {
            Some(IntSort::Nat | IntSort::WideUnsigned) => {
                // v >= 0 <=> 0 - v <= 0 <=> edge v -> 0 of weight 0
                edges.push((v, 0, 0));
            }
            Some(IntSort::Bounded(lo, hi)) => {
                if let Some(w) = lo.checked_neg() {
                    edges.push((v, 0, w));
                }
                edges.push((0, v, hi));
            }
            _ => {}
        }
    }

    let n = vars.len() + 1;
    let mut dist = vec![0i128; n];
    for round in 0..=n {
        let mut updated = false;
        for &(src, dst, w) in &edges {
            if let Some(cand) = dist[src].checked_add(w) {
                if cand < dist[dst] {
                    dist[dst] = cand;
                    updated = true;
                }
            }
        }
        if !updated {
            break;
        }
        if round == n {
            return DiffSccOutcome::Unsat;
        }
    }

    // Build zero-reduced-weight tight subgraph G_0.
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(src, dst, w) in &edges {
        if dist[src].checked_add(w) == Some(dist[dst]) {
            adj[src].push(dst);
        }
    }

    // Tarjan's SCC in O(V + E).
    struct Tarjan<'a> {
        adj: &'a [Vec<usize>],
        index: usize,
        indices: Vec<usize>,
        lowlink: Vec<usize>,
        on_stack: BitSet,
        stack: Vec<usize>,
        sccs: Vec<Vec<usize>>,
    }
    impl<'a> Tarjan<'a> {
        #[crate::grows_stack]
        fn dfs(&mut self, v: usize) {
            self.indices[v] = self.index;
            self.lowlink[v] = self.index;
            self.index += 1;
            self.stack.push(v);
            self.on_stack.insert(v);

            for &w in &self.adj[v] {
                if self.indices[w] == usize::MAX {
                    self.dfs(w);
                    if self.lowlink[w] < self.lowlink[v] {
                        self.lowlink[v] = self.lowlink[w];
                    }
                } else if self.on_stack.contains(w) && self.indices[w] < self.lowlink[v] {
                    self.lowlink[v] = self.indices[w];
                }
            }

            if self.lowlink[v] == self.indices[v] {
                let mut comp = Vec::new();
                while let Some(w) = self.stack.pop() {
                    self.on_stack.clear_bit(w);
                    comp.push(w);
                    if w == v {
                        break;
                    }
                }
                if comp.len() >= 2 {
                    self.sccs.push(comp);
                }
            }
        }
    }

    let mut tarjan = Tarjan {
        adj: &adj,
        index: 0,
        indices: vec![usize::MAX; n],
        lowlink: vec![0; n],
        on_stack: BitSet::new(),
        stack: Vec::new(),
        sccs: Vec::new(),
    };
    for v in 0..n {
        if tarjan.indices[v] == usize::MAX {
            tarjan.dfs(v);
        }
    }

    let mut eqs: Vec<DiffEq> = Vec::new();
    for comp in tarjan.sccs {
        if comp.contains(&0) {
            let d0 = dist[0];
            for &v in &comp {
                if v != 0 {
                    if let Some(c) = dist[v].checked_sub(d0) {
                        eqs.push(DiffEq::VarConst(vars[v - 1].clone(), c));
                    }
                }
            }
        }
        // Group variable nodes in this SCC by equal potential `dist[v]`.
        let mut by_dist: HashMap<i128, Vec<usize>> = HashMap::new();
        for &v in &comp {
            if v != 0 {
                by_dist.entry(dist[v]).or_default().push(v);
            }
        }
        for group in by_dist.values() {
            if group.len() >= 2 {
                let base = &vars[group[0] - 1];
                for &v in &group[1..] {
                    eqs.push(DiffEq::VarVar(base.clone(), vars[v - 1].clone()));
                }
            }
        }
    }
    DiffSccOutcome::Eqs(eqs)
}

struct SimplexModel {
    vars: Vec<ITerm>,
    var_idx: ITermIndex,
    values: Vec<Rat>,
    tight: BitSet,
}

impl SimplexModel {
    #[crate::grows_stack]
    fn eval_term(&self, t: &ITerm) -> Option<Rat> {
        let norm = t.normalize();
        if let ITerm::Num(s) = &norm {
            return s.as_str().parse::<i128>().ok().map(Rat::from_int);
        }
        if let Some(pos) = self.var_idx.find(&norm, &self.vars) {
            return Some(self.values[pos]);
        }
        match &norm {
            ITerm::Bin(op, a, b) => {
                let va = self.eval_term(a)?;
                let vb = self.eval_term(b)?;
                match op {
                    IdxOp::Add => va.checked_add(vb),
                    IdxOp::Sub => va.checked_sub(vb),
                    IdxOp::Mul => va.checked_mul(vb),
                }
            }
            _ => None,
        }
    }

    fn is_tight(&self, t: &ITerm) -> bool {
        let norm = t.normalize();
        self.var_idx
            .find(&norm, &self.vars)
            .is_some_and(|pos| self.tight.contains(pos))
    }
}

#[inline(always)]
fn simplex_next_row(mask: &mut u64, fallback_idx: &mut usize, n_rows: usize) -> Option<usize> {
    if *mask != 0 {
        let r = mask.trailing_zeros() as usize;
        *mask &= *mask - 1;
        Some(r)
    } else if *fallback_idx < n_rows {
        let r = *fallback_idx;
        *fallback_idx += 1;
        Some(r)
    } else {
        None
    }
}

enum SimplexOutcome {
    Sat(SimplexModel),
    Unsat,
    Overflow,
}

/// Compact exact-rational Dutertre-de Moura Simplex feasibility solver for
/// Model-Based Theory Combination (MBTC), with anti-collision interior seeding,
/// post-SAT slack nudging, and zero-alloc `u64` bitmask column-indexed pivots.
fn simplex_mbtc_model(constraints: &[LinConstraint], sorts: &Sorts) -> SimplexOutcome {
    let mut vars: Vec<ITerm> = Vec::new();
    let mut var_idx = ITermIndex::new(constraints.len().max(16));

    // Collect all original variables mentioned in linear constraints.
    for c in constraints {
        for (t, coeff) in &c.terms {
            if *coeff != 0 {
                var_idx.get_or_insert(t, &mut vars);
            }
        }
    }
    let num_orig = vars.len();
    if num_orig == 0 {
        return SimplexOutcome::Sat(SimplexModel {
            vars,
            var_idx,
            values: Vec::new(),
            tight: BitSet::new(),
        });
    }

    let mut lo: Vec<Option<Rat>> = vec![None; num_orig];
    let mut hi: Vec<Option<Rat>> = vec![None; num_orig];
    let tighten_lo = |lo: &mut [Option<Rat>], v: usize, bound: Rat| {
        lo[v] = Some(match lo[v] {
            Some(old) => old.max(bound),
            None => bound,
        });
    };
    let tighten_hi = |hi: &mut [Option<Rat>], v: usize, bound: Rat| {
        hi[v] = Some(match hi[v] {
            Some(old) => old.min(bound),
            None => bound,
        });
    };

    // Sort-domain bounds on original variables.
    for (i, t) in vars.iter().enumerate() {
        match sorts.term(t) {
            Some(IntSort::Nat | IntSort::WideUnsigned) => tighten_lo(&mut lo, i, Rat::zero()),
            Some(IntSort::Bounded(l, h)) => {
                tighten_lo(&mut lo, i, Rat::from_int(l));
                tighten_hi(&mut hi, i, Rat::from_int(h));
            }
            _ => {}
        }
    }

    // Build tableau rows: each row is `(basic_var, Vec<(nonbasic_var, Rat)>)`
    // representing `basic_var = sum(coeff * nonbasic_var)` sorted by `nonbasic_var`.
    let mut rows: Vec<(usize, Vec<(usize, Rat)>)> = Vec::new();
    for c in constraints {
        match c.terms.as_slice() {
            [] => {
                if c.rhs < 0 || (c.is_eq && c.rhs != 0) {
                    return SimplexOutcome::Unsat;
                }
            }
            [(t, coeff)] if *coeff != 0 => {
                let v = var_idx.get_or_insert(t, &mut vars);
                if c.is_eq {
                    let Some(r) = Rat::new(c.rhs, *coeff) else {
                        return SimplexOutcome::Overflow;
                    };
                    tighten_lo(&mut lo, v, r);
                    tighten_hi(&mut hi, v, r);
                } else if *coeff > 0 {
                    // Integer-tightened upper bound: coeff * v <= rhs => v <= floor(rhs / coeff)
                    let Some(ub) = floor_div_i128(c.rhs, *coeff) else {
                        return SimplexOutcome::Overflow;
                    };
                    tighten_hi(&mut hi, v, Rat::from_int(ub));
                } else {
                    // coeff < 0: (-coeff) * v >= -rhs => v >= ceil(-rhs / -coeff)
                    let Some(neg_rhs) = c.rhs.checked_neg() else {
                        return SimplexOutcome::Overflow;
                    };
                    let Some(lb) = floor_div_i128(neg_rhs, -*coeff) else {
                        return SimplexOutcome::Overflow;
                    };
                    let pos_c = -*coeff;
                    let ceil_lb = neg_rhs
                        .checked_add(pos_c - 1)
                        .and_then(|num| floor_div_i128(num, pos_c))
                        .unwrap_or(lb);
                    tighten_lo(&mut lo, v, Rat::from_int(ceil_lb));
                }
            }
            terms => {
                let slack = lo.len();
                lo.push(if c.is_eq { Some(Rat::from_int(c.rhs)) } else { None });
                hi.push(Some(Rat::from_int(c.rhs)));
                let mut row_terms: Vec<(usize, Rat)> = Vec::with_capacity(terms.len());
                for (t, coeff) in terms {
                    if *coeff != 0 {
                        let v = var_idx.get_or_insert(t, &mut vars);
                        row_terms.push((v, Rat::from_int(*coeff)));
                    }
                }
                row_terms.sort_by_key(|(v, _)| *v);
                rows.push((slack, row_terms));
            }
        }
    }

    let total_vars = lo.len();
    for v in 0..total_vars {
        if let (Some(l), Some(h)) = (lo[v], hi[v]) {
            if l > h {
                return SimplexOutcome::Unsat;
            }
        }
    }

    // Per-column u64 bitmask of rows mentioning each variable (zero heap alloc for <= 128 vars, <= 64 rows).
    let n_rows = rows.len();
    let use_masks = n_rows > 0 && n_rows <= 64;
    let mut col_mask_buf = [0u64; 128];
    let mut col_mask_heap: Vec<u64> = Vec::new();
    let col_masks: &mut [u64] = if !use_masks {
        &mut []
    } else if total_vars <= 128 {
        &mut col_mask_buf[..total_vars]
    } else {
        col_mask_heap.resize(total_vars, 0u64);
        col_mask_heap.as_mut_slice()
    };
    if use_masks {
        for (row_idx, (_, terms)) in rows.iter().enumerate() {
            let bit = 1u64 << row_idx;
            for &(v, _) in terms {
                col_masks[v] |= bit;
            }
        }
    }

    // Anti-collision distinct seeding for original (non-basic) variables.
    let mut val: Vec<Rat> = vec![Rat::zero(); total_vars];
    for i in 0..num_orig {
        let seed = 1009i128 * (i as i128 + 1) + 17;
        let seed_rat = Rat::from_int(seed);
        val[i] = match (lo[i], hi[i]) {
            (None, None) => seed_rat,
            (Some(l), None) => match l.checked_add(seed_rat) {
                Some(v) => v,
                None => return SimplexOutcome::Overflow,
            },
            (None, Some(h)) => match h.checked_sub(seed_rat) {
                Some(v) => v,
                None => return SimplexOutcome::Overflow,
            },
            (Some(l), Some(h)) => {
                if l == h {
                    l
                } else {
                    let Some(span) = h.checked_sub(l) else {
                        return SimplexOutcome::Overflow;
                    };
                    let Some(frac) = Rat::new(i as i128 + 1, num_orig as i128 + 2) else {
                        return SimplexOutcome::Overflow;
                    };
                    let Some(offset) = span.checked_mul(frac) else {
                        return SimplexOutcome::Overflow;
                    };
                    match l.checked_add(offset) {
                        Some(v) => v,
                        None => return SimplexOutcome::Overflow,
                    }
                }
            }
        };
    }

    // Compute initial basic slack variable values.
    for (b, row_terms) in &rows {
        let mut sum = Rat::zero();
        for &(nb, coeff) in row_terms {
            let Some(prod) = coeff.checked_mul(val[nb]) else {
                return SimplexOutcome::Overflow;
            };
            let Some(next) = sum.checked_add(prod) else {
                return SimplexOutcome::Overflow;
            };
            sum = next;
        }
        val[*b] = sum;
    }

    let mut merged_scratch: Vec<(usize, Rat)> = Vec::new();

    // Bland's rule pivot loop.
    for _ in 0..MAX_SIMPLEX_PIVOTS {
        // Pick lowest-index basic variable violating its bounds.
        let mut violated: Option<(usize, usize, bool)> = None; // (row_idx, basic_var, below_lo)
        for (row_idx, &(b, _)) in rows.iter().enumerate() {
            let below = lo[b].is_some_and(|l| val[b] < l);
            let above = hi[b].is_some_and(|h| val[b] > h);
            if below || above {
                match violated {
                    None => violated = Some((row_idx, b, below)),
                    Some((_, best_b, _)) if b < best_b => violated = Some((row_idx, b, below)),
                    _ => {}
                }
            }
        }
        let Some((row_idx, b, below_lo)) = violated else {
            // SAT! Run one post-SAT slack nudge pass using bitmask-indexed rows.
            let mut is_basic = BitSet::new();
            for &(bv, _) in &rows {
                is_basic.insert(bv);
            }
            let mut tight = BitSet::new();
            for nb in 0..num_orig {
                if is_basic.contains(nb) {
                    continue;
                }
                let compute_slack = |dir_up: bool, val: &[Rat]| -> Option<Option<Rat>> {
                    let mut best: Option<Rat> = None;
                    let mut upd = |bound: Rat| {
                        best = Some(match best {
                            Some(old) => old.min(bound),
                            None => bound,
                        });
                    };
                    if dir_up {
                        if let Some(h) = hi[nb] {
                            upd(h.checked_sub(val[nb])?);
                        }
                    } else if let Some(l) = lo[nb] {
                        upd(val[nb].checked_sub(l)?);
                    }
                    let mut mask = if use_masks { col_masks[nb] } else { 0 };
                    let mut fb = if use_masks { n_rows } else { 0 };
                    while let Some(r_idx) = simplex_next_row(&mut mask, &mut fb, n_rows) {
                        let (bv, ref row_terms) = rows[r_idx];
                        let Ok(pos) = row_terms.binary_search_by_key(&nb, |&(v, _)| v) else {
                            continue;
                        };
                        let a = row_terms[pos].1;
                        let eff_up = if dir_up { a.is_pos() } else { a.is_neg() };
                        let abs_a = if a.is_pos() { a } else { a.neg()? };
                        if eff_up {
                            if let Some(hb) = hi[bv] {
                                let gap = hb.checked_sub(val[bv])?;
                                upd(gap.checked_div(abs_a)?);
                            }
                        } else if let Some(lb) = lo[bv] {
                            let gap = val[bv].checked_sub(lb)?;
                            upd(gap.checked_div(abs_a)?);
                        }
                    }
                    Some(best)
                };

                let up_slack = match compute_slack(true, &val) {
                    Some(s) => s,
                    None => continue,
                };
                let down_slack = match compute_slack(false, &val) {
                    Some(s) => s,
                    None => continue,
                };
                let can_up = up_slack.map_or(true, |s| s.is_pos());
                let can_down = down_slack.map_or(true, |s| s.is_pos());
                if !can_up && !can_down {
                    tight.insert(nb);
                    continue;
                }
                // Check if `val[nb]` is within `< 1` of another original variable.
                let collides = (0..num_orig)
                    .any(|other| other != nb && val[nb].min(val[other]).diff_lt_one(val[nb].max(val[other])));
                if !collides {
                    continue;
                }
                let step_opt = if can_up {
                    let cap = Rat::from_int(3 + (nb as i128));
                    match up_slack {
                        None => Some(cap),
                        Some(s) if s >= Rat::from_int(1) => Some(s.min(cap)),
                        Some(s) => s.checked_div(Rat::from_int(2)),
                    }
                } else {
                    let cap = Rat::from_int(3 + (nb as i128));
                    let mag = match down_slack {
                        None => Some(cap),
                        Some(s) if s >= Rat::from_int(1) => Some(s.min(cap)),
                        Some(s) => s.checked_div(Rat::from_int(2)),
                    };
                    mag.and_then(|m| m.neg())
                };
                if let Some(delta) = step_opt {
                    if !delta.is_zero() {
                        let mut ok = true;
                        let mut next_val = val.clone();
                        match next_val[nb].checked_add(delta) {
                            Some(v) => next_val[nb] = v,
                            None => ok = false,
                        }
                        if ok {
                            let mut mask = if use_masks { col_masks[nb] } else { 0 };
                            let mut fb = if use_masks { n_rows } else { 0 };
                            while let Some(r_idx) = simplex_next_row(&mut mask, &mut fb, n_rows) {
                                let (bv, ref row_terms) = rows[r_idx];
                                if let Ok(pos) = row_terms.binary_search_by_key(&nb, |&(v, _)| v) {
                                    let a = row_terms[pos].1;
                                    match a.checked_mul(delta).and_then(|d| next_val[bv].checked_add(d)) {
                                        Some(v) => next_val[bv] = v,
                                        None => {
                                            ok = false;
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                        if ok {
                            val = next_val;
                        }
                    }
                }
            }
            // Basic original variables whose row only mentions tight non-basics (or lo==hi) are also tight.
            for &(bv, ref row_terms) in &rows {
                if bv < num_orig {
                    let pinned = (lo[bv].is_some() && lo[bv] == hi[bv])
                        || row_terms.iter().all(|&(nb, _)| nb < num_orig && tight.contains(nb));
                    if pinned {
                        tight.insert(bv);
                    }
                }
            }
            return SimplexOutcome::Sat(SimplexModel {
                vars,
                var_idx,
                values: val[..num_orig].to_vec(),
                tight,
            });
        };

        // Find lowest-index non-basic variable `nb` in row `b` able to move `b`.
        let mut entering: Option<(usize, Rat)> = None;
        for &(nb, a) in &rows[row_idx].1 {
            let can_move = if below_lo {
                (a.is_pos() && hi[nb].map_or(true, |h| val[nb] < h))
                    || (a.is_neg() && lo[nb].map_or(true, |l| val[nb] > l))
            } else {
                (a.is_pos() && lo[nb].map_or(true, |l| val[nb] > l))
                    || (a.is_neg() && hi[nb].map_or(true, |h| val[nb] < h))
            };
            if can_move {
                match entering {
                    None => entering = Some((nb, a)),
                    Some((best_nb, _)) if nb < best_nb => entering = Some((nb, a)),
                    _ => {}
                }
            }
        }
        let Some((nb, a_bn)) = entering else {
            return SimplexOutcome::Unsat;
        };

        // Update values before pivoting using bitmask-indexed rows.
        let target = if below_lo { lo[b].unwrap() } else { hi[b].unwrap() };
        let Some(diff_b) = target.checked_sub(val[b]) else {
            return SimplexOutcome::Overflow;
        };
        let Some(delta_nb) = diff_b.checked_div(a_bn) else {
            return SimplexOutcome::Overflow;
        };
        val[b] = target;
        let Some(new_nb_val) = val[nb].checked_add(delta_nb) else {
            return SimplexOutcome::Overflow;
        };
        val[nb] = new_nb_val;
        {
            let mut mask = if use_masks { col_masks[nb] } else { 0 };
            let mut fb = if use_masks { n_rows } else { 0 };
            while let Some(other_idx) = simplex_next_row(&mut mask, &mut fb, n_rows) {
                if other_idx == row_idx {
                    continue;
                }
                let (other_b, ref other_terms) = rows[other_idx];
                if let Ok(pos) = other_terms.binary_search_by_key(&nb, |&(v, _)| v) {
                    let coeff = other_terms[pos].1;
                    let Some(inc) = coeff.checked_mul(delta_nb) else {
                        return SimplexOutcome::Overflow;
                    };
                    let Some(nv) = val[other_b].checked_add(inc) else {
                        return SimplexOutcome::Overflow;
                    };
                    val[other_b] = nv;
                }
            }
        }

        // Pivot row `row_idx`: solve `b = a_bn * nb + sum(c_j * x_j)` for `nb`:
        // `nb = (1 / a_bn) * b + sum((-c_j / a_bn) * x_j)`, keeping sorted order.
        let Some(inv_a) = Rat::from_int(1).checked_div(a_bn) else {
            return SimplexOutcome::Overflow;
        };
        let row_bit = if use_masks { 1u64 << row_idx } else { 0 };
        let mut new_pivot_row: Vec<(usize, Rat)> = Vec::with_capacity(rows[row_idx].1.len());
        let mut b_inserted = false;
        for &(v, c) in &rows[row_idx].1 {
            if v == nb {
                continue;
            }
            if !b_inserted && b < v {
                new_pivot_row.push((b, inv_a));
                b_inserted = true;
            }
            let Some(neg_c) = c.neg() else {
                return SimplexOutcome::Overflow;
            };
            let Some(nc) = neg_c.checked_div(a_bn) else {
                return SimplexOutcome::Overflow;
            };
            if !nc.is_zero() {
                new_pivot_row.push((v, nc));
            } else if use_masks {
                col_masks[v] &= !row_bit;
            }
        }
        if !b_inserted {
            new_pivot_row.push((b, inv_a));
        }
        let mut affected_mask = 0u64;
        if use_masks {
            col_masks[b] |= row_bit;
            affected_mask = col_masks[nb];
            col_masks[nb] = 0;
        }
        rows[row_idx] = (nb, new_pivot_row.clone());

        // Substitute `nb` out of only the rows mentioning `nb` via two-pointer sorted merge.
        let mut fb = if use_masks { n_rows } else { 0 };
        while let Some(other_idx) = simplex_next_row(&mut affected_mask, &mut fb, n_rows) {
            if other_idx == row_idx {
                continue;
            }
            let other_terms = &mut rows[other_idx].1;
            let Ok(pos) = other_terms.binary_search_by_key(&nb, |&(v, _)| v) else {
                continue;
            };
            let (_, factor) = other_terms.remove(pos);
            let other_bit = if use_masks { 1u64 << other_idx } else { 0 };
            merged_scratch.clear();
            let mut i = 0usize;
            let mut j = 0usize;
            while i < other_terms.len() && j < new_pivot_row.len() {
                let (ov, oc) = other_terms[i];
                let (pv, pc) = new_pivot_row[j];
                if ov == pv {
                    let Some(add_c) = factor.checked_mul(pc) else {
                        return SimplexOutcome::Overflow;
                    };
                    let Some(sum) = oc.checked_add(add_c) else {
                        return SimplexOutcome::Overflow;
                    };
                    if sum.is_zero() {
                        if use_masks {
                            col_masks[ov] &= !other_bit;
                        }
                    } else {
                        merged_scratch.push((ov, sum));
                    }
                    i += 1;
                    j += 1;
                } else if ov < pv {
                    merged_scratch.push((ov, oc));
                    i += 1;
                } else {
                    let Some(add_c) = factor.checked_mul(pc) else {
                        return SimplexOutcome::Overflow;
                    };
                    if !add_c.is_zero() {
                        if use_masks {
                            col_masks[pv] |= other_bit;
                        }
                        merged_scratch.push((pv, add_c));
                    }
                    j += 1;
                }
            }
            while i < other_terms.len() {
                merged_scratch.push(other_terms[i]);
                i += 1;
            }
            while j < new_pivot_row.len() {
                let (pv, pc) = new_pivot_row[j];
                let Some(add_c) = factor.checked_mul(pc) else {
                    return SimplexOutcome::Overflow;
                };
                if !add_c.is_zero() {
                    if use_masks {
                        col_masks[pv] |= other_bit;
                    }
                    merged_scratch.push((pv, add_c));
                }
                j += 1;
            }
            std::mem::swap(other_terms, &mut merged_scratch);
        }
    }

    SimplexOutcome::Overflow
}

/// Discover new equalities implied by linear arithmetic over e-graph
/// representatives (Nelson-Oppen Linear -> CC direction) using:
/// 1. Zero-weight SCC tight-equality extraction over difference constraints (fast path),
/// 2. Exact-rational Simplex Model-Based Theory Combination (MBTC) with `< 1`
///    sliding-window model bucketing (pruning every pair with `|M(r1) - M(r2)| >= 1`),
/// certifying every merged equality through `run_la` for exact minimal provenance.
fn propagate_la_equalities(
    eg: &mut EGraph,
    facts: &[Fact],
    la_hyps: &[PTerm],
    la_deps: &[Vec<HypId>],
    sorts: &Sorts,
    eval_app: &dyn Fn(&ITerm) -> Option<ITerm>,
) -> bool {
    // 1. Collect representatives that appear in LA constraints plus E-graph constants.
    let mut la_terms: Vec<ITerm> = Vec::new();
    for h in la_hyps {
        collect_prop_terms(h, &mut la_terms);
    }
    let mut la_reps: Vec<NodeId> = Vec::new();
    for t in &la_terms {
        if let Some(id) = eg.lookup(t) {
            let r = eg.find(id);
            if !la_reps.contains(&r) {
                la_reps.push(r);
            }
        }
    }
    for (id, node) in eg.nodes.iter().enumerate() {
        if matches!(node, ENode::Const(_)) {
            let r = eg.find(id);
            if !la_reps.contains(&r) {
                la_reps.push(r);
            }
        }
    }

    // Identify representatives that appear as arguments to `App`, `Ctor`, or `Bin` nodes
    // (merging these can trigger congruence closure).
    let mut interesting = BitSet::new();
    for node in &eg.nodes {
        match node {
            ENode::App(f, args) => {
                interesting.insert(eg.find(*f));
                for &a in args {
                    interesting.insert(eg.find(a));
                }
            }
            ENode::Ctor { args, .. } => {
                for &a in args {
                    interesting.insert(eg.find(a));
                }
            }
            ENode::Bin(_, a, b) => {
                interesting.insert(eg.find(*a));
                interesting.insert(eg.find(*b));
            }
            _ => {}
        }
    }
    if interesting.is_empty() {
        return false;
    }

    let mut constraints: Vec<LinConstraint> = Vec::new();
    for h in la_hyps {
        collect_lin_constraints(h, &mut constraints);
    }
    if constraints.is_empty() {
        return false;
    }

    let mut merged_any = false;
    let mut probes = 0usize;
    let mut omega_probes = 0usize;

    let try_certify_merge = |eg: &mut EGraph,
                             r1: NodeId,
                             r2: NodeId,
                             probes: &mut usize,
                             omega_probes: &mut usize,
                             merged_any: &mut bool| {
        let f1 = eg.find(r1);
        let f2 = eg.find(r2);
        if f1 == f2 || *probes >= MAX_BUCKET_PROBES {
            return;
        }
        if matches!(eg.nodes[f1], ENode::Const(_) | ENode::Ctor { .. })
            && matches!(eg.nodes[f2], ENode::Const(_) | ENode::Ctor { .. })
        {
            return;
        }
        *probes += 1;
        let eq_goal = PTerm::Cmp(
            IdxCmp::Eq,
            Box::new(eg.node_terms[f1].clone()),
            Box::new(eg.node_terms[f2].clone()),
        );
        if let Some(used) = run_la_probe(la_hyps, la_deps, &eq_goal, &[], sorts, omega_probes) {
            if eg.merge(f1, f2, Just::Linear(used)) {
                *merged_any = true;
            }
        }
    };

    // Stage A: Fast-path zero-weight SCC tight-equality extraction (O(V*E + V+E)).
    match extract_diff_scc_equalities(&constraints, sorts) {
        DiffSccOutcome::Unsat => {
            // Contradiction already checked or will be caught; no need to probe pairs.
            return false;
        }
        DiffSccOutcome::Eqs(diff_eqs) => {
            for deq in diff_eqs {
                match deq {
                    DiffEq::VarVar(t1, t2) => {
                        if let (Some(i1), Some(i2)) = (eg.lookup(&t1), eg.lookup(&t2)) {
                            let f1 = eg.find(i1);
                            let f2 = eg.find(i2);
                            if interesting.contains(f1) || interesting.contains(f2) {
                                try_certify_merge(eg, f1, f2, &mut probes, &mut omega_probes, &mut merged_any);
                            }
                        }
                    }
                    DiffEq::VarConst(t, c) => {
                        if let Some(i1) = eg.lookup(&t) {
                            let f1 = eg.find(i1);
                            if interesting.contains(f1)
                                && eg.class_const(f1).is_none()
                                && eg.nodes.len() < MAX_NODES
                            {
                                let eq_goal = PTerm::Cmp(
                                    IdxCmp::Eq,
                                    Box::new(eg.node_terms[f1].clone()),
                                    Box::new(ITerm::Num(c.to_string().into())),
                                );
                                if probes < MAX_BUCKET_PROBES {
                                    probes += 1;
                                    if let Some(used) = run_la_probe(
                                        la_hyps,
                                        la_deps,
                                        &eq_goal,
                                        &[],
                                        sorts,
                                        &mut omega_probes,
                                    ) {
                                        let nc = eg.intern_const(c);
                                        if eg.merge(f1, nc, Just::Linear(used)) {
                                            merged_any = true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Stage B: Exact-rational Simplex Model-Based Theory Combination (MBTC).
    // Prunes every pair with |M(r1) - M(r2)| >= 1 (sound for integer Farkas LA).
    match simplex_mbtc_model(&constraints, sorts) {
        SimplexOutcome::Unsat => {
            // Linear system is infeasible; stop probing and let LA contradiction handle it.
        }
        SimplexOutcome::Sat(model) => {
            // 1. Check tightly pinned interesting variables equal to an integer constant.
            for &r in &la_reps {
                let fr = eg.find(r);
                if !interesting.contains(fr) || eg.class_const(fr).is_some() {
                    continue;
                }
                if model.is_tight(&eg.node_terms[fr]) {
                    if let Some(c) = model.eval_term(&eg.node_terms[fr]).and_then(|v| v.as_int()) {
                        if probes < MAX_BUCKET_PROBES && eg.nodes.len() < MAX_NODES {
                            probes += 1;
                            let eq_goal = PTerm::Cmp(
                                IdxCmp::Eq,
                                Box::new(eg.node_terms[fr].clone()),
                                Box::new(ITerm::Num(c.to_string().into())),
                            );
                            if let Some(used) = run_la_probe(
                                la_hyps,
                                la_deps,
                                &eq_goal,
                                &[],
                                sorts,
                                &mut omega_probes,
                            ) {
                                let nc = eg.intern_const(c);
                                if eg.merge(fr, nc, Just::Linear(used)) {
                                    merged_any = true;
                                }
                            }
                        }
                    }
                }
            }

            // 2. Bucket terms by model value and slide a `< 1` window over sorted values.
            let mut valued: Vec<(Rat, NodeId)> = Vec::new();
            for &r in &la_reps {
                let fr = eg.find(r);
                if valued.iter().any(|(_, existing)| *existing == fr) {
                    continue;
                }
                if let Some(v) = model.eval_term(&eg.node_terms[fr]) {
                    valued.push((v, fr));
                }
            }
            valued.sort_by(|(v1, id1), (v2, id2)| v1.cmp(v2).then_with(|| id1.cmp(id2)));

            for i in 0..valued.len() {
                if probes >= MAX_BUCKET_PROBES {
                    break;
                }
                let (v1, r1) = valued[i];
                for &(v2, r2) in &valued[i + 1..] {
                    if !v1.diff_lt_one(v2) {
                        break;
                    }
                    let f1 = eg.find(r1);
                    let f2 = eg.find(r2);
                    if f1 == f2 {
                        continue;
                    }
                    if !interesting.contains(f1) && !interesting.contains(f2) {
                        continue;
                    }
                    try_certify_merge(eg, f1, f2, &mut probes, &mut omega_probes, &mut merged_any);
                    if probes >= MAX_BUCKET_PROBES {
                        break;
                    }
                }
            }
        }
        SimplexOutcome::Overflow => {
            // Graceful bounded fallback if extreme coefficients overflow i128.
            let mut fb_probes = 0usize;
            for i in 0..la_reps.len() {
                for j in (i + 1)..la_reps.len() {
                    if fb_probes >= MAX_FALLBACK_PROBES {
                        break;
                    }
                    let f1 = eg.find(la_reps[i]);
                    let f2 = eg.find(la_reps[j]);
                    if f1 == f2 || (!interesting.contains(f1) && !interesting.contains(f2)) {
                        continue;
                    }
                    let before = probes;
                    try_certify_merge(eg, f1, f2, &mut probes, &mut omega_probes, &mut merged_any);
                    if probes > before {
                        fb_probes += 1;
                    }
                }
                if fb_probes >= MAX_FALLBACK_PROBES {
                    break;
                }
            }
        }
    }

    if merged_any {
        eg.propagate(eval_app, facts, sorts);
    }
    merged_any
}

fn pick_split(
    facts: &[Fact],
    ctor_info: &dyn Fn(&str) -> Option<CtorInfo>,
) -> Option<(usize, Vec<HypId>, PTerm, PTerm)> {
    // 1. Prefer explicit disjunctions `a || b` (including De Morgan `Not (a && b)`).
    for (idx, f) in facts.iter().enumerate() {
        if let PTerm::Or(a, b) = &f.prop {
            let mut deps = Vec::new();
            push_fact_deps(&mut deps, f);
            return Some((idx, deps, (**a).clone(), (**b).clone()));
        }
    }
    // 2. Fall back to splitting numeric disequalities `a /= b` into `a < b || b < a`
    //    (never split algebraic constructor disequalities into `<`).
    for (idx, f) in facts.iter().enumerate() {
        if let PTerm::Cmp(IdxCmp::Ne, a, b) = &f.prop {
            let is_ctor = |t: &ITerm| match t {
                ITerm::Var(s) | ITerm::Fn(s) => {
                    EGraph::ctor_name(s.as_str()).is_some()
                        || ctor_info(s.strip_prefix("ctor:").unwrap_or(s)).is_some()
                }
                ITerm::TyFamily(s, args) => {
                    (args.is_empty() && EGraph::ctor_name(s.as_str()).is_some())
                        || ctor_info(s.strip_prefix("ctor:").unwrap_or(s)).is_some()
                }
                ITerm::Inst(inst) => match &inst.head {
                    crate::types::IndexHead::Function(id) => {
                        EGraph::ctor_name(id.as_str()).is_some()
                            || ctor_info(id.strip_prefix("ctor:").unwrap_or(id)).is_some()
                    }
                    _ => false,
                },
                ITerm::App(f, args) => {
                    let (head, flat_args) = EGraph::flatten_app(f, args);
                    EGraph::head_ctor_str(head).is_some_and(|s| {
                        let clean = s.strip_prefix("ctor:").unwrap_or(s);
                        ctor_info(clean).is_some_and(|(_, arity)| arity == flat_args.len())
                    })
                }
                _ => false,
            };
            if !is_ctor(a) && !is_ctor(b) {
                let mut deps = Vec::new();
                push_fact_deps(&mut deps, f);
                return Some((
                    idx,
                    deps,
                    PTerm::Cmp(IdxCmp::Lt, a.clone(), b.clone()),
                    PTerm::Cmp(IdxCmp::Lt, b.clone(), a.clone()),
                ));
            }
        }
    }
    None
}

#[crate::grows_stack]
fn solve_branch(
    facts: &[Fact],
    goal: &PTerm,
    sorts: &Sorts,
    eval_app: &dyn Fn(&ITerm) -> Option<ITerm>,
    ctor_info: &dyn Fn(&str) -> Option<CtorInfo>,
    split_depth: usize,
    budget: &mut usize,
) -> Option<Vec<HypId>> {
    let goal = normalize_prop(goal);

    if matches!(goal, PTerm::Lit(true)) {
        return Some(Vec::new());
    }

    // Invertible conjunction split on the goal.
    if let PTerm::And(a, b) = &goal {
        let mut u1 = solve_branch(facts, a, sorts, eval_app, ctor_info, split_depth, budget)?;
        let u2 = solve_branch(facts, b, sorts, eval_app, ctor_info, split_depth, budget)?;
        merge_hyps(&mut u1, &u2);
        return Some(u1);
    }

    // Build and saturate the E-graph for this branch.
    let mut active_facts: Vec<Fact> = facts.to_vec();
    let mut quant_rules: Vec<ematch::QuantRule> = Vec::new();
    for f in &active_facts {
        if let Some(q) = ematch::extract_quant_rule(f) {
            quant_rules.push(q);
        }
    }
    let mut em_state = ematch::EmatchState::default();
    let mut em_rounds = 0usize;

    let mut eg = EGraph::new(ctor_info);
    for f in &active_facts {
        intern_prop_terms(&mut eg, &f.prop);
    }
    intern_prop_terms(&mut eg, &goal);
    for f in &active_facts {
        match &f.prop {
            PTerm::Eq(a, b) | PTerm::Cmp(IdxCmp::Eq, a, b) => {
                assert_equality_deps(&mut eg, fact_just(f), a, b);
            }
            _ => {}
        }
    }
    eg.propagate(eval_app, &active_facts, sorts);

    // Nelson-Oppen combination loop: CC <-> E-Matching <-> Linear Arithmetic (plus Presburger omega fallback).
    for round in 0..MAX_NO_ROUNDS {
        if let Some(used) = check_cc_contradiction(&eg, &active_facts) {
            return Some(used);
        }
        if let Some(used) = check_cc_goal(&eg, &active_facts, &goal, sorts, eval_app) {
            return Some(used);
        }

        // For disjunctive goals, try proving either disjunct directly before
        // paying for LA/case splitting.
        if let PTerm::Or(a, b) = &goal {
            if let Some(used) = check_cc_goal(&eg, &active_facts, a, sorts, eval_app)
                .or_else(|| check_cc_goal(&eg, &active_facts, b, sorts, eval_app))
            {
                return Some(used);
            }
        }

        // CC -> Linear Arithmetic (fast linear solver first, then E-Matching, then Presburger `omega`).
        let (la_hyps, la_deps) = build_la_context(&eg, &active_facts, sorts);
        let mut goal_deps = Vec::new();
        let rewritten_goal = eg.rewrite_prop_for_la(&goal, &mut goal_deps);

        if let Some(used) = run_la_fast(&la_hyps, &la_deps, &rewritten_goal, &goal_deps, sorts) {
            return Some(used);
        }
        // Check if the hypotheses alone are linearly unsatisfiable (ex falso).
        if let Some(used) = run_la_fast(&la_hyps, &la_deps, &PTerm::Lit(false), &[], sorts) {
            return Some(used);
        }
        if let PTerm::Or(a, b) = &goal {
            let mut gd_a = Vec::new();
            let ra = eg.rewrite_prop_for_la(a, &mut gd_a);
            if let Some(used) = run_la_fast(&la_hyps, &la_deps, &ra, &gd_a, sorts) {
                return Some(used);
            }
            let mut gd_b = Vec::new();
            let rb = eg.rewrite_prop_for_la(b, &mut gd_b);
            if let Some(used) = run_la_fast(&la_hyps, &la_deps, &rb, &gd_b, sorts) {
                return Some(used);
            }
        }

        // Pattern-guided congruence-aware E-matching & modulo-CC/LA modus ponens.
        if (!quant_rules.is_empty()
            || active_facts.iter().any(|f| matches!(f.prop, PTerm::Implies(..))))
            && em_rounds < MAX_EMATCH_ROUNDS
        {
            if ematch::saturate_round(
                &mut eg,
                &mut active_facts,
                &mut quant_rules,
                &mut em_state,
                sorts,
                eval_app,
                &la_hyps,
                &la_deps,
            ) {
                em_rounds += 1;
                eg.propagate(eval_app, &active_facts, sorts);
                continue;
            }
        }

        if let Some(used) = run_la_omega(&la_hyps, &la_deps, &rewritten_goal, &goal_deps, sorts) {
            return Some(used);
        }
        if let Some(used) = run_la_omega(&la_hyps, &la_deps, &PTerm::Lit(false), &[], sorts) {
            return Some(used);
        }
        if let PTerm::Or(a, b) = &goal {
            let mut gd_a = Vec::new();
            let ra = eg.rewrite_prop_for_la(a, &mut gd_a);
            if let Some(used) = run_la_omega(&la_hyps, &la_deps, &ra, &gd_a, sorts) {
                return Some(used);
            }
            let mut gd_b = Vec::new();
            let rb = eg.rewrite_prop_for_la(b, &mut gd_b);
            if let Some(used) = run_la_omega(&la_hyps, &la_deps, &rb, &gd_b, sorts) {
                return Some(used);
            }
        }

        // Linear Arithmetic -> CC equality sharing.
        if round + 1 < MAX_NO_ROUNDS
            && propagate_la_equalities(&mut eg, &active_facts, &la_hyps, &la_deps, sorts, eval_app)
        {
            continue;
        }
        break;
    }

    // Bounded case splitting on disjunctive hypotheses.
    if split_depth > 0 && *budget > 0 {
        if let Some((idx, split_deps, left, right)) = pick_split(&active_facts, ctor_info) {
            *budget -= 1;
            let mut base: Vec<Fact> = Vec::with_capacity(active_facts.len());
            for (i, f) in active_facts.iter().enumerate() {
                if i != idx {
                    base.push(f.clone());
                }
            }
            let (split_h, split_extra) = match split_deps.split_first() {
                Some((&h, r)) => (h, r),
                None => (SENTINEL_HYP, &[][..]),
            };
            let mut left_facts = base.clone();
            flatten_fact_with_deps(split_h, split_extra, &left, &mut left_facts);
            if let Some(mut u1) = solve_branch(
                &left_facts,
                &goal,
                sorts,
                eval_app,
                ctor_info,
                split_depth - 1,
                budget,
            ) {
                let mut right_facts = base;
                flatten_fact_with_deps(split_h, split_extra, &right, &mut right_facts);
                if let Some(u2) = solve_branch(
                    &right_facts,
                    &goal,
                    sorts,
                    eval_app,
                    ctor_info,
                    split_depth - 1,
                    budget,
                ) {
                    merge_hyps(&mut u1, &u2);
                    merge_hyps(&mut u1, &split_deps);
                    return Some(u1);
                }
            }
        }
    }

    // General negation goal `Not p`: try proving `False` under assumption `p`.
    if let PTerm::Not(inner) = &goal {
        if *budget > 0 {
            *budget -= 1;
            let mut extended = active_facts.clone();
            flatten_fact(SENTINEL_HYP, inner, &mut extended);
            if let Some(used) = solve_branch(
                &extended,
                &PTerm::Lit(false),
                sorts,
                eval_app,
                ctor_info,
                split_depth.min(2),
                budget,
            ) {
                return Some(used);
            }
        }
    }

    // Disjunctive goal fallback when no case split closed it directly.
    if let PTerm::Or(a, b) = &goal {
        if let Some(u) = solve_branch(&active_facts, a, sorts, eval_app, ctor_info, 0, budget)
            .or_else(|| solve_branch(&active_facts, b, sorts, eval_app, ctor_info, 0, budget))
        {
            return Some(u);
        }
    }

    None
}

/// Entry point for the `grind` tactic without custom function reduction.
pub fn grind_solve(
    hyps: &[PTerm],
    num_ev_items: usize,
    goal: &PTerm,
    sorts: &Sorts,
) -> Option<Vec<usize>> {
    grind_solve_with_eval(hyps, num_ev_items, goal, sorts, &|_| None)
}

/// Entry point for the `grind` tactic with a total-function evaluator callback
/// so symbolic applications whose arguments become equivalent to constants can
/// reduce inside the E-graph with exact proof-forest explanations.
///
/// - `hyps[0..num_ev_items]` are scoped evidence items (oldest first, newest last);
///   the returned vector contains the exact indices `< num_ev_items` that were used.
/// - `hyps[num_ev_items..]` are ambient refinement/result invariants that never go stale.
pub fn grind_solve_with_eval(
    hyps: &[PTerm],
    num_ev_items: usize,
    goal: &PTerm,
    sorts: &Sorts,
    eval_app: &dyn Fn(&ITerm) -> Option<ITerm>,
) -> Option<Vec<usize>> {
    grind_solve_with_eval_and_ctors(hyps, num_ev_items, goal, sorts, eval_app, &|_| None)
}

/// Entry point for `grind` with both a total-function evaluator callback and
/// an inductive constructor lookup callback (`(owner_type_id, runtime_arity)`).
pub fn grind_solve_with_eval_and_ctors(
    hyps: &[PTerm],
    num_ev_items: usize,
    goal: &PTerm,
    sorts: &Sorts,
    eval_app: &dyn Fn(&ITerm) -> Option<ITerm>,
    ctor_info: &dyn Fn(&str) -> Option<CtorInfo>,
) -> Option<Vec<usize>> {
    let mut facts: Vec<Fact> = Vec::new();
    // Iterate evidence items newest-first and skip older exact duplicates so a
    // freshly re-derived fact is preferred over a shadowed stale one.
    let ev_len = num_ev_items.min(hyps.len());
    for i in (0..ev_len).rev() {
        let h = &hyps[i];
        if hyps[i + 1..ev_len].iter().any(|later| later == h) {
            continue;
        }
        flatten_fact(i, h, &mut facts);
    }
    for (offset, h) in hyps[ev_len..].iter().enumerate() {
        flatten_fact(ev_len + offset, h, &mut facts);
    }

    let mut budget = MAX_SPLIT_BRANCHES;
    let used = solve_branch(
        &facts,
        goal,
        sorts,
        eval_app,
        ctor_info,
        MAX_SPLIT_DEPTH,
        &mut budget,
    )?;
    let mut ev_used: Vec<usize> = used
        .into_iter()
        .filter(|&i| i < num_ev_items)
        .collect();
    ev_used.sort_unstable();
    ev_used.dedup();
    Some(ev_used)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(s: &str) -> ITerm {
        ITerm::Var(s.into())
    }

    fn num(n: i128) -> ITerm {
        ITerm::Num(n.to_string().into())
    }

    fn app(f: &str, args: Vec<ITerm>) -> ITerm {
        ITerm::App(Box::new(ITerm::Fn(f.into())), args)
    }

    fn eq(a: ITerm, b: ITerm) -> PTerm {
        PTerm::Cmp(IdxCmp::Eq, Box::new(a), Box::new(b))
    }

    fn ne(a: ITerm, b: ITerm) -> PTerm {
        PTerm::Cmp(IdxCmp::Ne, Box::new(a), Box::new(b))
    }

    fn le(a: ITerm, b: ITerm) -> PTerm {
        PTerm::Cmp(IdxCmp::Le, Box::new(a), Box::new(b))
    }

    fn lt(a: ITerm, b: ITerm) -> PTerm {
        PTerm::Cmp(IdxCmp::Lt, Box::new(a), Box::new(b))
    }

    fn add(a: ITerm, b: ITerm) -> ITerm {
        ITerm::Bin(IdxOp::Add, Box::new(a), Box::new(b))
    }

    fn nat_sorts(names: &[&str]) -> Sorts {
        Sorts {
            vars: names.iter().map(|s| ((*s).to_string(), IntSort::Nat)).collect(),
            fns: vec![],
            values: vec![],
        }
    }

    #[test]
    fn nested_and_multi_arg_congruence_with_minimal_explanation() {
        // h0: unrelated stale-like fact, h1: a == b, h2: c == d
        let hyps = vec![
            lt(var("z"), num(5)),
            eq(var("a"), var("b")),
            eq(var("c"), var("d")),
        ];
        let goal = eq(
            app("f", vec![app("g", vec![var("a")]), var("c")]),
            app("f", vec![app("g", vec![var("b")]), var("d")]),
        );
        let used = grind_solve(&hyps, hyps.len(), &goal, &nat_sorts(&["a", "b", "c", "d", "z"]))
            .expect("congruence should succeed");
        // Must cite ONLY h1 and h2, never unrelated h0.
        assert_eq!(used, vec![1, 2]);
    }

    #[test]
    fn non_congruent_and_partial_congruence_rejected() {
        let hyps = vec![eq(var("a"), var("b"))];
        let sorts = nat_sorts(&["a", "b", "c", "d"]);
        // f a == g b must fail
        assert!(grind_solve(
            &hyps,
            hyps.len(),
            &eq(app("f", vec![var("a")]), app("g", vec![var("b")])),
            &sorts,
        )
        .is_none());
        // h a c == h b d must fail (c != d)
        assert!(grind_solve(
            &hyps,
            hyps.len(),
            &eq(app("h", vec![var("a"), var("c")]), app("h", vec![var("b"), var("d")])),
            &sorts,
        )
        .is_none());
    }

    #[test]
    fn cc_plus_linear_both_directions() {
        let sorts = nat_sorts(&["a", "b", "x", "y", "n"]);
        // CC -> Linear: a == b && f b + 1 <= n |- f a < n
        let hyps = vec![
            eq(var("a"), var("b")),
            le(add(app("f", vec![var("b")]), num(1)), var("n")),
        ];
        let used = grind_solve(&hyps, hyps.len(), &lt(app("f", vec![var("a")]), var("n")), &sorts)
            .expect("CC -> LA should succeed");
        assert_eq!(used, vec![0, 1]);

        // Linear -> CC: x <= y && y <= x |- f x == f y
        let hyps2 = vec![le(var("x"), var("y")), le(var("y"), var("x"))];
        let used2 = grind_solve(
            &hyps2,
            hyps2.len(),
            &eq(app("f", vec![var("x")]), app("f", vec![var("y")])),
            &sorts,
        )
        .expect("LA -> CC should succeed");
        assert_eq!(used2, vec![0, 1]);
    }

    #[test]
    fn distinct_constants_and_disequality_contradiction() {
        let sorts = nat_sorts(&["a", "b", "x", "y"]);
        // a == 0 && b == 1 && a == b |- x < y (ex falso)
        let hyps = vec![eq(var("a"), num(0)), eq(var("b"), num(1)), eq(var("a"), var("b"))];
        let used = grind_solve(&hyps, hyps.len(), &lt(var("x"), var("y")), &sorts)
            .expect("0 == 1 contradiction should discharge any goal");
        assert_eq!(used, vec![0, 1, 2]);

        // Contrapositive of congruence: f a /= f b |- a /= b
        let hyps2 = vec![ne(app("f", vec![var("a")]), app("f", vec![var("b")]))];
        let used2 = grind_solve(&hyps2, hyps2.len(), &ne(var("a"), var("b")), &sorts)
            .expect("contrapositive of congruence should prove a /= b");
        assert_eq!(used2, vec![0]);
    }

    #[test]
    fn bounded_case_split_unions_branch_explanations() {
        let sorts = nat_sorts(&["a"]);
        // h0: a == 1 || a == 2, h1: f 1 == 10, h2: f 2 == 10 |- f a == 10
        let hyps = vec![
            PTerm::Or(Box::new(eq(var("a"), num(1))), Box::new(eq(var("a"), num(2)))),
            eq(app("f", vec![num(1)]), num(10)),
            eq(app("f", vec![num(2)]), num(10)),
        ];
        let used = grind_solve(&hyps, hyps.len(), &eq(app("f", vec![var("a")]), num(10)), &sorts)
            .expect("case split should prove f a == 10");
        assert_eq!(used, vec![0, 1, 2]);
    }

    #[test]
    fn deep_nelson_oppen_ping_pong_beyond_four_rounds() {
        // 7-hop alternating LA -> CC -> LA -> CC -> ... chain.
        let mut names = vec!["x0".to_string(), "y0".to_string()];
        let mut hyps = vec![le(var("x0"), var("y0")), le(var("y0"), var("x0"))];
        let mut prev_l = app("f", vec![var("x0")]);
        let mut prev_r = app("f", vec![var("y0")]);
        for k in 1..=6 {
            let xk = format!("x{k}");
            let yk = format!("y{k}");
            names.push(xk.clone());
            names.push(yk.clone());
            // Squeezes xk == prev_l (via prev_l == prev_r from CC) and yk == prev_r.
            hyps.push(le(var(&xk), prev_l.clone()));
            hyps.push(le(prev_r.clone(), var(&xk)));
            hyps.push(le(var(&yk), prev_r.clone()));
            hyps.push(le(prev_l.clone(), var(&yk)));
            prev_l = app("f", vec![var(&xk)]);
            prev_r = app("f", vec![var(&yk)]);
        }
        let sorts = Sorts {
            vars: names.into_iter().map(|s| (s, IntSort::Nat)).collect(),
            fns: vec![],
            values: vec![],
        };
        let goal = eq(prev_l, prev_r);
        let used = grind_solve(&hyps, hyps.len(), &goal, &sorts)
            .expect("7-hop alternating LA <-> CC chain should converge to fixed point");
        assert!(!used.is_empty());
    }

    #[test]
    fn wide_context_mbtc_prunes_unrelated_variables() {
        // 24 unrelated linear variables u_0..u_23 (would yield >276 pairwise
        // combinations, far above the old 48-probe blind cutoff) plus one
        // 3-variable entailed equality at the end.
        let mut names: Vec<String> = (0..24).map(|i| format!("u{i}")).collect();
        names.push("a".to_string());
        names.push("b".to_string());
        names.push("c".to_string());
        let mut hyps: Vec<PTerm> = Vec::new();
        for i in 0..24 {
            let ui = format!("u{i}");
            // Mention f(u_i) so every u_i is an "interesting" App argument!
            hyps.push(le(var(&ui), num(100 + i as i128)));
            hyps.push(le(app("f", vec![var(&ui)]), num(500)));
        }
        // 3-variable general linear equality at the end: a + b <= 10, a >= 5, b >= 5 => a == 5, b == 5.
        let h_sum = hyps.len();
        hyps.push(le(add(var("a"), var("b")), num(10)));
        let h_a = hyps.len();
        hyps.push(le(num(5), var("a")));
        let h_b = hyps.len();
        hyps.push(le(num(5), var("b")));
        let sorts = Sorts {
            vars: names.into_iter().map(|s| (s, IntSort::Nat)).collect(),
            fns: vec![],
            values: vec![],
        };
        let goal = eq(app("f", vec![var("a")]), app("f", vec![num(5)]));
        let used = grind_solve(&hyps, hyps.len(), &goal, &sorts)
            .expect("MBTC should prune unrelated variables and solve 3-var equality");
        assert_eq!(used, vec![h_sum, h_a, h_b]);
    }

    #[test]
    fn fractional_simplex_model_still_catches_integer_equality() {
        // 0 <= 2 * x <= 1 has rational model x = 1/4, but over integers forces x == 0.
        let sorts = nat_sorts(&["x"]);
        let two_x = ITerm::Bin(IdxOp::Mul, Box::new(num(2)), Box::new(var("x")));
        let hyps = vec![le(two_x, num(1))];
        let goal = eq(app("f", vec![var("x")]), app("f", vec![num(0)]));
        let used = grind_solve(&hyps, hyps.len(), &goal, &sorts)
            .expect("integer-tightened MBTC should prove f x == f 0 from 2*x <= 1");
        assert_eq!(used, vec![0]);
    }

    #[test]
    fn polynomial_ring_congruence_and_substitution_with_minimal_explanations() {
        let mul = |a: ITerm, b: ITerm| ITerm::Bin(IdxOp::Mul, Box::new(a), Box::new(b));
        let sub = |a: ITerm, b: ITerm| ITerm::Bin(IdxOp::Sub, Box::new(a), Box::new(b));
        let sorts = nat_sorts(&["a", "b", "c", "x", "y", "z", "u"]);

        // 1. Distributivity under uninterpreted congruence: f((a + b) * c) == f(a * c + b * c).
        let goal1 = eq(
            app("f", vec![mul(add(var("a"), var("b")), var("c"))]),
            app("f", vec![add(mul(var("a"), var("c")), mul(var("b"), var("c")))]),
        );
        let used1 = grind_solve(&[], 0, &goal1, &sorts)
            .expect("ring congruence should prove distributivity under f");
        assert!(used1.is_empty(), "pure ring identity must cite no hypotheses");

        // 2. Hypothesis substitution + polynomial expansion + minimal explanation:
        // h0: u == u (unrelated), h1: x + y == z |- f(x * (a + b) + y * (a + b)) == f(z * a + z * b)
        let hyps2 = vec![
            eq(var("u"), var("u")),
            eq(add(var("x"), var("y")), var("z")),
        ];
        let lhs2 = app(
            "f",
            vec![add(
                mul(var("x"), add(var("a"), var("b"))),
                mul(var("y"), add(var("a"), var("b"))),
            )],
        );
        let rhs2 = app("f", vec![add(mul(var("z"), var("a")), mul(var("z"), var("b")))]);
        let used2 = grind_solve(&hyps2, hyps2.len(), &eq(lhs2, rhs2), &sorts)
            .expect("ring congruence with substitution should prove factored equality");
        assert_eq!(used2, vec![1], "must cite only h1, never unrelated h0");

        // 3. Quadratic expansion modulo linear equality:
        // h0: u == u (unrelated), h1: a == b + 1 |- f(a * a) == f(b * b + 2 * b + 1)
        let hyps3 = vec![
            eq(var("u"), var("u")),
            eq(var("a"), add(var("b"), num(1))),
        ];
        let rhs3 = add(
            add(mul(var("b"), var("b")), mul(num(2), var("b"))),
            num(1),
        );
        let used3 = grind_solve(
            &hyps3,
            hyps3.len(),
            &eq(app("f", vec![mul(var("a"), var("a"))]), app("f", vec![rhs3])),
            &sorts,
        )
        .expect("quadratic expansion modulo a == b + 1 should succeed");
        assert_eq!(used3, vec![1]);

        // 4. Polynomial congruence bridged into Linear Arithmetic:
        // h0: a * (b + c) <= 10 |- a * b + a * c <= 11
        let hyps4 = vec![le(mul(var("a"), add(var("b"), var("c"))), num(10))];
        let goal4 = le(
            add(mul(var("a"), var("b")), mul(var("a"), var("c"))),
            num(11),
        );
        let used4 = grind_solve(&hyps4, hyps4.len(), &goal4, &sorts)
            .expect("ring-merged non-linear product should bridge into LA");
        assert_eq!(used4, vec![0]);

        // 5. Ring cancellation contradiction:
        // h0: (a + b) * c - a * c - b * c == 1 |- False
        let diff_term = sub(
            sub(mul(add(var("a"), var("b")), var("c")), mul(var("a"), var("c"))),
            mul(var("b"), var("c")),
        );
        let used5 = grind_solve(&[eq(diff_term, num(1))], 1, &PTerm::Lit(false), &sorts)
            .expect("ring cancellation to 0 == 1 should derive contradiction");
        assert_eq!(used5, vec![0]);
    }

    #[test]
    fn gcd_deglex_and_product_monotonicity() {
        let mul = |a: ITerm, b: ITerm| ITerm::Bin(IdxOp::Mul, Box::new(a), Box::new(b));
        let gt = |a: ITerm, b: ITerm| PTerm::Cmp(IdxCmp::Gt, Box::new(a), Box::new(b));
        let sorts = nat_sorts(&["a", "b", "c", "d", "e", "i", "j", "rows", "cols", "u"]);

        // 1. Content-GCD division: u == u, 2*a + 2*b == 2*c |- f(a + b) == f(c)
        let hyps1 = vec![
            eq(var("u"), var("u")),
            eq(
                add(mul(num(2), var("a")), mul(num(2), var("b"))),
                mul(num(2), var("c")),
            ),
        ];
        let used1 = grind_solve(
            &hyps1,
            hyps1.len(),
            &eq(app("f", vec![add(var("a"), var("b"))]), app("f", vec![var("c")])),
            &sorts,
        )
        .expect("content-GCD division should prove f(a + b) == f(c)");
        assert_eq!(used1, vec![1], "must cite only scaled equality h1");

        // 2. Integer divisibility contradiction: 2*a + 2*b == 1 |- False
        let used2 = grind_solve(
            &[eq(
                add(mul(num(2), var("a")), mul(num(2), var("b"))),
                num(1),
            )],
            1,
            &PTerm::Lit(false),
            &sorts,
        )
        .expect("gcd(2, 2) = 2 does not divide 1 -> contradiction");
        assert_eq!(used2, vec![0]);

        // 3. Bounded deglex nonlinear reduction: a * b == c * d |- f(a * b * e) == f(c * d * e)
        let hyps3 = vec![
            eq(var("u"), var("u")),
            eq(mul(var("a"), var("b")), mul(var("c"), var("d"))),
        ];
        let used3 = grind_solve(
            &hyps3,
            hyps3.len(),
            &eq(
                app("f", vec![mul(mul(var("a"), var("b")), var("e"))]),
                app("f", vec![mul(mul(var("c"), var("d")), var("e"))]),
            ),
            &sorts,
        )
        .expect("deglex nonlinear reduction should prove f(a*b*e) == f(c*d*e)");
        assert_eq!(used3, vec![1]);

        // 4. 2D strided indexing monotonicity: i < rows, j < cols, cols :: Nat |- i*cols + j < rows*cols
        let hyps4 = vec![
            eq(var("u"), var("u")),
            lt(var("i"), var("rows")),
            lt(var("j"), var("cols")),
        ];
        let used4 = grind_solve(
            &hyps4,
            hyps4.len(),
            &lt(
                add(mul(var("i"), var("cols")), var("j")),
                mul(var("rows"), var("cols")),
            ),
            &sorts,
        )
        .expect("product monotonicity should prove i*cols + j < rows*cols");
        assert_eq!(used4, vec![1, 2], "must cite both bounds and omit unrelated u == u");

        // 5. Strict positivity: a > 0, b > 0 |- a * b > 0 (signed Int sort)
        let int_sorts = Sorts {
            vars: ["a", "b", "c"]
                .into_iter()
                .map(|s| (s.to_string(), IntSort::Int))
                .collect(),
            fns: vec![],
            values: vec![],
        };
        let used5 = grind_solve(
            &[gt(var("a"), num(0)), gt(var("b"), num(0))],
            2,
            &gt(mul(var("a"), var("b")), num(0)),
            &int_sorts,
        )
        .expect("a > 0 && b > 0 should prove a * b > 0 via Rule M2");
        assert_eq!(used5, vec![0, 1]);

        // 6. Negative soundness: signed factor c :: Int without c >= 0 must NOT satisfy a <= b |- a*c <= b*c.
        let bad6 = grind_solve(
            &[le(var("a"), var("b"))],
            1,
            &le(mul(var("a"), var("c")), mul(var("b"), var("c"))),
            &int_sorts,
        );
        assert!(bad6.is_none(), "unconstrained signed c must not prove a*c <= b*c");
    }

    #[test]
    fn bitset_var_mask_and_wide_egraph_parity() {
        // 1. BitSet inline + >= 1024 overflow behavior.
        let mut bs = BitSet::new();
        assert!(bs.is_empty());
        assert!(bs.insert(0));
        assert!(!bs.insert(0));
        assert!(bs.insert(63));
        assert!(bs.insert(1023));
        assert!(bs.insert(1024));
        assert!(bs.insert(2049));
        assert!(bs.contains(0) && bs.contains(63) && bs.contains(1023) && bs.contains(1024) && bs.contains(2049));
        assert!(!bs.contains(64) && !bs.contains(1025));
        bs.clear_bit(1024);
        assert!(!bs.contains(1024) && bs.contains(2049));

        // 2. High-NodeId (>= 63) polynomial rules + O(1) const contradiction + wide E-graph.
        let mul = |a: ITerm, b: ITerm| ITerm::Bin(IdxOp::Mul, Box::new(a), Box::new(b));
        let names: Vec<String> = (0..75).map(|i| format!("w{i}")).collect();
        let name_refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
        let sorts = nat_sorts(&name_refs);

        let mut hyps = Vec::new();
        for i in 0..70 {
            hyps.push(eq(var(&names[i]), add(var(&names[i + 1]), num(1))));
        }
        hyps.push(eq(var("w70"), num(3)));
        hyps.push(eq(var("w71"), add(var("w72"), num(2))));
        hyps.push(eq(mul(var("w73"), var("w74")), num(5)));
        let used = grind_solve(
            &hyps,
            hyps.len(),
            &eq(
                app("f", vec![add(var("w0"), mul(var("w71"), var("w71")))]),
                app("f", vec![add(num(73), add(mul(var("w72"), var("w72")), add(mul(num(4), var("w72")), num(4))))]),
            ),
            &sorts,
        )
        .expect("high-NodeId polynomial rule must still fire past 63 nodes");
        assert!(used.contains(&71));
        assert!(!used.contains(&72));

        // 3. O(1) class_const contradiction when distinct constants share an e-class.
        let contra_used = grind_solve(
            &[
                eq(var("w0"), num(7)),
                eq(var("w0"), var("w1")),
                eq(var("w1"), num(9)),
            ],
            3,
            &PTerm::Lit(false),
            &sorts,
        )
        .expect("7 == 9 through chain should trigger const contradiction");
        assert_eq!(contra_used, vec![0, 1, 2]);
    }

    #[test]
    fn groebner_spoly_cancellation_and_signed_nonlinear() {
        let mul = |a: ITerm, b: ITerm| ITerm::Bin(IdxOp::Mul, Box::new(a), Box::new(b));
        let sorts = Sorts {
            vars: ["a", "b", "c", "d", "e", "x", "y", "z", "i", "j", "rows", "cols"]
                .into_iter()
                .map(|s| (s.to_string(), IntSort::Int))
                .collect(),
            fns: vec![("f".into(), 1, IntSort::Int)],
            values: vec![],
        };

        // 1. Bounded Buchberger S-polynomials:
        //    (a) a*b == 1, b*c == 1 |- f a == f c
        let u_sp1 = grind_solve(
            &[eq(mul(var("a"), var("b")), num(1)), eq(mul(var("b"), var("c")), num(1))],
            2,
            &eq(app("f", vec![var("a")]), app("f", vec![var("c")])),
            &sorts,
        )
        .expect("S-polynomial of a*b=1 and b*c=1 should derive a=c");
        assert_eq!(u_sp1, vec![0, 1]);

        //    (b) a*b == c, a*d == e |- f (c*d) == f (b*e)
        let u_sp2 = grind_solve(
            &[eq(mul(var("a"), var("b")), var("c")), eq(mul(var("a"), var("d")), var("e"))],
            2,
            &eq(app("f", vec![mul(var("c"), var("d"))]), app("f", vec![mul(var("b"), var("e"))])),
            &sorts,
        )
        .expect("S-polynomial of a*b=c and a*d=e should equate c*d and b*e");
        assert_eq!(u_sp2, vec![0, 1]);

        // 2. Linear back-substitution invalidating & re-reducing an earlier mono rule:
        //    a*b == c, a == 2 |- f (2*b) == f c
        let u_back = grind_solve(
            &[eq(mul(var("a"), var("b")), var("c")), eq(var("a"), num(2))],
            2,
            &eq(app("f", vec![mul(num(2), var("b"))]), app("f", vec![var("c")])),
            &sorts,
        )
        .expect("linear rule a=2 back-substituted into mono rule a*b=c should derive 2*b=c");
        assert_eq!(u_back, vec![0, 1]);

        // 3. Symbolic nonzero factor cancellation + exact provenance:
        let ne = |a: ITerm, b: ITerm| PTerm::Cmp(IdxCmp::Ne, Box::new(a), Box::new(b));
        let gt = |a: ITerm, b: ITerm| PTerm::Cmp(IdxCmp::Gt, Box::new(a), Box::new(b));
        let ge = |a: ITerm, b: ITerm| PTerm::Cmp(IdxCmp::Ge, Box::new(a), Box::new(b));
        let u_cancel = grind_solve(
            &[
                eq(var("z"), var("z")),
                eq(mul(var("a"), var("c")), mul(var("b"), var("c"))),
                gt(var("c"), num(0)),
            ],
            3,
            &eq(app("f", vec![var("a")]), app("f", vec![var("b")])),
            &sorts,
        )
        .expect("c > 0 should cancel c in a*c == b*c");
        assert_eq!(u_cancel, vec![1, 2], "must cite both a*c==b*c and c>0 via Just::Poly");

        let u_zero_prod = grind_solve(
            &[eq(mul(var("a"), var("b")), num(0)), ne(var("a"), num(0))],
            2,
            &eq(app("f", vec![var("b")]), app("f", vec![num(0)])),
            &sorts,
        )
        .expect("a /= 0 should cancel a in a*b == 0");
        assert_eq!(u_zero_prod, vec![0, 1]);

        // Soundness: omitting c /= 0 must refuse canceling c!
        assert!(
            grind_solve(
                &[eq(mul(var("a"), var("c")), mul(var("b"), var("c")))],
                1,
                &eq(app("f", vec![var("a")]), app("f", vec![var("b")])),
                &sorts,
            )
            .is_none(),
            "a*c == b*c alone must NOT deduce a == b when c can be 0"
        );

        // 4. Squares, AM-GM, signed products, two-sided monotonicity & transitive offset closure:
        grind_solve(&[], 0, &ge(mul(var("x"), var("x")), num(0)), &sorts)
            .expect("x * x >= 0 must hold unconditionally over Int");
        grind_solve(&[ne(var("x"), num(0))], 1, &ge(mul(var("x"), var("x")), num(1)), &sorts)
            .expect("x /= 0 |- x * x >= 1");
        grind_solve(
            &[],
            0,
            &le(
                mul(num(2), mul(var("a"), var("b"))),
                add(mul(var("a"), var("a")), mul(var("b"), var("b"))),
            ),
            &sorts,
        )
        .expect("2*a*b <= a*a + b*b must hold via AM-GM square lemma");

        // Negative shared factor: a <= b, c <= 0 |- b*c <= a*c
        grind_solve(
            &[le(var("a"), var("b")), le(var("c"), num(0))],
            2,
            &le(mul(var("b"), var("c")), mul(var("a"), var("c"))),
            &sorts,
        )
        .expect("negative factor monotonicity should reverse a <= b into b*c <= a*c");

        // Negative unsoundness: without c <= 0, b*c <= a*c must fail!
        assert!(
            grind_solve(
                &[le(var("a"), var("b"))],
                1,
                &le(mul(var("b"), var("c")), mul(var("a"), var("c"))),
                &sorts,
            )
            .is_none(),
            "unconstrained c must NOT derive b*c <= a*c"
        );

        // Two-sided bilinear monotonicity + transitive affine offset:
        // 0 <= a <= b, 0 <= c <= d |- a*c <= b*d
        grind_solve(
            &[
                ge(var("a"), num(0)),
                le(var("a"), var("b")),
                ge(var("c"), num(0)),
                le(var("c"), var("d")),
            ],
            4,
            &le(mul(var("a"), var("c")), mul(var("b"), var("d"))),
            &sorts,
        )
        .expect("two-sided bilinear monotonicity should prove a*c <= b*d");

        // Transitive offset + stride: 0 <= i, i + 1 <= j, j <= rows, 0 <= k < cols |- i*cols + k < rows*cols
        let nat_only = nat_sorts(&["i", "j", "rows", "k", "cols"]);
        let u_trans = grind_solve(
            &[
                le(add(var("i"), num(1)), var("j")),
                le(var("j"), var("rows")),
                lt(var("k"), var("cols")),
            ],
            3,
            &lt(add(mul(var("i"), var("cols")), var("k")), mul(var("rows"), var("cols"))),
            &nat_only,
        )
        .expect("transitive offset closure i+1<=j<=rows and k<cols must prove i*cols+k < rows*cols");
        assert_eq!(u_trans, vec![0, 1, 2]);
    }

    #[test]
    fn nonmonic_spoly_and_scalar_peeled_monotonicity() {
        let mul = |a: ITerm, b: ITerm| ITerm::Bin(IdxOp::Mul, Box::new(a), Box::new(b));
        let sub = |a: ITerm, b: ITerm| ITerm::Bin(IdxOp::Sub, Box::new(a), Box::new(b));
        let ge = |a: ITerm, b: ITerm| PTerm::Cmp(IdxCmp::Ge, Box::new(a), Box::new(b));
        let sorts = Sorts {
            vars: vec![
                ("a".into(), IntSort::Int),
                ("b".into(), IntSort::Int),
                ("c".into(), IntSort::Int),
                ("i".into(), IntSort::Int),
                ("cols".into(), IntSort::Nat),
                ("rows".into(), IntSort::Nat),
            ],
            fns: vec![("f".into(), 1, IntSort::Int)],
            values: vec![],
        };
        // Unparenthesized left-associated `(2 * a) * b <= a * a + b * b`.
        grind_solve(
            &[],
            0,
            &le(
                mul(mul(num(2), var("a")), var("b")),
                add(mul(var("a"), var("a")), mul(var("b"), var("b"))),
            ),
            &sorts,
        )
        .expect("left-associated 2 * a * b <= a * a + b * b must succeed via scalar peeling");

        // Negative scalar factor `(0 - a) * b <= 0` when `0 <= a, 0 <= b`.
        grind_solve(
            &[ge(var("a"), num(0)), ge(var("b"), num(0))],
            2,
            &le(mul(sub(num(0), var("a")), var("b")), num(0)),
            &sorts,
        )
        .expect("peeled negation (0 - a) * b <= 0 must hold for non-negative a, b");

        // Scaled M1: `(2 * i) * cols <= (2 * rows) * cols` from `i <= rows` and `cols :: Nat`.
        grind_solve(
            &[le(var("i"), var("rows"))],
            1,
            &le(
                mul(mul(num(2), var("i")), var("cols")),
                mul(mul(num(2), var("rows")), var("cols")),
            ),
            &sorts,
        )
        .expect("scaled M1 should prove (2 * i) * cols <= (2 * rows) * cols");

        // Non-monic Buchberger S-polynomial: `2 * a * b == 1` and `3 * b * c == 1` |- `2 * a == 3 * c`.
        grind_solve(
            &[
                eq(mul(num(2), mul(var("a"), var("b"))), num(1)),
                eq(mul(num(3), mul(var("b"), var("c"))), num(1)),
            ],
            2,
            &eq(
                app("f", vec![mul(num(2), var("a"))]),
                app("f", vec![mul(num(3), var("c"))]),
            ),
            &sorts,
        )
        .expect("non-monic S-polynomial should deduce 2 * a == 3 * c");

        // Non-unit linear inter-reduction: `2 * a == 3 * b && 3 * b == 2 * c` |- `f a == f c`,
        // plus `2 * a == 3 * b && 2 * a + 3 * c == 6` |- `b + c == 2`.
        grind_solve(
            &[
                eq(mul(num(2), var("a")), mul(num(3), var("b"))),
                eq(mul(num(3), var("b")), mul(num(2), var("c"))),
            ],
            2,
            &eq(app("f", vec![var("a")]), app("f", vec![var("c")])),
            &sorts,
        )
        .expect("non-unit linear elimination should prove f a == f c");

        grind_solve(
            &[
                eq(mul(num(2), var("a")), mul(num(3), var("b"))),
                eq(add(mul(num(2), var("a")), mul(num(3), var("c"))), num(6)),
            ],
            2,
            &eq(add(var("b"), var("c")), num(2)),
            &sorts,
        )
        .expect("linear arithmetic should prove b + c == 2");
    }

    #[test]
    fn packed_mono_swar_epoch_rat_and_simplex_invariants() {
        // 1. GMono deglex ordering and algebra across Packed (deg 0..=4) and Big (deg >= 5).
        let samples: [&[NodeId]; 10] = [
            &[],
            &[0],
            &[5],
            &[0, 5],
            &[1, 2],
            &[1, 1, 2, 9],
            &[1, 1, 3, 4],
            &[0, 1, 2, 3, 4],
            &[0, 1, 2, 3, 5],
            &[0, 1, 2, 3, 4, 5],
        ];
        let monos: Vec<GMono> = samples.iter().map(|s| GMono::from_sorted_slice(s)).collect();
        for i in 0..monos.len() {
            assert_eq!(monos[i].len(), samples[i].len());
            assert!(matches!(
                (samples[i].len() <= 4, &monos[i]),
                (true, GMono::Packed(_)) | (false, GMono::Big(_))
            ));
            for j in 0..monos.len() {
                let slice_ord = samples[i].len().cmp(&samples[j].len()).then_with(|| samples[i].cmp(samples[j]));
                assert_eq!(monos[i].cmp_deglex(&monos[j]), slice_ord, "mismatch at {i} vs {j}");
            }
        }
        assert!(monos[5].contains(1));
        assert!(monos[5].contains(9));
        assert!(!monos[5].contains(0));
        assert_eq!(monos[1].single_var(), Some(0));
        assert_eq!(monos[3].single_var(), None);

        let prod_small = mul_gmono(&GMono::from_sorted_slice(&[2, 7]), &GMono::from_sorted_slice(&[1, 7]));
        assert!(matches!(prod_small, GMono::Packed(_)));
        assert_eq!(prod_small, GMono::from_sorted_slice(&[1, 2, 7, 7]));

        let prod_big = mul_gmono(&prod_small, &GMono::single(0));
        assert!(matches!(prod_big, GMono::Big(_)));
        assert_eq!(prod_big, GMono::from_sorted_slice(&[0, 1, 2, 7, 7]));

        assert_eq!(
            mono_div(&prod_small, &GMono::from_sorted_slice(&[1, 7])),
            Some(GMono::from_sorted_slice(&[2, 7]))
        );
        assert_eq!(mono_div(&prod_small, &GMono::single(5)), None);
        assert_eq!(
            mono_gcd(&prod_small, &GMono::from_sorted_slice(&[0, 1, 7, 7])),
            GMono::from_sorted_slice(&[1, 7, 7])
        );
        assert_eq!(
            strip_one_var(&prod_small, 7),
            Some(GMono::from_sorted_slice(&[1, 2, 7]))
        );
        assert_eq!(strip_one_var(&prod_small, 99), None);

        // 2. SmallWitness inline (<= 4) + overflow (> 4) + extra_hyps bitmask (>= 64).
        let mut sw = SmallWitness::new();
        for k in 0..6 {
            sw.push(k, k + 10);
            sw.push(k + 10, k); // duplicate reversed pair should dedup
        }
        assert_eq!(sw.len, 4);
        assert_eq!(sw.to_vec(), vec![(0, 10), (1, 11), (2, 12), (3, 13), (4, 14), (5, 15)]);

        let mut elo = 0u64;
        let mut ehi = None;
        push_extra_hyps_slice(&mut elo, &mut ehi, &[63, 2, 100, 2, 70, 0]);
        let mut hyps_got = collect_extra_hyps(elo, &ehi);
        hyps_got.sort_unstable();
        assert_eq!(hyps_got, vec![0, 2, 63, 70, 100]);

        // 3. EpochTable clear & u16::MAX wraparound.
        let mut tbl = EpochTable::with_power_of_two(32);
        assert_eq!(tbl.insert_or_get(12345, 7), None);
        assert_eq!(tbl.insert_or_get(12345, 9), Some(7));
        tbl.epoch = u16::MAX;
        tbl.clear();
        assert_eq!(tbl.epoch, 1);
        assert_eq!(tbl.insert_or_get(12345, 11), None);
        assert_eq!(tbl.insert_or_get(12345, 13), Some(11));

        // 4. u64 binary GCD + u128 fallback + Rat integer fast paths.
        assert_eq!(gcd_u128(0, 42), 42);
        assert_eq!(gcd_u128(48, 18), 6);
        let big_a: u128 = (1u128 << 80) * 3 * 7;
        let big_b: u128 = (1u128 << 70) * 3 * 11;
        assert_eq!(gcd_u128(big_a, big_b), (1u128 << 70) * 3);

        let r2 = Rat::from_int(2);
        let r3 = Rat::from_int(3);
        let rhalf = Rat::new(1, 2).unwrap();
        assert_eq!(r2.checked_add(r3), Some(Rat::from_int(5)));
        assert_eq!(r2.checked_sub(r3), Some(Rat::from_int(-1)));
        assert_eq!(r2.checked_mul(r3), Some(Rat::from_int(6)));
        assert_eq!(rhalf.checked_add(Rat::new(3, 2).unwrap()), Some(Rat::from_int(2)));
        assert!(r2.diff_lt_one(r2));
        assert!(!r2.diff_lt_one(r3));
        assert!(rhalf.diff_lt_one(Rat::from_int(1)));

        // 5. Column-indexed multi-row Simplex pivot, SAT model evaluation & slack-based tightness.
        let sorts = Sorts::default();
        let cons = vec![
            LinConstraint { terms: vec![(var("x"), 1), (var("y"), 1)], rhs: 10, is_eq: true },
            LinConstraint { terms: vec![(var("x"), 1), (var("y"), -1)], rhs: 2, is_eq: true },
            LinConstraint { terms: vec![(var("y"), 1), (var("z"), 1)], rhs: 9, is_eq: false },
            LinConstraint { terms: vec![(var("z"), -1)], rhs: -5, is_eq: false },
            LinConstraint { terms: vec![(var("t"), -1)], rhs: 0, is_eq: false },
            LinConstraint { terms: vec![(var("u"), -1)], rhs: 0, is_eq: false },
            LinConstraint { terms: vec![(var("t"), 1), (var("u"), 1)], rhs: 0, is_eq: false },
        ];
        match simplex_mbtc_model(&cons, &sorts) {
            SimplexOutcome::Sat(model) => {
                assert_eq!(model.eval_term(&var("x")), Some(Rat::from_int(6)));
                assert_eq!(model.eval_term(&var("y")), Some(Rat::from_int(4)));
                assert_eq!(model.eval_term(&var("z")), Some(Rat::from_int(5)));
                assert_eq!(model.eval_term(&var("t")), Some(Rat::from_int(0)));
                assert_eq!(model.eval_term(&var("u")), Some(Rat::from_int(0)));
                assert!(model.is_tight(&var("t")));
            }
            _ => panic!("expected SAT simplex model for coupled linear system"),
        }
    }

    fn ctor_lookup(name: &str) -> Option<CtorInfo> {
        match name {
            "Pair" => Some(("Pair".to_string(), 2)),
            "MkBox" => Some(("Box".to_string(), 1)),
            "FlipA" | "FlipB" => Some(("Flip".to_string(), 1)),
            "T1.A" => Some(("T1".to_string(), 0)),
            "T2.A" => Some(("T2".to_string(), 0)),
            "Empty" => Some(("Tag".to_string(), 0)),
            "MkA" | "MkB" => Some(("Tag".to_string(), 1)),
            _ => None,
        }
    }

    #[test]
    fn constructor_injectivity_minimal_explanation_and_nesting() {
        let sorts = nat_sorts(&["a", "b", "c", "d", "z"]);

        // Unrelated h0 + nested Pair injectivity inside Some:
        // h0: z == z, h1: Some (Pair a c) == Some (Pair b d) |- a == b && c == d
        let hyps = vec![
            eq(var("z"), var("z")),
            eq(
                app("data/core.Some", vec![app("Pair", vec![var("a"), var("c")])]),
                app("data/core.Some", vec![app("Pair", vec![var("b"), var("d")])]),
            ),
        ];
        let goal = PTerm::And(
            Box::new(eq(var("a"), var("b"))),
            Box::new(eq(var("c"), var("d"))),
        );
        let used = grind_solve_with_eval_and_ctors(
            &hyps,
            hyps.len(),
            &goal,
            &sorts,
            &|_| None,
            &ctor_lookup,
        )
        .expect("nested constructor injectivity should prove field equalities");
        assert_eq!(used, vec![1], "must cite only injectivity hyp, never h0");

        // Negative: Some a == Some b must NOT equate arbitrary c, and opt != Some a when unconstrained.
        assert!(grind_solve_with_eval_and_ctors(
            &[eq(app("data/core.Some", vec![var("a")]), app("data/core.Some", vec![var("b")]))],
            1,
            &eq(var("a"), var("c")),
            &sorts,
            &|_| None,
            &ctor_lookup,
        )
        .is_none());
    }

    #[test]
    fn constructor_injectivity_combines_with_linear_arithmetic() {
        let sorts = nat_sorts(&["x", "y", "z"]);
        // h0: z == 0 (unrelated), h1: Some (x + 1) == Some (y + 2), h2: y == 10 |- x == 11
        let hyps = vec![
            eq(var("z"), num(0)),
            eq(
                app("data/core.Some", vec![add(var("x"), num(1))]),
                app("data/core.Some", vec![add(var("y"), num(2))]),
            ),
            eq(var("y"), num(10)),
        ];
        let goal = eq(var("x"), num(11));
        let used = grind_solve_with_eval_and_ctors(
            &hyps,
            hyps.len(),
            &goal,
            &sorts,
            &|_| None,
            &ctor_lookup,
        )
        .expect("Inj + LA should solve x == 11");
        assert_eq!(used, vec![1, 2]);
    }

    #[test]
    fn constructor_noconfusion_owner_scoped_and_minimal() {
        let sorts = nat_sorts(&["x", "z"]);

        // h0: z == z (unrelated), h1: opt == Some x, h2: opt == None |- 1 == 2
        let hyps = vec![
            eq(var("z"), var("z")),
            eq(var("opt"), app("data/core.Some", vec![var("x")])),
            eq(var("opt"), app("data/core.None", vec![])),
        ];
        let used = grind_solve_with_eval_and_ctors(
            &hyps,
            hyps.len(),
            &eq(num(1), num(2)),
            &sorts,
            &|_| None,
            &ctor_lookup,
        )
        .expect("noConfusion should derive False from Some x == None");
        assert_eq!(used, vec![1, 2]);

        // Unrelated owners T1.A and T2.A must NOT clash even if bridged.
        assert!(grind_solve_with_eval_and_ctors(
            &[eq(var("T1.A"), var("T2.A"))],
            1,
            &eq(num(1), num(2)),
            &sorts,
            &|_| None,
            &ctor_lookup,
        )
        .is_none());
    }

    #[test]
    fn constructor_acyclicity_single_and_mutual_cycles() {
        let sorts = nat_sorts(&["z"]);

        // 1-node self-cycle: bx == MkBox bx |- 1 == 2
        let hyps1 = vec![
            eq(var("z"), var("z")),
            eq(var("bx"), app("MkBox", vec![var("bx")])),
        ];
        let used1 = grind_solve_with_eval_and_ctors(
            &hyps1,
            hyps1.len(),
            &eq(num(1), num(2)),
            &sorts,
            &|_| None,
            &ctor_lookup,
        )
        .expect("1-node occurs-check cycle should derive contradiction");
        assert_eq!(used1, vec![1]);

        // 2-node mutual cycle: fx == FlipA fy && fy == FlipB fx |- 1 == 2
        let hyps2 = vec![
            eq(var("z"), var("z")),
            eq(var("fx"), app("FlipA", vec![var("fy")])),
            eq(var("fy"), app("FlipB", vec![var("fx")])),
        ];
        let used2 = grind_solve_with_eval_and_ctors(
            &hyps2,
            hyps2.len(),
            &eq(num(1), num(2)),
            &sorts,
            &|_| None,
            &ctor_lookup,
        )
        .expect("2-node constructor cycle should derive contradiction");
        assert_eq!(used2, vec![1, 2]);
    }

    #[test]
    fn presburger_gcd_and_parity_combine_with_cc_with_exact_provenance() {
        let mul = |k: i128, t: ITerm| ITerm::Bin(IdxOp::Mul, Box::new(num(k)), Box::new(t));
        let ge = |a: ITerm, b: ITerm| PTerm::Cmp(IdxCmp::Ge, Box::new(a), Box::new(b));
        let sorts = Sorts {
            vars: ["a", "b", "x", "y", "z"]
                .iter()
                .map(|s| ((*s).to_string(), IntSort::Int))
                .collect(),
            fns: vec![
                ("f".to_string(), 1, IntSort::Int),
                ("g".to_string(), 1, IntSort::Int),
            ],
            values: vec![],
        };

        // 1. Presburger GCD cut feeding CC: unrelated h0 + `2*x <= 3` + `2*x >= 2` |- f x == f 1
        let hyps1 = vec![
            le(var("z"), num(99)),
            le(mul(2, var("x")), num(3)),
            ge(mul(2, var("x")), num(2)),
        ];
        let used1 = grind_solve(
            &hyps1,
            hyps1.len(),
            &eq(app("f", vec![var("x")]), app("f", vec![num(1)])),
            &sorts,
        )
        .expect("Presburger GCD cut should merge x ~ 1 and prove f x == f 1");
        assert_eq!(used1, vec![1, 2]);

        // 2. CC feeding Presburger GCD cut: unrelated h0 + `a == b` + `2 * f a <= 5` |- f b <= 2
        let hyps2 = vec![
            le(var("z"), num(99)),
            eq(var("a"), var("b")),
            le(mul(2, app("f", vec![var("a")])), num(5)),
        ];
        let used2 = grind_solve(
            &hyps2,
            hyps2.len(),
            &le(app("f", vec![var("b")]), num(2)),
            &sorts,
        )
        .expect("CC -> Presburger GCD should prove f b <= 2");
        assert_eq!(used2, vec![1, 2]);

        // 3. Parity contradiction ex falso: unrelated h0 + `2*x == 1` |- f a == f b
        let hyps3 = vec![
            eq(var("z"), num(7)),
            eq(mul(2, var("x")), num(1)),
        ];
        let used3 = grind_solve(
            &hyps3,
            hyps3.len(),
            &eq(app("f", vec![var("a")]), app("f", vec![var("b")])),
            &sorts,
        )
        .expect("2*x == 1 parity contradiction should prove any goal by ex falso");
        assert_eq!(used3, vec![1]);

        // 4. Negative check: `2*x <= 4 && 2*x >= 2` must NOT prove `f x == f 1` (x = 2 is valid).
        let hyps4 = vec![
            le(mul(2, var("x")), num(4)),
            ge(mul(2, var("x")), num(2)),
        ];
        assert!(grind_solve(
            &hyps4,
            hyps4.len(),
            &eq(app("f", vec![var("x")]), app("f", vec![num(1)])),
            &sorts,
        )
        .is_none());
    }

    #[test]
    fn ematch_congruence_multibinder_conditional_and_nat_domain_soundness() {
        let ge = |a: ITerm, b: ITerm| PTerm::Cmp(IdxCmp::Ge, Box::new(a), Box::new(b));
        let lt = |a: ITerm, b: ITerm| PTerm::Cmp(IdxCmp::Lt, Box::new(a), Box::new(b));
        let add = |a: ITerm, b: ITerm| ITerm::Bin(IdxOp::Add, Box::new(a), Box::new(b));
        let imp = |a: PTerm, b: PTerm| PTerm::Implies(Box::new(a), Box::new(b));
        let forall_int = |v: &str, b: PTerm| PTerm::Forall(v.to_string(), Box::new(crate::types::Ty::Int), Box::new(b));
        let forall_nat = |v: &str, b: PTerm| PTerm::Forall(v.to_string(), Box::new(crate::types::Ty::Nat), Box::new(b));
        let sorts = Sorts {
            vars: vec![
                ("a".to_string(), IntSort::Int),
                ("b".to_string(), IntSort::Int),
                ("c".to_string(), IntSort::Int),
                ("d".to_string(), IntSort::Int),
                ("k".to_string(), IntSort::Int),
                ("n".to_string(), IntSort::Nat),
                ("z".to_string(), IntSort::Int),
            ],
            fns: vec![
                ("f".to_string(), 1, IntSort::Int),
                ("g".to_string(), 1, IntSort::Int),
                ("h".to_string(), 1, IntSort::Int),
                ("m".to_string(), 2, IntSort::Int),
            ],
            values: vec![],
        };

        // 1. Congruence-aware E-matching (de Moura & Bjorner CADE 2007):
        // Irrelevant h0 must NOT appear in exact provenance.
        let hyps1 = vec![
            le(var("z"), num(99)),
            eq(var("a"), app("g", vec![var("b")])),
            forall_int("x", eq(app("f", vec![app("g", vec![var("x")])]), var("x"))),
        ];
        let used1 = grind_solve(&hyps1, hyps1.len(), &eq(app("f", vec![var("a")]), var("b")), &sorts)
            .expect("congruence-aware E-matching should match f(a) against f(g(b)) via a == g(b)");
        assert_eq!(used1, vec![1, 2]);

        // 2. Multi-binder quantifier + modulo-congruence matching on both arguments:
        let hyps2 = vec![
            le(var("z"), num(99)),
            eq(app("g", vec![var("a")]), var("c")),
            eq(app("h", vec![var("b")]), var("d")),
            forall_int(
                "x",
                forall_int(
                    "y",
                    eq(
                        app("m", vec![app("g", vec![var("x")]), app("h", vec![var("y")])]),
                        add(var("x"), var("y")),
                    ),
                ),
            ),
        ];
        let used2 = grind_solve(
            &hyps2,
            hyps2.len(),
            &eq(app("m", vec![var("c"), var("d")]), add(var("a"), var("b"))),
            &sorts,
        )
        .expect("multi-binder modulo-CC E-matching should instantiate (x -> a, y -> b)");
        assert_eq!(used2, vec![1, 2, 3]);

        // 3. Conditional E-matching + modulo-CC Implies modus ponens:
        let hyps3 = vec![
            eq(var("z"), num(100)),
            eq(app("g", vec![var("a")]), var("c")),
            eq(var("c"), num(0)),
            forall_int(
                "x",
                imp(
                    eq(app("g", vec![var("x")]), num(0)),
                    eq(app("f", vec![var("x")]), num(1)),
                ),
            ),
        ];
        let used3 = grind_solve(&hyps3, hyps3.len(), &eq(app("f", vec![var("a")]), num(1)), &sorts)
            .expect("conditional E-matching should discharge g(a) == 0 via g(a) == c == 0");
        assert_eq!(used3, vec![1, 2, 3]);

        // 4. Nat-domain soundness: negative Int k MUST NOT instantiate `forall (x :: Nat). x >= 0`.
        let hyps4 = vec![
            lt(var("k"), num(0)),
            forall_nat("x", ge(var("x"), num(0))),
        ];
        assert!(grind_solve(&hyps4, hyps4.len(), &ge(var("k"), num(0)), &sorts).is_none());

        // 5. Nat-domain soundness: unchecked k == -5 MUST NOT instantiate `forall (x :: Nat). f x == 1`.
        let hyps5 = vec![
            eq(var("k"), num(-5)),
            forall_nat("x", eq(app("f", vec![var("x")]), num(1))),
        ];
        assert!(grind_solve(&hyps5, hyps5.len(), &eq(app("f", vec![var("k")]), num(1)), &sorts).is_none());

        // 6. Nat-domain admissible: `n :: Nat` DOES instantiate `forall (x :: Nat). f x == 1`.
        let hyps6 = vec![forall_nat("x", eq(app("f", vec![var("x")]), num(1)))];
        let used6 = grind_solve(&hyps6, hyps6.len(), &eq(app("f", vec![var("n")]), num(1)), &sorts)
            .expect("Nat variable n should instantiate forall (x :: Nat)");
        assert_eq!(used6, vec![0]);

        // 7. Nat-domain via proven non-negativity: `k :: Int` with `k >= 0` DOES instantiate `forall (x :: Nat)`.
        let hyps7 = vec![
            ge(var("k"), num(0)),
            forall_nat("x", eq(app("f", vec![var("x")]), num(1))),
        ];
        let used7 = grind_solve(&hyps7, hyps7.len(), &eq(app("f", vec![var("k")]), num(1)), &sorts)
            .expect("Int variable k with k >= 0 should instantiate forall (x :: Nat)");
        assert_eq!(used7, vec![0, 1]);
    }
}
