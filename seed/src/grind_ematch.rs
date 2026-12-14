//! Congruence-aware, pattern-guided E-matching and quantifier saturation for `grind`.
//!
//! Design follows Leonardo de Moura and Nikolaj Bjørner,
//! *"Efficient E-Matching for SMT Solvers"* (CADE 2007):
//! - Extracts multi-binder `QuantRule`s from `PTerm::Forall` hypotheses.
//! - Selects minimal covering trigger patterns (`EMPat`) over bound variables
//!   (including multi-patterns when no single term covers every binder).
//! - Indexes E-graph nodes by `(head, arity)` and e-class membership (`EMIndex`)
//!   and matches patterns modulo E-graph equivalence (`uf_parent`), collecting
//!   exact proof-forest explanation pairs for every traversed congruence edge.
//! - Enforces domain soundness (`Nat` binders only instantiate with e-classes
//!   provably `>= 0`, recording any supporting lower-bound hypothesis deps).
//! - Interleaves E-matching and modulo-CC/LA modus ponens (`PTerm::Implies`)
//!   inside `solve_branch`'s Nelson-Oppen saturation loop.

use std::collections::{HashMap, HashSet};

use super::{
    assert_equality_deps, check_cc_goal, flatten_fact_with_deps, intern_prop_terms, merge_hyps,
    push_fact_deps, push_hyp, run_la_fast, EGraph, ENode, Fact, HypId, Just, NodeId,
};
use crate::types::{ITerm, IdxCmp, IdxOp, IndexHead, IntSort, PTerm, Sorts, Ty};

const MAX_QUANT_BINDERS: usize = 8;
const MAX_TRIGGERS_PER_RULE: usize = 4;
const MAX_EMATCH_INSTS: usize = 64;
const MAX_PATTERNLESS_INSTS_PER_RULE: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BinderSort {
    Nat,
    Int,
    Any,
}

impl BinderSort {
    fn from_ty(ty: &Ty) -> Self {
        match ty {
            Ty::Nat => Self::Nat,
            Ty::Int => Self::Int,
            Ty::Prim(s) if s.is_int_like() && !s.is_signed() => Self::Nat,
            Ty::Prim(s) if s.is_int_like() => Self::Int,
            _ => Self::Any,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum EMPat {
    Var(usize),
    Const(i128),
    Ground(ITerm),
    App(String, Vec<EMPat>),
    Bin(IdxOp, Box<EMPat>, Box<EMPat>),
}

impl EMPat {
    #[crate::grows_stack]
    fn vars_mask(&self) -> u32 {
        match self {
            Self::Var(i) => 1u32 << (*i as u32),
            Self::Const(_) | Self::Ground(_) => 0,
            Self::App(_, args) => args.iter().fold(0, |m, a| m | a.vars_mask()),
            Self::Bin(_, a, b) => a.vars_mask() | b.vars_mask(),
        }
    }

    fn is_app(&self) -> bool {
        matches!(self, Self::App(_, _))
    }

    #[crate::grows_stack]
    fn depth(&self) -> usize {
        match self {
            Self::Var(_) | Self::Const(_) | Self::Ground(_) => 0,
            Self::App(_, args) => 1 + args.iter().map(Self::depth).max().unwrap_or(0),
            Self::Bin(_, a, b) => 1 + a.depth().max(b.depth()),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct QuantRule {
    pub(super) hyp: HypId,
    pub(super) extra_deps: Vec<HypId>,
    pub(super) binders: Vec<(String, BinderSort)>,
    pub(super) body: PTerm,
    pub(super) triggers: Vec<Vec<EMPat>>,
}

#[derive(Default)]
pub(super) struct EmatchState {
    seen_insts: HashSet<(usize, Vec<NodeId>)>,
    fired_implies: HashSet<usize>,
    pub(super) total_insts: usize,
}

struct EMIndex {
    class_members: Vec<Vec<NodeId>>,
    app_by_head: HashMap<(String, usize), Vec<NodeId>>,
    bin_by_op: [Vec<NodeId>; 3],
}

fn canonical_head_name(raw: &str) -> &str {
    let s = raw.strip_prefix("ctor:").unwrap_or(raw);
    s.strip_prefix("fn:").unwrap_or(s)
}

fn node_head_and_args<'a>(eg: &'a EGraph<'_>, id: NodeId) -> Option<(&'a str, &'a [NodeId])> {
    match &eg.nodes[id] {
        ENode::App(f, args) => {
            let head = match &eg.node_terms[*f] {
                ITerm::Fn(s) | ITerm::Var(s) => canonical_head_name(s.as_str()),
                ITerm::Inst(inst) if inst.dictionaries.is_empty() && inst.arguments.is_empty() => {
                    match &inst.head {
                        IndexHead::Function(s) => canonical_head_name(s.as_str()),
                        _ => return None,
                    }
                }
                _ => return None,
            };
            Some((head, args.as_slice()))
        }
        ENode::Ctor { name, args, .. } => {
            Some((canonical_head_name(name.as_str()), args.as_slice()))
        }
        _ => None,
    }
}

impl EMIndex {
    #[crate::grows_stack]
    fn build(eg: &EGraph<'_>) -> Self {
        let n = eg.nodes.len();
        let mut class_members: Vec<Vec<NodeId>> = vec![Vec::new(); n];
        let mut app_by_head: HashMap<(String, usize), Vec<NodeId>> = HashMap::new();
        let mut bin_by_op: [Vec<NodeId>; 3] = [Vec::new(), Vec::new(), Vec::new()];

        for id in 0..n {
            let rep = eg.find(id);
            class_members[rep].push(id);
            if let Some((head, args)) = node_head_and_args(eg, id) {
                app_by_head
                    .entry((head.to_string(), args.len()))
                    .or_default()
                    .push(id);
            } else if let ENode::Bin(op, _, _) = eg.nodes[id] {
                let slot = match op {
                    IdxOp::Add => 0,
                    IdxOp::Sub => 1,
                    IdxOp::Mul => 2,
                };
                bin_by_op[slot].push(id);
            }
        }
        Self {
            class_members,
            app_by_head,
            bin_by_op,
        }
    }
}

fn pat_head_str(head: &ITerm) -> Option<String> {
    match head {
        ITerm::Var(s) | ITerm::Fn(s) => Some(canonical_head_name(s.as_str()).to_string()),
        ITerm::Inst(inst) if inst.dictionaries.is_empty() && inst.arguments.is_empty() => {
            match &inst.head {
                IndexHead::Function(id) => Some(canonical_head_name(id.as_str()).to_string()),
                _ => None,
            }
        }
        _ => None,
    }
}

#[crate::grows_stack]
fn iterm_to_pat(term: &ITerm, bvars: &HashMap<String, usize>) -> Option<EMPat> {
    match term {
        ITerm::Var(name) => {
            if let Some(&idx) = bvars.get(name.as_str()) {
                Some(EMPat::Var(idx))
            } else {
                Some(EMPat::Ground(term.clone()))
            }
        }
        ITerm::Num(s) => {
            if let Ok(n) = s.as_str().parse::<i128>() {
                Some(EMPat::Const(n))
            } else {
                Some(EMPat::Ground(term.clone()))
            }
        }
        ITerm::Bin(op, a, b) => {
            let pa = iterm_to_pat(a, bvars)?;
            let pb = iterm_to_pat(b, bvars)?;
            if pa.vars_mask() == 0 && pb.vars_mask() == 0 {
                Some(EMPat::Ground(term.clone()))
            } else {
                Some(EMPat::Bin(*op, Box::new(pa), Box::new(pb)))
            }
        }
        ITerm::App(f, args) => {
            let (head, flat_args) = EGraph::flatten_app(f, args);
            if flat_args.is_empty() {
                return iterm_to_pat(head, bvars);
            }
            let hname = pat_head_str(head)?;
            let mut pargs = Vec::with_capacity(flat_args.len());
            let mut mask = 0u32;
            for a in &flat_args {
                let p = iterm_to_pat(a, bvars)?;
                mask |= p.vars_mask();
                pargs.push(p);
            }
            if mask == 0 {
                Some(EMPat::Ground(term.clone()))
            } else {
                Some(EMPat::App(hname, pargs))
            }
        }
        ITerm::TyFamily(fam, args) => {
            let hname = canonical_head_name(fam.as_str()).to_string();
            let mut pargs = Vec::with_capacity(args.len());
            let mut mask = 0u32;
            for a in args {
                let it = match a {
                    Ty::Idx(it) => it.as_ref().clone(),
                    Ty::Param(v) => ITerm::Var(v.clone().into()),
                    _ => return None,
                };
                let p = iterm_to_pat(&it, bvars)?;
                mask |= p.vars_mask();
                pargs.push(p);
            }
            if mask == 0 {
                Some(EMPat::Ground(term.clone()))
            } else {
                Some(EMPat::App(hname, pargs))
            }
        }
        _ => {
            if bvars.keys().any(|name| term.mentions(name)) {
                None
            } else {
                Some(EMPat::Ground(term.clone()))
            }
        }
    }
}

#[crate::grows_stack]
fn collect_pats_in_iterm(term: &ITerm, bvars: &HashMap<String, usize>, out: &mut Vec<EMPat>) {
    if let Some(p) = iterm_to_pat(term, bvars) {
        if p.vars_mask() != 0 && !matches!(p, EMPat::Var(_)) && !out.contains(&p) {
            out.push(p);
        }
    }
    match term {
        ITerm::Bin(_, a, b) => {
            collect_pats_in_iterm(a, bvars, out);
            collect_pats_in_iterm(b, bvars, out);
        }
        ITerm::App(f, args) => {
            collect_pats_in_iterm(f, bvars, out);
            for a in args {
                collect_pats_in_iterm(a, bvars, out);
            }
        }
        ITerm::TyFamily(_, args) => {
            for a in args {
                if let Ty::Idx(it) = a {
                    collect_pats_in_iterm(it, bvars, out);
                }
            }
        }
        _ => {}
    }
}

#[crate::grows_stack]
fn collect_pats_in_pterm(
    p: &PTerm,
    bvars: &HashMap<String, usize>,
    prem_out: &mut Vec<EMPat>,
    body_out: &mut Vec<EMPat>,
    in_premise: bool,
) {
    let target = if in_premise { &mut *prem_out } else { &mut *body_out };
    match p {
        PTerm::Cmp(_, a, b) | PTerm::Eq(a, b) | PTerm::Bisim(_, a, b) => {
            collect_pats_in_iterm(a, bvars, target);
            collect_pats_in_iterm(b, bvars, target);
        }
        PTerm::Pred(_, a) => collect_pats_in_iterm(a, bvars, target),
        PTerm::App(name, args) => {
            let mut pargs = Vec::with_capacity(args.len());
            let mut all_ok = true;
            let mut mask = 0u32;
            for a in args {
                if let Some(pa) = iterm_to_pat(a, bvars) {
                    mask |= pa.vars_mask();
                    pargs.push(pa);
                } else {
                    all_ok = false;
                }
                collect_pats_in_iterm(a, bvars, target);
            }
            if all_ok && mask != 0 {
                let pat = EMPat::App(canonical_head_name(name.as_str()).to_string(), pargs);
                if !target.contains(&pat) {
                    target.push(pat);
                }
            }
        }
        PTerm::Not(q) => collect_pats_in_pterm(q, bvars, prem_out, body_out, in_premise),
        PTerm::And(a, b) | PTerm::Or(a, b) | PTerm::Iff(a, b) => {
            collect_pats_in_pterm(a, bvars, prem_out, body_out, in_premise);
            collect_pats_in_pterm(b, bvars, prem_out, body_out, in_premise);
        }
        PTerm::Implies(a, b) => {
            collect_pats_in_pterm(a, bvars, prem_out, body_out, true);
            collect_pats_in_pterm(b, bvars, prem_out, body_out, in_premise);
        }
        PTerm::Forall(x, _, body) | PTerm::Exists(x, _, body) => {
            if !bvars.contains_key(x.as_str()) {
                collect_pats_in_pterm(body, bvars, prem_out, body_out, in_premise);
            } else {
                let mut inner = bvars.clone();
                inner.remove(x.as_str());
                collect_pats_in_pterm(body, &inner, prem_out, body_out, in_premise);
            }
        }
        PTerm::Lit(_) | PTerm::Var(_) | PTerm::MVar(_) => {}
    }
}

#[crate::grows_stack]
fn select_triggers(num_binders: usize, body: &PTerm, bvars: &HashMap<String, usize>) -> Vec<Vec<EMPat>> {
    if num_binders == 0 || num_binders > MAX_QUANT_BINDERS {
        return Vec::new();
    }
    let full_mask = (1u32 << (num_binders as u32)) - 1;
    let mut prem_pats = Vec::new();
    let mut body_pats = Vec::new();
    collect_pats_in_pterm(body, bvars, &mut prem_pats, &mut body_pats, false);

    // Prefer premise patterns first (for guarded rules `P ==> Q`), then body patterns,
    // preferring App/Ctor patterns over bare Bin patterns, and higher var coverage / shallower depth.
    let mut all_pats: Vec<(bool, EMPat)> = Vec::new();
    for p in prem_pats {
        if !all_pats.iter().any(|(_, e)| e == &p) {
            all_pats.push((true, p));
        }
    }
    for p in body_pats {
        if !all_pats.iter().any(|(_, e)| e == &p) {
            all_pats.push((false, p));
        }
    }
    all_pats.sort_by(|(p1, a), (p2, b)| {
        b.is_app()
            .cmp(&a.is_app())
            .then_with(|| p2.cmp(p1))
            .then_with(|| b.vars_mask().count_ones().cmp(&a.vars_mask().count_ones()))
            .then_with(|| a.depth().cmp(&b.depth()))
    });

    let mut triggers: Vec<Vec<EMPat>> = Vec::new();
    // 1. Single-pattern triggers covering all binders (prefer App triggers).
    for (_, p) in &all_pats {
        if p.vars_mask() == full_mask && (p.is_app() || triggers.is_empty()) {
            triggers.push(vec![p.clone()]);
            if triggers.len() >= MAX_TRIGGERS_PER_RULE {
                return triggers;
            }
        }
    }
    if !triggers.is_empty() {
        return triggers;
    }

    // 2. Pair triggers covering all binders.
    let cands: Vec<EMPat> = all_pats.into_iter().map(|(_, p)| p).collect();
    for i in 0..cands.len() {
        for j in (i + 1)..cands.len() {
            let m1 = cands[i].vars_mask();
            let m2 = cands[j].vars_mask();
            if (m1 | m2) == full_mask && (m1 & m2) != m1 && (m1 & m2) != m2 {
                triggers.push(vec![cands[i].clone(), cands[j].clone()]);
                if triggers.len() >= MAX_TRIGGERS_PER_RULE {
                    return triggers;
                }
            }
        }
    }
    if !triggers.is_empty() {
        return triggers;
    }

    // 3. Greedy multi-pattern trigger covering all binders.
    let mut covered = 0u32;
    let mut multi = Vec::new();
    for p in &cands {
        let pm = p.vars_mask();
        if (pm & !covered) != 0 {
            covered |= pm;
            multi.push(p.clone());
            if covered == full_mask {
                triggers.push(multi);
                return triggers;
            }
        }
    }
    Vec::new()
}

#[crate::grows_stack]
pub(super) fn extract_quant_rule(f: &Fact) -> Option<QuantRule> {
    let mut cur = &f.prop;
    let mut binders = Vec::new();
    while let PTerm::Forall(x, ty, inner) = cur {
        if binders.len() >= MAX_QUANT_BINDERS {
            break;
        }
        binders.push((x.clone(), BinderSort::from_ty(ty)));
        cur = inner.as_ref();
    }
    if binders.is_empty() {
        return None;
    }
    let mut bvars = HashMap::with_capacity(binders.len());
    for (idx, (name, _)) in binders.iter().enumerate() {
        bvars.insert(name.clone(), idx);
    }
    let triggers = select_triggers(binders.len(), cur, &bvars);
    Some(QuantRule {
        hyp: f.hyp,
        extra_deps: f.extra_deps.clone(),
        binders,
        body: cur.clone(),
        triggers,
    })
}

#[derive(Clone)]
struct MatchEnv {
    reps: Vec<Option<NodeId>>,
    anchors: Vec<NodeId>,
    explain_pairs: Vec<(NodeId, NodeId)>,
}

impl MatchEnv {
    fn new(num_binders: usize) -> Self {
        Self {
            reps: vec![None; num_binders],
            anchors: vec![0; num_binders],
            explain_pairs: Vec::new(),
        }
    }
}

#[crate::grows_stack]
fn match_pat_in_class(
    eg: &EGraph<'_>,
    idx: &EMIndex,
    pat: &EMPat,
    actual_node: NodeId,
    env: MatchEnv,
    out: &mut Vec<MatchEnv>,
) {
    if out.len() >= 32 {
        return;
    }
    let class_rep = eg.find(actual_node);
    match pat {
        EMPat::Var(v) => {
            let mut next = env;
            match next.reps[*v] {
                None => {
                    next.reps[*v] = Some(class_rep);
                    next.anchors[*v] = actual_node;
                    out.push(next);
                }
                Some(prev_rep) => {
                    if prev_rep == class_rep {
                        if next.anchors[*v] != actual_node {
                            next.explain_pairs.push((next.anchors[*v], actual_node));
                        }
                        out.push(next);
                    }
                }
            }
        }
        EMPat::Const(c) => {
            if let Some((cc, cn)) = eg.class_const(class_rep) {
                if cc == *c {
                    let mut next = env;
                    if actual_node != cn {
                        next.explain_pairs.push((actual_node, cn));
                    }
                    out.push(next);
                }
            }
        }
        EMPat::Ground(term) => {
            if let Some(tid) = eg.lookup(term) {
                if eg.find(tid) == class_rep {
                    let mut next = env;
                    if actual_node != tid {
                        next.explain_pairs.push((actual_node, tid));
                    }
                    out.push(next);
                }
            }
        }
        EMPat::App(head, arg_pats) => {
            for &member in &idx.class_members[class_rep] {
                if let Some((mhead, margs)) = node_head_and_args(eg, member) {
                    if mhead == head.as_str() && margs.len() == arg_pats.len() {
                        let mut base_env = env.clone();
                        if member != actual_node {
                            base_env.explain_pairs.push((actual_node, member));
                        }
                        match_pat_slice(eg, idx, arg_pats, margs, base_env, out);
                        if out.len() >= 32 {
                            return;
                        }
                    }
                }
            }
        }
        EMPat::Bin(op, pa, pb) => {
            for &member in &idx.class_members[class_rep] {
                if let ENode::Bin(mop, ma, mb) = eg.nodes[member] {
                    if mop == *op {
                        let mut base_env = env.clone();
                        if member != actual_node {
                            base_env.explain_pairs.push((actual_node, member));
                        }
                        let mut mid = Vec::new();
                        match_pat_in_class(eg, idx, pa, ma, base_env.clone(), &mut mid);
                        for m_env in mid {
                            match_pat_in_class(eg, idx, pb, mb, m_env, out);
                        }
                        if *op != IdxOp::Sub {
                            let mut mid2 = Vec::new();
                            match_pat_in_class(eg, idx, pa, mb, base_env, &mut mid2);
                            for m_env in mid2 {
                                match_pat_in_class(eg, idx, pb, ma, m_env, out);
                            }
                        }
                        if out.len() >= 32 {
                            return;
                        }
                    }
                }
            }
        }
    }
}

#[crate::grows_stack]
fn match_pat_slice(
    eg: &EGraph<'_>,
    idx: &EMIndex,
    pats: &[EMPat],
    nodes: &[NodeId],
    env: MatchEnv,
    out: &mut Vec<MatchEnv>,
) {
    let mut cur = vec![env];
    for (p, &nid) in pats.iter().zip(nodes.iter()) {
        let mut next = Vec::new();
        for e in cur {
            match_pat_in_class(eg, idx, p, nid, e, &mut next);
            if next.len() >= 32 {
                break;
            }
        }
        cur = next;
        if cur.is_empty() {
            return;
        }
    }
    out.extend(cur);
}

#[crate::grows_stack]
fn match_root_pat(
    eg: &EGraph<'_>,
    idx: &EMIndex,
    pat: &EMPat,
    env: &MatchEnv,
    out: &mut Vec<MatchEnv>,
) {
    match pat {
        EMPat::App(head, arg_pats) => {
            if let Some(cands) = idx.app_by_head.get(&(head.clone(), arg_pats.len())) {
                for &nid in cands {
                    if let Some((_, margs)) = node_head_and_args(eg, nid) {
                        match_pat_slice(eg, idx, arg_pats, margs, env.clone(), out);
                        if out.len() >= 32 {
                            return;
                        }
                    }
                }
            }
        }
        EMPat::Bin(op, pa, pb) => {
            let slot = match op {
                IdxOp::Add => 0,
                IdxOp::Sub => 1,
                IdxOp::Mul => 2,
            };
            for &nid in &idx.bin_by_op[slot] {
                if let ENode::Bin(_, ma, mb) = eg.nodes[nid] {
                    let mut mid = Vec::new();
                    match_pat_in_class(eg, idx, pa, ma, env.clone(), &mut mid);
                    for m_env in mid {
                        match_pat_in_class(eg, idx, pb, mb, m_env, out);
                    }
                    if *op != IdxOp::Sub {
                        let mut mid2 = Vec::new();
                        match_pat_in_class(eg, idx, pa, mb, env.clone(), &mut mid2);
                        for m_env in mid2 {
                            match_pat_in_class(eg, idx, pb, ma, m_env, out);
                        }
                    }
                    if out.len() >= 32 {
                        return;
                    }
                }
            }
        }
        _ => {}
    }
}

#[crate::grows_stack]
fn match_trigger(
    eg: &EGraph<'_>,
    idx: &EMIndex,
    trigger: &[EMPat],
    num_binders: usize,
) -> Vec<MatchEnv> {
    let mut envs = vec![MatchEnv::new(num_binders)];
    for pat in trigger {
        let mut next = Vec::new();
        for env in &envs {
            match_root_pat(eg, idx, pat, env, &mut next);
            if next.len() >= 32 {
                break;
            }
        }
        envs = next;
        if envs.is_empty() {
            return envs;
        }
    }
    envs
}

#[crate::grows_stack]
fn sort_of_node_term(sorts: &Sorts, term: &ITerm) -> Option<IntSort> {
    if let Some(s) = sorts.term(term) {
        return Some(s);
    }
    match term {
        ITerm::App(f, args) => {
            let (head, flat_args) = EGraph::flatten_app(f, args);
            if let Some(h) = pat_head_str(head) {
                return sorts
                    .fns
                    .iter()
                    .find(|(fh, k, _)| canonical_head_name(fh.as_str()) == h && *k == flat_args.len())
                    .map(|(_, _, s)| *s);
            }
            None
        }
        ITerm::Bin(IdxOp::Add | IdxOp::Mul, a, b) => {
            if matches!(sort_of_node_term(sorts, a), Some(IntSort::Nat))
                && matches!(sort_of_node_term(sorts, b), Some(IntSort::Nat))
            {
                Some(IntSort::Nat)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Verify that e-class `class_rep` is provably non-negative (`Nat`) in the current
/// E-graph, sorts, or hypotheses. Any hypothesis relied upon is added to `deps`,
/// along with the congruence explanation connecting that term to `anchor`.
#[crate::grows_stack]
fn check_class_nat(
    eg: &EGraph<'_>,
    idx: &EMIndex,
    facts: &[Fact],
    sorts: &Sorts,
    class_rep: NodeId,
    anchor: NodeId,
    deps: &mut Vec<HypId>,
    depth: u8,
) -> bool {
    if depth > 4 {
        return false;
    }
    for &nid in &idx.class_members[class_rep] {
        match &eg.nodes[nid] {
            ENode::Const(c) if *c >= 0 => {
                eg.explain(anchor, nid, deps);
                return true;
            }
            _ => {
                if matches!(sort_of_node_term(sorts, &eg.node_terms[nid]), Some(IntSort::Nat))
                    || matches!(sort_of_node_term(sorts, &eg.node_terms[nid]), Some(IntSort::Bounded(lo, _)) if lo >= 0)
                {
                    eg.explain(anchor, nid, deps);
                    return true;
                }
            }
        }
    }
    // Sum/product of two provably `Nat` e-classes is `Nat`.
    for &nid in &idx.class_members[class_rep] {
        if let ENode::Bin(IdxOp::Add | IdxOp::Mul, a, b) = eg.nodes[nid] {
            let mut sub_deps = Vec::new();
            if check_class_nat(eg, idx, facts, sorts, eg.find(a), a, &mut sub_deps, depth + 1)
                && check_class_nat(eg, idx, facts, sorts, eg.find(b), b, &mut sub_deps, depth + 1)
            {
                merge_hyps(deps, &sub_deps);
                eg.explain(anchor, nid, deps);
                return true;
            }
        }
    }
    // Explicit lower-bound fact `t >= k` / `t > k` / `k <= t` / `k < t` (`k >= 0` or `> -1`).
    for f in facts {
        let PTerm::Cmp(op, a, b) = &f.prop else {
            continue;
        };
        let (t, bound_term, strict_ok) = match op {
            IdxCmp::Ge => (a.as_ref(), b.as_ref(), false),
            IdxCmp::Gt => (a.as_ref(), b.as_ref(), true),
            IdxCmp::Le => (b.as_ref(), a.as_ref(), false),
            IdxCmp::Lt => (b.as_ref(), a.as_ref(), true),
            _ => continue,
        };
        if let (Some(it), Some(ib)) = (eg.lookup(t), eg.lookup(bound_term)) {
            if eg.find(it) == class_rep {
                if let Some((k, nk)) = eg.class_const(eg.find(ib)) {
                    let nonneg = if strict_ok { k >= -1 } else { k >= 0 };
                    if nonneg {
                        push_fact_deps(deps, f);
                        eg.explain(anchor, it, deps);
                        eg.explain(ib, nk, deps);
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[crate::grows_stack]
fn subst_iterm_many(term: &ITerm, map: &[(String, ITerm)]) -> ITerm {
    if map.is_empty() {
        return term.clone();
    }
    match term {
        ITerm::Var(name) => map
            .iter()
            .rev()
            .find(|(k, _)| k == name.as_str())
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| term.clone()),
        ITerm::Bin(op, a, b) => ITerm::Bin(
            *op,
            Box::new(subst_iterm_many(a, map)),
            Box::new(subst_iterm_many(b, map)),
        ),
        ITerm::App(f, args) => ITerm::App(
            Box::new(subst_iterm_many(f, map)),
            args.iter().map(|a| subst_iterm_many(a, map)).collect(),
        ),
        ITerm::Lam(x, body) => {
            let filtered: Vec<(String, ITerm)> =
                map.iter().filter(|(k, _)| k != x.as_str()).cloned().collect();
            ITerm::Lam(x.clone(), Box::new(subst_iterm_many(body, &filtered)))
        }
        ITerm::Proj(base, field) => {
            ITerm::Proj(Box::new(subst_iterm_many(base, map)), field.clone())
        }
        ITerm::Force(inner) => ITerm::Force(Box::new(subst_iterm_many(inner, map))),
        ITerm::Delay(inner) => ITerm::Delay(Box::new(subst_iterm_many(inner, map))),
        ITerm::Codata(name, fields) => ITerm::Codata(
            name.clone(),
            fields
                .iter()
                .map(|(k, v)| (k.clone(), subst_iterm_many(v, map)))
                .collect(),
        ),
        ITerm::Inst(call) => ITerm::Inst(Box::new(call.map(
            &mut |ty| subst_ty_many(ty, map),
            &mut |t| subst_iterm_many(t, map),
        ))),
        ITerm::TyFamily(fam, args) => ITerm::TyFamily(
            fam.clone(),
            args.iter().map(|ty| subst_ty_many(ty, map)).collect(),
        ),
        _ => term.clone(),
    }
}

#[crate::grows_stack]
fn subst_ty_many(ty: &Ty, map: &[(String, ITerm)]) -> Ty {
    match ty {
        Ty::Idx(it) => Ty::Idx(Box::new(subst_iterm_many(it, map))),
        Ty::Prp(p) => Ty::Prp(Box::new(subst_pterm_many(p, map))),
        Ty::Adt(n, args) => Ty::Adt(
            n.clone(),
            args.iter().map(|t| subst_ty_many(t, map)).collect(),
        ),
        Ty::App(h, args) => Ty::App(
            Box::new(subst_ty_many(h, map)),
            args.iter().map(|t| subst_ty_many(t, map)).collect(),
        ),
        _ => ty.clone(),
    }
}

#[crate::grows_stack]
fn subst_pterm_many(p: &PTerm, map: &[(String, ITerm)]) -> PTerm {
    if map.is_empty() {
        return p.clone();
    }
    match p {
        PTerm::Lit(_) | PTerm::Var(_) | PTerm::MVar(_) => p.clone(),
        PTerm::Cmp(op, a, b) => PTerm::Cmp(
            *op,
            Box::new(subst_iterm_many(a, map)),
            Box::new(subst_iterm_many(b, map)),
        ),
        PTerm::Eq(a, b) => PTerm::Eq(
            Box::new(subst_iterm_many(a, map)),
            Box::new(subst_iterm_many(b, map)),
        ),
        PTerm::Bisim(ty, a, b) => PTerm::Bisim(
            Box::new(subst_ty_many(ty, map)),
            Box::new(subst_iterm_many(a, map)),
            Box::new(subst_iterm_many(b, map)),
        ),
        PTerm::Pred(pf, a) => PTerm::Pred(*pf, Box::new(subst_iterm_many(a, map))),
        PTerm::Not(q) => PTerm::Not(Box::new(subst_pterm_many(q, map))),
        PTerm::And(a, b) => PTerm::And(
            Box::new(subst_pterm_many(a, map)),
            Box::new(subst_pterm_many(b, map)),
        ),
        PTerm::Or(a, b) => PTerm::Or(
            Box::new(subst_pterm_many(a, map)),
            Box::new(subst_pterm_many(b, map)),
        ),
        PTerm::Implies(a, b) => PTerm::Implies(
            Box::new(subst_pterm_many(a, map)),
            Box::new(subst_pterm_many(b, map)),
        ),
        PTerm::Iff(a, b) => PTerm::Iff(
            Box::new(subst_pterm_many(a, map)),
            Box::new(subst_pterm_many(b, map)),
        ),
        PTerm::App(f, args) => PTerm::App(
            f.clone(),
            args.iter().map(|a| subst_iterm_many(a, map)).collect(),
        ),
        PTerm::Forall(x, ty, body) => {
            let filtered: Vec<(String, ITerm)> =
                map.iter().filter(|(k, _)| k != x.as_str()).cloned().collect();
            PTerm::Forall(
                x.clone(),
                Box::new(subst_ty_many(ty, map)),
                Box::new(subst_pterm_many(body, &filtered)),
            )
        }
        PTerm::Exists(x, ty, body) => {
            let filtered: Vec<(String, ITerm)> =
                map.iter().filter(|(k, _)| k != x.as_str()).cloned().collect();
            PTerm::Exists(
                x.clone(),
                Box::new(subst_ty_many(ty, map)),
                Box::new(subst_pterm_many(body, &filtered)),
            )
        }
    }
}

#[crate::grows_stack]
fn push_instantiated_fact(
    eg: &mut EGraph<'_>,
    active_facts: &mut Vec<Fact>,
    extra_rules: &mut Vec<QuantRule>,
    prop: &PTerm,
    deps: &[HypId],
) -> bool {
    let mut flat = Vec::new();
    let (primary, rest) = match deps.split_first() {
        Some((&h, r)) => (h, r),
        None => (super::SENTINEL_HYP, &[][..]),
    };
    flatten_fact_with_deps(primary, rest, prop, &mut flat);
    let mut added = false;
    for nf in flat {
        if let Some(qrule) = extract_quant_rule(&nf) {
            extra_rules.push(qrule);
            added = true;
            continue;
        }
        let dup = active_facts.iter().any(|existing| existing.prop == nf.prop);
        if dup {
            continue;
        }
        intern_prop_terms(eg, &nf.prop);
        if let PTerm::Eq(a, b) | PTerm::Cmp(IdxCmp::Eq, a, b) = &nf.prop {
            let just = if rest.is_empty() {
                Just::Hyp(primary)
            } else {
                Just::Linear(deps.to_vec())
            };
            assert_equality_deps(eg, just, a, b);
        }
        active_facts.push(nf);
        added = true;
    }
    added
}

/// Run one saturation step of modulo-CC/LA modus ponens (`Implies`) and
/// congruence-aware E-matching (`QuantRule`s), adding any derived facts and
/// equality merges to `eg` and `active_facts`.
#[crate::grows_stack]
pub(super) fn saturate_round(
    eg: &mut EGraph<'_>,
    active_facts: &mut Vec<Fact>,
    rules: &mut Vec<QuantRule>,
    state: &mut EmatchState,
    sorts: &Sorts,
    eval_app: &dyn Fn(&ITerm) -> Option<ITerm>,
    la_hyps: &[PTerm],
    la_deps: &[Vec<HypId>],
) -> bool {
    let mut changed = false;

    // 1. Modus ponens on `Implies(p, q)` using CC + LA entailment.
    let snap_len = active_facts.len();
    for idx in 0..snap_len {
        if state.fired_implies.contains(&idx) {
            continue;
        }
        let PTerm::Implies(p, q) = active_facts[idx].prop.clone() else {
            continue;
        };
        let p_proved = check_cc_goal(eg, active_facts, &p, sorts, eval_app).or_else(|| {
            if !la_hyps.is_empty() {
                let mut g_deps = Vec::new();
                let rp = eg.rewrite_prop_for_la(&p, &mut g_deps);
                let mut u = run_la_fast(la_hyps, la_deps, &rp, &g_deps, sorts)?;
                merge_hyps(&mut u, &g_deps);
                Some(u)
            } else {
                None
            }
        });
        if let Some(p_deps) = p_proved {
            state.fired_implies.insert(idx);
            let mut full_deps = Vec::new();
            push_fact_deps(&mut full_deps, &active_facts[idx]);
            merge_hyps(&mut full_deps, &p_deps);
            if push_instantiated_fact(eg, active_facts, rules, &q, &full_deps) {
                changed = true;
            }
        }
    }

    if rules.is_empty() || state.total_insts >= MAX_EMATCH_INSTS || eg.nodes.len() >= super::MAX_NODES {
        return changed;
    }

    // 2. Pattern-guided congruence-aware E-matching over the live E-graph.
    let em_idx = EMIndex::build(eg);
    let num_rules = rules.len();
    let mut pending_insts: Vec<(PTerm, Vec<HypId>)> = Vec::new();

    for rule_idx in 0..num_rules {
        if state.total_insts >= MAX_EMATCH_INSTS {
            break;
        }
        let rule = rules[rule_idx].clone();
        if rule.triggers.is_empty() {
            // Patternless quantifier fallback (e.g. `forall (x :: Nat). x >= 0`)
            // over distinct non-trivial ground e-classes respecting binder sorts.
            if rule.binders.len() == 1 {
                let mut per_rule = 0usize;
                for rep in 0..eg.nodes.len() {
                    if eg.find(rep) != rep {
                        continue;
                    }
                    if state.total_insts >= MAX_EMATCH_INSTS || per_rule >= MAX_PATTERNLESS_INSTS_PER_RULE {
                        break;
                    }
                    let key = (rule_idx, vec![rep]);
                    if state.seen_insts.contains(&key) {
                        continue;
                    }
                    let mut deps = vec![rule.hyp];
                    merge_hyps(&mut deps, &rule.extra_deps);
                    if rule.binders[0].1 == BinderSort::Nat
                        && !check_class_nat(eg, &em_idx, active_facts, sorts, rep, rep, &mut deps, 0)
                    {
                        continue;
                    }
                    state.seen_insts.insert(key);
                    let map = vec![(rule.binders[0].0.clone(), eg.node_terms[rep].clone())];
                    let inst = subst_pterm_many(&rule.body, &map);
                    pending_insts.push((inst, deps));
                    state.total_insts += 1;
                    per_rule += 1;
                }
            }
            continue;
        }

        for trigger in &rule.triggers {
            if state.total_insts >= MAX_EMATCH_INSTS {
                break;
            }
            let envs = match_trigger(eg, &em_idx, trigger, rule.binders.len());
            for env in envs {
                if state.total_insts >= MAX_EMATCH_INSTS {
                    break;
                }
                let Some(rep_vec): Option<Vec<NodeId>> = env.reps.iter().copied().collect() else {
                    continue;
                };
                let key = (rule_idx, rep_vec.clone());
                if state.seen_insts.contains(&key) {
                    continue;
                }
                let mut deps = Vec::new();
                push_hyp(&mut deps, rule.hyp);
                merge_hyps(&mut deps, &rule.extra_deps);
                let mut nat_ok = true;
                for (v, (_, sort)) in rule.binders.iter().enumerate() {
                    if *sort == BinderSort::Nat
                        && !check_class_nat(
                            eg,
                            &em_idx,
                            active_facts,
                            sorts,
                            rep_vec[v],
                            env.anchors[v],
                            &mut deps,
                            0,
                        )
                    {
                        nat_ok = false;
                        break;
                    }
                }
                if !nat_ok {
                    continue;
                }
                for &(u, v) in &env.explain_pairs {
                    eg.explain(u, v, &mut deps);
                }
                state.seen_insts.insert(key);
                let map: Vec<(String, ITerm)> = rule
                    .binders
                    .iter()
                    .enumerate()
                    .map(|(v, (name, _))| (name.clone(), eg.node_terms[env.anchors[v]].clone()))
                    .collect();
                let inst = subst_pterm_many(&rule.body, &map);
                pending_insts.push((inst, deps));
                state.total_insts += 1;
            }
        }
    }

    for (inst, deps) in pending_insts {
        if push_instantiated_fact(eg, active_facts, rules, &inst, &deps) {
            changed = true;
        }
    }
    changed
}
