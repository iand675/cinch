//! Lean 4-style flat `u32` Discrimination Tree (`DiscrTree`) for $O(\text{term\_depth})$
//! pattern/term indexing across `compiler/RewriteRule`, `meta/lemmas`, `meta/instances`,
//! `simp.rs`, and `core.rs`.
//!
//! Each term skeleton is flattened in pre-order into `DiscrKey` tokens (`Star | Const(sym, arity) |
//! Lit | Arrow | Forall`). Lookup walks both exact child matches (via binary search over sorted
//! children) and `*` wildcard branches, skipping one full pre-order subtree per `*`.

use crate::ast;
use crate::core::{Core, LocalId};
use crate::meta_eval::TwoTierInterner;
use crate::meta_plan::{MetaExpr, VarId};
use crate::types::{ITerm, IdxOp, Ty};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiscrKey {
    Star,
    Const(u32, u8),
    Lit(u32),
    Arrow,
    Forall,
}

impl DiscrKey {
    /// Number of immediate child subtrees in the pre-order skeleton stream.
    #[inline]
    pub fn arity(self) -> usize {
        match self {
            DiscrKey::Star | DiscrKey::Lit(_) => 0,
            DiscrKey::Const(_, arity) => arity as usize,
            DiscrKey::Arrow | DiscrKey::Forall => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscrNode {
    pub key: DiscrKey,
    pub first_child: u32,
    pub child_count: u16,
    pub leaf_offset: u32,
    pub leaf_count: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscrTree {
    pub nodes: Vec<DiscrNode>,
    pub leaf_row_ids: Vec<u32>,
}

#[derive(Default)]
struct BuildNode {
    children: BTreeMap<DiscrKey, BuildNode>,
    leaves: Vec<u32>,
}

/// Mutable builder that freezes into a cache-friendly flat `DiscrTree`.
#[derive(Default)]
pub struct DiscrTreeBuilder {
    root: BuildNode,
}

impl DiscrTreeBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, keys: &[DiscrKey], row_id: u32) {
        let mut cur = &mut self.root;
        for &k in keys {
            cur = cur.children.entry(k).or_default();
        }
        if !cur.leaves.contains(&row_id) {
            cur.leaves.push(row_id);
        }
    }

    pub fn freeze(self) -> DiscrTree {
        let mut nodes = Vec::new();
        let mut leaf_row_ids = Vec::new();
        // Node 0 is the synthetic root.
        nodes.push(DiscrNode {
            key: DiscrKey::Star,
            first_child: 0,
            child_count: 0,
            leaf_offset: 0,
            leaf_count: 0,
        });
        Self::pack_node(0, self.root, &mut nodes, &mut leaf_row_ids);
        DiscrTree {
            nodes,
            leaf_row_ids,
        }
    }

    #[crate::grows_stack]
    fn pack_node(
        node_idx: usize,
        mut b: BuildNode,
        nodes: &mut Vec<DiscrNode>,
        leaf_row_ids: &mut Vec<u32>,
    ) {
        b.leaves.sort_unstable();
        b.leaves.dedup();
        let leaf_offset = leaf_row_ids.len() as u32;
        let leaf_count = b.leaves.len().min(u16::MAX as usize) as u16;
        leaf_row_ids.extend_from_slice(&b.leaves[..leaf_count as usize]);

        let child_count = b.children.len().min(u16::MAX as usize) as u16;
        let first_child = nodes.len() as u32;

        // Allocate all sibling children contiguously so binary search works in O(log k).
        let mut entries: Vec<(DiscrKey, BuildNode)> = b.children.into_iter().collect();
        entries.truncate(child_count as usize);
        for (k, _) in &entries {
            nodes.push(DiscrNode {
                key: *k,
                first_child: 0,
                child_count: 0,
                leaf_offset: 0,
                leaf_count: 0,
            });
        }

        nodes[node_idx].first_child = first_child;
        nodes[node_idx].child_count = child_count;
        nodes[node_idx].leaf_offset = leaf_offset;
        nodes[node_idx].leaf_count = leaf_count;

        for (offset, (_k, child_build)) in entries.into_iter().enumerate() {
            let child_idx = first_child as usize + offset;
            Self::pack_node(child_idx, child_build, nodes, leaf_row_ids);
        }
    }
}

/// Advance past one complete pre-order subtree starting at `pos`.
#[inline]
pub fn skip_subtree(keys: &[DiscrKey], pos: usize) -> usize {
    if pos >= keys.len() {
        return keys.len();
    }
    let mut i = pos;
    let mut needed = 1usize;
    while needed > 0 && i < keys.len() {
        needed -= 1;
        needed += keys[i].arity();
        i += 1;
    }
    i
}

impl DiscrTree {
    pub fn from_entries<'a>(entries: impl IntoIterator<Item = (&'a [DiscrKey], u32)>) -> Self {
        let mut b = DiscrTreeBuilder::new();
        for (keys, id) in entries {
            b.insert(keys, id);
        }
        b.freeze()
    }

    #[crate::grows_stack]
    pub fn is_empty(&self) -> bool {
        self.leaf_row_ids.is_empty()
    }

    /// Retrieve all candidate `row_id`s whose indexed skeleton unifies with `keys`.
    pub fn query(&self, keys: &[DiscrKey]) -> Vec<u32> {
        let mut out = Vec::new();
        if self.nodes.is_empty() {
            return out;
        }
        self.query_rec(0, keys, 0, &mut out);
        out.sort_unstable();
        out.dedup();
        out
    }

    fn find_child(&self, node_idx: usize, key: DiscrKey) -> Option<usize> {
        let node = &self.nodes[node_idx];
        let start = node.first_child as usize;
        let end = start + node.child_count as usize;
        let slice = &self.nodes[start..end];
        slice
            .binary_search_by_key(&key, |n| n.key)
            .ok()
            .map(|off| start + off)
    }

    #[crate::grows_stack]
    fn query_rec(&self, node_idx: usize, keys: &[DiscrKey], pos: usize, out: &mut Vec<u32>) {
        let node = &self.nodes[node_idx];
        if pos >= keys.len() {
            let lo = node.leaf_offset as usize;
            let hi = lo + node.leaf_count as usize;
            out.extend_from_slice(&self.leaf_row_ids[lo..hi]);
            return;
        }
        let cur_key = keys[pos];
        if cur_key == DiscrKey::Star {
            // Query itself has a wildcard at `pos`: match every subtree in the trie starting from children.
            let start = node.first_child as usize;
            let end = start + node.child_count as usize;
            for c_idx in start..end {
                let c_arity = self.nodes[c_idx].key.arity();
                self.skip_trie_subtrees(c_idx, c_arity, keys, pos + 1, out);
            }
            return;
        }
        // 1. Exact child branch
        if let Some(exact_idx) = self.find_child(node_idx, cur_key) {
            self.query_rec(exact_idx, keys, pos + 1, out);
        }
        // 2. Wildcard `*` branch in the trie (skips 1 full subtree in `keys`)
        if let Some(star_idx) = self.find_child(node_idx, DiscrKey::Star) {
            let next_pos = skip_subtree(keys, pos);
            self.query_rec(star_idx, keys, next_pos, out);
        }
    }

    #[crate::grows_stack]
    fn skip_trie_subtrees(
        &self,
        node_idx: usize,
        needed_subtrees: usize,
        keys: &[DiscrKey],
        next_pos: usize,
        out: &mut Vec<u32>,
    ) {
        if needed_subtrees == 0 {
            self.query_rec(node_idx, keys, next_pos, out);
            return;
        }
        let node = &self.nodes[node_idx];
        let start = node.first_child as usize;
        let end = start + node.child_count as usize;
        for c_idx in start..end {
            let c_arity = self.nodes[c_idx].key.arity();
            self.skip_trie_subtrees(c_idx, needed_subtrees - 1 + c_arity, keys, next_pos, out);
        }
    }
}

// ============================================================================
// Flatteners (ITerm, Core, MetaExpr, Ty, ast::Term)
// ============================================================================

pub fn flatten_iterm(
    term: &ITerm,
    pattern_vars: &HashSet<String>,
    interner: &mut TwoTierInterner,
) -> Vec<DiscrKey> {
    let mut out = Vec::new();
    flatten_iterm_into(term, pattern_vars, interner, &mut out);
    out
}

#[crate::grows_stack]
fn flatten_iterm_into(
    term: &ITerm,
    pattern_vars: &HashSet<String>,
    interner: &mut TwoTierInterner,
    out: &mut Vec<DiscrKey>,
) {
    match term {
        ITerm::Var(v) => {
            if pattern_vars.contains(v.as_str()) {
                out.push(DiscrKey::Star);
            } else {
                let sym = interner.intern_symbol(&format!("var:{}", v.as_str()));
                out.push(DiscrKey::Const(sym, 0));
            }
        }
        ITerm::MVar(_) => out.push(DiscrKey::Star),
        ITerm::LocalValue(lid) => {
            let sym = interner.intern_symbol(&format!("local:{}", lid.0));
            out.push(DiscrKey::Const(sym, 0));
        }
        ITerm::Evidence(ev) => {
            let sym = interner.intern_symbol(&format!("ev:{ev:?}"));
            out.push(DiscrKey::Const(sym, 0));
        }
        ITerm::Num(n) => {
            let lid = interner.intern_string(n.as_str());
            out.push(DiscrKey::Lit(lid));
        }
        ITerm::Fn(f) => {
            let sym = interner.intern_symbol(f.as_str());
            out.push(DiscrKey::Const(sym, 0));
        }
        ITerm::Inst(inst) => {
            let sym = interner.intern_symbol(&format!("inst:{:?}", inst.head));
            out.push(DiscrKey::Const(sym, 0));
        }
        ITerm::App(head, args) => {
            let arity = args.len().min(u8::MAX as usize) as u8;
            match head.as_ref() {
                ITerm::Fn(f) => {
                    let sym = interner.intern_symbol(f.as_str());
                    out.push(DiscrKey::Const(sym, arity));
                }
                ITerm::Var(v) if !pattern_vars.contains(v.as_str()) => {
                    let sym = interner.intern_symbol(v.as_str());
                    out.push(DiscrKey::Const(sym, arity));
                }
                ITerm::Inst(inst) => {
                    let sym = interner.intern_symbol(&format!("inst:{:?}", inst.head));
                    out.push(DiscrKey::Const(sym, arity));
                }
                _ => {
                    let app_sym = interner.intern_symbol("<app>");
                    out.push(DiscrKey::Const(app_sym, (arity as usize + 1).min(u8::MAX as usize) as u8));
                    flatten_iterm_into(head, pattern_vars, interner, out);
                }
            }
            for a in args.iter().take(arity as usize) {
                flatten_iterm_into(a, pattern_vars, interner, out);
            }
        }
        ITerm::Bin(op, lhs, rhs) => {
            let op_name = match op {
                IdxOp::Add => "op:+",
                IdxOp::Sub => "op:-",
                IdxOp::Mul => "op:*",
            };
            let sym = interner.intern_symbol(op_name);
            out.push(DiscrKey::Const(sym, 2));
            flatten_iterm_into(lhs, pattern_vars, interner, out);
            flatten_iterm_into(rhs, pattern_vars, interner, out);
        }
        ITerm::TyFamily(name, args) => {
            let arity = args.len().min(u8::MAX as usize) as u8;
            let sym = interner.intern_symbol(&format!("tf:{}", name.as_str()));
            out.push(DiscrKey::Const(sym, arity));
            for a in args.iter().take(arity as usize) {
                flatten_ty_into(a, pattern_vars, interner, out);
            }
        }
        ITerm::Proj(base, field) => {
            let sym = interner.intern_symbol(&format!("proj:{}", field.as_str()));
            out.push(DiscrKey::Const(sym, 1));
            flatten_iterm_into(base, pattern_vars, interner, out);
        }
        ITerm::Force(inner) => {
            let sym = interner.intern_symbol("<force>");
            out.push(DiscrKey::Const(sym, 1));
            flatten_iterm_into(inner, pattern_vars, interner, out);
        }
        ITerm::Delay(inner) => {
            let sym = interner.intern_symbol("<delay>");
            out.push(DiscrKey::Const(sym, 1));
            flatten_iterm_into(inner, pattern_vars, interner, out);
        }
        ITerm::Lam(_, body) => {
            let sym = interner.intern_symbol("<lam>");
            out.push(DiscrKey::Const(sym, 1));
            flatten_iterm_into(body, pattern_vars, interner, out);
        }
        ITerm::Codata(name, fields) => {
            let arity = fields.len().min(u8::MAX as usize) as u8;
            let sym = interner.intern_symbol(&format!("codata:{}", name.as_str()));
            out.push(DiscrKey::Const(sym, arity));
            for (_, f) in fields.iter().take(arity as usize) {
                flatten_iterm_into(f, pattern_vars, interner, out);
            }
        }
    }
}

pub fn flatten_ty(
    ty: &Ty,
    pattern_vars: &HashSet<String>,
    interner: &mut TwoTierInterner,
) -> Vec<DiscrKey> {
    let mut out = Vec::new();
    flatten_ty_into(ty, pattern_vars, interner, &mut out);
    out
}

#[crate::grows_stack]
fn flatten_ty_into(
    ty: &Ty,
    pattern_vars: &HashSet<String>,
    interner: &mut TwoTierInterner,
    out: &mut Vec<DiscrKey>,
) {
    match ty {
        Ty::Param(p) => {
            if pattern_vars.contains(p.as_str()) {
                out.push(DiscrKey::Star);
            } else {
                let sym = interner.intern_symbol(&format!("param:{}", p.as_str()));
                out.push(DiscrKey::Const(sym, 0));
            }
        }
        Ty::Meta(_) => out.push(DiscrKey::Star),
        Ty::Int => {
            let s = interner.intern_symbol("Int");
            out.push(DiscrKey::Const(s, 0));
        }
        Ty::Nat => {
            let s = interner.intern_symbol("Nat");
            out.push(DiscrKey::Const(s, 0));
        }
        Ty::Bool => {
            let s = interner.intern_symbol("Bool");
            out.push(DiscrKey::Const(s, 0));
        }
        Ty::Unit => {
            let s = interner.intern_symbol("Unit");
            out.push(DiscrKey::Const(s, 0));
        }
        Ty::Bytes => {
            let s = interner.intern_symbol("Bytes");
            out.push(DiscrKey::Const(s, 0));
        }
        Ty::Sym => {
            let s = interner.intern_symbol("Symbol");
            out.push(DiscrKey::Const(s, 0));
        }
        Ty::Prim(sc) => {
            let s = interner.intern_symbol(sc.name());
            out.push(DiscrKey::Const(s, 0));
        }
        Ty::Adt(name, args) => {
            let arity = args.len().min(u8::MAX as usize) as u8;
            let sym = interner.intern_symbol(name.as_str());
            out.push(DiscrKey::Const(sym, arity));
            for a in args.iter().take(arity as usize) {
                flatten_ty_into(a, pattern_vars, interner, out);
            }
        }
        Ty::Tuple(args) => {
            let arity = args.len().min(u8::MAX as usize) as u8;
            let sym = interner.intern_symbol("<tuple>");
            out.push(DiscrKey::Const(sym, arity));
            for a in args.iter().take(arity as usize) {
                flatten_ty_into(a, pattern_vars, interner, out);
            }
        }
        Ty::Fun(a, _, _, b) => {
            out.push(DiscrKey::Arrow);
            flatten_ty_into(a, pattern_vars, interner, out);
            flatten_ty_into(b, pattern_vars, interner, out);
        }
        Ty::Ref(_, inner) => {
            let s = interner.intern_symbol("Ref");
            out.push(DiscrKey::Const(s, 1));
            flatten_ty_into(inner, pattern_vars, interner, out);
        }
        Ty::Mut(_, inner) => {
            let s = interner.intern_symbol("Mut");
            out.push(DiscrKey::Const(s, 1));
            flatten_ty_into(inner, pattern_vars, interner, out);
        }
        Ty::Thunk { inner, .. } => {
            let s = interner.intern_symbol("Thunk");
            out.push(DiscrKey::Const(s, 1));
            flatten_ty_into(inner, pattern_vars, interner, out);
        }
        _ => {
            let s = interner.intern_symbol(&format!("{ty:?}"));
            out.push(DiscrKey::Const(s, 0));
        }
    }
}

pub fn flatten_core(
    core: &Core,
    holes: &HashSet<LocalId>,
    interner: &mut TwoTierInterner,
) -> Vec<DiscrKey> {
    let mut out = Vec::new();
    flatten_core_into(core, holes, interner, &mut out);
    out
}

#[crate::grows_stack]
fn flatten_core_into(
    core: &Core,
    holes: &HashSet<LocalId>,
    interner: &mut TwoTierInterner,
    out: &mut Vec<DiscrKey>,
) {
    match core {
        Core::Var(lid) => {
            if holes.contains(lid) {
                out.push(DiscrKey::Star);
            } else {
                let sym = interner.intern_symbol(&format!("local:{}", lid.0));
                out.push(DiscrKey::Const(sym, 0));
            }
        }
        Core::Int(n) => {
            let lid = interner.intern_string(&format!("i:{n}"));
            out.push(DiscrKey::Lit(lid));
        }
        Core::Bool(b) => {
            let lid = interner.intern_string(if *b { "b:true" } else { "b:false" });
            out.push(DiscrKey::Lit(lid));
        }
        Core::Unit => {
            let sym = interner.intern_symbol("()");
            out.push(DiscrKey::Const(sym, 0));
        }
        Core::ConstBig { nat, digits } => {
            let lid = interner.intern_string(&format!("{}:{digits}", if *nat { "nat" } else { "int" }));
            out.push(DiscrKey::Lit(lid));
        }
        Core::ConstString { bytes, .. } => {
            let lid = interner.intern_string(&format!("str:{}", String::from_utf8_lossy(bytes)));
            out.push(DiscrKey::Lit(lid));
        }
        Core::ConstSym(s) => {
            let lid = interner.intern_string(&format!("sym:{s}"));
            out.push(DiscrKey::Lit(lid));
        }
        Core::Global(gid, _) => {
            let sym = interner.intern_symbol(&gid.0);
            out.push(DiscrKey::Const(sym, 0));
        }
        Core::Ctor(gid, _) => {
            let sym = interner.intern_symbol(&format!("ctor:{}", gid.0));
            out.push(DiscrKey::Const(sym, 0));
        }
        Core::Prim(op) => {
            let sym = interner.intern_symbol(&format!("prim:{op:?}"));
            out.push(DiscrKey::Const(sym, 0));
        }
        Core::Foreign(name) => {
            let sym = interner.intern_symbol(&format!("foreign:{name}"));
            out.push(DiscrKey::Const(sym, 0));
        }
        Core::App(head, args) => {
            let arity = args.len().min(u8::MAX as usize) as u8;
            match head.as_ref() {
                Core::Global(gid, _) => {
                    let sym = interner.intern_symbol(&gid.0);
                    out.push(DiscrKey::Const(sym, arity));
                }
                Core::Ctor(gid, _) => {
                    let sym = interner.intern_symbol(&format!("ctor:{}", gid.0));
                    out.push(DiscrKey::Const(sym, arity));
                }
                Core::Prim(op) => {
                    let sym = interner.intern_symbol(&format!("prim:{op:?}"));
                    out.push(DiscrKey::Const(sym, arity));
                }
                Core::Foreign(name) => {
                    let sym = interner.intern_symbol(&format!("foreign:{name}"));
                    out.push(DiscrKey::Const(sym, arity));
                }
                _ => {
                    let sym = interner.intern_symbol("<core-app>");
                    out.push(DiscrKey::Const(sym, (arity as usize + 1).min(u8::MAX as usize) as u8));
                    flatten_core_into(head, holes, interner, out);
                }
            }
            for a in args.iter().take(arity as usize) {
                flatten_core_into(a, holes, interner, out);
            }
        }
        Core::Proj(base, pf) => {
            let sym = interner.intern_symbol(&format!("proj:{}", pf.slot));
            out.push(DiscrKey::Const(sym, 1));
            flatten_core_into(base, holes, interner, out);
        }
        _ => out.push(DiscrKey::Star),
    }
}

pub fn flatten_meta_expr(
    expr: &MetaExpr,
    pattern_vars: &HashSet<VarId>,
    interner: &mut TwoTierInterner,
) -> Vec<DiscrKey> {
    let mut out = Vec::new();
    flatten_meta_expr_into(expr, pattern_vars, interner, &mut out);
    out
}

#[crate::grows_stack]
fn flatten_meta_expr_into(
    expr: &MetaExpr,
    pattern_vars: &HashSet<VarId>,
    interner: &mut TwoTierInterner,
    out: &mut Vec<DiscrKey>,
) {
    match expr {
        MetaExpr::Var(v) => {
            if pattern_vars.contains(v) {
                out.push(DiscrKey::Star);
            } else {
                let s = interner.intern_symbol(&format!("mvar:{}", v.0));
                out.push(DiscrKey::Const(s, 0));
            }
        }
        MetaExpr::LitInt(i) => {
            let l = interner.intern_string(&format!("i:{i}"));
            out.push(DiscrKey::Lit(l));
        }
        MetaExpr::LitNat(n) => {
            let l = interner.intern_string(&format!("n:{n}"));
            out.push(DiscrKey::Lit(l));
        }
        MetaExpr::LitStr(s) => {
            let l = interner.intern_string(&format!("s:{s}"));
            out.push(DiscrKey::Lit(l));
        }
        MetaExpr::LitSym(s) => {
            let sym = interner.intern_symbol(s);
            out.push(DiscrKey::Const(sym, 0));
        }
        MetaExpr::LitBool(b) => {
            let l = interner.intern_string(if *b { "b:true" } else { "b:false" });
            out.push(DiscrKey::Lit(l));
        }
        MetaExpr::LitUnit => {
            let sym = interner.intern_symbol("()");
            out.push(DiscrKey::Const(sym, 0));
        }
        MetaExpr::Closure { site, args } => {
            let arity = args.len().min(u8::MAX as usize) as u8;
            let sym = interner.intern_symbol(&format!("site:{site}"));
            out.push(DiscrKey::Const(sym, arity));
            for a in args.iter().take(arity as usize) {
                flatten_meta_expr_into(&MetaExpr::Var(*a), pattern_vars, interner, out);
            }
        }
        MetaExpr::FieldProj { base, field } => {
            let sym = interner.intern_symbol(&format!("field:{field}"));
            out.push(DiscrKey::Const(sym, 1));
            flatten_meta_expr_into(base, pattern_vars, interner, out);
        }
        MetaExpr::Tuple(xs) => {
            let arity = xs.len().min(u8::MAX as usize) as u8;
            let sym = interner.intern_symbol("<tuple>");
            out.push(DiscrKey::Const(sym, arity));
            for x in xs.iter().take(arity as usize) {
                flatten_meta_expr_into(x, pattern_vars, interner, out);
            }
        }
        _ => out.push(DiscrKey::Star),
    }
}

pub fn flatten_ast_term(
    term: &ast::Term,
    pattern_vars: &HashSet<String>,
    interner: &mut TwoTierInterner,
) -> Vec<DiscrKey> {
    let mut out = Vec::new();
    flatten_ast_term_into(term, pattern_vars, interner, &mut out);
    out
}

#[crate::grows_stack]
fn flatten_ast_term_into(
    term: &ast::Term,
    pattern_vars: &HashSet<String>,
    interner: &mut TwoTierInterner,
    out: &mut Vec<DiscrKey>,
) {
    match term {
        ast::Term::Ann(inner, _, _) => {
            flatten_ast_term_into(inner, pattern_vars, interner, out);
        }
        ast::Term::Var(vp) => {
            let full = if vp.quals.is_empty() {
                vp.name.text.clone()
            } else {
                vp.quals
                    .iter()
                    .map(|q| q.text.as_str())
                    .chain(std::iter::once(vp.name.text.as_str()))
                    .collect::<Vec<_>>()
                    .join("/")
            };
            if pattern_vars.contains(&vp.name.text) || pattern_vars.contains(&full) {
                out.push(DiscrKey::Star);
            } else {
                let sym = interner.intern_symbol(&full);
                out.push(DiscrKey::Const(sym, 0));
            }
        }
        ast::Term::Con(cp) => {
            let sym = interner.intern_symbol(&cp.parts().join("/"));
            out.push(DiscrKey::Const(sym, 0));
        }
        ast::Term::Int(n, _) => {
            let l = interner.intern_string(n);
            out.push(DiscrKey::Lit(l));
        }
        ast::Term::Str(s, _) => {
            let l = interner.intern_string(&format!("str:{s}"));
            out.push(DiscrKey::Lit(l));
        }
        ast::Term::App(head, args, _) => {
            let arity = args.len().min(u8::MAX as usize) as u8;
            match head.as_ref() {
                ast::Term::Var(vp) => {
                    let full = vp
                        .quals
                        .iter()
                        .map(|q| q.text.as_str())
                        .chain(std::iter::once(vp.name.text.as_str()))
                        .collect::<Vec<_>>()
                        .join("/");
                    let sym = interner.intern_symbol(&full);
                    out.push(DiscrKey::Const(sym, arity));
                }
                ast::Term::Con(cp) => {
                    let sym = interner.intern_symbol(&cp.parts().join("/"));
                    out.push(DiscrKey::Const(sym, arity));
                }
                _ => {
                    let sym = interner.intern_symbol("<app>");
                    out.push(DiscrKey::Const(sym, (arity as usize + 1).min(u8::MAX as usize) as u8));
                    flatten_ast_term_into(head, pattern_vars, interner, out);
                }
            }
            for a in args.iter().take(arity as usize) {
                flatten_ast_term_into(a, pattern_vars, interner, out);
            }
        }
        ast::Term::Infix(terms, ops, _) if terms.len() >= 2 && ops.len() == terms.len() - 1 => {
            #[crate::grows_stack]
            fn fold_infix(
                terms: &[ast::Term],
                ops: &[ast::Name],
                pattern_vars: &HashSet<String>,
                interner: &mut TwoTierInterner,
                out: &mut Vec<DiscrKey>,
            ) {
                if ops.is_empty() {
                    flatten_ast_term_into(&terms[0], pattern_vars, interner, out);
                    return;
                }
                let last_idx = ops.len() - 1;
                let sym = interner.intern_symbol(&format!("op:{}", ops[last_idx].text));
                out.push(DiscrKey::Const(sym, 2));
                fold_infix(&terms[..=last_idx], &ops[..last_idx], pattern_vars, interner, out);
                flatten_ast_term_into(&terms[last_idx + 1], pattern_vars, interner, out);
            }
            fold_infix(terms, ops, pattern_vars, interner, out);
        }
        _ => out.push(DiscrKey::Star),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intern::intern;

    #[test]
    fn discr_tree_wildcard_and_exact_lookup() {
        let mut interner = TwoTierInterner::new();
        let pvars: HashSet<String> = ["x".to_string(), "y".to_string()].into_iter().collect();

        // Pattern 0: add x 0
        let pat0 = ITerm::Bin(
            IdxOp::Add,
            Box::new(ITerm::Var(intern("x"))),
            Box::new(ITerm::Num(intern("0"))),
        );
        // Pattern 1: add x y
        let pat1 = ITerm::Bin(
            IdxOp::Add,
            Box::new(ITerm::Var(intern("x"))),
            Box::new(ITerm::Var(intern("y"))),
        );
        // Pattern 2: mul x 1
        let pat2 = ITerm::Bin(
            IdxOp::Mul,
            Box::new(ITerm::Var(intern("x"))),
            Box::new(ITerm::Num(intern("1"))),
        );
        // Pattern 3: linear-find (f x) k  where f is nested
        let pat3 = ITerm::App(
            Box::new(ITerm::Fn(intern("linear-find"))),
            vec![
                ITerm::App(Box::new(ITerm::Fn(intern("sort"))), vec![ITerm::Var(intern("x"))]),
                ITerm::Var(intern("y")),
            ],
        );

        let k0 = flatten_iterm(&pat0, &pvars, &mut interner);
        let k1 = flatten_iterm(&pat1, &pvars, &mut interner);
        let k2 = flatten_iterm(&pat2, &pvars, &mut interner);
        let k3 = flatten_iterm(&pat3, &pvars, &mut interner);

        let mut builder = DiscrTreeBuilder::new();
        builder.insert(&k0, 0);
        builder.insert(&k1, 1);
        builder.insert(&k2, 2);
        builder.insert(&k3, 3);
        let tree = builder.freeze();

        let empty = HashSet::new();
        let q_add_zero = flatten_iterm(
            &ITerm::Bin(
                IdxOp::Add,
                Box::new(ITerm::Bin(
                    IdxOp::Mul,
                    Box::new(ITerm::Var(intern("a"))),
                    Box::new(ITerm::Num(intern("2"))),
                )),
                Box::new(ITerm::Num(intern("0"))),
            ),
            &empty,
            &mut interner,
        );
        assert_eq!(tree.query(&q_add_zero), vec![0, 1]);

        let q_add_five = flatten_iterm(
            &ITerm::Bin(
                IdxOp::Add,
                Box::new(ITerm::Var(intern("a"))),
                Box::new(ITerm::Num(intern("5"))),
            ),
            &empty,
            &mut interner,
        );
        assert_eq!(tree.query(&q_add_five), vec![1]);

        let q_find = flatten_iterm(
            &ITerm::App(
                Box::new(ITerm::Fn(intern("linear-find"))),
                vec![
                    ITerm::App(Box::new(ITerm::Fn(intern("sort"))), vec![ITerm::Var(intern("arr"))]),
                    ITerm::Num(intern("42")),
                ],
            ),
            &empty,
            &mut interner,
        );
        assert_eq!(tree.query(&q_find), vec![3]);
    }

    #[test]
    fn discr_tree_ty_arrow_and_const() {
        let mut interner = TwoTierInterner::new();
        let pvars: HashSet<String> = ["a".to_string()].into_iter().collect();
        let list_a = Ty::Adt(intern("List"), vec![Ty::Param(intern("a"))]);
        let fun_pat = Ty::Fun(
            Box::new(Ty::Param(intern("a"))),
            crate::types::Mult::Many,
            crate::types::EffRow::pure(),
            Box::new(Ty::Bool),
        );
        let k_list = flatten_ty(&list_a, &pvars, &mut interner);
        let k_fun = flatten_ty(&fun_pat, &pvars, &mut interner);

        let mut b = DiscrTreeBuilder::new();
        b.insert(&k_list, 10);
        b.insert(&k_fun, 20);
        let tree = b.freeze();

        let empty = HashSet::new();
        let q1 = flatten_ty(&Ty::Adt(intern("List"), vec![Ty::Int]), &empty, &mut interner);
        assert_eq!(tree.query(&q1), vec![10]);

        let q2 = flatten_ty(
            &Ty::Fun(
                Box::new(Ty::Nat),
                crate::types::Mult::One,
                crate::types::EffRow::pure(),
                Box::new(Ty::Bool),
            ),
            &empty,
            &mut interner,
        );
        assert_eq!(tree.query(&q2), vec![20]);
    }
}
