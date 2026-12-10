//! Relational semi-naive evaluator, WCOJ (Leapfrog Triejoin), bytecode VM,
//! demand-driven CSR / intrusive hash indices, lattices, and provenance.
//!
//! Mirrors the future self-hosted `Cinch.MetaEval.cinch` module 1-to-1:
//! - `TwoTierInterner`: HIGH durability (symbols/strings/values) vs LOW
//!   durability replaceable per-function `CoreSlice`.
//! - `FlatTable`: packed `u32` SoA/AoS row buffer + deterministic open-addressed
//!   dedup table (no RandomState, NO provenance stored inside `FlatTable` or
//!   `CanonicalRows`).
//! - `ProvenanceArena` + 12-byte `DerivationEntry`: kept strictly outside
//!   `CanonicalRows` and queried on demand via `explain_derivation`.
//! - `DenseCsrIndex` (demand-driven via `IndexDemand`, 0 bytes when unread) &
//!   `IntrusiveHashIndex` (incremental $O(1)$ for recursive SCCs).
//! - `eval_wcoj`: Leapfrog Triejoin for `>= 3`-way cyclic joins.
//! - `eval_reach`: magic-set BFS when source/target is seeded, all-pairs otherwise.
//! - `BytecodeProgram`: register-bytecode VM bypassing AST/Core interpretation.
//! - Parallel semi-naive delta evaluation (`rayon` on `not(target_os = "wasi")`,
//!   sequential fallback on WASI) with canonical deterministic merge & cleanup.

use crate::lexer::Span;
use crate::meta_plan::{
    CompiledRulePlan, IndexDemand, MaterializedSubquery, MetaBinOp, MetaExpr, MetaPat,
    MetaUnaryOp, RelPlan, VarId, WcojAtom,
};
use crate::meta_stratify::{RuleId, Stratum, StratumId};
use crate::meta_tables::{
    meta_hash_128, meta_hash_64, CanonicalRows, LatticeKind, LatticeSpec, MetaColType, MetaData,
    MetaScope, MetaValue, TableId, TableRegistry,
};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

pub const DEFAULT_MAX_ITERATIONS: u32 = 256;
pub const DEFAULT_MAX_ROWS_PER_TABLE: usize = 1_000_000;
pub const PAR_DELTA_THRESHOLD: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetaLimits {
    pub max_iterations: u32,
    pub max_rows_per_table: usize,
}

impl Default for MetaLimits {
    fn default() -> Self {
        MetaLimits {
            max_iterations: DEFAULT_MAX_ITERATIONS,
            max_rows_per_table: DEFAULT_MAX_ROWS_PER_TABLE,
        }
    }
}

// ============================================================================
// 1. Two-Tier Interner (HIGH / LOW durability)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InternDurability {
    High,
    Low,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoreSlice {
    pub fn_sym: u32,
    pub expr_count: u32,
    pub var_count: u32,
    pub block_count: u32,
    pub revision: u64,
}

#[derive(Clone, Debug, Default)]
pub struct TwoTierInterner {
    // HIGH tier: global package symbols, module paths, strings, canonical MetaValues.
    strings: Vec<String>,
    string_to_id: HashMap<String, u32>,
    symbols: Vec<String>,
    symbol_to_id: HashMap<String, u32>,
    values: Vec<MetaValue>,
    value_bytes_to_id: HashMap<Vec<u8>, u32>,
    // LOW tier: replaceable per-function Core IR slice metadata (prevents LSP edit leaks).
    core_slices: HashMap<u32, CoreSlice>,
}

impl TwoTierInterner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn intern_string(&mut self, s: &str) -> u32 {
        if let Some(&id) = self.string_to_id.get(s) {
            return id;
        }
        let id = self.strings.len() as u32;
        self.strings.push(s.to_string());
        self.string_to_id.insert(s.to_string(), id);
        id
    }

    pub fn resolve_string(&self, id: u32) -> Option<&str> {
        self.strings.get(id as usize).map(String::as_str)
    }

    pub fn intern_symbol(&mut self, s: &str) -> u32 {
        if let Some(&id) = self.symbol_to_id.get(s) {
            return id;
        }
        let id = self.symbols.len() as u32;
        self.symbols.push(s.to_string());
        self.symbol_to_id.insert(s.to_string(), id);
        id
    }

    pub fn resolve_symbol(&self, id: u32) -> Option<&str> {
        self.symbols.get(id as usize).map(String::as_str)
    }

    pub fn intern_value(&mut self, v: &MetaValue) -> u32 {
        let mut bytes = Vec::new();
        v.encode_canonical_bytes(&mut bytes);
        if let Some(&id) = self.value_bytes_to_id.get(&bytes) {
            return id;
        }
        let id = self.values.len() as u32;
        self.values.push(v.clone());
        self.value_bytes_to_id.insert(bytes, id);
        id
    }

    pub fn lookup_value_id(&self, v: &MetaValue) -> Option<u32> {
        let mut bytes = Vec::new();
        v.encode_canonical_bytes(&mut bytes);
        self.value_bytes_to_id.get(&bytes).copied()
    }

    pub fn resolve_value(&self, id: u32) -> Option<&MetaValue> {
        self.values.get(id as usize)
    }

    pub fn value_count(&self) -> usize {
        self.values.len()
    }

    pub fn replace_core_slice(&mut self, fn_sym: u32, slice: CoreSlice) {
        self.core_slices.insert(fn_sym, slice);
    }

    pub fn get_core_slice(&self, fn_sym: u32) -> Option<&CoreSlice> {
        self.core_slices.get(&fn_sym)
    }

    pub fn core_slice_count(&self) -> usize {
        self.core_slices.len()
    }
}

// ============================================================================
// 2. Provenance Arena (12-byte entries, strictly external to CanonicalRows)
// ============================================================================

/// 12-byte packed first-derivation witness entry (NEVER stored in CanonicalRows or FlatTable).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DerivationEntry {
    pub rule_id: u32,
    pub iter: u16,
    pub in_len: u8,
    pub _pad: u8,
    pub in_off: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FactRef {
    pub table: TableId,
    pub row_id: u32,
    pub span: Span,
}

impl Ord for FactRef {
    #[crate::grows_stack]
    fn cmp(&self, other: &Self) -> Ordering {
        self.table
            .cmp(&other.table)
            .then_with(|| self.row_id.cmp(&other.row_id))
            .then_with(|| self.span.line().cmp(&other.span.line()))
            .then_with(|| self.span.col().cmp(&other.span.col()))
    }
}

impl PartialOrd for FactRef {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl std::hash::Hash for FactRef {
    #[crate::grows_stack]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.table.hash(state);
        self.row_id.hash(state);
        self.span.line().hash(state);
        self.span.col().hash(state);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DerivationTrace {
    pub rule: String,
    pub stratum: u32,
    pub iteration: u32,
    pub inputs: Vec<FactRef>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WitnessStep {
    pub table: TableId,
    pub row_id: u32,
    pub rule: String,
    pub span: Span,
    pub message: String,
}

#[derive(Clone, Debug, Default)]
pub struct ProvenanceArena {
    pub by_table: HashMap<TableId, Vec<Option<DerivationEntry>>>,
    pub inputs: Vec<FactRef>,
    pub rule_meta: HashMap<u32, (String, u32)>, // rule_id -> (rule_name, stratum_id)
    pub lattice_entries: HashMap<(TableId, u32), DerivationEntry>, // (table, key_id) -> first derivation
    pub conflict_entries: HashMap<(TableId, u32), (DerivationEntry, DerivationEntry)>,
}

impl ProvenanceArena {
    pub fn register_rule(&mut self, rule_id: u32, name: String, stratum: u32) {
        self.rule_meta.insert(rule_id, (name, stratum));
    }

    pub fn record_row(
        &mut self,
        table: TableId,
        row_id: u32,
        rule_id: u32,
        iter: u16,
        deps: &[FactRef],
    ) {
        let in_off = self.inputs.len() as u32;
        let clamped_len = deps.len().min(u8::MAX as usize);
        self.inputs.extend_from_slice(&deps[..clamped_len]);
        let entry = DerivationEntry {
            rule_id,
            iter,
            in_len: clamped_len as u8,
            _pad: 0,
            in_off,
        };
        let slot_vec = self.by_table.entry(table).or_default();
        let idx = row_id as usize;
        if slot_vec.len() <= idx {
            slot_vec.resize(idx + 1, None);
        }
        if slot_vec[idx].is_none() {
            slot_vec[idx] = Some(entry);
        }
    }

    pub fn make_entry(&mut self, rule_id: u32, iter: u16, deps: &[FactRef]) -> DerivationEntry {
        let in_off = self.inputs.len() as u32;
        let clamped_len = deps.len().min(u8::MAX as usize);
        self.inputs.extend_from_slice(&deps[..clamped_len]);
        DerivationEntry {
            rule_id,
            iter,
            in_len: clamped_len as u8,
            _pad: 0,
            in_off,
        }
    }

    pub fn record_lattice_cell(&mut self, table: TableId, key_id: u32, entry: DerivationEntry) {
        self.lattice_entries.entry((table, key_id)).or_insert(entry);
    }

    pub fn record_conflict(
        &mut self,
        table: TableId,
        key_id: u32,
        left: DerivationEntry,
        right: DerivationEntry,
    ) {
        self.conflict_entries.entry((table, key_id)).or_insert((left, right));
    }

    pub fn resolve_entry(&self, entry: DerivationEntry) -> DerivationTrace {
        let (rule, stratum) = self
            .rule_meta
            .get(&entry.rule_id)
            .cloned()
            .unwrap_or_else(|| (format!("rule#{}", entry.rule_id), 0));
        // A witness recorded by a different arena (or one whose inputs were
        // trimmed) can name an offset past the end; report no premises rather
        // than panicking on an inspection command.
        let start = (entry.in_off as usize).min(self.inputs.len());
        let end = (start + entry.in_len as usize).min(self.inputs.len());
        DerivationTrace {
            rule,
            stratum,
            iteration: entry.iter as u32,
            inputs: self.inputs[start..end].to_vec(),
        }
    }

    /// Fill in witnesses this arena lacks from an earlier stage's arena.
    ///
    /// The Step 3/4 engine replays the Step 1/2 converged tables as base facts,
    /// so a Step 1/2 table keeps its rows at the same row ids; only rows the
    /// later stage inserted itself carry later witnesses. Copying just the
    /// missing slots therefore preserves both stages' derivations.
    ///
    /// An entry's `in_off` indexes the arena that recorded it, so each copied
    /// entry is re-pointed at the tail of this arena's own input list.
    pub fn absorb_missing(&mut self, earlier: &ProvenanceArena) {
        let per_table: Vec<(TableId, Vec<Option<DerivationEntry>>)> = earlier
            .by_table
            .iter()
            .map(|(table, slots)| (*table, slots.clone()))
            .collect();
        for (table, slots) in per_table {
            // Copy first, then place: `copy_entry` appends to `self.inputs`,
            // so it must not run while a slot vector is borrowed.
            let mut filled = slots.clone();
            for (index, slot) in slots.iter().enumerate() {
                let Some(entry) = *slot else { continue };
                let taken = self
                    .by_table
                    .get(&table)
                    .and_then(|own| own.get(index))
                    .is_some_and(Option::is_some);
                if !taken {
                    filled[index] = Some(self.copy_entry(earlier, entry));
                }
            }
            let own = self.by_table.entry(table).or_default();
            if own.len() < filled.len() {
                own.resize(filled.len(), None);
            }
            for (index, slot) in filled.iter().enumerate() {
                if own[index].is_none() {
                    own[index] = *slot;
                }
            }
        }
        let lattice: Vec<((TableId, u32), DerivationEntry)> =
            earlier.lattice_entries.iter().map(|(k, v)| (*k, *v)).collect();
        for (key, entry) in lattice {
            if !self.lattice_entries.contains_key(&key) {
                let copied = self.copy_entry(earlier, entry);
                self.lattice_entries.insert(key, copied);
            }
        }
        let conflicts: Vec<((TableId, u32), (DerivationEntry, DerivationEntry))> =
            earlier.conflict_entries.iter().map(|(k, v)| (*k, *v)).collect();
        for (key, (left, right)) in conflicts {
            if !self.conflict_entries.contains_key(&key) {
                let l = self.copy_entry(earlier, left);
                let r = self.copy_entry(earlier, right);
                self.conflict_entries.insert(key, (l, r));
            }
        }
        for (rule_id, meta) in &earlier.rule_meta {
            self.rule_meta.entry(*rule_id).or_insert_with(|| meta.clone());
        }
    }

    /// Re-point `entry` at this arena's input list, appending its premises.
    fn copy_entry(
        &mut self,
        earlier: &ProvenanceArena,
        mut entry: DerivationEntry,
    ) -> DerivationEntry {
        let start = entry.in_off as usize;
        let end = (start + entry.in_len as usize).min(earlier.inputs.len());
        if start > end {
            entry.in_len = 0;
            entry.in_off = self.inputs.len() as u32;
            return entry;
        }
        entry.in_off = self.inputs.len() as u32;
        entry.in_len = (end - start) as u8;
        self.inputs.extend_from_slice(&earlier.inputs[start..end]);
        entry
    }
}

// ============================================================================
// 3. FlatTable, DenseCsrIndex, IntrusiveHashIndex
// ============================================================================

#[inline]
fn hash_u32_slice(slice: &[u32]) -> u64 {
    // Deterministic 64-bit FNV-1a over raw u32 words (independent of RandomState).
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &w in slice {
        let bs = w.to_le_bytes();
        for b in bs {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    if h == 0 {
        1
    } else {
        h
    }
}

/// Compact packed `u32` relation buffer with deterministic open-addressed deduplication.
/// Contains NO provenance or derivation fields.
#[derive(Clone, Debug)]
pub struct FlatTable {
    pub table_id: TableId,
    pub arity: usize,
    pub data: Vec<u32>,
    /// `(hash_hi_32 << 32) | (row_id + 1)`, 0 = empty slot.
    pub dedup_slots: Vec<u64>,
    pub row_count: usize,
}

impl FlatTable {
    #[crate::grows_stack]
    pub fn new(table_id: TableId, arity: usize) -> Self {
        FlatTable {
            table_id,
            arity,
            data: Vec::new(),
            dedup_slots: vec![0; 16],
            row_count: 0,
        }
    }

    #[inline]
    pub fn row(&self, row_id: usize) -> &[u32] {
        let a = self.arity;
        if a == 0 {
            return &[];
        }
        &self.data[row_id * a..(row_id + 1) * a]
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.row_count == 0
    }

    fn rehash_dedup(&mut self, new_cap: usize) {
        let cap = new_cap.next_power_of_two().max(16);
        let mask = cap - 1;
        let mut slots = vec![0u64; cap];
        for rid in 0..self.row_count {
            let row = if self.arity == 0 {
                &[][..]
            } else {
                &self.data[rid * self.arity..(rid + 1) * self.arity]
            };
            let h = hash_u32_slice(row);
            let hi = h & 0xffff_ffff_0000_0000;
            let mut pos = (h as usize) & mask;
            while slots[pos] != 0 {
                pos = (pos + 1) & mask;
            }
            slots[pos] = hi | ((rid as u64) + 1);
        }
        self.dedup_slots = slots;
    }

    pub fn lookup_row_id(&self, row: &[u32]) -> Option<u32> {
        if self.dedup_slots.is_empty() {
            return None;
        }
        let mask = self.dedup_slots.len() - 1;
        let h = hash_u32_slice(row);
        let hi = h & 0xffff_ffff_0000_0000;
        let mut pos = (h as usize) & mask;
        loop {
            let slot = self.dedup_slots[pos];
            if slot == 0 {
                return None;
            }
            if (slot & 0xffff_ffff_0000_0000) == hi {
                let rid = ((slot & 0xffff_ffff) - 1) as usize;
                if self.row(rid) == row {
                    return Some(rid as u32);
                }
            }
            pos = (pos + 1) & mask;
        }
    }

    /// Insert `row` if absent, returning `(row_id, was_inserted)`.
    pub fn insert_row(&mut self, row: &[u32]) -> (u32, bool) {
        debug_assert_eq!(row.len(), self.arity);
        if (self.row_count + 1) * 10 >= self.dedup_slots.len() * 7 {
            let next_cap = (self.dedup_slots.len() * 2).max(16);
            self.rehash_dedup(next_cap);
        }
        let mask = self.dedup_slots.len() - 1;
        let h = hash_u32_slice(row);
        let hi = h & 0xffff_ffff_0000_0000;
        let mut pos = (h as usize) & mask;
        loop {
            let slot = self.dedup_slots[pos];
            if slot == 0 {
                let rid = self.row_count as u32;
                self.data.extend_from_slice(row);
                self.row_count += 1;
                self.dedup_slots[pos] = hi | ((rid as u64) + 1);
                return (rid, true);
            }
            if (slot & 0xffff_ffff_0000_0000) == hi {
                let rid = ((slot & 0xffff_ffff) - 1) as usize;
                if self.row(rid) == row {
                    return (rid as u32, false);
                }
            }
            pos = (pos + 1) & mask;
        }
    }
}

/// Demand-driven dense CSR index on a single `u32` column.
/// Unqueried columns never construct one (0 bytes).
#[derive(Clone, Debug, Default)]
pub struct DenseCsrIndex {
    pub offsets: Vec<u32>,
    pub row_ids: Vec<u32>,
}

impl DenseCsrIndex {
    /// $O(N + K)$ counting sort construction over `table` column `col`.
    pub fn build(table: &FlatTable, col: usize) -> Self {
        if table.row_count == 0 || col >= table.arity {
            return DenseCsrIndex::default();
        }
        let mut max_key = 0u32;
        for r in 0..table.row_count {
            let k = table.row(r)[col];
            if k > max_key {
                max_key = k;
            }
        }
        // Guard against enormous sparse numeric IDs: only build dense CSR when key span is reasonable.
        // Interned ValueIds and small domains easily satisfy this (< 16M).
        let span = max_key as usize + 1;
        if span > 16_777_216 {
            return DenseCsrIndex::default();
        }
        let mut counts = vec![0u32; span + 1];
        for r in 0..table.row_count {
            let k = table.row(r)[col] as usize;
            counts[k + 1] += 1;
        }
        for i in 1..counts.len() {
            counts[i] += counts[i - 1];
        }
        let mut write_pos = counts.clone();
        let mut row_ids = vec![0u32; table.row_count];
        for r in 0..table.row_count {
            let k = table.row(r)[col] as usize;
            let pos = write_pos[k] as usize;
            row_ids[pos] = r as u32;
            write_pos[k] = (pos + 1) as u32;
        }
        DenseCsrIndex {
            offsets: counts,
            row_ids,
        }
    }

    #[inline]
    pub fn lookup(&self, key: u32) -> &[u32] {
        let k = key as usize;
        if k + 1 >= self.offsets.len() {
            &[]
        } else {
            &self.row_ids[self.offsets[k] as usize..self.offsets[k + 1] as usize]
        }
    }

    pub fn allocated_bytes(&self) -> usize {
        (self.offsets.capacity() + self.row_ids.capacity()) * std::mem::size_of::<u32>()
    }
}

/// Incremental open-addressed intrusive hash index supporting multi-column equality probes.
#[derive(Clone, Debug)]
pub struct IntrusiveHashIndex {
    pub cols: Vec<usize>,
    pub heads: Vec<u32>,
    pub next: Vec<u32>,
    pub mask: usize,
}

impl IntrusiveHashIndex {
    #[crate::grows_stack]
    pub fn new(cols: Vec<usize>) -> Self {
        IntrusiveHashIndex {
            cols,
            heads: vec![u32::MAX; 16],
            next: Vec::new(),
            mask: 15,
        }
    }

    pub fn build_from(table: &FlatTable, cols: Vec<usize>) -> Self {
        let mut idx = IntrusiveHashIndex::new(cols);
        for r in 0..table.row_count {
            idx.insert_row(table, r as u32);
        }
        idx
    }

    fn key_hash_from_row(&self, row: &[u32]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &c in &self.cols {
            let w = row.get(c).copied().unwrap_or(0);
            for b in w.to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        if h == 0 {
            1
        } else {
            h
        }
    }

    fn rehash(&mut self, table: &FlatTable) {
        let new_cap = (self.heads.len() * 2).next_power_of_two().max(16);
        let mask = new_cap - 1;
        let mut heads = vec![u32::MAX; new_cap];
        let mut next = vec![u32::MAX; self.next.len()];
        for r in 0..self.next.len() {
            let h = self.key_hash_from_row(table.row(r));
            let b = (h as usize) & mask;
            next[r] = heads[b];
            heads[b] = r as u32;
        }
        self.heads = heads;
        self.next = next;
        self.mask = mask;
    }

    pub fn insert_row(&mut self, table: &FlatTable, row_id: u32) {
        let rid = row_id as usize;
        // Rehash BEFORE resizing `self.next` so `rehash` only re-links existing
        // `0..self.next.len()` rows and never inserts `rid` twice (which would
        // create a `self.next[rid] == row_id` self-loop).
        while (rid + 1) * 10 >= self.heads.len() * 7 {
            self.rehash(table);
        }
        if rid >= self.next.len() {
            self.next.resize(rid + 1, u32::MAX);
        }
        let h = self.key_hash_from_row(table.row(rid));
        let b = (h as usize) & self.mask;
        debug_assert_ne!(self.heads[b], row_id);
        self.next[rid] = self.heads[b];
        debug_assert_ne!(self.next[rid], row_id);
        self.heads[b] = row_id;
    }

    pub fn lookup(&self, table: &FlatTable, keys: &[u32], out: &mut Vec<u32>) {
        out.clear();
        if self.cols.len() != keys.len() || self.heads.is_empty() {
            return;
        }
        let h = hash_u32_slice(keys);
        let mut cur = self.heads[(h as usize) & self.mask];
        while cur != u32::MAX {
            let row = table.row(cur as usize);
            let mut matched = true;
            for (ci, &col) in self.cols.iter().enumerate() {
                if row.get(col).copied().unwrap_or(u32::MAX) != keys[ci] {
                    matched = false;
                    break;
                }
            }
            if matched {
                out.push(cur);
            }
            cur = self.next[cur as usize];
        }
        out.reverse();
    }
}

// ============================================================================
// 4. Specialized Lattice Store (`BoolOr` bitvec, `Set` small/sparse, `widen`)
// ============================================================================

#[derive(Clone, Debug)]
pub enum LatticePayload {
    /// Packed 1-bit-per-key bitvector.
    BoolOr(Vec<u64>),
    /// Small-domain Set (`|D| <= 64`) packed in `u64` words with a per-lattice domain index.
    SmallSet {
        masks: Vec<u64>,
        domain: Vec<u32>,
    },
    /// Large-domain sparse chunked bitset `(chunk_idx, mask)`.
    SparseSet(Vec<Vec<(u32, u64)>>),
    /// General cell values + update counters for widening (`widen_after`).
    General {
        vals: Vec<MetaValue>,
        updates: Vec<u8>,
    },
}

#[derive(Clone, Debug)]
pub struct LatticeStore {
    pub table_id: TableId,
    pub spec: LatticeSpec,
    pub keys_table: FlatTable,
    pub payload: LatticePayload,
}

impl LatticeStore {
    #[crate::grows_stack]
    pub fn new(table_id: TableId, key_arity: usize, spec: LatticeSpec) -> Self {
        let payload = match &spec.kind {
            LatticeKind::BoolOr => LatticePayload::BoolOr(Vec::new()),
            LatticeKind::Set {
                small_domain_cardinality: Some(n),
                ..
            } if *n <= 64 => LatticePayload::SmallSet {
                masks: Vec::new(),
                domain: Vec::new(),
            },
            LatticeKind::Set { .. } => LatticePayload::SparseSet(Vec::new()),
            _ => LatticePayload::General {
                vals: Vec::new(),
                updates: Vec::new(),
            },
        };
        LatticeStore {
            table_id,
            spec,
            keys_table: FlatTable::new(table_id, key_arity),
            payload,
        }
    }

    pub fn key_count(&self) -> usize {
        self.keys_table.row_count
    }

    pub fn lookup_val(&self, interner: &TwoTierInterner, key_words: &[u32]) -> MetaValue {
        let Some(kid) = self.keys_table.lookup_row_id(key_words) else {
            return self.spec.kind.bottom_value();
        };
        self.get_by_key_id(interner, kid as usize)
    }

    pub fn get_by_key_id(&self, interner: &TwoTierInterner, kid: usize) -> MetaValue {
        match &self.payload {
            LatticePayload::BoolOr(words) => {
                let w = words.get(kid >> 6).copied().unwrap_or(0);
                MetaValue::Bool(((w >> (kid & 63)) & 1) != 0)
            }
            LatticePayload::SmallSet { masks, domain } => {
                let m = masks.get(kid).copied().unwrap_or(0);
                let mut elems = Vec::new();
                for (bit, &elem_id) in domain.iter().enumerate() {
                    if bit < 64 && ((m >> bit) & 1) != 0 {
                        if let Some(v) = interner.resolve_value(elem_id) {
                            elems.push(v.clone());
                        }
                    }
                }
                MetaValue::set(elems)
            }
            LatticePayload::SparseSet(chunks_vec) => {
                let Some(chunks) = chunks_vec.get(kid) else {
                    return MetaValue::Set(Vec::new());
                };
                let mut elems = Vec::new();
                for &(chunk_idx, mask) in chunks {
                    for bit in 0..64u32 {
                        if ((mask >> bit) & 1) != 0 {
                            let elem_id = chunk_idx * 64 + bit;
                            if let Some(v) = interner.resolve_value(elem_id) {
                                elems.push(v.clone());
                            } else {
                                elems.push(MetaValue::Nat(elem_id as u128));
                            }
                        }
                    }
                }
                MetaValue::set(elems)
            }
            LatticePayload::General { vals, .. } => vals
                .get(kid)
                .cloned()
                .unwrap_or_else(|| self.spec.kind.bottom_value()),
        }
    }

    /// Join `incoming` into key `key_words`. Returns `(key_id, changed, new_val)`.
    pub fn join_cell(
        &mut self,
        interner: &mut TwoTierInterner,
        key_words: &[u32],
        incoming: &MetaValue,
    ) -> (u32, bool, MetaValue) {
        let (kid_u32, inserted_key) = self.keys_table.insert_row(key_words);
        let kid = kid_u32 as usize;

        enum SmallSetAction {
            Done((u32, bool, MetaValue)),
            PromoteToSparse,
        }

        let small_res = if let LatticePayload::SmallSet { masks, domain } = &mut self.payload {
            if masks.len() <= kid {
                masks.resize(kid + 1, 0);
            }
            let old_mask = masks[kid];
            let mut new_mask = old_mask;
            let mut need_promote = false;
            let items_slice: &[MetaValue] = match incoming {
                MetaValue::Set(items) | MetaValue::List(items) => items.as_slice(),
                MetaValue::Bottom | MetaValue::Unit => &[],
                other => std::slice::from_ref(other),
            };
            for it in items_slice {
                let elem_id = interner.intern_value(it);
                if let Some(bit) = domain.iter().position(|&id| id == elem_id) {
                    new_mask |= 1u64 << bit;
                } else if domain.len() < 64 {
                    let bit = domain.len();
                    domain.push(elem_id);
                    new_mask |= 1u64 << bit;
                } else {
                    need_promote = true;
                    break;
                }
            }
            if need_promote {
                SmallSetAction::PromoteToSparse
            } else {
                masks[kid] = new_mask;
                let changed = new_mask != old_mask || (inserted_key && new_mask != 0);
                let val = self.get_by_key_id(interner, kid);
                SmallSetAction::Done((kid_u32, changed, val))
            }
        } else {
            SmallSetAction::PromoteToSparse
        };

        if let SmallSetAction::Done(res) = small_res {
            return res;
        }

        // Promote `SmallSet` to `SparseSet` transparently when > 64 distinct domain items appear.
        if let LatticePayload::SmallSet { masks, domain } = &self.payload {
            let mut chunks_vec = Vec::with_capacity(masks.len().max(kid + 1));
            for &m in masks {
                let mut chunks: Vec<(u32, u64)> = Vec::new();
                for (bit, &elem_id) in domain.iter().enumerate() {
                    if bit < 64 && ((m >> bit) & 1) != 0 {
                        let c_idx = elem_id >> 6;
                        let c_bit = 1u64 << (elem_id & 63);
                        match chunks.binary_search_by_key(&c_idx, |&(c, _)| c) {
                            Ok(pos) => chunks[pos].1 |= c_bit,
                            Err(pos) => chunks.insert(pos, (c_idx, c_bit)),
                        }
                    }
                }
                chunks_vec.push(chunks);
            }
            self.payload = LatticePayload::SparseSet(chunks_vec);
        }

        match &mut self.payload {
            LatticePayload::BoolOr(words) => {
                let need_words = (kid >> 6) + 1;
                if words.len() < need_words {
                    words.resize(need_words, 0);
                }
                let bit = 1u64 << (kid & 63);
                let old_set = (words[kid >> 6] & bit) != 0;
                let inc_true = matches!(incoming, MetaValue::Bool(true));
                if inc_true && !old_set {
                    words[kid >> 6] |= bit;
                    (kid_u32, true, MetaValue::Bool(true))
                } else {
                    (kid_u32, inserted_key && inc_true, MetaValue::Bool(old_set))
                }
            }
            LatticePayload::SmallSet { .. } => unreachable!("SmallSet promoted above"),
            LatticePayload::SparseSet(chunks_vec) => {
                if chunks_vec.len() <= kid {
                    chunks_vec.resize_with(kid + 1, Vec::new);
                }
                let chunks = &mut chunks_vec[kid];
                let mut changed = false;
                let items_slice: &[MetaValue] = match incoming {
                    MetaValue::Set(items) | MetaValue::List(items) => items.as_slice(),
                    MetaValue::Bottom | MetaValue::Unit => &[],
                    other => std::slice::from_ref(other),
                };
                for it in items_slice {
                    let elem_id = interner.intern_value(it);
                    let c_idx = elem_id >> 6;
                    let bit = 1u64 << (elem_id & 63);
                    match chunks.binary_search_by_key(&c_idx, |&(c, _)| c) {
                        Ok(pos) => {
                            if (chunks[pos].1 & bit) == 0 {
                                chunks[pos].1 |= bit;
                                changed = true;
                            }
                        }
                        Err(pos) => {
                            chunks.insert(pos, (c_idx, bit));
                            changed = true;
                        }
                    }
                }
                let val = self.get_by_key_id(interner, kid);
                (kid_u32, changed, val)
            }
            LatticePayload::General { vals, updates } => {
                let bottom = self.spec.kind.bottom_value();
                if vals.len() <= kid {
                    vals.resize(kid + 1, bottom.clone());
                    updates.resize(kid + 1, 0);
                }
                let old = vals[kid].clone();
                let count = updates[kid];
                let next = self.spec.apply_join_or_widen(&old, incoming, count);
                let changed = !next.meta_eq(&old) || inserted_key && !next.meta_eq(&bottom);
                if !next.meta_eq(&old) {
                    updates[kid] = updates[kid].saturating_add(1);
                }
                vals[kid] = next.clone();
                (kid_u32, changed, next)
            }
        }
    }
}

// ============================================================================
// 5. Leapfrog Triejoin (`eval_wcoj`) & Magic-Set `reach+`/`reach*`
// ============================================================================

#[derive(Clone, Debug, Default)]
struct TrieLevel {
    keys: Vec<u32>,
    /// For non-leaf levels: `child_offsets[i]..child_offsets[i+1]` is the key slice in `levels[lvl+1]`.
    child_offsets: Vec<u32>,
}

/// Sorted N-ary CSR trie for k-ary relations supporting Leapfrog Triejoin.
#[derive(Clone, Debug)]
struct NaryTrie {
    levels: Vec<TrieLevel>,
    /// Original `row_id` for each leaf node in `levels.last()`.
    leaf_rows: Vec<u32>,
}

impl NaryTrie {
    fn build(table: &FlatTable, cols: &[usize]) -> Self {
        let arity = cols.len();
        let mut tuples: Vec<(Vec<u32>, u32)> = (0..table.row_count)
            .map(|r| {
                let row = table.row(r);
                let ks = cols.iter().map(|&c| row[c]).collect();
                (ks, r as u32)
            })
            .collect();
        tuples.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        tuples.dedup_by(|a, b| a.0 == b.0);

        let mut levels = vec![TrieLevel::default(); arity];
        let mut leaf_rows = Vec::new();
        if tuples.is_empty() || arity == 0 {
            return NaryTrie { levels, leaf_rows };
        }

        // Build each level in DFS order over sorted unique tuples.
        #[crate::grows_stack]
        fn build_level(
            tuples: &[(Vec<u32>, u32)],
            depth: usize,
            arity: usize,
            levels: &mut [TrieLevel],
            leaf_rows: &mut Vec<u32>,
        ) {
            let mut i = 0;
            while i < tuples.len() {
                let k = tuples[i].0[depth];
                let mut j = i + 1;
                while j < tuples.len() && tuples[j].0[depth] == k {
                    j += 1;
                }
                levels[depth].keys.push(k);
                if depth + 1 == arity {
                    leaf_rows.push(tuples[i].1);
                } else {
                    if levels[depth].child_offsets.is_empty() {
                        levels[depth].child_offsets.push(0);
                    }
                    build_level(&tuples[i..j], depth + 1, arity, levels, leaf_rows);
                    let end = levels[depth + 1].keys.len() as u32;
                    levels[depth].child_offsets.push(end);
                }
                i = j;
            }
        }

        build_level(&tuples, 0, arity, &mut levels, &mut leaf_rows);
        NaryTrie { levels, leaf_rows }
    }

    fn slice_at(&self, pos: usize, parent_node: usize) -> (usize, &[u32]) {
        if pos == 0 {
            (0, &self.levels[0].keys)
        } else {
            let parent = &self.levels[pos - 1];
            let s = parent.child_offsets[parent_node] as usize;
            let e = parent.child_offsets[parent_node + 1] as usize;
            (s, &self.levels[pos].keys[s..e])
        }
    }
}

/// Binary-search / galloping leapfrog intersection across 2+ sorted `u32` slices.
fn leapfrog_intersect(iters: &[&[u32]], out: &mut Vec<u32>) {
    out.clear();
    if iters.is_empty() || iters.iter().any(|s| s.is_empty()) {
        return;
    }
    if iters.len() == 1 {
        out.extend_from_slice(iters[0]);
        return;
    }
    // Order starting pointers by their first element.
    let k = iters.len();
    let mut pos = vec![0usize; k];
    // Find initial max element and pivot index.
    let mut max_val = iters[0][0];
    let mut p = 0usize;
    let mut i = 1usize;
    loop {
        if i == k {
            i = 0;
        }
        let slice = iters[i];
        let cur = slice[pos[i]];
        if cur == max_val {
            if i == p {
                // Check if all equal max_val
                if iters.iter().enumerate().all(|(idx, s)| s[pos[idx]] == max_val) {
                    out.push(max_val);
                    pos[p] += 1;
                    if pos[p] >= iters[p].len() {
                        break;
                    }
                    max_val = iters[p][pos[p]];
                }
            }
            i += 1;
            continue;
        }
        // Seek `max_val` in `slice[pos[i]..]` via binary search.
        let rest = &slice[pos[i]..];
        let step = match rest.binary_search(&max_val) {
            Ok(found) => {
                pos[i] += found;
                max_val
            }
            Err(ins) => {
                pos[i] += ins;
                if pos[i] >= slice.len() {
                    break;
                }
                let next_v = slice[pos[i]];
                if next_v > max_val {
                    max_val = next_v;
                    p = i;
                }
                next_v
            }
        };
        let _ = step;
        i += 1;
    }
}

/// Evaluate a multi-way cyclic join (`RelPlan::WcojJoin`) via Leapfrog Triejoin.
/// Returns a list of `(joined_vars_binding, matched_row_ids_per_atom)` tuples.
pub fn eval_wcoj(
    tables: &HashMap<TableId, FlatTable>,
    schemas: &TableRegistry,
    relations: &[WcojAtom],
    join_vars: &[VarId],
) -> Vec<(Vec<(VarId, u32)>, Vec<FactRef>)> {
    let mut resolved: Vec<(&WcojAtom, &FlatTable)> = Vec::with_capacity(relations.len());
    for atom in relations {
        let Some(tbl) = tables.get(&atom.table) else {
            return Vec::new();
        };
        resolved.push((atom, tbl));
    }
    eval_wcoj_resolved(&resolved, schemas, join_vars)
        .into_iter()
        .map(|(binding, facts, _)| (binding, facts))
        .collect()
}

fn eval_wcoj_resolved(
    relations: &[(&WcojAtom, &FlatTable)],
    schemas: &TableRegistry,
    join_vars: &[VarId],
) -> Vec<(Vec<(VarId, u32)>, Vec<FactRef>, Vec<Vec<u32>>)> {
    if relations.is_empty() || join_vars.is_empty() {
        return Vec::new();
    }

    // Map each atom to `(col_indices_ordered_by_join_vars, table)`
    let var_pos: HashMap<VarId, usize> = join_vars
        .iter()
        .enumerate()
        .map(|(i, v)| (*v, i))
        .collect();

    struct AtomPrep<'a> {
        table_id: TableId,
        table: &'a FlatTable,
        /// `(depth_in_join_vars, col_index)` sorted by `depth_in_join_vars` ascending.
        ordered_cols: Vec<(usize, usize)>,
        trie: NaryTrie,
    }

    let mut preps: Vec<AtomPrep<'_>> = Vec::with_capacity(relations.len());
    for &(atom, table) in relations {
        let Some(schema) = schemas.get_by_id(atom.table) else {
            return Vec::new();
        };
        let mut ordered_cols: Vec<(usize, usize)> = Vec::new();
        for (col_name, jv) in &atom.var_cols {
            let Some(&depth) = var_pos.get(jv) else {
                continue;
            };
            if let Some(ci) = schema.col_index(col_name) {
                ordered_cols.push((depth, ci));
            } else if let Some(ci) = col_name
                .strip_prefix("col")
                .and_then(|s| s.parse::<usize>().ok())
            {
                if ci < table.arity {
                    ordered_cols.push((depth, ci));
                }
            }
        }
        if ordered_cols.is_empty() {
            return Vec::new();
        }
        ordered_cols.sort_by_key(|(d, _)| *d);
        let cols: Vec<usize> = ordered_cols.iter().map(|(_, c)| *c).collect();
        let trie = NaryTrie::build(table, &cols);
        preps.push(AtomPrep {
            table_id: atom.table,
            table,
            ordered_cols,
            trie,
        });
    }

    // Backtracking Leapfrog search across `join_vars[0..N]`
    let mut results = Vec::new();
    let mut assigned = vec![0u32; join_vars.len()];
    let mut active_nodes = vec![0usize; preps.len()];

    #[crate::grows_stack]
    fn dfs(
        depth: usize,
        join_vars: &[VarId],
        preps: &[AtomPrep<'_>],
        assigned: &mut [u32],
        active_nodes: &mut [usize],
        results: &mut Vec<(Vec<(VarId, u32)>, Vec<FactRef>, Vec<Vec<u32>>)>,
    ) {
        if depth == join_vars.len() {
            let binding: Vec<(VarId, u32)> = join_vars
                .iter()
                .copied()
                .zip(assigned.iter().copied())
                .collect();
            let mut facts = Vec::with_capacity(preps.len());
            let mut row_words = Vec::with_capacity(preps.len());
            for (ai, prep) in preps.iter().enumerate() {
                if let Some(&rid) = prep.trie.leaf_rows.get(active_nodes[ai]) {
                    facts.push(FactRef {
                        table: prep.table_id,
                        row_id: rid,
                        span: Span::new(0, 0),
                    });
                    row_words.push(prep.table.row(rid as usize).to_vec());
                }
            }
            results.push((binding, facts, row_words));
            return;
        }

        // Gather all sorted candidate slices for `join_vars[depth]` from participating atoms.
        // An atom may bind `join_vars[depth]` to multiple columns (self-loop e.g. `Tri(x, x, z)`),
        // which sit contiguously in `ordered_cols` as `first_pos .. first_pos + count`.
        let mut participating: Vec<(usize, usize, usize)> = Vec::new();
        let mut slices: Vec<&[u32]> = Vec::new();
        for (ai, prep) in preps.iter().enumerate() {
            if let Some(first_pos) = prep.ordered_cols.iter().position(|(d, _)| *d == depth) {
                let count = prep.ordered_cols[first_pos..]
                    .iter()
                    .take_while(|(d, _)| *d == depth)
                    .count();
                let (_base_off, slice) = prep.trie.slice_at(first_pos, active_nodes[ai]);
                slices.push(slice);
                participating.push((ai, first_pos, count));
            }
        }
        let mut candidates = Vec::new();
        leapfrog_intersect(&slices, &mut candidates);
        for val in candidates {
            assigned[depth] = val;
            let mut saved = Vec::with_capacity(participating.len());
            let mut all_found = true;
            for &(ai, first_pos, count) in &participating {
                let mut cur_node = active_nodes[ai];
                let mut ok = true;
                for pos in first_pos..(first_pos + count) {
                    let (base_off, slice) = preps[ai].trie.slice_at(pos, cur_node);
                    if let Ok(rel_idx) = slice.binary_search(&val) {
                        cur_node = base_off + rel_idx;
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    saved.push((ai, active_nodes[ai]));
                    active_nodes[ai] = cur_node;
                } else {
                    all_found = false;
                    break;
                }
            }
            if all_found {
                dfs(depth + 1, join_vars, preps, assigned, active_nodes, results);
            }
            for (ai, prev) in saved {
                active_nodes[ai] = prev;
            }
        }
    }

    dfs(0, join_vars, &preps, &mut assigned, &mut active_nodes, &mut results);
    results
}

// ============================================================================
// 6. Register-Bytecode VM (`BytecodeProgram` + `MetaOp`)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetaOp {
    ScanStart {
        table: TableId,
        use_delta: bool,
        reg_row: u16,
        reg_cursor: u16,
        jmp_done: u32,
    },
    ScanNext {
        reg_cursor: u16,
        reg_row: u16,
        jmp_loop: u32,
        jmp_done: u32,
    },
    CsrProbeStart {
        table: TableId,
        col: u16,
        reg_key: u16,
        reg_cursor: u16,
        jmp_empty: u32,
    },
    CsrProbeNext {
        reg_cursor: u16,
        reg_row: u16,
        jmp_loop: u32,
        jmp_done: u32,
    },
    LoadCol {
        table: TableId,
        use_delta: bool,
        reg_row: u16,
        col: u16,
        reg_dst: u16,
    },
    LoadConstU32 {
        val: u32,
        reg_dst: u16,
    },
    MoveReg {
        reg_src: u16,
        reg_dst: u16,
    },
    CmpU32 {
        op: CmpOp,
        reg_a: u16,
        reg_b: u16,
        jmp_fail: u32,
    },
    EmitRow {
        target: TableId,
        regs: Vec<u16>,
    },
    JoinCell {
        target: TableId,
        key_regs: Vec<u16>,
        val_reg: u16,
    },
    Jump {
        target_pc: u32,
    },
    Halt,
}

#[derive(Clone, Debug)]
pub struct BytecodeProgram {
    pub ops: Vec<MetaOp>,
    pub num_regs: usize,
    pub total_slot: TableId,
}

/// Optional external evaluator callback for user-defined `meta fn` calls (`CallFn`).
pub trait MetaFnEvaluator {
    fn eval_fn(&mut self, fn_name: &str, args: &[MetaValue]) -> Result<MetaValue, String>;
    fn eval_fn_with_context(
        &mut self,
        _rule_module: &str,
        _rule_span: Span,
        fn_name: &str,
        args: &[MetaValue],
    ) -> Result<MetaValue, String> {
        self.eval_fn(fn_name, args)
    }
}

#[derive(Default)]
pub struct NoopMetaFnEvaluator;

impl MetaFnEvaluator for NoopMetaFnEvaluator {
    fn eval_fn(&mut self, fn_name: &str, args: &[MetaValue]) -> Result<MetaValue, String> {
        Ok(MetaValue::Adt {
            ctor: fn_name.to_string(),
            tag: meta_hash_64(fn_name.as_bytes()) as u32,
            fields: args.to_vec(),
        })
    }
}

/// Attempt to compile pure relational `Scan`/`HashJoin`/`Filter`/`EmitTable` plans
/// into the flat register-bytecode VM (`BytecodeProgram`), bypassing AST/Core interpretation.
pub fn try_compile_bytecode(
    plan: &RelPlan,
    registry: &TableRegistry,
    interner: &mut TwoTierInterner,
    delta_table: Option<TableId>,
) -> Option<BytecodeProgram> {
    // Support Scan / HashJoin / Filter chains terminating in EmitTable or JoinLattice.
    let mut b = BytecodeBuilder {
        ops: Vec::new(),
        next_reg: 0,
        var_row_reg: HashMap::new(),
        var_table: HashMap::new(),
        registry,
        interner,
        delta_table,
    };
    b.compile_node(plan)?;
    b.ops.push(MetaOp::Halt);
    Some(BytecodeProgram {
        ops: b.ops,
        num_regs: b.next_reg as usize,
        total_slot: TableId(0),
    })
}

struct BytecodeBuilder<'a> {
    ops: Vec<MetaOp>,
    next_reg: u16,
    /// `(table_id, use_delta, row_reg)` for each bound `VarId`
    var_row_reg: HashMap<VarId, (TableId, bool, u16)>,
    var_table: HashMap<VarId, TableId>,
    registry: &'a TableRegistry,
    interner: &'a mut TwoTierInterner,
    delta_table: Option<TableId>,
}

impl<'a> BytecodeBuilder<'a> {
    fn alloc_reg(&mut self) -> u16 {
        let r = self.next_reg;
        self.next_reg += 1;
        r
    }

    fn expr_col_type(&self, expr: &MetaExpr) -> Option<MetaColType> {
        match expr {
            MetaExpr::FieldProj { base, field } => {
                let MetaExpr::Var(v) = base.as_ref() else {
                    return None;
                };
                let &(tid, _, _) = self.var_row_reg.get(v)?;
                let schema = self.registry.get_by_id(tid)?;
                let ci = schema.col_index(field)?;
                Some(schema.columns[ci].col_type.clone())
            }
            MetaExpr::LitBool(_) => Some(MetaColType::Bool),
            MetaExpr::LitInt(_) => Some(MetaColType::Int),
            MetaExpr::LitNat(_) => Some(MetaColType::Nat),
            MetaExpr::LitStr(_) => Some(MetaColType::String),
            MetaExpr::LitSym(_) => Some(MetaColType::Symbol),
            MetaExpr::LitUnit => Some(MetaColType::Unit),
            _ => None,
        }
    }

    fn compile_expr_as_col(&mut self, expr: &MetaExpr, target_ty: Option<&MetaColType>) -> Option<u16> {
        if let Some(ct) = target_ty {
            match (expr, ct) {
                (MetaExpr::LitStr(s), MetaColType::ModulePath) => {
                    let id = self.interner.intern_value(&MetaValue::ModulePath(s.clone()));
                    let r = self.alloc_reg();
                    self.ops.push(MetaOp::LoadConstU32 { val: id, reg_dst: r });
                    return Some(r);
                }
                (MetaExpr::LitStr(s), MetaColType::Symbol) => {
                    let id = self.interner.intern_value(&MetaValue::Symbol(s.clone()));
                    let r = self.alloc_reg();
                    self.ops.push(MetaOp::LoadConstU32 { val: id, reg_dst: r });
                    return Some(r);
                }
                (MetaExpr::LitSym(s), MetaColType::String) => {
                    let id = self.interner.intern_value(&MetaValue::String(s.clone()));
                    let r = self.alloc_reg();
                    self.ops.push(MetaOp::LoadConstU32 { val: id, reg_dst: r });
                    return Some(r);
                }
                (MetaExpr::LitSym(s), MetaColType::ModulePath) => {
                    let id = self.interner.intern_value(&MetaValue::ModulePath(s.clone()));
                    let r = self.alloc_reg();
                    self.ops.push(MetaOp::LoadConstU32 { val: id, reg_dst: r });
                    return Some(r);
                }
                (MetaExpr::LitInt(i), MetaColType::Nat) if *i >= 0 => {
                    let id = self.interner.intern_value(&MetaValue::Nat(*i as u128));
                    let r = self.alloc_reg();
                    self.ops.push(MetaOp::LoadConstU32 { val: id, reg_dst: r });
                    return Some(r);
                }
                (MetaExpr::LitNat(n), MetaColType::Int) if *n <= i128::MAX as u128 => {
                    let id = self.interner.intern_value(&MetaValue::Int(*n as i128));
                    let r = self.alloc_reg();
                    self.ops.push(MetaOp::LoadConstU32 { val: id, reg_dst: r });
                    return Some(r);
                }
                _ => {}
            }
        }
        self.compile_expr(expr)
    }

    fn is_strict_tag_col(ct: &MetaColType) -> bool {
        !matches!(ct, MetaColType::MetaDyn)
    }

    fn compile_expr(&mut self, expr: &MetaExpr) -> Option<u16> {
        match expr {
            MetaExpr::LitBool(b) => {
                let id = self.interner.intern_value(&MetaValue::Bool(*b));
                let r = self.alloc_reg();
                self.ops.push(MetaOp::LoadConstU32 { val: id, reg_dst: r });
                Some(r)
            }
            MetaExpr::LitInt(i) => {
                let id = self.interner.intern_value(&MetaValue::Int(*i));
                let r = self.alloc_reg();
                self.ops.push(MetaOp::LoadConstU32 { val: id, reg_dst: r });
                Some(r)
            }
            MetaExpr::LitNat(n) => {
                let id = self.interner.intern_value(&MetaValue::Nat(*n));
                let r = self.alloc_reg();
                self.ops.push(MetaOp::LoadConstU32 { val: id, reg_dst: r });
                Some(r)
            }
            MetaExpr::LitStr(s) => {
                let id = self.interner.intern_value(&MetaValue::String(s.clone()));
                let r = self.alloc_reg();
                self.ops.push(MetaOp::LoadConstU32 { val: id, reg_dst: r });
                Some(r)
            }
            MetaExpr::LitSym(s) => {
                let id = self.interner.intern_value(&MetaValue::Symbol(s.clone()));
                let r = self.alloc_reg();
                self.ops.push(MetaOp::LoadConstU32 { val: id, reg_dst: r });
                Some(r)
            }
            MetaExpr::LitUnit => {
                let id = self.interner.intern_value(&MetaValue::Unit);
                let r = self.alloc_reg();
                self.ops.push(MetaOp::LoadConstU32 { val: id, reg_dst: r });
                Some(r)
            }
            MetaExpr::FieldProj { base, field } => {
                let MetaExpr::Var(v) = base.as_ref() else {
                    return None;
                };
                let &(tid, is_delta, row_reg) = self.var_row_reg.get(v)?;
                let schema = self.registry.get_by_id(tid)?;
                let col = schema.col_index(field)? as u16;
                let dst = self.alloc_reg();
                self.ops.push(MetaOp::LoadCol {
                    table: tid,
                    use_delta: is_delta,
                    reg_row: row_reg,
                    col,
                    reg_dst: dst,
                });
                Some(dst)
            }
            _ => None,
        }
    }

    #[crate::grows_stack]
    fn compile_filter(
        &mut self,
        pred: &MetaExpr,
        fail_jumps: &mut Vec<usize>,
    ) -> Option<()> {
        match pred {
            MetaExpr::BinOp {
                op: MetaBinOp::And,
                lhs,
                rhs,
            } => {
                self.compile_filter(lhs, fail_jumps)?;
                self.compile_filter(rhs, fail_jumps)?;
                Some(())
            }
            MetaExpr::BinOp { op, lhs, rhs } => {
                // Only `Eq`/`Ne` can be executed directly on interned `u32` IDs (ordering
                // comparisons depend on value semantics, not intern order) and only when both
                // operands are guaranteed to share the same canonical tag representation.
                let cmp = match op {
                    MetaBinOp::Eq => CmpOp::Eq,
                    MetaBinOp::Ne => CmpOp::Ne,
                    _ => return None,
                };
                let lt = self.expr_col_type(lhs)?;
                let rt = self.expr_col_type(rhs)?;
                if !Self::is_strict_tag_col(&lt) || !Self::is_strict_tag_col(&rt) {
                    return None;
                }
                let (ra, rb) = if lt == rt {
                    (self.compile_expr(lhs)?, self.compile_expr(rhs)?)
                } else if matches!(
                    &**lhs,
                    MetaExpr::LitStr(_) | MetaExpr::LitSym(_) | MetaExpr::LitInt(_) | MetaExpr::LitNat(_)
                ) {
                    (self.compile_expr_as_col(lhs, Some(&rt))?, self.compile_expr(rhs)?)
                } else if matches!(
                    &**rhs,
                    MetaExpr::LitStr(_) | MetaExpr::LitSym(_) | MetaExpr::LitInt(_) | MetaExpr::LitNat(_)
                ) {
                    (self.compile_expr(lhs)?, self.compile_expr_as_col(rhs, Some(&lt))?)
                } else {
                    return None;
                };
                let j_idx = self.ops.len();
                self.ops.push(MetaOp::CmpU32 {
                    op: cmp,
                    reg_a: ra,
                    reg_b: rb,
                    jmp_fail: 0,
                });
                fail_jumps.push(j_idx);
                Some(())
            }
            _ => None,
        }
    }

    fn compile_node(&mut self, plan: &RelPlan) -> Option<()> {
        match plan {
            RelPlan::EmitTable {
                input,
                target,
                row_expr,
                ..
            } => {
                let mut regs = Vec::new();
                // Compile loop header
                let patches = self.compile_producer(input)?;
                let schema_cols: Vec<MetaColType> = self
                    .registry
                    .get_by_id(*target)
                    .map(|s| s.columns.iter().map(|c| c.col_type.clone()).collect())
                    .unwrap_or_default();
                let schema_names: Vec<String> = self
                    .registry
                    .get_by_id(*target)
                    .map(|s| s.columns.iter().map(|c| c.name.clone()).collect())
                    .unwrap_or_default();
                match row_expr {
                    MetaExpr::Record { fields, .. } => {
                        for (cname, cty) in schema_names.iter().zip(schema_cols.iter()) {
                            let val_e = fields
                                .iter()
                                .find(|(n, _)| n == cname)
                                .map(|(_, e)| e)?;
                            regs.push(self.compile_expr_as_col(val_e, Some(cty))?);
                        }
                    }
                    MetaExpr::Tuple(xs) => {
                        for (idx, x) in xs.iter().enumerate() {
                            regs.push(self.compile_expr_as_col(x, schema_cols.get(idx))?);
                        }
                    }
                    other => regs.push(self.compile_expr_as_col(other, schema_cols.first())?),
                }
                self.ops.push(MetaOp::EmitRow {
                    target: *target,
                    regs,
                });
                self.close_producer(patches);
                Some(())
            }
            _ => None,
        }
    }

    fn compile_producer(&mut self, plan: &RelPlan) -> Option<Vec<(usize, usize)>> {
        // Returns stack of `(loop_start_pc, next_op_pc_to_patch, end_patch_list)` encoded cleanly.
        let mut loop_frames = Vec::new();
        self.compile_producer_rec(plan, &mut loop_frames)?;
        Some(loop_frames)
    }

    #[crate::grows_stack]
    fn compile_producer_rec(
        &mut self,
        plan: &RelPlan,
        frames: &mut Vec<(usize, usize)>,
    ) -> Option<()> {
        match plan {
            RelPlan::Scan {
                table,
                delta,
                bind,
                filters,
                ..
            } => {
                if self
                    .registry
                    .get_by_id(*table)
                    .is_some_and(|s| {
                        s.lattice.is_some()
                            || crate::core_facts::is_core_demand_table(&s.canonical_name)
                    })
                {
                    return None;
                }
                let use_delta = *delta || self.delta_table == Some(*table);
                let reg_row = self.alloc_reg();
                let reg_cursor = self.alloc_reg();
                self.var_row_reg.insert(*bind, (*table, use_delta, reg_row));
                self.var_table.insert(*bind, *table);

                let start_pc = self.ops.len();
                self.ops.push(MetaOp::ScanStart {
                    table: *table,
                    use_delta,
                    reg_row,
                    reg_cursor,
                    jmp_done: 0,
                });
                let loop_pc = self.ops.len();
                let next_pc = self.ops.len();
                self.ops.push(MetaOp::ScanNext {
                    reg_cursor,
                    reg_row,
                    jmp_loop: (loop_pc + 1) as u32,
                    jmp_done: 0,
                });
                let _ = start_pc;

                let mut fail_jumps = vec![start_pc, next_pc];
                for f in filters {
                    self.compile_filter(f, &mut fail_jumps)?;
                }
                for fj in fail_jumps {
                    frames.push((next_pc, fj));
                }
                Some(())
            }
            RelPlan::HashJoin {
                left,
                left_keys,
                right_table,
                right_scope: _,
                right_delta,
                right_keys,
                right_filters,
                bind_right,
            } => {
                // Only fast-path single-column CSR joins (multi-col falls back to generic executor)
                if left_keys.len() != 1 || right_keys.len() != 1 || right_keys[0].0.len() != 1 {
                    return None;
                }
                let use_delta = *right_delta || self.delta_table == Some(*right_table);
                // `CsrProbeStart` indexes converged `totals` CSR indices; if the right side must
                // scan `deltas`, fall back to semi-naive interpretive/parallel evaluation.
                if use_delta {
                    return None;
                }
                self.compile_producer_rec(left, frames)?;
                let schema = self.registry.get_by_id(*right_table)?;
                // Lattices live in `self.lattices`, and demand-driven `meta/core-*` / virtual
                // `DomTree` tables use lazy per-`fn` extraction; fall back to evaluator.
                if schema.lattice.is_some()
                    || crate::core_facts::is_core_demand_table(&schema.canonical_name)
                {
                    return None;
                }
                let col_name = &right_keys[0].0[0];
                let col_idx = schema.col_index(col_name)?;
                let right_col_ty = &schema.columns[col_idx].col_type;
                if !Self::is_strict_tag_col(right_col_ty) {
                    return None;
                }
                let left_ty = self.expr_col_type(&left_keys[0])?;
                let reg_key = if left_ty == *right_col_ty {
                    self.compile_expr(&left_keys[0])?
                } else if matches!(
                    &left_keys[0],
                    MetaExpr::LitStr(_) | MetaExpr::LitSym(_) | MetaExpr::LitInt(_) | MetaExpr::LitNat(_)
                ) {
                    self.compile_expr_as_col(&left_keys[0], Some(right_col_ty))?
                } else {
                    return None;
                };
                let col = col_idx as u16;
                let reg_cursor = self.alloc_reg();
                let reg_row = self.alloc_reg();
                self.var_row_reg
                    .insert(*bind_right, (*right_table, false, reg_row));
                self.var_table.insert(*bind_right, *right_table);

                let start_pc = self.ops.len();
                self.ops.push(MetaOp::CsrProbeStart {
                    table: *right_table,
                    col,
                    reg_key,
                    reg_cursor,
                    jmp_empty: 0,
                });
                let next_pc = self.ops.len();
                self.ops.push(MetaOp::CsrProbeNext {
                    reg_cursor,
                    reg_row,
                    jmp_loop: (next_pc + 1) as u32,
                    jmp_done: 0,
                });
                let mut fail_jumps = vec![start_pc, next_pc];
                for f in right_filters {
                    self.compile_filter(f, &mut fail_jumps)?;
                }
                for fj in fail_jumps {
                    frames.push((next_pc, fj));
                }
                Some(())
            }
            RelPlan::Filter { input, pred } => {
                self.compile_producer_rec(input, frames)?;
                let continue_pc = frames.last().map(|(n, _)| *n).unwrap_or(0);
                let mut fjs = Vec::new();
                self.compile_filter(pred, &mut fjs)?;
                for fj in fjs {
                    frames.push((continue_pc, fj));
                }
                Some(())
            }
            _ => None,
        }
    }

    fn close_producer(&mut self, frames: Vec<(usize, usize)>) {
        // Group by loop `next_pc` in LIFO order to close nested loops properly
        let mut by_next: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (next_pc, fj) in frames {
            by_next.entry(next_pc).or_default().push(fj);
        }
        for (&next_pc, fjs) in by_next.iter().rev() {
            let jump_back_pc = self.ops.len();
            self.ops.push(MetaOp::Jump {
                target_pc: next_pc as u32,
            });
            let done_pc = self.ops.len() as u32;
            for &fj in fjs {
                let target = if fj == next_pc {
                    done_pc
                } else {
                    match &self.ops[fj] {
                        MetaOp::ScanStart { .. } | MetaOp::CsrProbeStart { .. } => done_pc,
                        _ => next_pc as u32,
                    }
                };
                match &mut self.ops[fj] {
                    MetaOp::ScanStart { jmp_done, .. } => *jmp_done = target,
                    MetaOp::ScanNext { jmp_done, .. } => *jmp_done = target,
                    MetaOp::CsrProbeStart { jmp_empty, .. } => *jmp_empty = target,
                    MetaOp::CsrProbeNext { jmp_done, .. } => *jmp_done = target,
                    MetaOp::CmpU32 { jmp_fail, .. } => *jmp_fail = target,
                    _ => {}
                }
            }
            let _ = jump_back_pc;
        }
    }
}

/// Execute a compiled `BytecodeProgram` against converged/delta tables and CSR indices,
/// writing newly derived raw rows into `emitted`.
/// Translate a delta-cursor position into a total-table row id.
///
/// A delta buffer is built by `commit_outputs` in canonical order, so its
/// positions are not the converged table's ids. A witness must name the row in
/// the total table, which is what `explain_derivation` looks up, so the delta
/// row's words are matched back against the total table here. Falls back to the
/// delta position when either table is unavailable.
fn total_row_id(
    totals: Option<&FlatTable>,
    delta: Option<&FlatTable>,
    delta_pos: u32,
) -> u32 {
    let (Some(totals), Some(delta)) = (totals, delta) else {
        return delta_pos;
    };
    let index = delta_pos as usize;
    if index >= delta.row_count {
        return delta_pos;
    }
    totals
        .lookup_row_id(delta.row(index))
        .unwrap_or(delta_pos)
}

pub fn run_bytecode_program(
    prog: &BytecodeProgram,
    totals: &HashMap<TableId, FlatTable>,
    deltas: &HashMap<TableId, FlatTable>,
    csr_indices: &HashMap<(TableId, usize), DenseCsrIndex>,
    emitted: &mut Vec<(TableId, Vec<u32>, Vec<FactRef>)>,
) {
    let mut regs = vec![0u32; prog.num_regs.max(1)];
    // Cursor state: slice of matching row_ids + position, OR linear `(pos, row_count)` for full scan
    #[derive(Clone)]
    enum Cursor<'a> {
        Linear {
            table: TableId,
            pos: usize,
            len: usize,
        },
        Slice {
            table: TableId,
            rows: &'a [u32],
            pos: usize,
        },
    }
    let mut cursors: Vec<Option<Cursor<'_>>> = vec![None; prog.num_regs.max(1)];
    let mut active_facts: Vec<FactRef> = Vec::new();
    let mut pc = 0usize;

    let get_table = |tid: TableId, delta: bool| -> Option<&FlatTable> {
        if delta {
            deltas.get(&tid).or_else(|| totals.get(&tid))
        } else {
            totals.get(&tid)
        }
    };

    while pc < prog.ops.len() {
        match &prog.ops[pc] {
            MetaOp::Halt => break,
            MetaOp::Jump { target_pc } => {
                pc = *target_pc as usize;
            }
            MetaOp::ScanStart {
                table,
                use_delta,
                reg_cursor,
                jmp_done,
                ..
            } => {
                let len = get_table(*table, *use_delta).map_or(0, |t| t.row_count);
                if len == 0 {
                    pc = *jmp_done as usize;
                } else {
                    cursors[*reg_cursor as usize] = Some(Cursor::Linear {
                        table: *table,
                        pos: 0,
                        len,
                    });
                    pc += 1;
                }
            }
            MetaOp::ScanNext {
                reg_cursor,
                reg_row,
                jmp_loop,
                jmp_done,
            } => {
                let slot = &mut cursors[*reg_cursor as usize];
                match slot {
                    Some(Cursor::Linear {
                        table, pos, len, ..
                    }) if *pos < *len => {
                        let rid = *pos as u32;
                        regs[*reg_row as usize] = rid;
                        *pos += 1;
                        // Report the premise in total-table row ids: a delta
                        // cursor walks delta-local positions, and a witness
                        // naming one would point at the wrong converged row.
                        active_facts.retain(|f| f.table != *table);
                        active_facts.push(FactRef {
                            table: *table,
                            row_id: total_row_id(totals.get(table), deltas.get(table), rid),
                            span: Span::new(0, 0),
                        });
                        pc = *jmp_loop as usize;
                    }
                    _ => {
                        pc = *jmp_done as usize;
                    }
                }
            }
            MetaOp::CsrProbeStart {
                table,
                col,
                reg_key,
                reg_cursor,
                jmp_empty,
            } => {
                let key = regs[*reg_key as usize];
                let slice: &[u32] = csr_indices
                    .get(&(*table, *col as usize))
                    .map(|idx| idx.lookup(key))
                    .unwrap_or(&[]);
                if slice.is_empty() {
                    pc = *jmp_empty as usize;
                } else {
                    cursors[*reg_cursor as usize] = Some(Cursor::Slice {
                        table: *table,
                        rows: slice,
                        pos: 0,
                    });
                    pc += 1;
                }
            }
            MetaOp::CsrProbeNext {
                reg_cursor,
                reg_row,
                jmp_loop,
                jmp_done,
            } => {
                let slot = &mut cursors[*reg_cursor as usize];
                match slot {
                    Some(Cursor::Slice { table, rows, pos }) if *pos < rows.len() => {
                        let rid = rows[*pos];
                        regs[*reg_row as usize] = rid;
                        *pos += 1;
                        active_facts.retain(|f| f.table != *table);
                        active_facts.push(FactRef {
                            table: *table,
                            row_id: total_row_id(totals.get(table), deltas.get(table), rid),
                            span: Span::new(0, 0),
                        });
                        pc = *jmp_loop as usize;
                    }
                    _ => {
                        pc = *jmp_done as usize;
                    }
                }
            }
            MetaOp::LoadCol {
                table,
                use_delta,
                reg_row,
                col,
                reg_dst,
            } => {
                let rid = regs[*reg_row as usize] as usize;
                let val = get_table(*table, *use_delta)
                    .and_then(|t| t.row(rid).get(*col as usize).copied())
                    .unwrap_or(0);
                regs[*reg_dst as usize] = val;
                pc += 1;
            }
            MetaOp::LoadConstU32 { val, reg_dst } => {
                regs[*reg_dst as usize] = *val;
                pc += 1;
            }
            MetaOp::MoveReg { reg_src, reg_dst } => {
                regs[*reg_dst as usize] = regs[*reg_src as usize];
                pc += 1;
            }
            MetaOp::CmpU32 {
                op,
                reg_a,
                reg_b,
                jmp_fail,
            } => {
                let a = regs[*reg_a as usize];
                let b = regs[*reg_b as usize];
                let ok = match op {
                    CmpOp::Eq => a == b,
                    CmpOp::Ne => a != b,
                    CmpOp::Lt => a < b,
                    CmpOp::Le => a <= b,
                    CmpOp::Gt => a > b,
                    CmpOp::Ge => a >= b,
                };
                if ok {
                    pc += 1;
                } else {
                    pc = *jmp_fail as usize;
                }
            }
            MetaOp::EmitRow {
                target,
                regs: out_regs,
            } => {
                let row: Vec<u32> = out_regs.iter().map(|r| regs[*r as usize]).collect();
                emitted.push((*target, row, active_facts.clone()));
                pc += 1;
            }
            MetaOp::JoinCell { .. } => {
                pc += 1;
            }
        }
    }
}

// ============================================================================
// 7. Semi-Naive Evaluation Engine & Errors
// ============================================================================

#[derive(Clone, Debug)]
pub enum EvalError {
    NonConvergent {
        code: &'static str,
        stratum: StratumId,
        rule: String,
        table: String,
        iterations: u32,
        row_count: usize,
        last_rows: Vec<Vec<u32>>,
    },
    ConstConflict {
        code: &'static str,
        lattice: String,
        key: Vec<MetaValue>,
        val_left: MetaValue,
        val_right: MetaValue,
        trace_left: Option<DerivationTrace>,
        trace_right: Option<DerivationTrace>,
    },
    EvalFailure(String),
}

impl EvalError {
    pub fn code(&self) -> &'static str {
        match self {
            EvalError::NonConvergent { code, .. } | EvalError::ConstConflict { code, .. } => code,
            EvalError::EvalFailure(_) => "E-META-EVAL",
        }
    }

    pub fn message(&self) -> String {
        match self {
            EvalError::NonConvergent {
                code,
                stratum,
                rule,
                table,
                iterations,
                row_count,
                ..
            } => format!(
                "{code}: meta evaluation did not converge in stratum #{} (rule `{rule}`, table `{table}`, iterations={iterations}, rows={row_count})",
                stratum.0
            ),
            EvalError::ConstConflict {
                code,
                lattice,
                key,
                val_left,
                val_right,
                ..
            } => format!(
                "{code}: conflicting Const lattice writes in `{lattice}` for key {key:?}: left={val_left:?}, right={val_right:?}"
            ),
            EvalError::EvalFailure(msg) => msg.clone(),
        }
    }
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

#[derive(Clone, Debug)]
enum BindVal {
    Row {
        table: TableId,
        _row_id: u32,
        words: Vec<u32>,
    },
    Val(MetaValue),
}

#[derive(Clone, Debug, Default)]
struct PendingOutputs {
    table_rows: Vec<(TableId, Vec<MetaValue>, RuleId, Vec<FactRef>)>,
    lattice_writes: Vec<(TableId, Vec<MetaValue>, MetaValue, RuleId, Vec<FactRef>)>,
}

/// Central execution state for relational `meta` evaluation.
pub struct MetaEngine<'a> {
    pub registry: &'a TableRegistry,
    pub interner: TwoTierInterner,
    pub tables: HashMap<TableId, FlatTable>,
    pub lattices: HashMap<TableId, LatticeStore>,
    pub csr_indices: HashMap<(TableId, usize), DenseCsrIndex>,
    pub intrusive_indices: HashMap<(TableId, Vec<usize>), IntrusiveHashIndex>,
    pub provenance: ProvenanceArena,
    pub materialized: HashMap<u32, Vec<MetaValue>>,
    materialized_envs: HashMap<u32, Vec<(Vec<FactRef>, HashMap<VarId, BindVal>)>>,
    materialized_plans: HashMap<u32, RelPlan>,
    current_rule_module: String,
    current_rule_span: Span,
    pub limits: MetaLimits,
    /// Delta buffers kept ONLY while inside `eval_stratum`; cleared on return.
    active_deltas_count: usize,
    fn_memo: HashMap<(String, String, Vec<u8>), MetaValue>,
    /// O(1) uniqueness index for `#[key(...)]` strict subsets on `UserDefined` tables.
    user_key_index: HashMap<TableId, HashMap<Vec<u8>, Vec<u32>>>,
    /// Virtual Euler-tour dominator trees per function symbol ID (`meta/core-dominates`).
    pub dom_trees: HashMap<u32, crate::core_facts::DomTree>,
    /// Virtual Euler-tour post-dominator trees per function symbol ID (`meta/core-post-dominates`).
    pub post_dom_trees: HashMap<u32, crate::core_facts::DomTree>,
    /// Flat `u32` Discrimination Trees for pattern-indexed tables (`compiler/RewriteRule`, `meta/lemmas`, `meta/instances`).
    pub discr_trees: HashMap<(TableId, usize), crate::discr_tree::DiscrTree>,
    /// Lazy per-`fn` Core IR extraction provider.
    core_provider: Option<Box<dyn crate::core_facts::CoreAnalysisProvider + 'a>>,
    extracted_core_fns: HashSet<(String, TableId)>,
    extracted_core_all: HashSet<TableId>,
}

impl<'a> MetaEngine<'a> {
    #[crate::grows_stack]
    pub fn new(registry: &'a TableRegistry, limits: MetaLimits) -> Self {
        let mut engine = MetaEngine {
            registry,
            interner: TwoTierInterner::new(),
            tables: HashMap::new(),
            lattices: HashMap::new(),
            csr_indices: HashMap::new(),
            intrusive_indices: HashMap::new(),
            provenance: ProvenanceArena::default(),
            materialized: HashMap::new(),
            materialized_envs: HashMap::new(),
            materialized_plans: HashMap::new(),
            current_rule_module: String::new(),
            current_rule_span: Span::new(1, 1),
            limits,
            active_deltas_count: 0,
            fn_memo: HashMap::new(),
            user_key_index: HashMap::new(),
            dom_trees: HashMap::new(),
            post_dom_trees: HashMap::new(),
            discr_trees: HashMap::new(),
            core_provider: None,
            extracted_core_fns: HashSet::new(),
            extracted_core_all: HashSet::new(),
        };
        for schema in registry.all_schemas() {
            match &schema.lattice {
                Some(spec) => {
                    let key_arity = schema.columns.len().saturating_sub(1);
                    engine.lattices.insert(
                        schema.id,
                        LatticeStore::new(schema.id, key_arity, spec.clone()),
                    );
                }
                None => {
                    engine
                        .tables
                        .insert(schema.id, FlatTable::new(schema.id, schema.columns.len()));
                }
            }
        }
        engine
    }

    pub fn active_delta_buffers_len(&self) -> usize {
        self.active_deltas_count
    }

    fn canonicalize_row(&self, table: TableId, row: &[MetaValue]) -> Vec<MetaValue> {
        match self.registry.get_by_id(table) {
            Some(schema) => crate::meta_tables::canonicalize_row_for_schema(schema, row),
            None => row.to_vec(),
        }
    }

    pub fn insert_fact(&mut self, table: TableId, row: &[MetaValue]) -> u32 {
        let canon = self.canonicalize_row(table, row);
        let words: Vec<u32> = canon
            .iter()
            .map(|v| self.interner.intern_value(v))
            .collect();
        let tbl = self
            .tables
            .entry(table)
            .or_insert_with(|| FlatTable::new(table, words.len()));
        let (rid, inserted) = tbl.insert_row(&words);
        if inserted {
            self.invalidate_table_indices(table);
        }
        rid
    }

    fn invalidate_table_indices(&mut self, table: TableId) {
        if !self.csr_indices.is_empty() {
            self.csr_indices.retain(|(t, _), _| *t != table);
        }
        if !self.intrusive_indices.is_empty() {
            self.intrusive_indices.retain(|(t, _), _| *t != table);
        }
        if !self.discr_trees.is_empty() {
            self.discr_trees.retain(|(t, _), _| *t != table);
        }
    }

    pub fn set_core_provider(&mut self, provider: Box<dyn crate::core_facts::CoreAnalysisProvider + 'a>) {
        self.core_provider = Some(provider);
    }

    pub fn insert_dom_tree(&mut self, fn_sym: &str, tree: crate::core_facts::DomTree) {
        let id = self.interner.intern_symbol(fn_sym);
        self.dom_trees.insert(id, tree);
    }

    pub fn insert_post_dom_tree(&mut self, fn_sym: &str, tree: crate::core_facts::DomTree) {
        let id = self.interner.intern_symbol(fn_sym);
        self.post_dom_trees.insert(id, tree);
    }

    pub fn is_virtual_dom_table(&self, table: TableId) -> Option<bool> {
        let name = self.registry.get_by_id(table)?.canonical_name.as_str();
        if name == "meta/core-dominates" {
            Some(false)
        } else if name == "meta/core-post-dominates" {
            Some(true)
        } else {
            None
        }
    }

    pub fn check_dominates(&mut self, fn_sym: &str, dom_blk: u32, blk: u32, post: bool) -> bool {
        let tname = if post {
            "meta/core-post-dominates"
        } else {
            "meta/core-dominates"
        };
        if let Some(tid) = self.registry.id_of(tname) {
            self.ensure_core_table_for_fn(fn_sym, tid);
        }
        let fn_id = self.interner.intern_symbol(fn_sym);
        let map = if post {
            &self.post_dom_trees
        } else {
            &self.dom_trees
        };
        map.get(&fn_id).is_some_and(|dt| dt.dominates(dom_blk, blk))
    }

    pub fn ensure_core_table_for_fn(&mut self, fn_sym: &str, table: TableId) {
        let is_core = self
            .registry
            .get_by_id(table)
            .is_some_and(|s| crate::core_facts::is_core_demand_table(&s.canonical_name));
        if !is_core || self.extracted_core_all.contains(&table) {
            return;
        }
        if !self.extracted_core_fns.insert((fn_sym.to_string(), table)) {
            return;
        }
        let Some(mut provider) = self.core_provider.take() else {
            return;
        };
        let mut out_rows = Vec::new();
        provider.ensure_fn_facts(
            fn_sym,
            &[table],
            self.registry,
            &mut self.interner,
            &mut self.dom_trees,
            &mut self.post_dom_trees,
            &mut out_rows,
        );
        self.core_provider = Some(provider);
        for (tid, rows) in out_rows {
            self.extracted_core_fns.insert((fn_sym.to_string(), tid));
            for row in rows {
                self.insert_fact(tid, &row);
            }
        }
    }

    pub fn ensure_core_table_all(&mut self, table: TableId) {
        let is_core = self
            .registry
            .get_by_id(table)
            .is_some_and(|s| crate::core_facts::is_core_demand_table(&s.canonical_name));
        if !is_core || !self.extracted_core_all.insert(table) {
            return;
        }
        let Some(mut provider) = self.core_provider.take() else {
            return;
        };
        let mut out_rows = Vec::new();
        provider.ensure_all_fns(
            &[table],
            self.registry,
            &mut self.interner,
            &mut self.dom_trees,
            &mut self.post_dom_trees,
            &mut out_rows,
        );
        self.core_provider = Some(provider);
        for (tid, rows) in out_rows {
            self.extracted_core_all.insert(tid);
            for row in rows {
                self.insert_fact(tid, &row);
            }
        }
    }

    pub fn lookup_discr(
        &mut self,
        table: TableId,
        col: usize,
        query_keys: &[crate::discr_tree::DiscrKey],
    ) -> Vec<u32> {
        if !self.discr_trees.contains_key(&(table, col)) {
            let mut builder = crate::discr_tree::DiscrTreeBuilder::new();
            let empty_vars = HashSet::new();
            if let Some(tbl) = self.tables.get(&table) {
                for r in 0..tbl.row_count {
                    let row = tbl.row(r);
                    if let Some(&vid) = row.get(col) {
                        if let Some(mv) = self.interner.resolve_value(vid).cloned() {
                            let keys = match &mv {
                                MetaValue::ExprAst(src) | MetaValue::TypeExpr(src) | MetaValue::String(src) => {
                                    let wrapped = format!("__pat = {src}");
                                    let keys_opt = crate::lexer::lex(&wrapped)
                                        .and_then(|t| crate::layout::layout(t))
                                        .ok()
                                        .and_then(|toks| {
                                            crate::parser::parse_module(&toks, &crate::parser::FixityTable::new()).ok()
                                        })
                                        .and_then(|parsed| {
                                            parsed.module.decls.into_iter().find_map(|d| match d {
                                                crate::ast::Decl::Equation { eq, .. } => Some(
                                                    crate::discr_tree::flatten_ast_term(
                                                        &eq.body,
                                                        &empty_vars,
                                                        &mut self.interner,
                                                    ),
                                                ),
                                                _ => None,
                                            })
                                        });
                                    keys_opt.unwrap_or_else(|| vec![crate::discr_tree::DiscrKey::Star])
                                }
                                MetaValue::Symbol(s) => {
                                    let sid = self.interner.intern_symbol(s);
                                    vec![crate::discr_tree::DiscrKey::Const(sid, 0)]
                                }
                                _ => vec![crate::discr_tree::DiscrKey::Star],
                            };
                            builder.insert(&keys, r as u32);
                        }
                    }
                }
            }
            self.discr_trees.insert((table, col), builder.freeze());
        }
        self.discr_trees
            .get(&(table, col))
            .map(|dt| dt.query(query_keys))
            .unwrap_or_default()
    }

    pub fn try_insert_fact(&mut self, table: TableId, row: &[MetaValue]) -> Result<u32, EvalError> {
        let canon = self.canonicalize_row(table, row);
        let words: Vec<u32> = canon
            .iter()
            .map(|v| self.interner.intern_value(v))
            .collect();
        self.validate_user_row_constraints(table, &canon, &words)?;
        self.check_foreign_keys_for_row(table, &words)?;
        let tbl = self
            .tables
            .entry(table)
            .or_insert_with(|| FlatTable::new(table, words.len()));
        let (rid, inserted) = tbl.insert_row(&words);
        if inserted {
            self.record_user_key_row(table, &canon, &words);
            self.invalidate_table_indices(table);
        }
        Ok(rid)
    }

    pub fn try_insert_fact_deferred_fk(
        &mut self,
        table: TableId,
        row: &[MetaValue],
    ) -> Result<u32, EvalError> {
        let canon = self.canonicalize_row(table, row);
        let words: Vec<u32> = canon
            .iter()
            .map(|v| self.interner.intern_value(v))
            .collect();
        self.validate_user_row_constraints(table, &canon, &words)?;
        let tbl = self
            .tables
            .entry(table)
            .or_insert_with(|| FlatTable::new(table, words.len()));
        let (rid, inserted) = tbl.insert_row(&words);
        if inserted {
            self.record_user_key_row(table, &canon, &words);
            self.invalidate_table_indices(table);
        }
        Ok(rid)
    }

    pub fn insert_fact_by_name(&mut self, table_name: &str, row: &[MetaValue]) -> Option<u32> {
        let schema = self.registry.get_by_name(table_name)?;
        Some(self.insert_fact(schema.id, row))
    }

    pub fn join_lattice_fact(
        &mut self,
        table: TableId,
        keys: &[MetaValue],
        val: &MetaValue,
        _span: Span,
    ) -> Result<(), EvalError> {
        let Some(schema) = self.registry.get_by_id(table) else {
            return Ok(());
        };
        let Some(lspec) = schema.lattice.clone() else {
            return Ok(());
        };
        let key_words: Vec<u32> = keys.iter().map(|v| self.interner.intern_value(v)).collect();
        let store = self
            .lattices
            .entry(table)
            .or_insert_with(|| LatticeStore::new(table, key_words.len(), lspec.clone()));
        let (_kid, _, joined) = store.join_cell(&mut self.interner, &key_words, val);
        if lspec.check_conflicts {
            if let Some((l, r)) = find_nested_conflict(&joined) {
                return Err(EvalError::ConstConflict {
                    code: "E-META-CONFLICT",
                    lattice: schema.canonical_name.clone(),
                    key: keys.to_vec(),
                    val_left: l,
                    val_right: r,
                    trace_left: None,
                    trace_right: None,
                });
            }
        }
        Ok(())
    }

    pub fn decode_row(&self, table: TableId, row_id: usize) -> Vec<MetaValue> {
        let Some(tbl) = self.tables.get(&table) else {
            return Vec::new();
        };
        tbl.row(row_id)
            .iter()
            .map(|&w| {
                self.interner
                    .resolve_value(w)
                    .cloned()
                    .unwrap_or(MetaValue::Unit)
            })
            .collect()
    }

    pub fn table_rows_decoded(&self, table: TableId) -> Vec<Vec<MetaValue>> {
        let Some(tbl) = self.tables.get(&table) else {
            return Vec::new();
        };
        (0..tbl.row_count)
            .map(|r| self.decode_row(table, r))
            .collect()
    }

    /// Snapshot converged table or lattice into a provenance-free, canonically sorted `CanonicalRows`.
    pub fn snapshot_canonical(&self, table: TableId, scope: MetaScope) -> CanonicalRows {
        let Some(schema) = self.registry.get_by_id(table) else {
            return CanonicalRows::empty(table, scope, false, 0);
        };
        if let Some(lat) = self.lattices.get(&table) {
            let mut rows = Vec::with_capacity(lat.key_count());
            for kid in 0..lat.key_count() {
                let mut full: Vec<MetaValue> = lat
                    .keys_table
                    .row(kid)
                    .iter()
                    .map(|&w| {
                        self.interner
                            .resolve_value(w)
                            .cloned()
                            .unwrap_or(MetaValue::Unit)
                    })
                    .collect();
                full.push(lat.get_by_key_id(&self.interner, kid));
                rows.push(full);
            }
            CanonicalRows::from_meta_rows(table, scope, true, schema.columns.len() as u16, rows)
        } else {
            let rows = self.table_rows_decoded(table);
            CanonicalRows::from_meta_rows(table, scope, false, schema.columns.len() as u16, rows)
        }
    }

    /// How many rows `plan` produces against the converged rows.
    ///
    /// The editor's rule-step hover asks this of each `do` statement's
    /// prefix plan; the count is the number of environments the prefix
    /// binds, which is what the statement would emit before its own
    /// `insert`/`guard`. A plan that cannot be evaluated here reports
    /// `None` rather than a guessed number.
    pub fn plan_row_count(
        &mut self,
        plan: &RelPlan,
        evaluator: &mut dyn MetaFnEvaluator,
    ) -> Option<usize> {
        self.eval_subquery_rows(plan, &HashMap::new(), None, evaluator)
            .ok()
            .map(|rows| rows.len())
    }

    /// The first `limit` rows `plan` produces, as decoded values, in the
    /// order the plan yields them.
    pub fn plan_sample_rows(
        &mut self,
        plan: &RelPlan,
        limit: usize,
        evaluator: &mut dyn MetaFnEvaluator,
    ) -> Vec<Vec<MetaValue>> {
        let Ok(rows) = self.eval_subquery_rows(plan, &HashMap::new(), None, evaluator) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (_, env) in rows.into_iter().take(limit) {
            let mut vals: Vec<(u32, MetaValue)> = env
                .iter()
                .map(|(v, b)| (v.0, self.bindval_to_meta(b)))
                .collect();
            vals.sort_by_key(|(v, _)| *v);
            out.push(vals.into_iter().map(|(_, v)| v).collect());
        }
        out
    }

    /// Evaluate a standalone read-only query plan (`cinch meta query`) against
    /// the converged rows, returning one row of cells per result.
    ///
    /// `projection` is the binding the planner marked as the query's result
    /// (`yield`/`pure`); without one, the widest-scoped binding is the result.
    /// A tuple or record result becomes one cell per element or field, so a
    /// query reads back as a table rather than one nested value per row.
    /// Nothing is ever inserted: writes are the caller's to reject.
    pub fn query_rows(
        &mut self,
        plan: &RelPlan,
        projection: Option<VarId>,
        evaluator: &mut dyn MetaFnEvaluator,
    ) -> Result<Vec<Vec<MetaValue>>, EvalError> {
        let rows = self.eval_subquery_rows(plan, &HashMap::new(), None, evaluator)?;
        Ok(rows
            .into_iter()
            .map(|(_, env)| {
                let picked = projection
                    .and_then(|v| env.get(&v))
                    .or_else(|| env.iter().max_by_key(|(v, _)| v.0).map(|(_, b)| b));
                match picked {
                    Some(bv) => self.query_row_cells(&self.bindval_to_meta(bv)),
                    None => Vec::new(),
                }
            })
            .collect())
    }

    /// Flatten one query result value into cells: a tuple yields its elements,
    /// a record its field values in declaration order, anything else one cell.
    fn query_row_cells(&self, value: &MetaValue) -> Vec<MetaValue> {
        match value {
            MetaValue::Tuple(xs) | MetaValue::List(xs) | MetaValue::Set(xs) => xs.clone(),
            MetaValue::Record { fields } => fields.iter().map(|(_, v)| v.clone()).collect(),
            other => vec![other.clone()],
        }
    }

    /// Build demand-driven `DenseCsrIndex` entries strictly for `demand`. Unread columns stay 0 bytes!
    pub fn build_demanded_indices(&mut self, demand: &IndexDemand) {
        for spec in &demand.specs {
            let Some(schema) = self.registry.get_by_id(spec.table) else {
                continue;
            };
            let Some(tbl) = self.tables.get(&spec.table) else {
                continue;
            };
            if spec.cols.len() == 1 && spec.cols[0].0.len() == 1 {
                if let Some(ci) = schema.col_index(&spec.cols[0].0[0]) {
                    self.csr_indices
                        .entry((spec.table, ci))
                        .or_insert_with(|| DenseCsrIndex::build(tbl, ci));
                }
            } else {
                let mut col_idxs = Vec::new();
                for fp in &spec.cols {
                    if let Some(ci) = fp.0.first().and_then(|c| schema.col_index(c)) {
                        col_idxs.push(ci);
                    }
                }
                if !col_idxs.is_empty() {
                    self.intrusive_indices
                        .entry((spec.table, col_idxs.clone()))
                        .or_insert_with(|| IntrusiveHashIndex::build_from(tbl, col_idxs));
                }
            }
        }
    }

    pub fn csr_memory_bytes(&self, table: TableId, col: usize) -> usize {
        self.csr_indices
            .get(&(table, col))
            .map(DenseCsrIndex::allocated_bytes)
            .unwrap_or(0)
    }

    /// Evaluate all strata in topological order, enforcing limits and post-stratum `Const` conflicts.
    pub fn eval_program(
        &mut self,
        strata: &[Stratum],
        rules: &[CompiledRulePlan],
        materialized_subs: &[MaterializedSubquery],
        demand: &IndexDemand,
        evaluator: &mut dyn MetaFnEvaluator,
    ) -> Result<(), EvalError> {
        self.materialized.clear();
        self.materialized_envs.clear();
        self.materialized_plans.clear();
        for sub in materialized_subs {
            self.materialized_plans.insert(sub.mat_id, sub.plan.clone());
        }

        self.build_demanded_indices(demand);

        let rule_map: HashMap<RuleId, &CompiledRulePlan> =
            rules.iter().map(|r| (r.id, r)).collect();

        for stratum in strata {
            self.eval_stratum(stratum, &rule_map, demand, evaluator)?;
        }

        // Ensure any materialized subplans not yet evaluated (e.g. unused) are populated.
        for sub in materialized_subs {
            if !self.materialized_envs.contains_key(&sub.mat_id) {
                self.materialize_subplan_now(sub.mat_id, &sub.plan.clone(), evaluator)?;
            }
        }

        self.check_foreign_keys_post_program()?;
        Ok(())
    }

    #[crate::grows_stack]
    fn materialize_subplan_now(
        &mut self,
        mat_id: u32,
        plan: &RelPlan,
        evaluator: &mut dyn MetaFnEvaluator,
    ) -> Result<(), EvalError> {
        let rows = self.eval_subquery_rows_with_env_out(
            plan,
            &HashMap::new(),
            None,
            evaluator,
            None,
            None,
        )?;
        let packed: Vec<MetaValue> = rows
            .iter()
            .map(|(_, env)| {
                if env.len() == 1 {
                    self.bindval_to_meta(env.values().next().unwrap())
                } else {
                    let mut pairs: Vec<(String, MetaValue)> = env
                        .iter()
                        .map(|(vid, bv)| (format!("v{}", vid.0), self.bindval_to_meta(bv)))
                        .collect();
                    pairs.sort_by(|a, b| a.0.cmp(&b.0));
                    MetaValue::Record { fields: pairs }
                }
            })
            .collect();
        self.materialized.insert(mat_id, packed);
        self.materialized_envs.insert(mat_id, rows);
        Ok(())
    }

    /// Evaluate a single stratum using semi-naive delta iteration if `stratum.is_recursive`,
    /// or single-pass evaluation otherwise. Drops delta buffers at exit and checks `Const` conflicts.
    pub fn eval_stratum(
        &mut self,
        stratum: &Stratum,
        rules: &HashMap<RuleId, &CompiledRulePlan>,
        demand: &IndexDemand,
        evaluator: &mut dyn MetaFnEvaluator,
    ) -> Result<(), EvalError> {
        for &rid in &stratum.rules {
            if let Some(r) = rules.get(&rid) {
                self.provenance
                    .register_rule(rid.0, r.name.clone(), stratum.id.0);
            }
        }

        // Compute effective convergence limits for this stratum (rule overrides allowed)
        let mut max_iter = self.limits.max_iterations;
        let mut max_rows = self.limits.max_rows_per_table;
        for &rid in &stratum.rules {
            if let Some(r) = rules.get(&rid) {
                if let Some(mi) = r.annotations.max_iterations {
                    max_iter = mi;
                }
                if let Some(mr) = r.annotations.max_rows {
                    max_rows = mr;
                }
            }
        }

        let scc_tables: HashSet<TableId> = stratum.tables.iter().copied().collect();

        let mut stratum_us: u64 = 0;
        let t_start = std::time::Instant::now();
        let mut iters_run: u32 = 1;
        let mut emitted_by_rule: HashMap<RuleId, usize> = HashMap::new();
        if !stratum.is_recursive {
            let mut combined = PendingOutputs::default();
            for &rid in &stratum.rules {
                let Some(rule) = rules.get(&rid) else {
                    continue;
                };
                let before = combined.table_rows.len() + combined.lattice_writes.len();
                self.eval_rule_into(rule, &HashMap::new(), None, evaluator, &mut combined)?;
                let after = combined.table_rows.len() + combined.lattice_writes.len();
                *emitted_by_rule.entry(rid).or_insert(0) += after.saturating_sub(before);
            }
            let next_deltas =
                self.commit_outputs(stratum.id, 1, combined, rules, max_rows)?;
            self.refresh_indices_for_deltas(&next_deltas);
            self.build_demanded_indices(demand);
            self.active_deltas_count = 0;
            stratum_us = t_start.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
            self.record_rule_stats(stratum.id.0, iters_run, stratum_us, &stratum.rules, &emitted_by_rule, rules);
            return self.check_stratum_const_conflicts(stratum);
        }

        // Recursive SCC: seed deltas from any pre-populated facts in SCC tables or lattices.
        let mut deltas: HashMap<TableId, FlatTable> = HashMap::new();
        for &tid in &stratum.tables {
            if let Some(tbl) = self.tables.get(&tid) {
                deltas.insert(tid, tbl.clone());
            } else if let Some(lat) = self.lattices.get(&tid) {
                if lat.key_count() > 0 {
                    deltas.insert(tid, lat.keys_table.clone());
                }
            }
        }
        self.active_deltas_count = deltas.len();

        let mut iter = 0u32;
        loop {
            iter += 1;
            if iter > max_iter {
                let first_tbl = stratum
                    .tables
                    .first()
                    .copied()
                    .unwrap_or(TableId(0));
                let tbl_name = self
                    .registry
                    .get_by_id(first_tbl)
                    .map(|s| s.canonical_name.clone())
                    .unwrap_or_default();
                let rule_name = stratum
                    .rules
                    .first()
                    .and_then(|rid| rules.get(rid))
                    .map(|r| r.name.clone())
                    .unwrap_or_default();
                let tbl_opt = self.tables.get(&first_tbl);
                let row_count = tbl_opt.map_or(0, |t| t.row_count);
                let mut last_rows = Vec::new();
                if let Some(tbl) = tbl_opt {
                    let start = tbl.row_count.saturating_sub(3);
                    for r in start..tbl.row_count {
                        last_rows.push(tbl.row(r).to_vec());
                    }
                }
                deltas.clear();
                self.active_deltas_count = 0;
                return Err(EvalError::NonConvergent {
                    code: "E-META-NONCONVERGENT",
                    stratum: stratum.id,
                    rule: rule_name,
                    table: tbl_name,
                    iterations: iter,
                    row_count,
                    last_rows,
                });
            }

            let mut iter_outputs = PendingOutputs::default();
            for &rid in &stratum.rules {
                let Some(rule) = rules.get(&rid) else {
                    continue;
                };
                // Semi-naive delta substitution across SCC-scanned tables:
                // If rule scans tables in `scc_tables`, evaluate once per non-empty `delta[S_j]`
                // (or once on iter == 1 if rule reads only non-SCC tables/lattices).
                let scanned = collect_scanned_tables_with_mats(&rule.plan, &self.materialized_plans);
                let scc_scanned: Vec<TableId> = scanned
                    .into_iter()
                    .filter(|t| scc_tables.contains(t))
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();

                let before = iter_outputs.table_rows.len() + iter_outputs.lattice_writes.len();
                if scc_scanned.is_empty() {
                    self.eval_rule_into(rule, &deltas, None, evaluator, &mut iter_outputs)?;
                } else {
                    for delta_tid in scc_scanned {
                        let non_empty = deltas
                            .get(&delta_tid)
                            .is_some_and(|d| !d.is_empty());
                        if !non_empty {
                            continue;
                        }
                        self.eval_rule_with_delta(
                            rule,
                            &deltas,
                            delta_tid,
                            evaluator,
                            &mut iter_outputs,
                        )?;
                    }
                }
                let after = iter_outputs.table_rows.len() + iter_outputs.lattice_writes.len();
                *emitted_by_rule.entry(rid).or_insert(0) += after.saturating_sub(before);
            }
            iters_run = iter;

            let next_deltas =
                self.commit_outputs(stratum.id, iter as u16, iter_outputs, rules, max_rows)?;
            // Refresh CSR and intrusive hash indices for updated SCC tables so next iteration
            // probes see updated `Total` rows, and materialize demanded indices for any
            // table that was empty at stratum entry and populated on this iteration.
            self.refresh_indices_for_deltas(&next_deltas);
            if next_deltas.values().all(FlatTable::is_empty) {
                break;
            }
            self.build_demanded_indices(demand);
            deltas = next_deltas;
            self.active_deltas_count = deltas.len();
        }

        // Explicitly drop delta buffers at stratum completion.
        deltas.clear();
        self.active_deltas_count = 0;
        self.build_demanded_indices(demand);
        stratum_us = t_start.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
        self.record_rule_stats(stratum.id.0, iters_run, stratum_us, &stratum.rules, &emitted_by_rule, rules);
        self.check_stratum_const_conflicts(stratum)
    }

    fn record_rule_stats(
        &mut self,
        stratum_id: u32,
        iters: u32,
        elapsed_us: u64,
        rule_ids: &[RuleId],
        emitted_by_rule: &HashMap<RuleId, usize>,
        rules: &HashMap<RuleId, &CompiledRulePlan>,
    ) {
        let Some(stats_tid) = self.registry.id_of("meta/rule-stats") else {
            return;
        };
        let per_rule_us = if rule_ids.is_empty() {
            elapsed_us
        } else {
            elapsed_us / (rule_ids.len() as u64).max(1)
        };
        for &rid in rule_ids {
            let Some(rule) = rules.get(&rid) else {
                continue;
            };
            if rule.writes.iter().any(|(wt, _)| *wt == stats_tid) {
                continue;
            }
            let sym = format!("{}.{}", rule.module, rule.name);
            let emitted = emitted_by_rule.get(&rid).copied().unwrap_or(0) as u128;
            self.insert_fact(
                stats_tid,
                &[
                    MetaValue::Symbol(sym),
                    MetaValue::Nat(stratum_id as u128),
                    MetaValue::Nat(iters as u128),
                    MetaValue::Nat(emitted),
                    MetaValue::Nat(per_rule_us as u128),
                ],
            );
        }
    }

    fn refresh_indices_for_deltas(&mut self, deltas: &HashMap<TableId, FlatTable>) {
        for (&tid, dtbl) in deltas {
            if dtbl.is_empty() {
                continue;
            }
            let Some(tbl) = self.tables.get(&tid) else {
                continue;
            };
            let keys_to_update: Vec<usize> = self
                .csr_indices
                .keys()
                .filter(|(t, _)| *t == tid)
                .map(|(_, c)| *c)
                .collect();
            for c in keys_to_update {
                self.csr_indices.insert((tid, c), DenseCsrIndex::build(tbl, c));
            }
            let intrusive_to_update: Vec<Vec<usize>> = self
                .intrusive_indices
                .keys()
                .filter(|(t, _)| *t == tid)
                .map(|(_, cols)| cols.clone())
                .collect();
            for cols in intrusive_to_update {
                self.intrusive_indices
                    .insert((tid, cols.clone()), IntrusiveHashIndex::build_from(tbl, cols));
            }
        }
    }

    fn check_stratum_const_conflicts(&self, stratum: &Stratum) -> Result<(), EvalError> {
        for &tid in &stratum.tables {
            let Some(lat) = self.lattices.get(&tid) else {
                continue;
            };
            if !lat.spec.check_conflicts {
                continue;
            }
            let schema_name = self
                .registry
                .get_by_id(tid)
                .map(|s| s.canonical_name.clone())
                .unwrap_or_else(|| format!("table#{}", tid.0));
            // Scan keys in canonical sorted order for determinism.
            let mut key_rows: Vec<(Vec<MetaValue>, u32)> = (0..lat.key_count())
                .map(|kid| {
                    let key_vals: Vec<MetaValue> = lat
                        .keys_table
                        .row(kid)
                        .iter()
                        .map(|&w| {
                            self.interner
                                .resolve_value(w)
                                .cloned()
                                .unwrap_or(MetaValue::Unit)
                        })
                        .collect();
                    (key_vals, kid as u32)
                })
                .collect();
            key_rows.sort_by(|(a, _), (b, _)| crate::meta_tables::cmp_meta_slice(a, b));

            for (key_vals, kid) in key_rows {
                let cell = lat.get_by_key_id(&self.interner, kid as usize);
                if let Some((l, r)) = find_nested_conflict(&cell) {
                    let (trace_left, trace_right) = match self.provenance.conflict_entries.get(&(tid, kid)) {
                        Some((el, er)) => (
                            Some(self.provenance.resolve_entry(*el)),
                            Some(self.provenance.resolve_entry(*er)),
                        ),
                        None => (
                            self.provenance
                                .lattice_entries
                                .get(&(tid, kid))
                                .map(|e| self.provenance.resolve_entry(*e)),
                            None,
                        ),
                    };
                    return Err(EvalError::ConstConflict {
                        code: "E-META-CONFLICT",
                        lattice: schema_name,
                        key: key_vals,
                        val_left: l,
                        val_right: r,
                        trace_left,
                        trace_right,
                    });
                }
            }
        }
        Ok(())
    }

    fn eval_rule_with_delta(
        &mut self,
        rule: &CompiledRulePlan,
        deltas: &HashMap<TableId, FlatTable>,
        delta_tid: TableId,
        evaluator: &mut dyn MetaFnEvaluator,
        out: &mut PendingOutputs,
    ) -> Result<(), EvalError> {
        let delta_len = deltas.get(&delta_tid).map_or(0, |d| d.row_count);
        // Check if we can use the parallel semi-naive delta chunk path on non-WASI
        #[cfg(not(target_os = "wasi"))]
        if delta_len >= PAR_DELTA_THRESHOLD && can_run_parallel_plan(&rule.plan) {
            use rayon::prelude::*;
            let delta_tbl = deltas.get(&delta_tid).unwrap();
            let chunk_size = (delta_len / rayon::current_num_threads().max(1)).max(64);
            let ranges: Vec<(usize, usize)> = (0..delta_len)
                .step_by(chunk_size)
                .map(|s| (s, (s + chunk_size).min(delta_len)))
                .collect();
            let tables_ref = &self.tables;
            let lattices_ref = &self.lattices;
            let csr_ref = &self.csr_indices;
            let interner_ref = &self.interner;
            let registry_ref = self.registry;
            let materialized_ref = &self.materialized;

            let partials: Result<Vec<PendingOutputs>, EvalError> = ranges
                .into_par_iter()
                .map(|(lo, hi)| {
                    let mut local = PendingOutputs::default();
                    let ctx = ReadOnlyEvalCtx {
                        registry: registry_ref,
                        interner: interner_ref,
                        tables: tables_ref,
                        lattices: lattices_ref,
                        csr_indices: csr_ref,
                        deltas,
                        delta_tid: Some(delta_tid),
                        delta_slice: Some((lo, hi)),
                        materialized: materialized_ref,
                    };
                    let _ = delta_tbl;
                    ctx.eval_rule_readonly(rule, &mut local)?;
                    Ok(local)
                })
                .collect();

            for part in partials? {
                out.table_rows.extend(part.table_rows);
                out.lattice_writes.extend(part.lattice_writes);
            }
            return Ok(());
        }

        let _ = delta_len;
        // Fast path: register bytecode VM when eligible & delta is full-table/CSR
        if let Some(bp) = try_compile_bytecode(&rule.plan, self.registry, &mut self.interner, Some(delta_tid)) {
            for op in &bp.ops {
                if let MetaOp::CsrProbeStart { table, col, .. } = op {
                    let c = *col as usize;
                    if !self.csr_indices.contains_key(&(*table, c)) {
                        if let Some(tbl) = self.tables.get(table) {
                            self.csr_indices.insert((*table, c), DenseCsrIndex::build(tbl, c));
                        }
                    }
                }
            }
            let mut raw_emitted = Vec::new();
            run_bytecode_program(&bp, &self.tables, deltas, &self.csr_indices, &mut raw_emitted);
            for (tid, words, deps) in raw_emitted {
                let vals: Vec<MetaValue> = words
                    .into_iter()
                    .map(|w| {
                        self.interner
                            .resolve_value(w)
                            .cloned()
                            .unwrap_or(MetaValue::Unit)
                    })
                    .collect();
                out.table_rows.push((tid, vals, rule.id, deps));
            }
            return Ok(());
        }

        self.eval_rule_into(rule, deltas, Some(delta_tid), evaluator, out)
    }

    fn eval_rule_into(
        &mut self,
        rule: &CompiledRulePlan,
        deltas: &HashMap<TableId, FlatTable>,
        delta_tid: Option<TableId>,
        evaluator: &mut dyn MetaFnEvaluator,
        out: &mut PendingOutputs,
    ) -> Result<(), EvalError> {
        let saved_mod = std::mem::replace(&mut self.current_rule_module, rule.module.clone());
        let saved_span = std::mem::replace(&mut self.current_rule_span, rule.span);
        let res = self.eval_subquery_rows_with_env_out(
            &rule.plan,
            deltas,
            delta_tid,
            evaluator,
            None,
            Some((rule.id, out)),
        );
        self.current_rule_module = saved_mod;
        self.current_rule_span = saved_span;
        res.map(|_| ())
    }

    fn commit_outputs(
        &mut self,
        stratum_id: StratumId,
        iter: u16,
        mut pending: PendingOutputs,
        rules: &HashMap<RuleId, &CompiledRulePlan>,
        max_rows: usize,
    ) -> Result<HashMap<TableId, FlatTable>, EvalError> {
        let mut next_deltas: HashMap<TableId, FlatTable> = HashMap::new();

        // Canonical sort before insertion ensures bit-identical first-derivation provenance
        // and deterministic row ordering regardless of rayon chunk completion order.
        pending.table_rows.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| crate::meta_tables::cmp_meta_slice(&a.1, &b.1))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.3.cmp(&b.3))
        });

        for (tid, raw_row_vals, rid, deps) in pending.table_rows {
            let row_vals = self.canonicalize_row(tid, &raw_row_vals);
            let words: Vec<u32> = row_vals
                .iter()
                .map(|v| self.interner.intern_value(v))
                .collect();
            self.validate_user_row_constraints(tid, &row_vals, &words)?;
            let tbl = self
                .tables
                .entry(tid)
                .or_insert_with(|| FlatTable::new(tid, words.len()));
            if tbl.lookup_row_id(&words).is_some() {
                continue;
            }
            if tbl.row_count + 1 > max_rows {
                let mut last_rows = Vec::new();
                let start = tbl.row_count.saturating_sub(2);
                for r in start..tbl.row_count {
                    last_rows.push(tbl.row(r).to_vec());
                }
                last_rows.push(words);
                let tbl_name = self
                    .registry
                    .get_by_id(tid)
                    .map(|s| s.canonical_name.clone())
                    .unwrap_or_default();
                let rule_name = rules
                    .get(&rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_default();
                return Err(EvalError::NonConvergent {
                    code: "E-META-NONCONVERGENT",
                    stratum: stratum_id,
                    rule: rule_name,
                    table: tbl_name,
                    iterations: iter as u32,
                    row_count: tbl.row_count + 1,
                    last_rows,
                });
            }
            let (row_id, inserted) = tbl.insert_row(&words);
            if inserted {
                self.record_user_key_row(tid, &row_vals, &words);
                self.provenance.record_row(tid, row_id, rid.0, iter, &deps);
                let dtbl = next_deltas
                    .entry(tid)
                    .or_insert_with(|| FlatTable::new(tid, words.len()));
                let _ = dtbl.insert_row(&words);
            }
        }

        // Canonical sort for lattice writes
        pending.lattice_writes.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| crate::meta_tables::cmp_meta_slice(&a.1, &b.1))
                .then_with(|| a.2.meta_compare(&b.2))
                .then_with(|| a.3.cmp(&b.3))
        });

        for (tid, key_vals, val, rid, deps) in pending.lattice_writes {
            let key_words: Vec<u32> = key_vals
                .iter()
                .map(|v| self.interner.intern_value(v))
                .collect();
            let entry = self.provenance.make_entry(rid.0, iter, &deps);
            let Some(lat) = self.lattices.get_mut(&tid) else {
                continue;
            };
            let prev_val = lat.lookup_val(&self.interner, &key_words);
            let (kid, changed, merged) = lat.join_cell(&mut self.interner, &key_words, &val);
            if find_nested_conflict(&merged).is_some() {
                if let Some(prev_entry) = self.provenance.lattice_entries.get(&(tid, kid)).copied() {
                    self.provenance.record_conflict(tid, kid, prev_entry, entry);
                } else {
                    self.provenance.record_conflict(tid, kid, entry, entry);
                }
            }
            let _ = prev_val;
            if changed {
                self.provenance.record_lattice_cell(tid, kid, entry);
                let dtbl = next_deltas
                    .entry(tid)
                    .or_insert_with(|| FlatTable::new(tid, key_words.len()));
                let _ = dtbl.insert_row(&key_words);
            }
        }

        Ok(next_deltas)
    }

    fn unpack_row_for_table(&self, table: TableId, val: MetaValue) -> Vec<MetaValue> {
        let Some(schema) = self.registry.get_by_id(table) else {
            return vec![val];
        };
        let raw = match val {
            MetaValue::Record { fields } => schema
                .columns
                .iter()
                .map(|c| {
                    fields
                        .iter()
                        .find(|(n, _)| n == &c.name)
                        .map(|(_, v)| v.clone())
                        .unwrap_or(MetaValue::Unit)
                })
                .collect(),
            MetaValue::Tuple(xs) if xs.len() == schema.columns.len() => xs,
            other => {
                if schema.columns.len() == 1 {
                    vec![other]
                } else {
                    let mut out = vec![other];
                    out.resize(schema.columns.len(), MetaValue::Unit);
                    out
                }
            }
        };
        crate::meta_tables::canonicalize_row_for_schema(schema, &raw)
    }

    fn unpack_key_for_lattice(&self, table: TableId, val: MetaValue) -> Vec<MetaValue> {
        let key_arity = self
            .lattices
            .get(&table)
            .map(|l| l.keys_table.arity)
            .unwrap_or(1);
        match val {
            MetaValue::Tuple(xs) if xs.len() == key_arity => xs,
            other => {
                if key_arity == 1 {
                    vec![other]
                } else {
                    let mut out = vec![other];
                    out.resize(key_arity, MetaValue::Unit);
                    out
                }
            }
        }
    }

    #[crate::grows_stack]
    fn eval_subquery_rows(
        &mut self,
        plan: &RelPlan,
        deltas: &HashMap<TableId, FlatTable>,
        delta_tid: Option<TableId>,
        evaluator: &mut dyn MetaFnEvaluator,
    ) -> Result<Vec<(Vec<FactRef>, HashMap<VarId, BindVal>)>, EvalError> {
        self.eval_subquery_rows_with_env_out(plan, deltas, delta_tid, evaluator, None, None)
    }

    #[crate::grows_stack]
    fn eval_subquery_rows_with_env(
        &mut self,
        plan: &RelPlan,
        deltas: &HashMap<TableId, FlatTable>,
        delta_tid: Option<TableId>,
        evaluator: &mut dyn MetaFnEvaluator,
        seed_env: Option<&HashMap<VarId, BindVal>>,
    ) -> Result<Vec<(Vec<FactRef>, HashMap<VarId, BindVal>)>, EvalError> {
        self.eval_subquery_rows_with_env_out(plan, deltas, delta_tid, evaluator, seed_env, None)
    }

    fn snapshot_lattice_rows(
        &mut self,
        table: TableId,
        delta_tbl: Option<&FlatTable>,
    ) -> Vec<(u32, Vec<u32>)> {
        if let Some(dtbl) = delta_tbl {
            let mut rows = Vec::with_capacity(dtbl.row_count);
            for r in 0..dtbl.row_count {
                let key_words = dtbl.row(r).to_vec();
                let val = self
                    .lattices
                    .get(&table)
                    .map(|l| l.lookup_val(&self.interner, &key_words))
                    .unwrap_or(MetaValue::Bottom);
                if matches!(val, MetaValue::Bottom) {
                    continue;
                }
                let vw = self.interner.intern_value(&val);
                let mut full = key_words;
                full.push(vw);
                rows.push((r as u32, full));
            }
            return rows;
        }
        let key_count = self.lattices.get(&table).map_or(0, |l| l.key_count());
        let mut rows = Vec::with_capacity(key_count);
        for kid in 0..key_count {
            let (key_words, val) = match self.lattices.get(&table) {
                Some(lat) => (
                    lat.keys_table.row(kid).to_vec(),
                    lat.get_by_key_id(&self.interner, kid),
                ),
                None => continue,
            };
            if matches!(val, MetaValue::Bottom) {
                continue;
            }
            let vw = self.interner.intern_value(&val);
            let mut full = key_words;
            full.push(vw);
            rows.push((kid as u32, full));
        }
        rows
    }

    fn eval_virtual_dom_rows(
        &mut self,
        table: TableId,
        is_post: bool,
        fn_sym_opt: Option<&str>,
        dom_blk_opt: Option<u32>,
        blk_opt: Option<u32>,
    ) -> Vec<(u32, Vec<u32>)> {
        if let Some(fn_sym) = fn_sym_opt {
            self.ensure_core_table_for_fn(fn_sym, table);
        } else {
            self.ensure_core_table_all(table);
        }
        let target_fn_ids: Vec<(u32, String)> = if let Some(fn_sym) = fn_sym_opt {
            let mut v = Vec::new();
            let id = self.interner.intern_symbol(fn_sym);
            v.push((id, fn_sym.to_string()));
            if let Some((m, n)) = fn_sym.rsplit_once('/') {
                let dotted = format!("{m}.{n}");
                let did = self.interner.intern_symbol(&dotted);
                if did != id {
                    v.push((did, dotted));
                }
            }
            v
        } else {
            let keys: Vec<u32> = if is_post {
                self.post_dom_trees.keys().copied().collect()
            } else {
                self.dom_trees.keys().copied().collect()
            };
            keys.into_iter()
                .filter_map(|id| self.interner.resolve_symbol(id).map(|s| (id, s.to_string())))
                .collect()
        };

        let mut pairs: Vec<(String, u32, u32)> = Vec::new();
        for (fid, fname) in target_fn_ids {
            let tree_opt = if is_post {
                self.post_dom_trees.get(&fid)
            } else {
                self.dom_trees.get(&fid)
            };
            let Some(dt) = tree_opt else { continue };
            match (dom_blk_opt, blk_opt) {
                (Some(d), Some(b)) => {
                    if dt.dominates(d, b) {
                        pairs.push((fname, d, b));
                    }
                }
                (Some(d), None) => {
                    for b in dt.dominated_subtree(d) {
                        pairs.push((fname.clone(), d, b));
                    }
                }
                (None, Some(b)) => {
                    for d in dt.dominators_of(b) {
                        pairs.push((fname.clone(), d, b));
                    }
                }
                (None, None) => {
                    for &d in &dt.dfs_order {
                        if (d as usize) < dt.visible_blocks {
                            for b in dt.dominated_subtree(d) {
                                pairs.push((fname.clone(), d, b));
                            }
                        }
                    }
                }
            }
        }
        pairs
            .into_iter()
            .enumerate()
            .map(|(i, (fname, d, b))| {
                let w0 = self.interner.intern_value(&MetaValue::Symbol(fname));
                let w1 = self.interner.intern_value(&MetaValue::CoreBlockId(d));
                let w2 = self.interner.intern_value(&MetaValue::CoreBlockId(b));
                (i as u32, vec![w0, w1, w2])
            })
            .collect()
    }

    #[crate::grows_stack]
    fn eval_subquery_rows_with_env_out(
        &mut self,
        plan: &RelPlan,
        deltas: &HashMap<TableId, FlatTable>,
        delta_tid: Option<TableId>,
        evaluator: &mut dyn MetaFnEvaluator,
        seed_env: Option<&HashMap<VarId, BindVal>>,
        mut out_sink: Option<(RuleId, &mut PendingOutputs)>,
    ) -> Result<Vec<(Vec<FactRef>, HashMap<VarId, BindVal>)>, EvalError> {
        match plan {
            RelPlan::Empty => Ok(Vec::new()),
            RelPlan::UnitRow => Ok(vec![(
                Vec::new(),
                seed_env.cloned().unwrap_or_default(),
            )]),
            RelPlan::Scan {
                table,
                delta,
                bind,
                filters,
                ..
            } => {
                let use_delta = *delta || delta_tid == Some(*table);
                let empty_seed = HashMap::new();
                let seed_ref = seed_env.unwrap_or(&empty_seed);
                let mut bound_fn: Option<String> = None;
                let mut bound_dom: Option<u32> = None;
                let mut bound_blk: Option<u32> = None;
                for f in filters {
                    if let MetaExpr::BinOp { op: MetaBinOp::Eq, lhs, rhs } = f {
                        let mut check_side = |field_expr: &MetaExpr, val_expr: &MetaExpr| -> Option<(String, MetaValue)> {
                            if let MetaExpr::FieldProj { base, field } = field_expr {
                                if matches!(base.as_ref(), MetaExpr::Var(v) if v == bind) {
                                    if let Ok(mv) = self.eval_expr(val_expr, seed_ref, deltas, evaluator) {
                                        return Some((field.clone(), mv));
                                    }
                                }
                            }
                            None
                        };
                        if let Some((col_name, mv)) = check_side(lhs, rhs).or_else(|| check_side(rhs, lhs)) {
                            match col_name.as_str() {
                                "fn" => {
                                    if let Some(s) = mv.as_str_like() {
                                        bound_fn = Some(s.to_string());
                                    }
                                }
                                "dom_block" => {
                                    if let MetaValue::CoreBlockId(b) = mv {
                                        bound_dom = Some(b);
                                    } else if let Some(n) = mv.as_u32() {
                                        bound_dom = Some(n);
                                    }
                                }
                                "block" => {
                                    if let MetaValue::CoreBlockId(b) = mv {
                                        bound_blk = Some(b);
                                    } else if let Some(n) = mv.as_u32() {
                                        bound_blk = Some(n);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                let rows: Vec<(u32, Vec<u32>)> = if let Some(is_post) = self.is_virtual_dom_table(*table) {
                    self.eval_virtual_dom_rows(
                        *table,
                        is_post,
                        bound_fn.as_deref(),
                        bound_dom,
                        bound_blk,
                    )
                } else {
                    if let Some(ref fn_s) = bound_fn {
                        self.ensure_core_table_for_fn(fn_s, *table);
                    } else {
                        self.ensure_core_table_all(*table);
                    }
                    if self.tables.get(table).is_none() && self.lattices.contains_key(table) {
                        if use_delta {
                            if let Some(dtbl) = deltas.get(table) {
                                self.snapshot_lattice_rows(*table, Some(dtbl))
                            } else {
                                self.snapshot_lattice_rows(*table, None)
                            }
                        } else {
                            self.snapshot_lattice_rows(*table, None)
                        }
                    } else if let Some(tbl) = if use_delta {
                        deltas.get(table).or_else(|| self.tables.get(table))
                    } else {
                        self.tables.get(table)
                    } {
                        (0..tbl.row_count)
                            .map(|r| (r as u32, tbl.row(r).to_vec()))
                            .collect()
                    } else {
                        return Ok(Vec::new());
                    }
                };
                let mut out = Vec::new();
                for (rid, words) in rows {
                    let mut env = seed_env.cloned().unwrap_or_default();
                    env.insert(
                        *bind,
                        BindVal::Row {
                            table: *table,
                            _row_id: rid,
                            words,
                        },
                    );
                    let mut ok = true;
                    for f in filters {
                        let v = self.eval_expr(f, &env, deltas, evaluator)?;
                        if !matches!(v, MetaValue::Bool(true)) {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        out.push((
                            vec![FactRef {
                                table: *table,
                                row_id: rid,
                                span: Span::new(0, 0),
                            }],
                            env,
                        ));
                    }
                }
                Ok(out)
            }
            RelPlan::LatticeProbe {
                table,
                key_exprs,
                bind,
                ..
            } => {
                let mut key_vals = Vec::with_capacity(key_exprs.len());
                let empty_env = HashMap::new();
                let eval_in = seed_env.unwrap_or(&empty_env);
                for ke in key_exprs {
                    key_vals.push(self.eval_expr(ke, eval_in, deltas, evaluator)?);
                }
                let words: Vec<u32> = key_vals
                    .iter()
                    .map(|v| self.interner.intern_value(v))
                    .collect();
                let val = self
                    .lattices
                    .get(table)
                    .map(|l| l.lookup_val(&self.interner, &words))
                    .unwrap_or(MetaValue::Bottom);
                let mut env = seed_env.cloned().unwrap_or_default();
                env.insert(*bind, BindVal::Val(val));
                Ok(vec![(Vec::new(), env)])
            }
            RelPlan::HashJoin {
                left,
                left_keys,
                right_table,
                right_scope: _,
                right_delta,
                right_keys,
                right_filters,
                bind_right,
            } => {
                let Some(schema) = self.registry.get_by_id(*right_table).cloned() else {
                    return Ok(Vec::new());
                };
                let right_cols: Vec<usize> = right_keys
                    .iter()
                    .filter_map(|fp| fp.0.first().and_then(|c| schema.col_index(c)))
                    .collect();

                // Semi-naive join passes:
                // Pass 1: evaluate `left` under `delta_tid` against `right` (`Total`, unless `*right_delta`).
                // Pass 2 (when `delta_tid == Some(*right_table)` and `!*right_delta`): also evaluate full `left`
                //         against `deltas[right_table]` so self-joins never miss `(Total_L join Delta_R)`.
                let passes: Vec<(Option<TableId>, bool)> =
                    if !*right_delta
                        && delta_tid == Some(*right_table)
                        && deltas.get(right_table).is_some_and(|d| !d.is_empty())
                    {
                        vec![(delta_tid, false), (None, true)]
                    } else {
                        vec![(delta_tid, *right_delta)]
                    };

                let mut out = Vec::new();
                let mut matched_buf = Vec::new();
                for (pass_idx, (left_delta_tid, use_right_delta)) in passes.into_iter().enumerate() {
                    let left_rows = self.eval_subquery_rows_with_env_out(
                        left,
                        deltas,
                        left_delta_tid,
                        evaluator,
                        seed_env,
                        if pass_idx == 0 {
                            out_sink.as_mut().map(|(r, o)| (*r, &mut **o))
                        } else {
                            None
                        },
                    )?;
                    if left_rows.is_empty() {
                        continue;
                    }

                    let is_core_tbl = crate::core_facts::is_core_demand_table(&schema.canonical_name);
                    let fn_col_pos = right_cols.iter().position(|&c| c == 0);
                    if is_core_tbl && fn_col_pos.is_none() {
                        self.ensure_core_table_all(*right_table);
                    }
                    let is_virtual_dom = self.is_virtual_dom_table(*right_table);

                    // Fast CSR / IntrusiveHashIndex probe when reading converged `Total`
                    if is_virtual_dom.is_none() && !is_core_tbl {
                        if !use_right_delta && right_cols.len() == 1 {
                            let col = right_cols[0];
                            if !self.csr_indices.contains_key(&(*right_table, col)) {
                                if let Some(tbl) = self.tables.get(right_table) {
                                    self.csr_indices
                                        .insert((*right_table, col), DenseCsrIndex::build(tbl, col));
                                }
                            }
                        } else if !use_right_delta && !right_cols.is_empty() {
                            if !self
                                .intrusive_indices
                                .contains_key(&(*right_table, right_cols.clone()))
                            {
                                if let Some(tbl) = self.tables.get(right_table) {
                                    self.intrusive_indices.insert(
                                        (*right_table, right_cols.clone()),
                                        IntrusiveHashIndex::build_from(tbl, right_cols.clone()),
                                    );
                                }
                            }
                        }
                    }

                    for (l_deps, l_env) in left_rows {
                        let mut key_vals: Vec<MetaValue> = Vec::with_capacity(left_keys.len());
                        for lk in left_keys {
                            key_vals.push(self.eval_expr(lk, &l_env, deltas, evaluator)?);
                        }
                        if is_core_tbl {
                            if let Some(fpos) = fn_col_pos {
                                if let Some(fn_s) = key_vals.get(fpos).and_then(|v| v.as_str_like()) {
                                    self.ensure_core_table_for_fn(fn_s, *right_table);
                                }
                            }
                        }

                        // Gather candidate `(row_id, words)` honoring virtual DomTree or `rel_meta_eq`.
                        let candidates: Vec<(u32, Vec<u32>)> = if let Some(is_post) = is_virtual_dom {
                            let mut fn_opt: Option<String> = None;
                            let mut dom_opt: Option<u32> = None;
                            let mut blk_opt: Option<u32> = None;
                            for (&rc, kv) in right_cols.iter().zip(key_vals.iter()) {
                                match rc {
                                    0 => fn_opt = kv.as_str_like().map(str::to_string),
                                    1 => dom_opt = match kv {
                                        MetaValue::CoreBlockId(b) => Some(*b),
                                        other => other.as_u32(),
                                    },
                                    2 => blk_opt = match kv {
                                        MetaValue::CoreBlockId(b) => Some(*b),
                                        other => other.as_u32(),
                                    },
                                    _ => {}
                                }
                            }
                            self.eval_virtual_dom_rows(
                                *right_table,
                                is_post,
                                fn_opt.as_deref(),
                                dom_opt,
                                blk_opt,
                            )
                        } else {
                            let mut probe_alts: Vec<Vec<u32>> = Vec::with_capacity(key_vals.len());
                            for (ki, kv) in key_vals.iter().enumerate() {
                                let col_ty = right_cols
                                    .get(ki)
                                    .and_then(|&c| schema.columns.get(c))
                                    .map(|cs| &cs.col_type);
                                probe_alts.push(probe_ids_for_col(&self.interner, kv, col_ty));
                            }
                            if self.tables.get(right_table).is_none()
                                && self.lattices.contains_key(right_table)
                            {
                                let lat_rows = if use_right_delta {
                                    if let Some(dtbl) = deltas.get(right_table) {
                                        self.snapshot_lattice_rows(*right_table, Some(dtbl))
                                    } else {
                                        Vec::new()
                                    }
                                } else {
                                    self.snapshot_lattice_rows(*right_table, None)
                                };
                                if probe_alts.iter().any(Vec::is_empty) {
                                    Vec::new()
                                } else {
                                    lat_rows
                                        .into_iter()
                                        .filter(|(_, row)| {
                                            right_cols
                                                .iter()
                                                .zip(probe_alts.iter())
                                                .all(|(&c, alts)| {
                                                    row.get(c).is_some_and(|w| alts.contains(w))
                                                })
                                        })
                                        .collect()
                                }
                            } else {
                                if !use_right_delta && right_cols.len() == 1 {
                                    let col = right_cols[0];
                                    if !self.csr_indices.contains_key(&(*right_table, col)) {
                                        if let Some(tbl) = self.tables.get(right_table) {
                                            self.csr_indices
                                                .insert((*right_table, col), DenseCsrIndex::build(tbl, col));
                                        }
                                    }
                                }
                                let tbl_opt = if use_right_delta {
                                    deltas.get(right_table).or_else(|| self.tables.get(right_table))
                                } else {
                                    self.tables.get(right_table)
                                };
                                let Some(tbl) = tbl_opt else {
                                    continue;
                                };
                                if probe_alts.iter().any(Vec::is_empty) {
                                    Vec::new()
                                } else if !use_right_delta && right_cols.len() == 1 && probe_alts.len() == 1 {
                                    let mut seen_rids = HashSet::new();
                                    let mut hits = Vec::new();
                                    for &pw in &probe_alts[0] {
                                        if let Some(csr) = self.csr_indices.get(&(*right_table, right_cols[0])) {
                                            for &rid in csr.lookup(pw) {
                                                if seen_rids.insert(rid) {
                                                    hits.push((rid, tbl.row(rid as usize).to_vec()));
                                                }
                                            }
                                        } else {
                                            for r in 0..tbl.row_count {
                                                if tbl.row(r)[right_cols[0]] == pw && seen_rids.insert(r as u32) {
                                                    hits.push((r as u32, tbl.row(r).to_vec()));
                                                }
                                            }
                                        }
                                    }
                                    hits
                                } else if !use_right_delta && !right_cols.is_empty() && probe_alts.iter().all(|a| a.len() == 1) {
                                    let probe_words: Vec<u32> = probe_alts.iter().map(|a| a[0]).collect();
                                    if let Some(idx) = self
                                        .intrusive_indices
                                        .get(&(*right_table, right_cols.clone()))
                                    {
                                        idx.lookup(tbl, &probe_words, &mut matched_buf);
                                        matched_buf
                                            .iter()
                                            .map(|&rid| (rid, tbl.row(rid as usize).to_vec()))
                                            .collect()
                                    } else {
                                        Vec::new()
                                    }
                                } else {
                                    (0..tbl.row_count)
                                        .filter(|&r| {
                                            let row = tbl.row(r);
                                            right_cols
                                                .iter()
                                                .zip(probe_alts.iter())
                                                .all(|(&c, alts)| {
                                                    row.get(c).is_some_and(|w| alts.contains(w))
                                                })
                                        })
                                        .map(|r| (r as u32, tbl.row(r).to_vec()))
                                        .collect()
                                }
                            }
                        };

                        for (rid, rwords) in candidates {
                            let mut env = l_env.clone();
                            env.insert(
                                *bind_right,
                                BindVal::Row {
                                    table: *right_table,
                                    _row_id: rid,
                                    words: rwords,
                                },
                            );
                            let mut ok = true;
                            for f in right_filters {
                                let v = self.eval_expr(f, &env, deltas, evaluator)?;
                                if !matches!(v, MetaValue::Bool(true)) {
                                    ok = false;
                                    break;
                                }
                            }
                            if ok {
                                let mut deps = l_deps.clone();
                                deps.push(FactRef {
                                    table: *right_table,
                                    row_id: rid,
                                    span: Span::new(0, 0),
                                });
                                out.push((deps, env));
                            }
                        }
                    }
                }
                Ok(out)
            }
            RelPlan::CrossJoin { left, right } => {
                let ls = self.eval_subquery_rows_with_env_out(
                    left,
                    deltas,
                    delta_tid,
                    evaluator,
                    seed_env,
                    out_sink.as_mut().map(|(r, o)| (*r, &mut **o)),
                )?;
                if matches!(&**right, RelPlan::ShortestWitness { .. }) {
                    let mut out = Vec::with_capacity(ls.len());
                    for (ld, le) in &ls {
                        let mut merged_seed = seed_env.cloned().unwrap_or_default();
                        merged_seed.extend(le.iter().map(|(k, v)| (*k, v.clone())));
                        let rs = self.eval_subquery_rows_with_env_out(
                            right,
                            deltas,
                            delta_tid,
                            evaluator,
                            Some(&merged_seed),
                            out_sink.as_mut().map(|(r, o)| (*r, &mut **o)),
                        )?;
                        for (rd, re) in rs {
                            let mut env = le.clone();
                            env.extend(re);
                            let mut deps = ld.clone();
                            deps.extend(rd);
                            out.push((deps, env));
                        }
                    }
                    return Ok(out);
                }
                let rs = self.eval_subquery_rows_with_env_out(
                    right,
                    deltas,
                    delta_tid,
                    evaluator,
                    seed_env,
                    out_sink.as_mut().map(|(r, o)| (*r, &mut **o)),
                )?;
                let mut out = Vec::with_capacity(ls.len() * rs.len());
                for (ld, le) in &ls {
                    for (rd, re) in &rs {
                        let mut env = le.clone();
                        env.extend(re.iter().map(|(k, v)| (*k, v.clone())));
                        let mut deps = ld.clone();
                        deps.extend(rd.iter().copied());
                        out.push((deps, env));
                    }
                }
                Ok(out)
            }
            RelPlan::WcojJoin {
                relations,
                join_vars,
            } => {
                for atom in relations {
                    self.ensure_core_table_all(atom.table);
                }
                let delta_indices: Vec<usize> = match delta_tid {
                    Some(dtid) => relations
                        .iter()
                        .enumerate()
                        .filter(|(_, a)| a.table == dtid)
                        .map(|(i, _)| i)
                        .collect(),
                    None => Vec::new(),
                };
                let mut raw_batches = Vec::new();
                if delta_indices.is_empty() {
                    let mut resolved: Vec<(&WcojAtom, &FlatTable)> = Vec::with_capacity(relations.len());
                    let mut all_present = true;
                    for atom in relations {
                        if let Some(tbl) = self.tables.get(&atom.table) {
                            resolved.push((atom, tbl));
                        } else {
                            all_present = false;
                            break;
                        }
                    }
                    if all_present {
                        raw_batches.extend(eval_wcoj_resolved(&resolved, self.registry, join_vars));
                    }
                } else if let Some(dtbl) = delta_tid.and_then(|dt| deltas.get(&dt)) {
                    if !dtbl.is_empty() {
                        for di in delta_indices {
                            let mut resolved: Vec<(&WcojAtom, &FlatTable)> =
                                Vec::with_capacity(relations.len());
                            let mut all_present = true;
                            for (ai, atom) in relations.iter().enumerate() {
                                if ai == di {
                                    resolved.push((atom, dtbl));
                                } else if let Some(tbl) = self.tables.get(&atom.table) {
                                    resolved.push((atom, tbl));
                                } else {
                                    all_present = false;
                                    break;
                                }
                            }
                            if all_present {
                                raw_batches.extend(eval_wcoj_resolved(
                                    &resolved,
                                    self.registry,
                                    join_vars,
                                ));
                            }
                        }
                    }
                }
                let mut out = Vec::with_capacity(raw_batches.len());
                for (bindings, facts, row_words) in raw_batches {
                    let mut env = seed_env.cloned().unwrap_or_default();
                    for (jv, val_id) in bindings {
                        let val = self
                            .interner
                            .resolve_value(val_id)
                            .cloned()
                            .unwrap_or(MetaValue::Nat(val_id as u128));
                        env.insert(jv, BindVal::Val(val));
                    }
                    // Also bind atom record variables so projections on `a.x` work cleanly.
                    for (atom, (fact, words)) in relations.iter().zip(facts.iter().zip(row_words)) {
                        env.insert(
                            atom.bind,
                            BindVal::Row {
                                table: atom.table,
                                _row_id: fact.row_id,
                                words,
                            },
                        );
                    }
                    out.push((facts, env));
                }
                Ok(out)
            }
            RelPlan::Filter { input, pred } => {
                let rows = self.eval_subquery_rows_with_env_out(
                    input,
                    deltas,
                    delta_tid,
                    evaluator,
                    seed_env,
                    out_sink,
                )?;
                let mut out = Vec::new();
                for (deps, env) in rows {
                    let v = self.eval_expr(pred, &env, deltas, evaluator)?;
                    if matches!(v, MetaValue::Bool(true)) {
                        out.push((deps, env));
                    }
                }
                Ok(out)
            }
            RelPlan::Let { input, bind, expr } => {
                let rows = self.eval_subquery_rows_with_env_out(
                    input,
                    deltas,
                    delta_tid,
                    evaluator,
                    seed_env,
                    out_sink,
                )?;
                let mut out = Vec::with_capacity(rows.len());
                for (deps, mut env) in rows {
                    let v = self.eval_expr(expr, &env, deltas, evaluator)?;
                    env.insert(*bind, BindVal::Val(v));
                    out.push((deps, env));
                }
                Ok(out)
            }
            RelPlan::FlatMap { input, expr, bind } => {
                let rows = self.eval_subquery_rows_with_env_out(
                    input,
                    deltas,
                    delta_tid,
                    evaluator,
                    seed_env,
                    out_sink,
                )?;
                let mut out = Vec::new();
                for (deps, env) in rows {
                    let v = self.eval_expr(expr, &env, deltas, evaluator)?;
                    let items = match v {
                        MetaValue::List(xs) | MetaValue::Set(xs) | MetaValue::Tuple(xs) => xs,
                        other => vec![other],
                    };
                    for item in items {
                        let mut next_env = env.clone();
                        next_env.insert(*bind, BindVal::Val(item));
                        out.push((deps.clone(), next_env));
                    }
                }
                Ok(out)
            }
            RelPlan::Reach {
                reflexive,
                edge_plan,
                src_seed,
                dst_seed,
                bind_src,
                bind_dst,
            } => {
                let edges_raw =
                    self.eval_subquery_rows(edge_plan, &HashMap::new(), None, evaluator)?;
                // Extract directed `(src_word, dst_word)` adjacency using first two columns of bound rows/tuples.
                let mut fwd: HashMap<u32, Vec<u32>> = HashMap::new();
                let mut rev: HashMap<u32, Vec<u32>> = HashMap::new();
                let mut all_nodes: BTreeSet<u32> = BTreeSet::new();
                for (_deps, env) in &edges_raw {
                    if let Some((u, v)) = self.extract_edge_pair(env) {
                        fwd.entry(u).or_default().push(v);
                        rev.entry(v).or_default().push(u);
                        all_nodes.insert(u);
                        all_nodes.insert(v);
                    }
                }

                let mut out = Vec::new();
                if let Some(src_e) = src_seed {
                    // Magic-set forward BFS from bound `src_seed`: touches ONLY reachable component!
                    let empty = HashMap::new();
                    let sv = self.eval_expr(src_e, &empty, deltas, evaluator)?;
                    let s_id = self.interner.intern_value(&sv);
                    let mut visited = HashSet::new();
                    let mut q = VecDeque::new();
                    if *reflexive {
                        visited.insert(s_id);
                    }
                    q.push_back(s_id);
                    let mut seen_start = *reflexive;
                    while let Some(cur) = q.pop_front() {
                        if let Some(nbrs) = fwd.get(&cur) {
                            for &nxt in nbrs {
                                if visited.insert(nxt) {
                                    q.push_back(nxt);
                                }
                            }
                        }
                        let _ = seen_start;
                        seen_start = true;
                    }
                    let mut sorted_vis: Vec<u32> = visited.into_iter().collect();
                    sorted_vis.sort_unstable();
                    for dst_id in sorted_vis {
                        let dv = self
                            .interner
                            .resolve_value(dst_id)
                            .cloned()
                            .unwrap_or(MetaValue::Unit);
                        let mut env = HashMap::new();
                        env.insert(*bind_src, BindVal::Val(sv.clone()));
                        env.insert(*bind_dst, BindVal::Val(dv));
                        out.push((Vec::new(), env));
                    }
                } else if let Some(dst_e) = dst_seed {
                    // Magic-set backward BFS from bound `dst_seed`
                    let empty = HashMap::new();
                    let dv = self.eval_expr(dst_e, &empty, deltas, evaluator)?;
                    let d_id = self.interner.intern_value(&dv);
                    let mut visited = HashSet::new();
                    let mut q = VecDeque::new();
                    if *reflexive {
                        visited.insert(d_id);
                    }
                    q.push_back(d_id);
                    while let Some(cur) = q.pop_front() {
                        if let Some(prevs) = rev.get(&cur) {
                            for &p in prevs {
                                if visited.insert(p) {
                                    q.push_back(p);
                                }
                            }
                        }
                    }
                    let mut sorted_vis: Vec<u32> = visited.into_iter().collect();
                    sorted_vis.sort_unstable();
                    for src_id in sorted_vis {
                        let sv = self
                            .interner
                            .resolve_value(src_id)
                            .cloned()
                            .unwrap_or(MetaValue::Unit);
                        let mut env = HashMap::new();
                        env.insert(*bind_src, BindVal::Val(sv));
                        env.insert(*bind_dst, BindVal::Val(dv.clone()));
                        out.push((Vec::new(), env));
                    }
                } else {
                    // All-pairs reachability
                    for &s_id in &all_nodes {
                        let mut visited = HashSet::new();
                        let mut q = VecDeque::new();
                        if *reflexive {
                            visited.insert(s_id);
                        }
                        q.push_back(s_id);
                        while let Some(cur) = q.pop_front() {
                            if let Some(nbrs) = fwd.get(&cur) {
                                for &nxt in nbrs {
                                    if visited.insert(nxt) {
                                        q.push_back(nxt);
                                    }
                                }
                            }
                        }
                        let sv = self
                            .interner
                            .resolve_value(s_id)
                            .cloned()
                            .unwrap_or(MetaValue::Unit);
                        let mut sorted_vis: Vec<u32> = visited.into_iter().collect();
                        sorted_vis.sort_unstable();
                        for dst_id in sorted_vis {
                            let dv = self
                                .interner
                                .resolve_value(dst_id)
                                .cloned()
                                .unwrap_or(MetaValue::Unit);
                            let mut env = HashMap::new();
                            env.insert(*bind_src, BindVal::Val(sv.clone()));
                            env.insert(*bind_dst, BindVal::Val(dv));
                            out.push((Vec::new(), env));
                        }
                    }
                }
                Ok(out)
            }
            RelPlan::SemiJoin { input, subplan } => {
                let rows = self.eval_subquery_rows_with_env_out(
                    input, deltas, delta_tid, evaluator, seed_env, out_sink,
                )?;
                let mut out = Vec::new();
                for (deps, env) in rows {
                    let sub = self.eval_subquery_rows_with_env(
                        subplan,
                        deltas,
                        delta_tid,
                        evaluator,
                        Some(&env),
                    )?;
                    if !sub.is_empty() {
                        out.push((deps, env));
                    }
                }
                Ok(out)
            }
            RelPlan::AntiJoin {
                input,
                probe_keys,
                subplan,
            } => {
                let rows = self.eval_subquery_rows_with_env_out(
                    input, deltas, delta_tid, evaluator, seed_env, out_sink,
                )?;
                if probe_keys.is_empty() {
                    let mut out = Vec::new();
                    for (deps, env) in rows {
                        let sub = self.eval_subquery_rows_with_env(
                            subplan,
                            deltas,
                            delta_tid,
                            evaluator,
                            Some(&env),
                        )?;
                        if sub.is_empty() {
                            out.push((deps, env));
                        }
                    }
                    Ok(out)
                } else {
                    let sub = self.eval_subquery_rows_with_env(
                        subplan,
                        deltas,
                        delta_tid,
                        evaluator,
                        seed_env,
                    )?;
                    // Keyed anti-join: exclude input rows whose `probe_keys` appear in subplan rows
                    let mut sub_keys: HashSet<Vec<u8>> = HashSet::new();
                    for (_, senv) in &sub {
                        let mut buf = Vec::new();
                        for pk in probe_keys {
                            let v = self.eval_expr(pk, senv, deltas, evaluator)?;
                            v.encode_canonical_bytes(&mut buf);
                        }
                        sub_keys.insert(buf);
                    }
                    let mut out = Vec::new();
                    for (deps, env) in rows {
                        let mut buf = Vec::new();
                        for pk in probe_keys {
                            let v = self.eval_expr(pk, &env, deltas, evaluator)?;
                            v.encode_canonical_bytes(&mut buf);
                        }
                        if !sub_keys.contains(&buf) {
                            out.push((deps, env));
                        }
                    }
                    Ok(out)
                }
            }
            RelPlan::GroupBy {
                input,
                key_expr,
                bind_key,
                bind_rows,
            } => {
                let rows = self.eval_subquery_rows_with_env_out(
                    input, deltas, delta_tid, evaluator, seed_env, out_sink,
                )?;
                let mut groups: BTreeMap<Vec<u8>, (MetaValue, Vec<MetaValue>, Vec<FactRef>)> =
                    BTreeMap::new();
                for (deps, env) in rows {
                    let kv = self.eval_expr(key_expr, &env, deltas, evaluator)?;
                    let mut kb = Vec::new();
                    kv.encode_canonical_bytes(&mut kb);
                    let row_val = self
                        .projected_bindval(&env)
                        .map(|b| self.bindval_to_meta(b))
                        .unwrap_or(MetaValue::Unit);
                    let entry = groups
                        .entry(kb)
                        .or_insert_with(|| (kv, Vec::new(), Vec::new()));
                    entry.1.push(row_val);
                    entry.2.extend(deps);
                }
                let mut out = Vec::with_capacity(groups.len());
                for (_, (kv, mut rlist, deps)) in groups {
                    // Group members keep a canonical order so the list a rule
                    // observes does not depend on the input row order.
                    rlist.sort_by(MetaValue::meta_compare);
                    let mut env = seed_env.cloned().unwrap_or_default();
                    env.insert(*bind_key, BindVal::Val(kv));
                    env.insert(*bind_rows, BindVal::Val(MetaValue::List(rlist)));
                    out.push((deps, env));
                }
                Ok(out)
            }
            RelPlan::SortBy {
                input,
                key_expr,
                bind_list,
            } => {
                let rows = self.eval_subquery_rows_with_env_out(
                    input, deltas, delta_tid, evaluator, seed_env, out_sink,
                )?;
                let mut keyed: Vec<(MetaValue, MetaValue)> = Vec::with_capacity(rows.len());
                let mut deps = Vec::new();
                for (d, env) in rows {
                    deps.extend(d);
                    let kv = self.eval_expr(key_expr, &env, deltas, evaluator)?;
                    let rv = self
                        .projected_bindval(&env)
                        .map(|b| self.bindval_to_meta(b))
                        .unwrap_or(MetaValue::Unit);
                    keyed.push((kv, rv));
                }
                keyed.sort_by(|(ka, _), (kb, _)| ka.meta_compare(kb));
                let sorted: Vec<MetaValue> = keyed.into_iter().map(|(_, rv)| rv).collect();
                let mut env = seed_env.cloned().unwrap_or_default();
                env.insert(*bind_list, BindVal::Val(MetaValue::List(sorted)));
                Ok(vec![(deps, env)])
            }
            RelPlan::ToList { input, bind_list } => {
                let rows = self.eval_subquery_rows_with_env_out(
                    input, deltas, delta_tid, evaluator, seed_env, out_sink,
                )?;
                let mut items = Vec::with_capacity(rows.len());
                let mut deps = Vec::new();
                for (d, env) in rows {
                    deps.extend(d);
                    if let Some(b) = self.projected_bindval(&env) {
                        items.push(self.bindval_to_meta(b));
                    }
                }
                items.sort_by(MetaValue::meta_compare);
                let mut env = seed_env.cloned().unwrap_or_default();
                env.insert(*bind_list, BindVal::Val(MetaValue::List(items)));
                Ok(vec![(deps, env)])
            }
            RelPlan::ShortestWitness {
                table,
                row_expr,
                bind_path,
                ..
            } => {
                let empty = HashMap::new();
                let rv = self.eval_expr(row_expr, seed_env.unwrap_or(&empty), deltas, evaluator)?;
                let target_vals = self.unpack_row_for_table(*table, rv);
                let target_words: Vec<u32> = target_vals
                    .iter()
                    .map(|v| self.interner.intern_value(v))
                    .collect();
                let steps = self
                    .tables
                    .get(table)
                    .and_then(|t| t.lookup_row_id(&target_words))
                    .map(|rid| shortest_witness_bfs(self, *table, rid))
                    .unwrap_or_default();
                let step_vals: Vec<MetaValue> = steps
                    .into_iter()
                    .map(|s| {
                        MetaValue::Record {
                            fields: vec![
                                ("table".into(), MetaValue::Nat(s.table.0 as u128)),
                                ("row".into(), MetaValue::Nat(s.row_id as u128)),
                                ("rule".into(), MetaValue::String(s.rule)),
                                ("span".into(), MetaValue::Span(s.span.line(), s.span.col())),
                                ("message".into(), MetaValue::String(s.message)),
                            ],
                        }
                    })
                    .collect();
                let mut env = seed_env.cloned().unwrap_or_default();
                env.insert(*bind_path, BindVal::Val(MetaValue::List(step_vals)));
                Ok(vec![(Vec::new(), env)])
            }
            RelPlan::MaterializeRef {
                mat_id,
                bind,
                var_remap,
            } => {
                let rows = if delta_tid.is_some() {
                    if let Some(sub_plan) = self.materialized_plans.get(mat_id).cloned() {
                        self.eval_subquery_rows_with_env(
                            &sub_plan,
                            deltas,
                            delta_tid,
                            evaluator,
                            None,
                        )?
                    } else {
                        Vec::new()
                    }
                } else {
                    if !self.materialized_envs.contains_key(mat_id) {
                        if let Some(sub_plan) = self.materialized_plans.get(mat_id).cloned() {
                            self.materialize_subplan_now(*mat_id, &sub_plan, evaluator)?;
                        }
                    }
                    self.materialized_envs
                        .get(mat_id)
                        .cloned()
                        .unwrap_or_default()
                };
                let mut out = Vec::with_capacity(rows.len());
                for (deps, sample_env) in rows {
                    let mut env = seed_env.cloned().unwrap_or_default();
                    if !var_remap.is_empty() {
                        for (sv, cv) in var_remap {
                            if let Some(bv) = sample_env.get(sv) {
                                env.insert(*cv, bv.clone());
                            }
                        }
                    } else if sample_env.len() == 1 {
                        if let Some(bv) = sample_env.into_values().next() {
                            env.insert(*bind, bv);
                        }
                    } else {
                        env.extend(sample_env);
                    }
                    out.push((deps, env));
                }
                Ok(out)
            }
            RelPlan::EmitTable {
                input,
                target,
                row_expr,
                ..
            } => {
                let matches = self.eval_subquery_rows_with_env_out(
                    input,
                    deltas,
                    delta_tid,
                    evaluator,
                    seed_env,
                    out_sink.as_mut().map(|(r, o)| (*r, &mut **o)),
                )?;
                if let Some((rule_id, pending)) = out_sink {
                    for (deps, env) in &matches {
                        let row_val = self.eval_expr(row_expr, env, deltas, evaluator)?;
                        let cols = self.unpack_row_for_table(*target, row_val);
                        pending.table_rows.push((*target, cols, rule_id, deps.clone()));
                    }
                }
                Ok(matches)
            }
            RelPlan::JoinLattice {
                input,
                target,
                key_expr,
                val_expr,
                ..
            } => {
                let matches = self.eval_subquery_rows_with_env_out(
                    input,
                    deltas,
                    delta_tid,
                    evaluator,
                    seed_env,
                    out_sink.as_mut().map(|(r, o)| (*r, &mut **o)),
                )?;
                if let Some((rule_id, pending)) = out_sink {
                    for (deps, env) in &matches {
                        let kv = self.eval_expr(key_expr, env, deltas, evaluator)?;
                        let vv = self.eval_expr(val_expr, env, deltas, evaluator)?;
                        let key_cols = self.unpack_key_for_lattice(*target, kv);
                        pending
                            .lattice_writes
                            .push((*target, key_cols, vv, rule_id, deps.clone()));
                    }
                }
                Ok(matches)
            }
        }
    }

    fn extract_edge_pair(&self, env: &HashMap<VarId, BindVal>) -> Option<(u32, u32)> {
        let bv = self.projected_bindval(env)?;
        match bv {
            BindVal::Row { words, .. } if words.len() >= 2 => Some((words[0], words[1])),
            BindVal::Val(MetaValue::Tuple(xs)) if xs.len() >= 2 => {
                let u = self.interner.lookup_value_id(&xs[0])?;
                let v = self.interner.lookup_value_id(&xs[1])?;
                Some((u, v))
            }
            _ => None,
        }
    }

    /// The one value an aggregate (`group-by`/`sort-by`/`to-list`) projects from a
    /// sub-query row: the value bound to the sub-query's last-bound variable. Var ids
    /// are allocated in binding order, so this is the greatest id; picking it
    /// deterministically keeps a diagnostic or artifact built from the rows stable
    /// across runs (a bare `env.values().next()` follows `HashMap` order).
    fn projected_bindval<'e>(&self, env: &'e HashMap<VarId, BindVal>) -> Option<&'e BindVal> {
        env.iter().max_by_key(|(v, _)| v.0).map(|(_, b)| b)
    }

    fn bindval_to_meta(&self, bv: &BindVal) -> MetaValue {
        match bv {
            BindVal::Val(v) => v.clone(),
            BindVal::Row { table, words, .. } => {
                if let Some(schema) = self.registry.get_by_id(*table) {
                    let fields = schema
                        .columns
                        .iter()
                        .zip(words.iter())
                        .map(|(c, &w)| {
                            (
                                c.name.clone(),
                                self.interner
                                    .resolve_value(w)
                                    .cloned()
                                    .unwrap_or(MetaValue::Unit),
                            )
                        })
                        .collect();
                    MetaValue::Record { fields }
                } else {
                    MetaValue::Tuple(
                        words
                            .iter()
                            .map(|&w| {
                                self.interner
                                    .resolve_value(w)
                                    .cloned()
                                    .unwrap_or(MetaValue::Unit)
                            })
                            .collect(),
                    )
                }
            }
        }
    }

    #[crate::grows_stack]
    fn eval_expr(
        &mut self,
        expr: &MetaExpr,
        env: &HashMap<VarId, BindVal>,
        deltas: &HashMap<TableId, FlatTable>,
        evaluator: &mut dyn MetaFnEvaluator,
    ) -> Result<MetaValue, EvalError> {
        match expr {
            MetaExpr::Var(v) => Ok(env
                .get(v)
                .map(|b| self.bindval_to_meta(b))
                .unwrap_or(MetaValue::Unit)),
            MetaExpr::LitBool(b) => Ok(MetaValue::Bool(*b)),
            MetaExpr::LitInt(i) => Ok(MetaValue::Int(*i)),
            MetaExpr::LitNat(n) => Ok(MetaValue::Nat(*n)),
            MetaExpr::LitStr(s) => Ok(MetaValue::String(s.clone())),
            MetaExpr::LitSym(s) => Ok(MetaValue::Symbol(s.clone())),
            MetaExpr::LitUnit => Ok(MetaValue::Unit),
            MetaExpr::FieldProj { base, field } => {
                if let MetaExpr::Var(v) = base.as_ref() {
                    if let Some(BindVal::Row { table, words, .. }) = env.get(v) {
                        if let Some(schema) = self.registry.get_by_id(*table) {
                            if let Some(ci) = schema.col_index(field) {
                                if let Some(&w) = words.get(ci) {
                                    return Ok(self
                                        .interner
                                        .resolve_value(w)
                                        .cloned()
                                        .unwrap_or(MetaValue::Unit));
                                }
                            }
                        }
                    }
                }
                let bv = self.eval_expr(base, env, deltas, evaluator)?;
                match bv {
                    MetaValue::Record { fields } => Ok(fields
                        .into_iter()
                        .find(|(n, _)| n == field)
                        .map(|(_, v)| v)
                        .unwrap_or(MetaValue::Unit)),
                    _ => Ok(MetaValue::Unit),
                }
            }
            MetaExpr::Tuple(xs) => {
                let mut out = Vec::with_capacity(xs.len());
                for x in xs {
                    out.push(self.eval_expr(x, env, deltas, evaluator)?);
                }
                Ok(MetaValue::Tuple(out))
            }
            MetaExpr::List(xs) => {
                let mut out = Vec::with_capacity(xs.len());
                for x in xs {
                    out.push(self.eval_expr(x, env, deltas, evaluator)?);
                }
                Ok(MetaValue::List(out))
            }
            MetaExpr::Record { fields, .. } => {
                let mut out = Vec::with_capacity(fields.len());
                for (n, e) in fields {
                    out.push((n.clone(), self.eval_expr(e, env, deltas, evaluator)?));
                }
                Ok(MetaValue::Record { fields: out })
            }
            MetaExpr::BinOp { op, lhs, rhs } => {
                let lv = self.eval_expr(lhs, env, deltas, evaluator)?;
                let rv = self.eval_expr(rhs, env, deltas, evaluator)?;
                Ok(eval_binop(*op, lv, rv))
            }
            MetaExpr::UnaryOp { op, arg } => {
                let av = self.eval_expr(arg, env, deltas, evaluator)?;
                Ok(match op {
                    MetaUnaryOp::Not => MetaValue::Bool(!matches!(av, MetaValue::Bool(true))),
                    MetaUnaryOp::Neg => match av {
                        MetaValue::Int(i) => MetaValue::Int(-i),
                        other => other,
                    },
                    MetaUnaryOp::Show => MetaValue::String(format!("{av:?}")),
                    MetaUnaryOp::Len => match av {
                        MetaValue::List(xs) | MetaValue::Set(xs) | MetaValue::Tuple(xs) => {
                            MetaValue::Nat(xs.len() as u128)
                        }
                        MetaValue::String(s) => MetaValue::Nat(s.len() as u128),
                        _ => MetaValue::Nat(0),
                    },
                })
            }
            MetaExpr::If {
                cond,
                then_br,
                else_br,
            } => {
                let cv = self.eval_expr(cond, env, deltas, evaluator)?;
                if matches!(cv, MetaValue::Bool(true)) {
                    self.eval_expr(then_br, env, deltas, evaluator)
                } else {
                    self.eval_expr(else_br, env, deltas, evaluator)
                }
            }
            MetaExpr::Case { scrut, alts } => {
                let sv = self.eval_expr(scrut, env, deltas, evaluator)?;
                for (pat, body) in alts {
                    let mut next_env = env.clone();
                    if match_meta_pat(pat, &sv, &mut next_env) {
                        return self.eval_expr(body, &next_env, deltas, evaluator);
                    }
                }
                Ok(MetaValue::Unit)
            }
            MetaExpr::CallFn { fn_name, args } => {
                if fn_name == "__meta_diag_target" && args.len() == 1 {
                    let v = self.eval_expr(&args[0], env, deltas, evaluator)?;
                    return Ok(eval_meta_diag_target(&v));
                }
                if fn_name == "__meta_diag_span" && args.len() == 1 {
                    let v = self.eval_expr(&args[0], env, deltas, evaluator)?;
                    return Ok(eval_meta_diag_span(&v));
                }
                if fn_name == "__meta_allow_matches" && args.len() == 2 {
                    let allow_v = self.eval_expr(&args[0], env, deltas, evaluator)?;
                    let diag_v = self.eval_expr(&args[1], env, deltas, evaluator)?;
                    return Ok(MetaValue::Bool(eval_meta_allow_matches(&allow_v, &diag_v)));
                }
                let mut arg_vals = Vec::with_capacity(args.len());
                for a in args {
                    arg_vals.push(self.eval_expr(a, env, deltas, evaluator)?);
                }
                if fn_name == "is-call-to" && arg_vals.len() == 2 {
                    let target_sym = arg_vals[0].as_str_like().unwrap_or("");
                    let expr_id = match &arg_vals[1] {
                        MetaValue::CoreExprId(e) => Some(*e),
                        other => other.as_u32(),
                    };
                    let mut matched = false;
                    if let (Some(eid), Some(tid)) = (expr_id, self.registry.id_of("meta/core-exprs")) {
                        if let Some(tbl) = self.tables.get(&tid) {
                            for r in 0..tbl.row_count {
                                let row = tbl.row(r);
                                let row_eid = row.get(1).and_then(|&w| self.interner.resolve_value(w)).and_then(|v| match v {
                                    MetaValue::CoreExprId(x) => Some(*x),
                                    other => other.as_u32(),
                                });
                                if row_eid == Some(eid) {
                                    let row_kind = row.get(4).and_then(|&w| self.interner.resolve_value(w)).and_then(|v| v.as_str_like()).unwrap_or("");
                                    let row_callee = row.get(5).and_then(|&w| self.interner.resolve_value(w)).and_then(|v| v.as_str_like()).unwrap_or("");
                                    if row_kind == "Call" && sym_slash_dot_eq(row_callee, target_sym) {
                                        matched = true;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    return Ok(MetaValue::Bool(matched));
                }
                if let Some(builtin) = eval_builtin_meta_fn(fn_name, &arg_vals) {
                    return Ok(builtin);
                }
                let context_sensitive = matches!(
                    fn_name.as_str(),
                    "decl/here"
                        | "decl/in"
                        | "hide/symbol"
                        | "diag/error"
                        | "diag/warning"
                        | "diag/warn"
                        | "diag/hint"
                        | "diag/info"
                        | "lint/allow"
                        | "lint/deny"
                );
                if !context_sensitive {
                    let mut key_bytes = Vec::new();
                    for av in &arg_vals {
                        av.encode_canonical_bytes(&mut key_bytes);
                    }
                    let memo_key = (
                        self.current_rule_module.clone(),
                        fn_name.clone(),
                        key_bytes,
                    );
                    if let Some(cached) = self.fn_memo.get(&memo_key) {
                        return Ok(cached.clone());
                    }
                    let res = evaluator
                        .eval_fn_with_context(
                            &self.current_rule_module,
                            self.current_rule_span,
                            fn_name,
                            &arg_vals,
                        )
                        .map_err(EvalError::EvalFailure)?;
                    self.fn_memo.insert(memo_key, res.clone());
                    Ok(res)
                } else {
                    evaluator
                        .eval_fn_with_context(
                            &self.current_rule_module,
                            self.current_rule_span,
                            fn_name,
                            &arg_vals,
                        )
                        .map_err(EvalError::EvalFailure)
                }
            }
            MetaExpr::ShortestWitness { table, row_expr } => {
                let rv = self.eval_expr(row_expr, env, deltas, evaluator)?;
                let target_vals = self.unpack_row_for_table(*table, rv);
                let target_words: Vec<u32> = target_vals
                    .iter()
                    .map(|v| self.interner.intern_value(v))
                    .collect();
                let steps = self
                    .tables
                    .get(table)
                    .and_then(|t| t.lookup_row_id(&target_words))
                    .map(|rid| shortest_witness_bfs(self, *table, rid))
                    .unwrap_or_default();
                let step_vals: Vec<MetaValue> = steps
                    .into_iter()
                    .map(|s| MetaValue::Record {
                        fields: vec![
                            ("table".into(), MetaValue::Nat(s.table.0 as u128)),
                            ("row".into(), MetaValue::Nat(s.row_id as u128)),
                            ("rule".into(), MetaValue::String(s.rule)),
                            ("span".into(), MetaValue::Span(s.span.line(), s.span.col())),
                            ("message".into(), MetaValue::String(s.message)),
                        ],
                    })
                    .collect();
                Ok(MetaValue::List(step_vals))
            }
            MetaExpr::DerivedConstraints { sig_expr, type_expr } => {
                let sig_v = self.eval_expr(sig_expr, env, deltas, evaluator)?;
                let ty_v = self.eval_expr(type_expr, env, deltas, evaluator)?;
                let sig_str = sig_v.as_str_like().unwrap_or("").to_string();
                let ty_str = ty_v.as_str_like().unwrap_or("").to_string();
                let mut param_names: Vec<String> = Vec::new();
                if let Some(types_tid) = self.registry.id_of("meta/types") {
                    for row in self.table_rows_decoded(types_tid) {
                        let sym = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
                        if sym == ty_str || sym.ends_with(&format!(".{ty_str}")) {
                            if let Some(MetaValue::List(ps)) = row.get(3) {
                                param_names = ps
                                    .iter()
                                    .filter_map(|p| p.as_str_like().map(str::to_string))
                                    .collect();
                                break;
                            }
                        }
                    }
                }
                let mut needed_indices: Vec<usize> = Vec::new();
                if let Some(pn_tid) = self.registry.id_of("meta/ParamNeeds") {
                    if let Some(lat) = self.lattices.get(&pn_tid) {
                        for r in 0..lat.key_count() {
                            let kw = lat.keys_table.row(r);
                            let val = lat.lookup_val(&self.interner, kw);
                            if !matches!(val, MetaValue::Bool(true)) {
                                continue;
                            }
                            let ks: Vec<Option<MetaValue>> = kw
                                .iter()
                                .map(|&w| self.interner.resolve_value(w).cloned())
                                .collect();
                            let row_sig = ks.first().and_then(|o| o.as_ref()).and_then(|v| v.as_str_like()).unwrap_or("");
                            let row_ty = ks.get(1).and_then(|o| o.as_ref()).and_then(|v| v.as_str_like()).unwrap_or("");
                            let idx = match ks.get(2).and_then(|o| o.as_ref()) {
                                Some(MetaValue::Nat(n)) => *n as usize,
                                _ => continue,
                            };
                            let sig_matches = row_sig == sig_str
                                || row_sig.rsplit('.').next() == sig_str.rsplit('.').next();
                            let ty_matches = row_ty == ty_str
                                || row_ty.rsplit('.').next() == ty_str.rsplit('.').next();
                            if sig_matches && ty_matches {
                                needed_indices.push(idx);
                            }
                        }
                    }
                }
                needed_indices.sort_unstable();
                needed_indices.dedup();
                let sig_short = sig_str.rsplit(['.', '/']).next().unwrap_or(&sig_str);
                let out: Vec<MetaValue> = needed_indices
                    .into_iter()
                    .map(|idx| {
                        let pname = param_names
                            .get(idx)
                            .cloned()
                            .unwrap_or_else(|| format!("a{idx}"));
                        MetaValue::Record {
                            fields: vec![
                                ("constraint".into(), MetaValue::String(format!("{sig_short} {pname}"))),
                                ("param".into(), MetaValue::Symbol(pname)),
                                ("param_index".into(), MetaValue::Nat(idx as u128)),
                                ("signature".into(), MetaValue::Symbol(sig_str.clone())),
                            ],
                        }
                    })
                    .collect();
                Ok(MetaValue::List(out))
            }
            MetaExpr::Any(sub) => {
                let rows =
                    self.eval_subquery_rows_with_env(sub, deltas, None, evaluator, Some(env))?;
                Ok(MetaValue::Bool(!rows.is_empty()))
            }
            MetaExpr::None(sub) => {
                let rows =
                    self.eval_subquery_rows_with_env(sub, deltas, None, evaluator, Some(env))?;
                Ok(MetaValue::Bool(rows.is_empty()))
            }
            MetaExpr::Count(sub) => {
                let rows =
                    self.eval_subquery_rows_with_env(sub, deltas, None, evaluator, Some(env))?;
                Ok(MetaValue::Nat(rows.len() as u128))
            }
        }
    }

    fn validate_user_row_constraints(
        &self,
        tid: TableId,
        row_vals: &[MetaValue],
        row_words: &[u32],
    ) -> Result<(), EvalError> {
        let Some(schema) = self.registry.get_by_id(tid) else {
            return Ok(());
        };
        if !matches!(
            schema.pop_mode,
            crate::meta_tables::PopulationMode::UserDefined
        ) {
            return Ok(());
        }

        // 1. `#[check(pred, "msg")]`
        if !schema.check_constraints.is_empty() {
            let mut col_env: HashMap<String, MetaValue> = HashMap::new();
            for (c, v) in schema.columns.iter().zip(row_vals.iter()) {
                col_env.insert(c.name.clone(), v.clone());
            }
            for chk in &schema.check_constraints {
                if let Some(ok) = eval_check_expr_text(&chk.expr_text, &col_env) {
                    if !ok {
                        return Err(EvalError::EvalFailure(format!(
                            "E-META-CHECK-VIOLATION in `{}`: {}",
                            schema.canonical_name, chk.message
                        )));
                    }
                }
            }
        }

        // 2. `#[key(k1, ...)]` O(1) uniqueness check when key columns are a strict subset of columns
        //    (full-column keys are already deduplicated in O(1) by `FlatTable::insert_row`).
        if !schema.key_columns.is_empty() {
            let key_idxs: Vec<usize> = schema
                .key_columns
                .iter()
                .filter_map(|k| schema.col_index(k))
                .collect();
            if !key_idxs.is_empty() && key_idxs.len() < schema.columns.len() {
                let mut key_bytes = Vec::new();
                for &ci in &key_idxs {
                    if let Some(v) = row_vals.get(ci) {
                        encode_rel_eq_bytes(v, &mut key_bytes);
                    }
                }
                if let Some(existing_words) =
                    self.user_key_index.get(&tid).and_then(|m| m.get(&key_bytes))
                {
                    if existing_words.as_slice() != row_words {
                        let key_desc: Vec<String> = key_idxs
                            .iter()
                            .filter_map(|&ci| {
                                Some(format!(
                                    "{}={:?}",
                                    schema.columns[ci].name,
                                    row_vals.get(ci)?
                                ))
                            })
                            .collect();
                        return Err(EvalError::EvalFailure(format!(
                            "E-META-KEY-VIOLATION in `{}`: duplicate key ({})",
                            schema.canonical_name,
                            key_desc.join(", ")
                        )));
                    }
                }
            }
        }

        Ok(())
    }

    fn record_user_key_row(&mut self, tid: TableId, row_vals: &[MetaValue], row_words: &[u32]) {
        let Some(schema) = self.registry.get_by_id(tid) else {
            return;
        };
        if !matches!(
            schema.pop_mode,
            crate::meta_tables::PopulationMode::UserDefined
        ) || schema.key_columns.is_empty()
        {
            return;
        }
        let key_idxs: Vec<usize> = schema
            .key_columns
            .iter()
            .filter_map(|k| schema.col_index(k))
            .collect();
        if !key_idxs.is_empty() && key_idxs.len() < schema.columns.len() {
            let mut key_bytes = Vec::new();
            for &ci in &key_idxs {
                if let Some(v) = row_vals.get(ci) {
                    encode_rel_eq_bytes(v, &mut key_bytes);
                }
            }
            self.user_key_index
                .entry(tid)
                .or_default()
                .insert(key_bytes, row_words.to_vec());
        }
    }

    fn check_foreign_keys_for_row(&self, tid: TableId, row_words: &[u32]) -> Result<(), EvalError> {
        let Some(schema) = self.registry.get_by_id(tid) else {
            return Ok(());
        };
        if schema.foreign_keys.is_empty() {
            return Ok(());
        }
        for fk in &schema.foreign_keys {
            let Some(target_schema) = self.registry.lookup(&fk.target_table) else {
                continue;
            };
            let target_tbl = self.tables.get(&target_schema.id);
            let local_idxs: Vec<usize> = fk
                .local_cols
                .iter()
                .filter_map(|c| schema.col_index(c))
                .collect();
            let target_idxs: Vec<usize> = if fk.target_cols.is_empty() {
                target_schema
                    .key_columns
                    .iter()
                    .filter_map(|c| target_schema.col_index(c))
                    .collect()
            } else {
                fk.target_cols
                    .iter()
                    .filter_map(|c| target_schema.col_index(c))
                    .collect()
            };
            if local_idxs.is_empty() || local_idxs.len() != target_idxs.len() {
                continue;
            }
            let key_vals: Vec<u32> = local_idxs.iter().map(|&i| row_words[i]).collect();
            let found = target_tbl.is_some_and(|tt| {
                (0..tt.row_count).any(|tr| {
                    let trow = tt.row(tr);
                    target_idxs.iter().zip(key_vals.iter()).all(|(&ti, &lw)| {
                        trow.get(ti).copied() == Some(lw)
                            || matches!(
                                (
                                    trow.get(ti).and_then(|&w| self.interner.resolve_value(w)),
                                    self.interner.resolve_value(lw)
                                ),
                                (Some(a), Some(b)) if rel_meta_eq(a, b)
                            )
                    })
                })
            });
            if !found {
                let desc: Vec<String> = local_idxs
                    .iter()
                    .zip(key_vals.iter())
                    .map(|(&li, &lw)| {
                        format!(
                            "{}={:?}",
                            schema.columns[li].name,
                            self.interner.resolve_value(lw)
                        )
                    })
                    .collect();
                return Err(EvalError::EvalFailure(format!(
                    "E-META-FOREIGN-KEY in `{}`: missing referenced `{}` row for ({})",
                    schema.canonical_name,
                    fk.target_table,
                    desc.join(", ")
                )));
            }
        }
        Ok(())
    }

    fn check_foreign_keys_post_program(&self) -> Result<(), EvalError> {
        for schema in self.registry.all_schemas() {
            if schema.foreign_keys.is_empty() {
                continue;
            }
            let Some(tbl) = self.tables.get(&schema.id) else {
                continue;
            };
            if tbl.is_empty() {
                continue;
            }
            for fk in &schema.foreign_keys {
                let Some(target_schema) = self.registry.lookup(&fk.target_table) else {
                    continue;
                };
                let target_tbl = self.tables.get(&target_schema.id);
                let local_idxs: Vec<usize> = fk
                    .local_cols
                    .iter()
                    .filter_map(|c| schema.col_index(c))
                    .collect();
                let target_idxs: Vec<usize> = if fk.target_cols.is_empty() {
                    target_schema
                        .key_columns
                        .iter()
                        .filter_map(|c| target_schema.col_index(c))
                        .collect()
                } else {
                    fk.target_cols
                        .iter()
                        .filter_map(|c| target_schema.col_index(c))
                        .collect()
                };
                if local_idxs.is_empty() || local_idxs.len() != target_idxs.len() {
                    continue;
                }
                for r in 0..tbl.row_count {
                    let row = tbl.row(r);
                    let lvals: Vec<MetaValue> = local_idxs
                        .iter()
                        .map(|&ci| {
                            row.get(ci)
                                .and_then(|&w| self.interner.resolve_value(w))
                                .cloned()
                                .unwrap_or(MetaValue::Unit)
                        })
                        .collect();
                    let found = target_tbl.is_some_and(|tt| {
                        (0..tt.row_count).any(|tr| {
                            let trow = tt.row(tr);
                            target_idxs.iter().zip(lvals.iter()).all(|(&tci, lv)| {
                                trow.get(tci)
                                    .and_then(|&w| self.interner.resolve_value(w))
                                    .is_some_and(|tv| rel_meta_eq(lv, tv))
                            })
                        })
                    });
                    if !found {
                        return Err(EvalError::EvalFailure(format!(
                            "E-META-FK-VIOLATION in `{}`: foreign key ({}) -> `{}` missing target for {:?}",
                            schema.canonical_name,
                            fk.local_cols.join(", "),
                            target_schema.canonical_name,
                            lvals
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}

#[crate::grows_stack]
fn find_nested_conflict(v: &MetaValue) -> Option<(MetaValue, MetaValue)> {
    match v {
        MetaValue::Conflict(l, r) => Some(((**l).clone(), (**r).clone())),
        MetaValue::Record { fields } => fields.iter().find_map(|(_, fv)| find_nested_conflict(fv)),
        MetaValue::Map(entries) => entries.iter().find_map(|(_, mv)| find_nested_conflict(mv)),
        MetaValue::Tuple(xs) | MetaValue::List(xs) | MetaValue::Set(xs) => {
            xs.iter().find_map(find_nested_conflict)
        }
        MetaValue::Option(Some(inner)) => find_nested_conflict(inner),
        MetaValue::Adt { fields, .. } => fields.iter().find_map(find_nested_conflict),
        _ => None,
    }
}

#[crate::grows_stack]
fn probe_ids_for_col(
    interner: &TwoTierInterner,
    kv: &MetaValue,
    col_ty: Option<&MetaColType>,
) -> Vec<u32> {
    let mut ids = Vec::new();
    let mut push_if = |cand: &MetaValue| {
        if let Some(id) = interner.lookup_value_id(cand) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    };
    push_if(kv);
    match kv {
        MetaValue::String(s) | MetaValue::ModulePath(s) | MetaValue::Symbol(s) => {
            let mut alts = vec![s.clone()];
            if let Some((m, n)) = s.rsplit_once('/') {
                alts.push(format!("{m}.{n}"));
            }
            if let Some((m, n)) = s.rsplit_once('.') {
                alts.push(format!("{m}/{n}"));
            }
            for alt in alts {
                match col_ty {
                    Some(MetaColType::ModulePath) => push_if(&MetaValue::ModulePath(alt)),
                    Some(MetaColType::String) => push_if(&MetaValue::String(alt)),
                    Some(MetaColType::Symbol) => push_if(&MetaValue::Symbol(alt)),
                    _ => {
                        push_if(&MetaValue::ModulePath(alt.clone()));
                        push_if(&MetaValue::String(alt.clone()));
                        push_if(&MetaValue::Symbol(alt));
                    }
                }
            }
        }
        MetaValue::Option(Some(inner)) => {
            let inner_ty = match col_ty {
                Some(MetaColType::Option(sub)) => Some(sub.as_ref()),
                _ => None,
            };
            for iid in probe_ids_for_col(interner, inner, inner_ty) {
                if let Some(iv) = interner.resolve_value(iid) {
                    push_if(&MetaValue::Option(Some(Box::new(iv.clone()))));
                }
            }
        }
        MetaValue::Int(i) if *i >= 0 => match col_ty {
            Some(MetaColType::Nat) | Some(MetaColType::MetaDyn) | None => {
                push_if(&MetaValue::Nat(*i as u128));
            }
            _ => {}
        },
        MetaValue::Nat(n) if *n <= i128::MAX as u128 => match col_ty {
            Some(MetaColType::Int) | Some(MetaColType::MetaDyn) | None => {
                push_if(&MetaValue::Int(*n as i128));
            }
            _ => {}
        },
        _ => {}
    }
    ids
}

fn encode_rel_eq_bytes(v: &MetaValue, out: &mut Vec<u8>) {
    match v {
        MetaValue::String(s) | MetaValue::ModulePath(s) | MetaValue::Symbol(s) => {
            out.push(0x01);
            out.extend_from_slice(&(s.len() as u32).to_le_bytes());
            out.extend_from_slice(s.as_bytes());
        }
        MetaValue::Int(i) if *i >= 0 => {
            out.push(0x02);
            out.extend_from_slice(&(*i as u128).to_le_bytes());
        }
        MetaValue::Nat(n) => {
            out.push(0x02);
            out.extend_from_slice(&n.to_le_bytes());
        }
        other => other.encode_canonical_bytes(out),
    }
}

fn eval_meta_diag_target(v: &MetaValue) -> MetaValue {
    if let MetaValue::Record { fields } = v {
        for key in ["symbol", "target", "caller", "fn", "module"] {
            if let Some((_, fv)) = fields.iter().find(|(k, _)| k == key) {
                match fv {
                    MetaValue::Symbol(s) | MetaValue::ModulePath(s) | MetaValue::String(s)
                        if !s.is_empty() =>
                    {
                        return MetaValue::Option(Some(Box::new(MetaValue::Symbol(s.clone()))));
                    }
                    MetaValue::Option(Some(inner)) => return MetaValue::Option(Some(inner.clone())),
                    _ => {}
                }
            }
        }
    }
    MetaValue::Unit
}

#[crate::grows_stack]
fn unwrap_target_str(v: &MetaValue) -> Option<String> {
    match v {
        MetaValue::Unit | MetaValue::Bottom => None,
        MetaValue::Option(None) => None,
        MetaValue::Option(Some(inner)) => unwrap_target_str(inner),
        MetaValue::Symbol(s) | MetaValue::ModulePath(s) | MetaValue::String(s) => {
            if s.is_empty() {
                None
            } else {
                Some(s.clone())
            }
        }
        _ => None,
    }
}

fn eval_meta_diag_span(v: &MetaValue) -> MetaValue {
    match v {
        MetaValue::Span(l, c) => MetaValue::Span(*l, *c),
        MetaValue::Record { fields } => fields
            .iter()
            .find(|(k, _)| k == "span")
            .and_then(|(_, fv)| match fv {
                MetaValue::Span(l, c) => Some(MetaValue::Span(*l, *c)),
                _ => None,
            })
            .unwrap_or(MetaValue::Span(1, 1)),
        _ => MetaValue::Span(1, 1),
    }
}

fn eval_meta_allow_matches(allow_val: &MetaValue, diag_val: &MetaValue) -> bool {
    let MetaValue::Record { fields: afields } = allow_val else {
        return false;
    };
    let allow_target_val = afields
        .iter()
        .find(|(k, _)| k == "target")
        .map(|(_, v)| v)
        .unwrap_or(&MetaValue::Unit);
    // Empty/Unit target in `compiler/AllowLint` acts as a global suppression for that code.
    if let Some(allow_str) = unwrap_target_str(allow_target_val) {
        let diag_target_str = match diag_val {
            MetaValue::Record { fields: dfields } => dfields
                .iter()
                .find(|(k, _)| k == "target")
                .and_then(|(_, v)| unwrap_target_str(v)),
            _ => None,
        };
        let Some(dt) = diag_target_str else {
            return false;
        };
        if dt == allow_str {
            return true;
        }
        let dt_short = dt.rsplit('.').next().unwrap_or(&dt);
        let dt_mod = dt.rsplit_once('.').map(|(m, _)| m);
        let allow_short = allow_str.rsplit('.').next().unwrap_or(&allow_str);
        if allow_str == dt_short || dt_mod == Some(allow_str.as_str()) {
            return true;
        }
        if !allow_str.contains('.') && !allow_str.contains('/') && allow_short == dt_short {
            return true;
        }
        false
    } else if let MetaValue::Span(al, ac) = allow_target_val {
        if let MetaValue::Record { fields: dfields } = diag_val {
            if let Some((_, MetaValue::Span(dl, dc))) = dfields.iter().find(|(k, _)| k == "span") {
                return al == dl && ac == dc;
            }
        }
        false
    } else {
        true
    }
}

fn eval_check_expr_text(expr_text: &str, col_env: &HashMap<String, MetaValue>) -> Option<bool> {
    let wrapped = format!("__chk = {expr_text}");
    let toks = crate::layout::layout(crate::lexer::lex(&wrapped).ok()?).ok()?;
    let mut fix = crate::parser::FixityTable::new();
    for (op, assoc, prec) in [
        ("||", crate::ast::Assoc::Right, 2),
        ("&&", crate::ast::Assoc::Right, 3),
        ("==", crate::ast::Assoc::None, 4),
        ("!=", crate::ast::Assoc::None, 4),
        ("/=", crate::ast::Assoc::None, 4),
        ("<", crate::ast::Assoc::None, 4),
        ("<=", crate::ast::Assoc::None, 4),
        (">", crate::ast::Assoc::None, 4),
        (">=", crate::ast::Assoc::None, 4),
        ("+", crate::ast::Assoc::Left, 6),
        ("-", crate::ast::Assoc::Left, 6),
        ("<>", crate::ast::Assoc::Left, 6),
        ("*", crate::ast::Assoc::Left, 7),
    ] {
        let _ = fix.insert(op, assoc, prec);
    }
    let parsed = crate::parser::parse_module(&toks, &fix).ok()?;
    let body = parsed.module.decls.into_iter().find_map(|d| match d {
        crate::ast::Decl::Equation { eq, .. } => Some(eq.body.clone()),
        _ => None,
    })?;
    fn eval_bin(op: &str, lhs: MetaValue, rhs: MetaValue) -> Option<MetaValue> {
        let bop = match op {
            "==" => MetaBinOp::Eq,
            "!=" | "/=" => MetaBinOp::Ne,
            "<" => MetaBinOp::Lt,
            "<=" => MetaBinOp::Le,
            ">" => MetaBinOp::Gt,
            ">=" => MetaBinOp::Ge,
            "&&" => MetaBinOp::And,
            "||" => MetaBinOp::Or,
            "+" => MetaBinOp::Add,
            "-" => MetaBinOp::Sub,
            "*" => MetaBinOp::Mul,
            "<>" => MetaBinOp::Concat,
            _ => return None,
        };
        Some(eval_binop(bop, lhs, rhs))
    }
    #[crate::grows_stack]
    fn eval_term(t: &crate::ast::Term, col_env: &HashMap<String, MetaValue>) -> Option<MetaValue> {
        use crate::ast::Term;
        match t {
            Term::Unit(_) => Some(MetaValue::Unit),
            Term::Int(s, _) => s.parse::<i128>().ok().map(MetaValue::Int),
            Term::Str(s, _) => Some(MetaValue::String(s.clone())),
            Term::Sym(s, _) => Some(MetaValue::Symbol(s.clone())),
            Term::Con(cp) => {
                let p = cp.parts();
                if p == ["True"] {
                    Some(MetaValue::Bool(true))
                } else if p == ["False"] {
                    Some(MetaValue::Bool(false))
                } else {
                    Some(MetaValue::Symbol(p.join("/")))
                }
            }
            Term::Var(vp) if vp.quals.is_empty() => col_env.get(&vp.name.text).cloned(),
            Term::Neg(inner, _) => match eval_term(inner, col_env)? {
                MetaValue::Int(i) => Some(MetaValue::Int(-i)),
                _ => None,
            },
            Term::Infix(terms, ops, _) => {
                let mut acc = eval_term(terms.first()?, col_env)?;
                for (op, rhs_t) in ops.iter().zip(&terms[1..]) {
                    let rhs = eval_term(rhs_t, col_env)?;
                    acc = eval_bin(op.text.as_str(), acc, rhs)?;
                }
                Some(acc)
            }
            Term::App(h, args, _) => {
                let name = match h.as_ref() {
                    Term::Var(vp) => vp
                        .quals
                        .iter()
                        .map(|q| q.text.as_str())
                        .chain(std::iter::once(vp.name.text.as_str()))
                        .collect::<Vec<_>>()
                        .join("/"),
                    _ => return None,
                };
                if args.len() == 2 {
                    if let Some(res) = eval_bin(
                        name.as_str(),
                        eval_term(&args[0], col_env)?,
                        eval_term(&args[1], col_env)?,
                    ) {
                        return Some(res);
                    }
                }
                match (name.as_str(), args.len()) {
                    ("not", 1) => {
                        let v = eval_term(&args[0], col_env)?;
                        Some(MetaValue::Bool(!matches!(v, MetaValue::Bool(true))))
                    }
                    ("string/starts-with", 2) => {
                        let a = eval_term(&args[0], col_env)?;
                        let b = eval_term(&args[1], col_env)?;
                        match (a, b) {
                            (MetaValue::String(s), MetaValue::String(p)) => {
                                Some(MetaValue::Bool(s.starts_with(&p)))
                            }
                            _ => None,
                        }
                    }
                    ("string/ends-with", 2) => {
                        let a = eval_term(&args[0], col_env)?;
                        let b = eval_term(&args[1], col_env)?;
                        match (a, b) {
                            (MetaValue::String(s), MetaValue::String(p)) => {
                                Some(MetaValue::Bool(s.ends_with(&p)))
                            }
                            _ => None,
                        }
                    }
                    ("string/contains", 2) => {
                        let a = eval_term(&args[0], col_env)?;
                        let b = eval_term(&args[1], col_env)?;
                        match (a, b) {
                            (MetaValue::String(s), MetaValue::String(p)) => {
                                Some(MetaValue::Bool(s.contains(&p)))
                            }
                            _ => None,
                        }
                    }
                    ("null", 1) => match eval_term(&args[0], col_env)? {
                        MetaValue::String(s) => Some(MetaValue::Bool(s.is_empty())),
                        MetaValue::List(xs) => Some(MetaValue::Bool(xs.is_empty())),
                        _ => None,
                    },
                    ("length", 1) => match eval_term(&args[0], col_env)? {
                        MetaValue::String(s) => Some(MetaValue::Nat(s.len() as u128)),
                        MetaValue::List(xs) => Some(MetaValue::Nat(xs.len() as u128)),
                        _ => None,
                    },
                    _ => None,
                }
            }
            _ => None,
        }
    }
    match eval_term(&body, col_env)? {
        MetaValue::Bool(b) => Some(b),
        _ => None,
    }
}

#[inline]
fn sym_slash_dot_eq(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    if let Some((m, n)) = a.rsplit_once('.') {
        if b.len() == a.len() && b.starts_with(m) && b.as_bytes().get(m.len()) == Some(&b'/') && &b[m.len() + 1..] == n {
            return true;
        }
    }
    if let Some((m, n)) = b.rsplit_once('.') {
        if a.len() == b.len() && a.starts_with(m) && a.as_bytes().get(m.len()) == Some(&b'/') && &a[m.len() + 1..] == n {
            return true;
        }
    }
    false
}

#[crate::grows_stack]
fn rel_meta_eq(l: &MetaValue, r: &MetaValue) -> bool {
    if l.meta_eq(r) {
        return true;
    }
    match (l, r) {
        (MetaValue::ModulePath(a), MetaValue::String(b))
        | (MetaValue::String(a), MetaValue::ModulePath(b)) => a == b,
        (MetaValue::Symbol(a), MetaValue::String(b))
        | (MetaValue::String(a), MetaValue::Symbol(b))
        | (MetaValue::Symbol(a), MetaValue::ModulePath(b))
        | (MetaValue::ModulePath(a), MetaValue::Symbol(b))
        | (MetaValue::Symbol(a), MetaValue::Symbol(b)) => sym_slash_dot_eq(a, b),
        (MetaValue::Option(Some(a)), MetaValue::Option(Some(b))) => rel_meta_eq(a, b),
        (MetaValue::Adt { ctor: ca, fields: fa, .. }, MetaValue::Adt { ctor: cb, fields: fb, .. }) => {
            ca == cb && fa.len() == fb.len() && fa.iter().zip(fb.iter()).all(|(x, y)| rel_meta_eq(x, y))
        }
        (MetaValue::Int(i), MetaValue::Nat(n)) | (MetaValue::Nat(n), MetaValue::Int(i)) => {
            *i >= 0 && (*i as u128) == *n
        }
        _ => false,
    }
}

fn rel_meta_cmp(l: &MetaValue, r: &MetaValue) -> Ordering {
    match (l, r) {
        (MetaValue::Int(i), MetaValue::Nat(n)) => {
            if *i < 0 {
                Ordering::Less
            } else {
                (*i as u128).cmp(n)
            }
        }
        (MetaValue::Nat(n), MetaValue::Int(i)) => {
            if *i < 0 {
                Ordering::Greater
            } else {
                n.cmp(&(*i as u128))
            }
        }
        _ => l.meta_compare(r),
    }
}

fn eval_binop(op: MetaBinOp, l: MetaValue, r: MetaValue) -> MetaValue {
    match op {
        MetaBinOp::Eq => MetaValue::Bool(rel_meta_eq(&l, &r)),
        MetaBinOp::Ne => MetaValue::Bool(!rel_meta_eq(&l, &r)),
        MetaBinOp::Lt => MetaValue::Bool(rel_meta_cmp(&l, &r) == Ordering::Less),
        MetaBinOp::Le => MetaValue::Bool(rel_meta_cmp(&l, &r) != Ordering::Greater),
        MetaBinOp::Gt => MetaValue::Bool(rel_meta_cmp(&l, &r) == Ordering::Greater),
        MetaBinOp::Ge => MetaValue::Bool(rel_meta_cmp(&l, &r) != Ordering::Less),
        MetaBinOp::And => MetaValue::Bool(
            matches!(l, MetaValue::Bool(true)) && matches!(r, MetaValue::Bool(true)),
        ),
        MetaBinOp::Or => MetaValue::Bool(
            matches!(l, MetaValue::Bool(true)) || matches!(r, MetaValue::Bool(true)),
        ),
        MetaBinOp::Add => match (l, r) {
            (MetaValue::Int(a), MetaValue::Int(b)) => MetaValue::Int(a.saturating_add(b)),
            (MetaValue::Nat(a), MetaValue::Nat(b)) => MetaValue::Nat(a.saturating_add(b)),
            _ => MetaValue::Int(0),
        },
        MetaBinOp::Sub => match (l, r) {
            (MetaValue::Int(a), MetaValue::Int(b)) => MetaValue::Int(a.saturating_sub(b)),
            (MetaValue::Nat(a), MetaValue::Nat(b)) => MetaValue::Nat(a.saturating_sub(b)),
            _ => MetaValue::Int(0),
        },
        MetaBinOp::Mul => match (l, r) {
            (MetaValue::Int(a), MetaValue::Int(b)) => MetaValue::Int(a.saturating_mul(b)),
            (MetaValue::Nat(a), MetaValue::Nat(b)) => MetaValue::Nat(a.saturating_mul(b)),
            _ => MetaValue::Int(0),
        },
        MetaBinOp::Concat => match (l, r) {
            (MetaValue::String(a), MetaValue::String(b)) => MetaValue::String(format!("{a}{b}")),
            (MetaValue::List(mut a), MetaValue::List(b)) => {
                a.extend(b);
                MetaValue::List(a)
            }
            _ => MetaValue::Unit,
        },
    }
}

#[crate::grows_stack]
fn match_meta_pat(pat: &MetaPat, val: &MetaValue, env: &mut HashMap<VarId, BindVal>) -> bool {
    match pat {
        MetaPat::Wild => true,
        MetaPat::Var(v) => {
            env.insert(*v, BindVal::Val(val.clone()));
            true
        }
        MetaPat::Bool(b) => matches!(val, MetaValue::Bool(x) if x == b),
        MetaPat::Int(i) => matches!(val, MetaValue::Int(x) if x == i),
        MetaPat::Str(s) => matches!(val, MetaValue::String(x) if x == s),
        MetaPat::Sym(s) => matches!(val, MetaValue::Symbol(x) if x == s),
        MetaPat::Tuple(ps) => {
            if let MetaValue::Tuple(vs) = val {
                ps.len() == vs.len()
                    && ps
                        .iter()
                        .zip(vs.iter())
                        .all(|(p, v)| match_meta_pat(p, v, env))
            } else {
                false
            }
        }
        MetaPat::Con { ctor, args } => match val {
            MetaValue::Adt {
                ctor: vc, fields, ..
            } if vc == ctor && args.len() == fields.len() => args
                .iter()
                .zip(fields.iter())
                .all(|(p, f)| match_meta_pat(p, f, env)),
            MetaValue::Option(None) if ctor == "None" && args.is_empty() => true,
            MetaValue::Option(Some(inner)) if ctor == "Some" && args.len() == 1 => {
                match_meta_pat(&args[0], inner, env)
            }
            _ => false,
        },
    }
}

fn eval_builtin_meta_fn(name: &str, args: &[MetaValue]) -> Option<MetaValue> {
    match name {
        "length" if args.len() == 1 => match &args[0] {
            MetaValue::List(xs) => Some(MetaValue::Nat(xs.len() as u128)),
            MetaValue::Set(xs) => Some(MetaValue::Nat(xs.len() as u128)),
            MetaValue::String(s) => Some(MetaValue::Nat(s.len() as u128)),
            MetaValue::Bytes(bs) => Some(MetaValue::Nat(bs.len() as u128)),
            _ => None,
        },
        "null" if args.len() == 1 => match &args[0] {
            MetaValue::List(xs) => Some(MetaValue::Bool(xs.is_empty())),
            MetaValue::Set(xs) => Some(MetaValue::Bool(xs.is_empty())),
            MetaValue::String(s) => Some(MetaValue::Bool(s.is_empty())),
            MetaValue::Bytes(bs) => Some(MetaValue::Bool(bs.is_empty())),
            _ => None,
        },
        "Some" if args.len() == 1 => Some(MetaValue::Option(Some(Box::new(args[0].clone())))),
        "None" | "Nothing" if args.is_empty() => Some(MetaValue::Option(None)),
        "TrueBranch" if args.is_empty() => Some(MetaValue::Adt {
            ctor: "TrueBranch".into(),
            tag: 0,
            fields: Vec::new(),
        }),
        "FalseBranch" if args.is_empty() => Some(MetaValue::Adt {
            ctor: "FalseBranch".into(),
            tag: 1,
            fields: Vec::new(),
        }),
        "CtorBranch" if args.len() == 1 => Some(MetaValue::Adt {
            ctor: "CtorBranch".into(),
            tag: 2,
            fields: vec![args[0].clone()],
        }),
        "FieldContent" if args.len() == 2 => Some(MetaValue::Adt {
            ctor: "FieldContent".into(),
            tag: 0,
            fields: args.to_vec(),
        }),
        "CtorArgContent" if args.len() == 2 => Some(MetaValue::Adt {
            ctor: "CtorArgContent".into(),
            tag: 1,
            fields: args.to_vec(),
        }),
        "ListElem" if args.is_empty() => Some(MetaValue::Adt {
            ctor: "ListElem".into(),
            tag: 2,
            fields: Vec::new(),
        }),
        "MapKey" if args.is_empty() => Some(MetaValue::Adt {
            ctor: "MapKey".into(),
            tag: 3,
            fields: Vec::new(),
        }),
        "MapValue" if args.is_empty() => Some(MetaValue::Adt {
            ctor: "MapValue".into(),
            tag: 4,
            fields: Vec::new(),
        }),
        "ClosureCapture" if args.len() == 1 => Some(MetaValue::Adt {
            ctor: "ClosureCapture".into(),
            tag: 5,
            fields: args.to_vec(),
        }),
        "MutCell" if args.is_empty() => Some(MetaValue::Adt {
            ctor: "MutCell".into(),
            tag: 6,
            fields: Vec::new(),
        }),
        "Node.Expr" | "Node/Expr" if args.len() == 1 => Some(MetaValue::Adt {
            ctor: "Node.Expr".into(),
            tag: 0,
            fields: args.to_vec(),
        }),
        "Node.ReturnOf" | "Node/ReturnOf" if args.len() == 1 => Some(MetaValue::Adt {
            ctor: "Node.ReturnOf".into(),
            tag: 1,
            fields: args.to_vec(),
        }),
        "Node.CallResult" | "Node/CallResult" if args.len() == 1 => Some(MetaValue::Adt {
            ctor: "Node.CallResult".into(),
            tag: 2,
            fields: args.to_vec(),
        }),
        "Node.Param" | "Node/Param" if args.len() == 2 => Some(MetaValue::Adt {
            ctor: "Node.Param".into(),
            tag: 3,
            fields: args.to_vec(),
        }),
        "singleton" | "set-singleton" if args.len() == 1 => Some(MetaValue::set(vec![args[0].clone()])),
        "empty-set" => Some(MetaValue::Set(Vec::new())),
        "set-union" if args.len() == 2 => {
            if let (MetaValue::Set(a), MetaValue::Set(b)) = (&args[0], &args[1]) {
                let mut combined = a.clone();
                combined.extend(b.iter().cloned());
                Some(MetaValue::set(combined))
            } else {
                None
            }
        }
        "bool-or" if args.len() == 2 => Some(MetaValue::Bool(
            matches!(args[0], MetaValue::Bool(true)) || matches!(args[1], MetaValue::Bool(true)),
        )),
        "min" if args.len() == 2 => {
            if args[0].meta_compare(&args[1]) != Ordering::Greater {
                Some(args[0].clone())
            } else {
                Some(args[1].clone())
            }
        }
        "max" if args.len() == 2 => {
            if args[0].meta_compare(&args[1]) != Ordering::Less {
                Some(args[0].clone())
            } else {
                Some(args[1].clone())
            }
        }
        _ => None,
    }
}

fn collect_scanned_tables_with_mats(
    plan: &RelPlan,
    mats: &HashMap<u32, RelPlan>,
) -> Vec<TableId> {
    let mut out = Vec::new();
    let mut visited_mats: HashSet<u32> = HashSet::new();
    #[crate::grows_stack]
    fn rec(
        p: &RelPlan,
        mats: &HashMap<u32, RelPlan>,
        visited_mats: &mut HashSet<u32>,
        out: &mut Vec<TableId>,
    ) {
        match p {
            RelPlan::Scan { table, .. } | RelPlan::LatticeProbe { table, .. } => out.push(*table),
            RelPlan::HashJoin {
                left, right_table, ..
            } => {
                rec(left, mats, visited_mats, out);
                out.push(*right_table);
            }
            RelPlan::CrossJoin { left, right } => {
                rec(left, mats, visited_mats, out);
                rec(right, mats, visited_mats, out);
            }
            RelPlan::WcojJoin { relations, .. } => {
                for r in relations {
                    out.push(r.table);
                }
            }
            RelPlan::Filter { input, .. }
            | RelPlan::Let { input, .. }
            | RelPlan::FlatMap { input, .. }
            | RelPlan::GroupBy { input, .. }
            | RelPlan::SortBy { input, .. }
            | RelPlan::ToList { input, .. }
            | RelPlan::EmitTable { input, .. }
            | RelPlan::JoinLattice { input, .. } => rec(input, mats, visited_mats, out),
            RelPlan::Reach { edge_plan, .. } => rec(edge_plan, mats, visited_mats, out),
            RelPlan::SemiJoin { input, subplan } | RelPlan::AntiJoin { input, subplan, .. } => {
                rec(input, mats, visited_mats, out);
                rec(subplan, mats, visited_mats, out);
            }
            RelPlan::ShortestWitness { table, .. } => out.push(*table),
            RelPlan::MaterializeRef { mat_id, .. } => {
                if visited_mats.insert(*mat_id) {
                    if let Some(sub) = mats.get(mat_id) {
                        rec(sub, mats, visited_mats, out);
                    }
                }
            }
            RelPlan::Empty | RelPlan::UnitRow => {}
        }
    }
    rec(plan, mats, &mut visited_mats, &mut out);
    out
}

fn can_run_parallel_plan(plan: &RelPlan) -> bool {
    match plan {
        RelPlan::EmitTable { input, row_expr, .. } => {
            is_parallel_safe_query(input) && is_parallel_safe_expr(row_expr)
        }
        RelPlan::JoinLattice {
            input,
            key_expr,
            val_expr,
            ..
        } => {
            is_parallel_safe_query(input)
                && is_parallel_safe_expr(key_expr)
                && is_parallel_safe_expr(val_expr)
        }
        _ => false,
    }
}

#[crate::grows_stack]
fn is_parallel_safe_query(plan: &RelPlan) -> bool {
    match plan {
        RelPlan::Scan { filters, .. } => filters.iter().all(is_parallel_safe_expr),
        RelPlan::HashJoin {
            left,
            left_keys,
            right_filters,
            ..
        } => {
            is_parallel_safe_query(left)
                && left_keys.iter().all(is_parallel_safe_expr)
                && right_filters.iter().all(is_parallel_safe_expr)
        }
        RelPlan::Filter { input, pred } => {
            is_parallel_safe_query(input) && is_parallel_safe_expr(pred)
        }
        RelPlan::Let { input, expr, .. } => {
            is_parallel_safe_query(input) && is_parallel_safe_expr(expr)
        }
        _ => false,
    }
}

#[crate::grows_stack]
fn is_parallel_safe_expr(expr: &MetaExpr) -> bool {
    match expr {
        MetaExpr::CallFn { fn_name, args } => {
            matches!(
                fn_name.as_str(),
                "singleton" | "set-singleton" | "empty-set" | "set-union" | "bool-or" | "min" | "max"
            ) && args.iter().all(is_parallel_safe_expr)
        }
        MetaExpr::Any(_) | MetaExpr::None(_) | MetaExpr::Count(_) => false,
        MetaExpr::FieldProj { base, .. } => is_parallel_safe_expr(base),
        MetaExpr::Tuple(xs) | MetaExpr::List(xs) => xs.iter().all(is_parallel_safe_expr),
        MetaExpr::Record { fields, .. } => fields.iter().all(|(_, e)| is_parallel_safe_expr(e)),
        MetaExpr::BinOp { lhs, rhs, .. } => {
            is_parallel_safe_expr(lhs) && is_parallel_safe_expr(rhs)
        }
        MetaExpr::UnaryOp { arg, .. } => is_parallel_safe_expr(arg),
        MetaExpr::If {
            cond,
            then_br,
            else_br,
        } => {
            is_parallel_safe_expr(cond)
                && is_parallel_safe_expr(then_br)
                && is_parallel_safe_expr(else_br)
        }
        MetaExpr::Case { scrut, alts } => {
            is_parallel_safe_expr(scrut) && alts.iter().all(|(_, b)| is_parallel_safe_expr(b))
        }
        MetaExpr::ShortestWitness { .. } => false,
        _ => true,
    }
}

#[crate::grows_stack]
fn plan_reads_table(plan: &RelPlan, tid: TableId) -> bool {
    match plan {
        RelPlan::Scan { table, .. } | RelPlan::LatticeProbe { table, .. } => *table == tid,
        RelPlan::HashJoin {
            left, right_table, ..
        } => *right_table == tid || plan_reads_table(left, tid),
        RelPlan::CrossJoin { left, right } => {
            plan_reads_table(left, tid) || plan_reads_table(right, tid)
        }
        RelPlan::Filter { input, .. }
        | RelPlan::Let { input, .. }
        | RelPlan::FlatMap { input, .. }
        | RelPlan::GroupBy { input, .. }
        | RelPlan::SortBy { input, .. }
        | RelPlan::ToList { input, .. }
        | RelPlan::EmitTable { input, .. }
        | RelPlan::JoinLattice { input, .. } => plan_reads_table(input, tid),
        RelPlan::SemiJoin { input, subplan } | RelPlan::AntiJoin { input, subplan, .. } => {
            plan_reads_table(input, tid) || plan_reads_table(subplan, tid)
        }
        RelPlan::WcojJoin { relations, .. } => relations.iter().any(|r| r.table == tid),
        RelPlan::Reach { edge_plan, .. } => plan_reads_table(edge_plan, tid),
        RelPlan::ShortestWitness { table, .. } => *table == tid,
        RelPlan::Empty | RelPlan::UnitRow | RelPlan::MaterializeRef { .. } => false,
    }
}

#[cfg(not(target_os = "wasi"))]
struct ReadOnlyEvalCtx<'a> {
    registry: &'a TableRegistry,
    interner: &'a TwoTierInterner,
    tables: &'a HashMap<TableId, FlatTable>,
    lattices: &'a HashMap<TableId, LatticeStore>,
    csr_indices: &'a HashMap<(TableId, usize), DenseCsrIndex>,
    deltas: &'a HashMap<TableId, FlatTable>,
    delta_tid: Option<TableId>,
    delta_slice: Option<(usize, usize)>,
    materialized: &'a HashMap<u32, Vec<MetaValue>>,
}

#[cfg(not(target_os = "wasi"))]
impl<'a> ReadOnlyEvalCtx<'a> {
    fn eval_rule_readonly(
        &self,
        rule: &CompiledRulePlan,
        out: &mut PendingOutputs,
    ) -> Result<(), EvalError> {
        let _ = self.materialized;
        match &rule.plan {
            RelPlan::EmitTable {
                input,
                target,
                row_expr,
                ..
            } => {
                let rows = self.eval_query_ro(input)?;
                for (deps, env) in rows {
                    let v = self.eval_expr_ro(row_expr, &env)?;
                    let cols = self.unpack_row(*target, v);
                    out.table_rows.push((*target, cols, rule.id, deps));
                }
                Ok(())
            }
            RelPlan::JoinLattice {
                input,
                target,
                key_expr,
                val_expr,
                ..
            } => {
                let rows = self.eval_query_ro(input)?;
                for (deps, env) in rows {
                    let kv = self.eval_expr_ro(key_expr, &env)?;
                    let vv = self.eval_expr_ro(val_expr, &env)?;
                    let key_cols = self.unpack_key_for_lattice(*target, kv);
                    out.lattice_writes.push((*target, key_cols, vv, rule.id, deps));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn lattice_record_for_row(
        &self,
        table: TableId,
        key_words: &[u32],
        val: MetaValue,
    ) -> MetaValue {
        if let Some(schema) = self.registry.get_by_id(table) {
            let mut fields = Vec::with_capacity(schema.columns.len());
            for (i, c) in schema.columns.iter().enumerate() {
                let fv = if i < key_words.len() {
                    self.interner
                        .resolve_value(key_words[i])
                        .cloned()
                        .unwrap_or(MetaValue::Unit)
                } else if i == key_words.len() {
                    val.clone()
                } else {
                    MetaValue::Unit
                };
                fields.push((c.name.clone(), fv));
            }
            MetaValue::Record { fields }
        } else {
            MetaValue::Unit
        }
    }

    fn eval_query_ro(&self, plan: &RelPlan) -> Result<Vec<(Vec<FactRef>, HashMap<VarId, BindVal>)>, EvalError> {
        self.eval_query_ro_with(plan, self.delta_tid, self.delta_slice)
    }

    #[crate::grows_stack]
    fn eval_query_ro_with(
        &self,
        plan: &RelPlan,
        active_delta_tid: Option<TableId>,
        active_delta_slice: Option<(usize, usize)>,
    ) -> Result<Vec<(Vec<FactRef>, HashMap<VarId, BindVal>)>, EvalError> {
        match plan {
            RelPlan::Scan {
                table,
                delta,
                bind,
                filters,
                ..
            } => {
                let is_delta = *delta || active_delta_tid == Some(*table);
                if self.tables.get(table).is_none() {
                    if let Some(lat) = self.lattices.get(table) {
                        let mut out = Vec::new();
                        if is_delta {
                            if let Some(dtbl) = self.deltas.get(table) {
                                let (lo, hi) = if active_delta_tid == Some(*table) {
                                    active_delta_slice.unwrap_or((0, dtbl.row_count))
                                } else {
                                    (0, dtbl.row_count)
                                };
                                for r in lo..hi.min(dtbl.row_count) {
                                    let kw = dtbl.row(r);
                                    let val = lat.lookup_val(self.interner, kw);
                                    if matches!(val, MetaValue::Bottom) {
                                        continue;
                                    }
                                    let rec = self.lattice_record_for_row(*table, kw, val);
                                    let mut env = HashMap::new();
                                    env.insert(*bind, BindVal::Val(rec));
                                    let mut ok = true;
                                    for f in filters {
                                        if !matches!(self.eval_expr_ro(f, &env)?, MetaValue::Bool(true)) {
                                            ok = false;
                                            break;
                                        }
                                    }
                                    if ok {
                                        out.push((
                                            vec![FactRef {
                                                table: *table,
                                                row_id: r as u32,
                                                span: Span::new(0, 0),
                                            }],
                                            env,
                                        ));
                                    }
                                }
                                return Ok(out);
                            }
                        }
                        let total_keys = lat.key_count();
                        let (lo, hi) = if active_delta_tid == Some(*table) {
                            active_delta_slice.unwrap_or((0, total_keys))
                        } else {
                            (0, total_keys)
                        };
                        for kid in lo..hi.min(total_keys) {
                            let val = lat.get_by_key_id(self.interner, kid);
                            if matches!(val, MetaValue::Bottom) {
                                continue;
                            }
                            let kw = lat.keys_table.row(kid);
                            let rec = self.lattice_record_for_row(*table, kw, val);
                            let mut env = HashMap::new();
                            env.insert(*bind, BindVal::Val(rec));
                            let mut ok = true;
                            for f in filters {
                                if !matches!(self.eval_expr_ro(f, &env)?, MetaValue::Bool(true)) {
                                    ok = false;
                                    break;
                                }
                            }
                            if ok {
                                out.push((
                                    vec![FactRef {
                                        table: *table,
                                        row_id: kid as u32,
                                        span: Span::new(0, 0),
                                    }],
                                    env,
                                ));
                            }
                        }
                        return Ok(out);
                    }
                }
                let tbl_opt = if is_delta {
                    self.deltas.get(table).or_else(|| self.tables.get(table))
                } else {
                    self.tables.get(table)
                };
                let Some(tbl) = tbl_opt else {
                    return Ok(Vec::new());
                };
                let (lo, hi) = if active_delta_tid == Some(*table) {
                    active_delta_slice.unwrap_or((0, tbl.row_count))
                } else {
                    (0, tbl.row_count)
                };
                let mut out = Vec::new();
                for r in lo..hi.min(tbl.row_count) {
                    let mut env = HashMap::new();
                    env.insert(
                        *bind,
                        BindVal::Row {
                            table: *table,
                            _row_id: r as u32,
                            words: tbl.row(r).to_vec(),
                        },
                    );
                    let mut ok = true;
                    for f in filters {
                        if !matches!(self.eval_expr_ro(f, &env)?, MetaValue::Bool(true)) {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        out.push((
                            vec![FactRef {
                                table: *table,
                                row_id: r as u32,
                                span: Span::new(0, 0),
                            }],
                            env,
                        ));
                    }
                }
                Ok(out)
            }
            RelPlan::HashJoin {
                left,
                left_keys,
                right_table,
                right_scope: _,
                right_delta,
                right_keys,
                right_filters,
                bind_right,
            } => {
                let Some(schema) = self.registry.get_by_id(*right_table) else {
                    return Ok(Vec::new());
                };
                let right_cols: Vec<usize> = right_keys
                    .iter()
                    .filter_map(|fp| fp.0.first().and_then(|c| schema.col_index(c)))
                    .collect();

                // Exact non-overlapping semi-naive passes in parallel ReadOnlyEvalCtx:
                // - Pass 1 (if `left` reads `right_table` == `active_delta_tid`):
                //     `(Delta_L[lo..hi] join Total_R)`
                // - Pass 2 (when `!*right_delta && active_delta_tid == Some(*right_table)`):
                //     `(Total_L join Delta_R[lo..hi])`
                // Avoids dropping `(Delta_L join Old_R)` / `(Old_L join Delta_R)` in self-joins
                // and avoids duplicating rows across worker threads when `!left_reads_delta`.
                let mut passes: Vec<(Option<TableId>, Option<(usize, usize)>, bool)> = Vec::new();
                if !*right_delta
                    && active_delta_tid == Some(*right_table)
                    && self.deltas.get(right_table).is_some_and(|d| !d.is_empty())
                {
                    if plan_reads_table(left, *right_table) {
                        passes.push((active_delta_tid, active_delta_slice, false));
                    }
                    passes.push((None, None, true));
                } else {
                    passes.push((active_delta_tid, active_delta_slice, *right_delta));
                }

                let mut out = Vec::new();
                for (left_dtid, left_dslice, use_right_delta) in passes {
                    let ls = self.eval_query_ro_with(left, left_dtid, left_dslice)?;
                    if ls.is_empty() {
                        continue;
                    }
                    if self.tables.get(right_table).is_none() {
                        if let Some(lat) = self.lattices.get(right_table) {
                            let mut lat_rows: Vec<(u32, MetaValue, Vec<MetaValue>)> = Vec::new();
                            if use_right_delta {
                                if let Some(dtbl) = self.deltas.get(right_table) {
                                    let (lo, hi) = if active_delta_tid == Some(*right_table) {
                                        active_delta_slice.unwrap_or((0, dtbl.row_count))
                                    } else {
                                        (0, dtbl.row_count)
                                    };
                                    for r in lo..hi.min(dtbl.row_count) {
                                        let kw = dtbl.row(r);
                                        let val = lat.lookup_val(self.interner, kw);
                                        if matches!(val, MetaValue::Bottom) {
                                            continue;
                                        }
                                        let rec = self.lattice_record_for_row(*right_table, kw, val.clone());
                                        let mut col_vals: Vec<MetaValue> = kw
                                            .iter()
                                            .map(|&w| {
                                                self.interner
                                                    .resolve_value(w)
                                                    .cloned()
                                                    .unwrap_or(MetaValue::Unit)
                                            })
                                            .collect();
                                        col_vals.push(val);
                                        lat_rows.push((r as u32, rec, col_vals));
                                    }
                                }
                            } else {
                                for kid in 0..lat.key_count() {
                                    let val = lat.get_by_key_id(self.interner, kid);
                                    if matches!(val, MetaValue::Bottom) {
                                        continue;
                                    }
                                    let kw = lat.keys_table.row(kid);
                                    let rec = self.lattice_record_for_row(*right_table, kw, val.clone());
                                    let mut col_vals: Vec<MetaValue> = kw
                                        .iter()
                                        .map(|&w| {
                                            self.interner
                                                .resolve_value(w)
                                                .cloned()
                                                .unwrap_or(MetaValue::Unit)
                                        })
                                        .collect();
                                    col_vals.push(val);
                                    lat_rows.push((kid as u32, rec, col_vals));
                                }
                            }
                            for (ld, le) in ls {
                                let mut lk_vals = Vec::with_capacity(left_keys.len());
                                for lk in left_keys {
                                    lk_vals.push(self.eval_expr_ro(lk, &le)?);
                                }
                                for (rid, rec, col_vals) in &lat_rows {
                                    let matched = right_cols.iter().zip(lk_vals.iter()).all(|(&c, lv)| {
                                        col_vals
                                            .get(c)
                                            .is_some_and(|rv| crate::meta_tables::rel_meta_eq(lv, rv))
                                    });
                                    if !matched {
                                        continue;
                                    }
                                    let mut env = le.clone();
                                    env.insert(*bind_right, BindVal::Val(rec.clone()));
                                    let mut ok = true;
                                    for f in right_filters {
                                        if !matches!(self.eval_expr_ro(f, &env)?, MetaValue::Bool(true)) {
                                            ok = false;
                                            break;
                                        }
                                    }
                                    if ok {
                                        let mut deps = ld.clone();
                                        deps.push(FactRef {
                                            table: *right_table,
                                            row_id: *rid,
                                            span: Span::new(0, 0),
                                        });
                                        out.push((deps, env));
                                    }
                                }
                            }
                            continue;
                        }
                    }

                    let tbl_opt = if use_right_delta {
                        self.deltas.get(right_table).or_else(|| self.tables.get(right_table))
                    } else {
                        self.tables.get(right_table)
                    };
                    let Some(tbl) = tbl_opt else {
                        continue;
                    };
                    let (r_lo, r_hi) = if use_right_delta && active_delta_tid == Some(*right_table) {
                        active_delta_slice.unwrap_or((0, tbl.row_count))
                    } else {
                        (0, tbl.row_count)
                    };
                    let r_hi = r_hi.min(tbl.row_count);
                    let use_full_csr = !use_right_delta && r_lo == 0 && r_hi == tbl.row_count;
                    // Build a local hash index over `(r_lo..r_hi)` when not using the pre-built CSR
                    // so `Total_L join Delta_R[lo..hi]` stays O(|Total_L| + |Delta_R|) instead of quadratic.
                    let slice_index_1col: Option<HashMap<u32, Vec<u32>>> =
                        if !use_full_csr && right_cols.len() == 1 {
                            let c = right_cols[0];
                            let mut idx: HashMap<u32, Vec<u32>> =
                                HashMap::with_capacity(r_hi.saturating_sub(r_lo));
                            for r in r_lo..r_hi {
                                idx.entry(tbl.row(r)[c]).or_default().push(r as u32);
                            }
                            Some(idx)
                        } else {
                            None
                        };

                    for (ld, le) in ls {
                        let mut probe_alts: Vec<Vec<u32>> = Vec::with_capacity(left_keys.len());
                        for (ki, lk) in left_keys.iter().enumerate() {
                            let kv = self.eval_expr_ro(lk, &le)?;
                            let col_ty = right_cols
                                .get(ki)
                                .and_then(|&c| schema.columns.get(c))
                                .map(|cs| &cs.col_type);
                            probe_alts.push(probe_ids_for_col(self.interner, &kv, col_ty));
                        }
                        if probe_alts.iter().any(Vec::is_empty) {
                            continue;
                        }
                        let cands: Vec<u32> = if use_full_csr && right_cols.len() == 1 && probe_alts.len() == 1 {
                            let mut seen_rids = HashSet::new();
                            let mut hits = Vec::new();
                            for &pw in &probe_alts[0] {
                                if let Some(csr) = self.csr_indices.get(&(*right_table, right_cols[0])) {
                                    for &rid in csr.lookup(pw) {
                                        if seen_rids.insert(rid) {
                                            hits.push(rid);
                                        }
                                    }
                                } else {
                                    for r in 0..tbl.row_count {
                                        if tbl.row(r)[right_cols[0]] == pw && seen_rids.insert(r as u32) {
                                            hits.push(r as u32);
                                        }
                                    }
                                }
                            }
                            hits
                        } else if let Some(idx) = &slice_index_1col {
                            let mut seen_rids = HashSet::new();
                            let mut hits = Vec::new();
                            for &pw in &probe_alts[0] {
                                if let Some(rids) = idx.get(&pw) {
                                    for &rid in rids {
                                        if seen_rids.insert(rid) {
                                            hits.push(rid);
                                        }
                                    }
                                }
                            }
                            hits
                        } else {
                            (r_lo..r_hi)
                                .filter(|&r| {
                                    let row = tbl.row(r);
                                    right_cols
                                        .iter()
                                        .zip(probe_alts.iter())
                                        .all(|(&c, alts)| row.get(c).is_some_and(|w| alts.contains(w)))
                                })
                                .map(|r| r as u32)
                                .collect()
                        };
                        for rid in cands {
                            let mut env = le.clone();
                            env.insert(
                                *bind_right,
                                BindVal::Row {
                                    table: *right_table,
                                    _row_id: rid,
                                    words: tbl.row(rid as usize).to_vec(),
                                },
                            );
                            let mut ok = true;
                            for f in right_filters {
                                if !matches!(self.eval_expr_ro(f, &env)?, MetaValue::Bool(true)) {
                                    ok = false;
                                    break;
                                }
                            }
                            if ok {
                                let mut deps = ld.clone();
                                deps.push(FactRef {
                                    table: *right_table,
                                    row_id: rid,
                                    span: Span::new(0, 0),
                                });
                                out.push((deps, env));
                            }
                        }
                    }
                }
                Ok(out)
            }
            RelPlan::Filter { input, pred } => {
                let rows = self.eval_query_ro_with(input, active_delta_tid, active_delta_slice)?;
                let mut out = Vec::new();
                for (deps, env) in rows {
                    if matches!(self.eval_expr_ro(pred, &env)?, MetaValue::Bool(true)) {
                        out.push((deps, env));
                    }
                }
                Ok(out)
            }
            RelPlan::Let { input, bind, expr } => {
                let rows = self.eval_query_ro_with(input, active_delta_tid, active_delta_slice)?;
                let mut out = Vec::with_capacity(rows.len());
                for (deps, mut env) in rows {
                    let v = self.eval_expr_ro(expr, &env)?;
                    env.insert(*bind, BindVal::Val(v));
                    out.push((deps, env));
                }
                Ok(out)
            }
            _ => Ok(Vec::new()),
        }
    }

    #[crate::grows_stack]
    fn eval_expr_ro(&self, expr: &MetaExpr, env: &HashMap<VarId, BindVal>) -> Result<MetaValue, EvalError> {
        match expr {
            MetaExpr::Var(v) => Ok(match env.get(v) {
                Some(BindVal::Val(val)) => val.clone(),
                Some(BindVal::Row { table, words, .. }) => {
                    if let Some(schema) = self.registry.get_by_id(*table) {
                        MetaValue::Record {
                            fields: schema
                                .columns
                                .iter()
                                .zip(words.iter())
                                .map(|(c, &w)| {
                                    (
                                        c.name.clone(),
                                        self.interner
                                            .resolve_value(w)
                                            .cloned()
                                            .unwrap_or(MetaValue::Unit),
                                    )
                                })
                                .collect(),
                        }
                    } else {
                        MetaValue::Unit
                    }
                }
                None => MetaValue::Unit,
            }),
            MetaExpr::LitBool(b) => Ok(MetaValue::Bool(*b)),
            MetaExpr::LitInt(i) => Ok(MetaValue::Int(*i)),
            MetaExpr::LitNat(n) => Ok(MetaValue::Nat(*n)),
            MetaExpr::LitStr(s) => Ok(MetaValue::String(s.clone())),
            MetaExpr::LitSym(s) => Ok(MetaValue::Symbol(s.clone())),
            MetaExpr::LitUnit => Ok(MetaValue::Unit),
            MetaExpr::FieldProj { base, field } => {
                if let MetaExpr::Var(v) = base.as_ref() {
                    if let Some(BindVal::Row { table, words, .. }) = env.get(v) {
                        if let Some(schema) = self.registry.get_by_id(*table) {
                            if let Some(ci) = schema.col_index(field) {
                                if let Some(&w) = words.get(ci) {
                                    return Ok(self
                                        .interner
                                        .resolve_value(w)
                                        .cloned()
                                        .unwrap_or(MetaValue::Unit));
                                }
                            }
                        }
                    }
                }
                let bv = self.eval_expr_ro(base, env)?;
                match bv {
                    MetaValue::Record { fields } => Ok(fields
                        .into_iter()
                        .find(|(n, _)| n == field)
                        .map(|(_, v)| v)
                        .unwrap_or(MetaValue::Unit)),
                    _ => Ok(MetaValue::Unit),
                }
            }
            MetaExpr::Tuple(xs) => {
                let mut out = Vec::with_capacity(xs.len());
                for x in xs {
                    out.push(self.eval_expr_ro(x, env)?);
                }
                Ok(MetaValue::Tuple(out))
            }
            MetaExpr::List(xs) => {
                let mut out = Vec::with_capacity(xs.len());
                for x in xs {
                    out.push(self.eval_expr_ro(x, env)?);
                }
                Ok(MetaValue::List(out))
            }
            MetaExpr::Record { fields, .. } => {
                let mut out = Vec::with_capacity(fields.len());
                for (n, e) in fields {
                    out.push((n.clone(), self.eval_expr_ro(e, env)?));
                }
                Ok(MetaValue::Record { fields: out })
            }
            MetaExpr::BinOp { op, lhs, rhs } => {
                let lv = self.eval_expr_ro(lhs, env)?;
                let rv = self.eval_expr_ro(rhs, env)?;
                Ok(eval_binop(*op, lv, rv))
            }
            MetaExpr::UnaryOp { op, arg } => {
                let av = self.eval_expr_ro(arg, env)?;
                Ok(match op {
                    MetaUnaryOp::Not => MetaValue::Bool(!matches!(av, MetaValue::Bool(true))),
                    MetaUnaryOp::Neg => match av {
                        MetaValue::Int(i) => MetaValue::Int(-i),
                        other => other,
                    },
                    MetaUnaryOp::Show => MetaValue::String(format!("{av:?}")),
                    MetaUnaryOp::Len => match av {
                        MetaValue::List(xs) | MetaValue::Set(xs) | MetaValue::Tuple(xs) => {
                            MetaValue::Nat(xs.len() as u128)
                        }
                        MetaValue::String(s) => MetaValue::Nat(s.len() as u128),
                        _ => MetaValue::Nat(0),
                    },
                })
            }
            MetaExpr::If {
                cond,
                then_br,
                else_br,
            } => {
                let cv = self.eval_expr_ro(cond, env)?;
                if matches!(cv, MetaValue::Bool(true)) {
                    self.eval_expr_ro(then_br, env)
                } else {
                    self.eval_expr_ro(else_br, env)
                }
            }
            MetaExpr::Case { scrut, alts } => {
                let sv = self.eval_expr_ro(scrut, env)?;
                for (pat, body) in alts {
                    let mut next_env = env.clone();
                    if match_meta_pat(pat, &sv, &mut next_env) {
                        return self.eval_expr_ro(body, &next_env);
                    }
                }
                Ok(MetaValue::Unit)
            }
            MetaExpr::CallFn { fn_name, args } => {
                let mut avs = Vec::with_capacity(args.len());
                for a in args {
                    avs.push(self.eval_expr_ro(a, env)?);
                }
                Ok(eval_builtin_meta_fn(fn_name, &avs).unwrap_or(MetaValue::Unit))
            }
            _ => Ok(MetaValue::Unit),
        }
    }

    fn unpack_row(&self, table: TableId, val: MetaValue) -> Vec<MetaValue> {
        let Some(schema) = self.registry.get_by_id(table) else {
            return vec![val];
        };
        let raw = match val {
            MetaValue::Record { fields } => schema
                .columns
                .iter()
                .map(|c| {
                    fields
                        .iter()
                        .find(|(n, _)| n == &c.name)
                        .map(|(_, v)| v.clone())
                        .unwrap_or(MetaValue::Unit)
                })
                .collect(),
            MetaValue::Tuple(xs) if xs.len() == schema.columns.len() => xs,
            other => vec![other],
        };
        crate::meta_tables::canonicalize_row_for_schema(schema, &raw)
    }

    fn unpack_key_for_lattice(&self, table: TableId, val: MetaValue) -> Vec<MetaValue> {
        let key_arity = self
            .lattices
            .get(&table)
            .map(|l| l.keys_table.arity)
            .unwrap_or(1);
        match val {
            MetaValue::Tuple(xs) if xs.len() == key_arity => xs,
            other => {
                if key_arity == 1 {
                    vec![other]
                } else {
                    let mut out = vec![other];
                    out.resize(key_arity, MetaValue::Unit);
                    out
                }
            }
        }
    }
}

// ============================================================================
// 8. Separate On-Demand `explain_derivation` & `shortest_witness_bfs`
// ============================================================================

/// Separate provenance query reading `ProvenanceArena` on demand — NEVER touches `CanonicalRows`.
pub fn explain_derivation(
    engine: &MetaEngine<'_>,
    table: TableId,
    key: &[u32],
) -> Option<DerivationTrace> {
    if let Some(tbl) = engine.tables.get(&table) {
        let rid = tbl.lookup_row_id(key)?;
        let entry = engine
            .provenance
            .by_table
            .get(&table)?
            .get(rid as usize)?
            .as_ref()
            .copied()?;
        return Some(engine.provenance.resolve_entry(entry));
    }
    if let Some(lat) = engine.lattices.get(&table) {
        let kid = lat.keys_table.lookup_row_id(key)?;
        let entry = engine
            .provenance
            .lattice_entries
            .get(&(table, kid))
            .copied()?;
        return Some(engine.provenance.resolve_entry(entry));
    }
    None
}

pub fn explain_derivation_values(
    engine: &MetaEngine<'_>,
    table: TableId,
    key_vals: &[MetaValue],
) -> Option<DerivationTrace> {
    let mut words = Vec::with_capacity(key_vals.len());
    for v in key_vals {
        words.push(engine.interner.lookup_value_id(v)?);
    }
    explain_derivation(engine, table, &words)
}

fn extract_witness_span_and_message(
    engine: &MetaEngine<'_>,
    table: TableId,
    row_id: u32,
    rule_name: &str,
) -> (Span, String) {
    let table_name = engine
        .registry
        .get_by_id(table)
        .map(|s| s.canonical_name.as_str())
        .unwrap_or("table");
    let mut span = Span::new(1, 1);
    let mut detail_parts: Vec<String> = Vec::new();
    if let (Some(tbl), Some(schema)) = (engine.tables.get(&table), engine.registry.get_by_id(table)) {
        if (row_id as usize) < tbl.row_count {
            let row = tbl.row(row_id as usize);
            let mut best_priority = u8::MAX;
            for (ci, col) in schema.columns.iter().enumerate() {
                let Some(val) = row.get(ci).and_then(|&w| engine.interner.resolve_value(w)) else {
                    continue;
                };
                if let MetaValue::Span(l, c) = val {
                    if *l > 0 {
                        let prio = match col.name.as_str() {
                            "span" | "sink_span" | "via_span" => 0,
                            "source_span" | "src_span" => 2,
                            _ => 1,
                        };
                        if prio < best_priority {
                            best_priority = prio;
                            span = Span::new(*l, *c);
                        }
                    }
                }
                if matches!(
                    col.name.as_str(),
                    "message" | "label" | "path_kind" | "kind" | "source_fn" | "sink_fn" | "fn" | "caller" | "callee" | "symbol"
                ) {
                    if let Some(s) = val.as_str_like() {
                        if !s.is_empty() {
                            detail_parts.push(format!("{}={s}", col.name));
                        }
                    }
                }
            }
        }
    }
    let msg = if detail_parts.is_empty() {
        format!("{rule_name} ({table_name})")
    } else {
        format!("{rule_name} ({table_name}: {})", detail_parts.join(", "))
    };
    (span, msg)
}

/// Shortest derivation chain from base facts to `(table, start_row)` via BFS over `ProvenanceArena`,
/// returned in source -> sink order with real spans and descriptive messages.
pub fn shortest_witness_bfs(
    engine: &MetaEngine<'_>,
    table: TableId,
    start_row: u32,
) -> Vec<WitnessStep> {
    let mut visited: HashSet<(TableId, u32)> = HashSet::new();
    let mut queue: VecDeque<(TableId, u32, Vec<WitnessStep>)> = VecDeque::new();
    visited.insert((table, start_row));
    queue.push_back((table, start_row, Vec::new()));

    while let Some((cur_t, cur_r, mut path)) = queue.pop_front() {
        let entry_opt = engine
            .provenance
            .by_table
            .get(&cur_t)
            .and_then(|v| v.get(cur_r as usize))
            .and_then(|o| *o);
        let Some(entry) = entry_opt else {
            let (span, message) = extract_witness_span_and_message(engine, cur_t, cur_r, "<fact>");
            path.push(WitnessStep {
                table: cur_t,
                row_id: cur_r,
                rule: "<fact>".to_string(),
                span,
                message,
            });
            path.reverse();
            return path;
        };
        let trace = engine.provenance.resolve_entry(entry);
        let (span, message) = extract_witness_span_and_message(engine, cur_t, cur_r, &trace.rule);
        path.push(WitnessStep {
            table: cur_t,
            row_id: cur_r,
            rule: trace.rule,
            span,
            message,
        });
        if trace.inputs.is_empty() {
            path.reverse();
            return path;
        }
        for inp in trace.inputs {
            if visited.insert((inp.table, inp.row_id)) {
                queue.push_back((inp.table, inp.row_id, path.clone()));
            }
        }
    }
    Vec::new()
}

// Unused import suppression if any feature-specific helpers aren't hit
#[allow(dead_code)]
fn _touch_hash_helpers() -> u128 {
    meta_hash_128(b"")
}

// ============================================================================
// 9. Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Decl, MetaDecl};
    use crate::layout::layout;
    use crate::lexer::lex;
    use crate::meta_plan::{lower_meta_rule_decl, optimize_plan, TableStats};
    use crate::meta_stratify::{stratify_step, RuleSummary};
    use crate::meta_tables::{
        deterministic_synthetic_symbol, ColumnSchema, MetaColType, PopulationMode, TableKind,
        TableSchema, TableStep,
    };
    use crate::parser::{parse_module, FixityTable};
    use std::time::Instant;

    fn parse_rules(src: &str, registry: &TableRegistry) -> Vec<CompiledRulePlan> {
        let toks = layout(lex(src).expect("lex")).expect("layout");
        let parsed = parse_module(&toks, &FixityTable::new()).expect("parse module");
        let mut out = Vec::new();
        for (i, d) in parsed.module.decls.iter().enumerate() {
            let (attrs, inner) = match d {
                Decl::Attributed { attrs, inner } => (attrs.as_slice(), inner.as_ref()),
                other => (&[][..], other),
            };
            if let Decl::Meta(md @ (MetaDecl::Rule { .. } | MetaDecl::Lint { .. })) = inner {
                let cp = lower_meta_rule_decl(
                    RuleId(i as u32),
                    "TestMod",
                    md,
                    attrs,
                    registry,
                    TableStep::Step2ResolveDerive,
                )
                .expect("lower rule");
                out.push(cp);
            }
        }
        out
    }

    #[test]
    fn derivation_entry_is_12_bytes() {
        assert_eq!(std::mem::size_of::<DerivationEntry>(), 12);
    }

    #[test]
    fn bench_50k_row_hash_join_under_budget() {
        let mut reg = TableRegistry::with_builtins();
        let out_id = reg
            .register_schema(TableSchema {
                id: TableId(0),
                canonical_name: "local/FnCallCount".into(),
                kind: TableKind::SetTable,
                step: TableStep::Step2ResolveDerive,
                pop_mode: PopulationMode::UserDefined,
                columns: vec![
                    ColumnSchema {
                        name: "caller".into(),
                        col_type: MetaColType::Symbol,
                        index: 0,
                        indexed: true,
                    },
                    ColumnSchema {
                        name: "callee".into(),
                        col_type: MetaColType::Symbol,
                        index: 1,
                        indexed: false,
                    },
                ],
                key_columns: vec!["caller".into(), "callee".into()],
                check_constraints: Vec::new(),
                foreign_keys: Vec::new(),
                lattice: None,
                is_private: false,
                lsp_badge: None,
                exported_to_world: false,
                span: None,
            });

        let src = r#"meta rule joined-calls = do
  f <- meta/functions
  c <- meta/calls { caller = f.symbol }
  insert local/FnCallCount { caller = f.symbol, callee = c.callee }
"#;
        let mut rules = parse_rules(src, &reg);
        assert_eq!(rules.len(), 1);
        let mut demand = IndexDemand::default();
        let mut stats = TableStats::default();
        let fns_id = reg.get_by_name("meta/functions").unwrap().id;
        let calls_id = reg.get_by_name("meta/calls").unwrap().id;
        stats.row_counts.insert(fns_id, 50_000);
        stats.row_counts.insert(calls_id, 50_000);
        optimize_plan(&mut rules[0], &stats, &reg, &mut demand);

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        for i in 0..50_000u32 {
            let sym = format!("Bench/fn_{i}");
            let callee = format!("Bench/callee_{}", i % 500);
            engine.insert_fact(
                fns_id,
                &[
                    MetaValue::Symbol(sym.clone()),
                    MetaValue::ModulePath("bench".into()),
                    MetaValue::String(format!("fn_{i}")),
                    MetaValue::Scheme("Unit".into()),
                    MetaValue::List(Vec::new()),
                    MetaValue::List(Vec::new()),
                    MetaValue::Bool(false),
                    MetaValue::Bool(true),
                    MetaValue::List(Vec::new()),
                    MetaValue::Span(i, 0),
                ],
            );
            engine.insert_fact(
                calls_id,
                &[
                    MetaValue::Symbol(sym),
                    MetaValue::Symbol(callee),
                    MetaValue::Bool(false),
                    MetaValue::Bool(false),
                    MetaValue::Span(i, 5),
                ],
            );
        }

        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();
        let mut eval = NoopMetaFnEvaluator;

        let t0 = Instant::now();
        engine
            .eval_program(&sg.strata, &rules, &[], &demand, &mut eval)
            .expect("eval 50k join");
        let elapsed = t0.elapsed();

        let out_tbl = engine.tables.get(&out_id).unwrap();
        assert_eq!(out_tbl.row_count, 50_000);
        assert!(
            elapsed.as_millis() < 2000,
            "50k join took {:?} (expected well within test budget)",
            elapsed
        );
    }

    #[test]
    fn const_conflict_triggers_e_meta_conflict_with_explain_derivation() {
        let mut reg = TableRegistry::with_builtins();
        let lat_id = reg
            .register_schema(TableSchema {
                id: TableId(0),
                canonical_name: "local/Tag".into(),
                kind: TableKind::Lattice,
                step: TableStep::Step2ResolveDerive,
                pop_mode: PopulationMode::UserDefined,
                columns: vec![
                    ColumnSchema {
                        name: "sym".into(),
                        col_type: MetaColType::Symbol,
                        index: 0,
                        indexed: true,
                    },
                    ColumnSchema {
                        name: "tag".into(),
                        col_type: MetaColType::String,
                        index: 1,
                        indexed: false,
                    },
                ],
                key_columns: vec!["sym".into()],
                check_constraints: Vec::new(),
                foreign_keys: Vec::new(),
                lattice: Some(LatticeSpec::new(LatticeKind::Const {
                    val_type: MetaColType::String,
                    check_conflicts: true,
                })),
                is_private: false,
                lsp_badge: None,
                exported_to_world: false,
                span: None,
            });

        let src = r#"meta rule tag-zebra = do
  f <- meta/functions
  join-cell local/Tag f.symbol "zebra"

meta rule tag-alpha = do
  f <- meta/functions
  join-cell local/Tag f.symbol "alpha"
"#;
        let rules = parse_rules(src, &reg);
        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        let fns_id = reg.get_by_name("meta/functions").unwrap().id;
        engine.insert_fact(
            fns_id,
            &[
                MetaValue::Symbol("ConflictMod/target".into()),
                MetaValue::ModulePath("conflict-mod".into()),
                MetaValue::String("target".into()),
                MetaValue::Scheme("Unit".into()),
                MetaValue::List(Vec::new()),
                MetaValue::List(Vec::new()),
                MetaValue::Bool(false),
                MetaValue::Bool(true),
                MetaValue::List(Vec::new()),
                MetaValue::Span(1, 0),
            ],
        );
        let mut eval = NoopMetaFnEvaluator;
        let err = engine
            .eval_program(&sg.strata, &rules, &[], &IndexDemand::default(), &mut eval)
            .expect_err("expected E-META-CONFLICT");

        match err {
            EvalError::ConstConflict {
                code,
                val_left,
                val_right,
                trace_left,
                trace_right,
                ..
            } => {
                assert_eq!(code, "E-META-CONFLICT");
                assert_eq!(val_left, MetaValue::String("alpha".into()));
                assert_eq!(val_right, MetaValue::String("zebra".into()));
                assert!(trace_left.is_some());
                assert!(trace_right.is_some());
                let expl = explain_derivation_values(
                    &engine,
                    lat_id,
                    &[MetaValue::Symbol("ConflictMod/target".into())],
                );
                assert!(expl.is_some());
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn widen_converges_interval_lattice_within_threshold() {
        let mut reg = TableRegistry::with_builtins();
        let lat_id = reg
            .register_schema(TableSchema {
                id: TableId(0),
                canonical_name: "local/Bounds".into(),
                kind: TableKind::Lattice,
                step: TableStep::Step2ResolveDerive,
                pop_mode: PopulationMode::UserDefined,
                columns: vec![
                    ColumnSchema {
                        name: "sym".into(),
                        col_type: MetaColType::Symbol,
                        index: 0,
                        indexed: true,
                    },
                    ColumnSchema {
                        name: "rng".into(),
                        col_type: MetaColType::Tuple(vec![
                            MetaColType::Option(Box::new(MetaColType::Int)),
                            MetaColType::Option(Box::new(MetaColType::Int)),
                        ]),
                        index: 1,
                        indexed: false,
                    },
                ],
                key_columns: vec!["sym".into()],
                check_constraints: Vec::new(),
                foreign_keys: Vec::new(),
                lattice: Some(LatticeSpec::new(LatticeKind::Interval)),
                is_private: false,
                lsp_badge: None,
                exported_to_world: false,
                span: None,
            });

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        let key = vec![engine.interner.intern_value(&MetaValue::Symbol("x".into()))];
        let _spec = LatticeSpec::new(LatticeKind::Interval);

        let mut iters = 0usize;
        for hi in 1..=50i128 {
            iters += 1;
            let inc = MetaValue::Tuple(vec![
                MetaValue::Option(Some(Box::new(MetaValue::Int(0)))),
                MetaValue::Option(Some(Box::new(MetaValue::Int(hi)))),
            ]);
            let (_, changed, _) = engine
                .lattices
                .get_mut(&lat_id)
                .unwrap()
                .join_cell(&mut engine.interner, &key, &inc);
            if iters > 1 && !changed {
                break;
            }
        }
        assert!(iters <= 10, "widen should converge in <= 10 steps, took {iters}");
        let final_val = engine
            .lattices
            .get(&lat_id)
            .unwrap()
            .lookup_val(&engine.interner, &key);
        assert_eq!(
            final_val,
            MetaValue::Tuple(vec![
                MetaValue::Option(Some(Box::new(MetaValue::Int(0)))),
                MetaValue::Option(None),
            ])
        );
    }

    #[test]
    fn nonconvergent_cap_emits_e_meta_nonconvergent() {
        let mut reg = TableRegistry::with_builtins();
        let num_id = reg
            .register_schema(TableSchema {
                id: TableId(0),
                canonical_name: "local/Nums".into(),
                kind: TableKind::SetTable,
                step: TableStep::Step2ResolveDerive,
                pop_mode: PopulationMode::UserDefined,
                columns: vec![ColumnSchema {
                    name: "n".into(),
                    col_type: MetaColType::Int,
                    index: 0,
                    indexed: true,
                }],
                key_columns: vec!["n".into()],
                check_constraints: Vec::new(),
                foreign_keys: Vec::new(),
                lattice: None,
                is_private: false,
                lsp_badge: None,
                exported_to_world: false,
                span: None,
            });

        let src = r#"infixl 6 +
(+) a b = a
#[meta-limit(iterations = 16)]
meta rule inf = do
  x <- local/Nums
  insert local/Nums { n = x.n + 1 }
"#;
        let rules = parse_rules(src, &reg);
        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        engine.insert_fact(num_id, &[MetaValue::Int(0)]);
        let mut eval = NoopMetaFnEvaluator;
        let err = engine
            .eval_program(&sg.strata, &rules, &[], &IndexDemand::default(), &mut eval)
            .expect_err("expected E-META-NONCONVERGENT");
        match err {
            EvalError::NonConvergent {
                code,
                iterations,
                last_rows,
                ..
            } => {
                assert_eq!(code, "E-META-NONCONVERGENT");
                assert_eq!(iterations, 17);
                assert_eq!(last_rows.len(), 3);
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn wcoj_three_way_cyclic_triangle_join() {
        let mut reg = TableRegistry::with_builtins();
        let e_id = reg
            .register_schema(TableSchema {
                id: TableId(0),
                canonical_name: "local/Edge".into(),
                kind: TableKind::SetTable,
                step: TableStep::Step2ResolveDerive,
                pop_mode: PopulationMode::UserDefined,
                columns: vec![
                    ColumnSchema {
                        name: "u".into(),
                        col_type: MetaColType::Nat,
                        index: 0,
                        indexed: true,
                    },
                    ColumnSchema {
                        name: "v".into(),
                        col_type: MetaColType::Nat,
                        index: 1,
                        indexed: true,
                    },
                ],
                key_columns: vec!["u".into(), "v".into()],
                check_constraints: Vec::new(),
                foreign_keys: Vec::new(),
                lattice: None,
                is_private: false,
                lsp_badge: None,
                exported_to_world: false,
                span: None,
            });

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        // Dense lollipop + 2 triangles: (0->1->2->0) and (2->3->4->2), plus noise
        let edges = vec![
            (0, 1),
            (1, 2),
            (2, 0),
            (2, 3),
            (3, 4),
            (4, 2),
            (0, 5),
            (5, 6),
        ];
        for &(u, v) in &edges {
            engine.insert_fact(e_id, &[MetaValue::Nat(u), MetaValue::Nat(v)]);
        }

        let x = VarId(100);
        let y = VarId(101);
        let z = VarId(102);
        let atoms = vec![
            WcojAtom {
                table: e_id,
                scope: MetaScope::Local,
                bind: VarId(0),
                var_cols: vec![("u".into(), x), ("v".into(), y)],
            },
            WcojAtom {
                table: e_id,
                scope: MetaScope::Local,
                bind: VarId(1),
                var_cols: vec![("u".into(), y), ("v".into(), z)],
            },
            WcojAtom {
                table: e_id,
                scope: MetaScope::Local,
                bind: VarId(2),
                var_cols: vec![("u".into(), z), ("v".into(), x)],
            },
        ];

        let got = eval_wcoj(&engine.tables, &reg, &atoms, &[x, y, z]);
        // 2 triangles x 3 rotations = 6 oriented triangles
        assert_eq!(got.len(), 6);
        let decoded: BTreeSet<(u128, u128, u128)> = got
            .iter()
            .map(|(b, _)| {
                let a = match engine.interner.resolve_value(b[0].1).unwrap() {
                    MetaValue::Nat(n) => *n,
                    _ => unreachable!(),
                };
                let bb = match engine.interner.resolve_value(b[1].1).unwrap() {
                    MetaValue::Nat(n) => *n,
                    _ => unreachable!(),
                };
                let c = match engine.interner.resolve_value(b[2].1).unwrap() {
                    MetaValue::Nat(n) => *n,
                    _ => unreachable!(),
                };
                (a, bb, c)
            })
            .collect();
        assert!(decoded.contains(&(0, 1, 2)));
        assert!(decoded.contains(&(2, 3, 4)));
    }

    #[test]
    fn reach_plus_magic_set_targeted_reachability() {
        let mut reg = TableRegistry::with_builtins();
        let out_id = reg
            .register_schema(TableSchema {
                id: TableId(0),
                canonical_name: "local/ReachOut".into(),
                kind: TableKind::SetTable,
                step: TableStep::Step2ResolveDerive,
                pop_mode: PopulationMode::UserDefined,
                columns: vec![
                    ColumnSchema {
                        name: "src".into(),
                        col_type: MetaColType::Symbol,
                        index: 0,
                        indexed: true,
                    },
                    ColumnSchema {
                        name: "dst".into(),
                        col_type: MetaColType::Symbol,
                        index: 1,
                        indexed: false,
                    },
                ],
                key_columns: vec!["src".into(), "dst".into()],
                check_constraints: Vec::new(),
                foreign_keys: Vec::new(),
                lattice: None,
                is_private: false,
                lsp_badge: None,
                exported_to_world: false,
                span: None,
            });

        let src = r#"infixr 9 +
(+) a b = a
meta rule seed-reach = do
  (s, d) <- reach+ meta/calls (Some "Seed/a") None
  insert local/ReachOut { src = s, dst = d }
"#;
        let rules = parse_rules(src, &reg);
        let calls_id = reg.get_by_name("meta/calls").unwrap().id;
        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        // Connected component from "Seed/a": a -> b -> c
        engine.insert_fact(
            calls_id,
            &[
                MetaValue::String("Seed/a".into()),
                MetaValue::String("Seed/b".into()),
                MetaValue::Bool(false),
                MetaValue::Bool(false),
                MetaValue::Span(1, 0),
            ],
        );
        engine.insert_fact(
            calls_id,
            &[
                MetaValue::String("Seed/b".into()),
                MetaValue::String("Seed/c".into()),
                MetaValue::Bool(false),
                MetaValue::Bool(false),
                MetaValue::Span(2, 0),
            ],
        );
        // Large disconnected 5,000-node component
        for i in 0..5_000u32 {
            engine.insert_fact(
                calls_id,
                &[
                    MetaValue::String(format!("Unrel/n{i}")),
                    MetaValue::String(format!("Unrel/n{}", i + 1)),
                    MetaValue::Bool(false),
                    MetaValue::Bool(false),
                    MetaValue::Span(i + 10, 0),
                ],
            );
        }

        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&sg.strata, &rules, &[], &IndexDemand::default(), &mut eval)
            .expect("magic set reach+");
        let rows = engine.table_rows_decoded(out_id);
        let dsts: BTreeSet<String> = rows
            .into_iter()
            .filter_map(|r| match r.get(1) {
                Some(MetaValue::String(s)) => Some(s.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            dsts,
            ["Seed/b", "Seed/c"].into_iter().map(str::to_string).collect()
        );
    }

    #[test]
    fn bytecode_fast_path_matches_interpretive_plan() {
        let mut reg = TableRegistry::with_builtins();
        let out_id = reg
            .register_schema(TableSchema {
                id: TableId(0),
                canonical_name: "local/Matches".into(),
                kind: TableKind::SetTable,
                step: TableStep::Step2ResolveDerive,
                pop_mode: PopulationMode::UserDefined,
                columns: vec![
                    ColumnSchema {
                        name: "sym".into(),
                        col_type: MetaColType::Symbol,
                        index: 0,
                        indexed: true,
                    },
                    ColumnSchema {
                        name: "attr".into(),
                        col_type: MetaColType::Symbol,
                        index: 1,
                        indexed: false,
                    },
                ],
                key_columns: vec!["sym".into(), "attr".into()],
                check_constraints: Vec::new(),
                foreign_keys: Vec::new(),
                lattice: None,
                is_private: false,
                lsp_badge: None,
                exported_to_world: false,
                span: None,
            });

        let src = r#"meta rule find-attr = do
  f <- meta/functions
  a <- meta/attrs { target = f.symbol, name = "route" }
  insert local/Matches { sym = f.symbol, attr = a.name }
"#;
        let mut rules = parse_rules(src, &reg);
        let mut demand = IndexDemand::default();
        optimize_plan(&mut rules[0], &TableStats::default(), &reg, &mut demand);

        let fns_id = reg.get_by_name("meta/functions").unwrap().id;
        let attrs_id = reg.get_by_name("meta/attrs").unwrap().id;

        let seed_engine = |e: &mut MetaEngine<'_>| {
            for i in 0..50u32 {
                let sym = format!("BytecodeMod/f{i}");
                e.insert_fact(
                    fns_id,
                    &[
                        MetaValue::Symbol(sym.clone()),
                        MetaValue::ModulePath("bytecode-mod".into()),
                        MetaValue::String(format!("f{i}")),
                        MetaValue::Scheme("Unit".into()),
                        MetaValue::List(Vec::new()),
                        MetaValue::List(Vec::new()),
                        MetaValue::Bool(false),
                        MetaValue::Bool(true),
                        MetaValue::List(Vec::new()),
                        MetaValue::Span(i, 0),
                    ],
                );
                let aname = if i % 5 == 0 { "route" } else { "inline" };
                e.insert_fact(
                    attrs_id,
                    &[
                        MetaValue::Symbol(sym),
                        MetaValue::String(aname.into()),
                        MetaValue::List(Vec::new()),
                        MetaValue::ModulePath("bytecode-mod".into()),
                        MetaValue::Span(i, 1),
                    ],
                );
            }
        };

        // 1) Interpretive evaluation
        let mut eng_interp = MetaEngine::new(&reg, MetaLimits::default());
        seed_engine(&mut eng_interp);
        eng_interp.build_demanded_indices(&demand);
        let mut eval = NoopMetaFnEvaluator;
        let mut pend = PendingOutputs::default();
        eng_interp
            .eval_rule_into(&rules[0], &HashMap::new(), None, &mut eval, &mut pend)
            .unwrap();
        let summaries = vec![rules[0].to_summary()];
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();
        eng_interp
            .commit_outputs(sg.strata[0].id, 1, pend, &HashMap::new(), 1_000_000)
            .unwrap();

        // 2) Bytecode VM evaluation
        let mut eng_bc = MetaEngine::new(&reg, MetaLimits::default());
        seed_engine(&mut eng_bc);
        eng_bc.build_demanded_indices(&demand);
        let bp = try_compile_bytecode(&rules[0].plan, &reg, &mut eng_bc.interner, None)
            .expect("rule must compile to BytecodeProgram");
        let mut raw_emitted = Vec::new();
        run_bytecode_program(
            &bp,
            &eng_bc.tables,
            &HashMap::new(),
            &eng_bc.csr_indices,
            &mut raw_emitted,
        );
        assert_eq!(raw_emitted.len(), 10);
        for (tid, words, _) in raw_emitted {
            eng_bc
                .tables
                .get_mut(&tid)
                .unwrap()
                .insert_row(&words);
        }

        let snap_interp = eng_interp.snapshot_canonical(out_id, MetaScope::Local);
        let snap_bc = eng_bc.snapshot_canonical(out_id, MetaScope::Local);
        assert_eq!(snap_interp.content_hash_128, snap_bc.content_hash_128);
        assert_eq!(snap_interp.row_count, 10);
    }

    #[test]
    fn parallel_semi_naive_delta_determinism_and_cleanup() {
        let mut reg = TableRegistry::with_builtins();
        let reach_id = reg
            .register_schema(TableSchema {
                id: TableId(0),
                canonical_name: "local/Transitive".into(),
                kind: TableKind::SetTable,
                step: TableStep::Step2ResolveDerive,
                pop_mode: PopulationMode::UserDefined,
                columns: vec![
                    ColumnSchema {
                        name: "src".into(),
                        col_type: MetaColType::Nat,
                        index: 0,
                        indexed: true,
                    },
                    ColumnSchema {
                        name: "dst".into(),
                        col_type: MetaColType::Nat,
                        index: 1,
                        indexed: true,
                    },
                ],
                key_columns: vec!["src".into(), "dst".into()],
                check_constraints: Vec::new(),
                foreign_keys: Vec::new(),
                lattice: None,
                is_private: false,
                lsp_badge: None,
                exported_to_world: false,
                span: None,
            });
        let edge_id = reg
            .register_schema(TableSchema {
                id: TableId(0),
                canonical_name: "local/DagEdge".into(),
                kind: TableKind::SetTable,
                step: TableStep::Step2ResolveDerive,
                pop_mode: PopulationMode::UserDefined,
                columns: vec![
                    ColumnSchema {
                        name: "u".into(),
                        col_type: MetaColType::Nat,
                        index: 0,
                        indexed: true,
                    },
                    ColumnSchema {
                        name: "v".into(),
                        col_type: MetaColType::Nat,
                        index: 1,
                        indexed: true,
                    },
                ],
                key_columns: vec!["u".into(), "v".into()],
                check_constraints: Vec::new(),
                foreign_keys: Vec::new(),
                lattice: None,
                is_private: false,
                lsp_badge: None,
                exported_to_world: false,
                span: None,
            });

        let src = r#"meta rule base = do
  e <- local/DagEdge
  insert local/Transitive { src = e.u, dst = e.v }

meta rule step = do
  t <- local/Transitive
  e <- local/DagEdge { u = t.dst }
  insert local/Transitive { src = t.src, dst = e.v }
"#;
        let mut rules = parse_rules(src, &reg);
        let mut demand = IndexDemand::default();
        for r in &mut rules {
            optimize_plan(r, &TableStats::default(), &reg, &mut demand);
        }
        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();

        let mut expected_hash: Option<u128> = None;
        for _run in 0..5 {
            let mut engine = MetaEngine::new(&reg, MetaLimits::default());
            // 20 disconnected chains of length 100 (= 1,980 edges >= PAR_DELTA_THRESHOLD)
            for chain in 0..20u128 {
                let base = chain * 100;
                for step in 0..10u128 {
                    engine.insert_fact(
                        edge_id,
                        &[MetaValue::Nat(base + step), MetaValue::Nat(base + step + 1)],
                    );
                }
                // Extra parallel fanout edges in each chain
                for k in 0..90u128 {
                    engine.insert_fact(
                        edge_id,
                        &[MetaValue::Nat(base + 1000 + k), MetaValue::Nat(base + 1001 + k)],
                    );
                }
            }
            let mut eval = NoopMetaFnEvaluator;
            engine
                .eval_program(&sg.strata, &rules, &[], &demand, &mut eval)
                .unwrap();
            assert_eq!(engine.active_delta_buffers_len(), 0);
            let snap = engine.snapshot_canonical(reach_id, MetaScope::Local);
            match expected_hash {
                None => expected_hash = Some(snap.content_hash_128),
                Some(h) => assert_eq!(snap.content_hash_128, h),
            }
            let sym1 =
                deterministic_synthetic_symbol("ParTc", "Node", "Step", snap.content_hash_128);
            let sym2 =
                deterministic_synthetic_symbol("ParTc", "Node", "Step", snap.content_hash_128);
            assert_eq!(sym1, sym2);
        }
    }

    #[test]
    fn dense_csr_demand_driven_zero_bytes_when_unread() {
        let reg = TableRegistry::with_builtins();
        let fns_id = reg.get_by_name("meta/functions").unwrap().id;
        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        for i in 0..100u32 {
            engine.insert_fact(
                fns_id,
                &[
                    MetaValue::Symbol(format!("M/f{i}")),
                    MetaValue::ModulePath("m".into()),
                    MetaValue::String(format!("f{i}")),
                    MetaValue::Scheme("Unit".into()),
                    MetaValue::List(Vec::new()),
                    MetaValue::List(Vec::new()),
                    MetaValue::Bool(false),
                    MetaValue::Bool(true),
                    MetaValue::List(Vec::new()),
                    MetaValue::Span(i, 0),
                ],
            );
        }
        let mut demand = IndexDemand::default();
        demand.request(
            fns_id,
            vec![crate::meta_plan::FieldPath(vec!["symbol".into()])],
        );
        engine.build_demanded_indices(&demand);

        assert!(engine.csr_memory_bytes(fns_id, 0) > 0);
        assert_eq!(engine.csr_memory_bytes(fns_id, 1), 0);
        assert_eq!(engine.csr_memory_bytes(fns_id, 2), 0);
    }

    #[test]
    fn m1_3a_reg_multi_insert_and_join_cell_in_one_rule() {
        let mut reg = TableRegistry::with_builtins();
        let out_a = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "local/OutA".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![ColumnSchema {
                name: "k".into(),
                col_type: MetaColType::String,
                index: 0,
                indexed: true,
            }],
            key_columns: vec!["k".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let out_b = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "local/OutB".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![ColumnSchema {
                name: "k".into(),
                col_type: MetaColType::String,
                index: 0,
                indexed: true,
            }],
            key_columns: vec!["k".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let lat_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "local/LatOut".into(),
            kind: TableKind::Lattice,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "k".into(),
                    col_type: MetaColType::String,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "v".into(),
                    col_type: MetaColType::Nat,
                    index: 1,
                    indexed: false,
                },
            ],
            key_columns: vec!["k".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: Some(LatticeSpec::new(LatticeKind::MaxNat)),
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let src = r#"meta rule emit-many = do
  m <- meta/modules
  insert (OutA { k = m.path })
  insert (OutA { k = "extra" })
  insert (OutB { k = m.path })
  join-cell local/LatOut m.path 42
"#;
        let rules = parse_rules(src, &reg);
        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();
        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        let mod_tid = reg.id_of("meta/modules").unwrap();
        engine.insert_fact(
            mod_tid,
            &[
                MetaValue::ModulePath("App".into()),
                MetaValue::String("app".into()),
                MetaValue::Bool(true),
                MetaValue::List(Vec::new()),
                MetaValue::List(Vec::new()),
                MetaValue::Bool(false),
            ],
        );
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&sg.strata, &rules, &[], &IndexDemand::default(), &mut eval)
            .expect("multi-emit eval");
        assert_eq!(engine.table_rows_decoded(out_a).len(), 2, "OutA must have both rows");
        assert_eq!(engine.table_rows_decoded(out_b).len(), 1, "OutB must have 1 row");
        let lat = engine.lattices.get(&lat_id).expect("lattice table");
        assert_eq!(lat.key_count(), 1);
        assert_eq!(
            lat.get_by_key_id(&engine.interner, 0),
            MetaValue::Nat(42),
            "LatOut must contain 42"
        );
    }

    #[test]
    fn m1_3a_reg_cse_and_materialize_preserve_fields_and_joins() {
        let mut reg = TableRegistry::with_builtins();
        let out_a = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "local/SharedA".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "sym".into(),
                    col_type: MetaColType::Symbol,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "name".into(),
                    col_type: MetaColType::String,
                    index: 1,
                    indexed: false,
                },
            ],
            key_columns: vec!["sym".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let out_b = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "local/SharedB".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "sym".into(),
                    col_type: MetaColType::Symbol,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "mod_name".into(),
                    col_type: MetaColType::ModulePath,
                    index: 1,
                    indexed: false,
                },
            ],
            key_columns: vec!["sym".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let src = r#"#[materialize]
meta rule r1 = do
  t <- meta/types
  insert (SharedA { sym = t.symbol, name = t.name })

meta rule r2 = do
  t <- meta/types
  m <- meta/modules { path = t.module }
  insert (SharedB { sym = t.symbol, mod_name = m.path })
"#;
        let mut rules = parse_rules(src, &reg);
        let mats = crate::meta_plan::deduplicate_subplans(&mut rules);
        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();
        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        let tys_tid = reg.id_of("meta/types").unwrap();
        let mods_tid = reg.id_of("meta/modules").unwrap();
        engine.insert_fact(
            tys_tid,
            &[
                MetaValue::Symbol("App.User".into()),
                MetaValue::ModulePath("App".into()),
                MetaValue::String("User".into()),
                MetaValue::List(Vec::new()),
                MetaValue::String("Type".into()),
                MetaValue::Symbol("Record".into()),
                MetaValue::Bool(false),
                MetaValue::Bool(true),
                MetaValue::List(Vec::new()),
                MetaValue::Span(5, 1),
            ],
        );
        engine.insert_fact(
            mods_tid,
            &[
                MetaValue::ModulePath("App".into()),
                MetaValue::String("app".into()),
                MetaValue::Bool(true),
                MetaValue::List(Vec::new()),
                MetaValue::List(Vec::new()),
                MetaValue::Bool(false),
            ],
        );
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&sg.strata, &rules, &mats, &IndexDemand::default(), &mut eval)
            .expect("cse/materialize eval");
        let rows_a = engine.table_rows_decoded(out_a);
        let rows_b = engine.table_rows_decoded(out_b);
        assert_eq!(rows_a.len(), 1);
        assert_eq!(rows_a[0][1], MetaValue::String("User".into()));
        assert_eq!(rows_b.len(), 1);
        assert_eq!(rows_b[0][1], MetaValue::ModulePath("App".into()));
    }

    #[test]
    fn m1_3a_reg_hash_join_and_bytecode_string_module_path_eq() {
        let mut reg = TableRegistry::with_builtins();
        let out_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "local/CrossTagMatch".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![ColumnSchema {
                name: "p".into(),
                col_type: MetaColType::String,
                index: 0,
                indexed: true,
            }],
            key_columns: vec!["p".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let src = r#"meta rule match-mod-str = do
  m <- meta/modules
  f <- meta/functions { module = m.path, name = "run" }
  insert (CrossTagMatch { p = f.name })
"#;
        let mut rules = parse_rules(src, &reg);
        let mut stats = TableStats::default();
        let mods_id = reg.id_of("meta/modules").unwrap();
        let fns_id = reg.id_of("meta/functions").unwrap();
        stats.row_counts.insert(mods_id, 100);
        stats.row_counts.insert(fns_id, 100);
        let mut demand = IndexDemand::default();
        optimize_plan(&mut rules[0], &stats, &reg, &mut demand);

        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();
        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        engine.insert_fact(
            mods_id,
            &[
                MetaValue::ModulePath("App".into()),
                MetaValue::String("app".into()),
                MetaValue::Bool(true),
                MetaValue::List(Vec::new()),
                MetaValue::List(Vec::new()),
                MetaValue::Bool(false),
            ],
        );
        engine.insert_fact(
            fns_id,
            &[
                MetaValue::Symbol("App.run".into()),
                MetaValue::String("App".into()),
                MetaValue::String("run".into()),
                MetaValue::Scheme("Unit".into()),
                MetaValue::List(Vec::new()),
                MetaValue::List(Vec::new()),
                MetaValue::Bool(false),
                MetaValue::Bool(true),
                MetaValue::List(Vec::new()),
                MetaValue::Span(1, 1),
            ],
        );
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&sg.strata, &rules, &[], &demand, &mut eval)
            .expect("cross-tag HashJoin eval");
        assert_eq!(
            engine.table_rows_decoded(out_id),
            vec![vec![MetaValue::String("run".into())]]
        );
    }

    #[test]
    fn m1_3a_reg_wcoj_ternary_relation_no_spurious_rows() {
        let mut reg = TableRegistry::with_builtins();
        let edge_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/WEdge".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "u".into(),
                    col_type: MetaColType::String,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "v".into(),
                    col_type: MetaColType::String,
                    index: 1,
                    indexed: true,
                },
            ],
            key_columns: vec!["u".into(), "v".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let tri_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/Tri".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "x".into(),
                    col_type: MetaColType::String,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "y".into(),
                    col_type: MetaColType::String,
                    index: 1,
                    indexed: true,
                },
                ColumnSchema {
                    name: "z".into(),
                    col_type: MetaColType::String,
                    index: 2,
                    indexed: true,
                },
            ],
            key_columns: vec!["x".into(), "y".into(), "z".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let out_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/WcojOut".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "x".into(),
                    col_type: MetaColType::String,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "y".into(),
                    col_type: MetaColType::String,
                    index: 1,
                    indexed: false,
                },
                ColumnSchema {
                    name: "z".into(),
                    col_type: MetaColType::String,
                    index: 2,
                    indexed: false,
                },
            ],
            key_columns: vec!["x".into(), "y".into(), "z".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        engine.insert_fact(edge_id, &[MetaValue::String("a".into()), MetaValue::String("b".into())]);
        engine.insert_fact(edge_id, &[MetaValue::String("b".into()), MetaValue::String("c".into())]);
        engine.insert_fact(edge_id, &[MetaValue::String("b".into()), MetaValue::String("d".into())]);
        engine.insert_fact(
            tri_id,
            &[
                MetaValue::String("a".into()),
                MetaValue::String("b".into()),
                MetaValue::String("c".into()),
            ],
        );

        let vx = crate::meta_plan::VarId(0);
        let vy = crate::meta_plan::VarId(1);
        let vz = crate::meta_plan::VarId(2);
        let b0 = crate::meta_plan::VarId(10);
        let b1 = crate::meta_plan::VarId(11);
        let b2 = crate::meta_plan::VarId(12);
        let plan = RelPlan::EmitTable {
            input: Box::new(RelPlan::WcojJoin {
                relations: vec![
                    crate::meta_plan::WcojAtom {
                        table: edge_id,
                        scope: crate::meta_tables::MetaScope::Local,
                        bind: b0,
                        var_cols: vec![("u".into(), vx), ("v".into(), vy)],
                    },
                    crate::meta_plan::WcojAtom {
                        table: edge_id,
                        scope: crate::meta_tables::MetaScope::Local,
                        bind: b1,
                        var_cols: vec![("u".into(), vy), ("v".into(), vz)],
                    },
                    crate::meta_plan::WcojAtom {
                        table: tri_id,
                        scope: crate::meta_tables::MetaScope::Local,
                        bind: b2,
                        var_cols: vec![("x".into(), vx), ("y".into(), vy), ("z".into(), vz)],
                    },
                ],
                join_vars: vec![vx, vy, vz],
            }),
            target: out_id,
            row_expr: MetaExpr::Record {
                ctor: None,
                fields: vec![
                    ("x".into(), MetaExpr::Var(vx)),
                    ("y".into(), MetaExpr::Var(vy)),
                    ("z".into(), MetaExpr::Var(vz)),
                ],
            },
            span: Span::new(1, 1),
        };
        let rule = CompiledRulePlan {
            steps: Vec::new(),
            id: RuleId(0),
            name: "wcoj-tri".into(),
            module: "TestMod".into(),
            step: TableStep::Step2ResolveDerive,
            scoped: false,
            annotations: Default::default(),
            plan,
            reads: vec![
                (edge_id, crate::meta_stratify::EdgePolarity::Positive, Span::new(1, 1), "WEdge".into()),
                (tri_id, crate::meta_stratify::EdgePolarity::Positive, Span::new(1, 1), "Tri".into()),
            ],
            writes: vec![(out_id, Span::new(1, 1))],
            var_names: Default::default(),
            span: Span::new(1, 1),
        };
        let rules = vec![rule];
        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&sg.strata, &rules, &[], &IndexDemand::default(), &mut eval)
            .expect("3-ary WCOJ must succeed");
        assert_eq!(
            engine.table_rows_decoded(out_id),
            vec![vec![
                MetaValue::String("a".into()),
                MetaValue::String("b".into()),
                MetaValue::String("c".into()),
            ]],
            "3-ary WCOJ must not emit spurious (a, b, d) row"
        );
    }

    #[test]
    fn m1_3a_reg_bytecode_right_delta_hash_join_no_panic() {
        let mut reg = TableRegistry::with_builtins();
        let path_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "local/Path".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "u".into(),
                    col_type: MetaColType::String,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "v".into(),
                    col_type: MetaColType::String,
                    index: 1,
                    indexed: true,
                },
            ],
            key_columns: vec!["u".into(), "v".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let src = r#"meta rule tc = do
  a <- Path
  b <- Path { u = a.v }
  insert (Path { u = a.u, v = b.v })
"#;
        let mut rules = parse_rules(src, &reg);
        let mut stats = TableStats::default();
        stats.row_counts.insert(path_id, 5_000);
        let mut demand = IndexDemand::default();
        optimize_plan(&mut rules[0], &stats, &reg, &mut demand);

        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();
        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        engine.insert_fact(path_id, &[MetaValue::String("n1".into()), MetaValue::String("n2".into())]);
        engine.insert_fact(path_id, &[MetaValue::String("n2".into()), MetaValue::String("n3".into())]);
        engine.insert_fact(path_id, &[MetaValue::String("n3".into()), MetaValue::String("n4".into())]);
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&sg.strata, &rules, &[], &demand, &mut eval)
            .expect("recursive right-delta HashJoin must not panic");
        let rows = engine.table_rows_decoded(path_id);
        assert!(rows.contains(&vec![MetaValue::String("n1".into()), MetaValue::String("n4".into())]));
    }

    #[test]
    fn m1_3a_reg_correlated_antijoin_none_propagates_seed_env() {
        let mut reg = TableRegistry::with_builtins();
        let cand_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "local/Cand".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![ColumnSchema {
                name: "name".into(),
                col_type: MetaColType::String,
                index: 0,
                indexed: true,
            }],
            key_columns: vec!["name".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let blk_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "local/Blocked".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![ColumnSchema {
                name: "name".into(),
                col_type: MetaColType::String,
                index: 0,
                indexed: true,
            }],
            key_columns: vec!["name".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let kept_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "local/Kept".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![ColumnSchema {
                name: "name".into(),
                col_type: MetaColType::String,
                index: 0,
                indexed: true,
            }],
            key_columns: vec!["name".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let src = r#"meta rule keep-unblocked = do
  r <- Cand
  none? (Blocked { name = r.name })
  insert (Kept { name = r.name })
"#;
        let rules = parse_rules(src, &reg);
        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();
        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        engine.insert_fact(cand_id, &[MetaValue::String("alice".into())]);
        engine.insert_fact(cand_id, &[MetaValue::String("bob".into())]);
        engine.insert_fact(blk_id, &[MetaValue::String("bob".into())]);
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&sg.strata, &rules, &[], &IndexDemand::default(), &mut eval)
            .expect("correlated AntiJoin eval");
        assert_eq!(
            engine.table_rows_decoded(kept_id),
            vec![vec![MetaValue::String("alice".into())]]
        );
    }

    #[test]
    fn m1_3a_reg_small_set_survives_64_plus_interned_strings() {
        let mut reg = TableRegistry::with_builtins();
        let lat_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/SmallTagSet".into(),
            kind: TableKind::Lattice,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "k".into(),
                    col_type: MetaColType::String,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "tags".into(),
                    col_type: MetaColType::Set(Box::new(MetaColType::String)),
                    index: 1,
                    indexed: false,
                },
            ],
            key_columns: vec!["k".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: Some(LatticeSpec::new(LatticeKind::Set {
                elem_type: MetaColType::String,
                small_domain_cardinality: Some(16),
            })),
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        for i in 0..100 {
            let _ = engine
                .interner
                .intern_value(&MetaValue::String(format!("noise-{i}")));
        }
        engine
            .join_lattice_fact(
                lat_id,
                &[MetaValue::String("row".into())],
                &MetaValue::String("t1".into()),
                Span::new(1, 1),
            )
            .expect("join t1");
        engine
            .join_lattice_fact(
                lat_id,
                &[MetaValue::String("row".into())],
                &MetaValue::String("t2".into()),
                Span::new(1, 1),
            )
            .expect("join t2");
        let lat = engine.lattices.get(&lat_id).expect("lattice table");
        assert_eq!(lat.key_count(), 1);
        assert_eq!(
            lat.get_by_key_id(&engine.interner, 0),
            MetaValue::Set(vec![
                MetaValue::String("t1".into()),
                MetaValue::String("t2".into()),
            ])
        );
    }

    #[test]
    fn m1_3a_reg_nested_const_conflict_in_record_and_map() {
        let mut reg = TableRegistry::with_builtins();
        let rec_lat = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/RecConst".into(),
            kind: TableKind::Lattice,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "k".into(),
                    col_type: MetaColType::String,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "v".into(),
                    col_type: MetaColType::MetaDyn,
                    index: 1,
                    indexed: false,
                },
            ],
            key_columns: vec!["k".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: Some(LatticeSpec::new(LatticeKind::ProductRecord {
                fields: vec![(
                    "owner".into(),
                    LatticeKind::Const {
                        val_type: MetaColType::String,
                        check_conflicts: true,
                    },
                )],
            })),
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        engine
            .join_lattice_fact(
                rec_lat,
                &[MetaValue::String("x".into())],
                &MetaValue::Record {
                    fields: vec![("owner".into(), MetaValue::String("alice".into()))],
                },
                Span::new(1, 1),
            )
            .unwrap();
        let err = engine
            .join_lattice_fact(
                rec_lat,
                &[MetaValue::String("x".into())],
                &MetaValue::Record {
                    fields: vec![("owner".into(), MetaValue::String("bob".into()))],
                },
                Span::new(1, 1),
            )
            .expect_err("nested ProductRecord Const conflict must fail");
        assert!(matches!(err, EvalError::ConstConflict { .. }), "got {err:?}");
    }

    #[test]
    fn m1_3a_reg_parallel_readonly_eval_unary_if_case_matches_seq() {
        let mut reg = TableRegistry::with_builtins();
        let in_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/ParIn".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "k".into(),
                    col_type: MetaColType::Int,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "tag".into(),
                    col_type: MetaColType::String,
                    index: 1,
                    indexed: false,
                },
            ],
            key_columns: vec!["k".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let out_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/ParOut".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "k".into(),
                    col_type: MetaColType::Int,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "v".into(),
                    col_type: MetaColType::Int,
                    index: 1,
                    indexed: false,
                },
            ],
            key_columns: vec!["k".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let rvar = crate::meta_plan::VarId(0);
        let plan = RelPlan::EmitTable {
            input: Box::new(RelPlan::Filter {
                input: Box::new(RelPlan::Scan {
                    table: in_id,
                    scope: crate::meta_tables::MetaScope::Local,
                    delta: false,
                    bind: rvar,
                    filters: Vec::new(),
                    used_cols: Vec::new(),
                }),
                pred: MetaExpr::UnaryOp {
                    op: crate::meta_plan::MetaUnaryOp::Not,
                    arg: Box::new(MetaExpr::BinOp {
                        op: MetaBinOp::Eq,
                        lhs: Box::new(MetaExpr::FieldProj {
                            base: Box::new(MetaExpr::Var(rvar)),
                            field: "tag".into(),
                        }),
                        rhs: Box::new(MetaExpr::LitStr("skip".into())),
                    }),
                },
            }),
            target: out_id,
            row_expr: MetaExpr::Record {
                ctor: None,
                fields: vec![
                    (
                        "k".into(),
                        MetaExpr::FieldProj {
                            base: Box::new(MetaExpr::Var(rvar)),
                            field: "k".into(),
                        },
                    ),
                    (
                        "v".into(),
                        MetaExpr::If {
                            cond: Box::new(MetaExpr::BinOp {
                                op: MetaBinOp::Eq,
                                lhs: Box::new(MetaExpr::FieldProj {
                                    base: Box::new(MetaExpr::Var(rvar)),
                                    field: "tag".into(),
                                }),
                                rhs: Box::new(MetaExpr::LitStr("a".into())),
                            }),
                            then_br: Box::new(MetaExpr::UnaryOp {
                                op: crate::meta_plan::MetaUnaryOp::Neg,
                                arg: Box::new(MetaExpr::FieldProj {
                                    base: Box::new(MetaExpr::Var(rvar)),
                                    field: "k".into(),
                                }),
                            }),
                            else_br: Box::new(MetaExpr::Case {
                                scrut: Box::new(MetaExpr::FieldProj {
                                    base: Box::new(MetaExpr::Var(rvar)),
                                    field: "tag".into(),
                                }),
                                alts: vec![
                                    (MetaPat::Str("b".into()), MetaExpr::LitInt(99)),
                                    (MetaPat::Wild, MetaExpr::LitInt(0)),
                                ],
                            }),
                        },
                    ),
                ],
            },
            span: Span::new(1, 1),
        };
        let rule = CompiledRulePlan {
            steps: Vec::new(),
            id: RuleId(0),
            name: "par-eval".into(),
            module: "TestMod".into(),
            step: TableStep::Step2ResolveDerive,
            scoped: false,
            annotations: Default::default(),
            plan,
            reads: vec![(in_id, crate::meta_stratify::EdgePolarity::Positive, Span::new(1, 1), "ParIn".into())],
            writes: vec![(out_id, Span::new(1, 1))],
            var_names: Default::default(),
            span: Span::new(1, 1),
        };
        assert!(can_run_parallel_plan(&rule.plan));
        let rules = vec![rule];
        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        for i in 0..300i128 {
            let tag = match i % 3 {
                0 => "a",
                1 => "b",
                _ => "skip",
            };
            engine.insert_fact(in_id, &[MetaValue::Int(i), MetaValue::String(tag.into())]);
        }
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&sg.strata, &rules, &[], &IndexDemand::default(), &mut eval)
            .expect("parallel ReadOnlyEvalCtx UnaryOp/If/Case eval");
        let rows = engine.table_rows_decoded(out_id);
        assert_eq!(rows.len(), 200);
        assert!(rows.contains(&vec![MetaValue::Int(3), MetaValue::Int(-3)]));
        assert!(rows.contains(&vec![MetaValue::Int(4), MetaValue::Int(99)]));
    }

    #[test]
    fn m1_3a_reg_key_check_and_foreign_key_enforcement() {
        let mut reg = TableRegistry::with_builtins();
        let parent_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "local/Parent".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![ColumnSchema {
                name: "id".into(),
                col_type: MetaColType::Int,
                index: 0,
                indexed: true,
            }],
            key_columns: vec!["id".into()],
            check_constraints: vec![crate::meta_tables::CheckConstraint {
                expr_text: "id > 0".into(),
                message: "id must be positive".into(),
                span: Some(Span::new(1, 1)),
            }],
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let child_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "local/Child".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "k".into(),
                    col_type: MetaColType::String,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "pid".into(),
                    col_type: MetaColType::Int,
                    index: 1,
                    indexed: false,
                },
            ],
            key_columns: vec!["k".into()],
            check_constraints: Vec::new(),
            foreign_keys: vec![crate::meta_tables::ForeignKeyConstraint {
                local_cols: vec!["pid".into()],
                target_table: "Parent".into(),
                target_cols: vec!["id".into()],
                span: Some(Span::new(1, 1)),
            }],
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        assert!(engine.try_insert_fact(parent_id, &[MetaValue::Int(0)]).is_err(), "check id > 0 must fail");
        assert!(engine.try_insert_fact(parent_id, &[MetaValue::Int(1)]).is_ok());
        assert!(
            engine.try_insert_fact(child_id, &[MetaValue::String("c1".into()), MetaValue::Int(999)]).is_err(),
            "missing foreign key 999 must fail"
        );
        assert!(engine.try_insert_fact(child_id, &[MetaValue::String("c1".into()), MetaValue::Int(1)]).is_ok());
        assert!(
            engine.try_insert_fact(child_id, &[MetaValue::String("c1".into()), MetaValue::Int(2)]).is_err(),
            "duplicate key column c1 with differing value must fail"
        );
    }

    #[test]
    fn m1_3a_reg_r3_parallel_self_join_3_layer_260_edges_exact_1560() {
        let mut reg = TableRegistry::with_builtins();
        let edge_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/Edge".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "u".into(),
                    col_type: MetaColType::Int,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "v".into(),
                    col_type: MetaColType::Int,
                    index: 1,
                    indexed: false,
                },
            ],
            key_columns: vec!["u".into(), "v".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let a = crate::meta_plan::VarId(0);
        let b = crate::meta_plan::VarId(1);
        let plan = RelPlan::EmitTable {
            input: Box::new(RelPlan::HashJoin {
                left: Box::new(RelPlan::Scan {
                    table: edge_id,
                    scope: crate::meta_tables::MetaScope::Local,
                    delta: false,
                    bind: a,
                    filters: Vec::new(),
                    used_cols: Vec::new(),
                }),
                left_keys: vec![MetaExpr::FieldProj {
                    base: Box::new(MetaExpr::Var(a)),
                    field: "v".into(),
                }],
                right_table: edge_id,
                right_scope: crate::meta_tables::MetaScope::Local,
                right_delta: false,
                right_keys: vec![crate::meta_plan::FieldPath(vec!["u".into()])],
                right_filters: Vec::new(),
                bind_right: b,
            }),
            target: edge_id,
            row_expr: MetaExpr::Record {
                ctor: None,
                fields: vec![
                    (
                        "u".into(),
                        MetaExpr::FieldProj {
                            base: Box::new(MetaExpr::Var(a)),
                            field: "u".into(),
                        },
                    ),
                    (
                        "v".into(),
                        MetaExpr::FieldProj {
                            base: Box::new(MetaExpr::Var(b)),
                            field: "v".into(),
                        },
                    ),
                ],
            },
            span: Span::new(1, 1),
        };
        let rule = CompiledRulePlan {
            steps: Vec::new(),
            id: RuleId(0),
            name: "tc-par".into(),
            module: "TestMod".into(),
            step: TableStep::Step2ResolveDerive,
            scoped: false,
            annotations: Default::default(),
            plan,
            reads: vec![(edge_id, crate::meta_stratify::EdgePolarity::Positive, Span::new(1, 1), "Edge".into())],
            writes: vec![(edge_id, Span::new(1, 1))],
            var_names: Default::default(),
            span: Span::new(1, 1),
        };
        let rules = vec![rule];
        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        let sg = stratify_step(TableStep::Step2ResolveDerive, &reg, &summaries).unwrap();
        let mut demand = IndexDemand::default();
        demand.request(edge_id, vec![crate::meta_plan::FieldPath(vec!["u".into()])]);

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        // 3 layers of 260 edges: 0..260 -> 1000..1260 -> 2000..2260 -> 3000..3260
        // Seed = 780, 2-hop = 520 (delta >= 256), 3-hop = 260; total exact = 1560.
        for i in 0..260i128 {
            engine.insert_fact(edge_id, &[MetaValue::Int(i), MetaValue::Int(1000 + i)]);
            engine.insert_fact(edge_id, &[MetaValue::Int(1000 + i), MetaValue::Int(2000 + i)]);
            engine.insert_fact(edge_id, &[MetaValue::Int(2000 + i), MetaValue::Int(3000 + i)]);
        }
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&sg.strata, &rules, &[], &demand, &mut eval)
            .expect("3-layer 260-edge parallel self-join must converge");
        let rows = engine.table_rows_decoded(edge_id);
        assert_eq!(
            rows.len(),
            1560,
            "3-layer 260-edge transitive closure must derive exact 1560 rows (no dropped Total_R)"
        );
        assert!(rows.contains(&vec![MetaValue::Int(0), MetaValue::Int(3000)]));
        assert!(rows.contains(&vec![MetaValue::Int(259), MetaValue::Int(3259)]));
    }

    #[test]
    fn m1_3a_reg_r3_parallel_2key_lattice_unpack_key_for_lattice() {
        let mut reg = TableRegistry::with_builtins();
        let in_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/ParLatIn".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "k1".into(),
                    col_type: MetaColType::String,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "k2".into(),
                    col_type: MetaColType::String,
                    index: 1,
                    indexed: true,
                },
                ColumnSchema {
                    name: "v".into(),
                    col_type: MetaColType::Nat,
                    index: 2,
                    indexed: false,
                },
            ],
            key_columns: vec!["k1".into(), "k2".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let lat_id = reg.register_user_lattice(
            "user/TestMod/ParLat2".into(),
            &[
                ("k1".into(), MetaColType::String),
                ("k2".into(), MetaColType::String),
            ],
            LatticeKind::MaxNat,
            &Default::default(),
            TableStep::Step2ResolveDerive,
            Span::new(1, 1),
        );

        let rvar = crate::meta_plan::VarId(0);
        let plan = RelPlan::JoinLattice {
            input: Box::new(RelPlan::Scan {
                table: in_id,
                scope: crate::meta_tables::MetaScope::Local,
                delta: false,
                bind: rvar,
                filters: Vec::new(),
                used_cols: Vec::new(),
            }),
            target: lat_id,
            key_expr: MetaExpr::Tuple(vec![
                MetaExpr::FieldProj {
                    base: Box::new(MetaExpr::Var(rvar)),
                    field: "k1".into(),
                },
                MetaExpr::FieldProj {
                    base: Box::new(MetaExpr::Var(rvar)),
                    field: "k2".into(),
                },
            ]),
            val_expr: MetaExpr::FieldProj {
                base: Box::new(MetaExpr::Var(rvar)),
                field: "v".into(),
            },
            span: Span::new(1, 1),
        };
        let rule = CompiledRulePlan {
            steps: Vec::new(),
            id: RuleId(0),
            name: "par-lat2".into(),
            module: "TestMod".into(),
            step: TableStep::Step2ResolveDerive,
            scoped: false,
            annotations: Default::default(),
            plan,
            reads: vec![(in_id, crate::meta_stratify::EdgePolarity::Positive, Span::new(1, 1), "ParLatIn".into())],
            writes: vec![(lat_id, Span::new(1, 1))],
            var_names: Default::default(),
            span: Span::new(1, 1),
        };
        assert!(can_run_parallel_plan(&rule.plan));
        let rules = vec![rule];
        let summaries: Vec<RuleSummary> = rules.iter().map(CompiledRulePlan::to_summary).collect();
        // Force recursive stratum so `eval_rule_with_delta` hits `ReadOnlyEvalCtx` at delta >= 256
        let sg_stratum = crate::meta_stratify::Stratum {
            id: crate::meta_stratify::StratumId(0),
            tables: vec![in_id, lat_id],
            rules: vec![RuleId(0)],
            is_recursive: true,
        };
        let _ = summaries;

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        for i in 0..270usize {
            engine.insert_fact(
                in_id,
                &[
                    MetaValue::String(format!("a{i}")),
                    MetaValue::String(format!("b{i}")),
                    MetaValue::Nat((i + 10) as u128),
                ],
            );
        }
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&[sg_stratum], &rules, &[], &IndexDemand::default(), &mut eval)
            .expect("parallel 2-key JoinLattice must succeed");
        let lat = engine.lattices.get(&lat_id).expect("2-key lattice");
        assert_eq!(lat.keys_table.arity, 2);
        assert_eq!(lat.key_count(), 270);
        let k0 = engine.interner.intern_value(&MetaValue::String("a5".into()));
        let k1 = engine.interner.intern_value(&MetaValue::String("b5".into()));
        assert_eq!(lat.lookup_val(&engine.interner, &[k0, k1]), MetaValue::Nat(15));
    }

    #[test]
    fn m1_3a_reg_r3_wcoj_self_loop_duplicate_var_and_recursive_delta() {
        let mut reg = TableRegistry::with_builtins();
        let mk_tbl = |r: &mut TableRegistry, name: &str, cols: &[&str]| {
            r.register_schema(TableSchema {
                id: TableId(0),
                canonical_name: format!("local/{name}"),
                kind: TableKind::SetTable,
                step: TableStep::Step2ResolveDerive,
                pop_mode: PopulationMode::UserDefined,
                columns: cols
                    .iter()
                    .enumerate()
                    .map(|(i, c)| ColumnSchema {
                        name: (*c).into(),
                        col_type: MetaColType::Int,
                        index: i as u16,
                        indexed: true,
                    })
                    .collect(),
                key_columns: cols.iter().map(|s| (*s).into()).collect(),
                check_constraints: Vec::new(),
                foreign_keys: Vec::new(),
                lattice: None,
                is_private: false,
                lsp_badge: None,
                exported_to_world: false,
                span: None,
            })
        };
        let tri = mk_tbl(&mut reg, "TriSelf", &["a", "b", "c"]);
        let t2 = mk_tbl(&mut reg, "T2Self", &["x", "z"]);
        let s2 = mk_tbl(&mut reg, "S2Self", &["x", "z"]);
        let out_id = mk_tbl(&mut reg, "WcojOut", &["x", "z"]);

        let x = crate::meta_plan::VarId(0);
        let z = crate::meta_plan::VarId(1);
        let atoms = vec![
            WcojAtom {
                table: tri,
                scope: crate::meta_tables::MetaScope::Local,
                bind: crate::meta_plan::VarId(10),
                var_cols: vec![("a".into(), x), ("b".into(), x), ("c".into(), z)],
            },
            WcojAtom {
                table: t2,
                scope: crate::meta_tables::MetaScope::Local,
                bind: crate::meta_plan::VarId(11),
                var_cols: vec![("x".into(), x), ("z".into(), z)],
            },
            WcojAtom {
                table: s2,
                scope: crate::meta_tables::MetaScope::Local,
                bind: crate::meta_plan::VarId(12),
                var_cols: vec![("x".into(), x), ("z".into(), z)],
            },
        ];

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        engine.insert_fact(tri, &[MetaValue::Int(1), MetaValue::Int(2), MetaValue::Int(3)]);
        engine.insert_fact(t2, &[MetaValue::Int(1), MetaValue::Int(3)]);
        engine.insert_fact(s2, &[MetaValue::Int(1), MetaValue::Int(3)]);

        let got_empty = eval_wcoj(&engine.tables, &reg, &atoms, &[x, z]);
        assert!(
            got_empty.is_empty(),
            "Tri(1,2,3) must NOT match Tri(x,x,z): got {got_empty:?}"
        );

        engine.insert_fact(tri, &[MetaValue::Int(1), MetaValue::Int(1), MetaValue::Int(3)]);
        let got_one = eval_wcoj(&engine.tables, &reg, &atoms, &[x, z]);
        assert_eq!(got_one.len(), 1, "Tri(1,1,3) must match Tri(x,x,z)");

        // Part B: WcojJoin inside recursive SCC threads `deltas[T2Self]` cleanly
        let wcoj_plan = RelPlan::EmitTable {
            input: Box::new(RelPlan::WcojJoin {
                relations: atoms,
                join_vars: vec![x, z],
            }),
            target: out_id,
            row_expr: MetaExpr::Tuple(vec![MetaExpr::Var(x), MetaExpr::Var(z)]),
            span: Span::new(1, 1),
        };
        let rule = CompiledRulePlan {
            steps: Vec::new(),
            id: RuleId(0),
            name: "wcoj-rec".into(),
            module: "TestMod".into(),
            step: TableStep::Step2ResolveDerive,
            scoped: false,
            annotations: Default::default(),
            plan: wcoj_plan,
            reads: vec![],
            writes: vec![(out_id, Span::new(1, 1))],
            var_names: Default::default(),
            span: Span::new(1, 1),
        };
        let mut deltas = HashMap::new();
        let mut d_t2 = FlatTable::new(t2, 2);
        let w1 = engine.interner.intern_value(&MetaValue::Int(1));
        let w3 = engine.interner.intern_value(&MetaValue::Int(3));
        d_t2.insert_row(&[w1, w3]);
        deltas.insert(t2, d_t2);
        let mut eval = NoopMetaFnEvaluator;
        let mut pending = PendingOutputs::default();
        engine
            .eval_rule_into(&rule, &deltas, Some(t2), &mut eval, &mut pending)
            .expect("recursive WcojJoin delta eval");
        assert_eq!(pending.table_rows.len(), 1);
    }

    #[test]
    fn m1_3a_reg_r3_scan_lattice_seq_and_parallel_readonly() {
        let mut reg = TableRegistry::with_builtins();
        let lat_id = reg.register_user_lattice(
            "user/TestMod/DepthLat".into(),
            &[("k".into(), MetaColType::String)],
            LatticeKind::MaxNat,
            &Default::default(),
            TableStep::Step2ResolveDerive,
            Span::new(1, 1),
        );
        let out_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/LatScanOut".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema {
                    name: "k".into(),
                    col_type: MetaColType::String,
                    index: 0,
                    indexed: true,
                },
                ColumnSchema {
                    name: "v".into(),
                    col_type: MetaColType::Nat,
                    index: 1,
                    indexed: false,
                },
            ],
            key_columns: vec!["k".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let c = crate::meta_plan::VarId(0);
        let plan = RelPlan::EmitTable {
            input: Box::new(RelPlan::Scan {
                table: lat_id,
                scope: crate::meta_tables::MetaScope::Local,
                delta: false,
                bind: c,
                filters: Vec::new(),
                used_cols: Vec::new(),
            }),
            target: out_id,
            row_expr: MetaExpr::Record {
                ctor: None,
                fields: vec![
                    (
                        "k".into(),
                        MetaExpr::FieldProj {
                            base: Box::new(MetaExpr::Var(c)),
                            field: "k".into(),
                        },
                    ),
                    (
                        "v".into(),
                        MetaExpr::FieldProj {
                            base: Box::new(MetaExpr::Var(c)),
                            field: "value".into(),
                        },
                    ),
                ],
            },
            span: Span::new(1, 1),
        };
        let rule = CompiledRulePlan {
            steps: Vec::new(),
            id: RuleId(0),
            name: "scan-lat".into(),
            module: "TestMod".into(),
            step: TableStep::Step2ResolveDerive,
            scoped: false,
            annotations: Default::default(),
            plan,
            reads: vec![(lat_id, crate::meta_stratify::EdgePolarity::Positive, Span::new(1, 1), "DepthLat".into())],
            writes: vec![(out_id, Span::new(1, 1))],
            var_names: Default::default(),
            span: Span::new(1, 1),
        };
        let rules = vec![rule];
        let sg = crate::meta_stratify::Stratum {
            id: crate::meta_stratify::StratumId(0),
            tables: vec![lat_id],
            rules: vec![RuleId(0)],
            is_recursive: true,
        };

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        for i in 0..270usize {
            engine
                .join_lattice_fact(
                    lat_id,
                    &[MetaValue::String(format!("k{i}"))],
                    &MetaValue::Nat((i + 1) as u128),
                    Span::new(1, 1),
                )
                .unwrap();
        }
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&[sg], &rules, &[], &IndexDemand::default(), &mut eval)
            .expect("scanning lattice >= 256 rows must succeed");
        let rows = engine.table_rows_decoded(out_id);
        assert_eq!(rows.len(), 270);
        assert!(rows.contains(&vec![MetaValue::String("k0".into()), MetaValue::Nat(1)]));
        assert!(rows.contains(&vec![MetaValue::String("k269".into()), MetaValue::Nat(270)]));
    }

    #[test]
    fn m1_3a_reg_r4_intrusive_hash_index_rehash_no_self_loop() {
        let mut tbl = FlatTable::new(TableId(99), 2);
        for i in 0..60i128 {
            tbl.insert_row(&[i as u32 + 1, (i * 2) as u32 + 1]);
        }
        let idx = IntrusiveHashIndex::build_from(&tbl, vec![0, 1]);
        for (r, &nxt) in idx.next.iter().enumerate() {
            assert_ne!(nxt, r as u32, "self-loop at row {r}");
        }
        let mut out = Vec::new();
        for i in 0..60u32 {
            idx.lookup(&tbl, &[i + 1, i * 2 + 1], &mut out);
            assert_eq!(out, vec![i], "row {i} lookup mismatch");
        }
    }

    #[test]
    fn m1_3a_reg_r4_recursive_multicol_hash_join_grows_past_rehash() {
        // Recursive SCC starting with 4 rows (< 12) and growing to 28 rows (>= 24)
        // across iterations using a 2-column HashJoin (`IntrusiveHashIndex`).
        let mut reg = TableRegistry::with_builtins();
        let next_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/Next2".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema { name: "a".into(), col_type: MetaColType::Int, index: 0, indexed: true },
                ColumnSchema { name: "b".into(), col_type: MetaColType::Int, index: 1, indexed: true },
                ColumnSchema { name: "na".into(), col_type: MetaColType::Int, index: 2, indexed: false },
                ColumnSchema { name: "nb".into(), col_type: MetaColType::Int, index: 3, indexed: false },
            ],
            key_columns: vec!["a".into(), "b".into(), "na".into(), "nb".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let reach_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/Reach2".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema { name: "a".into(), col_type: MetaColType::Int, index: 0, indexed: true },
                ColumnSchema { name: "b".into(), col_type: MetaColType::Int, index: 1, indexed: true },
            ],
            key_columns: vec!["a".into(), "b".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let r_var = crate::meta_plan::VarId(0);
        let n_var = crate::meta_plan::VarId(1);
        let plan = RelPlan::EmitTable {
            input: Box::new(RelPlan::HashJoin {
                left: Box::new(RelPlan::Scan {
                    table: next_id,
                    scope: crate::meta_tables::MetaScope::Local,
                    delta: false,
                    bind: n_var,
                    filters: Vec::new(),
                    used_cols: Vec::new(),
                }),
                left_keys: vec![
                    MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(n_var)), field: "a".into() },
                    MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(n_var)), field: "b".into() },
                ],
                right_table: reach_id,
                right_scope: crate::meta_tables::MetaScope::Local,
                right_delta: false,
                right_keys: vec![
                    crate::meta_plan::FieldPath(vec!["a".into()]),
                    crate::meta_plan::FieldPath(vec!["b".into()]),
                ],
                right_filters: Vec::new(),
                bind_right: r_var,
            }),
            target: reach_id,
            row_expr: MetaExpr::Record {
                ctor: None,
                fields: vec![
                    ("a".into(), MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(n_var)), field: "na".into() }),
                    ("b".into(), MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(n_var)), field: "nb".into() }),
                ],
            },
            span: Span::new(1, 1),
        };
        let rule = CompiledRulePlan {
            steps: Vec::new(),
            id: RuleId(0),
            name: "step-reach2".into(),
            module: "TestMod".into(),
            step: TableStep::Step2ResolveDerive,
            scoped: false,
            annotations: Default::default(),
            plan,
            reads: vec![
                (next_id, crate::meta_stratify::EdgePolarity::Positive, Span::new(1, 1), "Next2".into()),
                (reach_id, crate::meta_stratify::EdgePolarity::Positive, Span::new(1, 1), "Reach2".into()),
            ],
            writes: vec![(reach_id, Span::new(1, 1))],
            var_names: Default::default(),
            span: Span::new(1, 1),
        };
        let sg = crate::meta_stratify::Stratum {
            id: crate::meta_stratify::StratumId(0),
            tables: vec![reach_id],
            rules: vec![RuleId(0)],
            is_recursive: true,
        };
        let mut demand = IndexDemand::default();
        demand.specs.insert(crate::meta_plan::IndexKeySpec {
            table: reach_id,
            cols: vec![
                crate::meta_plan::FieldPath(vec!["a".into()]),
                crate::meta_plan::FieldPath(vec!["b".into()]),
            ],
        });
        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        // 4 seed pairs (< 12) growing in 7 hops to 28 pairs (>= 24).
        for seed in 0..4i128 {
            engine.insert_fact(reach_id, &[MetaValue::Int(seed), MetaValue::Int(0)]);
            for hop in 0..6i128 {
                engine.insert_fact(
                    next_id,
                    &[
                        MetaValue::Int(seed),
                        MetaValue::Int(hop),
                        MetaValue::Int(seed),
                        MetaValue::Int(hop + 1),
                    ],
                );
            }
        }
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&[sg], &[rule], &[], &demand, &mut eval)
            .expect("recursive 2-col HashJoin growing past rehash must succeed");
        let rows = engine.table_rows_decoded(reach_id);
        assert_eq!(rows.len(), 28, "expected all 4*7=28 transitive rows, got {}", rows.len());
    }

    #[test]
    fn m1_3a_reg_r4_bytecode_skips_hash_join_against_lattice() {
        let mut reg = TableRegistry::with_builtins();
        let src_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/SrcLatJ".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![ColumnSchema { name: "k".into(), col_type: MetaColType::String, index: 0, indexed: true }],
            key_columns: vec!["k".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let lat_id = reg.register_user_lattice(
            "user/TestMod/DepthLatJ".into(),
            &[("k".into(), MetaColType::String)],
            LatticeKind::MaxNat,
            &Default::default(),
            TableStep::Step2ResolveDerive,
            Span::new(1, 1),
        );
        let out_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/OutLatJ".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema { name: "k".into(), col_type: MetaColType::String, index: 0, indexed: true },
                ColumnSchema { name: "v".into(), col_type: MetaColType::Nat, index: 1, indexed: false },
            ],
            key_columns: vec!["k".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let s_var = crate::meta_plan::VarId(0);
        let c_var = crate::meta_plan::VarId(1);
        let join_plan = RelPlan::EmitTable {
            input: Box::new(RelPlan::HashJoin {
                left: Box::new(RelPlan::Scan {
                    table: src_id,
                    scope: crate::meta_tables::MetaScope::Local,
                    delta: false,
                    bind: s_var,
                    filters: Vec::new(),
                    used_cols: Vec::new(),
                }),
                left_keys: vec![MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(s_var)), field: "k".into() }],
                right_table: lat_id,
                right_scope: crate::meta_tables::MetaScope::Local,
                right_delta: false,
                right_keys: vec![crate::meta_plan::FieldPath(vec!["k".into()])],
                right_filters: Vec::new(),
                bind_right: c_var,
            }),
            target: out_id,
            row_expr: MetaExpr::Record {
                ctor: None,
                fields: vec![
                    ("k".into(), MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(s_var)), field: "k".into() }),
                    ("v".into(), MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(c_var)), field: "value".into() }),
                ],
            },
            span: Span::new(1, 1),
        };
        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        assert!(
            try_compile_bytecode(&join_plan, &reg, &mut engine.interner, Some(src_id)).is_none(),
            "BytecodeProgram must decline HashJoin against meta lattice"
        );
        let r_join = CompiledRulePlan {
            steps: Vec::new(),
            id: RuleId(0),
            name: "rec-join-lat".into(),
            module: "TestMod".into(),
            step: TableStep::Step2ResolveDerive,
            scoped: false,
            annotations: Default::default(),
            plan: join_plan,
            reads: vec![
                (src_id, crate::meta_stratify::EdgePolarity::Positive, Span::new(1, 1), "SrcLatJ".into()),
                (lat_id, crate::meta_stratify::EdgePolarity::Positive, Span::new(1, 1), "DepthLatJ".into()),
            ],
            writes: vec![(out_id, Span::new(1, 1))],
            var_names: Default::default(),
            span: Span::new(1, 1),
        };
        let sg = crate::meta_stratify::Stratum {
            id: crate::meta_stratify::StratumId(0),
            tables: vec![src_id, out_id],
            rules: vec![RuleId(0)],
            is_recursive: true,
        };
        for i in 0..5usize {
            engine.insert_fact(src_id, &[MetaValue::String(format!("k{i}"))]);
            engine
                .join_lattice_fact(
                    lat_id,
                    &[MetaValue::String(format!("k{i}"))],
                    &MetaValue::Nat((i + 10) as u128),
                    Span::new(1, 1),
                )
                .unwrap();
        }
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&[sg], &[r_join], &[], &IndexDemand::default(), &mut eval)
            .expect("recursive HashJoin against meta lattice (< 256 delta) must succeed");
        let rows = engine.table_rows_decoded(out_id);
        assert_eq!(rows.len(), 5, "expected all 5 lattice join rows, got {rows:?}");
        assert!(rows.contains(&vec![MetaValue::String("k0".into()), MetaValue::Nat(10)]));
        assert!(rows.contains(&vec![MetaValue::String("k4".into()), MetaValue::Nat(14)]));
    }

    #[test]
    fn m1_3b_reg_r2_1_out_sink_preserved_across_antijoin_semijoin_groupby_sortby_tolist() {
        let mut reg = TableRegistry::with_builtins();
        let src_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/SinkSrc".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema { name: "k".into(), col_type: MetaColType::String, index: 0, indexed: true },
                ColumnSchema { name: "v".into(), col_type: MetaColType::Int, index: 1, indexed: false },
            ],
            key_columns: vec!["k".into(), "v".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let block_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/SinkBlock".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![ColumnSchema { name: "k".into(), col_type: MetaColType::String, index: 0, indexed: true }],
            key_columns: vec!["k".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let emit_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/SinkSideEmit".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema { name: "tag".into(), col_type: MetaColType::String, index: 0, indexed: true },
                ColumnSchema { name: "k".into(), col_type: MetaColType::String, index: 1, indexed: false },
            ],
            key_columns: vec!["tag".into(), "k".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let lat_id = reg.register_user_lattice(
            "user/TestMod/SinkSideLat".into(),
            &[("k".into(), MetaColType::String)],
            LatticeKind::MaxNat,
            &Default::default(),
            TableStep::Step2ResolveDerive,
            Span::new(1, 1),
        );

        let sv = crate::meta_plan::VarId(0);
        let bv = crate::meta_plan::VarId(1);
        let gk = crate::meta_plan::VarId(2);
        let gr = crate::meta_plan::VarId(3);
        let sl = crate::meta_plan::VarId(4);
        let tl = crate::meta_plan::VarId(5);

        let mk_emit_left = |tag: &str| RelPlan::EmitTable {
            input: Box::new(RelPlan::Scan {
                table: src_id,
                scope: crate::meta_tables::MetaScope::Local,
                delta: false,
                bind: sv,
                filters: Vec::new(),
                used_cols: Vec::new(),
            }),
            target: emit_id,
            row_expr: MetaExpr::Record {
                ctor: None,
                fields: vec![
                    ("tag".into(), MetaExpr::LitStr(tag.into())),
                    ("k".into(), MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(sv)), field: "k".into() }),
                ],
            },
            span: Span::new(1, 1),
        };

        // 1. Unkeyed AntiJoin (with JoinLattice inside input) + outer EmitTable
        let anti_unkeyed_plan = RelPlan::EmitTable {
            input: Box::new(RelPlan::AntiJoin {
                input: Box::new(RelPlan::JoinLattice {
                    input: Box::new(mk_emit_left("anti_unkeyed_in")),
                    target: lat_id,
                    key_expr: MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(sv)), field: "k".into() },
                    val_expr: MetaExpr::LitNat(7),
                    span: Span::new(1, 1),
                }),
                probe_keys: Vec::new(),
                subplan: Box::new(RelPlan::Scan {
                    table: block_id,
                    scope: crate::meta_tables::MetaScope::Local,
                    delta: false,
                    bind: bv,
                    filters: vec![MetaExpr::BinOp {
                        op: crate::meta_plan::MetaBinOp::Eq,
                        lhs: Box::new(MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(bv)), field: "k".into() }),
                        rhs: Box::new(MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(sv)), field: "k".into() }),
                    }],
                    used_cols: Vec::new(),
                }),
            }),
            target: emit_id,
            row_expr: MetaExpr::Record {
                ctor: None,
                fields: vec![
                    ("tag".into(), MetaExpr::LitStr("anti_unkeyed_out".into())),
                    ("k".into(), MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(sv)), field: "k".into() }),
                ],
            },
            span: Span::new(1, 1),
        };

        // 2. Keyed AntiJoin
        let anti_keyed_plan = RelPlan::AntiJoin {
            input: Box::new(mk_emit_left("anti_keyed_in")),
            probe_keys: vec![MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(sv)), field: "k".into() }],
            subplan: Box::new(RelPlan::Scan {
                table: block_id,
                scope: crate::meta_tables::MetaScope::Local,
                delta: false,
                bind: bv,
                filters: Vec::new(),
                used_cols: Vec::new(),
            }),
        };

        // 3. SemiJoin
        let semi_plan = RelPlan::SemiJoin {
            input: Box::new(mk_emit_left("semi_in")),
            subplan: Box::new(RelPlan::Scan {
                table: block_id,
                scope: crate::meta_tables::MetaScope::Local,
                delta: false,
                bind: bv,
                filters: Vec::new(),
                used_cols: Vec::new(),
            }),
        };

        // 4. GroupBy, SortBy, ToList
        let groupby_plan = RelPlan::GroupBy {
            input: Box::new(mk_emit_left("groupby_in")),
            key_expr: MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(sv)), field: "k".into() },
            bind_key: gk,
            bind_rows: gr,
        };
        let sortby_plan = RelPlan::SortBy {
            input: Box::new(mk_emit_left("sortby_in")),
            key_expr: MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(sv)), field: "v".into() },
            bind_list: sl,
        };
        let tolist_plan = RelPlan::ToList {
            input: Box::new(mk_emit_left("tolist_in")),
            bind_list: tl,
        };

        let plans = [
            anti_unkeyed_plan,
            anti_keyed_plan,
            semi_plan,
            groupby_plan,
            sortby_plan,
            tolist_plan,
        ];
        let rules: Vec<CompiledRulePlan> = plans
            .into_iter()
            .enumerate()
            .map(|(idx, plan)| CompiledRulePlan {
                steps: Vec::new(),
                id: RuleId(idx as u32),
                name: format!("r_{idx}"),
                module: "TestMod".into(),
                step: TableStep::Step2ResolveDerive,
                scoped: false,
                annotations: Default::default(),
                plan,
                reads: vec![
                    (src_id, crate::meta_stratify::EdgePolarity::Positive, Span::new(1, 1), "SinkSrc".into()),
                    (block_id, crate::meta_stratify::EdgePolarity::Negative, Span::new(1, 1), "SinkBlock".into()),
                ],
                writes: vec![
                    (emit_id, Span::new(1, 1)),
                    (lat_id, Span::new(1, 1)),
                ],
                var_names: Default::default(),
                span: Span::new(1, 1),
            })
            .collect();
        let sg = crate::meta_stratify::Stratum {
            id: crate::meta_stratify::StratumId(0),
            tables: vec![emit_id, lat_id],
            rules: (0..6).map(|i| RuleId(i)).collect(),
            is_recursive: false,
        };

        let mut engine = MetaEngine::new(&reg, MetaLimits::default());
        engine.insert_fact(src_id, &[MetaValue::String("a".into()), MetaValue::Int(2)]);
        engine.insert_fact(src_id, &[MetaValue::String("b".into()), MetaValue::Int(1)]);
        engine.insert_fact(block_id, &[MetaValue::String("b".into())]);
        let mut eval = NoopMetaFnEvaluator;
        engine
            .eval_program(&[sg], &rules, &[], &IndexDemand::default(), &mut eval)
            .expect("all RelPlan wrappers must preserve out_sink");

        let rows = engine.table_rows_decoded(emit_id);
        for tag in [
            "anti_unkeyed_in",
            "anti_keyed_in",
            "semi_in",
            "groupby_in",
            "sortby_in",
            "tolist_in",
        ] {
            assert!(
                rows.contains(&vec![MetaValue::String(tag.into()), MetaValue::String("a".into())]),
                "missing ({tag}, a) in {rows:?}"
            );
            assert!(
                rows.contains(&vec![MetaValue::String(tag.into()), MetaValue::String("b".into())]),
                "missing ({tag}, b) in {rows:?}"
            );
        }
        assert!(rows.contains(&vec![
            MetaValue::String("anti_unkeyed_out".into()),
            MetaValue::String("a".into())
        ]));
        assert!(!rows.contains(&vec![
            MetaValue::String("anti_unkeyed_out".into()),
            MetaValue::String("b".into())
        ]));
        let lat_rows = engine.snapshot_lattice_rows(lat_id, None);
        assert_eq!(lat_rows.len(), 2, "JoinLattice inside AntiJoin must preserve both keys");
    }

    #[test]
    fn m1_3b_reg_r2_1_hashjoin_two_pass_semi_naive_no_double_emit() {
        let mut reg = TableRegistry::with_builtins();
        let reach_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/HjReach".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema { name: "src".into(), col_type: MetaColType::Int, index: 0, indexed: true },
                ColumnSchema { name: "dst".into(), col_type: MetaColType::Int, index: 1, indexed: true },
            ],
            key_columns: vec!["src".into(), "dst".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });
        let side_id = reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TestMod/HjSide".into(),
            kind: TableKind::SetTable,
            step: TableStep::Step2ResolveDerive,
            pop_mode: PopulationMode::UserDefined,
            columns: vec![
                ColumnSchema { name: "src".into(), col_type: MetaColType::Int, index: 0, indexed: true },
                ColumnSchema { name: "dst".into(), col_type: MetaColType::Int, index: 1, indexed: false },
            ],
            key_columns: vec!["src".into(), "dst".into()],
            check_constraints: Vec::new(),
            foreign_keys: Vec::new(),
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: false,
            span: None,
        });

        let l_var = crate::meta_plan::VarId(0);
        let r_var = crate::meta_plan::VarId(1);
        let plan = RelPlan::EmitTable {
            input: Box::new(RelPlan::HashJoin {
                left: Box::new(RelPlan::EmitTable {
                    input: Box::new(RelPlan::Scan {
                        table: reach_id,
                        scope: crate::meta_tables::MetaScope::Local,
                        delta: false,
                        bind: l_var,
                        filters: Vec::new(),
                        used_cols: Vec::new(),
                    }),
                    target: side_id,
                    row_expr: MetaExpr::Record {
                        ctor: None,
                        fields: vec![
                            ("src".into(), MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(l_var)), field: "src".into() }),
                            ("dst".into(), MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(l_var)), field: "dst".into() }),
                        ],
                    },
                    span: Span::new(1, 1),
                }),
                left_keys: vec![MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(l_var)), field: "dst".into() }],
                right_table: reach_id,
                right_scope: crate::meta_tables::MetaScope::Local,
                right_delta: false,
                right_keys: vec![crate::meta_plan::FieldPath(vec!["src".into()])],
                right_filters: Vec::new(),
                bind_right: r_var,
            }),
            target: reach_id,
            row_expr: MetaExpr::Record {
                ctor: None,
                fields: vec![
                    ("src".into(), MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(l_var)), field: "src".into() }),
                    ("dst".into(), MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(r_var)), field: "dst".into() }),
                ],
            },
            span: Span::new(1, 1),
        };
        let rule = CompiledRulePlan {
            steps: Vec::new(),
            id: RuleId(0),
            name: "hj-self-with-side-emit".into(),
            module: "TestMod".into(),
            step: TableStep::Step2ResolveDerive,
            scoped: false,
            annotations: Default::default(),
            plan,
            reads: vec![(reach_id, crate::meta_stratify::EdgePolarity::Positive, Span::new(1, 1), "HjReach".into())],
            writes: vec![
                (reach_id, Span::new(1, 1)),
                (side_id, Span::new(1, 1)),
            ],
            var_names: Default::default(),
            span: Span::new(1, 1),
        };

        // Direct `eval_rule_into` check when `deltas[reach_id]` is non-empty (triggers 2-pass HashJoin):
        // `tables[reach_id]` has 2 rows (1->2, 2->3), `deltas[reach_id]` has 1 row (2->3).
        // Pass 1 emits `side_id` for the 1 delta row; Pass 2 MUST NOT re-emit `side_id` for `Total_L`!
        let mut direct_engine = MetaEngine::new(&reg, MetaLimits::default());
        direct_engine.insert_fact(reach_id, &[MetaValue::Int(1), MetaValue::Int(2)]);
        direct_engine.insert_fact(reach_id, &[MetaValue::Int(2), MetaValue::Int(3)]);
        let mut delta_tbl = FlatTable::new(reach_id, 2);
        let w2 = direct_engine.interner.intern_value(&MetaValue::Int(2));
        let w3 = direct_engine.interner.intern_value(&MetaValue::Int(3));
        delta_tbl.insert_row(&[w2, w3]);
        let mut deltas = HashMap::new();
        deltas.insert(reach_id, delta_tbl);
        let mut pending = PendingOutputs::default();
        let mut eval = NoopMetaFnEvaluator;
        direct_engine
            .eval_rule_into(&rule, &deltas, Some(reach_id), &mut eval, &mut pending)
            .expect("2-pass HashJoin eval_rule_into");
        let side_pending: Vec<_> = pending
            .table_rows
            .iter()
            .filter(|(tid, ..)| *tid == side_id)
            .collect();
        assert_eq!(
            side_pending.len(),
            1,
            "2-pass HashJoin must emit left side-effects exactly once (delta pass only), got {side_pending:?}"
        );
        let reach_pending: Vec<_> = pending
            .table_rows
            .iter()
            .filter(|(tid, ..)| *tid == reach_id)
            .collect();
        assert_eq!(
            reach_pending.len(),
            1,
            "2-pass HashJoin must still derive (1, 3) via Pass 2 (Total_L join Delta_R), got {reach_pending:?}"
        );

        // Full recursive stratum check: (1->2), (2->3), (3->4) derives (1->3), (2->4), (1->4),
        // and `side_id` records all 6 rows cleanly without double counting in `meta/rule-stats`.
        let sg = crate::meta_stratify::Stratum {
            id: crate::meta_stratify::StratumId(0),
            tables: vec![reach_id, side_id],
            rules: vec![RuleId(0)],
            is_recursive: true,
        };
        let mut prog_engine = MetaEngine::new(&reg, MetaLimits::default());
        prog_engine.insert_fact(reach_id, &[MetaValue::Int(1), MetaValue::Int(2)]);
        prog_engine.insert_fact(reach_id, &[MetaValue::Int(2), MetaValue::Int(3)]);
        prog_engine.insert_fact(reach_id, &[MetaValue::Int(3), MetaValue::Int(4)]);
        prog_engine
            .eval_program(&[sg], &[rule], &[], &IndexDemand::default(), &mut eval)
            .expect("recursive 2-pass HashJoin program");
        assert_eq!(prog_engine.table_rows_decoded(reach_id).len(), 6);
        assert_eq!(prog_engine.table_rows_decoded(side_id).len(), 6);
    }
}
