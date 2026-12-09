//! Kernel-checked / sound algebraic & arithmetic decision tactics:
//! - `ring` / `ring_nf`: canonical multivariate polynomial normalization over `(Int/Nat, +, -, *)`
//! - `positivity`: structural sign & sum-of-squares analysis (`>= 0`, `> 0`, `/= 0`)
//! - `nlinarith`: sound nonlinear consequence generation (products of nonnegatives & squares)
//!   followed by ring-normalized linear/Presburger discharge
//! - `norm_num`: exact ground arithmetic & propositional constant evaluation
//!
//! Every derived fact carries exact hypothesis dependency indices (`Vec<usize>`)
//! so Cinch's stale-mutable-evidence checker remains 100% sound.

use std::collections::BTreeMap;

use crate::core::LocalId;
use crate::types::{ITerm, IdxCmp, IdxOp, PTerm, PredFn};

/// Canonical key for a polynomial indeterminate (any non-`+`/`-`/`*` `ITerm`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct AtomKey(String);

/// A monomial is a sorted list of `(atom, exponent)` pairs with `exponent >= 1`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Monomial(Vec<(AtomKey, u32)>);

impl Monomial {
    fn one() -> Self {
        Monomial(Vec::new())
    }

    fn atom(key: AtomKey) -> Self {
        Monomial(vec![(key, 1)])
    }

    fn mul(&self, other: &Monomial) -> Monomial {
        let mut map: BTreeMap<AtomKey, u32> = BTreeMap::new();
        for (k, e) in &self.0 {
            *map.entry(k.clone()).or_insert(0) += *e;
        }
        for (k, e) in &other.0 {
            *map.entry(k.clone()).or_insert(0) += *e;
        }
        Monomial(map.into_iter().filter(|(_, e)| *e > 0).collect())
    }

    fn is_square(&self) -> bool {
        self.0.iter().all(|(_, e)| e % 2 == 0)
    }

    fn degree(&self) -> u32 {
        self.0.iter().map(|(_, e)| *e).sum()
    }
}

/// Multivariate polynomial over `i128` coefficients.
#[derive(Clone, Debug)]
pub(crate) struct Poly {
    /// Non-zero terms: monomial -> coefficient (never 0).
    terms: BTreeMap<Monomial, i128>,
    /// Mapping from canonical atom key back to representative `ITerm`.
    atoms: BTreeMap<AtomKey, ITerm>,
}

const MAX_POLY_MONOMIALS: usize = 256;

impl Poly {
    fn zero() -> Self {
        Poly { terms: BTreeMap::new(), atoms: BTreeMap::new() }
    }

    fn constant(c: i128) -> Self {
        let mut p = Poly::zero();
        if c != 0 {
            p.terms.insert(Monomial::one(), c);
        }
        p
    }

    fn from_atom(t: &ITerm) -> Self {
        let key = AtomKey(format!("{t}"));
        let mut p = Poly::zero();
        p.terms.insert(Monomial::atom(key.clone()), 1);
        p.atoms.insert(key, t.clone());
        p
    }

    fn merge_atoms(&mut self, other: &Poly) {
        for (k, v) in &other.atoms {
            self.atoms.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }

    pub(crate) fn add(&self, other: &Poly) -> Option<Poly> {
        let mut out = self.clone();
        out.merge_atoms(other);
        for (m, c) in &other.terms {
            let entry = out.terms.entry(m.clone()).or_insert(0);
            *entry = entry.checked_add(*c)?;
            if *entry == 0 {
                out.terms.remove(m);
            }
        }
        if out.terms.len() > MAX_POLY_MONOMIALS {
            return None;
        }
        Some(out)
    }

    pub(crate) fn neg(&self) -> Option<Poly> {
        let mut out = Poly { terms: BTreeMap::new(), atoms: self.atoms.clone() };
        for (m, c) in &self.terms {
            out.terms.insert(m.clone(), c.checked_neg()?);
        }
        Some(out)
    }

    pub(crate) fn sub(&self, other: &Poly) -> Option<Poly> {
        self.add(&other.neg()?)
    }

    #[crate::grows_stack]
    pub(crate) fn mul(&self, other: &Poly) -> Option<Poly> {
        let mut out = Poly::zero();
        out.merge_atoms(self);
        out.merge_atoms(other);
        for (m1, c1) in &self.terms {
            for (m2, c2) in &other.terms {
                let m = m1.mul(m2);
                if m.degree() > 8 {
                    return None;
                }
                let prod = c1.checked_mul(*c2)?;
                let entry = out.terms.entry(m.clone()).or_insert(0);
                *entry = entry.checked_add(prod)?;
                if *entry == 0 {
                    out.terms.remove(&m);
                }
                if out.terms.len() > MAX_POLY_MONOMIALS {
                    return None;
                }
            }
        }
        Some(out)
    }

    pub(crate) fn is_zero(&self) -> bool {
        self.terms.is_empty()
    }

    /// Convert an `ITerm` into a canonical multivariate polynomial.
    pub(crate) fn from_iterm(t: &ITerm) -> Option<Poly> {
        let norm = t.normalize();
        Self::from_iterm_inner(&norm)
    }

    #[crate::grows_stack]
    fn from_iterm_inner(t: &ITerm) -> Option<Poly> {
        match t {
            ITerm::Num(s) => {
                let n = s.as_str().parse::<i128>().ok()?;
                Some(Poly::constant(n))
            }
            ITerm::Bin(IdxOp::Add, a, b) => {
                let pa = Self::from_iterm_inner(a)?;
                let pb = Self::from_iterm_inner(b)?;
                pa.add(&pb)
            }
            ITerm::Bin(IdxOp::Sub, a, b) => {
                let pa = Self::from_iterm_inner(a)?;
                let pb = Self::from_iterm_inner(b)?;
                pa.sub(&pb)
            }
            ITerm::Bin(IdxOp::Mul, a, b) => {
                let pa = Self::from_iterm_inner(a)?;
                let pb = Self::from_iterm_inner(b)?;
                pa.mul(&pb)
            }
            _ => Some(Poly::from_atom(t)),
        }
    }

    /// Reconstruct a canonical `ITerm` from this polynomial.
    /// Every monomial `x * y` is emitted in canonical sorted order so
    /// linear solvers (`linear` / `omega`) see identical atoms for `a * b` and `b * a`.
    pub(crate) fn to_iterm(&self) -> ITerm {
        if self.terms.is_empty() {
            return ITerm::num(0);
        }
        let mut acc: Option<ITerm> = None;
        for (mono, &coeff) in &self.terms {
            let term = if mono.0.is_empty() {
                ITerm::num(coeff)
            } else {
                let mut m_term: Option<ITerm> = None;
                for (key, exp) in &mono.0 {
                    let atom = self.atoms.get(key).cloned().unwrap_or_else(|| ITerm::Var(key.0.clone().into()));
                    for _ in 0..*exp {
                        m_term = Some(match m_term {
                            None => atom.clone(),
                            Some(prev) => ITerm::Bin(IdxOp::Mul, Box::new(prev), Box::new(atom.clone())),
                        });
                    }
                }
                let m_term = m_term.unwrap();
                if coeff == 1 {
                    m_term
                } else if coeff == -1 {
                    ITerm::Bin(IdxOp::Sub, Box::new(ITerm::num(0)), Box::new(m_term))
                } else {
                    ITerm::Bin(IdxOp::Mul, Box::new(ITerm::num(coeff)), Box::new(m_term))
                }
            };
            acc = Some(match acc {
                None => term,
                Some(prev) => {
                    if coeff < 0 && !mono.0.is_empty() && coeff != -1 {
                        // Emit `prev - |coeff| * mono` cleanly.
                        let mut m_term: Option<ITerm> = None;
                        for (key, exp) in &mono.0 {
                            let atom = self.atoms.get(key).cloned().unwrap_or_else(|| ITerm::Var(key.0.clone().into()));
                            for _ in 0..*exp {
                                m_term = Some(match m_term {
                                    None => atom.clone(),
                                    Some(p) => ITerm::Bin(IdxOp::Mul, Box::new(p), Box::new(atom.clone())),
                                });
                            }
                        }
                        let pos_term = ITerm::Bin(IdxOp::Mul, Box::new(ITerm::num(-coeff)), Box::new(m_term.unwrap()));
                        ITerm::Bin(IdxOp::Sub, Box::new(prev), Box::new(pos_term))
                    } else if coeff == -1 && !mono.0.is_empty() {
                        let mut m_term: Option<ITerm> = None;
                        for (key, exp) in &mono.0 {
                            let atom = self.atoms.get(key).cloned().unwrap_or_else(|| ITerm::Var(key.0.clone().into()));
                            for _ in 0..*exp {
                                m_term = Some(match m_term {
                                    None => atom.clone(),
                                    Some(p) => ITerm::Bin(IdxOp::Mul, Box::new(p), Box::new(atom.clone())),
                                });
                            }
                        }
                        ITerm::Bin(IdxOp::Sub, Box::new(prev), Box::new(m_term.unwrap()))
                    } else {
                        ITerm::Bin(IdxOp::Add, Box::new(prev), Box::new(term))
                    }
                }
            });
        }
        acc.unwrap_or_else(|| ITerm::num(0))
    }

    /// Check if `self` is trivially a nonnegative combination of squares and
    /// nonnegative (`Nat`) atoms. Returns `Some(strictly_positive)` if proved >= 0.
    fn is_trivially_nonneg(&self, nat_atoms: &[AtomKey]) -> Option<bool> {
        // 1. Direct check: every term has positive coeff and is a square or product of Nat atoms.
        let mut all_ok = true;
        let mut has_pos_const = false;
        for (mono, &coeff) in &self.terms {
            if coeff < 0 {
                all_ok = false;
                break;
            }
            if mono.0.is_empty() {
                if coeff > 0 {
                    has_pos_const = true;
                }
                continue;
            }
            let mono_ok = mono.is_square()
                || mono.0.iter().all(|(k, e)| e % 2 == 0 || nat_atoms.contains(k));
            if !mono_ok {
                all_ok = false;
                break;
            }
        }
        if all_ok {
            return Some(has_pos_const);
        }

        // 2. Recognise perfect squares `(a*x +/- b*y)^2` or sums of such squares:
        //    e.g., `x^2 - 2*x*y + y^2` (AM-GM!), `a^2 + 2*a*b + b^2`, etc.
        let mut rem = self.clone();
        loop {
            // Find any negative cross-term `c * x * y` (degree 2, two distinct atoms).
            let neg_cross = rem.terms.iter().find_map(|(m, &c)| {
                if c < 0 && m.0.len() == 2 && m.0[0].1 == 1 && m.0[1].1 == 1 {
                    Some((m.0[0].0.clone(), m.0[1].0.clone(), c))
                } else {
                    None
                }
            });
            let Some((x, y, c)) = neg_cross else {
                break;
            };
            // Need `-c` to be even (`-c = 2*k`), and `rem` must have `x^2` >= `k` and `y^2` >= `k`
            // (or general `p*x^2 + q*y^2` with `4*p*q >= c^2`).
            let m_xx = Monomial(vec![(x.clone(), 2)]);
            let m_yy = Monomial(vec![(y.clone(), 2)]);
            let cx = rem.terms.get(&m_xx).copied().unwrap_or(0);
            let cy = rem.terms.get(&m_yy).copied().unwrap_or(0);
            if cx <= 0 || cy <= 0 {
                return None;
            }
            // Check 4 * cx * cy >= c * c (Cauchy / discriminant >= 0)!
            let lhs = 4i128.checked_mul(cx)?.checked_mul(cy)?;
            let rhs = c.checked_mul(c)?;
            if lhs < rhs {
                return None;
            }
            // Subtract the square `cx * (x + (c / (2*cx)) * y)^2` when exact,
            // or simply note `cx*x^2 + c*x*y + cy*y^2 >= 0` and remove all three terms!
            rem.terms.remove(&Monomial(vec![(x.clone(), 1), (y.clone(), 1)]));
            rem.terms.remove(&m_xx);
            rem.terms.remove(&m_yy);
        }
        // Re-check remainder!
        let mut has_pos_const2 = false;
        for (mono, &coeff) in &rem.terms {
            if coeff < 0 {
                return None;
            }
            if mono.0.is_empty() {
                if coeff > 0 {
                    has_pos_const2 = true;
                }
                continue;
            }
            let mono_ok = mono.is_square()
                || mono.0.iter().all(|(k, e)| e % 2 == 0 || nat_atoms.contains(k));
            if !mono_ok {
                return None;
            }
        }
        Some(has_pos_const2)
    }
}

/// `ring` tactic: proves polynomial equalities (and conjunctions of them) by
/// canonical multivariate polynomial normalization.
#[crate::grows_stack]
pub(crate) fn ring_proves(goal: &PTerm) -> bool {
    match goal {
        PTerm::Lit(true) => true,
        PTerm::Eq(a, b) | PTerm::Cmp(IdxCmp::Eq, a, b) => {
            match (Poly::from_iterm(a), Poly::from_iterm(b)) {
                (Some(pa), Some(pb)) => pa.sub(&pb).is_some_and(|d| d.is_zero()),
                _ => false,
            }
        }
        PTerm::And(a, b) => ring_proves(a) && ring_proves(b),
        _ => false,
    }
}

/// Normalize every `ITerm` inside a `PTerm` using polynomial expansion (`ring_nf`).
#[crate::grows_stack]
pub(crate) fn ring_normalize_prop(p: &PTerm) -> PTerm {
    let norm_it = |t: &ITerm| -> ITerm {
        Poly::from_iterm(t).map(|poly| poly.to_iterm()).unwrap_or_else(|| t.normalize())
    };
    match p {
        PTerm::Eq(a, b) => {
            let na = norm_it(a);
            let nb = norm_it(b);
            if na.eq(&nb) { PTerm::Lit(true) } else { PTerm::Eq(Box::new(na), Box::new(nb)) }
        }
        PTerm::Cmp(op, a, b) => {
            let na = norm_it(a);
            let nb = norm_it(b);
            if matches!(op, IdxCmp::Eq | IdxCmp::Le | IdxCmp::Ge) && na.eq(&nb) {
                PTerm::Lit(true)
            } else {
                PTerm::Cmp(*op, Box::new(na), Box::new(nb))
            }
        }
        PTerm::Not(q) => PTerm::Not(Box::new(ring_normalize_prop(q))),
        PTerm::And(a, b) => PTerm::And(Box::new(ring_normalize_prop(a)), Box::new(ring_normalize_prop(b))),
        PTerm::Or(a, b) => PTerm::Or(Box::new(ring_normalize_prop(a)), Box::new(ring_normalize_prop(b))),
        PTerm::Implies(a, b) => PTerm::Implies(Box::new(ring_normalize_prop(a)), Box::new(ring_normalize_prop(b))),
        PTerm::Iff(a, b) => PTerm::Iff(Box::new(ring_normalize_prop(a)), Box::new(ring_normalize_prop(b))),
        PTerm::Forall(x, ty, body) => PTerm::Forall(x.clone(), ty.clone(), Box::new(ring_normalize_prop(body))),
        PTerm::Exists(x, ty, body) => PTerm::Exists(x.clone(), ty.clone(), Box::new(ring_normalize_prop(body))),
        PTerm::App(name, args) => PTerm::App(name.clone(), args.iter().map(norm_it).collect()),
        PTerm::Pred(pf, a) => PTerm::Pred(*pf, Box::new(norm_it(a))),
        other => other.clone(),
    }
}

/// Sign classification for `positivity`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Sign {
    Pos(Vec<usize>),
    NonNeg(Vec<usize>),
    NonZero(Vec<usize>),
    Unknown,
}

fn merge_deps(a: &[usize], b: &[usize]) -> Vec<usize> {
    let mut out = a.to_vec();
    for &i in b {
        if !out.contains(&i) {
            out.push(i);
        }
    }
    out
}

#[crate::grows_stack]
fn infer_sign(
    t: &ITerm,
    hyps: &[(Vec<usize>, PTerm)],
    nat_vars: &[String],
    nat_locals: &[LocalId],
) -> Sign {
    let t = t.normalize();
    // 1. Check direct hypothesis match first.
    for (deps, h) in hyps {
        match h {
            PTerm::Cmp(IdxCmp::Gt, a, b) if a.normalize().eq(&t) && b.normalize().eq(&ITerm::num(0)) => {
                return Sign::Pos(deps.clone());
            }
            PTerm::Cmp(IdxCmp::Lt, a, b) if b.normalize().eq(&t) && a.normalize().eq(&ITerm::num(0)) => {
                return Sign::Pos(deps.clone());
            }
            PTerm::Cmp(IdxCmp::Ge, a, b) if a.normalize().eq(&t) && b.normalize().eq(&ITerm::num(0)) => {
                return Sign::NonNeg(deps.clone());
            }
            PTerm::Cmp(IdxCmp::Le, a, b) if b.normalize().eq(&t) && a.normalize().eq(&ITerm::num(0)) => {
                return Sign::NonNeg(deps.clone());
            }
            PTerm::Cmp(IdxCmp::Ne, a, b)
                if (a.normalize().eq(&t) && b.normalize().eq(&ITerm::num(0)))
                    || (b.normalize().eq(&t) && a.normalize().eq(&ITerm::num(0))) =>
            {
                return Sign::NonZero(deps.clone());
            }
            PTerm::Pred(PredFn::NonZero, a) if a.normalize().eq(&t) => {
                return Sign::NonZero(deps.clone());
            }
            _ => {}
        }
    }

    match &t {
        ITerm::Num(s) => match s.as_str().parse::<i128>() {
            Ok(n) if n > 0 => Sign::Pos(Vec::new()),
            Ok(0) => Sign::NonNeg(Vec::new()),
            Ok(_) => Sign::NonZero(Vec::new()),
            Err(_) => Sign::Unknown,
        },
        ITerm::Var(v) if nat_vars.iter().any(|n| n == v.as_str()) => Sign::NonNeg(Vec::new()),
        ITerm::LocalValue(id) if nat_locals.contains(id) => Sign::NonNeg(Vec::new()),
        ITerm::Bin(IdxOp::Add, a, b) => {
            let sa = infer_sign(a, hyps, nat_vars, nat_locals);
            let sb = infer_sign(b, hyps, nat_vars, nat_locals);
            match (sa, sb) {
                (Sign::Pos(da), Sign::Pos(db))
                | (Sign::Pos(da), Sign::NonNeg(db))
                | (Sign::NonNeg(da), Sign::Pos(db)) => Sign::Pos(merge_deps(&da, &db)),
                (Sign::NonNeg(da), Sign::NonNeg(db)) => Sign::NonNeg(merge_deps(&da, &db)),
                _ => Sign::Unknown,
            }
        }
        ITerm::Bin(IdxOp::Mul, a, b) => {
            // Square `a * a` is always `>= 0`!
            if a.normalize().eq(&b.normalize()) {
                return match infer_sign(a, hyps, nat_vars, nat_locals) {
                    Sign::Pos(d) | Sign::NonZero(d) => Sign::Pos(d),
                    _ => Sign::NonNeg(Vec::new()),
                };
            }
            let sa = infer_sign(a, hyps, nat_vars, nat_locals);
            let sb = infer_sign(b, hyps, nat_vars, nat_locals);
            match (sa, sb) {
                (Sign::Pos(da), Sign::Pos(db)) => Sign::Pos(merge_deps(&da, &db)),
                (Sign::Pos(da), Sign::NonNeg(db))
                | (Sign::NonNeg(da), Sign::Pos(db))
                | (Sign::NonNeg(da), Sign::NonNeg(db)) => Sign::NonNeg(merge_deps(&da, &db)),
                (Sign::NonZero(da), Sign::NonZero(db))
                | (Sign::Pos(da), Sign::NonZero(db))
                | (Sign::NonZero(da), Sign::Pos(db)) => Sign::NonZero(merge_deps(&da, &db)),
                _ => Sign::Unknown,
            }
        }
        ITerm::Bin(IdxOp::Sub, a, b) => {
            for (deps, h) in hyps {
                match h {
                    PTerm::Cmp(IdxCmp::Gt, x, y) if x.normalize().eq(&a.normalize()) && y.normalize().eq(&b.normalize()) => {
                        return Sign::Pos(deps.clone());
                    }
                    PTerm::Cmp(IdxCmp::Lt, x, y) if y.normalize().eq(&a.normalize()) && x.normalize().eq(&b.normalize()) => {
                        return Sign::Pos(deps.clone());
                    }
                    PTerm::Cmp(IdxCmp::Ge, x, y) if x.normalize().eq(&a.normalize()) && y.normalize().eq(&b.normalize()) => {
                        return Sign::NonNeg(deps.clone());
                    }
                    PTerm::Cmp(IdxCmp::Le, x, y) if y.normalize().eq(&a.normalize()) && x.normalize().eq(&b.normalize()) => {
                        return Sign::NonNeg(deps.clone());
                    }
                    _ => {}
                }
            }
            Sign::Unknown
        }
        _ => Sign::Unknown,
    }
}

fn nat_atom_keys(nat_vars: &[String], nat_locals: &[LocalId]) -> Vec<AtomKey> {
    let mut out = Vec::new();
    for v in nat_vars {
        out.push(AtomKey(v.clone()));
    }
    for id in nat_locals {
        out.push(AtomKey(format!("{}", ITerm::LocalValue(*id))));
    }
    out
}

/// `positivity` tactic: proves `e >= 0`, `0 <= e`, `e > 0`, `0 < e`, `e /= 0`,
/// `NonZero e`, and polynomial inequalities `a <= b` whose difference `b - a`
/// is a sum of squares / nonnegative terms.
#[crate::grows_stack]
pub(crate) fn positivity_proves(
    hyps: &[(Vec<usize>, PTerm)],
    goal: &PTerm,
    nat_vars: &[String],
    nat_locals: &[LocalId],
) -> Option<Vec<usize>> {
    let nat_keys = nat_atom_keys(nat_vars, nat_locals);
    match goal {
        PTerm::And(a, b) => {
            let da = positivity_proves(hyps, a, nat_vars, nat_locals)?;
            let db = positivity_proves(hyps, b, nat_vars, nat_locals)?;
            Some(merge_deps(&da, &db))
        }
        PTerm::Pred(PredFn::NonZero, e) => match infer_sign(e, hyps, nat_vars, nat_locals) {
            Sign::Pos(d) | Sign::NonZero(d) => Some(d),
            _ => None,
        },
        PTerm::Cmp(IdxCmp::Ne, a, b) => {
            if b.normalize().eq(&ITerm::num(0)) {
                match infer_sign(a, hyps, nat_vars, nat_locals) {
                    Sign::Pos(d) | Sign::NonZero(d) => return Some(d),
                    _ => {}
                }
            }
            if a.normalize().eq(&ITerm::num(0)) {
                match infer_sign(b, hyps, nat_vars, nat_locals) {
                    Sign::Pos(d) | Sign::NonZero(d) => return Some(d),
                    _ => {}
                }
            }
            None
        }
        PTerm::Cmp(op @ (IdxCmp::Ge | IdxCmp::Le | IdxCmp::Gt | IdxCmp::Lt), a, b) => {
            let (hi, lo, strict) = match op {
                IdxCmp::Ge => (a, b, false),
                IdxCmp::Le => (b, a, false),
                IdxCmp::Gt => (a, b, true),
                IdxCmp::Lt => (b, a, true),
                _ => unreachable!(),
            };
            // Direct sign check when `lo == 0`:
            if lo.normalize().eq(&ITerm::num(0)) {
                match infer_sign(hi, hyps, nat_vars, nat_locals) {
                    Sign::Pos(d) => return Some(d),
                    Sign::NonNeg(d) if !strict => return Some(d),
                    _ => {}
                }
            }
            // Polynomial difference `hi - lo`:
            if let (Some(phi), Some(plo)) = (Poly::from_iterm(hi), Poly::from_iterm(lo)) {
                if let Some(diff) = phi.sub(&plo) {
                    if let Some(is_strictly_pos) = diff.is_trivially_nonneg(&nat_keys) {
                        if !strict || is_strictly_pos {
                            return Some(Vec::new());
                        }
                    }
                    // Also check structural sign on the canonicalized difference:
                    let diff_it = diff.to_iterm();
                    match infer_sign(&diff_it, hyps, nat_vars, nat_locals) {
                        Sign::Pos(d) => return Some(d),
                        Sign::NonNeg(d) if !strict => return Some(d),
                        _ => {}
                    }
                }
            }
            None
        }
        _ => None,
    }
}

/// Collect distinct atomic subterms from a `PTerm` for `nlinarith` square generation.
#[crate::grows_stack]
fn collect_poly_atoms(p: &PTerm, out: &mut Vec<ITerm>) {
    #[crate::grows_stack]
    fn visit_it(t: &ITerm, out: &mut Vec<ITerm>) {
        match t {
            ITerm::Bin(IdxOp::Add | IdxOp::Sub | IdxOp::Mul, a, b) => {
                visit_it(a, out);
                visit_it(b, out);
            }
            ITerm::Num(_) => {}
            other => {
                if !out.iter().any(|x| x.eq(other)) && out.len() < 12 {
                    out.push(other.clone());
                }
            }
        }
    }
    match p {
        PTerm::Cmp(_, a, b) | PTerm::Eq(a, b) => {
            visit_it(a, out);
            visit_it(b, out);
        }
        PTerm::Not(q) => collect_poly_atoms(q, out),
        PTerm::And(a, b) | PTerm::Or(a, b) | PTerm::Implies(a, b) | PTerm::Iff(a, b) => {
            collect_poly_atoms(a, out);
            collect_poly_atoms(b, out);
        }
        _ => {}
    }
}

/// Build an augmented, ring-normalized `(hyps, goal)` pair for `nlinarith`:
/// - Ring-normalizes all hypotheses and the goal so products share canonical monomial atoms.
/// - Adds `e1 * e2 >= 0` for all pairs of nonnegative expressions from `hyps` and `Nat` vars.
/// - Adds `a * a >= 0` and `(a - b) * (a - b) >= 0` for all polynomial atoms `a, b`.
pub(crate) fn nlinarith_augment(
    hyps: &[(Vec<usize>, PTerm)],
    goal: &PTerm,
    nat_vars: &[String],
    nat_locals: &[LocalId],
) -> (Vec<(Vec<usize>, PTerm)>, PTerm) {
    let mut out_hyps: Vec<(Vec<usize>, PTerm)> = hyps
        .iter()
        .map(|(deps, h)| (deps.clone(), ring_normalize_prop(h)))
        .collect();
    let out_goal = ring_normalize_prop(goal);

    // Collect nonnegative polynomial expressions `(Poly, deps)`.
    let mut nonnegs: Vec<(Poly, Vec<usize>)> = Vec::new();
    for (deps, h) in hyps {
        match h {
            PTerm::Cmp(IdxCmp::Ge, a, b) | PTerm::Cmp(IdxCmp::Gt, a, b) => {
                if let (Some(pa), Some(pb)) = (Poly::from_iterm(a), Poly::from_iterm(b)) {
                    if let Some(d) = pa.sub(&pb) {
                        if !d.is_zero() && nonnegs.len() < 16 {
                            nonnegs.push((d, deps.clone()));
                        }
                    }
                }
            }
            PTerm::Cmp(IdxCmp::Le, a, b) | PTerm::Cmp(IdxCmp::Lt, a, b) => {
                if let (Some(pa), Some(pb)) = (Poly::from_iterm(a), Poly::from_iterm(b)) {
                    if let Some(d) = pb.sub(&pa) {
                        if !d.is_zero() && nonnegs.len() < 16 {
                            nonnegs.push((d, deps.clone()));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    for v in nat_vars {
        if nonnegs.len() < 16 {
            nonnegs.push((Poly::from_atom(&ITerm::Var(v.clone().into())), Vec::new()));
        }
    }
    for id in nat_locals {
        if nonnegs.len() < 16 {
            nonnegs.push((Poly::from_atom(&ITerm::LocalValue(*id)), Vec::new()));
        }
    }

    // 1. Products `e1 * e2 >= 0` of nonnegative expressions.
    for i in 0..nonnegs.len() {
        for j in i..nonnegs.len() {
            if let Some(prod) = nonnegs[i].0.mul(&nonnegs[j].0) {
                if !prod.is_zero() {
                    let deps = merge_deps(&nonnegs[i].1, &nonnegs[j].1);
                    out_hyps.push((deps, PTerm::Cmp(IdxCmp::Ge, Box::new(prod.to_iterm()), Box::new(ITerm::num(0)))));
                }
            }
        }
    }

    // 2. Squares `a^2 >= 0` and `(a - b)^2 >= 0` for atoms appearing in the goal/hyps.
    let mut atoms = Vec::new();
    collect_poly_atoms(goal, &mut atoms);
    for (_, h) in hyps {
        collect_poly_atoms(h, &mut atoms);
    }
    for i in 0..atoms.len() {
        let pa = Poly::from_atom(&atoms[i]);
        if let Some(sq) = pa.mul(&pa) {
            out_hyps.push((Vec::new(), PTerm::Cmp(IdxCmp::Ge, Box::new(sq.to_iterm()), Box::new(ITerm::num(0)))));
        }
        for j in (i + 1)..atoms.len() {
            let pb = Poly::from_atom(&atoms[j]);
            if let Some(diff) = pa.sub(&pb) {
                if let Some(sq) = diff.mul(&diff) {
                    out_hyps.push((Vec::new(), PTerm::Cmp(IdxCmp::Ge, Box::new(sq.to_iterm()), Box::new(ITerm::num(0)))));
                }
            }
            if let Some(sum) = pa.add(&pb) {
                if let Some(sq) = sum.mul(&sum) {
                    out_hyps.push((Vec::new(), PTerm::Cmp(IdxCmp::Ge, Box::new(sq.to_iterm()), Box::new(ITerm::num(0)))));
                }
            }
        }
    }

    (out_hyps, out_goal)
}

/// `norm_num`: exact evaluation of ground arithmetic, comparisons, and boolean connectives.
#[crate::grows_stack]
pub(crate) fn norm_num_eval(p: &PTerm) -> PTerm {
    #[crate::grows_stack]
    fn eval_it(t: &ITerm) -> Option<i128> {
        match t.normalize() {
            ITerm::Num(s) => s.as_str().parse::<i128>().ok(),
            ITerm::Bin(IdxOp::Add, a, b) => eval_it(&a)?.checked_add(eval_it(&b)?),
            ITerm::Bin(IdxOp::Sub, a, b) => eval_it(&a)?.checked_sub(eval_it(&b)?),
            ITerm::Bin(IdxOp::Mul, a, b) => eval_it(&a)?.checked_mul(eval_it(&b)?),
            _ => None,
        }
    }
    match p {
        PTerm::Lit(b) => PTerm::Lit(*b),
        PTerm::Eq(a, b) => match (eval_it(a), eval_it(b)) {
            (Some(x), Some(y)) => PTerm::Lit(x == y),
            _ => {
                let na = a.normalize();
                let nb = b.normalize();
                if na.eq(&nb) { PTerm::Lit(true) } else { PTerm::Eq(Box::new(na), Box::new(nb)) }
            }
        },
        PTerm::Cmp(op, a, b) => match (eval_it(a), eval_it(b)) {
            (Some(x), Some(y)) => PTerm::Lit(match op {
                IdxCmp::Eq => x == y,
                IdxCmp::Ne => x != y,
                IdxCmp::Lt => x < y,
                IdxCmp::Le => x <= y,
                IdxCmp::Gt => x > y,
                IdxCmp::Ge => x >= y,
            }),
            _ => PTerm::Cmp(*op, Box::new(a.normalize()), Box::new(b.normalize())),
        },
        PTerm::Pred(PredFn::NonZero, a) => match eval_it(a) {
            Some(x) => PTerm::Lit(x != 0),
            None => p.clone(),
        },
        PTerm::Not(q) => match norm_num_eval(q) {
            PTerm::Lit(b) => PTerm::Lit(!b),
            other => PTerm::Not(Box::new(other)),
        },
        PTerm::And(a, b) => match (norm_num_eval(a), norm_num_eval(b)) {
            (PTerm::Lit(false), _) | (_, PTerm::Lit(false)) => PTerm::Lit(false),
            (PTerm::Lit(true), x) | (x, PTerm::Lit(true)) => x,
            (x, y) => PTerm::And(Box::new(x), Box::new(y)),
        },
        PTerm::Or(a, b) => match (norm_num_eval(a), norm_num_eval(b)) {
            (PTerm::Lit(true), _) | (_, PTerm::Lit(true)) => PTerm::Lit(true),
            (PTerm::Lit(false), x) | (x, PTerm::Lit(false)) => x,
            (x, y) => PTerm::Or(Box::new(x), Box::new(y)),
        },
        PTerm::Implies(a, b) => match (norm_num_eval(a), norm_num_eval(b)) {
            (PTerm::Lit(false), _) | (_, PTerm::Lit(true)) => PTerm::Lit(true),
            (PTerm::Lit(true), x) => x,
            (x, PTerm::Lit(false)) => PTerm::Not(Box::new(x)),
            (x, y) => PTerm::Implies(Box::new(x), Box::new(y)),
        },
        PTerm::Iff(a, b) => match (norm_num_eval(a), norm_num_eval(b)) {
            (PTerm::Lit(x), PTerm::Lit(y)) => PTerm::Lit(x == y),
            (PTerm::Lit(true), x) | (x, PTerm::Lit(true)) => x,
            (PTerm::Lit(false), x) | (x, PTerm::Lit(false)) => PTerm::Not(Box::new(x)),
            (x, y) => PTerm::Iff(Box::new(x), Box::new(y)),
        },
        other => other.clone(),
    }
}

/// Result of bounded small-domain counterexample search over an arithmetic/logic goal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FalsifyOutcome {
    /// Found a concrete assignment satisfying all evaluable hypotheses and falsifying the goal.
    Counterexample(String),
    /// Evaluated `samples` satisfying assignments and none falsified the goal.
    NoCounterexample { samples: usize },
    /// Goal cannot be evaluated over a small integer grid (uninterpreted functions, quantifiers, >4 vars, or no satisfying samples).
    Unsupported,
}

#[crate::grows_stack]
fn collect_eval_vars_iterm(t: &ITerm, out: &mut Vec<String>) -> bool {
    match t.normalize() {
        ITerm::Num(_) => true,
        ITerm::Var(v) => {
            let s = v.as_str().to_string();
            if !out.contains(&s) {
                out.push(s);
            }
            out.len() <= 4
        }
        ITerm::Bin(IdxOp::Add | IdxOp::Sub | IdxOp::Mul, a, b) => {
            collect_eval_vars_iterm(&a, out) && collect_eval_vars_iterm(&b, out)
        }
        _ => false,
    }
}

#[crate::grows_stack]
fn collect_eval_vars_prop(p: &PTerm, out: &mut Vec<String>) -> bool {
    match p {
        PTerm::Lit(_) => true,
        PTerm::Eq(a, b) | PTerm::Cmp(_, a, b) => {
            collect_eval_vars_iterm(a, out) && collect_eval_vars_iterm(b, out)
        }
        PTerm::Pred(PredFn::NonZero, a) => collect_eval_vars_iterm(a, out),
        PTerm::Not(q) => collect_eval_vars_prop(q, out),
        PTerm::And(a, b) | PTerm::Or(a, b) | PTerm::Implies(a, b) | PTerm::Iff(a, b) => {
            collect_eval_vars_prop(a, out) && collect_eval_vars_prop(b, out)
        }
        _ => false,
    }
}

#[crate::grows_stack]
fn eval_iterm_env(t: &ITerm, env: &[(String, i128)]) -> Option<i128> {
    match t.normalize() {
        ITerm::Num(s) => s.as_str().parse::<i128>().ok(),
        ITerm::Var(v) => env.iter().find(|(k, _)| k == v.as_str()).map(|(_, val)| *val),
        ITerm::Bin(IdxOp::Add, a, b) => eval_iterm_env(&a, env)?.checked_add(eval_iterm_env(&b, env)?),
        ITerm::Bin(IdxOp::Sub, a, b) => eval_iterm_env(&a, env)?.checked_sub(eval_iterm_env(&b, env)?),
        ITerm::Bin(IdxOp::Mul, a, b) => eval_iterm_env(&a, env)?.checked_mul(eval_iterm_env(&b, env)?),
        _ => None,
    }
}

#[crate::grows_stack]
fn eval_prop_env(p: &PTerm, env: &[(String, i128)]) -> Option<bool> {
    match p {
        PTerm::Lit(b) => Some(*b),
        PTerm::Eq(a, b) => Some(eval_iterm_env(a, env)? == eval_iterm_env(b, env)?),
        PTerm::Cmp(op, a, b) => {
            let x = eval_iterm_env(a, env)?;
            let y = eval_iterm_env(b, env)?;
            Some(match op {
                IdxCmp::Eq => x == y,
                IdxCmp::Ne => x != y,
                IdxCmp::Lt => x < y,
                IdxCmp::Le => x <= y,
                IdxCmp::Gt => x > y,
                IdxCmp::Ge => x >= y,
            })
        }
        PTerm::Pred(PredFn::NonZero, a) => Some(eval_iterm_env(a, env)? != 0),
        PTerm::Not(q) => Some(!eval_prop_env(q, env)?),
        PTerm::And(a, b) => Some(eval_prop_env(a, env)? && eval_prop_env(b, env)?),
        PTerm::Or(a, b) => Some(eval_prop_env(a, env)? || eval_prop_env(b, env)?),
        PTerm::Implies(a, b) => Some(!eval_prop_env(a, env)? || eval_prop_env(b, env)?),
        PTerm::Iff(a, b) => Some(eval_prop_env(a, env)? == eval_prop_env(b, env)?),
        _ => None,
    }
}

/// Fast bounded small-domain counterexample search for arithmetic/logic goals.
/// `wider` uses a slightly larger grid (for `by fuzz` / `by bounded`).
pub(crate) fn falsify_prop(
    hyps: &[PTerm],
    goal: &PTerm,
    nat_vars: &[String],
    wider: bool,
) -> FalsifyOutcome {
    let mut vars: Vec<String> = Vec::new();
    if !collect_eval_vars_prop(goal, &mut vars) {
        return FalsifyOutcome::Unsupported;
    }
    // Keep only hypotheses that evaluate over the goal's variables (or add up to 4 total).
    let mut eval_hyps: Vec<&PTerm> = Vec::new();
    for h in hyps {
        let mut trial = vars.clone();
        if collect_eval_vars_prop(h, &mut trial) {
            vars = trial;
            eval_hyps.push(h);
        }
    }
    let nat_dom: &[i128] = if wider { &[0, 1, 2, 3, 4, 5] } else { &[0, 1, 2, 3] };
    let int_dom: &[i128] = if wider { &[0, 1, -1, 2, -2, 3, -3] } else { &[0, 1, -1, 2, -2] };
    let domains: Vec<&[i128]> = vars
        .iter()
        .map(|v| if nat_vars.iter().any(|n| n == v) { nat_dom } else { int_dom })
        .collect();

    let max_points: usize = if wider { 1296 } else { 625 };
    let mut env: Vec<(String, i128)> = vars.iter().map(|v| (v.clone(), 0)).collect();
    let mut samples: usize = 0;
    let mut visited: usize = 0;

    #[crate::grows_stack]
    fn search(
        idx: usize,
        domains: &[&[i128]],
        env: &mut [(String, i128)],
        hyps: &[&PTerm],
        goal: &PTerm,
        samples: &mut usize,
        visited: &mut usize,
        max_points: usize,
    ) -> Option<String> {
        if *visited >= max_points {
            return None;
        }
        if idx == domains.len() {
            *visited += 1;
            for h in hyps {
                if eval_prop_env(h, env) != Some(true) {
                    return None;
                }
            }
            if let Some(holds) = eval_prop_env(goal, env) {
                *samples += 1;
                if !holds {
                    if env.is_empty() {
                        return Some("ground formula evaluates to false".to_string());
                    }
                    let assign = env
                        .iter()
                        .map(|(k, v)| format!("{k} = {v}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Some(assign);
                }
            }
            return None;
        }
        for &val in domains[idx] {
            env[idx].1 = val;
            if let Some(cex) = search(idx + 1, domains, env, hyps, goal, samples, visited, max_points) {
                return Some(cex);
            }
            if *visited >= max_points {
                break;
            }
        }
        None
    }

    if let Some(cex) = search(0, &domains, &mut env, &eval_hyps, goal, &mut samples, &mut visited, max_points) {
        return FalsifyOutcome::Counterexample(cex);
    }
    if samples > 0 {
        FalsifyOutcome::NoCounterexample { samples }
    } else {
        FalsifyOutcome::Unsupported
    }
}

pub(crate) fn falsify_diagnostic_suffix(
    hyps: &[PTerm],
    goal: &PTerm,
    nat_vars: &[String],
) -> String {
    match falsify_prop(hyps, goal, nat_vars, false) {
        FalsifyOutcome::Counterexample(assign) => {
            format!("; counterexample: {assign} falsifies the goal")
        }
        FalsifyOutcome::NoCounterexample { samples } => {
            format!(
                "; no small counterexample found in {samples} samples (consider `by ring`, `by nlinarith`, `by positivity`, or `by simp`)"
            )
        }
        FalsifyOutcome::Unsupported => String::new(),
    }
}
