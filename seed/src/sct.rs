//! Size-Change Termination (SCT) analysis for pure total/logical functions.
//!
//! Implements the size-change termination principle of:
//! - Chin Soon Lee, Neil D. Jones, and Amir M. Ben-Amram, *"The Size-Change
//!   Principle for Program Termination"* (POPL 2001)
//! - Andreas Abel and Thorsten Altenkirch, *"A predicative analysis of
//!   structural recursion"* (JFP 2002, **foetus**)
//!
//! Given a strongly connected component (SCC) of functions and a set of call-site
//! size-change graphs `G : caller(p_0..p_{m-1}) -> callee(a_0..a_{n-1})` whose
//! entries record structural subterm relations (`Lt` = strict subcomponent `↓`,
//! `Le` = equal or subcomponent `≤`, `None` = unknown), we compute the closure
//! under graph composition `(G1 ; G2)` and verify that **every** idempotent
//! self-edge graph `G : f -> f` (`G ; G == G`) contains at least one strictly
//! decreasing diagonal entry `G[i][i] == Lt`.
//!
//! Unlike single-column structural descent, SCT automatically verifies:
//! - Lexicographic descent across multiple parameters (e.g. Ackermann, `merge`,
//!   `zipWith`, list equality),
//! - Resetting or reconstructing non-decreasing arguments when an earlier
//!   lexicographic parameter strictly decreases,
//! - Permuted / swapped arguments across recursive calls,
//! - Mutually recursive SCCs with distributed structural descent (e.g. `even`/`odd`).

use std::collections::{HashSet, VecDeque};

/// Maximum parameter arity tracked in a size-change matrix before failing closed.
pub const MAX_SCT_ARITY: usize = 32;

/// Maximum number of distinct graphs explored in the transitive closure before
/// failing closed so pathological inputs cannot stall the compiler.
pub const MAX_SCT_GRAPHS: usize = 512;

/// Structural size relation between a caller parameter and a callee argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
#[derive(crate::Snap)]
pub enum SizeRel {
    /// No known structural bound (e.g., constant, fresh constructor, or compound call).
    None = 0,
    /// Structurally less than or equal (`≤`: parameter alias, pattern reconstruction, or subterm).
    Le = 1,
    /// Strictly smaller structural subcomponent (`↓`: destructured constructor field).
    Lt = 2,
}

impl SizeRel {
    /// Strongest structural relation when two derivations reach the same edge.
    #[inline]
    pub fn join(self, other: Self) -> Self {
        if (self as u8) >= (other as u8) { self } else { other }
    }

    /// Sequential composition along a call chain `p -> q -> r`.
    #[inline]
    pub fn compose(self, other: Self) -> Self {
        match (self, other) {
            (SizeRel::None, _) | (_, SizeRel::None) => SizeRel::None,
            (SizeRel::Lt, _) | (_, SizeRel::Lt) => SizeRel::Lt,
            (SizeRel::Le, SizeRel::Le) => SizeRel::Le,
        }
    }
}

/// Directed size-change graph from `caller` (arity `src_arity`) to `callee`
/// (arity `dst_arity`), stored as a row-major `src_arity * dst_arity` matrix.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SizeGraph {
    pub caller: usize,
    pub callee: usize,
    pub src_arity: usize,
    pub dst_arity: usize,
    pub edges: Vec<SizeRel>,
}

impl SizeGraph {
    /// Create an empty size-change graph with all entries set to `SizeRel::None`.
    pub fn new(caller: usize, callee: usize, src_arity: usize, dst_arity: usize) -> Self {
        Self {
            caller,
            callee,
            src_arity,
            dst_arity,
            edges: vec![SizeRel::None; src_arity.saturating_mul(dst_arity)],
        }
    }

    /// Read edge `(src_col, dst_col)`.
    #[inline]
    pub fn get(&self, src_col: usize, dst_col: usize) -> SizeRel {
        if src_col < self.src_arity && dst_col < self.dst_arity {
            self.edges[src_col * self.dst_arity + dst_col]
        } else {
            SizeRel::None
        }
    }

    /// Strengthen edge `(src_col, dst_col)` with `rel`.
    #[inline]
    pub fn add_edge(&mut self, src_col: usize, dst_col: usize, rel: SizeRel) {
        if src_col < self.src_arity && dst_col < self.dst_arity {
            let idx = src_col * self.dst_arity + dst_col;
            self.edges[idx] = self.edges[idx].join(rel);
        }
    }

    /// Compose `self : A -> B` with `next : B -> C` to yield `A -> C`.
    #[crate::grows_stack]
    pub fn compose(&self, next: &SizeGraph) -> Option<SizeGraph> {
        if self.callee != next.caller || self.dst_arity != next.src_arity {
            return None;
        }
        let m = self.src_arity;
        let k = self.dst_arity;
        let n = next.dst_arity;
        let mut out = SizeGraph::new(self.caller, next.callee, m, n);
        for i in 0..m {
            let row_a = &self.edges[i * k..(i + 1) * k];
            for r in 0..k {
                let a = row_a[r];
                if a == SizeRel::None {
                    continue;
                }
                let row_b = &next.edges[r * n..(r + 1) * n];
                let row_out = &mut out.edges[i * n..(i + 1) * n];
                for j in 0..n {
                    let c = a.compose(row_b[j]);
                    if c != SizeRel::None {
                        row_out[j] = row_out[j].join(c);
                    }
                }
            }
        }
        Some(out)
    }

    /// True when `self` is a self-loop (`caller == callee`) satisfying `G ; G == G`.
    pub fn is_idempotent(&self) -> bool {
        if self.caller != self.callee || self.src_arity != self.dst_arity {
            return false;
        }
        match self.compose(self) {
            Some(sq) => sq.edges == self.edges,
            None => false,
        }
    }

    /// True when at least one parameter `i` strictly descends onto itself (`G[i][i] == Lt`).
    pub fn has_strict_diagonal(&self) -> bool {
        if self.caller != self.callee || self.src_arity != self.dst_arity {
            return false;
        }
        (0..self.src_arity).any(|i| self.get(i, i) == SizeRel::Lt)
    }
}

/// Reason why size-change termination could not certify an SCC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SctFailure {
    /// An idempotent self-loop graph `G = G ; G` on `fn_index` lacks a strict diagonal `↓`.
    NonTerminating { fn_index: usize, graph: SizeGraph },
    /// A function exceeded `MAX_SCT_ARITY`.
    ArityLimit,
    /// Closure exploration exceeded `MAX_SCT_GRAPHS`.
    ClosureLimit,
}

impl SctFailure {
    /// Format a concrete counterexample witness for compiler diagnostics.
    pub fn describe(&self, fn_names: &[&str]) -> String {
        match self {
            SctFailure::NonTerminating { fn_index, graph } => {
                let name = fn_names.get(*fn_index).copied().unwrap_or("function");
                let mut mappings = Vec::new();
                for i in 0..graph.src_arity {
                    let mut targets = Vec::new();
                    for j in 0..graph.dst_arity {
                        match graph.get(i, j) {
                            SizeRel::Lt => targets.push(format!("param#{j} (<)")),
                            SizeRel::Le => targets.push(format!("param#{j} (<=)")),
                            SizeRel::None => {}
                        }
                    }
                    if targets.is_empty() {
                        mappings.push(format!("param#{i} -> unbounded"));
                    } else {
                        mappings.push(format!("param#{i} -> {}", targets.join("/")));
                    }
                }
                if mappings.is_empty() {
                    format!(
                        "idempotent call cycle on `{name}` has no parameters to decrease"
                    )
                } else {
                    format!(
                        "idempotent call cycle on `{name}` has no strictly decreasing parameter ({})",
                        mappings.join(", ")
                    )
                }
            }
            SctFailure::ArityLimit => {
                format!("function arity exceeds size-change termination limit ({MAX_SCT_ARITY} parameters)")
            }
            SctFailure::ClosureLimit => {
                format!("size-change graph closure exceeded {MAX_SCT_GRAPHS} graphs")
            }
        }
    }
}

/// Verify Lee-Jones-Ben-Amram size-change termination over a collection of call
/// graphs whose callers and callees are indexed in `0..num_fns`.
///
/// Soundness invariant: if every call path between functions in the component
/// is represented in `calls`, and this function returns `Ok(())`, then no
/// infinite call sequence exists in the component.
pub fn verify_sct(arities: &[usize], calls: &[SizeGraph]) -> Result<(), SctFailure> {
    if calls.is_empty() {
        return Ok(());
    }
    if arities.iter().any(|&a| a > MAX_SCT_ARITY) {
        return Err(SctFailure::ArityLimit);
    }
    let num_fns = arities.len();
    let mut seen: HashSet<SizeGraph> = HashSet::with_capacity(calls.len().saturating_mul(2));
    let mut queue: VecDeque<SizeGraph> = VecDeque::with_capacity(calls.len());
    let mut by_caller: Vec<Vec<SizeGraph>> = vec![Vec::new(); num_fns];
    let mut by_callee: Vec<Vec<SizeGraph>> = vec![Vec::new(); num_fns];

    for g in calls {
        if g.caller >= num_fns || g.callee >= num_fns {
            return Err(SctFailure::NonTerminating { fn_index: 0, graph: g.clone() });
        }
        if g.src_arity != arities[g.caller] || g.dst_arity != arities[g.callee] {
            return Err(SctFailure::NonTerminating { fn_index: g.caller, graph: g.clone() });
        }
        if g.is_idempotent() && !g.has_strict_diagonal() {
            return Err(SctFailure::NonTerminating { fn_index: g.caller, graph: g.clone() });
        }
        if seen.insert(g.clone()) {
            if seen.len() > MAX_SCT_GRAPHS {
                return Err(SctFailure::ClosureLimit);
            }
            by_caller[g.caller].push(g.clone());
            by_callee[g.callee].push(g.clone());
            queue.push_back(g.clone());
        }
    }

    while let Some(g) = queue.pop_front() {
        // Forward compositions: g ; next
        let nexts = by_caller[g.callee].clone();
        for next in &nexts {
            if let Some(comp) = g.compose(next) {
                if comp.is_idempotent() && !comp.has_strict_diagonal() {
                    return Err(SctFailure::NonTerminating { fn_index: comp.caller, graph: comp });
                }
                if seen.insert(comp.clone()) {
                    if seen.len() > MAX_SCT_GRAPHS {
                        return Err(SctFailure::ClosureLimit);
                    }
                    by_caller[comp.caller].push(comp.clone());
                    by_callee[comp.callee].push(comp.clone());
                    queue.push_back(comp);
                }
            }
        }
        // Backward compositions: prev ; g
        let prevs = by_callee[g.caller].clone();
        for prev in &prevs {
            if let Some(comp) = prev.compose(&g) {
                if comp.is_idempotent() && !comp.has_strict_diagonal() {
                    return Err(SctFailure::NonTerminating { fn_index: comp.caller, graph: comp });
                }
                if seen.insert(comp.clone()) {
                    if seen.len() > MAX_SCT_GRAPHS {
                        return Err(SctFailure::ClosureLimit);
                    }
                    by_caller[comp.caller].push(comp.clone());
                    by_callee[comp.callee].push(comp.clone());
                    queue.push_back(comp);
                }
            }
        }
    }

    Ok(())
}

/// Convenience wrapper for single-function self-recursion SCT.
pub fn verify_single_fn(arity: usize, calls: &[SizeGraph]) -> Result<(), SctFailure> {
    verify_sct(&[arity], calls)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(caller: usize, callee: usize, src_arity: usize, dst_arity: usize, edges: &[(usize, usize, SizeRel)]) -> SizeGraph {
        let mut g = SizeGraph::new(caller, callee, src_arity, dst_arity);
        for &(s, d, r) in edges {
            g.add_edge(s, d, r);
        }
        g
    }

    #[test]
    fn ackermann_passes_sct() {
        // ack (S m) Z = ack m (S Z)              => {0 -> 0 Lt}
        // ack (S m) (S n) = ack m (ack (S m) n)  => {0 -> 0 Lt} and {0 -> 0 Le, 1 -> 1 Lt}
        let g1 = graph(0, 0, 2, 2, &[(0, 0, SizeRel::Lt)]);
        let g2 = graph(0, 0, 2, 2, &[(0, 0, SizeRel::Le), (1, 1, SizeRel::Lt)]);
        assert_eq!(verify_single_fn(2, &[g1, g2]), Ok(()));
    }

    #[test]
    fn lexicographic_merge_passes_sct() {
        // merge (x:xs) (y:ys) -> merge xs (y:ys)  {0->0 Lt, 1->1 Le}
        //                     -> merge (x:xs) ys  {0->0 Le, 1->1 Lt}
        let g1 = graph(0, 0, 2, 2, &[(0, 0, SizeRel::Lt), (1, 1, SizeRel::Le)]);
        let g2 = graph(0, 0, 2, 2, &[(0, 0, SizeRel::Le), (1, 1, SizeRel::Lt)]);
        assert_eq!(verify_single_fn(2, &[g1, g2]), Ok(()));
    }

    #[test]
    fn swapped_arguments_with_strict_descent_pass_sct() {
        // f (S x) y = f y x   => {0 -> 1 Lt, 1 -> 0 Le}
        // Composing once: {0 -> 0 Lt, 1 -> 1 Lt}!
        let g = graph(0, 0, 2, 2, &[(0, 1, SizeRel::Lt), (1, 0, SizeRel::Le)]);
        assert_eq!(verify_single_fn(2, &[g]), Ok(()));
    }

    #[test]
    fn swapped_arguments_without_strict_descent_fail_sct() {
        // f x y = f y x => {0 -> 1 Le, 1 -> 0 Le}; G^2 = {0 -> 0 Le, 1 -> 1 Le} (idempotent, no Lt!)
        let g = graph(0, 0, 2, 2, &[(0, 1, SizeRel::Le), (1, 0, SizeRel::Le)]);
        let err = verify_single_fn(2, &[g]).unwrap_err();
        match &err {
            SctFailure::NonTerminating { fn_index: 0, graph } => {
                assert_eq!(graph.get(0, 0), SizeRel::Le);
                assert_eq!(graph.get(1, 1), SizeRel::Le);
            }
            other => panic!("unexpected failure: {other:?}"),
        }
        let msg = err.describe(&["spin"]);
        assert!(msg.contains("idempotent call cycle on `spin`"), "{msg}");
        assert!(msg.contains("param#0 -> param#0 (<=)"), "{msg}");
    }

    #[test]
    fn non_decreasing_branch_fails_sct() {
        // size (S u) = size u + size t => {0 -> 0 Lt} and {0 -> 0 Le}
        let g1 = graph(0, 0, 1, 1, &[(0, 0, SizeRel::Lt)]);
        let g2 = graph(0, 0, 1, 1, &[(0, 0, SizeRel::Le)]);
        assert!(matches!(
            verify_single_fn(1, &[g1, g2]),
            Err(SctFailure::NonTerminating { fn_index: 0, .. })
        ));
    }

    #[test]
    fn mutual_even_odd_passes_sct() {
        // 0=even, 1=odd:
        // even (S n) = odd n   => 0 -> 1: {0 -> 0 Lt}
        // odd  (S n) = even n  => 1 -> 0: {0 -> 0 Lt}
        let g_eo = graph(0, 1, 1, 1, &[(0, 0, SizeRel::Lt)]);
        let g_oe = graph(1, 0, 1, 1, &[(0, 0, SizeRel::Lt)]);
        assert_eq!(verify_sct(&[1, 1], &[g_eo, g_oe]), Ok(()));
    }

    #[test]
    fn mutual_non_decreasing_cycle_fails_sct() {
        // a = b; b = a (0-arity)
        let g_ab = graph(0, 1, 0, 0, &[]);
        let g_ba = graph(1, 0, 0, 0, &[]);
        assert!(verify_sct(&[0, 0], &[g_ab, g_ba]).is_err());

        // first x = second x; second x = first x (1-arity Le)
        let f_ab = graph(0, 1, 1, 1, &[(0, 0, SizeRel::Le)]);
        let f_ba = graph(1, 0, 1, 1, &[(0, 0, SizeRel::Le)]);
        assert!(verify_sct(&[1, 1], &[f_ab, f_ba]).is_err());
    }

    #[test]
    fn three_function_cycle_with_one_strict_step_passes_sct() {
        // f(x, y) -> g(y, x) [Le, Le]; g(a, b) -> h(a, b) [Lt on 0, Le on 1]; h(u, v) -> f(v, u) [Le, Le]
        // Cycle f -> g -> h -> f maps 0 -> 1 -> 1 (Le) and 1 -> 0 -> 0 (Lt -> 1?)
        // Wait: 0 ->(g) 1 ->(h) 1 ->(f) 0 (Le), and 1 ->(g) 0 ->(h) 0 (Lt) ->(f) 1 (Lt)!
        let fg = graph(0, 1, 2, 2, &[(0, 1, SizeRel::Le), (1, 0, SizeRel::Le)]);
        let gh = graph(1, 2, 2, 2, &[(0, 0, SizeRel::Lt), (1, 1, SizeRel::Le)]);
        let hf = graph(2, 0, 2, 2, &[(0, 1, SizeRel::Le), (1, 0, SizeRel::Le)]);
        assert_eq!(verify_sct(&[2, 2, 2], &[fg, gh, hf]), Ok(()));
    }
}
