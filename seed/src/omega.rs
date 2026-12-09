//! Certificate-checked Integer Presburger Arithmetic (`omega`) solver.
//!
//! Architecture:
//! - **Untrusted search** (`omega_entails`): normalizes goals and hypotheses to
//!   NNF, applies Fourier-Motzkin elimination interleaved with GCD /
//!   Chvátal-Gomory cuts (`GcdCut`), propositional disjunction splitting
//!   (`Split`), and bounded integer branch-and-bound (`IntSplit`).
//! - **Trusted checker** (`check_omega_proof`): independently re-reads every
//!   cited hypothesis, negated goal conjunct, and sort domain axiom from the
//!   original inputs, verifies every positive Farkas combination, every GCD
//!   divisibility cut (with mathematical floor division toward `-∞`), every
//!   propositional split, and every integer case split (`expr <= k || expr >= k + 1`
//!   restricted strictly to integer-sorted atoms).
//!
//! Search output is NEVER accepted unless `check_omega_proof` returns `true`.

use std::collections::HashMap;

use crate::types::{ITerm, IdxCmp, IdxOp, IntSort, PTerm, PredFn, Sorts};

/// Maximum active rows retained during Fourier-Motzkin elimination.
const OMEGA_MAX_ROWS: usize = 256;
/// Maximum rounds of GCD cutting per branch.
const OMEGA_MAX_CUT_ROUNDS: usize = 12;
/// Maximum newly discovered FM GCD cuts committed in a single round.
const OMEGA_MAX_CUTS_PER_ROUND: usize = 4;
/// Maximum propositional disjunction split depth.
const OMEGA_MAX_PROP_SPLITS: usize = 6;
/// Maximum integer branch-and-bound split depth.
const OMEGA_MAX_INT_SPLITS: usize = 6;

/// One linear integer inequality `sum(a_i * t_i) <= c`.
#[derive(Clone, Debug, PartialEq)]
pub struct OmegaRow {
    pub terms: Vec<(ITerm, i128)>,
    pub c: i128,
}

/// A citation to an active inequality or disjunction in scope.
#[derive(Clone, Debug, PartialEq)]
pub enum OmegaCitation {
    /// Conjunct `conj` of NNF-normalized `hyps[hyp]`.
    Hyp { hyp: usize, conj: usize },
    /// Conjunct `conj` of NNF-normalized negated goal.
    NegatedGoal(usize),
    /// Domain axiom `which` of integer-sorted term `term` (`Nat >= 0`, `Bounded`).
    Domain { term: ITerm, which: usize },
    /// Conjunct `conj` of split alternative at root-relative `depth`.
    Alternative { depth: usize, conj: usize },
    /// Derived linear row at root-relative `id` (from enclosing `GcdCut` or `IntSplit`).
    Derived(usize),
}

/// A refutation certificate for Integer Presburger Arithmetic.
#[derive(crate::StackClone, Debug, PartialEq)]
pub enum OmegaCert {
    /// Positive linear combination of cited rows cancelling all variables to `0 <= c < 0`.
    Farkas(Vec<(i128, OmegaCitation)>),
    /// Propositional case split on a cited disjunction (`a || b`).
    Split {
        on: OmegaCitation,
        left: Box<OmegaCert>,
        right: Box<OmegaCert>,
    },
    /// Chvátal-Gomory / GCD cut: positive linear combination `weights` whose
    /// variable coefficients are all divisible by `divisor > 1`; pushes the
    /// floor-tightened row onto `derived` and refutes with `cont`.
    GcdCut {
        weights: Vec<(i128, OmegaCitation)>,
        divisor: i128,
        cont: Box<OmegaCert>,
    },
    /// Sound integer case split over `expr`:
    /// - `le_cert` refutes with `expr <= bound` pushed onto `derived`
    /// - `ge_cert` refutes with `-expr <= -(bound + 1)` pushed onto `derived`
    IntSplit {
        expr: Vec<(ITerm, i128)>,
        bound: i128,
        le_cert: Box<OmegaCert>,
        ge_cert: Box<OmegaCert>,
    },
}

/// Top-level checked proof object produced by `omega`.
#[derive(crate::StackClone, Debug, PartialEq)]
pub enum OmegaProof {
    Trivial,
    Conjunction(Box<OmegaProof>, Box<OmegaProof>),
    Refutation(OmegaCert),
}

impl OmegaProof {
    /// All original hypothesis indices cited anywhere in this proof (for
    /// mutable-reference staleness tracking).
    pub fn hyps_used(&self) -> Vec<usize> {
        fn visit_cit(c: &OmegaCitation, out: &mut Vec<usize>) {
            if let OmegaCitation::Hyp { hyp, .. } = c {
                if !out.contains(hyp) {
                    out.push(*hyp);
                }
            }
        }
        #[crate::grows_stack]
        fn visit_cert(cert: &OmegaCert, out: &mut Vec<usize>) {
            match cert {
                OmegaCert::Farkas(ws) => {
                    for (_, c) in ws {
                        visit_cit(c, out);
                    }
                }
                OmegaCert::Split { on, left, right } => {
                    visit_cit(on, out);
                    visit_cert(left, out);
                    visit_cert(right, out);
                }
                OmegaCert::GcdCut { weights, cont, .. } => {
                    for (_, c) in weights {
                        visit_cit(c, out);
                    }
                    visit_cert(cont, out);
                }
                OmegaCert::IntSplit { le_cert, ge_cert, .. } => {
                    visit_cert(le_cert, out);
                    visit_cert(ge_cert, out);
                }
            }
        }
        #[crate::grows_stack]
        fn visit_proof(proof: &OmegaProof, out: &mut Vec<usize>) {
            match proof {
                OmegaProof::Trivial => {}
                OmegaProof::Conjunction(a, b) => {
                    visit_proof(a, out);
                    visit_proof(b, out);
                }
                OmegaProof::Refutation(c) => visit_cert(c, out),
            }
        }
        let mut out = Vec::new();
        visit_proof(self, &mut out);
        out
    }
}

// ---------------------------------------------------------------------------
// Negation Normal Form and linear row reading (shared by search & checker)
// ---------------------------------------------------------------------------

#[derive(crate::StackClone, Debug, PartialEq)]
enum NormProp {
    Truth,
    Falsehood,
    /// Integer inequality `lhs - rhs <= d`.
    Le(ITerm, ITerm, i128),
    And(Box<NormProp>, Box<NormProp>),
    Or(Box<NormProp>, Box<NormProp>),
    Opaque,
}

#[crate::grows_stack]
fn normal_cmp(positive: bool, op: IdxCmp, a: ITerm, b: ITerm) -> NormProp {
    match op {
        IdxCmp::Le => {
            if positive {
                NormProp::Le(a, b, 0)
            } else {
                NormProp::Le(b, a, -1)
            }
        }
        IdxCmp::Lt => {
            if positive {
                NormProp::Le(a, b, -1)
            } else {
                NormProp::Le(b, a, 0)
            }
        }
        IdxCmp::Ge => normal_cmp(positive, IdxCmp::Le, b, a),
        IdxCmp::Gt => normal_cmp(positive, IdxCmp::Lt, b, a),
        IdxCmp::Eq => {
            if positive {
                NormProp::And(
                    Box::new(NormProp::Le(a.clone(), b.clone(), 0)),
                    Box::new(NormProp::Le(b, a, 0)),
                )
            } else {
                NormProp::Or(
                    Box::new(NormProp::Le(a.clone(), b.clone(), -1)),
                    Box::new(NormProp::Le(b, a, -1)),
                )
            }
        }
        IdxCmp::Ne => normal_cmp(!positive, IdxCmp::Eq, a, b),
    }
}

#[crate::grows_stack]
fn normal(positive: bool, p: &PTerm) -> NormProp {
    match p {
        PTerm::Lit(true) => {
            if positive {
                NormProp::Truth
            } else {
                NormProp::Falsehood
            }
        }
        PTerm::Lit(false) => {
            if positive {
                NormProp::Falsehood
            } else {
                NormProp::Truth
            }
        }
        PTerm::Not(q) => normal(!positive, q),
        PTerm::And(a, b) => {
            if positive {
                NormProp::And(Box::new(normal(true, a)), Box::new(normal(true, b)))
            } else {
                NormProp::Or(Box::new(normal(false, a)), Box::new(normal(false, b)))
            }
        }
        PTerm::Or(a, b) => {
            if positive {
                NormProp::Or(Box::new(normal(true, a)), Box::new(normal(true, b)))
            } else {
                NormProp::And(Box::new(normal(false, a)), Box::new(normal(false, b)))
            }
        }
        PTerm::Cmp(op, a, b) => normal_cmp(positive, *op, a.normalize(), b.normalize()),
        PTerm::Eq(a, b) => normal_cmp(positive, IdxCmp::Eq, a.normalize(), b.normalize()),
        PTerm::Pred(PredFn::NonZero, x) => {
            normal_cmp(positive, IdxCmp::Ne, x.normalize(), ITerm::num(0))
        }
        PTerm::Pred(PredFn::NotNull, x) => normal_cmp(
            positive,
            IdxCmp::Ge,
            ITerm::app_fn("<builtin>.length".to_string(), vec![x.normalize()]),
            ITerm::num(1),
        ),
        _ => NormProp::Opaque,
    }
}

fn norm_conjuncts(p: &NormProp) -> Vec<NormProp> {
    #[crate::grows_stack]
    fn go(p: &NormProp, out: &mut Vec<NormProp>) {
        match p {
            NormProp::And(a, b) => {
                go(a, out);
                go(b, out);
            }
            other => out.push(other.clone()),
        }
    }
    let mut out = Vec::new();
    go(p, &mut out);
    out
}

struct Affine {
    terms: Vec<(ITerm, i128)>,
    c: i128,
}

impl Affine {
    fn add(mut self, other: Affine, sign: i128) -> Option<Affine> {
        self.c = self.c.checked_add(other.c.checked_mul(sign)?)?;
        for (k, a) in other.terms {
            let a = a.checked_mul(sign)?;
            if a == 0 {
                continue;
            }
            match self.terms.iter_mut().find(|(j, _)| *j == k) {
                Some((_, b)) => *b = b.checked_add(a)?,
                None => self.terms.push((k, a)),
            }
        }
        self.terms.retain(|(_, a)| *a != 0);
        Some(self)
    }

    fn scale(mut self, k: i128) -> Option<Affine> {
        if k == 0 {
            return Some(Affine { terms: Vec::new(), c: 0 });
        }
        self.c = self.c.checked_mul(k)?;
        for (_, a) in self.terms.iter_mut() {
            *a = a.checked_mul(k)?;
        }
        self.terms.retain(|(_, a)| *a != 0);
        Some(self)
    }
}

#[crate::grows_stack]
fn affine_of(t: &ITerm, exact: bool) -> Option<Affine> {
    if let ITerm::Num(d) = t {
        return Some(Affine { terms: Vec::new(), c: d.parse::<i128>().ok()? });
    }
    if exact {
        match t {
            ITerm::Bin(IdxOp::Add, a, b) => {
                return affine_of(a, true)?.add(affine_of(b, true)?, 1);
            }
            ITerm::Bin(IdxOp::Sub, a, b) => {
                return affine_of(a, true)?.add(affine_of(b, true)?, -1);
            }
            ITerm::Bin(IdxOp::Mul, a, b) => {
                let la = affine_of(a, true)?;
                let lb = affine_of(b, true)?;
                if la.terms.is_empty() {
                    return lb.scale(la.c);
                }
                if lb.terms.is_empty() {
                    return la.scale(lb.c);
                }
            }
            _ => {}
        }
    }
    Some(Affine { terms: vec![(t.clone(), 1)], c: 0 })
}

fn canonicalize_terms(terms: Vec<(ITerm, i128)>) -> Option<Vec<(ITerm, i128)>> {
    let mut out: Vec<(ITerm, i128)> = Vec::new();
    for (t, a) in terms {
        if a == 0 {
            continue;
        }
        match out.iter_mut().find(|(j, _)| *j == t) {
            Some((_, b)) => *b = b.checked_add(a)?,
            None => out.push((t, a)),
        }
    }
    out.retain(|(_, a)| *a != 0);
    out.sort_by_cached_key(|(t, _)| format!("{t:?}"));
    Some(out)
}

fn atom_row(p: &NormProp, sorts: &Sorts) -> Option<OmegaRow> {
    match p {
        NormProp::Falsehood => Some(OmegaRow { terms: Vec::new(), c: -1 }),
        NormProp::Truth => Some(OmegaRow { terms: Vec::new(), c: 0 }),
        NormProp::Le(l, r, d) => {
            // Pure numeral comparison (e.g. `2 * 3 <= 5`, `0 < 0`): exact integers.
            if let (ITerm::Num(a), ITerm::Num(b)) = (l, r) {
                let av = a.parse::<i128>().ok()?;
                let bv = b.parse::<i128>().ok()?;
                let c = d.checked_sub(av.checked_sub(bv)?)?;
                return Some(OmegaRow { terms: Vec::new(), c });
            }
            // Any comparison mentioning variables/calls MUST have a known integer
            // sort. Wrapping machine integers (`Bounded`, `WideUnsigned`,
            // `WideSigned`) have `exact == false` so their `+`/`-`/`*` stay opaque.
            let sort = sorts.term(l).or_else(|| sorts.term(r))?;
            let exact = matches!(sort, IntSort::Nat | IntSort::Int);
            let diff = affine_of(l, exact)?.add(affine_of(r, exact)?, -1)?;
            let c = d.checked_sub(diff.c)?;
            let terms = canonicalize_terms(diff.terms)?;
            Some(OmegaRow { terms, c })
        }
        NormProp::And(..) | NormProp::Or(..) | NormProp::Opaque => None,
    }
}

fn sort_domain_rows(t: &ITerm, sorts: &Sorts) -> Vec<OmegaRow> {
    #[crate::grows_stack]
    fn has_sub(t: &ITerm) -> bool {
        match t {
            ITerm::Bin(IdxOp::Sub, ..) => true,
            ITerm::Bin(_, a, b) => has_sub(a) || has_sub(b),
            _ => false,
        }
    }
    match sorts.term(t) {
        Some(IntSort::Nat | IntSort::WideUnsigned) if !has_sub(t) => {
            vec![OmegaRow { terms: vec![(t.clone(), -1)], c: 0 }]
        }
        Some(IntSort::Bounded(lo, hi)) => {
            let mut out = vec![OmegaRow { terms: vec![(t.clone(), 1)], c: hi }];
            if let Some(neg_lo) = lo.checked_neg() {
                out.push(OmegaRow { terms: vec![(t.clone(), -1)], c: neg_lo });
            }
            out
        }
        // `Int` and `WideSigned` are unbounded: NEVER assume `>= 0`!
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Trusted independent certificate checker
// ---------------------------------------------------------------------------

fn resolve_prop_citation(
    hyps: &[PTerm],
    neg_goal: &NormProp,
    alternatives: &[NormProp],
    cit: &OmegaCitation,
) -> Option<NormProp> {
    match cit {
        OmegaCitation::Hyp { hyp, conj } => {
            let h = hyps.get(*hyp)?;
            let cs = norm_conjuncts(&normal(true, h));
            cs.get(*conj).cloned()
        }
        OmegaCitation::NegatedGoal(conj) => {
            let cs = norm_conjuncts(neg_goal);
            cs.get(*conj).cloned()
        }
        OmegaCitation::Alternative { depth, conj } => {
            let alt = alternatives.get(*depth)?;
            let cs = norm_conjuncts(alt);
            cs.get(*conj).cloned()
        }
        OmegaCitation::Domain { .. } | OmegaCitation::Derived(_) => None,
    }
}

fn resolve_row_citation(
    hyps: &[PTerm],
    neg_goal: &NormProp,
    alternatives: &[NormProp],
    derived: &[OmegaRow],
    cit: &OmegaCitation,
    sorts: &Sorts,
) -> Option<OmegaRow> {
    match cit {
        OmegaCitation::Domain { term, which } => sort_domain_rows(term, sorts).get(*which).cloned(),
        OmegaCitation::Derived(id) => derived.get(*id).cloned(),
        other => {
            let p = resolve_prop_citation(hyps, neg_goal, alternatives, other)?;
            atom_row(&p, sorts)
        }
    }
}

fn sum_weighted_citations(
    hyps: &[PTerm],
    neg_goal: &NormProp,
    alternatives: &[NormProp],
    derived: &[OmegaRow],
    weights: &[(i128, OmegaCitation)],
    sorts: &Sorts,
) -> Option<OmegaRow> {
    if weights.is_empty() {
        return None;
    }
    let mut sum_c: i128 = 0;
    let mut net: Vec<(ITerm, i128)> = Vec::new();
    for (w, cit) in weights {
        if *w <= 0 {
            return None;
        }
        let row = resolve_row_citation(hyps, neg_goal, alternatives, derived, cit, sorts)?;
        for (t, a) in &row.terms {
            let scaled = a.checked_mul(*w)?;
            match net.iter_mut().find(|(j, _)| j == t) {
                Some((_, b)) => *b = b.checked_add(scaled)?,
                None => net.push((t.clone(), scaled)),
            }
        }
        sum_c = sum_c.checked_add(row.c.checked_mul(*w)?)?;
    }
    net.retain(|(_, a)| *a != 0);
    net.sort_by_cached_key(|(t, _)| format!("{t:?}"));
    Some(OmegaRow { terms: net, c: sum_c })
}

#[crate::grows_stack]
fn check_refutation(
    hyps: &[PTerm],
    neg_goal: &NormProp,
    alternatives: &mut Vec<NormProp>,
    derived: &mut Vec<OmegaRow>,
    cert: &OmegaCert,
    sorts: &Sorts,
) -> bool {
    match cert {
        OmegaCert::Farkas(weights) => {
            let Some(total) =
                sum_weighted_citations(hyps, neg_goal, alternatives, derived, weights, sorts)
            else {
                return false;
            };
            total.terms.is_empty() && total.c < 0
        }
        OmegaCert::Split { on, left, right } => {
            let Some(NormProp::Or(a, b)) = resolve_prop_citation(hyps, neg_goal, alternatives, on)
            else {
                return false;
            };
            alternatives.push(*a);
            let ok_l = check_refutation(hyps, neg_goal, alternatives, derived, left, sorts);
            alternatives.pop();
            if !ok_l {
                return false;
            }
            alternatives.push(*b);
            let ok_r = check_refutation(hyps, neg_goal, alternatives, derived, right, sorts);
            alternatives.pop();
            ok_r
        }
        OmegaCert::GcdCut { weights, divisor, cont } => {
            if *divisor <= 1 {
                return false;
            }
            let Some(total) =
                sum_weighted_citations(hyps, neg_goal, alternatives, derived, weights, sorts)
            else {
                return false;
            };
            // Every variable coefficient must be exactly divisible by `divisor`.
            let mut cut_terms = Vec::with_capacity(total.terms.len());
            for (t, a) in total.terms {
                if a % *divisor != 0 {
                    return false;
                }
                cut_terms.push((t, a / *divisor));
            }
            // Mathematical floor division toward `-∞`: for `g > 0`, `div_euclid(g)`
            // satisfies `c = q * g + r` with `0 <= r < g`, so `q = floor(c / g)`.
            let cut_c = total.c.div_euclid(*divisor);
            derived.push(OmegaRow { terms: cut_terms, c: cut_c });
            let ok = check_refutation(hyps, neg_goal, alternatives, derived, cont, sorts);
            derived.pop();
            ok
        }
        OmegaCert::IntSplit { expr, bound, le_cert, ge_cert } => {
            // Every atom in `expr` MUST have a known integer sort (never floats or unknown).
            if expr.is_empty() || !expr.iter().all(|(t, _)| sorts.term(t).is_some()) {
                return false;
            }
            let Some(le_terms) = canonicalize_terms(expr.clone()) else {
                return false;
            };
            if le_terms.is_empty() {
                return false;
            }
            let mut ge_terms = Vec::with_capacity(le_terms.len());
            for (t, a) in &le_terms {
                let Some(na) = a.checked_neg() else {
                    return false;
                };
                ge_terms.push((t.clone(), na));
            }
            let Some(ge_bound) = bound.checked_add(1).and_then(|v| v.checked_neg()) else {
                return false;
            };
            derived.push(OmegaRow { terms: le_terms, c: *bound });
            let ok_le = check_refutation(hyps, neg_goal, alternatives, derived, le_cert, sorts);
            derived.pop();
            if !ok_le {
                return false;
            }
            derived.push(OmegaRow { terms: ge_terms, c: ge_bound });
            let ok_ge = check_refutation(hyps, neg_goal, alternatives, derived, ge_cert, sorts);
            derived.pop();
            ok_ge
        }
    }
}

#[crate::grows_stack]
fn check_norm_proof(
    hyps: &[PTerm],
    pos_goal: &NormProp,
    neg_goal: &NormProp,
    proof: &OmegaProof,
    sorts: &Sorts,
) -> bool {
    match proof {
        OmegaProof::Trivial => matches!(pos_goal, NormProp::Truth),
        OmegaProof::Conjunction(p1, p2) => match (pos_goal, neg_goal) {
            (NormProp::And(pa, pb), NormProp::Or(na, nb)) => {
                check_norm_proof(hyps, pa, na, p1, sorts)
                    && check_norm_proof(hyps, pb, nb, p2, sorts)
            }
            _ => false,
        },
        OmegaProof::Refutation(cert) => {
            check_refutation(hyps, neg_goal, &mut Vec::new(), &mut Vec::new(), cert, sorts)
        }
    }
}

/// Independently verify an `OmegaProof` against the original hypotheses, goal, and sorts.
pub fn check_omega_proof(hyps: &[PTerm], goal: &PTerm, proof: &OmegaProof, sorts: &Sorts) -> bool {
    let pos_goal = normal(true, goal);
    let neg_goal = normal(false, goal);
    check_norm_proof(hyps, &pos_goal, &neg_goal, proof, sorts)
}

// ---------------------------------------------------------------------------
// Untrusted Presburger / Omega search
// ---------------------------------------------------------------------------

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn terms_gcd_i128(terms: &[(usize, i128)]) -> Option<i128> {
    let g = terms.iter().fold(0u128, |acc, &(_, a)| gcd_u128(acc, a.unsigned_abs()));
    i128::try_from(g).ok()
}

fn weights_gcd_u128(ws: &[(i128, OmegaCitation)]) -> u128 {
    ws.iter().fold(0u128, |acc, (m, _)| gcd_u128(acc, m.unsigned_abs()))
}

fn normalize_weights(ws: &mut [(i128, OmegaCitation)]) {
    let g = weights_gcd_u128(ws);
    if g > 1 {
        if let Ok(g_i) = i128::try_from(g) {
            for (m, _) in ws.iter_mut() {
                *m /= g_i;
            }
        }
    }
}

#[derive(Clone)]
struct SearchRow {
    row: OmegaRow,
    weights: Vec<(i128, OmegaCitation)>,
}

struct SplitCandidate {
    expr: Vec<(ITerm, i128)>,
    lo: i128,
    hi: i128,
}

enum FmOutcome {
    Refuted(Vec<(i128, OmegaCitation)>),
    Cuts(Vec<(Vec<(i128, OmegaCitation)>, i128, OmegaRow)>),
    Feasible(Option<SplitCandidate>),
}

fn omega_hash_bytes(mut h: u64, bs: &[u8]) -> u64 {
    for &b in bs {
        h = (h ^ b as u64).wrapping_mul(1099511628211);
    }
    h
}

#[inline]
fn omega_hash_mix(h: u64, x: u64) -> u64 {
    (h ^ x).wrapping_mul(0x517cc1b727220a95)
}

#[crate::grows_stack]
fn omega_hash_iterm(t: &ITerm) -> u64 {
    let mut h = 14695981039346656037u64;
    match t {
        ITerm::Var(s) => omega_hash_bytes(omega_hash_mix(h, 1), s.as_str().as_bytes()),
        ITerm::LocalValue(id) => omega_hash_mix(omega_hash_mix(h, 2), id.0 as u64),
        ITerm::Evidence(ev) => match ev {
            crate::types::IndexEvidence::Parameter(s) => {
                omega_hash_bytes(omega_hash_mix(h, 3), s.as_bytes())
            }
            crate::types::IndexEvidence::Local(n) => omega_hash_mix(omega_hash_mix(h, 4), *n as u64),
        },
        ITerm::Num(s) => omega_hash_bytes(omega_hash_mix(h, 5), s.as_str().as_bytes()),
        ITerm::Fn(s) => omega_hash_bytes(omega_hash_mix(h, 6), s.as_str().as_bytes()),
        ITerm::MVar(m) => omega_hash_mix(omega_hash_mix(h, 7), *m as u64),
        ITerm::Bin(op, a, b) => {
            let ot = match op {
                IdxOp::Add => 10,
                IdxOp::Sub => 11,
                IdxOp::Mul => 12,
            };
            h = omega_hash_mix(h, ot);
            h = omega_hash_mix(h, omega_hash_iterm(a));
            omega_hash_mix(h, omega_hash_iterm(b))
        }
        ITerm::App(f, args) => {
            h = omega_hash_mix(omega_hash_mix(h, 20), omega_hash_iterm(f));
            for a in args {
                h = omega_hash_mix(h, omega_hash_iterm(a));
            }
            h
        }
        ITerm::Lam(x, body) => {
            h = omega_hash_bytes(omega_hash_mix(h, 21), x.as_str().as_bytes());
            omega_hash_mix(h, omega_hash_iterm(body))
        }
        ITerm::TyFamily(f, args) => {
            h = omega_hash_bytes(omega_hash_mix(h, 22), f.as_str().as_bytes());
            omega_hash_mix(h, args.len() as u64)
        }
        ITerm::Inst(call) => {
            h = omega_hash_mix(h, 23);
            match &call.head {
                crate::types::IndexHead::Function(s) => {
                    h = omega_hash_bytes(omega_hash_mix(h, 1), s.as_bytes());
                }
                crate::types::IndexHead::Dictionary(s) => {
                    h = omega_hash_bytes(omega_hash_mix(h, 2), s.as_bytes());
                }
                crate::types::IndexHead::Marker => h = omega_hash_mix(h, 3),
                crate::types::IndexHead::DeclarationPending(n) => {
                    h = omega_hash_mix(omega_hash_mix(h, 4), *n as u64);
                }
            }
            h = omega_hash_mix(h, call.types.len() as u64);
            for d in &call.dictionaries {
                h = omega_hash_mix(h, omega_hash_iterm(d));
            }
            for arg in &call.arguments {
                match arg {
                    crate::types::IndexArgument::Value { value, .. }
                    | crate::types::IndexArgument::Evidence(value) => {
                        h = omega_hash_mix(h, omega_hash_iterm(value));
                    }
                    _ => h = omega_hash_mix(h, 29),
                }
            }
            h
        }
        ITerm::Proj(base, field) => {
            h = omega_hash_bytes(omega_hash_mix(h, 24), field.as_str().as_bytes());
            omega_hash_mix(h, omega_hash_iterm(base))
        }
        ITerm::Force(inner) => omega_hash_mix(omega_hash_mix(h, 25), omega_hash_iterm(inner)),
        ITerm::Delay(inner) => omega_hash_mix(omega_hash_mix(h, 26), omega_hash_iterm(inner)),
        ITerm::Codata(name, fields) => {
            h = omega_hash_bytes(omega_hash_mix(h, 27), name.as_str().as_bytes());
            for (k, v) in fields {
                h = omega_hash_bytes(h, k.as_str().as_bytes());
                h = omega_hash_mix(h, omega_hash_iterm(v));
            }
            h
        }
    }
}

/// Run Fourier-Motzkin on `rows` while collecting strict GCD cuts and tightest
/// two-sided bounds on primitive directions for `IntSplit`.
fn omega_fm(rows: &[SearchRow], sorts: &Sorts) -> FmOutcome {
    struct FmRow {
        terms: Vec<(usize, i128)>,
        c: i128,
        /// Sorted strictly ascending by index in `rows`; all weights > 0.
        deriv: Vec<(usize, i128)>,
        var_bits: u64,
    }

    #[inline(always)]
    fn fm_var_bits(terms: &[(usize, i128)]) -> u64 {
        let mut bits = 0u64;
        for &(v, _) in terms {
            if v < 64 {
                bits |= 1u64 << v;
            }
        }
        bits
    }

    enum InsertOutcome {
        Ok,
        Contradiction(Vec<(usize, i128)>),
        LimitExceeded,
    }

    fn normalize_fm(terms: &mut [(usize, i128)], c: &mut i128, deriv: &mut [(usize, i128)]) {
        let g = terms
            .iter()
            .map(|(_, a)| a.unsigned_abs())
            .chain(deriv.iter().map(|(_, m)| m.unsigned_abs()))
            .chain(std::iter::once(c.unsigned_abs()))
            .fold(0u128, gcd_u128);
        if g > 1 {
            if let Ok(g_i) = i128::try_from(g) {
                for (_, a) in terms.iter_mut() {
                    *a /= g_i;
                }
                *c /= g_i;
                for (_, m) in deriv.iter_mut() {
                    *m /= g_i;
                }
            }
        }
    }

    fn merge_scaled(
        a: &[(usize, i128)],
        ma: i128,
        b: &[(usize, i128)],
        mb: i128,
    ) -> Option<Vec<(usize, i128)>> {
        let mut out = Vec::with_capacity(a.len() + b.len());
        let (mut i, mut j) = (0, 0);
        while i < a.len() && j < b.len() {
            match a[i].0.cmp(&b[j].0) {
                std::cmp::Ordering::Less => {
                    let v = a[i].1.checked_mul(ma)?;
                    if v != 0 {
                        out.push((a[i].0, v));
                    }
                    i += 1;
                }
                std::cmp::Ordering::Greater => {
                    let v = b[j].1.checked_mul(mb)?;
                    if v != 0 {
                        out.push((b[j].0, v));
                    }
                    j += 1;
                }
                std::cmp::Ordering::Equal => {
                    let va = a[i].1.checked_mul(ma)?;
                    let vb = b[j].1.checked_mul(mb)?;
                    let sum = va.checked_add(vb)?;
                    if sum != 0 {
                        out.push((a[i].0, sum));
                    }
                    i += 1;
                    j += 1;
                }
            }
        }
        for &(k, v) in &a[i..] {
            let sv = v.checked_mul(ma)?;
            if sv != 0 {
                out.push((k, sv));
            }
        }
        for &(k, v) in &b[j..] {
            let sv = v.checked_mul(mb)?;
            if sv != 0 {
                out.push((k, sv));
            }
        }
        Some(out)
    }

    fn expand_deriv(deriv: &[(usize, i128)], rows: &[SearchRow]) -> Option<Vec<(i128, OmegaCitation)>> {
        let mut out: Vec<(i128, OmegaCitation)> = Vec::new();
        for &(idx, mult) in deriv {
            if mult <= 0 {
                return None;
            }
            for (w, cit) in &rows[idx].weights {
                let scaled = w.checked_mul(mult)?;
                if scaled <= 0 {
                    return None;
                }
                match out.iter_mut().find(|(_, existing)| existing == cit) {
                    Some((old, _)) => *old = old.checked_add(scaled)?,
                    None => out.push((scaled, cit.clone())),
                }
            }
        }
        normalize_weights(&mut out);
        Some(out)
    }

    /// Track tightest integer bounds `(lo, hi)` for each primitive direction `dir`
    /// (`dir . x >= lo` and `dir . x <= hi`).
    type DirBounds = HashMap<Vec<(usize, i128)>, (Option<i128>, Option<i128>)>;

    fn record_dir_bound(
        bounds: &mut DirBounds,
        unit_bounds: &mut [(Option<i128>, Option<i128>)],
        dir: &[(usize, i128)],
        neg: bool,
        g: i128,
        c: i128,
    ) {
        if g <= 0 {
            return;
        }
        let floored = c.div_euclid(g);
        if dir.len() == 1 && dir[0].1 == 1 {
            let v = dir[0].0;
            if let Some(slot) = unit_bounds.get_mut(v) {
                if neg {
                    if let Some(lo) = floored.checked_neg() {
                        slot.0 = Some(match slot.0 {
                            Some(prev) => prev.max(lo),
                            None => lo,
                        });
                    }
                } else {
                    slot.1 = Some(match slot.1 {
                        Some(prev) => prev.min(floored),
                        None => floored,
                    });
                }
            }
        }
        let entry = if let Some(existing) = bounds.get_mut(dir) {
            existing
        } else {
            bounds.entry(dir.to_vec()).or_insert((None, None))
        };
        if neg {
            // `-g * (dir . x) <= c`  =>  `-(dir . x) <= floor(c / g)`  =>  `dir . x >= -floor(c / g)`.
            if let Some(lo) = floored.checked_neg() {
                entry.0 = Some(match entry.0 {
                    Some(prev) => prev.max(lo),
                    None => lo,
                });
            }
        } else {
            // `g * (dir . x) <= c`  =>  `dir . x <= floor(c / g)`.
            entry.1 = Some(match entry.1 {
                Some(prev) => prev.min(floored),
                None => floored,
            });
        }
    }

    struct RowSet {
        rows: Vec<FmRow>,
        dirs: HashMap<Vec<(usize, i128)>, (Option<(usize, i128)>, Option<(usize, i128)>)>,
        scratch_dir: Vec<(usize, i128)>,
        limit: usize,
    }

    impl RowSet {
        #[crate::grows_stack]
        fn new(limit: usize) -> Self {
            Self {
                rows: Vec::new(),
                dirs: HashMap::new(),
                scratch_dir: Vec::new(),
                limit,
            }
        }

        fn subsumes_cut(&self, dir: &[(usize, i128)], neg: bool, cut_c: i128) -> bool {
            let Some(entry) = self.dirs.get(dir) else {
                return false;
            };
            let slot = if neg { entry.1 } else { entry.0 };
            let Some((old_idx, g_old)) = slot else {
                return false;
            };
            let old_c = self.rows[old_idx].c;
            // Existing row `old_c / g_old <= cut_c` iff `old_c <= cut_c * g_old`.
            cut_c.checked_mul(g_old).is_some_and(|rhs| old_c <= rhs)
        }

        fn insert(
            &mut self,
            mut row: FmRow,
            bounds: &mut DirBounds,
            unit_bounds: &mut [(Option<i128>, Option<i128>)],
        ) -> InsertOutcome {
            if row.terms.is_empty() {
                if row.c < 0 {
                    normalize_fm(&mut row.terms, &mut row.c, &mut row.deriv);
                    return InsertOutcome::Contradiction(row.deriv);
                }
                return InsertOutcome::Ok;
            }
            let Some(g_terms) = terms_gcd_i128(&row.terms) else {
                if self.rows.len() >= self.limit {
                    return InsertOutcome::LimitExceeded;
                }
                self.rows.push(row);
                return InsertOutcome::Ok;
            };
            let neg = row.terms[0].1 < 0;
            let mut dir = std::mem::take(&mut self.scratch_dir);
            dir.clear();
            if dir.capacity() < row.terms.len() {
                dir.reserve(row.terms.len() - dir.capacity());
            }
            let mut dir_ok = true;
            for &(v, a) in &row.terms {
                let q = a / g_terms;
                let dq = if neg {
                    match q.checked_neg() {
                        Some(x) => x,
                        None => {
                            dir_ok = false;
                            break;
                        }
                    }
                } else {
                    q
                };
                dir.push((v, dq));
            }
            if !dir_ok {
                self.scratch_dir = dir;
                if self.rows.len() >= self.limit {
                    return InsertOutcome::LimitExceeded;
                }
                self.rows.push(row);
                return InsertOutcome::Ok;
            }
            record_dir_bound(bounds, unit_bounds, &dir, neg, g_terms, row.c);
            let entry = if let Some(existing) = self.dirs.get_mut(dir.as_slice()) {
                self.scratch_dir = dir;
                existing
            } else {
                self.dirs.entry(dir).or_insert((None, None))
            };
            let opp_slot = if neg { entry.0 } else { entry.1 };
            if let Some((opp_idx, g_opp)) = opp_slot {
                let opp = &self.rows[opp_idx];
                let d = gcd_u128(g_terms.unsigned_abs(), g_opp.unsigned_abs()) as i128;
                let m_new = g_opp / d;
                let m_opp = g_terms / d;
                let c_sum = row
                    .c
                    .checked_mul(m_new)
                    .and_then(|x| opp.c.checked_mul(m_opp).and_then(|y| x.checked_add(y)));
                if let Some(mut c_total) = c_sum {
                    if c_total < 0 {
                        if let Some(mut deriv) = merge_scaled(&row.deriv, m_new, &opp.deriv, m_opp)
                        {
                            normalize_fm(&mut [], &mut c_total, &mut deriv);
                            return InsertOutcome::Contradiction(deriv);
                        }
                    }
                }
            }
            let same_slot = if neg { &mut entry.1 } else { &mut entry.0 };
            if let Some((old_idx, g_old)) = *same_slot {
                let old_c = self.rows[old_idx].c;
                if let (Some(lhs), Some(rhs)) =
                    (row.c.checked_mul(g_old), old_c.checked_mul(g_terms))
                {
                    if lhs < rhs || (lhs == rhs && g_terms < g_old) {
                        self.rows[old_idx] = row;
                        *same_slot = Some((old_idx, g_terms));
                    }
                    return InsertOutcome::Ok;
                }
                if self.rows.len() >= self.limit {
                    return InsertOutcome::LimitExceeded;
                }
                self.rows.push(row);
                return InsertOutcome::Ok;
            }
            if self.rows.len() >= self.limit {
                return InsertOutcome::LimitExceeded;
            }
            let idx = self.rows.len();
            self.rows.push(row);
            *same_slot = Some((idx, g_terms));
            InsertOutcome::Ok
        }
    }

    // Intern all distinct variable keys using an intrusive u64 hash chain.
    let mut var_table: Vec<&ITerm> = Vec::new();
    let mut var_head: HashMap<u64, usize> = HashMap::new();
    let mut var_next: Vec<Option<usize>> = Vec::new();
    let mut dir_bounds: DirBounds = HashMap::new();
    let mut unit_bounds: Vec<(Option<i128>, Option<i128>)> = Vec::new();
    let mut init_set = RowSet::new(usize::MAX);
    for (i, sr) in rows.iter().enumerate() {
        let mut terms: Vec<(usize, i128)> = Vec::with_capacity(sr.row.terms.len());
        for (t, a) in &sr.row.terms {
            if *a == 0 {
                continue;
            }
            let h = omega_hash_iterm(t);
            let mut found = None;
            let mut cur_opt = var_head.get(&h).copied();
            while let Some(idx) = cur_opt {
                if var_table[idx] == t {
                    found = Some(idx);
                    break;
                }
                cur_opt = var_next[idx];
            }
            let id = match found {
                Some(pos) => pos,
                None => {
                    let pos = var_table.len();
                    var_table.push(t);
                    var_next.push(var_head.insert(h, pos));
                    unit_bounds.push((None, None));
                    pos
                }
            };
            terms.push((id, *a));
        }
        terms.sort_unstable_by_key(|&(v, _)| v);
        let mut coalesced: Vec<(usize, i128)> = Vec::with_capacity(terms.len());
        for (v, a) in terms {
            if let Some(last) = coalesced.last_mut() {
                if last.0 == v {
                    let Some(s) = last.1.checked_add(a) else {
                        return FmOutcome::Feasible(None);
                    };
                    last.1 = s;
                    continue;
                }
            }
            coalesced.push((v, a));
        }
        coalesced.retain(|&(_, a)| a != 0);
        let var_bits = fm_var_bits(&coalesced);
        let row = FmRow { terms: coalesced, c: sr.row.c, deriv: vec![(i, 1)], var_bits };
        match init_set.insert(row, &mut dir_bounds, &mut unit_bounds) {
            InsertOutcome::Ok => {}
            InsertOutcome::Contradiction(deriv) => {
                if let Some(ws) = expand_deriv(&deriv, rows) {
                    return FmOutcome::Refuted(ws);
                }
                return FmOutcome::Feasible(None);
            }
            InsertOutcome::LimitExceeded => return FmOutcome::Feasible(None),
        }
    }

    let num_vars = var_table.len();
    let mut cur: Vec<FmRow> = init_set
        .rows
        .iter()
        .map(|r| FmRow {
            terms: r.terms.clone(),
            c: r.c,
            deriv: r.deriv.clone(),
            var_bits: r.var_bits,
        })
        .collect();
    let mut pos_count = vec![0usize; num_vars];
    let mut neg_count = vec![0usize; num_vars];
    let mut max_pos = vec![0i128; num_vars];
    let mut max_neg = vec![0i128; num_vars];

    let eliminate_pure_vars = |cur: &mut Vec<FmRow>,
                               pos_count: &mut [usize],
                               neg_count: &mut [usize],
                               max_pos: &mut [i128],
                               max_neg: &mut [i128]| {
        loop {
            pos_count.fill(0);
            neg_count.fill(0);
            max_pos.fill(0);
            max_neg.fill(0);
            for r in cur.iter() {
                for &(v, a) in &r.terms {
                    if a > 0 {
                        pos_count[v] += 1;
                        if a > max_pos[v] {
                            max_pos[v] = a;
                        }
                    } else if a < 0 {
                        neg_count[v] += 1;
                        let neg_a = a.saturating_neg();
                        if neg_a > max_neg[v] {
                            max_neg[v] = neg_a;
                        }
                    }
                }
            }
            if num_vars <= 64 {
                let mut pure_mask = 0u64;
                for v in 0..num_vars {
                    if (pos_count[v] > 0) ^ (neg_count[v] > 0) {
                        pure_mask |= 1u64 << v;
                    }
                }
                if pure_mask == 0 {
                    break;
                }
                cur.retain(|r| (r.var_bits & pure_mask) == 0);
            } else {
                let has_pure = (0..num_vars).any(|v| (pos_count[v] > 0) ^ (neg_count[v] > 0));
                if !has_pure {
                    break;
                }
                cur.retain(|r| r.terms.iter().all(|&(v, _)| pos_count[v] > 0 && neg_count[v] > 0));
            }
            if cur.is_empty() {
                pos_count.fill(0);
                neg_count.fill(0);
                max_pos.fill(0);
                max_neg.fill(0);
                break;
            }
        }
    };

    eliminate_pure_vars(&mut cur, &mut pos_count, &mut neg_count, &mut max_pos, &mut max_neg);

    let mut discovered_cuts: Vec<(Vec<(i128, OmegaCitation)>, i128, OmegaRow)> = Vec::new();
    let mut cut_keys: Vec<(Vec<(usize, i128)>, bool, i128)> = Vec::new();

    if cur.len() <= OMEGA_MAX_ROWS {
        loop {
            if cur.is_empty() {
                break;
            }
            let Some(best_var) = (0..num_vars)
                .filter(|&v| pos_count[v] > 0 && neg_count[v] > 0)
                .min_by_key(|&v| {
                    // Priority 0: pinned variable (`lo == hi`) so substituting its
                    // exact integer value exposes divisibility on all remaining variables.
                    let pinned = matches!(unit_bounds[v], (Some(lo), Some(hi)) if lo == hi);
                    // Priority 1: exact Omega elimination (all pos coeffs == 1 or all neg coeffs == 1).
                    let exact = max_pos[v] == 1 || max_neg[v] == 1;
                    let tier = if pinned {
                        0u8
                    } else if exact {
                        1u8
                    } else {
                        2u8
                    };
                    let prod = pos_count[v] * neg_count[v];
                    let net = prod as isize - (pos_count[v] + neg_count[v]) as isize;
                    (tier, net, prod)
                })
            else {
                break;
            };

            let mut next_set = RowSet::new(OMEGA_MAX_ROWS);
            let mut pos: Vec<(i128, FmRow)> = Vec::with_capacity(pos_count[best_var]);
            let mut neg: Vec<(i128, FmRow)> = Vec::with_capacity(neg_count[best_var]);
            let mut overflow = false;
            for r in cur {
                if best_var < 64 && (r.var_bits & (1u64 << best_var)) == 0 {
                    match next_set.insert(r, &mut dir_bounds, &mut unit_bounds) {
                        InsertOutcome::Ok => {}
                        InsertOutcome::Contradiction(deriv) => {
                            if let Some(ws) = expand_deriv(&deriv, rows) {
                                return FmOutcome::Refuted(ws);
                            }
                            overflow = true;
                            break;
                        }
                        InsertOutcome::LimitExceeded => {
                            overflow = true;
                            break;
                        }
                    }
                    continue;
                }
                match r.terms.binary_search_by_key(&best_var, |&(v, _)| v) {
                    Ok(idx) => {
                        let a = r.terms[idx].1;
                        if a > 0 {
                            pos.push((a, r));
                        } else {
                            neg.push((a, r));
                        }
                    }
                    Err(_) => match next_set.insert(r, &mut dir_bounds, &mut unit_bounds) {
                        InsertOutcome::Ok => {}
                        InsertOutcome::Contradiction(deriv) => {
                            if let Some(ws) = expand_deriv(&deriv, rows) {
                                return FmOutcome::Refuted(ws);
                            }
                            overflow = true;
                            break;
                        }
                        InsertOutcome::LimitExceeded => {
                            overflow = true;
                            break;
                        }
                    },
                }
            }
            if overflow {
                break;
            }

            'pairs: for (ap, p) in &pos {
                for (an_neg, n) in &neg {
                    let Some(an) = an_neg.checked_neg() else {
                        continue;
                    };
                    let g_pair = gcd_u128(ap.unsigned_abs(), an.unsigned_abs()) as i128;
                    let mp = an / g_pair;
                    let mn = *ap / g_pair;
                    let Some(mut c) = p
                        .c
                        .checked_mul(mp)
                        .and_then(|x| n.c.checked_mul(mn).and_then(|y| x.checked_add(y)))
                    else {
                        continue;
                    };
                    let Some(mut terms) = merge_scaled(&p.terms, mp, &n.terms, mn) else {
                        continue;
                    };
                    let Some(mut deriv) = merge_scaled(&p.deriv, mp, &n.deriv, mn) else {
                        continue;
                    };
                    normalize_fm(&mut terms, &mut c, &mut deriv);

                    // Detect strict GCD cuts (`g > 1` and `c % g != 0`) that are not
                    // already subsumed by `init_set`.
                    if !terms.is_empty() && discovered_cuts.len() < OMEGA_MAX_CUTS_PER_ROUND {
                        if let Some(g_terms) = terms_gcd_i128(&terms) {
                            if g_terms > 1 && c.rem_euclid(g_terms) != 0 {
                                let cut_c = c.div_euclid(g_terms);
                                let is_neg = terms[0].1 < 0;
                                let dir: Option<Vec<(usize, i128)>> = terms
                                    .iter()
                                    .map(|&(v, a)| {
                                        let q = a / g_terms;
                                        if is_neg { q.checked_neg().map(|x| (v, x)) } else { Some((v, q)) }
                                    })
                                    .collect();
                                if let Some(dir) = dir {
                                    let already = init_set.subsumes_cut(&dir, is_neg, cut_c)
                                        || cut_keys.iter().any(|(d, neg_flag, cc)| {
                                            *neg_flag == is_neg && *d == dir && *cc <= cut_c
                                        });
                                    if !already {
                                        if let Some(ws) = expand_deriv(&deriv, rows) {
                                            let cut_terms: Vec<(ITerm, i128)> = terms
                                                .iter()
                                                .map(|&(v, a)| (var_table[v].clone(), a / g_terms))
                                                .collect();
                                            if let Some(canon_terms) = canonicalize_terms(cut_terms) {
                                                cut_keys.push((dir, is_neg, cut_c));
                                                discovered_cuts.push((
                                                    ws,
                                                    g_terms,
                                                    OmegaRow { terms: canon_terms, c: cut_c },
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    let var_bits = fm_var_bits(&terms);
                    match next_set.insert(
                        FmRow { terms, c, deriv, var_bits },
                        &mut dir_bounds,
                        &mut unit_bounds,
                    ) {
                        InsertOutcome::Ok => {}
                        InsertOutcome::Contradiction(deriv) => {
                            if let Some(ws) = expand_deriv(&deriv, rows) {
                                return FmOutcome::Refuted(ws);
                            }
                            overflow = true;
                            break 'pairs;
                        }
                        InsertOutcome::LimitExceeded => {
                            overflow = true;
                            break 'pairs;
                        }
                    }
                }
            }
            if overflow {
                break;
            }

            cur = next_set.rows;
            eliminate_pure_vars(
                &mut cur,
                &mut pos_count,
                &mut neg_count,
                &mut max_pos,
                &mut max_neg,
            );
        }
    }

    if !discovered_cuts.is_empty() {
        return FmOutcome::Cuts(discovered_cuts);
    }

    // No rational contradiction and no new GCD cut: pick the tightest bounded
    // primitive direction `(dir, lo, hi)` with `lo < hi` for `IntSplit`.
    let mut best: Option<(i128, usize, SplitCandidate)> = None;
    for (dir, (lo_opt, hi_opt)) in dir_bounds {
        let (Some(lo), Some(hi)) = (lo_opt, hi_opt) else {
            continue;
        };
        if lo >= hi {
            continue;
        }
        let Some(span) = hi.checked_sub(lo) else {
            continue;
        };
        // Only split on expressions whose atoms all have known integer sorts.
        if !dir.iter().all(|&(v, _)| sorts.term(var_table[v]).is_some()) {
            continue;
        }
        let expr: Vec<(ITerm, i128)> =
            dir.iter().map(|&(v, a)| (var_table[v].clone(), a)).collect();
        let Some(expr) = canonicalize_terms(expr) else {
            continue;
        };
        if expr.is_empty() {
            continue;
        }
        let len = expr.len();
        let better = match &best {
            None => true,
            Some((best_span, best_len, _)) => (span, len) < (*best_span, *best_len),
        };
        if better {
            best = Some((span, len, SplitCandidate { expr, lo, hi }));
        }
    }

    FmOutcome::Feasible(best.map(|(_, _, cand)| cand))
}

fn collect_terms_from_rows(rows: &[SearchRow], out: &mut Vec<ITerm>) {
    for sr in rows {
        for (t, _) in &sr.row.terms {
            if !out.contains(t) {
                out.push(t.clone());
            }
        }
    }
}

#[crate::grows_stack]
fn collect_terms_from_norm(p: &NormProp, sorts: &Sorts, out: &mut Vec<ITerm>) {
    match p {
        NormProp::And(a, b) | NormProp::Or(a, b) => {
            collect_terms_from_norm(a, sorts, out);
            collect_terms_from_norm(b, sorts, out);
        }
        other => {
            if let Some(r) = atom_row(other, sorts) {
                for (t, _) in r.terms {
                    if !out.contains(&t) {
                        out.push(t);
                    }
                }
            }
        }
    }
}

struct PendingCut {
    weights: Vec<(i128, OmegaCitation)>,
    divisor: i128,
}

fn wrap_cuts(cuts: Vec<PendingCut>, mut cert: OmegaCert) -> OmegaCert {
    for cut in cuts.into_iter().rev() {
        cert = OmegaCert::GcdCut {
            weights: cut.weights,
            divisor: cut.divisor,
            cont: Box::new(cert),
        };
    }
    cert
}

#[allow(clippy::too_many_arguments)]
#[crate::grows_stack]
fn omega_refute(
    rows: &[SearchRow],
    disjs: &[(OmegaCitation, NormProp, NormProp)],
    seen_disjs: &[NormProp],
    alt_depth: usize,
    next_derived: usize,
    prop_fuel: usize,
    int_fuel: usize,
    sorts: &Sorts,
) -> Option<OmegaCert> {
    let mut cur_rows = rows.to_vec();
    let mut cur_derived = next_derived;
    let mut committed_cuts: Vec<PendingCut> = Vec::new();
    let mut split_candidate: Option<SplitCandidate> = None;

    for _round in 0..OMEGA_MAX_CUT_ROUNDS {
        // 1. Check for immediate contradiction or single-row strict GCD cuts.
        let mut tightened_any = false;
        for sr in cur_rows.iter_mut() {
            if sr.row.terms.is_empty() {
                if sr.row.c < 0 {
                    let mut ws = sr.weights.clone();
                    normalize_weights(&mut ws);
                    return Some(wrap_cuts(committed_cuts, OmegaCert::Farkas(ws)));
                }
                continue;
            }
            let g_u = sr.row.terms.iter().fold(0u128, |acc, (_, a)| gcd_u128(acc, a.unsigned_abs()));
            if let Ok(g) = i128::try_from(g_u) {
                if g > 1 && sr.row.c.rem_euclid(g) != 0 {
                    let mut ws = sr.weights.clone();
                    normalize_weights(&mut ws);
                    let cut_id = cur_derived;
                    cur_derived += 1;
                    committed_cuts.push(PendingCut { weights: ws, divisor: g });
                    for (_, a) in sr.row.terms.iter_mut() {
                        *a /= g;
                    }
                    sr.row.c = sr.row.c.div_euclid(g);
                    sr.weights = vec![(1, OmegaCitation::Derived(cut_id))];
                    tightened_any = true;
                }
            }
        }
        if tightened_any {
            // Re-run FM immediately on tightened rows (which may already contradict).
        }

        match omega_fm(&cur_rows, sorts) {
            FmOutcome::Refuted(ws) => {
                return Some(wrap_cuts(committed_cuts, OmegaCert::Farkas(ws)));
            }
            FmOutcome::Cuts(cuts) => {
                for (ws, divisor, cut_row) in cuts {
                    let cut_id = cur_derived;
                    cur_derived += 1;
                    committed_cuts.push(PendingCut { weights: ws, divisor });
                    cur_rows.push(SearchRow {
                        row: cut_row,
                        weights: vec![(1, OmegaCitation::Derived(cut_id))],
                    });
                }
            }
            FmOutcome::Feasible(cand) => {
                split_candidate = cand;
                break;
            }
        }
    }

    // 2. Propositional disjunction splitting (`Split`).
    if prop_fuel > 0 {
        // Prefer negated-goal disjunctions first, then hypothesis disjunctions.
        let pick = disjs.iter().enumerate().find(|(_, (cit, a, b))| {
            let full = NormProp::Or(Box::new(a.clone()), Box::new(b.clone()));
            matches!(cit, OmegaCitation::NegatedGoal(_)) && !seen_disjs.contains(&full)
        }).or_else(|| {
            disjs.iter().enumerate().find(|(_, (_, a, b))| {
                let full = NormProp::Or(Box::new(a.clone()), Box::new(b.clone()));
                !seen_disjs.contains(&full)
            })
        });

        if let Some((idx, (cit, a, b))) = pick {
            let cit = cit.clone();
            let a = a.clone();
            let b = b.clone();
            let full = NormProp::Or(Box::new(a.clone()), Box::new(b.clone()));
            let mut next_seen = seen_disjs.to_vec();
            next_seen.push(full);
            let remaining: Vec<_> = disjs
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != idx)
                .map(|(_, d)| d.clone())
                .collect();

            let solve_branch = |branch: &NormProp| -> Option<OmegaCert> {
                let mut branch_rows = cur_rows.clone();
                let mut branch_disjs = remaining.clone();
                let mut new_terms: Vec<ITerm> = Vec::new();
                collect_terms_from_rows(&branch_rows, &mut new_terms);
                let prev_len = new_terms.len();
                for (conj_idx, c) in norm_conjuncts(branch).into_iter().enumerate() {
                    let b_cit = OmegaCitation::Alternative { depth: alt_depth, conj: conj_idx };
                    match c {
                        NormProp::Or(x, y) => branch_disjs.push((b_cit, *x, *y)),
                        other => {
                            if let Some(row) = atom_row(&other, sorts) {
                                for (t, _) in &row.terms {
                                    if !new_terms.contains(t) {
                                        new_terms.push(t.clone());
                                    }
                                }
                                branch_rows.push(SearchRow { row, weights: vec![(1, b_cit)] });
                            }
                        }
                    }
                }
                for term in &new_terms[prev_len..] {
                    for (which, drow) in sort_domain_rows(term, sorts).into_iter().enumerate() {
                        branch_rows.push(SearchRow {
                            row: drow,
                            weights: vec![(1, OmegaCitation::Domain { term: term.clone(), which })],
                        });
                    }
                }
                omega_refute(
                    &branch_rows,
                    &branch_disjs,
                    &next_seen,
                    alt_depth + 1,
                    cur_derived,
                    prop_fuel - 1,
                    int_fuel,
                    sorts,
                )
            };

            if let Some(left_cert) = solve_branch(&a) {
                if let Some(right_cert) = solve_branch(&b) {
                    return Some(wrap_cuts(
                        committed_cuts,
                        OmegaCert::Split {
                            on: cit,
                            left: Box::new(left_cert),
                            right: Box::new(right_cert),
                        },
                    ));
                }
            }
            return None;
        }
    }

    // 3. Bounded integer branch-and-bound (`IntSplit`).
    if int_fuel > 0 {
        if let Some(cand) = split_candidate {
            // Midpoint `lo <= mid < hi` computed without overflow.
            let mid = cand.lo.checked_add(cand.hi.checked_sub(cand.lo)?.div_euclid(2))?;
            let ge_bound = mid.checked_add(1)?.checked_neg()?;
            let mut ge_terms = Vec::with_capacity(cand.expr.len());
            for (t, a) in &cand.expr {
                ge_terms.push((t.clone(), a.checked_neg()?));
            }
            let split_id = cur_derived;

            let mut left_rows = cur_rows.clone();
            left_rows.push(SearchRow {
                row: OmegaRow { terms: cand.expr.clone(), c: mid },
                weights: vec![(1, OmegaCitation::Derived(split_id))],
            });
            let left_cert = omega_refute(
                &left_rows,
                disjs,
                seen_disjs,
                alt_depth,
                cur_derived + 1,
                prop_fuel,
                int_fuel - 1,
                sorts,
            )?;

            let mut right_rows = cur_rows;
            right_rows.push(SearchRow {
                row: OmegaRow { terms: ge_terms, c: ge_bound },
                weights: vec![(1, OmegaCitation::Derived(split_id))],
            });
            let right_cert = omega_refute(
                &right_rows,
                disjs,
                seen_disjs,
                alt_depth,
                cur_derived + 1,
                prop_fuel,
                int_fuel - 1,
                sorts,
            )?;

            return Some(wrap_cuts(
                committed_cuts,
                OmegaCert::IntSplit {
                    expr: cand.expr,
                    bound: mid,
                    le_cert: Box::new(left_cert),
                    ge_cert: Box::new(right_cert),
                },
            ));
        }
    }

    None
}

#[crate::grows_stack]
fn search_norm_goal(
    hyps: &[PTerm],
    pos_goal: &NormProp,
    neg_goal: &NormProp,
    sorts: &Sorts,
) -> Option<OmegaProof> {
    match (pos_goal, neg_goal) {
        (NormProp::Truth, _) => return Some(OmegaProof::Trivial),
        (NormProp::And(pa, pb), NormProp::Or(na, nb)) => {
            let p1 = search_norm_goal(hyps, pa, na, sorts)?;
            let p2 = search_norm_goal(hyps, pb, nb, sorts)?;
            return Some(OmegaProof::Conjunction(Box::new(p1), Box::new(p2)));
        }
        _ => {}
    }

    let mut rows: Vec<SearchRow> = Vec::new();
    let mut disjs: Vec<(OmegaCitation, NormProp, NormProp)> = Vec::new();
    let mut terms: Vec<ITerm> = Vec::new();

    for (conj_idx, c) in norm_conjuncts(neg_goal).into_iter().enumerate() {
        let cit = OmegaCitation::NegatedGoal(conj_idx);
        collect_terms_from_norm(&c, sorts, &mut terms);
        match c {
            NormProp::Or(a, b) => disjs.push((cit, *a, *b)),
            other => {
                if let Some(row) = atom_row(&other, sorts) {
                    rows.push(SearchRow { row, weights: vec![(1, cit)] });
                }
            }
        }
    }

    // Innermost-first deduplication so freshly re-derived evidence after a
    // mutable write is cited ahead of any older identical hypothesis.
    for (hyp_idx, h) in hyps.iter().enumerate().rev() {
        if hyps[hyp_idx + 1..].iter().any(|later| later == h) {
            continue;
        }
        let nh = normal(true, h);
        for (conj_idx, c) in norm_conjuncts(&nh).into_iter().enumerate() {
            let cit = OmegaCitation::Hyp { hyp: hyp_idx, conj: conj_idx };
            collect_terms_from_norm(&c, sorts, &mut terms);
            match c {
                NormProp::Or(a, b) => disjs.push((cit, *a, *b)),
                other => {
                    if let Some(row) = atom_row(&other, sorts) {
                        rows.push(SearchRow { row, weights: vec![(1, cit)] });
                    }
                }
            }
        }
    }

    // Add domain axioms (`Nat >= 0`, `Bounded(lo, hi)`) for every term in scope.
    for term in &terms {
        for (which, drow) in sort_domain_rows(term, sorts).into_iter().enumerate() {
            rows.push(SearchRow {
                row: drow,
                weights: vec![(1, OmegaCitation::Domain { term: term.clone(), which })],
            });
        }
    }

    let cert = omega_refute(
        &rows,
        &disjs,
        &[],
        0,
        0,
        OMEGA_MAX_PROP_SPLITS,
        OMEGA_MAX_INT_SPLITS,
        sorts,
    )?;
    Some(OmegaProof::Refutation(cert))
}

/// Attempt to prove `goal` from `hyps` under `sorts` using Integer Presburger
/// Arithmetic (`omega`). Every candidate proof is independently re-checked by
/// [`check_omega_proof`] before returning `Some`.
pub fn omega_entails(hyps: &[PTerm], goal: &PTerm, sorts: &Sorts) -> Option<OmegaProof> {
    let pos_goal = normal(true, goal);
    let neg_goal = normal(false, goal);
    let proof = search_norm_goal(hyps, &pos_goal, &neg_goal, sorts)?;
    check_omega_proof(hyps, goal, &proof, sorts).then_some(proof)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Scalar;

    fn var(name: &str) -> ITerm {
        ITerm::Var(name.into())
    }
    #[crate::grows_stack]
    fn num(n: i128) -> ITerm {
        ITerm::num(n)
    }
    fn add(a: ITerm, b: ITerm) -> ITerm {
        ITerm::Bin(IdxOp::Add, Box::new(a), Box::new(b))
    }
    fn sub(a: ITerm, b: ITerm) -> ITerm {
        ITerm::Bin(IdxOp::Sub, Box::new(a), Box::new(b))
    }
    fn mul(a: ITerm, b: ITerm) -> ITerm {
        ITerm::Bin(IdxOp::Mul, Box::new(a), Box::new(b))
    }
    fn cmp(op: IdxCmp, a: ITerm, b: ITerm) -> PTerm {
        PTerm::Cmp(op, Box::new(a), Box::new(b))
    }
    fn int_sorts(names: &[&str]) -> Sorts {
        Sorts {
            vars: names.iter().map(|n| ((*n).to_string(), IntSort::Int)).collect(),
            fns: Vec::new(),
            values: Vec::new(),
        }
    }
    fn nat_sorts(names: &[&str]) -> Sorts {
        Sorts {
            vars: names.iter().map(|n| ((*n).to_string(), IntSort::Nat)).collect(),
            fns: Vec::new(),
            values: Vec::new(),
        }
    }

    #[test]
    fn probe_length_minus_step_is_linear() {
        // `i + 8 <= length b` |- `length b - (i + 8) >= 0`
        let s = Sorts {
            vars: vec![("i".into(), IntSort::Nat)],
            fns: vec![("<builtin>.length".into(), 1, IntSort::Nat)],
            values: Vec::new(),
        };
        let len_b = ITerm::App(Box::new(ITerm::Fn("<builtin>.length".into())), vec![var("b")]);
        let step = add(var("i"), num(8));
        let hyp = vec![cmp(IdxCmp::Le, step.clone(), len_b.clone())];
        let goal = cmp(IdxCmp::Ge, sub(len_b.clone(), step), num(0));
        let got = omega_entails(&hyp, &goal, &s);
        println!("probe result: {}", got.is_some());
        assert!(got.is_some(), "linear arithmetic must close the measure obligation");
    }

    #[test]
    fn gcd_cuts_prove_parity_and_tightening() {
        let s = int_sorts(&["x", "y"]);
        // 2*x == 1 -> False
        let h1 = vec![cmp(IdxCmp::Eq, mul(num(2), var("x")), num(1))];
        assert!(omega_entails(&h1, &PTerm::Lit(false), &s).is_some());

        // 2*x == 2*y + 1 -> False
        let h2 = vec![cmp(IdxCmp::Eq, mul(num(2), var("x")), add(mul(num(2), var("y")), num(1)))];
        assert!(omega_entails(&h2, &PTerm::Lit(false), &s).is_some());

        // 2*x <= 5 -> x <= 2
        let h3 = vec![cmp(IdxCmp::Le, mul(num(2), var("x")), num(5))];
        assert!(omega_entails(&h3, &cmp(IdxCmp::Le, var("x"), num(2)), &s).is_some());

        // Negative floor division: 2*x <= -1 -> x <= -1
        let h4 = vec![cmp(IdxCmp::Le, mul(num(2), var("x")), num(-1))];
        assert!(omega_entails(&h4, &cmp(IdxCmp::Le, var("x"), num(-1)), &s).is_some());

        // 3*x + 6*y == 1 -> False
        let h5 = vec![cmp(IdxCmp::Eq, add(mul(num(3), var("x")), mul(num(6), var("y"))), num(1))];
        assert!(omega_entails(&h5, &PTerm::Lit(false), &s).is_some());

        // 2*x <= 3 && 3*x >= 4 -> False
        let h6 = vec![
            cmp(IdxCmp::Le, mul(num(2), var("x")), num(3)),
            cmp(IdxCmp::Ge, mul(num(3), var("x")), num(4)),
        ];
        assert!(omega_entails(&h6, &PTerm::Lit(false), &s).is_some());
    }

    #[test]
    fn derived_fm_gcd_and_int_split_solve_hard_integer_systems() {
        let s = int_sorts(&["x", "y", "z"]);
        // 4-row diamond around (1/2, 1/2): every input row has gcd == 1.
        let diamond = vec![
            cmp(IdxCmp::Ge, add(var("x"), var("y")), num(1)),
            cmp(IdxCmp::Le, add(var("x"), var("y")), num(1)),
            cmp(IdxCmp::Le, sub(var("x"), var("y")), num(0)),
            cmp(IdxCmp::Le, sub(var("y"), var("x")), num(0)),
        ];
        assert!(omega_entails(&diamond, &PTerm::Lit(false), &s).is_some());

        // 4-corner-cut unit square: both x and y project onto [0, 1], requiring IntSplit.
        let square = vec![
            cmp(IdxCmp::Ge, add(mul(num(3), var("x")), mul(num(2), var("y"))), num(1)),
            cmp(IdxCmp::Le, add(mul(num(2), var("x")), mul(num(3), var("y"))), num(4)),
            cmp(IdxCmp::Le, sub(mul(num(3), var("x")), mul(num(2), var("y"))), num(2)),
            cmp(IdxCmp::Le, sub(mul(num(2), var("y")), mul(num(3), var("x"))), num(1)),
            cmp(IdxCmp::Ge, var("x"), num(0)),
            cmp(IdxCmp::Le, var("x"), num(1)),
            cmp(IdxCmp::Ge, var("y"), num(0)),
            cmp(IdxCmp::Le, var("y"), num(1)),
        ];
        let proof = omega_entails(&square, &PTerm::Lit(false), &s).expect("must refute");
        assert!(check_omega_proof(&square, &PTerm::Lit(false), &proof, &s));

        // Frobenius coin problem: x, y :: Nat -> 3*x + 5*y /= 7 (requires IntSplit)
        let ns = nat_sorts(&["x", "y"]);
        let frob7 = cmp(IdxCmp::Ne, add(mul(num(3), var("x")), mul(num(5), var("y"))), num(7));
        assert!(omega_entails(&[], &frob7, &ns).is_some());

        // Satisfiable Frobenius: 3*x + 5*y /= 8 (x=1, y=1) MUST be rejected!
        let frob8 = cmp(IdxCmp::Ne, add(mul(num(3), var("x")), mul(num(5), var("y"))), num(8));
        assert!(omega_entails(&[], &frob8, &ns).is_none());
    }

    #[test]
    fn checker_rejects_tampered_certificates_and_unsound_sorts() {
        let s = int_sorts(&["x"]);
        // Satisfiable: 2*x <= 4 does NOT imply x <= 1
        let h = vec![cmp(IdxCmp::Le, mul(num(2), var("x")), num(4))];
        assert!(omega_entails(&h, &cmp(IdxCmp::Le, var("x"), num(1)), &s).is_none());

        // Int is NOT assumed >= 0
        assert!(omega_entails(&[], &cmp(IdxCmp::Ge, var("x"), num(0)), &s).is_none());

        // Wrapping U64 arithmetic is NOT linearized
        let u64_sorts = Sorts {
            vars: vec![("x".into(), IntSort::of_scalar(Scalar::U64).unwrap())],
            fns: Vec::new(),
            values: Vec::new(),
        };
        assert!(
            omega_entails(&[], &cmp(IdxCmp::Gt, add(var("x"), num(1)), var("x")), &u64_sorts)
                .is_none()
        );

        // Tampered GcdCut with non-dividing divisor is rejected by checker.
        let bad_gcd = OmegaProof::Refutation(OmegaCert::GcdCut {
            weights: vec![(1, OmegaCitation::Hyp { hyp: 0, conj: 0 })],
            divisor: 3, // 2 is not divisible by 3!
            cont: Box::new(OmegaCert::Farkas(vec![
                (1, OmegaCitation::Derived(0)),
                (1, OmegaCitation::NegatedGoal(0)),
            ])),
        });
        assert!(!check_omega_proof(&h, &cmp(IdxCmp::Le, var("x"), num(1)), &bad_gcd, &s));

        // Tampered IntSplit on unknown/float sort is rejected by checker.
        let empty_sorts = Sorts::default();
        let bad_split = OmegaProof::Refutation(OmegaCert::IntSplit {
            expr: vec![(var("f"), 1)],
            bound: 0,
            le_cert: Box::new(OmegaCert::Farkas(vec![
                (1, OmegaCitation::Derived(0)),
                (1, OmegaCitation::NegatedGoal(0)),
            ])),
            ge_cert: Box::new(OmegaCert::Farkas(vec![
                (1, OmegaCitation::Derived(0)),
                (1, OmegaCitation::NegatedGoal(0)),
            ])),
        });
        assert!(!check_omega_proof(&[], &PTerm::Lit(false), &bad_split, &empty_sorts));
    }
}
