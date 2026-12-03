//! Congruence closure (E-graph with proof-forest explanations), bounded
//! propositional case-splitting, algebraic constructor theory (injectivity,
//! disjointness / `noConfusion`, and acyclicity), and Nelson-Oppen theory
//! combination with linear integer arithmetic for the `grind` tactic.
//!
//! Proof-producing explanations follow Nieuwenhuis & Oliveras ("Proof-Producing
//! Congruence Closure", RTA 2005 / Inf. Comput. 2007), Philip Zucker's
//! proof-producing union-find / ground-completion formulation, and Lean 4
//! `grind`'s constructor internalization (`noConfusion` + injectivity).
//!
//! Every discharged goal returns the exact subset of scoped evidence item
//! indices (`0..num_ev_items`) that justified the derivation so that mutable
//! evidence invalidation (`stale evidence`) remains sound.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::omega::{omega_entails, OmegaCert, OmegaCitation, OmegaProof};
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
const MAX_SIMPLEX_PIVOTS: usize = 512;
const MAX_BUCKET_PROBES: usize = 512;
const MAX_FALLBACK_PROBES: usize = 256;
/// Cap on Presburger (`omega`) fallback probes during a single
/// `propagate_la_equalities` round so candidate equality sharing stays bounded.
const MAX_OMEGA_PROBES: usize = 64;
const MAX_SPLIT_DEPTH: usize = 4;
const MAX_SPLIT_BRANCHES: usize = 32;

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

#[derive(Clone, Debug)]
enum Just {
    Axiom,
    Hyp(HypId),
    Linear(Vec<HypId>),
    Congr(NodeId, NodeId),
    /// Constructor injectivity: `a_i == b_i` justified by `C(a_1..a_k) == C(b_1..b_k)`.
    Inj(NodeId, NodeId),
    Eval(Vec<(NodeId, NodeId)>),
}

#[derive(Clone)]
struct EGraph<'a> {
    nodes: Vec<ENode>,
    node_terms: Vec<ITerm>,
    intern_map: HashMap<ENode, NodeId>,
    atoms: Vec<ITerm>,
    uf_parent: Vec<NodeId>,
    /// Uncompressed spanning forest of merge justifications so `explain(u, v)`
    /// recovers the exact minimal set of hypotheses connecting `u` and `v`.
    proof_edge: Vec<Option<(NodeId, Just)>>,
    ctor_info: &'a dyn Fn(&str) -> Option<CtorInfo>,
}

impl<'a> EGraph<'a> {
    fn new(ctor_info: &'a dyn Fn(&str) -> Option<CtorInfo>) -> Self {
        Self {
            nodes: Vec::new(),
            node_terms: Vec::new(),
            intern_map: HashMap::new(),
            atoms: Vec::new(),
            uf_parent: Vec::new(),
            proof_edge: Vec::new(),
            ctor_info,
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

    fn intern_ctor(&mut self, owner: String, name: String, args: Vec<NodeId>, term: ITerm) -> NodeId {
        self.alloc(ENode::Ctor { owner, name, args }, term)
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
            ("Data.Core.Nil", 0) => Some(("Data.Core.List".to_string(), clean.to_string())),
            ("Data.Core.Cons", 2) => Some(("Data.Core.List".to_string(), clean.to_string())),
            ("Data.Core.None" | "Data.Option.None", 0) => {
                Some(("Data.Core.Option".to_string(), "Data.Core.None".to_string()))
            }
            ("Data.Core.Some" | "Data.Option.Some", 1) => {
                Some(("Data.Core.Option".to_string(), "Data.Core.Some".to_string()))
            }
            ("Data.Core.Ok", 1) | ("Data.Core.Err", 1) => {
                Some(("Data.Core.Result".to_string(), clean.to_string()))
            }
            _ => None,
        }
    }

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

    fn find(&self, mut x: NodeId) -> NodeId {
        while self.uf_parent[x] != x {
            x = self.uf_parent[x];
        }
        x
    }

    fn rep_rank(&self, id: NodeId) -> u8 {
        match &self.nodes[id] {
            ENode::Const(_) => 0,
            ENode::Ctor { args, .. } if args.is_empty() => 1,
            ENode::Atom(_) => 2,
            ENode::Ctor { .. } | ENode::App(_, _) => 3,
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
                        (
                            ENode::Ctor { args: args1, .. },
                            ENode::Ctor { args: args2, .. },
                        ) => {
                            for (&a1, &a2) in args1.iter().zip(args2.iter()) {
                                queue.push_back((a1, a2));
                            }
                        }
                        _ => {}
                    },
                    Just::Inj(p, q) => {
                        queue.push_back((p, q));
                    }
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
        loop {
            let mut changed = false;

            // 1. Congruence on App and Ctor nodes, plus Constructor Injectivity.
            let mut app_sigs: HashMap<(NodeId, Vec<NodeId>), NodeId> = HashMap::new();
            let mut ctor_sigs: HashMap<(&str, Vec<NodeId>), NodeId> = HashMap::new();
            let mut ctor_by_class: HashMap<(NodeId, &str, usize), NodeId> = HashMap::new();
            let mut merges: Vec<(NodeId, NodeId, Just)> = Vec::new();
            let n = self.nodes.len();
            for id in 0..n {
                match &self.nodes[id] {
                    ENode::App(f, args) => {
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
                    ENode::Ctor { name, args, .. } if !args.is_empty() => {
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
                    _ => {}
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

    /// Detect directed constructor-subterm cycles across e-classes (`x == C(... x ...)`),
    /// returning the minimal set of hypothesis IDs linking the cycle edges.
    fn find_ctor_cycle(&self) -> Option<Vec<HypId>> {
        let mut adj: HashMap<NodeId, Vec<(NodeId, NodeId, NodeId)>> = HashMap::new();
        for (id, node) in self.nodes.iter().enumerate() {
            if let ENode::Ctor { args, .. } = node {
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
        let mut class_const: HashMap<NodeId, (i128, NodeId)> = HashMap::new();
        let mut class_ctor: HashMap<(NodeId, &str), (&str, NodeId)> = HashMap::new();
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
                ENode::Ctor { owner, name, .. } => {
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
                _ => {}
            }
        }
        self.find_ctor_cycle()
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

    // 2. Bridge equalities for `Bin` nodes merged with any distinct representative
    // (either non-`Bin` like `k == f b + 1`, or another `Bin` merged via
    // constructor injectivity like `Some (x + 1) == Some (y + 2)`).
    for (id, node) in eg.nodes.iter().enumerate() {
        if matches!(node, ENode::Bin(_, _, _)) {
            let rep = eg.find(id);
            if rep != id {
                let mut used = Vec::new();
                eg.explain(id, rep, &mut used);
                let lhs = eg.rewrite_term_for_la(&eg.node_terms[id], &mut used);
                let rhs = eg.rewrite_term_for_la(&eg.node_terms[rep], &mut used);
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

fn omega_proof_uses_negated_goal(proof: &OmegaProof) -> bool {
    fn visit_cit(c: &OmegaCitation) -> bool {
        matches!(c, OmegaCitation::NegatedGoal(_))
    }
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

// ============================================================================
// Exact-Rational Arithmetic, Zero-Weight SCC Extraction, and Simplex MBTC
// ============================================================================

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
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
    fn new(mut num: i128, mut den: i128) -> Option<Self> {
        if den == 0 {
            return None;
        }
        if den < 0 {
            num = num.checked_neg()?;
            den = den.checked_neg()?;
        }
        if num == 0 {
            return Some(Self { num: 0, den: 1 });
        }
        let g = gcd_u128(num.unsigned_abs(), den.unsigned_abs()) as i128;
        Some(Self { num: num / g, den: den / g })
    }

    fn from_int(n: i128) -> Self {
        Self { num: n, den: 1 }
    }

    fn zero() -> Self {
        Self { num: 0, den: 1 }
    }

    fn is_zero(self) -> bool {
        self.num == 0
    }

    fn is_pos(self) -> bool {
        self.num > 0
    }

    fn is_neg(self) -> bool {
        self.num < 0
    }

    fn neg(self) -> Option<Self> {
        Some(Self { num: self.num.checked_neg()?, den: self.den })
    }

    fn checked_add(self, rhs: Self) -> Option<Self> {
        let g = gcd_u128(self.den.unsigned_abs(), rhs.den.unsigned_abs()) as i128;
        let a = self.num.checked_mul(rhs.den / g)?;
        let b = rhs.num.checked_mul(self.den / g)?;
        let num = a.checked_add(b)?;
        let den = (self.den / g).checked_mul(rhs.den)?;
        Self::new(num, den)
    }

    fn checked_sub(self, rhs: Self) -> Option<Self> {
        self.checked_add(rhs.neg()?)
    }

    fn checked_mul(self, rhs: Self) -> Option<Self> {
        if self.num == 0 || rhs.num == 0 {
            return Some(Self::zero());
        }
        let g1 = gcd_u128(self.num.unsigned_abs(), rhs.den.unsigned_abs()) as i128;
        let g2 = gcd_u128(rhs.num.unsigned_abs(), self.den.unsigned_abs()) as i128;
        let num = (self.num / g1).checked_mul(rhs.num / g2)?;
        let den = (self.den / g2).checked_mul(rhs.den / g1)?;
        Self::new(num, den)
    }

    fn checked_div(self, rhs: Self) -> Option<Self> {
        if rhs.num == 0 {
            return None;
        }
        self.checked_mul(Self::new(rhs.den, rhs.num)?)
    }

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
    fn diff_lt_one(self, rhs: Self) -> bool {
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
    let get_var = |t: &ITerm, vars: &mut Vec<ITerm>| -> usize {
        if let Some(pos) = vars.iter().position(|v| v == t) {
            pos + 1
        } else {
            vars.push(t.clone());
            vars.len()
        }
    };

    // Directed edge `(src, dst, weight)` represents `dst - src <= weight`.
    let mut edges: Vec<(usize, usize, i128)> = Vec::new();
    let add_le_terms = |terms: &[(ITerm, i128)], rhs: i128, vars: &mut Vec<ITerm>, edges: &mut Vec<(usize, usize, i128)>| {
        match terms {
            [] => {
                if rhs < 0 {
                    edges.push((0, 0, rhs));
                }
            }
            [(t, c)] if *c != 0 => {
                let v = get_var(t, vars);
                if *c > 0 {
                    if let Some(ub) = floor_div_i128(rhs, *c) {
                        edges.push((0, v, ub));
                    }
                } else if let Some(pos_c) = c.checked_neg() {
                    if let Some(w) = floor_div_i128(rhs, pos_c) {
                        edges.push((v, 0, w));
                    }
                }
            }
            [(t1, c1), (t2, c2)] if *c1 != 0 && *c1 == -*c2 => {
                let v1 = get_var(t1, vars);
                let v2 = get_var(t2, vars);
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
        add_le_terms(&c.terms, c.rhs, &mut vars, &mut edges);
        if c.is_eq {
            if let Some(neg_rhs) = c.rhs.checked_neg() {
                let neg_terms: Option<Vec<(ITerm, i128)>> = c
                    .terms
                    .iter()
                    .map(|(t, k)| Some((t.clone(), k.checked_neg()?)))
                    .collect();
                if let Some(nt) = neg_terms {
                    add_le_terms(&nt, neg_rhs, &mut vars, &mut edges);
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
        on_stack: Vec<bool>,
        stack: Vec<usize>,
        sccs: Vec<Vec<usize>>,
    }
    impl<'a> Tarjan<'a> {
        fn dfs(&mut self, v: usize) {
            self.indices[v] = self.index;
            self.lowlink[v] = self.index;
            self.index += 1;
            self.stack.push(v);
            self.on_stack[v] = true;

            for &w in &self.adj[v] {
                if self.indices[w] == usize::MAX {
                    self.dfs(w);
                    if self.lowlink[w] < self.lowlink[v] {
                        self.lowlink[v] = self.lowlink[w];
                    }
                } else if self.on_stack[w] && self.indices[w] < self.lowlink[v] {
                    self.lowlink[v] = self.indices[w];
                }
            }

            if self.lowlink[v] == self.indices[v] {
                let mut comp = Vec::new();
                while let Some(w) = self.stack.pop() {
                    self.on_stack[w] = false;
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
        on_stack: vec![false; n],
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
    values: Vec<Rat>,
    tight: Vec<bool>,
}

impl SimplexModel {
    fn eval_term(&self, t: &ITerm) -> Option<Rat> {
        let norm = t.normalize();
        if let ITerm::Num(s) = &norm {
            return s.as_str().parse::<i128>().ok().map(Rat::from_int);
        }
        if let Some(pos) = self.vars.iter().position(|v| v == &norm) {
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
        self.vars
            .iter()
            .position(|v| v == &norm)
            .is_some_and(|pos| self.tight[pos])
    }
}

enum SimplexOutcome {
    Sat(SimplexModel),
    Unsat,
    Overflow,
}

/// Compact exact-rational Dutertre-de Moura Simplex feasibility solver for
/// Model-Based Theory Combination (MBTC), with anti-collision interior seeding
/// and post-SAT slack nudging.
fn simplex_mbtc_model(constraints: &[LinConstraint], sorts: &Sorts) -> SimplexOutcome {
    let mut vars: Vec<ITerm> = Vec::new();
    let get_var = |t: &ITerm, vars: &mut Vec<ITerm>| -> usize {
        if let Some(pos) = vars.iter().position(|v| v == t) {
            pos
        } else {
            let idx = vars.len();
            vars.push(t.clone());
            idx
        }
    };

    // Collect all original variables mentioned in linear constraints.
    for c in constraints {
        for (t, coeff) in &c.terms {
            if *coeff != 0 {
                get_var(t, &mut vars);
            }
        }
    }
    let num_orig = vars.len();
    if num_orig == 0 {
        return SimplexOutcome::Sat(SimplexModel {
            vars,
            values: Vec::new(),
            tight: Vec::new(),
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
    // representing `basic_var = sum(coeff * nonbasic_var)`.
    let mut rows: Vec<(usize, Vec<(usize, Rat)>)> = Vec::new();
    for c in constraints {
        match c.terms.as_slice() {
            [] => {
                if c.rhs < 0 || (c.is_eq && c.rhs != 0) {
                    return SimplexOutcome::Unsat;
                }
            }
            [(t, coeff)] if *coeff != 0 => {
                let v = get_var(t, &mut vars);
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
                    // coeff < 0: (-coeff) * v >= -rhs => v >= ceil(-rhs / -coeff) = -floor(rhs / -coeff)
                    let Some(neg_rhs) = c.rhs.checked_neg() else {
                        return SimplexOutcome::Overflow;
                    };
                    let Some(lb) = floor_div_i128(neg_rhs, -*coeff) else {
                        return SimplexOutcome::Overflow;
                    };
                    // Wait: if -coeff * v >= -rhs, exact ceil(-rhs / -coeff):
                    // For example -2*v <= -1 => 2*v >= 1 => v >= 1 (ceil(1/2) = 1).
                    // `ceil(a / b) = floor((a + b - 1) / b)` for b > 0.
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
                        let v = get_var(t, &mut vars);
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
            // SAT! Run one post-SAT slack nudge pass to separate any accidental
            // equalities created by pivoting onto a shared bound.
            let mut is_basic = vec![false; total_vars];
            for &(bv, _) in &rows {
                is_basic[bv] = true;
            }
            let mut tight = vec![false; num_orig];
            for nb in 0..num_orig {
                if is_basic[nb] {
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
                    for &(bv, ref row_terms) in &rows {
                        let Some(&(_, a)) = row_terms.iter().find(|&&(v, _)| v == nb) else {
                            continue;
                        };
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
                    tight[nb] = true;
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
                            for &(bv, ref row_terms) in &rows {
                                if let Some(&(_, a)) = row_terms.iter().find(|&&(v, _)| v == nb) {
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
                        || row_terms.iter().all(|&(nb, _)| nb < num_orig && tight[nb]);
                    tight[bv] = pinned;
                }
            }
            return SimplexOutcome::Sat(SimplexModel {
                vars,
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

        // Update values before pivoting.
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
        for (other_idx, &(other_b, ref other_terms)) in rows.iter().enumerate() {
            if other_idx == row_idx {
                continue;
            }
            if let Some(&(_, coeff)) = other_terms.iter().find(|&&(v, _)| v == nb) {
                let Some(inc) = coeff.checked_mul(delta_nb) else {
                    return SimplexOutcome::Overflow;
                };
                let Some(nv) = val[other_b].checked_add(inc) else {
                    return SimplexOutcome::Overflow;
                };
                val[other_b] = nv;
            }
        }

        // Pivot row `row_idx`: solve `b = a_bn * nb + sum(c_j * x_j)` for `nb`:
        // `nb = (1 / a_bn) * b + sum((-c_j / a_bn) * x_j)`.
        let Some(inv_a) = Rat::from_int(1).checked_div(a_bn) else {
            return SimplexOutcome::Overflow;
        };
        let mut new_pivot_row: Vec<(usize, Rat)> = Vec::with_capacity(rows[row_idx].1.len());
        new_pivot_row.push((b, inv_a));
        for &(v, c) in &rows[row_idx].1 {
            if v == nb {
                continue;
            }
            let Some(neg_c) = c.neg() else {
                return SimplexOutcome::Overflow;
            };
            let Some(nc) = neg_c.checked_div(a_bn) else {
                return SimplexOutcome::Overflow;
            };
            if !nc.is_zero() {
                new_pivot_row.push((v, nc));
            }
        }
        new_pivot_row.sort_by_key(|(v, _)| *v);
        rows[row_idx] = (nb, new_pivot_row.clone());

        // Substitute `nb` out of all other rows.
        for (other_idx, (_, other_terms)) in rows.iter_mut().enumerate() {
            if other_idx == row_idx {
                continue;
            }
            let Some(pos) = other_terms.iter().position(|&(v, _)| v == nb) else {
                continue;
            };
            let (_, factor) = other_terms.remove(pos);
            for &(pv, pc) in &new_pivot_row {
                let Some(add_c) = factor.checked_mul(pc) else {
                    return SimplexOutcome::Overflow;
                };
                if add_c.is_zero() {
                    continue;
                }
                if let Some(ep) = other_terms.iter().position(|&(v, _)| v == pv) {
                    let Some(sum) = other_terms[ep].1.checked_add(add_c) else {
                        return SimplexOutcome::Overflow;
                    };
                    if sum.is_zero() {
                        other_terms.remove(ep);
                    } else {
                        other_terms[ep].1 = sum;
                    }
                } else {
                    other_terms.push((pv, add_c));
                }
            }
            other_terms.sort_by_key(|(v, _)| *v);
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
                            if interesting.contains(&f1) || interesting.contains(&f2) {
                                try_certify_merge(
                                    eg,
                                    f1,
                                    f2,
                                    &mut probes,
                                    &mut omega_probes,
                                    &mut merged_any,
                                );
                            }
                        }
                    }
                    DiffEq::VarConst(t, c) => {
                        if let Some(i1) = eg.lookup(&t) {
                            let f1 = eg.find(i1);
                            if interesting.contains(&f1)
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
                if !interesting.contains(&fr) || eg.class_const(fr).is_some() {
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
                    if !interesting.contains(&f1) && !interesting.contains(&f2) {
                        continue;
                    }
                    try_certify_merge(
                        eg,
                        f1,
                        f2,
                        &mut probes,
                        &mut omega_probes,
                        &mut merged_any,
                    );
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
                    if f1 == f2 || (!interesting.contains(&f1) && !interesting.contains(&f2)) {
                        continue;
                    }
                    let before = probes;
                    try_certify_merge(
                        eg,
                        f1,
                        f2,
                        &mut probes,
                        &mut omega_probes,
                        &mut merged_any,
                    );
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
        eg.propagate(eval_app);
    }
    merged_any
}

fn pick_split(
    facts: &[Fact],
    ctor_info: &dyn Fn(&str) -> Option<CtorInfo>,
) -> Option<(usize, HypId, PTerm, PTerm)> {
    // 1. Prefer explicit disjunctions `a || b` (including De Morgan `Not (a && b)`).
    for (idx, f) in facts.iter().enumerate() {
        if let PTerm::Or(a, b) = &f.prop {
            return Some((idx, f.hyp, (**a).clone(), (**b).clone()));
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
    let mut eg = EGraph::new(ctor_info);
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

    // Every continuing round shares a new equality. Saturate the bounded
    // graph to a fixed point rather than truncating valid proof chains.
    loop {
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

        // CC -> Linear Arithmetic (fast rational path first, then Presburger `omega` fallback).
        let (la_hyps, la_deps) = build_la_context(&eg, facts, sorts);
        let mut goal_deps = Vec::new();
        let rewritten_goal = eg.rewrite_prop_for_la(&goal, &mut goal_deps);

        if let Some(used) = run_la_fast(&la_hyps, &la_deps, &rewritten_goal, &goal_deps, sorts) {
            return Some(used);
        }
        // Check if the hypotheses alone are linearly unsatisfiable (ex falso).
        if !matches!(rewritten_goal, PTerm::Lit(false)) {
            if let Some(used) = run_la_fast(&la_hyps, &la_deps, &PTerm::Lit(false), &[], sorts) {
                return Some(used);
            }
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

        // Presburger (`omega`) fallback for integer GCD cuts, parity, and `IntSplit`.
        if let Some(used) = run_la_omega(&la_hyps, &la_deps, &rewritten_goal, &goal_deps, sorts) {
            return Some(used);
        }
        if !matches!(rewritten_goal, PTerm::Lit(false)) {
            if let Some(used) = run_la_omega(&la_hyps, &la_deps, &PTerm::Lit(false), &[], sorts) {
                return Some(used);
            }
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
        if propagate_la_equalities(&mut eg, &la_hyps, &la_deps, sorts, eval_app) {
            continue;
        }
        break;
    }

    // Bounded case splitting on disjunctive hypotheses.
    if split_depth > 0 && *budget > 0 {
        if let Some((idx, hyp, left, right)) = pick_split(facts, ctor_info) {
            *budget -= 1;
            let mut base: Vec<Fact> = Vec::with_capacity(facts.len());
            for (i, f) in facts.iter().enumerate() {
                if i != idx {
                    base.push(f.clone());
                }
            }
            let mut left_facts = base.clone();
            flatten_fact(hyp, &left, &mut left_facts);
            if let Some(mut u1) = solve_branch(&left_facts, &goal, sorts, eval_app, ctor_info, split_depth - 1, budget) {
                let mut right_facts = base;
                flatten_fact(hyp, &right, &mut right_facts);
                if let Some(u2) = solve_branch(&right_facts, &goal, sorts, eval_app, ctor_info, split_depth - 1, budget) {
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
        if let Some(u) = solve_branch(facts, a, sorts, eval_app, ctor_info, 0, budget)
            .or_else(|| solve_branch(facts, b, sorts, eval_app, ctor_info, 0, budget))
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
                app("Data.Core.Some", vec![app("Pair", vec![var("a"), var("c")])]),
                app("Data.Core.Some", vec![app("Pair", vec![var("b"), var("d")])]),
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
            &[eq(app("Data.Core.Some", vec![var("a")]), app("Data.Core.Some", vec![var("b")]))],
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
                app("Data.Core.Some", vec![add(var("x"), num(1))]),
                app("Data.Core.Some", vec![add(var("y"), num(2))]),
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
            eq(var("opt"), app("Data.Core.Some", vec![var("x")])),
            eq(var("opt"), var("Data.Core.None")),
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
}
