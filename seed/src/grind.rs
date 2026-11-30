//! Congruence closure (E-graph with proof-forest explanations), bounded
//! propositional case-splitting, and Nelson-Oppen theory combination with
//! linear integer arithmetic for the `grind` tactic.
//!
//! Every discharged goal returns the exact subset of scoped evidence item
//! indices (`0..num_ev_items`) that justified the derivation so that mutable
//! evidence invalidation (`stale evidence`) remains sound.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::types::{
    linear_entails, ITerm, IdxCmp, IdxOp, IntSort, PTerm, PredFn, Sorts, Ty,
};

type NodeId = usize;
type HypId = usize;

/// Sentinel hypothesis id for temporary refutation assumptions (never returned
/// in final explanations).
const SENTINEL_HYP: HypId = usize::MAX;

/// Hard caps to guarantee fast, deterministic termination.
const MAX_NODES: usize = 1024;
const MAX_CC_ROUNDS: usize = 64;
const MAX_NO_ROUNDS: usize = 4;
const MAX_LA_EQ_PROBES: usize = 48;
const MAX_SPLIT_DEPTH: usize = 4;
const MAX_SPLIT_BRANCHES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum ENode {
    Const(i128),
    Ctor(String),
    Atom(usize),
    Bin(IdxOp, NodeId, NodeId),
    App(NodeId, Vec<NodeId>),
}

#[derive(Clone, Debug)]
enum Just {
    Axiom,
    Hyp(HypId),
    Linear(Vec<HypId>),
    Congr(NodeId, NodeId),
    Eval(Vec<(NodeId, NodeId)>),
}

#[derive(Clone, Debug)]
struct EGraph {
    nodes: Vec<ENode>,
    node_terms: Vec<ITerm>,
    intern_map: HashMap<ENode, NodeId>,
    atoms: Vec<ITerm>,
    uf_parent: Vec<NodeId>,
    /// Uncompressed spanning forest of merge justifications so `explain(u, v)`
    /// recovers the exact minimal set of hypotheses connecting `u` and `v`.
    proof_edge: Vec<Option<(NodeId, Just)>>,
}

impl EGraph {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            node_terms: Vec::new(),
            intern_map: HashMap::new(),
            atoms: Vec::new(),
            uf_parent: Vec::new(),
            proof_edge: Vec::new(),
        }
    }

    fn alloc(&mut self, enode: ENode, term: ITerm) -> NodeId {
        if let Some(&id) = self.intern_map.get(&enode) {
            return id;
        }
        let id = self.nodes.len();
        self.nodes.push(enode.clone());
        self.node_terms.push(term);
        self.uf_parent.push(id);
        self.proof_edge.push(None);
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

    fn intern_ctor(&mut self, canonical: &str, term: ITerm) -> NodeId {
        self.alloc(ENode::Ctor(canonical.to_string()), term)
    }

    fn ctor_name(s: &str) -> Option<&'static str> {
        if matches!(
            s,
            "True" | "ctor:True" | "ctor:Bool.True" | "Data.Core.True" | "b.True"
        ) || s.ends_with(".True")
        {
            Some("Bool.True")
        } else if matches!(
            s,
            "False" | "ctor:False" | "ctor:Bool.False" | "Data.Core.False" | "b.False"
        ) || s.ends_with(".False")
        {
            Some("Bool.False")
        } else {
            None
        }
    }

    fn flatten_app<'a>(f: &'a ITerm, args: &'a [ITerm]) -> (&'a ITerm, Vec<ITerm>) {
        match f {
            ITerm::App(inner_f, inner_args) => {
                let (head, mut all) = Self::flatten_app(inner_f, inner_args);
                all.extend(args.iter().cloned());
                (head, all)
            }
            other => (other, args.to_vec()),
        }
    }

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
                if let Some(cname) = Self::ctor_name(s.as_str()) {
                    self.intern_ctor(cname, norm.clone())
                } else {
                    self.intern_atom(&norm)
                }
            }
            ITerm::Inst(inst) if inst.arguments.is_empty() => {
                if let crate::types::IndexHead::Function(id) = &inst.head {
                    if let Some(cname) = Self::ctor_name(id.as_str()) {
                        return self.intern_ctor(cname, norm.clone());
                    }
                }
                self.intern_atom(&norm)
            }
            ITerm::TyFamily(fam, args) => {
                if args.is_empty() {
                    if let Some(cname) = Self::ctor_name(fam.as_str()) {
                        return self.intern_ctor(cname, norm.clone());
                    }
                }
                // Treat type-family applications with index arguments as
                // congruence-eligible applications so `Fam a == Fam b` works.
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

    fn find(&self, mut x: NodeId) -> NodeId {
        while self.uf_parent[x] != x {
            x = self.uf_parent[x];
        }
        x
    }

    fn rep_rank(&self, id: NodeId) -> u8 {
        match &self.nodes[id] {
            ENode::Const(_) => 0,
            ENode::Ctor(_) => 1,
            ENode::Atom(_) => 2,
            ENode::App(_, _) => 3,
            ENode::Bin(_, _, _) => 4,
        }
    }

    /// Re-root `u` in the proof forest so `proof_edge[u]` becomes `None`,
    /// preserving all undirected proof edges and their justifications.
    fn reroot_proof_tree(&mut self, u: NodeId) {
        let mut chain: Vec<(NodeId, NodeId, Just)> = Vec::new();
        let mut cur = u;
        while let Some((parent, just)) = self.proof_edge[cur].clone() {
            chain.push((cur, parent, just));
            cur = parent;
        }
        self.proof_edge[u] = None;
        for (child, parent, just) in chain {
            self.proof_edge[parent] = Some((child, just));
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
        self.proof_edge[u] = Some((v, just));
        // Union in UF, preferring simpler canonical representatives.
        let keep_u = (self.rep_rank(ru), ru) <= (self.rep_rank(rv), rv);
        if keep_u {
            self.uf_parent[rv] = ru;
        } else {
            self.uf_parent[ru] = rv;
        }
        true
    }

    fn explain(&self, u: NodeId, v: NodeId, out: &mut Vec<HypId>) {
        if u == v {
            return;
        }
        let mut queue: VecDeque<(NodeId, NodeId)> = VecDeque::new();
        let mut visited: HashSet<(NodeId, NodeId)> = HashSet::new();
        queue.push_back((u, v));
        while let Some((x, y)) = queue.pop_front() {
            if x == y {
                continue;
            }
            let key = if x < y { (x, y) } else { (y, x) };
            if !visited.insert(key) {
                continue;
            }
            // Collect ancestors of `x` up to its proof-tree root.
            let mut ancestors: HashSet<NodeId> = HashSet::new();
            let mut cur = x;
            ancestors.insert(cur);
            while let Some((p, _)) = &self.proof_edge[cur] {
                cur = *p;
                ancestors.insert(cur);
            }
            // Walk up from `y` to find the lowest common ancestor.
            let mut lca = y;
            let mut edges: Vec<Just> = Vec::new();
            while !ancestors.contains(&lca) {
                let Some((p, just)) = &self.proof_edge[lca] else {
                    // Disconnected in proof forest (should never happen for equivalent nodes).
                    return;
                };
                edges.push(just.clone());
                lca = *p;
            }
            // Walk up from `x` to `lca`.
            let mut cx = x;
            while cx != lca {
                let Some((p, just)) = &self.proof_edge[cx] else {
                    return;
                };
                edges.push(just.clone());
                cx = *p;
            }
            for just in edges {
                match just {
                    Just::Axiom => {}
                    Just::Hyp(h) => push_hyp(out, h),
                    Just::Linear(hs) => {
                        for h in hs {
                            push_hyp(out, h);
                        }
                    }
                    Just::Congr(p, q) => match (&self.nodes[p], &self.nodes[q]) {
                        (ENode::Bin(_, a1, b1), ENode::Bin(_, a2, b2)) => {
                            queue.push_back((*a1, *a2));
                            queue.push_back((*b1, *b2));
                        }
                        (ENode::App(f1, args1), ENode::App(f2, args2)) => {
                            queue.push_back((*f1, *f2));
                            for (&a1, &a2) in args1.iter().zip(args2.iter()) {
                                queue.push_back((a1, a2));
                            }
                        }
                        _ => {}
                    },
                    Just::Eval(pairs) => {
                        for (a, b) in pairs {
                            queue.push_back((a, b));
                        }
                    }
                }
            }
        }
    }

    fn class_const(&self, root: NodeId) -> Option<(i128, NodeId)> {
        for (id, node) in self.nodes.iter().enumerate() {
            if let ENode::Const(c) = node {
                if self.find(id) == root {
                    return Some((*c, id));
                }
            }
        }
        None
    }

    fn propagate(&mut self, eval_app: &dyn Fn(&ITerm) -> Option<ITerm>) {
        for _ in 0..MAX_CC_ROUNDS {
            let mut changed = false;

            // 1. Congruence on App nodes.
            let mut app_sigs: HashMap<(NodeId, Vec<NodeId>), NodeId> = HashMap::new();
            let mut merges: Vec<(NodeId, NodeId, Just)> = Vec::new();
            let n = self.nodes.len();
            for id in 0..n {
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

            // 2. Congruence (including commutativity for + and *) on Bin nodes.
            let mut bin_sigs: HashMap<(IdxOp, NodeId, NodeId), NodeId> = HashMap::new();
            let mut comm_sigs: HashMap<(IdxOp, NodeId, NodeId), NodeId> = HashMap::new();
            for id in 0..n {
                if let ENode::Bin(op, a, b) = self.nodes[id] {
                    let fa = self.find(a);
                    let fb = self.find(b);
                    let sig = (op, fa, fb);
                    if let Some(&prev) = bin_sigs.get(&sig) {
                        if self.find(id) != self.find(prev) {
                            merges.push((id, prev, Just::Congr(id, prev)));
                        }
                    } else {
                        bin_sigs.insert(sig, id);
                    }
                    if matches!(op, IdxOp::Add | IdxOp::Mul) {
                        let csig = if fa <= fb { (op, fa, fb) } else { (op, fb, fa) };
                        if let Some(&prev) = comm_sigs.get(&csig) {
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
                        } else {
                            comm_sigs.insert(csig, id);
                        }
                    }
                }
            }

            for (u, v, j) in merges {
                if self.merge(u, v, j) {
                    changed = true;
                }
            }

            // 3. Constant folding & arithmetic identity propagation through e-classes.
            let mut eval_merges: Vec<(NodeId, NodeId, Just)> = Vec::new();
            let mut const_evals: Vec<(NodeId, i128, Just)> = Vec::new();
            let mut app_evals: Vec<(NodeId, ITerm, Just)> = Vec::new();
            let n = self.nodes.len();
            for id in 0..n {
                if let ENode::App(f, args) = &self.nodes[id] {
                    if !args.is_empty() && self.nodes.len() < MAX_NODES {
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
                        }
                    }
                    continue;
                }
                if let ENode::Bin(op, a, b) = self.nodes[id] {
                    let fa = self.find(a);
                    let fb = self.find(b);
                    let ca = self.class_const(fa);
                    let cb = self.class_const(fb);
                    if let (Some((x, na)), Some((y, nb))) = (ca, cb) {
                        let folded = match op {
                            IdxOp::Add => x.checked_add(y),
                            IdxOp::Sub => x.checked_sub(y),
                            IdxOp::Mul => x.checked_mul(y),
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
                    match op {
                        IdxOp::Add => {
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
                        IdxOp::Sub => {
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
                        IdxOp::Mul => {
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
                if self.merge(u, v, j) {
                    changed = true;
                }
            }
            for (u, z, j) in const_evals {
                let nz = self.intern_const(z);
                if self.merge(u, nz, j) {
                    changed = true;
                }
            }
            for (u, reduced, j) in app_evals {
                let rid = self.intern(&reduced);
                if self.merge(u, rid, j) {
                    changed = true;
                }
            }

            if !changed {
                break;
            }
        }
    }

    fn find_const_contradiction(&self) -> Option<Vec<HypId>> {
        let mut class_const: HashMap<NodeId, (i128, NodeId)> = HashMap::new();
        let mut class_ctor: HashMap<NodeId, (&str, NodeId)> = HashMap::new();
        for (id, node) in self.nodes.iter().enumerate() {
            let root = self.find(id);
            match node {
                ENode::Const(c) => {
                    if let Some(&(c0, n0)) = class_const.get(&root) {
                        if c0 != *c {
                            let mut used = Vec::new();
                            self.explain(n0, id, &mut used);
                            return Some(used);
                        }
                    } else {
                        class_const.insert(root, (*c, id));
                    }
                }
                ENode::Ctor(s) => {
                    if let Some(&(s0, n0)) = class_ctor.get(&root) {
                        if s0 != s.as_str() {
                            let mut used = Vec::new();
                            self.explain(n0, id, &mut used);
                            return Some(used);
                        }
                    } else {
                        class_ctor.insert(root, (s.as_str(), id));
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Look up the already-interned `NodeId` of `t` without mutating the graph.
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
                if let Some(cname) = Self::ctor_name(s.as_str()) {
                    self.intern_map.get(&ENode::Ctor(cname.to_string())).copied()
                } else {
                    self.lookup_atom(&norm)
                }
            }
            ITerm::Inst(inst) if inst.arguments.is_empty() => {
                if let crate::types::IndexHead::Function(id) = &inst.head {
                    if let Some(cname) = Self::ctor_name(id.as_str()) {
                        return self.intern_map.get(&ENode::Ctor(cname.to_string())).copied();
                    }
                }
                self.lookup_atom(&norm)
            }
            ITerm::TyFamily(fam, args) => {
                if args.is_empty() {
                    if let Some(cname) = Self::ctor_name(fam.as_str()) {
                        return self.intern_map.get(&ENode::Ctor(cname.to_string())).copied();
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

#[derive(Clone, Debug)]
struct Fact {
    hyp: HypId,
    prop: PTerm,
}

fn flatten_fact(hyp: HypId, prop: &PTerm, out: &mut Vec<Fact>) {
    let norm = normalize_prop(prop);
    match &norm {
        PTerm::Lit(true) => {}
        PTerm::And(a, b) => {
            flatten_fact(hyp, a, out);
            flatten_fact(hyp, b, out);
        }
        PTerm::Pred(PredFn::NonZero, a) => {
            out.push(Fact { hyp, prop: norm.clone() });
            out.push(Fact {
                hyp,
                prop: PTerm::Cmp(IdxCmp::Ne, a.clone(), Box::new(ITerm::Num("0".into()))),
            });
        }
        PTerm::Not(inner) => {
            if let PTerm::Pred(PredFn::NonZero, a) = inner.as_ref() {
                out.push(Fact { hyp, prop: norm.clone() });
                out.push(Fact {
                    hyp,
                    prop: PTerm::Cmp(IdxCmp::Eq, a.clone(), Box::new(ITerm::Num("0".into()))),
                });
            } else {
                out.push(Fact { hyp, prop: norm });
            }
        }
        _ => out.push(Fact { hyp, prop: norm }),
    }
}

fn intern_prop_terms(eg: &mut EGraph, p: &PTerm) {
    match p {
        PTerm::Cmp(_, a, b) | PTerm::Eq(a, b) => {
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
        PTerm::And(a, b) | PTerm::Or(a, b) => {
            intern_prop_terms(eg, a);
            intern_prop_terms(eg, b);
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

/// Assert an equality `a == b` (from `hyp`) into `eg`, plus affine-derived
/// atomic equalities such as `x + 1 == y + 1 => x == y` and `x + 2 == 5 => x == 3`.
fn assert_equality(eg: &mut EGraph, hyp: HypId, a: &ITerm, b: &ITerm) {
    let ia = eg.intern(a);
    let ib = eg.intern(b);
    eg.merge(ia, ib, Just::Hyp(hyp));

    let diff = Affine::of_term(a).add(&Affine::of_term(b).scale(-1));
    match diff.terms.as_slice() {
        [] => {
            if diff.constant != 0 {
                let n0 = eg.intern_const(0);
                let nc = eg.intern_const(diff.constant);
                eg.merge(n0, nc, Just::Hyp(hyp));
            }
        }
        [(t, c)] => {
            if *c != 0 && (-diff.constant) % *c == 0 {
                let val = (-diff.constant) / *c;
                let it = eg.intern(t);
                let iv = eg.intern_const(val);
                eg.merge(it, iv, Just::Hyp(hyp));
            }
        }
        [(t1, c1), (t2, c2)] => {
            if diff.constant == 0 && *c1 != 0 && *c1 == -*c2 {
                let i1 = eg.intern(t1);
                let i2 = eg.intern(t2);
                eg.merge(i1, i2, Just::Hyp(hyp));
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
            push_hyp(&mut used, f.hyp);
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
                    push_hyp(&mut used, f.hyp);
                    eg.explain(ia, ib, &mut used);
                    return Some(used);
                }
                if let (Some((ca, na)), Some((cb, nb))) = (eg.class_const(ra), eg.class_const(rb)) {
                    if !eval_cmp_i128(*op, ca, cb) {
                        let mut used = Vec::new();
                        push_hyp(&mut used, f.hyp);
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
                    push_hyp(&mut used, f1.hyp);
                    push_hyp(&mut used, f2.hyp);
                    return Some(used);
                }
            }
        }
    }
    None
}

fn check_cc_goal(
    eg: &EGraph,
    facts: &[Fact],
    goal: &PTerm,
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
                    trial.propagate(eval_app);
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
            if let Some(used) = check_cc_goal(eg, facts, &ne_goal, eval_app) {
                return Some(used);
            }
        }
        _ => {}
    }

    // Check if any hypothesis is congruent to the goal under the E-graph.
    for f in facts {
        let mut used = Vec::new();
        if eg.props_congruent(&f.prop, goal, &mut used) {
            push_hyp(&mut used, f.hyp);
            return Some(used);
        }
    }
    None
}

/// Build rewritten linear arithmetic hypotheses and their exact provenance.
fn build_la_context(
    eg: &EGraph,
    facts: &[Fact],
    sorts: &Sorts,
) -> (Vec<PTerm>, Vec<Vec<HypId>>) {
    let mut hyps: Vec<PTerm> = Vec::new();
    let mut deps: Vec<Vec<HypId>> = Vec::new();

    // 1. Rewrite every hypothesis fact to canonical E-graph representatives.
    for f in facts {
        let mut used = Vec::new();
        push_hyp(&mut used, f.hyp);
        let rewritten = eg.rewrite_prop_for_la(&f.prop, &mut used);
        if !hyps.contains(&rewritten) {
            hyps.push(rewritten);
            deps.push(used);
        }
    }

    // 2. Bridge equalities for `Bin` nodes that are merged with a non-`Bin`
    // representative (e.g. `k == f b + 1` or `a + b == 5`).
    for (id, node) in eg.nodes.iter().enumerate() {
        if matches!(node, ENode::Bin(_, _, _)) {
            let rep = eg.find(id);
            if rep != id && !matches!(eg.nodes[rep], ENode::Bin(_, _, _)) {
                let mut used = Vec::new();
                eg.explain(id, rep, &mut used);
                let lhs = eg.rewrite_term_for_la(&eg.node_terms[id], &mut used);
                let rhs = eg.node_terms[rep].clone();
                if lhs != rhs {
                    let eq = PTerm::Cmp(IdxCmp::Eq, Box::new(lhs), Box::new(rhs));
                    if !hyps.contains(&eq) {
                        hyps.push(eq);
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
                if !hyps.contains(&bound) {
                    hyps.push(bound);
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
                if !hyps.contains(&b1) {
                    hyps.push(b1);
                    deps.push(used.clone());
                }
                if !hyps.contains(&b2) {
                    hyps.push(b2);
                    deps.push(used);
                }
            }
            IntSort::Int | IntSort::WideSigned => {}
        }
    }

    (hyps, deps)
}

fn run_la(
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

fn collect_prop_terms(p: &PTerm, out: &mut Vec<ITerm>) {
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

/// Discover new equalities implied by linear arithmetic over e-graph
/// representatives (Nelson-Oppen Linear -> CC direction) and merge them into `eg`.
fn propagate_la_equalities(
    eg: &mut EGraph,
    la_hyps: &[PTerm],
    la_deps: &[Vec<HypId>],
    sorts: &Sorts,
    eval_app: &dyn Fn(&ITerm) -> Option<ITerm>,
) -> bool {
    // 1. Collect representatives that appear in LA constraints.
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
    // Also include small constant nodes present in the E-graph so `x <= 0` on
    // a `Nat` (or `x >= 3 && x <= 3`) merges `x` with `0` or `3`.
    for (id, node) in eg.nodes.iter().enumerate() {
        if matches!(node, ENode::Const(_)) {
            let r = eg.find(id);
            if !la_reps.contains(&r) {
                la_reps.push(r);
            }
        }
    }

    // Identify representatives that appear as arguments to `App`/`Bin` nodes
    // (merging these can trigger congruence closure).
    let mut interesting: HashSet<NodeId> = HashSet::new();
    for node in &eg.nodes {
        match node {
            ENode::App(f, args) => {
                interesting.insert(eg.find(*f));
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

    let mut discovered: Vec<(NodeId, NodeId, Vec<HypId>)> = Vec::new();
    let mut probes = 0usize;
    for i in 0..la_reps.len() {
        for j in (i + 1)..la_reps.len() {
            if probes >= MAX_LA_EQ_PROBES {
                break;
            }
            let r1 = la_reps[i];
            let r2 = la_reps[j];
            if eg.find(r1) == eg.find(r2) {
                continue;
            }
            // Skip pairs of distinct constants (would already be caught by UNSAT check).
            if matches!(eg.nodes[r1], ENode::Const(_) | ENode::Ctor(_))
                && matches!(eg.nodes[r2], ENode::Const(_) | ENode::Ctor(_))
            {
                continue;
            }
            if !interesting.contains(&r1) && !interesting.contains(&r2) {
                continue;
            }
            probes += 1;
            let eq_goal = PTerm::Cmp(
                IdxCmp::Eq,
                Box::new(eg.node_terms[r1].clone()),
                Box::new(eg.node_terms[r2].clone()),
            );
            if let Some(used) = run_la(la_hyps, la_deps, &eq_goal, &[], sorts) {
                discovered.push((r1, r2, used));
            }
        }
        if probes >= MAX_LA_EQ_PROBES {
            break;
        }
    }

    let mut merged_any = false;
    for (r1, r2, used) in discovered {
        if eg.merge(r1, r2, Just::Linear(used)) {
            merged_any = true;
        }
    }
    if merged_any {
        eg.propagate(eval_app);
    }
    merged_any
}

fn pick_split(facts: &[Fact]) -> Option<(usize, HypId, PTerm, PTerm)> {
    // 1. Prefer explicit disjunctions `a || b` (including De Morgan `Not (a && b)`).
    for (idx, f) in facts.iter().enumerate() {
        if let PTerm::Or(a, b) = &f.prop {
            return Some((idx, f.hyp, (**a).clone(), (**b).clone()));
        }
    }
    // 2. Fall back to splitting numeric disequalities `a /= b` into `a < b || b < a`.
    for (idx, f) in facts.iter().enumerate() {
        if let PTerm::Cmp(IdxCmp::Ne, a, b) = &f.prop {
            let is_ctor = |t: &ITerm| match t {
                ITerm::Var(s) | ITerm::Fn(s) => EGraph::ctor_name(s.as_str()).is_some(),
                ITerm::TyFamily(s, args) => args.is_empty() && EGraph::ctor_name(s.as_str()).is_some(),
                _ => false,
            };
            if !is_ctor(a) && !is_ctor(b) {
                return Some((
                    idx,
                    f.hyp,
                    PTerm::Cmp(IdxCmp::Lt, a.clone(), b.clone()),
                    PTerm::Cmp(IdxCmp::Lt, b.clone(), a.clone()),
                ));
            }
        }
    }
    None
}

fn solve_branch(
    facts: &[Fact],
    goal: &PTerm,
    sorts: &Sorts,
    eval_app: &dyn Fn(&ITerm) -> Option<ITerm>,
    split_depth: usize,
    budget: &mut usize,
) -> Option<Vec<HypId>> {
    let goal = normalize_prop(goal);

    if matches!(goal, PTerm::Lit(true)) {
        return Some(Vec::new());
    }

    // Invertible conjunction split on the goal.
    if let PTerm::And(a, b) = &goal {
        let mut u1 = solve_branch(facts, a, sorts, eval_app, split_depth, budget)?;
        let u2 = solve_branch(facts, b, sorts, eval_app, split_depth, budget)?;
        merge_hyps(&mut u1, &u2);
        return Some(u1);
    }

    // Build and saturate the E-graph for this branch.
    let mut eg = EGraph::new();
    for f in facts {
        intern_prop_terms(&mut eg, &f.prop);
    }
    intern_prop_terms(&mut eg, &goal);
    for f in facts {
        match &f.prop {
            PTerm::Eq(a, b) | PTerm::Cmp(IdxCmp::Eq, a, b) => {
                assert_equality(&mut eg, f.hyp, a, b);
            }
            _ => {}
        }
    }
    eg.propagate(eval_app);

    // Nelson-Oppen combination loop: CC <-> Linear Arithmetic.
    for round in 0..MAX_NO_ROUNDS {
        if let Some(used) = check_cc_contradiction(&eg, facts) {
            return Some(used);
        }
        if let Some(used) = check_cc_goal(&eg, facts, &goal, eval_app) {
            return Some(used);
        }

        // For disjunctive goals, try proving either disjunct directly before
        // paying for LA/case splitting.
        if let PTerm::Or(a, b) = &goal {
            if let Some(used) = check_cc_goal(&eg, facts, a, eval_app)
                .or_else(|| check_cc_goal(&eg, facts, b, eval_app))
            {
                return Some(used);
            }
        }

        // CC -> Linear Arithmetic.
        let (la_hyps, la_deps) = build_la_context(&eg, facts, sorts);
        let mut goal_deps = Vec::new();
        let rewritten_goal = eg.rewrite_prop_for_la(&goal, &mut goal_deps);

        if let Some(used) = run_la(&la_hyps, &la_deps, &rewritten_goal, &goal_deps, sorts) {
            return Some(used);
        }
        // Check if the hypotheses alone are linearly unsatisfiable (ex falso).
        if let Some(used) = run_la(&la_hyps, &la_deps, &PTerm::Lit(false), &[], sorts) {
            return Some(used);
        }
        if let PTerm::Or(a, b) = &goal {
            let mut gd_a = Vec::new();
            let ra = eg.rewrite_prop_for_la(a, &mut gd_a);
            if let Some(used) = run_la(&la_hyps, &la_deps, &ra, &gd_a, sorts) {
                return Some(used);
            }
            let mut gd_b = Vec::new();
            let rb = eg.rewrite_prop_for_la(b, &mut gd_b);
            if let Some(used) = run_la(&la_hyps, &la_deps, &rb, &gd_b, sorts) {
                return Some(used);
            }
        }

        // Linear Arithmetic -> CC equality sharing.
        if round + 1 < MAX_NO_ROUNDS
            && propagate_la_equalities(&mut eg, &la_hyps, &la_deps, sorts, eval_app)
        {
            continue;
        }
        break;
    }

    // Bounded case splitting on disjunctive hypotheses.
    if split_depth > 0 && *budget > 0 {
        if let Some((idx, hyp, left, right)) = pick_split(facts) {
            *budget -= 1;
            let mut base: Vec<Fact> = Vec::with_capacity(facts.len());
            for (i, f) in facts.iter().enumerate() {
                if i != idx {
                    base.push(f.clone());
                }
            }
            let mut left_facts = base.clone();
            flatten_fact(hyp, &left, &mut left_facts);
            if let Some(mut u1) = solve_branch(&left_facts, &goal, sorts, eval_app, split_depth - 1, budget) {
                let mut right_facts = base;
                flatten_fact(hyp, &right, &mut right_facts);
                if let Some(u2) = solve_branch(&right_facts, &goal, sorts, eval_app, split_depth - 1, budget) {
                    merge_hyps(&mut u1, &u2);
                    push_hyp(&mut u1, hyp);
                    return Some(u1);
                }
            }
        }
    }

    // General negation goal `Not p`: try proving `False` under assumption `p`.
    if let PTerm::Not(inner) = &goal {
        if *budget > 0 {
            *budget -= 1;
            let mut extended = facts.to_vec();
            flatten_fact(SENTINEL_HYP, inner, &mut extended);
            if let Some(used) = solve_branch(
                &extended,
                &PTerm::Lit(false),
                sorts,
                eval_app,
                split_depth.min(2),
                budget,
            ) {
                return Some(used);
            }
        }
    }

    // Disjunctive goal fallback when no case split closed it directly.
    if let PTerm::Or(a, b) = &goal {
        if let Some(u) = solve_branch(facts, a, sorts, eval_app, 0, budget)
            .or_else(|| solve_branch(facts, b, sorts, eval_app, 0, budget))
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
    let used = solve_branch(&facts, goal, sorts, eval_app, MAX_SPLIT_DEPTH, &mut budget)?;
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
}
