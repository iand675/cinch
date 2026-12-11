//! Dependency graph stratification and generative acyclicity checker.
//!
//! Mirrors the future self-hosted `Cinch.MetaStratify.cinch` module 1-to-1:
//! - Builds directed dependency graph `(S -> D)` with `Positive` (`+`) vs
//!   `Negative` (`-`) polarity edges.
//! - Injects exact Step 2b compiler feedback edges (`compiler/TypeDecl ->
//!   meta/{types,fields,ctors}`, `compiler/OpenVariant -> meta/ctors`,
//!   `compiler/InstanceDecl -> meta/instances`, `compiler/ValueDecl ->
//!   meta/functions`), leaving `meta/source-{types,instances,functions}` at
//!   in-degree 0.
//! - Runs deterministic Tarjan SCC + Kahn topological sort.
//! - Emits `E-META-STRATIFY` (suggesting `meta/source-*` when applicable) and
//!   `E-META-GEN-CYCLE` when `compiler/TypeDecl` sits in a recursive SCC with
//!   `meta/{types,fields,ctors}`.

use crate::lexer::Span;
use crate::meta_tables::{TableId, TableRegistry, TableStep};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[derive(crate::Snap)]
pub struct RuleId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[derive(crate::Snap)]
pub struct StratumId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[derive(crate::Snap)]
pub enum EdgePolarity {
    Positive,
    Negative,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DepEdge {
    pub from_table: TableId,
    pub to_table: TableId,
    pub polarity: EdgePolarity,
    pub via_rule: Option<RuleId>,
    pub rule_name: String,
    pub span: Span,
    pub operator_label: String,
}

#[derive(Clone, Debug)]
pub struct RuleSummary {
    pub id: RuleId,
    pub name: String,
    pub module: String,
    pub step: TableStep,
    pub reads: Vec<(TableId, EdgePolarity, Span, String)>,
    pub writes: Vec<(TableId, Span)>,
}

#[derive(Clone, Debug)]
#[derive(crate::Snap)]
pub struct Stratum {
    pub id: StratumId,
    pub tables: Vec<TableId>,
    pub rules: Vec<RuleId>,
    pub is_recursive: bool,
}

#[derive(Clone, Debug)]
pub struct StratumGraph {
    pub step: TableStep,
    pub edges: Vec<DepEdge>,
    pub strata: Vec<Stratum>,
}

#[derive(Clone, Debug)]
pub enum StratifyError {
    /// `E-META-STRATIFY`: SCC contains at least one Negative/Aggregate edge.
    NegativeCycle {
        code: &'static str,
        cycle_edges: Vec<DepEdge>,
        offending_edge: DepEdge,
        suggestion: Option<String>,
        message: String,
    },
    /// `E-META-GEN-CYCLE`: `compiler/TypeDecl` sits in a recursive SCC with `meta/{types,fields,ctors}`.
    GenerativeTypeCycle {
        code: &'static str,
        cycle_edges: Vec<DepEdge>,
        message: String,
    },
}

impl StratifyError {
    pub fn code(&self) -> &'static str {
        match self {
            StratifyError::NegativeCycle { code, .. }
            | StratifyError::GenerativeTypeCycle { code, .. } => code,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            StratifyError::NegativeCycle { message, .. }
            | StratifyError::GenerativeTypeCycle { message, .. } => message,
        }
    }

    pub fn span(&self) -> Option<Span> {
        match self {
            StratifyError::NegativeCycle { offending_edge, .. } => Some(offending_edge.span),
            StratifyError::GenerativeTypeCycle { cycle_edges, .. } => {
                cycle_edges.first().map(|e| e.span)
            }
        }
    }
}

/// Inject exact Step 2b compiler feedback edges.
/// `meta/source-{types,instances,functions}` receive NO incoming edges.
pub fn add_step2b_feedback_edges(registry: &TableRegistry, edges: &mut Vec<DepEdge>) {
    let sp = Span::new(0, 0);
    let pairs: &[(&str, &[&str])] = &[
        ("compiler/TypeDecl", &["meta/types", "meta/fields", "meta/ctors"]),
        ("compiler/OpenVariant", &["meta/ctors"]),
        ("compiler/InstanceDecl", &["meta/instances"]),
        ("compiler/ValueDecl", &["meta/functions"]),
    ];
    for &(from_name, tos) in pairs {
        let Some(from_id) = registry.id_of(from_name) else {
            continue;
        };
        for &to_name in tos {
            let Some(to_id) = registry.id_of(to_name) else {
                continue;
            };
            edges.push(DepEdge {
                from_table: from_id,
                to_table: to_id,
                polarity: EdgePolarity::Positive,
                via_rule: None,
                rule_name: "<compiler-feedback>".to_string(),
                span: sp,
                operator_label: format!("{from_name} -> {to_name}"),
            });
        }
    }
}

fn table_name(registry: &TableRegistry, id: TableId) -> String {
    registry
        .get(id)
        .map(|s| s.canonical_name.clone())
        .unwrap_or_else(|| format!("table#{}", id.0))
}

fn extract_cycle_through(
    scc_set: &BTreeSet<TableId>,
    internal_edges: &[DepEdge],
    pivot: &DepEdge,
) -> Vec<DepEdge> {
    if pivot.from_table == pivot.to_table {
        return vec![pivot.clone()];
    }
    let mut adj: HashMap<TableId, Vec<&DepEdge>> = HashMap::new();
    for e in internal_edges {
        if scc_set.contains(&e.from_table) && scc_set.contains(&e.to_table) {
            adj.entry(e.from_table).or_default().push(e);
        }
    }
    // BFS from pivot.to_table back to pivot.from_table
    let mut prev: HashMap<TableId, &DepEdge> = HashMap::new();
    let mut q = VecDeque::new();
    q.push_back(pivot.to_table);
    let mut found = false;
    while let Some(u) = q.pop_front() {
        if u == pivot.from_table {
            found = true;
            break;
        }
        if let Some(outs) = adj.get(&u) {
            for &e in outs {
                if !prev.contains_key(&e.to_table) && e.to_table != pivot.to_table {
                    prev.insert(e.to_table, e);
                    q.push_back(e.to_table);
                }
            }
        }
    }
    let mut cycle = vec![pivot.clone()];
    if found {
        let mut back = Vec::new();
        let mut cur = pivot.from_table;
        while cur != pivot.to_table {
            if let Some(&e) = prev.get(&cur) {
                back.push(e.clone());
                cur = e.from_table;
            } else {
                break;
            }
        }
        back.reverse();
        cycle.extend(back);
    }
    cycle
}

fn format_cycle(registry: &TableRegistry, edges: &[DepEdge]) -> String {
    edges
        .iter()
        .map(|e| {
            let from = table_name(registry, e.from_table);
            let to = table_name(registry, e.to_table);
            let pol = match e.polarity {
                EdgePolarity::Positive => "+",
                EdgePolarity::Negative => "-",
            };
            format!("`{from}` --[{pol} {} via `{}`]--> `{to}`", e.operator_label, e.rule_name)
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Stratify all rules belonging to `step` using Tarjan's SCC algorithm and
/// deterministic Kahn topological sorting.
pub fn stratify_step(
    step: TableStep,
    registry: &TableRegistry,
    rules: &[RuleSummary],
) -> Result<StratumGraph, StratifyError> {
    let mut vertices: BTreeSet<TableId> = BTreeSet::new();
    let mut edges: Vec<DepEdge> = Vec::new();
    let mut rule_writers: BTreeMap<TableId, Vec<RuleId>> = BTreeMap::new();

    for rule in rules {
        if rule.step != step {
            continue;
        }
        for &(dst, _) in &rule.writes {
            vertices.insert(dst);
            rule_writers.entry(dst).or_default().push(rule.id);
            for (src, pol, span, op_label) in &rule.reads {
                vertices.insert(*src);
                edges.push(DepEdge {
                    from_table: *src,
                    to_table: dst,
                    polarity: *pol,
                    via_rule: Some(rule.id),
                    rule_name: rule.name.clone(),
                    span: *span,
                    operator_label: op_label.clone(),
                });
            }
        }
    }

    if step == TableStep::Step2ResolveDerive {
        let before = edges.len();
        add_step2b_feedback_edges(registry, &mut edges);
        for e in &edges[before..] {
            vertices.insert(e.from_table);
            vertices.insert(e.to_table);
        }
    }

    let verts: Vec<TableId> = vertices.iter().copied().collect();
    let mut v_idx: HashMap<TableId, usize> = HashMap::with_capacity(verts.len());
    for (i, &t) in verts.iter().enumerate() {
        v_idx.insert(t, i);
    }

    let mut adj_edges: Vec<Vec<usize>> = vec![Vec::new(); verts.len()];
    // Canonical deterministic edge ordering
    edges.sort_by(|a, b| {
        a.from_table
            .cmp(&b.from_table)
            .then_with(|| a.to_table.cmp(&b.to_table))
            .then_with(|| a.polarity.cmp(&b.polarity))
            .then_with(|| a.via_rule.cmp(&b.via_rule))
    });
    for (ei, e) in edges.iter().enumerate() {
        let u = v_idx[&e.from_table];
        adj_edges[u].push(ei);
    }

    // Iterative Tarjan's SCC algorithm
    struct Tarjan<'a> {
        verts: &'a [TableId],
        v_idx: &'a HashMap<TableId, usize>,
        edges: &'a [DepEdge],
        adj: &'a [Vec<usize>],
        index: usize,
        indices: Vec<Option<usize>>,
        lowlink: Vec<usize>,
        on_stack: Vec<bool>,
        stack: Vec<usize>,
        sccs: Vec<Vec<TableId>>,
    }

    impl<'a> Tarjan<'a> {
        fn strongconnect(&mut self, v: usize) {
            let mut frames: Vec<(usize, usize)> = vec![(v, 0)];
            self.indices[v] = Some(self.index);
            self.lowlink[v] = self.index;
            self.index += 1;
            self.stack.push(v);
            self.on_stack[v] = true;

            while let Some((u, next_edge)) = frames.last_mut() {
                let u = *u;
                if *next_edge < self.adj[u].len() {
                    let ei = self.adj[u][*next_edge];
                    *next_edge += 1;
                    let w = self.v_idx[&self.edges[ei].to_table];
                    if self.indices[w].is_none() {
                        self.indices[w] = Some(self.index);
                        self.lowlink[w] = self.index;
                        self.index += 1;
                        self.stack.push(w);
                        self.on_stack[w] = true;
                        frames.push((w, 0));
                    } else if self.on_stack[w] {
                        self.lowlink[u] = self.lowlink[u].min(self.indices[w].unwrap());
                    }
                } else {
                    frames.pop();
                    if let Some(&(parent, _)) = frames.last() {
                        self.lowlink[parent] = self.lowlink[parent].min(self.lowlink[u]);
                    }
                    if self.lowlink[u] == self.indices[u].unwrap() {
                        let mut comp = Vec::new();
                        while let Some(w) = self.stack.pop() {
                            self.on_stack[w] = false;
                            comp.push(self.verts[w]);
                            if w == u {
                                break;
                            }
                        }
                        comp.sort();
                        self.sccs.push(comp);
                    }
                }
            }
        }
    }

    let mut tj = Tarjan {
        verts: &verts,
        v_idx: &v_idx,
        edges: &edges,
        adj: &adj_edges,
        index: 0,
        indices: vec![None; verts.len()],
        lowlink: vec![0; verts.len()],
        on_stack: vec![false; verts.len()],
        stack: Vec::new(),
        sccs: Vec::new(),
    };
    for i in 0..verts.len() {
        if tj.indices[i].is_none() {
            tj.strongconnect(i);
        }
    }

    let sccs = tj.sccs;
    let mut table_to_scc: HashMap<TableId, usize> = HashMap::with_capacity(verts.len());
    for (si, comp) in sccs.iter().enumerate() {
        for &t in comp {
            table_to_scc.insert(t, si);
        }
    }

    let type_decl_id = registry.id_of("compiler/TypeDecl");
    let meta_types_id = registry.id_of("meta/types");
    let meta_fields_id = registry.id_of("meta/fields");
    let meta_ctors_id = registry.id_of("meta/ctors");
    let meta_instances_id = registry.id_of("meta/instances");
    let meta_functions_id = registry.id_of("meta/functions");

    // Validate each SCC for negative cycles and generative type cycles
    let mut scc_recursive = vec![false; sccs.len()];
    for (si, comp) in sccs.iter().enumerate() {
        let comp_set: BTreeSet<TableId> = comp.iter().copied().collect();
        let internal: Vec<DepEdge> = edges
            .iter()
            .filter(|e| comp_set.contains(&e.from_table) && comp_set.contains(&e.to_table))
            .cloned()
            .collect();
        let is_recursive = comp.len() > 1 || internal.iter().any(|e| e.from_table == e.to_table);
        scc_recursive[si] = is_recursive;

        if let Some(neg) = internal.iter().find(|e| e.polarity == EdgePolarity::Negative) {
            let cycle_edges = extract_cycle_through(&comp_set, &internal, neg);
            let touches_growing_source = [meta_instances_id, meta_types_id, meta_functions_id]
                .into_iter()
                .flatten()
                .any(|id| comp_set.contains(&id));
            let suggestion = if touches_growing_source {
                Some(
                    "query frozen `meta/source-instances` / `meta/source-types` / `meta/source-functions` instead of growing `meta/*`"
                        .to_string(),
                )
            } else {
                None
            };
            let cycle_desc = format_cycle(registry, &cycle_edges);
            let mut msg = format!(
                "E-META-STRATIFY: unstratifiable negative/aggregate cycle via `{}` in rule `{}`: {cycle_desc}",
                neg.operator_label, neg.rule_name
            );
            if let Some(sug) = &suggestion {
                msg.push_str(&format!("\nhint: {sug}"));
            }
            return Err(StratifyError::NegativeCycle {
                code: "E-META-STRATIFY",
                cycle_edges,
                offending_edge: neg.clone(),
                suggestion,
                message: msg,
            });
        }

        if step == TableStep::Step2ResolveDerive && is_recursive {
            if let Some(td_id) = type_decl_id {
                let has_td = comp_set.contains(&td_id);
                let has_meta_type_table = [meta_types_id, meta_fields_id, meta_ctors_id]
                    .into_iter()
                    .flatten()
                    .any(|id| comp_set.contains(&id));
                if has_td && has_meta_type_table {
                    let pivot = internal
                        .iter()
                        .find(|e| e.from_table == td_id || e.to_table == td_id)
                        .cloned()
                        .unwrap_or_else(|| internal[0].clone());
                    let cycle_edges = extract_cycle_through(&comp_set, &internal, &pivot);
                    let cycle_desc = format_cycle(registry, &cycle_edges);
                    return Err(StratifyError::GenerativeTypeCycle {
                        code: "E-META-GEN-CYCLE",
                        cycle_edges,
                        message: format!(
                            "E-META-GEN-CYCLE: `compiler/TypeDecl` cannot belong to a recursive SCC with `meta/{{types,fields,ctors}}`: {cycle_desc}\nhint: read frozen `meta/source-types` or a `snapshot` table instead"
                        ),
                    });
                }
            }
        }
    }

    // Build condensation DAG and run deterministic Kahn topological sort
    let mut dag_adj: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); sccs.len()];
    let mut in_deg: Vec<usize> = vec![0; sccs.len()];
    for e in &edges {
        let su = table_to_scc[&e.from_table];
        let sv = table_to_scc[&e.to_table];
        if su != sv && dag_adj[su].insert(sv) {
            in_deg[sv] += 1;
        }
    }

    let mut heap: BinaryHeap<(Reverse<TableId>, usize)> = BinaryHeap::new();
    for (si, &deg) in in_deg.iter().enumerate() {
        if deg == 0 {
            let min_tbl = sccs[si][0];
            heap.push((Reverse(min_tbl), si));
        }
    }

    let mut topo_sccs = Vec::with_capacity(sccs.len());
    while let Some((_, su)) = heap.pop() {
        topo_sccs.push(su);
        for &sv in &dag_adj[su] {
            in_deg[sv] -= 1;
            if in_deg[sv] == 0 {
                heap.push((Reverse(sccs[sv][0]), sv));
            }
        }
    }

    let mut strata = Vec::with_capacity(topo_sccs.len());
    for (idx, si) in topo_sccs.into_iter().enumerate() {
        let tables = sccs[si].clone();
        let mut s_rules: BTreeSet<RuleId> = BTreeSet::new();
        for &t in &tables {
            if let Some(rs) = rule_writers.get(&t) {
                for &r in rs {
                    s_rules.insert(r);
                }
            }
        }
        strata.push(Stratum {
            id: StratumId(idx as u32),
            tables,
            rules: s_rules.into_iter().collect(),
            is_recursive: scc_recursive[si],
        });
    }

    Ok(StratumGraph {
        step,
        edges,
        strata,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stratify_positive_cycle_allowed() {
        let mut reg = TableRegistry::with_builtins();
        let touches_pii = reg.register_schema(crate::meta_tables::TableSchema {
            id: TableId(0),
            canonical_name: "security/TouchesPii".into(),
            kind: crate::meta_tables::TableKind::Lattice,
            step: TableStep::Step3CoreLint,
            pop_mode: crate::meta_tables::PopulationMode::UserDefined,
            columns: vec![],
            key_columns: vec![],
            check_constraints: vec![],
            foreign_keys: vec![],
            lattice: None,
            is_private: false,
            lsp_badge: None,
            exported_to_world: true,
            span: None,
        });
        let calls = reg.id_of("meta/calls").unwrap();
        let sp = Span::new(10, 1);
        let rules = vec![RuleSummary {
            id: RuleId(0),
            name: "propagate-pii".into(),
            module: "security".into(),
            step: TableStep::Step3CoreLint,
            reads: vec![
                (calls, EdgePolarity::Positive, sp, "<-".into()),
                (touches_pii, EdgePolarity::Positive, sp, "any?".into()),
            ],
            writes: vec![(touches_pii, sp)],
        }];
        let graph = stratify_step(TableStep::Step3CoreLint, &reg, &rules).expect("positive cycle allowed");
        let rec_strata: Vec<_> = graph.strata.iter().filter(|s| s.is_recursive).collect();
        assert_eq!(rec_strata.len(), 1);
        assert!(rec_strata[0].tables.contains(&touches_pii));
    }

    #[test]
    fn stratify_step2b_feedback_edges_and_source_in_degree_zero() {
        let reg = TableRegistry::with_builtins();
        let src_inst = reg.id_of("meta/source-instances").unwrap();
        let inst = reg.id_of("meta/instances").unwrap();
        let inst_decl = reg.id_of("compiler/InstanceDecl").unwrap();
        let sp = Span::new(20, 3);
        let rules = vec![RuleSummary {
            id: RuleId(0),
            name: "derive-eq".into(),
            module: "data/eq".into(),
            step: TableStep::Step2ResolveDerive,
            reads: vec![
                (src_inst, EdgePolarity::Negative, sp, "none?".into()),
                (inst, EdgePolarity::Positive, sp, "<-".into()),
            ],
            writes: vec![(inst_decl, sp)],
        }];
        let graph = stratify_step(TableStep::Step2ResolveDerive, &reg, &rules)
            .expect("source-instances has in-degree 0");
        assert!(graph.edges.iter().all(|e| e.to_table != src_inst));
        let pos_src = graph.strata.iter().position(|s| s.tables.contains(&src_inst)).unwrap();
        let pos_inst = graph.strata.iter().position(|s| s.tables.contains(&inst)).unwrap();
        assert!(pos_src < pos_inst);
    }

    #[test]
    fn stratify_rejects_negative_cycle_with_suggestion() {
        let reg = TableRegistry::with_builtins();
        let inst = reg.id_of("meta/instances").unwrap();
        let inst_decl = reg.id_of("compiler/InstanceDecl").unwrap();
        let sp = Span::new(30, 5);
        let rules = vec![RuleSummary {
            id: RuleId(0),
            name: "bad-deriver".into(),
            module: "app".into(),
            step: TableStep::Step2ResolveDerive,
            reads: vec![(inst, EdgePolarity::Negative, sp, "none?".into())],
            writes: vec![(inst_decl, sp)],
        }];
        let err = stratify_step(TableStep::Step2ResolveDerive, &reg, &rules).unwrap_err();
        assert_eq!(err.code(), "E-META-STRATIFY");
        assert!(err.message().contains("meta/source-instances"), "{}", err.message());
    }

    #[test]
    fn stratify_rejects_generative_type_cycle() {
        let reg = TableRegistry::with_builtins();
        let types = reg.id_of("meta/types").unwrap();
        let src_types = reg.id_of("meta/source-types").unwrap();
        let type_decl = reg.id_of("compiler/TypeDecl").unwrap();
        let sp = Span::new(40, 1);

        let bad_rules = vec![RuleSummary {
            id: RuleId(0),
            name: "infinite-wrapper".into(),
            module: "app".into(),
            step: TableStep::Step2ResolveDerive,
            reads: vec![(types, EdgePolarity::Positive, sp, "<-".into())],
            writes: vec![(type_decl, sp)],
        }];
        let err = stratify_step(TableStep::Step2ResolveDerive, &reg, &bad_rules).unwrap_err();
        assert_eq!(err.code(), "E-META-GEN-CYCLE");

        // Reading frozen `meta/source-types` succeeds (single non-recursive stratum)
        let ok_rules = vec![RuleSummary {
            id: RuleId(1),
            name: "patch-types".into(),
            module: "app".into(),
            step: TableStep::Step2ResolveDerive,
            reads: vec![(src_types, EdgePolarity::Positive, sp, "<-".into())],
            writes: vec![(type_decl, sp)],
        }];
        let graph = stratify_step(TableStep::Step2ResolveDerive, &reg, &ok_rules)
            .expect("source-types -> TypeDecl is acyclic");
        assert!(!graph.strata.iter().any(|s| s.tables.contains(&type_decl) && s.is_recursive));
    }

    #[test]
    fn stratify_topological_order_is_deterministic() {
        let mut reg = TableRegistry::with_builtins();
        let mk = |reg: &mut TableRegistry, name: &str| {
            reg.register_schema(crate::meta_tables::TableSchema {
                id: TableId(0),
                canonical_name: name.into(),
                kind: crate::meta_tables::TableKind::SetTable,
                step: TableStep::Step3CoreLint,
                pop_mode: crate::meta_tables::PopulationMode::UserDefined,
                columns: vec![],
                key_columns: vec![],
                check_constraints: vec![],
                foreign_keys: vec![],
                lattice: None,
                is_private: false,
                lsp_badge: None,
                exported_to_world: false,
                span: None,
            })
        };
        let t_a = mk(&mut reg, "user/A");
        let t_b = mk(&mut reg, "user/B");
        let t_c = mk(&mut reg, "user/C");
        let sp = Span::new(1, 1);
        let rules_1 = vec![
            RuleSummary {
                id: RuleId(0),
                name: "r1".into(),
                module: "user".into(),
                step: TableStep::Step3CoreLint,
                reads: vec![(t_a, EdgePolarity::Positive, sp, "<-".into())],
                writes: vec![(t_b, sp)],
            },
            RuleSummary {
                id: RuleId(1),
                name: "r2".into(),
                module: "user".into(),
                step: TableStep::Step3CoreLint,
                reads: vec![(t_b, EdgePolarity::Negative, sp, "count".into())],
                writes: vec![(t_c, sp)],
            },
        ];
        let rules_2 = vec![rules_1[1].clone(), rules_1[0].clone()];
        let g1 = stratify_step(TableStep::Step3CoreLint, &reg, &rules_1).unwrap();
        let g2 = stratify_step(TableStep::Step3CoreLint, &reg, &rules_2).unwrap();
        let order1: Vec<_> = g1.strata.iter().map(|s| s.tables.clone()).collect();
        let order2: Vec<_> = g2.strata.iter().map(|s| s.tables.clone()).collect();
        assert_eq!(order1, order2);
        let pa = g1.strata.iter().position(|s| s.tables.contains(&t_a)).unwrap();
        let pb = g1.strata.iter().position(|s| s.tables.contains(&t_b)).unwrap();
        let pc = g1.strata.iter().position(|s| s.tables.contains(&t_c)).unwrap();
        assert!(pa < pb && pb < pc);
    }
}
