//! Relational query planner, AST `do`-comprehension lowering, and optimization.
//!
//! Mirrors the future self-hosted `Cinch.MetaPlan.cinch` module 1-to-1:
//! - Lowers `MetaDecl::Rule`, `MetaDecl::Lint`, and `Term::Do` + all 14
//!   `Query`/`Rule` combinators (`<-`, `{ k = v }`, `Lattice[k]`, `guard`,
//!   `insert`, `join-cell`, `reach+`/`reach*` in both `App` and `Infix` forms,
//!   `any?`, `none?`, `group-by`, `sort-by`, `count`, `to-list`,
//!   `shortest-witness`) into `RelPlan`.
//! - Keeps only the relational skeleton itself: scans, keyed scans, joins,
//!   equality guards between row fields and literals, aggregate boundaries,
//!   inserts, and the reads and writes stratification needs. Every other
//!   subterm (a `let` body, an aggregate key, a predicate the planner cannot
//!   index, an inserted field value, a lint message) becomes a
//!   [`MetaExpr::Closure`]: compiled Cinch code over the rule binders it
//!   reads, which the checker compiles once per rule and the engine calls per
//!   row.
//! - Builds, alongside the plan, the rule body's typed translation
//!   ([`CompiledRulePlan::typed_body`]): an ordinary Cinch term over the
//!   relational primitives (`__meta-bind`, `__meta-guard`, `__meta-insert`,
//!   ...) that the checker checks as a hidden definition, so a mistyped
//!   rule is an ordinary type error at its source span, reported before any
//!   evaluation.
//! - Applies 5 optimization passes: conjunction splitting, early filter
//!   pushdown, cardinality-driven join reordering, equi-join `HashJoin`
//!   lifting + WCOJ cyclic join detection + projection pruning +
//!   `W-META-CARTESIAN`, and cross-rule CSE / `#[materialize]`.

use crate::ast::{
    Alt, AltArm, Attribute, ConPath, DoStmt, HoleExpr, LocalDecl, MetaDecl, Name, OpticSeg, Pat, PatRecordField,
    QuoteBody, RecordFieldInit, TableQueryKind, TableRef, TableScope, Term, VarPath,
};
use crate::lexer::Span;
use crate::meta_stratify::{EdgePolarity, RuleId, RuleSummary};
use crate::meta_tables::{meta_hash_64, MetaScope, TableId, TableRegistry, TableStep};
use crate::types::{Scheme, Ty};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[derive(crate::Snap)]
pub struct VarId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[derive(crate::Snap)]
pub struct FieldPath(pub Vec<String>);

/// The comparisons the planner keeps: equality and disequality between row
/// fields, binders and literals, which is what join lifting and keyed
/// probes need. Every other operator is ordinary Cinch code in a closure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[derive(crate::Snap)]
pub enum MetaBinOp {
    Eq,
    Ne,
}

/// How a reflection row says whether a dependency's reader may see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[derive(crate::Snap)]
pub enum ExportKey {
    /// The row's `is_exported` column.
    Flag,
    /// The row's declaration symbol, exported when its module's export
    /// surface names it.
    Symbol,
    /// The row's owning type, which must be exported with its
    /// representation: not opaque, every constructor exported (the
    /// fields and constructors of a type).
    Representation,
}

#[derive(crate::StackClone, Debug, PartialEq, Eq)]
#[derive(crate::Snap)]
pub enum MetaExpr {
    Var(VarId),
    LitBool(bool),
    LitInt(i128),
    LitNat(u128),
    LitStr(String),
    LitSym(String),
    LitUnit,
    /// The value of a closure site that reads no rule binder, computed once
    /// after the rule is checked: a constant like any literal, so
    /// `m.path == module-path "app"` stays an indexable equality.
    Const(crate::meta_tables::MetaValue),
    FieldProj {
        base: Box<MetaExpr>,
        field: String,
    },
    /// A tuple of planner values (a group key, a lattice key).
    Tuple(Vec<MetaExpr>),
    /// A row built field by field, as an `insert` writes it.
    Record {
        ctor: Option<String>,
        fields: Vec<(String, MetaExpr)>,
    },
    BinOp {
        op: MetaBinOp,
        lhs: Box<MetaExpr>,
        rhs: Box<MetaExpr>,
    },
    /// Call the compiled closure of rule site `site` (an index into the
    /// checker's site table) on the values of `args`, in order.
    Closure {
        site: u32,
        args: Vec<VarId>,
    },
    /// The `compiler/Diagnostic` row a `warn-at`/`error-at`/`hint-at`
    /// statement writes: `at` is the row or span the diagnostic points at,
    /// from which the engine takes the span and the target symbol.
    LintRow {
        severity: String,
        code: Box<MetaExpr>,
        at: Box<MetaExpr>,
        message: Box<MetaExpr>,
    },
    /// Whether the `compiler/AllowLint` row bound to `allow` suppresses the
    /// diagnostic `diag` (a `meta lint`'s automatic anti-join).
    LintAllowed {
        allow: VarId,
        diag: Box<MetaExpr>,
    },
    /// Whether the reflection row whose owning module `owner` reads (a
    /// `ModulePath`, or a symbol whose module part is the owner) is visible
    /// to the read, relative to the rule's module (relational
    /// metaprogramming specification section 3.3): in the scope the read
    /// named (`local` is that module and its nested modules, `package` the
    /// modules of its package and its direct dependencies), and, for a row
    /// of another package, exported as `export` says. `export` is `None`
    /// for a table every package sees whole (the instances).
    InScope {
        owner: Box<MetaExpr>,
        scope: MetaScope,
        export: Option<(ExportKey, Box<MetaExpr>)>,
    },
    Any(Box<RelPlan>),
    None(Box<RelPlan>),
    Count(Box<RelPlan>),
    ShortestWitness {
        table: TableId,
        row_expr: Box<MetaExpr>,
    },
}

/// A subterm of a rule body that runs as compiled Cinch code. The checker
/// compiles it once per rule into a closure taking `params`, the rule
/// binders the subterm reads, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
#[derive(crate::Snap)]
pub struct ClosureSite {
    pub span: Span,
    pub params: Vec<String>,
    /// The module whose code the subterm is: the rule's own, or the module
    /// of a query function the rule inlined. The subterm's names resolve
    /// there.
    pub module: String,
}

/// The row type the checker gives a table, for the typed translation: the
/// Cinch type of one row, and the constructor a record literal naming the
/// table builds (`Some` for a built-in row type, whose constructor is not
/// the table's own spelling).
#[derive(Clone, Debug)]
pub struct RowTyping {
    pub ty: Ty,
    pub ctor: Option<String>,
    /// A lattice's key type (a tuple for several key columns) and value
    /// type; `None` for a set table.
    pub key: Option<Ty>,
    pub value: Option<Ty>,
}

/// A query function a rule inlines: its defining module, parameter names
/// and body, and whether its result is a `Query` (a view, inlined where a
/// query is expected) rather than a value computed from relations (an
/// aggregate such as `count`, inlined in an expression position).
#[derive(Clone, Debug)]
pub struct QueryFn {
    pub module: String,
    pub params: Vec<String>,
    pub body: Term,
    pub returns_query: bool,
}

/// What the planner asks the checker while lowering a rule: the row types
/// of the tables, and the query functions a rule inlines as views.
pub trait RuleTyping {
    fn row_typing(&self, table: TableId) -> Option<RowTyping>;
    /// `name` (as the rule's module `module` resolves it) when it is a
    /// query function: a function whose result is a `Query` or whose body
    /// draws from a table or aggregates. The planner inlines such a call
    /// into the rule before planning.
    fn query_fn(&self, module: &str, name: &str) -> Option<QueryFn>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[derive(crate::Snap)]
pub struct WcojAtom {
    pub table: TableId,
    pub scope: MetaScope,
    pub bind: VarId,
    /// `(column_name, join_var)` pairs participating in the cyclic join.
    pub var_cols: Vec<(String, VarId)>,
}

#[derive(crate::StackClone, Debug, PartialEq, Eq)]
#[derive(crate::Snap)]
pub enum RelPlan {
    Empty,
    UnitRow,
    Scan {
        table: TableId,
        scope: MetaScope,
        delta: bool,
        bind: VarId,
        filters: Vec<MetaExpr>,
        used_cols: Vec<String>,
    },
    LatticeProbe {
        table: TableId,
        scope: MetaScope,
        key_exprs: Vec<MetaExpr>,
        bind: VarId,
    },
    HashJoin {
        left: Box<RelPlan>,
        left_keys: Vec<MetaExpr>,
        right_table: TableId,
        right_scope: MetaScope,
        right_delta: bool,
        right_keys: Vec<FieldPath>,
        right_filters: Vec<MetaExpr>,
        bind_right: VarId,
    },
    /// Cartesian product fallback when two joined relations share zero join keys.
    CrossJoin {
        left: Box<RelPlan>,
        right: Box<RelPlan>,
    },
    /// Worst-case optimal multi-way cyclic join (`>= 3` relations sharing `>= 3` variables).
    WcojJoin {
        relations: Vec<WcojAtom>,
        join_vars: Vec<VarId>,
    },
    Filter {
        input: Box<RelPlan>,
        pred: MetaExpr,
    },
    Let {
        input: Box<RelPlan>,
        bind: VarId,
        expr: MetaExpr,
    },
    FlatMap {
        input: Box<RelPlan>,
        expr: MetaExpr,
        bind: VarId,
    },
    Reach {
        reflexive: bool,
        edge_plan: Box<RelPlan>,
        src_seed: Option<MetaExpr>,
        dst_seed: Option<MetaExpr>,
        bind_src: VarId,
        bind_dst: VarId,
    },
    SemiJoin {
        input: Box<RelPlan>,
        subplan: Box<RelPlan>,
    },
    AntiJoin {
        input: Box<RelPlan>,
        probe_keys: Vec<MetaExpr>,
        subplan: Box<RelPlan>,
    },
    GroupBy {
        input: Box<RelPlan>,
        key_expr: MetaExpr,
        bind_key: VarId,
        bind_rows: VarId,
    },
    SortBy {
        input: Box<RelPlan>,
        key_expr: MetaExpr,
        bind_list: VarId,
    },
    ToList {
        input: Box<RelPlan>,
        bind_list: VarId,
    },
    ShortestWitness {
        table: TableId,
        scope: MetaScope,
        row_expr: MetaExpr,
        bind_path: VarId,
    },
    MaterializeRef {
        mat_id: u32,
        bind: VarId,
        var_remap: Vec<(VarId, VarId)>,
    },
    EmitTable {
        input: Box<RelPlan>,
        target: TableId,
        row_expr: MetaExpr,
        span: Span,
    },
    JoinLattice {
        input: Box<RelPlan>,
        target: TableId,
        key_expr: MetaExpr,
        val_expr: MetaExpr,
        span: Span,
    },
}

#[derive(Clone, Debug, Default)]
#[derive(crate::Snap)]
pub struct RuleAnnotations {
    pub allow_cartesian: bool,
    pub materialize: bool,
    pub world_attr: bool,
    pub max_iterations: Option<u32>,
    pub max_rows: Option<usize>,
}

impl RuleAnnotations {
    pub fn from_attrs(attrs: &[Attribute]) -> Self {
        let mut out = RuleAnnotations::default();
        for a in attrs {
            let name = a.name();
            let raw = a.args.as_deref().unwrap_or("").trim();
            let inner = raw
                .strip_prefix('(')
                .and_then(|s| s.strip_suffix(')'))
                .unwrap_or(raw)
                .trim();
            match name.as_str() {
                "allow"
                    if inner
                        .split(',')
                        .any(|p| p.trim().trim_matches('"') == "meta-cartesian") =>
                {
                    out.allow_cartesian = true
                }
                "materialize" => out.materialize = true,
                "world" => out.world_attr = true,
                "meta-limit" => {
                    for part in inner.split(',') {
                        if let Some((k, v)) = part.split_once('=') {
                            let k = k.trim();
                            let v = v.trim();
                            match k {
                                "iterations" => {
                                    if let Ok(n) = v.parse::<u32>() {
                                        out.max_iterations = Some(n);
                                    }
                                }
                                "rows" => {
                                    if let Ok(n) = v.parse::<usize>() {
                                        out.max_rows = Some(n);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }
}

#[derive(Clone, Debug)]
pub struct PlanWarning {
    pub code: &'static str,
    pub span: Span,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct PlanError {
    pub span: Span,
    pub message: String,
}

#[derive(Clone, Debug, Default)]
pub struct TableStats {
    pub row_counts: HashMap<TableId, usize>,
}

impl TableStats {
    pub fn estimate(&self, table: TableId) -> usize {
        self.row_counts.get(&table).copied().unwrap_or(1_000)
    }
}

#[derive(Clone, Debug)]
pub struct MaterializedSubquery {
    pub mat_id: u32,
    pub fingerprint: u64,
    pub plan: RelPlan,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IndexKeySpec {
    pub table: TableId,
    pub cols: Vec<FieldPath>,
}

/// Demand-driven index set requested by compiled `RelPlan`s (unread indices = 0 bytes).
#[derive(Clone, Debug, Default)]
pub struct IndexDemand {
    pub specs: BTreeSet<IndexKeySpec>,
}

impl IndexDemand {
    pub fn request(&mut self, table: TableId, cols: Vec<FieldPath>) {
        self.specs.insert(IndexKeySpec { table, cols });
    }
}

#[derive(Clone, Debug)]
#[derive(crate::Snap)]
pub struct CompiledRulePlan {
    pub id: RuleId,
    pub name: String,
    pub module: String,
    pub step: TableStep,
    pub scoped: bool,
    pub annotations: RuleAnnotations,
    pub plan: RelPlan,
    pub reads: Vec<(TableId, EdgePolarity, Span, String)>,
    pub writes: Vec<(TableId, Span)>,
    pub var_names: HashMap<VarId, String>,
    pub span: Span,
    /// The plan as it stood before each top-level `do` statement, paired
    /// with that statement's source position. Statement `k`'s own row count
    /// is the row count of statement `k + 1`'s entry, and the last
    /// statement's is the finished `plan`'s. Empty for a rule whose body is
    /// not a `do` block.
    pub steps: Vec<(Span, RelPlan)>,
    /// The rule body's typed translation, which the checker checks as a
    /// hidden definition of the rule's module before any rule runs. `None`
    /// for a plan read back from a package interface.
    pub typed_body: Option<Term>,
    /// The rule's closure sites, in order: site `k` is the checker's site
    /// `site_base + k`.
    pub sites: Vec<ClosureSite>,
    pub site_base: u32,
}

impl CompiledRulePlan {
    pub fn to_summary(&self) -> RuleSummary {
        RuleSummary {
            id: self.id,
            name: self.name.clone(),
            module: self.module.clone(),
            step: self.step,
            reads: self.reads.clone(),
            writes: self.writes.clone(),
        }
    }
}

struct LowerCx<'a> {
    registry: &'a TableRegistry,
    next_var: u32,
    env: Vec<(String, VarId)>,
    var_names: HashMap<VarId, String>,
    reads: Vec<(TableId, EdgePolarity, Span, String)>,
    writes: Vec<(TableId, Span)>,
    default_scope: MetaScope,
    lint_name: Option<String>,
    writes_world: bool,
    /// The binding a `do` body's `yield`/`pure` names as its result. Set by
    /// `lower_do_stmts`; the last one wins, which is the outermost body because
    /// subqueries lower first.
    projection: Option<VarId>,
    /// Every top-level `do` statement's plan-so-far and its source line, in
    /// order. A statement's row count at that line is the number of rows its
    /// prefix produces, which is what the editor's rule-step hover shows.
    /// Subqueries lower first, so only the outermost body's statements are
    /// recorded (`step_depth == 0`).
    steps: Vec<(Span, RelPlan)>,
    /// How many `do` bodies are being lowered; only the outermost records
    /// steps.
    step_depth: u32,
    /// The rule's module, against which query functions resolve.
    module: String,
    typing: Option<&'a dyn RuleTyping>,
    sites: Vec<ClosureSite>,
    site_base: u32,
    /// Aggregates lifted out of closure sites (`count q` inside a larger
    /// expression): each runs as a relational `Let` before the statement
    /// that uses it, and the closure takes its value as a binder.
    pending: Vec<(String, VarId, MetaExpr, Term)>,
    agg_counter: u32,
    /// Query functions being inlined, to refuse recursion through them.
    inlining: Vec<String>,
    /// The parameters of the query function being inlined that the call
    /// passed a scope constant (`local`, `package`, `world`): a `case` on
    /// one picks its branch while the rule plans, so a query function
    /// taking a `Scope` reads the table at the scope the caller named.
    static_scopes: Vec<(String, MetaScope)>,
}

impl<'a> LowerCx<'a> {
    #[crate::grows_stack]
    fn new(
        registry: &'a TableRegistry,
        default_scope: MetaScope,
        module: &str,
        typing: Option<&'a dyn RuleTyping>,
        site_base: u32,
    ) -> Self {
        LowerCx {
            registry,
            next_var: 0,
            env: Vec::new(),
            var_names: HashMap::new(),
            reads: Vec::new(),
            writes: Vec::new(),
            default_scope,
            lint_name: None,
            writes_world: false,
            projection: None,
            steps: Vec::new(),
            step_depth: 0,
            module: module.to_string(),
            typing,
            sites: Vec::new(),
            site_base,
            pending: Vec::new(),
            agg_counter: 0,
            inlining: Vec::new(),
            static_scopes: Vec::new(),
        }
    }

    fn fresh_var(&mut self, hint: &str) -> VarId {
        let id = VarId(self.next_var);
        self.next_var += 1;
        self.var_names.insert(id, hint.to_string());
        id
    }

    fn push_var(&mut self, name: &str) -> VarId {
        let id = self.fresh_var(name);
        self.env.push((name.to_string(), id));
        id
    }

    fn lookup_var(&self, name: &str) -> Option<VarId> {
        self.env
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, id)| *id)
    }

    fn resolve_table_ref(&self, tr: &TableRef) -> Result<(TableId, MetaScope), PlanError> {
        let scope = match tr.scope {
            Some(TableScope::Local) => MetaScope::Local,
            Some(TableScope::Package) => MetaScope::Package,
            Some(TableScope::World) => MetaScope::World,
            None => self.default_scope,
        };
        let path_str = tr.path.parts().join("/");
        let schema = self.registry.lookup(&path_str).ok_or_else(|| PlanError {
            span: tr.span,
            message: format!("unknown meta table or lattice `{path_str}`"),
        })?;
        Ok((schema.id, scope))
    }

    fn resolve_con_path_table(&self, cp: &ConPath) -> Option<(TableId, MetaScope)> {
        let parts = cp.parts();
        let (scope, rest) = match parts.as_slice() {
            ["local", tail @ ..] => (MetaScope::Local, tail.join("/")),
            ["package", tail @ ..] => (MetaScope::Package, tail.join("/")),
            ["world", tail @ ..] => (MetaScope::World, tail.join("/")),
            _ => (self.default_scope, parts.join("/")),
        };
        self.registry.lookup(&rest).map(|s| (s.id, scope))
    }

    fn resolve_table_term(&self, term: &Term) -> Option<(TableId, MetaScope)> {
        match peel_parens(term) {
            Term::TableQuery { table, .. } => self.resolve_table_ref(table).ok(),
            Term::Con(cp) => self.resolve_con_path_table(cp),
            Term::Record {
                con: Some(cp),
                spread: None,
                ..
            } => self.resolve_con_path_table(cp),
            Term::Var(vp) => {
                let mut parts: Vec<&str> = vp.quals.iter().map(|q| q.text.as_str()).collect();
                parts.push(vp.name.text.as_str());
                let (scope, rest) = match parts.as_slice() {
                    ["local", tail @ ..] => (MetaScope::Local, tail.join("/")),
                    ["package", tail @ ..] => (MetaScope::Package, tail.join("/")),
                    ["world", tail @ ..] => (MetaScope::World, tail.join("/")),
                    _ => (self.default_scope, parts.join("/")),
                };
                self.registry.lookup(&rest).map(|s| (s.id, scope))
            }
            _ => None,
        }
    }
}

/// Detect `reach+ q [src] [dst]` / `reach* q [src] [dst]` in both `App` and `Infix` AST forms
/// (`lexer.rs:355` lexes `reach+` as `[Var("reach"), Op("+")]`).
fn unwrap_reach_opt(opt_t: &Term) -> Option<&Term> {
    match peel_parens(opt_t) {
        Term::Con(cp) if cp.parts() == ["None"] => None,
        Term::App(h, xs, _) if xs.len() == 1 => match h.as_ref() {
            Term::Con(cp) if cp.parts() == ["Some"] => Some(&xs[0]),
            _ => Some(opt_t),
        },
        other => Some(other),
    }
}

fn unpack_reach_arg(t: &Term) -> (&Term, Option<&Term>, Option<&Term>) {
    match peel_parens(t) {
        Term::App(edge, extra, _) if extra.len() == 2 => {
            (edge.as_ref(), unwrap_reach_opt(&extra[0]), unwrap_reach_opt(&extra[1]))
        }
        other => (other, None, None),
    }
}

fn match_reach_term(term: &Term) -> Option<(bool /* reflexive */, &Term, Option<&Term>, Option<&Term>)> {
    match term {
        Term::App(head, args, _) if args.len() == 1 || args.len() == 3 => {
            if let Term::Var(vp) = head.as_ref() {
                let refl = match vp.name.text.as_str() {
                    "reach+" | "reach-plus" => false,
                    "reach*" | "reach-star" => true,
                    _ => return None,
                };
                if args.len() == 1 {
                    let (e, s, d) = unpack_reach_arg(&args[0]);
                    return Some((refl, e, s, d));
                } else {
                    return Some((
                        refl,
                        &args[0],
                        unwrap_reach_opt(&args[1]),
                        unwrap_reach_opt(&args[2]),
                    ));
                }
            }
            None
        }
        Term::App(head, args, _) if args.len() == 2 => {
            if let Term::Var(op_vp) = head.as_ref() {
                let refl = match op_vp.name.text.as_str() {
                    "+" => false,
                    "*" => true,
                    _ => return None,
                };
                if let Term::Var(lhs_vp) = peel_parens(&args[0]) {
                    if lhs_vp.name.text == "reach" {
                        let (e, s, d) = unpack_reach_arg(&args[1]);
                        return Some((refl, e, s, d));
                    }
                }
            }
            None
        }
        Term::Infix(terms, ops, _) if terms.len() == 2 && ops.len() == 1 => {
            if let Term::Var(vp) = &terms[0] {
                if vp.name.text == "reach" {
                    let refl = match ops[0].text.as_str() {
                        "+" => false,
                        "*" => true,
                        _ => return None,
                    };
                    let (e, s, d) = unpack_reach_arg(&terms[1]);
                    return Some((refl, e, s, d));
                }
            }
            None
        }
        _ => None,
    }
}

#[crate::grows_stack]
fn peel_parens(term: &Term) -> &Term {
    match term {
        Term::Tuple(xs, _) if xs.len() == 1 => peel_parens(&xs[0]),
        _ => term,
    }
}

#[crate::grows_stack]
fn lower_pat_constraints(
    cx: &mut LowerCx<'_>,
    pat: &Pat,
    bound_expr: MetaExpr,
    preds: &mut Vec<MetaExpr>,
) {
    lower_pat_constraints_inner(cx, pat, bound_expr, preds, true);
}

#[crate::grows_stack]
fn lower_pat_constraints_inner(
    cx: &mut LowerCx<'_>,
    pat: &Pat,
    bound_expr: MetaExpr,
    preds: &mut Vec<MetaExpr>,
    is_top: bool,
) {
    match pat {
        Pat::Wild(_) => {}
        Pat::Var(n, _) => {
            // Top-level `x <- Table` is already bound to `bind` by the caller;
            // only nested sub-patterns introduce derived aliases.
            if !is_top {
                let _ = cx.push_var(&n.text);
            }
        }
        Pat::Con(cp, args, _) => {
            let ctor_name = cp.parts().last().copied().unwrap_or("");
            if args.is_empty() && matches!(ctor_name, "True" | "False") {
                preds.push(MetaExpr::BinOp {
                    op: MetaBinOp::Eq,
                    lhs: Box::new(bound_expr),
                    rhs: Box::new(MetaExpr::LitBool(ctor_name == "True")),
                });
            }
        }
        Pat::Int(s, _) => {
            if let Ok(n) = s.parse::<i128>() {
                preds.push(MetaExpr::BinOp {
                    op: MetaBinOp::Eq,
                    lhs: Box::new(bound_expr),
                    rhs: Box::new(MetaExpr::LitInt(n)),
                });
            }
        }
        Pat::Str(s, _) => {
            preds.push(MetaExpr::BinOp {
                op: MetaBinOp::Eq,
                lhs: Box::new(bound_expr),
                rhs: Box::new(MetaExpr::LitStr(s.clone())),
            });
        }
        Pat::Sym(s, _) => {
            preds.push(MetaExpr::BinOp {
                op: MetaBinOp::Eq,
                lhs: Box::new(bound_expr),
                rhs: Box::new(MetaExpr::LitSym(s.clone())),
            });
        }
        Pat::Tuple(ps, _) => {
            for (i, p) in ps.iter().enumerate() {
                let proj = MetaExpr::FieldProj {
                    base: Box::new(bound_expr.clone()),
                    field: format!("_{i}"),
                };
                match p {
                    Pat::Var(n, _) => {
                        let _ = cx.push_var(&n.text);
                    }
                    _ => lower_pat_constraints(cx, p, proj, preds),
                }
            }
        }
        Pat::Record { fields, .. } => {
            for f in fields {
                if let PatRecordField::Field(n, opt) = f {
                    let proj = MetaExpr::FieldProj {
                        base: Box::new(bound_expr.clone()),
                        field: n.text.clone(),
                    };
                    match opt {
                        None => {
                            let _ = cx.push_var(&n.text);
                        }
                        Some(sub) => lower_pat_constraints(cx, sub, proj, preds),
                    }
                }
            }
        }
        Pat::As(n, inner, _) => {
            let _ = cx.push_var(&n.text);
            lower_pat_constraints(cx, inner, bound_expr, preds);
        }
        Pat::Unit(_) | Pat::List(..) | Pat::Cons(..) | Pat::Splice(..) => {}
    }
}

// ============================================================================
// The typed translation
// ============================================================================
//
// A rule body plans into a `RelPlan`, and in the same pass into an ordinary
// Cinch term the checker checks as a hidden definition of the rule's module.
// The term spells the relational skeleton with the primitives below, whose
// types are the specification's (`Table row -> Query row`, `Bool -> Query
// Unit`, `Table row -> row -> Rule`, ...); every closure site appears as
// `__meta-site 'siteN (\binders -> subterm)` applied to the binders, so the
// checker types the subterm in its context and compiles it into the closure
// the engine calls.

pub const PRIM_TABLE: &str = "__meta-table";
pub const PRIM_LATTICE: &str = "__meta-lattice";
pub const PRIM_SCAN: &str = "__meta-scan";
pub const PRIM_PROBE: &str = "__meta-probe";
pub const PRIM_EACH: &str = "__meta-each";
pub const PRIM_EMPTY: &str = "__meta-empty";
pub const PRIM_BIND: &str = "__meta-bind";
pub const PRIM_THEN: &str = "__meta-then";
pub const PRIM_PURE: &str = "__meta-pure";
pub const PRIM_GUARD: &str = "__meta-guard";
pub const PRIM_EQ: &str = "__meta-eq";
pub const PRIM_NE: &str = "__meta-ne";
pub const PRIM_INSERT: &str = "__meta-insert";
pub const PRIM_JOIN_CELL: &str = "__meta-join-cell";
pub const PRIM_REACH: &str = "__meta-reach";
pub const PRIM_SEED: &str = "__meta-seed";
pub const PRIM_ANY: &str = "__meta-any";
pub const PRIM_NONE: &str = "__meta-none";
pub const PRIM_COUNT: &str = "__meta-count";
pub const PRIM_GROUP_BY: &str = "__meta-group-by";
pub const PRIM_SORT_BY: &str = "__meta-sort-by";
pub const PRIM_TO_LIST: &str = "__meta-to-list";
pub const PRIM_WITNESS: &str = "__meta-shortest-witness";
pub const PRIM_LINT: &str = "__meta-lint";
pub const PRIM_LINT_HERE: &str = "__meta-lint-here";
pub const PRIM_RULE: &str = "__meta-rule";
pub const PRIM_SITE: &str = "__meta-site";

/// The symbol tag of closure site `site` in the typed translation.
pub fn site_tag(site: u32) -> String {
    format!("__meta-site{site}")
}

fn t_var(name: &str, span: Span) -> Term {
    Term::Var(VarPath { quals: Vec::new(), name: Name::new(name, span) })
}

fn t_prim(name: &str, args: Vec<Term>, span: Span) -> Term {
    Term::App(Box::new(t_var(name, span)), args, span)
}

fn t_annotated(term: Term, ty: Ty, span: Span) -> Term {
    Term::Ann(
        Box::new(term),
        Box::new(crate::ast::Type::Elaborated(Box::new(Scheme::mono(ty)), span)),
        span,
    )
}

/// One `do` statement of the typed translation, folded right to left into
/// nested binds once the block is planned.
enum TStmt {
    Bind(Pat, Term),
    Let(Pat, Term),
    Then(Term),
    Pure(Term),
}

fn fold_stmts(stmts: Vec<TStmt>, span: Span) -> Term {
    let mut acc: Option<Term> = None;
    for stmt in stmts.into_iter().rev() {
        acc = Some(match (stmt, acc) {
            (TStmt::Bind(pat, q), rest) => {
                let rest = rest.unwrap_or_else(|| match &pat {
                    Pat::Var(n, sp) => t_prim(PRIM_PURE, vec![t_var(&n.text, *sp)], span),
                    _ => t_prim(PRIM_PURE, vec![Term::Unit(span)], span),
                });
                t_prim(PRIM_BIND, vec![q, Term::Lam(vec![pat], Box::new(rest), span)], span)
            }
            (TStmt::Let(pat, e), rest) => {
                let rest = rest.unwrap_or_else(|| t_prim(PRIM_PURE, vec![Term::Unit(span)], span));
                Term::Let(vec![LocalDecl::Bind { pat, body: e, span }], Box::new(rest), span)
            }
            (TStmt::Then(s), None) => s,
            (TStmt::Then(s), Some(rest)) => t_prim(PRIM_THEN, vec![s, rest], span),
            (TStmt::Pure(e), None) => t_prim(PRIM_PURE, vec![e], span),
            (TStmt::Pure(e), Some(rest)) => {
                t_prim(PRIM_THEN, vec![t_prim(PRIM_PURE, vec![e], span), rest], span)
            }
        });
    }
    acc.unwrap_or_else(|| t_prim(PRIM_PURE, vec![Term::Unit(span)], span))
}

/// Every unqualified name `term` mentions, binder or not (field puns
/// included). A closure takes exactly the rule binders among them. A
/// quotation's splices count, in a type or signature as anywhere else:
/// `quote-decls { f: Int -> $(field.field_type) }` reads `field`.
fn mentioned_names(term: &Term) -> HashSet<String> {
    let mut out = HashSet::new();
    mention_names(term, &mut out);
    out
}

#[crate::grows_stack]
fn mention_names(term: &Term, out: &mut HashSet<String>) {
    let mut holes = Vec::new();
    let _ = crate::syntax::walk_term(term, &mut |t| {
        match t {
            Term::Var(vp) if vp.quals.is_empty() => {
                out.insert(vp.name.text.clone());
            }
            Term::Record { fields, .. } => {
                for f in fields {
                    if let RecordFieldInit::Field { path, value: None, .. } = f {
                        if let [OpticSeg::Field(n)] = path.as_slice() {
                            out.insert(n.text.clone());
                        }
                    }
                }
            }
            Term::QuoteBlock { body, .. } => match body.clone() {
                QuoteBody::Decls(mut decls) => crate::ast::collect_decl_template_holes(&mut decls, &mut holes),
                QuoteBody::Type(mut ty) => crate::ast::collect_type_holes(&mut ty, &mut holes),
                QuoteBody::Instance(mut inst) => crate::ast::collect_inst_holes(&mut inst, &mut holes),
                QuoteBody::Value(mut tm) => crate::ast::collect_template_holes(&mut tm, &mut holes),
            },
            _ => {}
        }
        Ok(())
    });
    for hole in holes {
        match hole {
            HoleExpr::Term(t) | HoleExpr::Slot { body: t, .. } => mention_names(&t, out),
            HoleExpr::Macro { .. } => {}
        }
    }
}

/// The head of an application spine with its arguments: `f` for `f a b`,
/// and a bare variable with no arguments.
fn head_name(term: &Term) -> Option<(&VarPath, &[Term], Span)> {
    match peel_parens(term) {
        Term::App(head, args, span) => match head.as_ref() {
            Term::Var(vp) => Some((vp, args.as_slice(), *span)),
            _ => None,
        },
        Term::Var(vp) => Some((vp, &[], vp.span())),
        _ => None,
    }
}

fn var_path_text(vp: &VarPath) -> String {
    vp.quals
        .iter()
        .map(|q| q.text.as_str())
        .chain(std::iter::once(vp.name.text.as_str()))
        .collect::<Vec<_>>()
        .join("/")
}

impl<'a> LowerCx<'a> {
    /// The typed translation of a table reference: `__meta-table` at the
    /// table's `Table row` type.
    fn t_table(&self, tid: TableId, span: Span) -> Term {
        let var = t_var(PRIM_TABLE, span);
        match self.typing.and_then(|t| t.row_typing(tid)) {
            Some(row) => t_annotated(var, Ty::Adt("Table".into(), vec![row.ty]), span),
            None => var,
        }
    }

    /// The typed translation of a lattice reference: `__meta-lattice` at
    /// the lattice's `Lat key value` type.
    fn t_lattice(&self, tid: TableId, span: Span) -> Term {
        let var = t_var(PRIM_LATTICE, span);
        match self.typing.and_then(|t| t.row_typing(tid)) {
            Some(RowTyping { key: Some(k), value: Some(v), .. }) => {
                t_annotated(var, Ty::Adt("Lat".into(), vec![k, v]), span)
            }
            _ => var,
        }
    }

    /// Move the relational lets lifted out of closure sites onto `plan`, in
    /// order, and their typed bindings onto `tstmts`.
    fn flush_pending(&mut self, plan: &mut RelPlan, tstmts: &mut Vec<TStmt>) {
        for (name, bind, expr, typed) in self.pending.drain(..) {
            let input = std::mem::replace(plan, RelPlan::Empty);
            *plan = RelPlan::Let { input: Box::new(input), bind, expr };
            let span = typed.span();
            tstmts.push(TStmt::Let(Pat::Var(Name::new(name, span), span), typed));
        }
    }
}

/// `l op r` for an equality operator whose operands are both fast.
fn lower_fast_eq(cx: &LowerCx<'_>, op: &str, l: &Term, r: &Term, span: Span) -> Option<(MetaExpr, Term)> {
    let (op, prim) = match op {
        "==" => (MetaBinOp::Eq, PRIM_EQ),
        "/=" | "!=" => (MetaBinOp::Ne, PRIM_NE),
        _ => return None,
    };
    let (l, tl) = lower_fast(cx, l)?;
    let (r, tr) = lower_fast(cx, r)?;
    Some((MetaExpr::BinOp { op, lhs: Box::new(l), rhs: Box::new(r) }, t_prim(prim, vec![tl, tr], span)))
}

/// The planner's own part of an expression: a binder, a literal, a field of
/// a row, a tuple of those, or `==`/`/=` between them. These run without
/// leaving the engine and are what join lifting reads; `None` for anything
/// else, which becomes a closure.
#[crate::grows_stack]
fn lower_fast(cx: &LowerCx<'_>, term: &Term) -> Option<(MetaExpr, Term)> {
    let term = peel_parens(term);
    match term {
        Term::Unit(_) => Some((MetaExpr::LitUnit, term.clone())),
        Term::Int(s, _) => s.parse::<i128>().ok().map(|n| (MetaExpr::LitInt(n), term.clone())),
        Term::Str(s, _) => Some((MetaExpr::LitStr(s.clone()), term.clone())),
        Term::Sym(s, _) => Some((MetaExpr::LitSym(s.clone()), term.clone())),
        Term::Var(vp) if vp.quals.is_empty() => {
            if let Some(v) = cx.lookup_var(&vp.name.text) {
                return Some((MetaExpr::Var(v), term.clone()));
            }
            match vp.name.text.as_str() {
                "True" => Some((MetaExpr::LitBool(true), term.clone())),
                "False" => Some((MetaExpr::LitBool(false), term.clone())),
                _ => None,
            }
        }
        Term::Con(cp) => match cp.parts().as_slice() {
            ["True"] => Some((MetaExpr::LitBool(true), term.clone())),
            ["False"] => Some((MetaExpr::LitBool(false), term.clone())),
            _ => None,
        },
        Term::Proj(base, field, span) => {
            let (b, tb) = lower_fast(cx, base)?;
            if !matches!(b, MetaExpr::Var(_) | MetaExpr::FieldProj { .. }) {
                return None;
            }
            Some((
                MetaExpr::FieldProj { base: Box::new(b), field: field.text.clone() },
                Term::Proj(Box::new(tb), field.clone(), *span),
            ))
        }
        Term::App(head, args, span) if args.len() == 2 => {
            let Term::Var(vp) = head.as_ref() else { return None };
            if !vp.quals.is_empty() || cx.lookup_var(&vp.name.text).is_some() {
                return None;
            }
            lower_fast_eq(cx, &vp.name.text, &args[0], &args[1], *span)
        }
        Term::Infix(terms, ops, span) if terms.len() == 2 && ops.len() == 1 => {
            if cx.lookup_var(&ops[0].text).is_some() {
                return None;
            }
            lower_fast_eq(cx, &ops[0].text, &terms[0], &terms[1], *span)
        }
        Term::Tuple(xs, span) if xs.len() >= 2 => {
            let mut out = Vec::with_capacity(xs.len());
            let mut typed = Vec::with_capacity(xs.len());
            for x in xs {
                let (e, t) = lower_fast(cx, x)?;
                out.push(e);
                typed.push(t);
            }
            Some((MetaExpr::Tuple(out), Term::Tuple(typed, *span)))
        }
        _ => None,
    }
}

/// Lower an expression position: the planner's fast path, a relational
/// read (an aggregate or an inlined query function), an indexable
/// equality, or a closure site.
#[crate::grows_stack]
fn lower_expr(cx: &mut LowerCx<'_>, term: &Term) -> Result<(MetaExpr, Term), PlanError> {
    let term = peel_parens(term);
    if let Some(branch) = static_scope_branch(cx, term)? {
        return lower_expr(cx, branch);
    }
    if let Some(fast) = lower_fast(cx, term) {
        return Ok(fast);
    }
    if let Some(read) = lower_relational(cx, term)? {
        return Ok(read);
    }
    if let Some(eq) = lower_indexable_eq(cx, term)? {
        return Ok(eq);
    }
    lower_site(cx, term)
}

/// A relational read in an expression position: an aggregate, or a call of
/// a function whose body is one.
#[crate::grows_stack]
fn lower_relational(cx: &mut LowerCx<'_>, term: &Term) -> Result<Option<(MetaExpr, Term)>, PlanError> {
    if let Some(agg) = lower_aggregate(cx, term)? {
        return Ok(Some(agg));
    }
    inline_expr_fn(cx, term)
}

/// `x.f == e` or `x.f /= e` (either way round) where `e` reads no rule
/// binder: the binder side stays the planner's and `e` becomes a closure
/// site without parameters, which the checker folds to a constant once
/// the rule is checked. The equality stays one the planner can index and
/// join on, whatever Cinch code computes its constant side.
#[crate::grows_stack]
fn lower_indexable_eq(cx: &mut LowerCx<'_>, term: &Term) -> Result<Option<(MetaExpr, Term)>, PlanError> {
    let (op, l, r, span) = match peel_parens(term) {
        Term::App(head, args, span) if args.len() == 2 => match head.as_ref() {
            Term::Var(vp) if vp.quals.is_empty() => (vp.name.text.as_str(), &args[0], &args[1], *span),
            _ => return Ok(None),
        },
        Term::Infix(terms, ops, span) if terms.len() == 2 && ops.len() == 1 => {
            (ops[0].text.as_str(), &terms[0], &terms[1], *span)
        }
        _ => return Ok(None),
    };
    let (bop, prim) = match op {
        "==" => (MetaBinOp::Eq, PRIM_EQ),
        "/=" | "!=" => (MetaBinOp::Ne, PRIM_NE),
        _ => return Ok(None),
    };
    if cx.lookup_var(op).is_some() {
        return Ok(None);
    }
    let binder_side = |t: &Term| {
        lower_fast(cx, t).filter(|(e, _)| matches!(e, MetaExpr::Var(_) | MetaExpr::FieldProj { .. }))
    };
    let closed = |t: &Term| mentioned_names(t).iter().all(|n| cx.lookup_var(n).is_none());
    let (fast, other, fast_left) = match (binder_side(l), binder_side(r)) {
        (Some(f), None) if closed(r) => (f, r, true),
        (None, Some(f)) if closed(l) => (f, l, false),
        _ => return Ok(None),
    };
    let (site, typed_site) = lower_site(cx, other)?;
    let ((le, lt), (re, rt)) = if fast_left { (fast, (site, typed_site)) } else { ((site, typed_site), fast) };
    Ok(Some((MetaExpr::BinOp { op: bop, lhs: Box::new(le), rhs: Box::new(re) }, t_prim(prim, vec![lt, rt], span))))
}

/// `any? q`, `none? q`, `count q` and `shortest-witness`: relational
/// reads in an expression position.
#[crate::grows_stack]
fn lower_aggregate(cx: &mut LowerCx<'_>, term: &Term) -> Result<Option<(MetaExpr, Term)>, PlanError> {
    let Term::App(head, args, span) = peel_parens(term) else {
        return Ok(None);
    };
    let Term::Var(vp) = head.as_ref() else {
        return Ok(None);
    };
    if !vp.quals.is_empty() || cx.lookup_var(&vp.name.text).is_some() {
        return Ok(None);
    }
    let span = *span;
    let out = match (vp.name.text.as_str(), args.len()) {
        ("any?", 1) => {
            let (p, q) = lower_query_term(cx, &args[0], RelPlan::UnitRow, EdgePolarity::Positive, "any?")?;
            (MetaExpr::Any(Box::new(p)), t_prim(PRIM_ANY, vec![q], span))
        }
        ("none?", 1) => {
            let (p, q) = lower_query_term(cx, &args[0], RelPlan::UnitRow, EdgePolarity::Negative, "none?")?;
            (MetaExpr::None(Box::new(p)), t_prim(PRIM_NONE, vec![q], span))
        }
        ("count", 1) => {
            let (p, q) = lower_query_term(cx, &args[0], RelPlan::UnitRow, EdgePolarity::Negative, "count")?;
            (MetaExpr::Count(Box::new(p)), t_prim(PRIM_COUNT, vec![q], span))
        }
        ("shortest-witness", 1 | 2) => {
            let (tid, _, row, typed_row) = lower_witness_target(cx, args, span)?;
            (
                MetaExpr::ShortestWitness { table: tid, row_expr: Box::new(row) },
                t_prim(PRIM_WITNESS, vec![cx.t_table(tid, span), typed_row], span),
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(out))
}

/// The table and target row of `shortest-witness T row` or of the keyed
/// form `shortest-witness (T { k = v, ... })`.
fn lower_witness_target(
    cx: &mut LowerCx<'_>,
    args: &[Term],
    span: Span,
) -> Result<(TableId, MetaScope, MetaExpr, Term), PlanError> {
    let not_a_table = || PlanError {
        span,
        message: "`shortest-witness` first argument must name a meta table".into(),
    };
    let (tid, scope) = cx.resolve_table_term(&args[0]).ok_or_else(not_a_table)?;
    cx.reads.push((tid, EdgePolarity::Negative, span, "shortest-witness".into()));
    let (row, typed) = if args.len() == 2 {
        lower_expr(cx, &args[1])?
    } else {
        match peel_parens(&args[0]) {
            Term::TableQuery { table, kind: TableQueryKind::Keyed(fields), span: rspan } => {
                lower_row(cx, tid, &table.path, fields, *rspan)?
            }
            Term::Record { con: Some(cp), spread: None, fields, span: rspan } => {
                lower_row(cx, tid, cp, fields, *rspan)?
            }
            _ => return Err(not_a_table()),
        }
    };
    Ok((tid, scope, row, typed))
}

/// A row literal `T { f = e, ... }` naming table `tid`: each field is a
/// planner value or a closure, and the typed translation builds the
/// table's row record.
#[crate::grows_stack]
fn lower_row(
    cx: &mut LowerCx<'_>,
    tid: TableId,
    con: &ConPath,
    fields: &[RecordFieldInit],
    span: Span,
) -> Result<(MetaExpr, Term), PlanError> {
    let mut out = Vec::with_capacity(fields.len());
    let mut typed = Vec::with_capacity(fields.len());
    for f in fields {
        let RecordFieldInit::Field { path, value, span: fspan } = f else {
            return Err(PlanError {
                span: f.span(),
                message: "a row literal names each field; a `$(#fields ...)` splice cannot build a table row".into(),
            });
        };
        let [OpticSeg::Field(fname)] = path.as_slice() else {
            return Err(PlanError {
                span: *fspan,
                message: "a row literal sets fields by name (`field = value`)".into(),
            });
        };
        let (e, t) = match value {
            Some(v) => lower_expr(cx, v)?,
            None => lower_expr(cx, &Term::Var(VarPath { quals: Vec::new(), name: fname.clone() }))?,
        };
        out.push((fname.text.clone(), e));
        typed.push(RecordFieldInit::Field { path: path.clone(), value: Some(t), span: *fspan });
    }
    let typed_con = match cx.typing.and_then(|t| t.row_typing(tid)).and_then(|r| r.ctor) {
        Some(ctor) => ConPath { segments: vec![Name::new(ctor, con.span())] },
        None => con.clone(),
    };
    Ok((
        MetaExpr::Record { ctor: Some(con.parts().join("/")), fields: out },
        Term::Record { con: Some(typed_con), spread: None, fields: typed, span },
    ))
}

/// Lift the relational reads of a closure site (`count q` inside `1 +
/// count q`, or a call of a function whose body aggregates) into
/// relational lets the closure takes as binders. Binding forms are not
/// entered: an aggregate under a lambda depends on its parameter and stays
/// ordinary code.
#[crate::grows_stack]
fn lift_aggregates(cx: &mut LowerCx<'_>, term: &mut Term) -> Result<(), PlanError> {
    if let Some((expr, typed)) = lower_relational(cx, term)? {
        let name = format!("__meta-agg{}", cx.agg_counter);
        cx.agg_counter += 1;
        let bind = cx.push_var(&name);
        let span = term.span();
        cx.pending.push((name.clone(), bind, expr, typed));
        *term = t_var(&name, span);
        return Ok(());
    }
    match term {
        Term::App(head, args, _) => {
            lift_aggregates(cx, head)?;
            for a in args {
                lift_aggregates(cx, a)?;
            }
        }
        Term::Tuple(xs, _) | Term::List(xs, _) => {
            for x in xs {
                lift_aggregates(cx, x)?;
            }
        }
        Term::Record { spread, fields, .. } => {
            if let Some(s) = spread {
                lift_aggregates(cx, s)?;
            }
            for f in fields {
                if let RecordFieldInit::Field { value: Some(v), .. } = f {
                    lift_aggregates(cx, v)?;
                }
            }
        }
        Term::If { cond, then, els, .. } => {
            lift_aggregates(cx, cond)?;
            lift_aggregates(cx, then)?;
            lift_aggregates(cx, els)?;
        }
        Term::Proj(base, _, _) | Term::Ann(base, _, _) | Term::Neg(base, _) => {
            lift_aggregates(cx, base)?;
        }
        _ => {}
    }
    Ok(())
}

/// A closure site: the subterm runs as compiled Cinch code over the rule
/// binders it mentions.
#[crate::grows_stack]
fn lower_site(cx: &mut LowerCx<'_>, term: &Term) -> Result<(MetaExpr, Term), PlanError> {
    let span = term.span();
    let mut body = term.clone();
    lift_aggregates(cx, &mut body)?;
    let mentioned = mentioned_names(&body);
    let mut seen = HashSet::new();
    let mut params: Vec<(String, VarId)> = Vec::new();
    for (name, vid) in cx.env.iter().rev() {
        if mentioned.contains(name.as_str()) && seen.insert(name.clone()) {
            params.push((name.clone(), *vid));
        }
    }
    params.reverse();
    let site = cx.site_base + cx.sites.len() as u32;
    cx.sites.push(ClosureSite {
        span,
        params: params.iter().map(|(n, _)| n.clone()).collect(),
        module: cx.module.clone(),
    });
    let (lam_params, applied): (Vec<Pat>, Vec<Term>) = if params.is_empty() {
        (vec![Pat::Wild(span)], vec![Term::Unit(span)])
    } else {
        params
            .iter()
            .map(|(n, _)| (Pat::Var(Name::new(n.clone(), span), span), t_var(n, span)))
            .unzip()
    };
    let marker = t_prim(
        PRIM_SITE,
        vec![Term::Sym(site_tag(site), span), Term::Lam(lam_params, Box::new(body), span)],
        span,
    );
    Ok((
        MetaExpr::Closure { site, args: params.into_iter().map(|(_, v)| v).collect() },
        Term::App(Box::new(marker), applied, span),
    ))
}

/// The key function of `group-by k q` / `sort-by k q` over the sub-query's
/// projected row `row`, and its typed translation as a function. A field
/// section `(.f)` or `(.f.g)` names the row's field, so its key is that
/// field of the row (a planner projection, no code to run); any other key
/// is a function applied to the row, run as a closure.
#[crate::grows_stack]
fn lower_key_fn(cx: &mut LowerCx<'_>, key: &Term, row: VarId) -> Result<(MetaExpr, Term), PlanError> {
    const ROW: &str = "__meta-key-row";
    let span = key.span();
    let fields: Option<Vec<&Name>> = match peel_parens(key) {
        Term::Optic(segs, _) if !segs.is_empty() => segs
            .iter()
            .map(|s| match s {
                OpticSeg::Field(n) => Some(n),
                _ => None,
            })
            .collect(),
        _ => None,
    };
    let applied = match (fields, peel_parens(key)) {
        (Some(names), _) => names
            .into_iter()
            .fold(t_var(ROW, span), |base, n| Term::Proj(Box::new(base), n.clone(), span)),
        // `\r -> e` applied to the row is `let r = row in e`, so `r` has the
        // row's type before `e` reads its fields.
        (None, Term::Lam(pats, body, lspan)) if pats.len() == 1 => Term::Let(
            vec![LocalDecl::Bind { pat: pats[0].clone(), body: t_var(ROW, span), span: *lspan }],
            body.clone(),
            *lspan,
        ),
        (None, _) => Term::App(Box::new(key.clone()), vec![t_var(ROW, span)], span),
    };
    cx.env.push((ROW.to_string(), row));
    let lowered = lower_expr(cx, &applied);
    cx.env.pop();
    let (expr, typed) = lowered?;
    Ok((expr, Term::Lam(vec![Pat::Var(Name::new(ROW, span), span)], Box::new(typed), span)))
}

/// Plan the scan of `tid` bound to `bind` with the keyed probe `fields`
/// (`T { k = e, ... }`), and the typed equalities the probe stands for.
/// The scan joins onto `input`, so a key can read the variables `input`
/// binds (the parameters of an inlined query function).
#[crate::grows_stack]
fn lower_keyed_scan_filters(
    cx: &mut LowerCx<'_>,
    input: RelPlan,
    tid: TableId,
    scope: MetaScope,
    bind: VarId,
    bind_name: &str,
    fields: &[RecordFieldInit],
) -> Result<(RelPlan, Vec<Term>), PlanError> {
    let mut plan = join_plan(
        input,
        RelPlan::Scan { table: tid, scope, delta: false, bind, filters: Vec::new(), used_cols: Vec::new() },
    );
    let mut typed = Vec::new();
    for (pred, cond) in lower_keyed_preds(cx, bind, bind_name, fields)? {
        plan = RelPlan::Filter { input: Box::new(plan), pred };
        typed.push(cond);
    }
    Ok((plan, typed))
}

/// The equality predicates of a keyed probe `T { k = e, ... }` over the row
/// bound to `bind`, with their typed translations.
#[crate::grows_stack]
fn lower_keyed_preds(
    cx: &mut LowerCx<'_>,
    bind: VarId,
    bind_name: &str,
    fields: &[RecordFieldInit],
) -> Result<Vec<(MetaExpr, Term)>, PlanError> {
    let mut out = Vec::new();
    for f in fields {
        let RecordFieldInit::Field { path, value, span } = f else {
            return Err(PlanError {
                span: f.span(),
                message: "a keyed lookup names each key column; a splice cannot".into(),
            });
        };
        let Some(OpticSeg::Field(col)) = path.last() else { continue };
        let (rhs, trhs) = match value {
            Some(v) => lower_expr(cx, v)?,
            None => lower_expr(cx, &Term::Var(VarPath { quals: Vec::new(), name: col.clone() }))?,
        };
        let pred = MetaExpr::BinOp {
            op: MetaBinOp::Eq,
            lhs: Box::new(MetaExpr::FieldProj {
                base: Box::new(MetaExpr::Var(bind)),
                field: col.text.clone(),
            }),
            rhs: Box::new(rhs),
        };
        let cond = t_prim(
            PRIM_EQ,
            vec![Term::Proj(Box::new(t_var(bind_name, *span)), col.clone(), *span), trhs],
            *span,
        );
        out.push((pred, cond));
    }
    Ok(out)
}

/// The typed form of a keyed draw: a scan whose rows pass the key guard.
fn t_keyed(cx: &LowerCx<'_>, tid: TableId, bind_name: &str, conds: Vec<Term>, span: Span) -> Term {
    let rest = conds.into_iter().rev().fold(
        t_prim(PRIM_PURE, vec![t_var(bind_name, span)], span),
        |rest, cond| t_prim(PRIM_THEN, vec![t_prim(PRIM_GUARD, vec![cond], span), rest], span),
    );
    t_prim(
        PRIM_BIND,
        vec![
            t_prim(PRIM_SCAN, vec![cx.t_table(tid, span)], span),
            Term::Lam(vec![Pat::Var(Name::new(bind_name, span), span)], Box::new(rest), span),
        ],
        span,
    )
}

/// The scan's binder spelling in the typed translation, for a binder the
/// source does not name.
const ROW_BINDER: &str = "__meta-row";

/// The query function `term` calls (`f a1 .. an`), with its name, its
/// arguments and the call's span; `None` when `term` calls anything else.
/// A call that is not saturated, or that reaches a function already being
/// inlined, is refused: a rule inlines a query function as a view, which
/// is a whole call and cannot recurse.
fn query_fn_call<'t>(
    cx: &LowerCx<'_>,
    term: &'t Term,
) -> Result<Option<(String, QueryFn, &'t [Term], Span)>, PlanError> {
    let Some((vp, args, span)) = head_name(term) else {
        return Ok(None);
    };
    let name = if let Some(binding) = vp.name.resolved_binding() {
        format!("{}.{}", binding.module(), binding.name())
    } else {
        if vp.quals.is_empty() && cx.lookup_var(&vp.name.text).is_some() {
            return Ok(None);
        }
        var_path_text(vp)
    };
    let Some(f) = cx.typing.and_then(|typing| typing.query_fn(&cx.module, &name)) else {
        return Ok(None);
    };
    if f.params.len() != args.len() {
        return Err(PlanError {
            span,
            message: format!(
                "query function `{name}` takes {} argument(s) and is applied to {}: a rule inlines only a saturated call",
                f.params.len(),
                args.len()
            ),
        });
    }
    if cx.inlining.iter().any(|n| *n == name) {
        return Err(PlanError {
            span,
            message: format!(
                "query function `{name}` reaches itself: a rule inlines a query function as a view, and a view cannot be recursive"
            ),
        });
    }
    Ok(Some((name, f, args, span)))
}

/// `let p1 = e1 in .. let pn = en in body` in the typed translation.
fn t_lets(lets: Vec<(String, Term)>, body: Term, span: Span) -> Term {
    lets.into_iter().rev().fold(body, |rest, (p, t)| {
        Term::Let(
            vec![LocalDecl::Bind { pat: Pat::Var(Name::new(p, span), span), body: t, span }],
            Box::new(rest),
            span,
        )
    })
}

/// The scope a query function's argument names when it is a constant the
/// planner can read: `local`, `package` or `world` (the `meta/compiler`
/// values), a `Local`, `Package` or `World` constructor, or a parameter of
/// the function being inlined that was itself passed one.
fn static_scope_arg(cx: &LowerCx<'_>, term: &Term) -> Option<MetaScope> {
    let scope_of = |name: &str| match name {
        "local" | "Local" => Some(MetaScope::Local),
        "package" | "Package" => Some(MetaScope::Package),
        "world" | "World" => Some(MetaScope::World),
        _ => None,
    };
    match peel_parens(term) {
        Term::Var(vp) => {
            let name = vp.name.text.as_str();
            if vp.quals.is_empty() {
                if let Some(&(_, scope)) = cx.static_scopes.iter().rev().find(|(p, _)| p == name) {
                    return Some(scope);
                }
                if cx.lookup_var(name).is_some() {
                    return None;
                }
            }
            scope_of(name).filter(|_| !name.starts_with(char::is_uppercase))
        }
        Term::Con(cp) => cp.segments.last().and_then(|s| scope_of(&s.text)).filter(|_| {
            cp.segments.last().is_some_and(|s| s.text.starts_with(char::is_uppercase))
        }),
        _ => None,
    }
}

/// The branch a `case scope of ...` takes when `scope` is a parameter the
/// call passed a scope constant: the arm whose constructor is that scope,
/// or a wildcard arm. A query function that reads a table at its caller's
/// scope dispatches this way, and the rule plans only the branch it reads.
fn static_scope_branch<'t>(cx: &LowerCx<'_>, term: &'t Term) -> Result<Option<&'t Term>, PlanError> {
    let Term::Case(scrut, alts, span) = term else {
        return Ok(None);
    };
    let Term::Var(vp) = peel_parens(scrut) else {
        return Ok(None);
    };
    if !vp.quals.is_empty() {
        return Ok(None);
    }
    let Some(&(_, scope)) = cx.static_scopes.iter().rev().find(|(p, _)| *p == vp.name.text) else {
        return Ok(None);
    };
    let ctor = match scope {
        MetaScope::Local => "Local",
        MetaScope::Package => "Package",
        MetaScope::World => "World",
    };
    for alt in alts {
        let Some(arm) = alt.as_arm() else { continue };
        let matches = match &arm.pat {
            Pat::Wild(_) => true,
            Pat::Con(cp, args, _) => args.is_empty() && cp.segments.last().is_some_and(|s| s.text == ctor),
            _ => false,
        };
        if matches && arm.guard.is_none() {
            return Ok(Some(&arm.body));
        }
    }
    Err(PlanError { span: *span, message: format!("no arm of this `case` reads the scope `{}`", scope.as_str()) })
}

/// The scope constants a query function call passes, by parameter name.
fn static_scope_params(cx: &LowerCx<'_>, params: &[String], args: &[Term]) -> Vec<(String, MetaScope)> {
    params
        .iter()
        .zip(args)
        .filter_map(|(p, a)| static_scope_arg(cx, a).map(|s| (p.clone(), s)))
        .collect()
}

/// Inline a call of a function whose body computes a value from relations
/// (`n-ctors 'Shape` where `n-ctors t = count (ctors-of package t)`) in an
/// expression position. Only a rule reads relations, so the body cannot
/// run as ordinary code: its parameters bind the argument values as
/// relational lets lifted before the statement, and the body lowers as an
/// expression over them. In the typed translation each parameter is a
/// `let` over its lifted argument, around the body and around every read
/// the body lifts in turn, so the parameter names never reach the rule's
/// own scope.
#[crate::grows_stack]
fn inline_expr_fn(cx: &mut LowerCx<'_>, term: &Term) -> Result<Option<(MetaExpr, Term)>, PlanError> {
    let Some((name, f, args, span)) = query_fn_call(cx, term)? else {
        return Ok(None);
    };
    if f.returns_query {
        return Ok(None);
    }
    let statics = static_scope_params(cx, &f.params, args);
    let mut bound = Vec::with_capacity(args.len());
    let mut lets = Vec::with_capacity(args.len());
    for (p, a) in f.params.iter().zip(args) {
        let (e, t) = lower_expr(cx, a)?;
        let arg = format!("__meta-arg{}", cx.agg_counter);
        cx.agg_counter += 1;
        let v = cx.fresh_var(p);
        cx.pending.push((arg.clone(), v, e, t));
        bound.push((p.clone(), v));
        lets.push((p.clone(), t_var(&arg, span)));
    }
    let mark = cx.pending.len();
    let saved_env = std::mem::replace(&mut cx.env, bound);
    let saved_statics = std::mem::replace(&mut cx.static_scopes, statics);
    let saved_module = std::mem::replace(&mut cx.module, f.module);
    cx.inlining.push(name);
    let lowered = lower_expr(cx, &f.body);
    cx.inlining.pop();
    cx.static_scopes = saved_statics;
    cx.module = saved_module;
    cx.env = saved_env;
    let (expr, typed_body) = lowered?;
    for entry in &mut cx.pending[mark..] {
        let typed = std::mem::replace(&mut entry.3, Term::Unit(span));
        entry.3 = t_lets(lets.clone(), typed, span);
    }
    Ok(Some((expr, t_lets(lets, typed_body, span))))
}

/// Inline a query function call (`f a1 .. an` where `f`'s result is a
/// `Query`) into the sub-query position it appears in: its parameters bind
/// the argument values as relational lets, and its body plans as a
/// sub-query over them, so the call keeps its row shape and composes with
/// aggregates.
#[crate::grows_stack]
fn inline_query_fn(
    cx: &mut LowerCx<'_>,
    term: &Term,
    input: &RelPlan,
    polarity: EdgePolarity,
    op_label: &str,
) -> Result<Option<(RelPlan, Term)>, PlanError> {
    let Some((name, f, args, span)) = query_fn_call(cx, term)? else {
        return Ok(None);
    };
    let statics = static_scope_params(cx, &f.params, args);
    let mut plan = input.clone();
    let mut lets = Vec::new();
    let mut bound = Vec::new();
    for (p, a) in f.params.iter().zip(args) {
        let (e, t) = lower_expr(cx, a)?;
        let v = cx.fresh_var(p);
        plan = RelPlan::Let { input: Box::new(plan), bind: v, expr: e };
        lets.push((p.clone(), t));
        bound.push((p.clone(), v));
    }
    let saved_env = std::mem::replace(&mut cx.env, bound);
    let saved_statics = std::mem::replace(&mut cx.static_scopes, statics);
    let saved_module = std::mem::replace(&mut cx.module, f.module);
    cx.inlining.push(name);
    let lowered = lower_query_term(cx, &f.body, plan.clone(), polarity, op_label);
    cx.inlining.pop();
    cx.static_scopes = saved_statics;
    cx.module = saved_module;
    cx.env = saved_env;
    let (mut sub, typed_body) = lowered?;
    // A scan ignores its input, so the input and the parameters must stay
    // joined in.
    let mut input_vars = Vec::new();
    collect_bound_vars(&plan, &mut input_vars);
    if let Some(first) = input_vars.first() {
        let mut vars = Vec::new();
        collect_bound_vars(&sub, &mut vars);
        if !vars.contains(first) {
            sub = RelPlan::CrossJoin { left: Box::new(plan), right: Box::new(sub) };
        }
    }
    let typed = lets.into_iter().rev().fold(typed_body, |rest, (p, t)| {
        Term::Let(
            vec![LocalDecl::Bind { pat: Pat::Var(Name::new(p, span), span), body: t, span }],
            Box::new(rest),
            span,
        )
    });
    Ok(Some((sub, typed)))
}

#[crate::grows_stack]
fn lower_query_term(
    cx: &mut LowerCx<'_>,
    term: &Term,
    input: RelPlan,
    polarity: EdgePolarity,
    op_label: &str,
) -> Result<(RelPlan, Term), PlanError> {
    let term = peel_parens(term);
    if let Some(branch) = static_scope_branch(cx, term)? {
        return lower_query_term(cx, branch, input, polarity, op_label);
    }
    match term {
        Term::Do { stmts, span, .. } => lower_do_stmts(cx, stmts, input, *span),
        Term::TableQuery { table, kind, span } => {
            let (tid, scope) = cx.resolve_table_ref(table)?;
            cx.reads.push((tid, polarity, *span, op_label.to_string()));
            match kind {
                TableQueryKind::Keyed(fields) => {
                    let bind = cx.fresh_var("row");
                    let (plan, conds) = lower_keyed_scan_filters(cx, input, tid, scope, bind, ROW_BINDER, fields)?;
                    Ok((plan, t_keyed(cx, tid, ROW_BINDER, conds, *span)))
                }
                TableQueryKind::LatticeIndex(keys) => {
                    let bind = cx.fresh_var("cell");
                    let (key_exprs, typed_key) = lower_lattice_keys(cx, keys, *span)?;
                    Ok((
                        RelPlan::LatticeProbe { table: tid, scope, key_exprs, bind },
                        t_prim(PRIM_PROBE, vec![cx.t_lattice(tid, *span), typed_key], *span),
                    ))
                }
            }
        }
        Term::Record { con: Some(cp), spread: None, fields, span } => {
            if let Some((tid, scope)) = cx.resolve_con_path_table(cp) {
                cx.reads.push((tid, polarity, *span, op_label.to_string()));
                let bind = cx.fresh_var("row");
                let (plan, conds) = lower_keyed_scan_filters(cx, input, tid, scope, bind, ROW_BINDER, fields)?;
                Ok((plan, t_keyed(cx, tid, ROW_BINDER, conds, *span)))
            } else if let Some(err) = unknown_qualified_table(cp) {
                Err(err)
            } else {
                Ok((RelPlan::Empty, t_var(PRIM_EMPTY, *span)))
            }
        }
        Term::Con(_) | Term::Var(_) => {
            let bound = matches!(term, Term::Var(vp) if vp.quals.is_empty() && cx.lookup_var(&vp.name.text).is_some());
            if !bound {
                if let Some((tid, scope)) = cx.resolve_table_term(term) {
                    cx.reads.push((tid, polarity, term.span(), op_label.to_string()));
                    let bind = cx.fresh_var("row");
                    return Ok((
                        RelPlan::Scan { table: tid, scope, delta: false, bind, filters: Vec::new(), used_cols: Vec::new() },
                        t_prim(PRIM_SCAN, vec![cx.t_table(tid, term.span())], term.span()),
                    ));
                }
                if matches!(term, Term::Con(_)) {
                    return Ok((RelPlan::Empty, t_var(PRIM_EMPTY, term.span())));
                }
                if let Some(inlined) = inline_query_fn(cx, term, &input, polarity, op_label)? {
                    return Ok(inlined);
                }
            }
            let (expr, typed) = lower_expr(cx, term)?;
            let bind = cx.fresh_var("val");
            Ok((
                RelPlan::FlatMap { input: Box::new(input), expr, bind },
                t_prim(PRIM_EACH, vec![typed], term.span()),
            ))
        }
        _ => {
            if let Some(inlined) = inline_query_fn(cx, term, &input, polarity, op_label)? {
                return Ok(inlined);
            }
            let (expr, typed) = lower_expr(cx, term)?;
            let bind = cx.fresh_var("item");
            Ok((
                RelPlan::FlatMap { input: Box::new(input), expr, bind },
                t_prim(PRIM_EACH, vec![typed], term.span()),
            ))
        }
    }
}

/// The key of a lattice probe `L[k1, ..]`: one planner value per key
/// column, typed as the key (a tuple for several columns).
fn lower_lattice_keys(
    cx: &mut LowerCx<'_>,
    keys: &[Term],
    span: Span,
) -> Result<(Vec<MetaExpr>, Term), PlanError> {
    let mut exprs = Vec::with_capacity(keys.len());
    let mut typed = Vec::with_capacity(keys.len());
    for k in keys {
        let (e, t) = lower_expr(cx, k)?;
        exprs.push(e);
        typed.push(t);
    }
    let typed_key = match typed.len() {
        0 => Term::Unit(span),
        1 => typed.pop().unwrap(),
        _ => Term::Tuple(typed, span),
    };
    Ok((exprs, typed_key))
}

/// The error for a draw from `plug/T { .. }` when no table of that
/// qualified name is in scope (a plugin module the program does not
/// contain, or a misspelled table): the row type of an unknown table is
/// unknown, so the rule cannot type, and the error names the table at its
/// position. `None` for an unqualified name.
fn unknown_qualified_table(cp: &ConPath) -> Option<PlanError> {
    let parts = cp.parts();
    (parts.len() > 1).then(|| PlanError {
        span: cp.span(),
        message: format!(
            "unknown table `{}`: no meta table or lattice of that name is in scope",
            parts.join("/")
        ),
    })
}

fn bind_pat_name(pat: &Pat) -> &str {
    match pat {
        Pat::Var(n, _) => n.text.as_str(),
        Pat::As(n, _, _) => n.text.as_str(),
        _ => "row",
    }
}

/// The binder pattern of a draw in the typed translation: the source
/// pattern, named so key guards can refer to the row.
fn typed_bind_pat(pat: &Pat, span: Span) -> (Pat, String) {
    match pat {
        Pat::Var(n, _) | Pat::As(n, _, _) => (pat.clone(), n.text.clone()),
        _ => (Pat::As(Name::new(ROW_BINDER, span), Box::new(pat.clone()), span), ROW_BINDER.to_string()),
    }
}

fn join_plan(plan: RelPlan, step: RelPlan) -> RelPlan {
    if matches!(plan, RelPlan::UnitRow) {
        step
    } else {
        RelPlan::CrossJoin { left: Box::new(plan), right: Box::new(step) }
    }
}

/// The variable a sub-query's rows project: its greatest bound variable
/// (variables are allocated in binding order), which is the row the
/// engine's aggregates collect.
fn projected_var(plan: &RelPlan) -> Option<VarId> {
    let mut vars = Vec::new();
    collect_bound_vars(plan, &mut vars);
    vars.into_iter().max()
}

/// Split a guard's top-level conjunction into its conjuncts. The parser
/// resolves a surface `a && b` to the short-circuit form `if a then b else
/// False`, which is split here; an application of the strict `(&&)` method
/// splits too, and so does a chain the parser left unresolved, at its
/// `&&`s, when every other operator in it is an equality, which binds
/// tighter.
#[crate::grows_stack]
fn guard_conjuncts(term: &Term, out: &mut Vec<Term>) {
    let term = peel_parens(term);
    match term {
        Term::If { cond, then, els, .. }
            if matches!(peel_parens(els), Term::Con(cp) if matches!(cp.parts().as_slice(), ["False"])) =>
        {
            guard_conjuncts(cond, out);
            guard_conjuncts(then, out);
            return;
        }
        Term::App(head, args, _) => {
            if let Term::Var(vp) = head.as_ref() {
                if vp.quals.is_empty() && vp.name.text == "&&" && args.len() == 2 {
                    guard_conjuncts(&args[0], out);
                    guard_conjuncts(&args[1], out);
                    return;
                }
            }
        }
        Term::Infix(terms, ops, span)
            if ops.iter().any(|o| o.text == "&&")
                && ops.iter().all(|o| matches!(o.text.as_str(), "&&" | "==" | "/=" | "!=")) =>
        {
            let mut seg_terms = vec![terms[0].clone()];
            let mut seg_ops = Vec::new();
            let flush = |seg_terms: &mut Vec<Term>, seg_ops: &mut Vec<Name>, out: &mut Vec<Term>| {
                let ts = std::mem::take(seg_terms);
                let os = std::mem::take(seg_ops);
                if os.is_empty() {
                    guard_conjuncts(&ts[0], out);
                } else {
                    out.push(Term::Infix(ts, os, *span));
                }
            };
            for (op, t) in ops.iter().zip(&terms[1..]) {
                if op.text == "&&" {
                    flush(&mut seg_terms, &mut seg_ops, out);
                } else {
                    seg_ops.push(op.clone());
                }
                seg_terms.push(t.clone());
            }
            flush(&mut seg_terms, &mut seg_ops, out);
            return;
        }
        _ => {}
    }
    out.push(term.clone());
}

#[crate::grows_stack]
fn lower_do_stmts(
    cx: &mut LowerCx<'_>,
    stmts: &[DoStmt],
    mut plan: RelPlan,
    do_span: Span,
) -> Result<(RelPlan, Term), PlanError> {
    // Only the outermost body records steps; a subquery's statements are
    // evaluated per outer row and their counts are not the rule's.
    let outermost = cx.step_depth == 0;
    cx.step_depth += 1;
    // The relational lets the enclosing statement has lifted so far
    // (an inlined function's arguments) bind on the enclosing plan, ahead
    // of that statement: a subquery's own statements flush only theirs.
    let enclosing = std::mem::take(&mut cx.pending);
    // The plan before each statement is what the *previous* statement left,
    // so statement `k`'s own count is the row count of the prefix recorded
    // for `k + 1`, or of the finished plan for the last statement.
    let mut marks: Vec<(Span, RelPlan)> = Vec::new();
    let mut tstmts: Vec<TStmt> = Vec::new();
    let result = lower_stmt_list(cx, stmts, outermost, &mut plan, &mut marks, &mut tstmts);
    let inner = std::mem::replace(&mut cx.pending, enclosing);
    cx.pending.extend(inner);
    cx.step_depth -= 1;
    result?;
    if outermost {
        // `marks` holds each statement's *incoming* plan; a statement's own
        // count is the row count of its outgoing plan, which is the next
        // statement's incoming plan.
        cx.steps = marks;
    }
    Ok((plan, fold_stmts(tstmts, do_span)))
}

#[crate::grows_stack]
fn lower_stmt_list(
    cx: &mut LowerCx<'_>,
    stmts: &[DoStmt],
    outermost: bool,
    plan: &mut RelPlan,
    marks: &mut Vec<(Span, RelPlan)>,
    tstmts: &mut Vec<TStmt>,
) -> Result<(), PlanError> {
    for stmt in stmts {
        let stmt_span = match stmt {
            DoStmt::Bind { span, .. } | DoStmt::Let { span, .. } | DoStmt::Expr { span, .. } => *span,
            DoStmt::Splice { span, .. } => *span,
        };
        if outermost {
            marks.push((stmt_span, plan.clone()));
        }
        match stmt {
            DoStmt::Bind { pat, term, span, .. } => match matching_bind(cx, pat, term, *span) {
                Some(stmts) => lower_stmt_list(cx, &stmts, false, plan, marks, tstmts)?,
                None => lower_bind_stmt(cx, pat, term, *span, plan, tstmts)?,
            },
            DoStmt::Let { decls, .. } => {
                for d in decls {
                    let (pat, body) = match d {
                        LocalDecl::Bind { pat, body, .. } | LocalDecl::Lazy { pat, body, .. } => (pat.clone(), body),
                        LocalDecl::Eq { name, pats, body, span } => {
                            if !pats.is_empty() {
                                return Err(PlanError {
                                    span: *span,
                                    message: format!(
                                        "a rule `let` binds data, not a function: define `{}` as a top-level function",
                                        name.text
                                    ),
                                });
                            }
                            (Pat::Var(name.clone(), name.span), body)
                        }
                        LocalDecl::Sig { .. } => continue,
                    };
                    let (expr, typed) = lower_expr(cx, body)?;
                    cx.flush_pending(plan, tstmts);
                    let bind = cx.push_var(bind_pat_name(&pat));
                    let input = std::mem::replace(plan, RelPlan::Empty);
                    *plan = RelPlan::Let { input: Box::new(input), bind, expr };
                    tstmts.push(TStmt::Let(pat, typed));
                }
            }
            DoStmt::Expr { term, span } => {
                lower_expr_stmt(cx, term, *span, plan, tstmts)?;
            }
            DoStmt::Splice { .. } => {}
        }
    }
    Ok(())
}

/// A draw whose pattern can fail (`True <- world/UsesUnsafe[c.callee]`),
/// or a tuple drawn from a lattice (`(fn, True) <- world/UsesUnsafe`, its
/// keys then its value), as the statements it means: the row is drawn
/// whole, and a row the pattern does not match is dropped as a `guard`
/// drops it (a query is a list of rows, and a failed match yields none).
/// The pattern's variables are then drawn one at a time from the one-row
/// or empty list its match gives. `None` for a draw that needs none of
/// this.
fn matching_bind(cx: &mut LowerCx<'_>, pat: &Pat, term: &Term, span: Span) -> Option<Vec<DoStmt>> {
    let lattice_cols: Option<Vec<String>> = match (pat, peel_parens(term)) {
        (Pat::Tuple(ps, _), rhs @ (Term::Con(_) | Term::Var(_))) => {
            cx.resolve_table_term(rhs)
                .and_then(|(tid, _)| cx.registry.get_by_id(tid))
                .filter(|schema| schema.lattice.is_some() && schema.columns.len() == ps.len())
                .map(|schema| schema.columns.iter().map(|c| c.name.clone()).collect())
        }
        _ => None,
    };
    if lattice_cols.is_none() && !pat_is_refutable(pat) {
        return None;
    }
    let row = format!("__meta-match{}", cx.agg_counter);
    cx.agg_counter += 1;
    let row_term = t_var(&row, span);
    let scrutinee = match &lattice_cols {
        Some(cols) => Term::Tuple(
            cols.iter().map(|c| Term::Proj(Box::new(row_term.clone()), Name::new(c, span), span)).collect(),
            span,
        ),
        None => row_term,
    };
    let matched = |result: Term, otherwise: Term| {
        let arm = |pat: Pat, body: Term| {
            Alt::Arm(AltArm { attrs: Vec::new(), pat, guard: None, guard_attrs: Vec::new(), body, span })
        };
        Term::Case(Box::new(scrutinee.clone()), vec![arm(pat.clone(), result), arm(Pat::Wild(span), otherwise)], span)
    };
    let mut stmts = vec![DoStmt::Bind { pat: Pat::Var(Name::new(&row, span), span), term: term.clone(), fallible: false, span }];
    let mut vars = Vec::new();
    pat_vars(pat, &mut vars);
    if vars.is_empty() {
        let con = |name: &str| Term::Con(ConPath { segments: vec![Name::new(name, span)] });
        stmts.push(DoStmt::Expr {
            term: Term::App(Box::new(t_var("guard", span)), vec![matched(con("True"), con("False"))], span),
            span,
        });
    }
    for v in vars {
        stmts.push(DoStmt::Bind {
            pat: Pat::Var(v.clone(), span),
            term: matched(Term::List(vec![t_var(&v.text, span)], span), Term::List(Vec::new(), span)),
            fallible: false,
            span,
        });
    }
    Some(stmts)
}

/// Whether some value of the pattern's type fails to match it: it holds a
/// constructor or a literal.
#[crate::grows_stack]
fn pat_is_refutable(pat: &Pat) -> bool {
    match pat {
        Pat::Wild(_) | Pat::Var(..) | Pat::Unit(_) | Pat::Splice(..) => false,
        Pat::As(_, inner, _) => pat_is_refutable(inner),
        Pat::Tuple(ps, _) => ps.iter().any(pat_is_refutable),
        Pat::Record { fields, .. } => fields.iter().any(|f| match f {
            PatRecordField::Field(_, Some(p)) => pat_is_refutable(p),
            _ => false,
        }),
        _ => true,
    }
}

/// The variables a pattern binds, in order.
#[crate::grows_stack]
fn pat_vars(pat: &Pat, out: &mut Vec<Name>) {
    match pat {
        Pat::Var(n, _) => out.push(n.clone()),
        Pat::As(n, inner, _) => {
            out.push(n.clone());
            pat_vars(inner, out);
        }
        Pat::Tuple(ps, _) | Pat::List(ps, _) => ps.iter().for_each(|p| pat_vars(p, out)),
        Pat::Con(_, ps, _) => ps.iter().for_each(|p| pat_vars(p, out)),
        Pat::Cons(h, t, _) => {
            pat_vars(h, out);
            pat_vars(t, out);
        }
        Pat::Record { fields, .. } => {
            for f in fields {
                match f {
                    PatRecordField::Field(n, None) => out.push(n.clone()),
                    PatRecordField::Field(_, Some(p)) => pat_vars(p, out),
                    PatRecordField::Splice(..) => {}
                }
            }
        }
        _ => {}
    }
}

/// One `pat <- source` statement.
#[crate::grows_stack]
fn lower_bind_stmt(
    cx: &mut LowerCx<'_>,
    pat: &Pat,
    term: &Term,
    span: Span,
    plan: &mut RelPlan,
    tstmts: &mut Vec<TStmt>,
) -> Result<(), PlanError> {
    let rhs = peel_parens(term);
    let take = |plan: &mut RelPlan| std::mem::replace(plan, RelPlan::Empty);
    if let Some((reflexive, edge_q, src_opt, dst_opt)) = match_reach_term(rhs) {
        let (edge_plan, typed_edge) = lower_query_term(
            cx,
            edge_q,
            RelPlan::UnitRow,
            EdgePolarity::Positive,
            if reflexive { "reach*" } else { "reach+" },
        )?;
        let mut typed = t_prim(PRIM_REACH, vec![typed_edge], span);
        let src_seed = match src_opt {
            Some(s) => {
                let (e, t) = lower_expr(cx, s)?;
                typed = t_prim(PRIM_SEED, vec![t, typed], span);
                Some(e)
            }
            None => None,
        };
        let dst_seed = match dst_opt {
            Some(d) => {
                let (e, t) = lower_expr(cx, d)?;
                typed = t_prim(PRIM_SEED, vec![t, typed], span);
                Some(e)
            }
            None => None,
        };
        cx.flush_pending(plan, tstmts);
        let (src_v, dst_v) = match pat {
            Pat::Tuple(ps, _) if ps.len() == 2 => {
                let s = cx.push_var(bind_pat_name(&ps[0]));
                let d = cx.push_var(bind_pat_name(&ps[1]));
                (s, d)
            }
            _ => {
                let v = cx.push_var(bind_pat_name(pat));
                (v, cx.fresh_var("dst"))
            }
        };
        let step = RelPlan::Reach {
            reflexive,
            edge_plan: Box::new(edge_plan),
            src_seed,
            dst_seed,
            bind_src: src_v,
            bind_dst: dst_v,
        };
        *plan = join_plan(take(plan), step);
        tstmts.push(TStmt::Bind(pat.clone(), typed));
        return Ok(());
    }
    if let Some((vp, args, _)) = head_name(rhs) {
        let aggregate = vp.quals.is_empty() && cx.lookup_var(&vp.name.text).is_none();
        match (aggregate, vp.name.text.as_str(), args.len()) {
            (true, "group-by", 2) => {
                let (sub, typed_q) =
                    lower_query_term(cx, &args[1], RelPlan::UnitRow, EdgePolarity::Negative, "group-by")?;
                let row = projected_var(&sub).unwrap_or_else(|| cx.fresh_var("row"));
                let (key_expr, typed_key) = lower_key_fn(cx, &args[0], row)?;
                cx.flush_pending(plan, tstmts);
                let (bk, br) = match pat {
                    Pat::Tuple(ps, _) if ps.len() == 2 => (
                        cx.push_var(bind_pat_name(&ps[0])),
                        cx.push_var(bind_pat_name(&ps[1])),
                    ),
                    _ => (cx.push_var(bind_pat_name(pat)), cx.fresh_var("rows")),
                };
                let step = RelPlan::GroupBy { input: Box::new(sub), key_expr, bind_key: bk, bind_rows: br };
                *plan = join_plan(take(plan), step);
                tstmts.push(TStmt::Bind(pat.clone(), t_prim(PRIM_GROUP_BY, vec![typed_q, typed_key], span)));
                return Ok(());
            }
            (true, "sort-by", 2) => {
                let (sub, typed_q) =
                    lower_query_term(cx, &args[1], RelPlan::UnitRow, EdgePolarity::Negative, "sort-by")?;
                let row = projected_var(&sub).unwrap_or_else(|| cx.fresh_var("row"));
                let (key_expr, typed_key) = lower_key_fn(cx, &args[0], row)?;
                cx.flush_pending(plan, tstmts);
                let bl = cx.push_var(bind_pat_name(pat));
                let step = RelPlan::SortBy { input: Box::new(sub), key_expr, bind_list: bl };
                *plan = join_plan(take(plan), step);
                tstmts.push(TStmt::Bind(pat.clone(), t_prim(PRIM_SORT_BY, vec![typed_q, typed_key], span)));
                return Ok(());
            }
            (true, "to-list", 1) => {
                let (sub, typed_q) =
                    lower_query_term(cx, &args[0], RelPlan::UnitRow, EdgePolarity::Negative, "to-list")?;
                let bl = cx.push_var(bind_pat_name(pat));
                let step = RelPlan::ToList { input: Box::new(sub), bind_list: bl };
                *plan = join_plan(take(plan), step);
                tstmts.push(TStmt::Bind(pat.clone(), t_prim(PRIM_TO_LIST, vec![typed_q], span)));
                return Ok(());
            }
            (true, "shortest-witness", 1 | 2) => {
                let (tid, scope, row_expr, typed_row) = lower_witness_target(cx, args, span)?;
                cx.flush_pending(plan, tstmts);
                let bp = cx.push_var(bind_pat_name(pat));
                let step = RelPlan::ShortestWitness { table: tid, scope, row_expr, bind_path: bp };
                *plan = join_plan(take(plan), step);
                let typed = t_prim(PRIM_WITNESS, vec![cx.t_table(tid, span), typed_row], span);
                tstmts.push(TStmt::Bind(pat.clone(), typed));
                return Ok(());
            }
            _ => {}
        }
    }
    // A draw from a table: plain, or keyed (`T { k = e }`).
    let draw: Option<(TableId, MetaScope, Span, Option<&[RecordFieldInit]>)> = match rhs {
        Term::TableQuery { table, kind: TableQueryKind::Keyed(fields), span: qspan } => {
            let (tid, scope) = cx.resolve_table_ref(table)?;
            Some((tid, scope, *qspan, Some(fields.as_slice())))
        }
        Term::Record { con: Some(cp), spread: None, fields, span: rspan } => {
            match cx.resolve_con_path_table(cp) {
                Some((tid, scope)) => Some((tid, scope, *rspan, Some(fields.as_slice()))),
                None => {
                    if let Some(err) = unknown_qualified_table(cp) {
                        return Err(err);
                    }
                    *plan = RelPlan::Empty;
                    tstmts.push(TStmt::Bind(pat.clone(), t_var(PRIM_EMPTY, *rspan)));
                    return Ok(());
                }
            }
        }
        Term::Con(_) | Term::Var(_) => {
            let bound = matches!(rhs, Term::Var(vp) if vp.quals.is_empty() && cx.lookup_var(&vp.name.text).is_some());
            match (bound, cx.resolve_table_term(rhs)) {
                (false, Some((tid, scope))) => Some((tid, scope, rhs.span(), None)),
                (false, None) if matches!(rhs, Term::Con(_)) => {
                    *plan = RelPlan::Empty;
                    tstmts.push(TStmt::Bind(pat.clone(), t_var(PRIM_EMPTY, rhs.span())));
                    return Ok(());
                }
                _ => None,
            }
        }
        _ => None,
    };
    if let Some((tid, scope, qspan, keyed)) = draw {
        cx.reads.push((tid, EdgePolarity::Positive, qspan, "<-".into()));
        let (typed_pat, bind_name) = typed_bind_pat(pat, span);
        // Key values are evaluated before the row is drawn: they read only
        // earlier binders, and any aggregate they lift runs first.
        let bind = cx.fresh_var(bind_pat_name(pat));
        let keyed_preds = match keyed {
            Some(fields) => lower_keyed_preds(cx, bind, &bind_name, fields)?,
            None => Vec::new(),
        };
        cx.flush_pending(plan, tstmts);
        cx.env.push((bind_pat_name(pat).to_string(), bind));
        let scan = RelPlan::Scan { table: tid, scope, delta: false, bind, filters: Vec::new(), used_cols: Vec::new() };
        *plan = join_plan(take(plan), scan);
        let mut conds = Vec::new();
        for (pred, cond) in keyed_preds {
            *plan = RelPlan::Filter { input: Box::new(take(plan)), pred };
            conds.push(cond);
        }
        let mut extra = Vec::new();
        lower_pat_constraints(cx, pat, MetaExpr::Var(bind), &mut extra);
        for p in extra {
            *plan = RelPlan::Filter { input: Box::new(take(plan)), pred: p };
        }
        tstmts.push(TStmt::Bind(typed_pat, t_prim(PRIM_SCAN, vec![cx.t_table(tid, qspan)], qspan)));
        for cond in conds {
            tstmts.push(TStmt::Then(t_prim(PRIM_GUARD, vec![cond], qspan)));
        }
        return Ok(());
    }
    if let Term::TableQuery { table, kind: TableQueryKind::LatticeIndex(keys), span: qspan } = rhs {
        let (tid, scope) = cx.resolve_table_ref(table)?;
        cx.reads.push((tid, EdgePolarity::Positive, *qspan, "<-".into()));
        let (key_exprs, typed_key) = lower_lattice_keys(cx, keys, *qspan)?;
        cx.flush_pending(plan, tstmts);
        let bind = cx.push_var(bind_pat_name(pat));
        let probe = RelPlan::LatticeProbe { table: tid, scope, key_exprs, bind };
        *plan = join_plan(take(plan), probe);
        let mut extra = Vec::new();
        lower_pat_constraints(cx, pat, MetaExpr::Var(bind), &mut extra);
        for p in extra {
            *plan = RelPlan::Filter { input: Box::new(take(plan)), pred: p };
        }
        let typed = t_prim(PRIM_PROBE, vec![cx.t_lattice(tid, *qspan), typed_key], *qspan);
        tstmts.push(TStmt::Bind(pat.clone(), typed));
        return Ok(());
    }
    // A query function call keeps its row shape: it plans as a sub-query
    // over the rows so far, so its arguments read the rule's binders, and
    // the pattern binds its projected row.
    if query_fn_call(cx, rhs)?.is_some() {
        cx.flush_pending(plan, tstmts);
        let input = std::mem::replace(plan, RelPlan::UnitRow);
        let (sub, typed) = inline_query_fn(cx, rhs, &input, EdgePolarity::Positive, "<-")?
            .expect("a query function call inlines");
        cx.flush_pending(plan, tstmts);
        let row = projected_var(&sub).unwrap_or_else(|| cx.fresh_var("row"));
        cx.env.push((bind_pat_name(pat).to_string(), row));
        *plan = join_plan(take(plan), sub);
        tstmts.push(TStmt::Bind(pat.clone(), typed));
        return Ok(());
    }
    // Anything else draws from a list-valued expression.
    let (expr, typed) = lower_expr(cx, rhs)?;
    cx.flush_pending(plan, tstmts);
    let bind = cx.push_var(bind_pat_name(pat));
    *plan = RelPlan::FlatMap { input: Box::new(take(plan)), expr, bind };
    tstmts.push(TStmt::Bind(pat.clone(), t_prim(PRIM_EACH, vec![typed], rhs.span())));
    Ok(())
}

/// One expression statement: `guard`, `insert`, `join-cell`, a lint form,
/// `any?`/`none?`, `pure`/`yield`, or an ordinary value.
#[crate::grows_stack]
fn lower_expr_stmt(
    cx: &mut LowerCx<'_>,
    term: &Term,
    span: Span,
    plan: &mut RelPlan,
    tstmts: &mut Vec<TStmt>,
) -> Result<(), PlanError> {
    let take = |plan: &mut RelPlan| std::mem::replace(plan, RelPlan::Empty);
    let expr_t = peel_parens(term);
    if let Some((vp, args, _)) = head_name(expr_t) {
        let primitive = vp.quals.is_empty() && cx.lookup_var(&vp.name.text).is_none();
        match (primitive, vp.name.text.as_str(), args.len()) {
            (true, "guard", 1) => {
                let mut conjuncts = Vec::new();
                guard_conjuncts(&args[0], &mut conjuncts);
                for c in &conjuncts {
                    if let Some((vp2, a2, cspan)) = head_name(c) {
                        if vp2.quals.is_empty() && a2.len() == 1 && cx.lookup_var(&vp2.name.text).is_none() {
                            let semi = match vp2.name.text.as_str() {
                                "any?" => Some((EdgePolarity::Positive, PRIM_ANY, "any?")),
                                "none?" => Some((EdgePolarity::Negative, PRIM_NONE, "none?")),
                                _ => None,
                            };
                            if let Some((polarity, prim, label)) = semi {
                                let (sub, typed_q) = lower_query_term(cx, &a2[0], RelPlan::UnitRow, polarity, label)?;
                                *plan = if polarity == EdgePolarity::Positive {
                                    RelPlan::SemiJoin { input: Box::new(take(plan)), subplan: Box::new(sub) }
                                } else {
                                    RelPlan::AntiJoin { input: Box::new(take(plan)), probe_keys: Vec::new(), subplan: Box::new(sub) }
                                };
                                tstmts.push(TStmt::Then(t_prim(PRIM_GUARD, vec![t_prim(prim, vec![typed_q], cspan)], cspan)));
                                continue;
                            }
                        }
                    }
                    let (pred, typed) = lower_expr(cx, c)?;
                    cx.flush_pending(plan, tstmts);
                    *plan = RelPlan::Filter { input: Box::new(take(plan)), pred };
                    tstmts.push(TStmt::Then(t_prim(PRIM_GUARD, vec![typed], c.span())));
                }
                return Ok(());
            }
            (true, "insert", 1) => {
                let (tid, path, fields, rspan) = match peel_parens(&args[0]) {
                    Term::Record { con: Some(cp), spread: None, fields, span: rspan } => {
                        let parts = cp.parts();
                        let rest = match parts.as_slice() {
                            ["local" | "package", tail @ ..] => tail.join("/"),
                            ["world", tail @ ..] => {
                                cx.writes_world = true;
                                tail.join("/")
                            }
                            _ => parts.join("/"),
                        };
                        let schema = cx.registry.lookup(&rest).ok_or_else(|| PlanError {
                            span,
                            message: format!("unknown `insert` target table `{}`", parts.join("/")),
                        })?;
                        (schema.id, cp.clone(), fields, *rspan)
                    }
                    Term::TableQuery { table, kind: TableQueryKind::Keyed(fields), span: rspan } => {
                        let (tid, scope) = cx.resolve_table_ref(table)?;
                        if scope == MetaScope::World {
                            cx.writes_world = true;
                        }
                        (tid, table.path.clone(), fields, *rspan)
                    }
                    _ => {
                        return Err(PlanError {
                            span,
                            message: "`insert` takes a table and a row: `insert T row` or `insert (T { field = value, ... })`".into(),
                        })
                    }
                };
                cx.writes.push((tid, span));
                let (row_expr, typed_row) = lower_row(cx, tid, &path, fields, rspan)?;
                cx.flush_pending(plan, tstmts);
                *plan = RelPlan::EmitTable { input: Box::new(take(plan)), target: tid, row_expr, span };
                tstmts.push(TStmt::Then(t_prim(PRIM_INSERT, vec![cx.t_table(tid, rspan), typed_row], span)));
                return Ok(());
            }
            (true, "insert", 2) => {
                let (tid, scope) = cx.resolve_table_term(&args[0]).ok_or_else(|| PlanError {
                    span,
                    message: "`insert` target must name a table".into(),
                })?;
                if scope == MetaScope::World {
                    cx.writes_world = true;
                }
                cx.writes.push((tid, span));
                let (row_expr, typed_row) = match peel_parens(&args[1]) {
                    Term::Record { con: Some(cp), spread: None, fields, span: rspan }
                        if cx.resolve_con_path_table(cp).is_some_and(|(t, _)| t == tid) =>
                    {
                        lower_row(cx, tid, cp, fields, *rspan)?
                    }
                    other => lower_expr(cx, other)?,
                };
                cx.flush_pending(plan, tstmts);
                *plan = RelPlan::EmitTable { input: Box::new(take(plan)), target: tid, row_expr, span };
                tstmts.push(TStmt::Then(t_prim(PRIM_INSERT, vec![cx.t_table(tid, args[0].span()), typed_row], span)));
                return Ok(());
            }
            (true, "join-cell", 3) => {
                let (tid, scope) = cx.resolve_table_term(&args[0]).ok_or_else(|| PlanError {
                    span,
                    message: "`join-cell` target must name a lattice".into(),
                })?;
                if scope == MetaScope::World {
                    cx.writes_world = true;
                }
                cx.writes.push((tid, span));
                let (key_expr, typed_key) = lower_expr(cx, &args[1])?;
                let (val_expr, typed_val) = lower_expr(cx, &args[2])?;
                cx.flush_pending(plan, tstmts);
                *plan = RelPlan::JoinLattice { input: Box::new(take(plan)), target: tid, key_expr, val_expr, span };
                tstmts.push(TStmt::Then(t_prim(
                    PRIM_JOIN_CELL,
                    vec![cx.t_lattice(tid, args[0].span()), typed_key, typed_val],
                    span,
                )));
                return Ok(());
            }
            (true, "warn-at" | "error-at" | "hint-at", 2 | 3) => {
                let diag_id = cx.registry.id_of("compiler/Diagnostic").ok_or_else(|| PlanError {
                    span,
                    message: "built-in `compiler/Diagnostic` missing".into(),
                })?;
                cx.writes.push((diag_id, span));
                let severity = match vp.name.text.as_str() {
                    "error-at" => "Error",
                    "hint-at" => "Hint",
                    _ => "Warning",
                };
                let (at, typed_at) = lower_expr(cx, &args[0])?;
                let (code, typed_code, msg_arg) = if args.len() == 3 {
                    let (c, t) = lower_expr(cx, &args[1])?;
                    (c, Some(t), &args[2])
                } else {
                    (MetaExpr::LitStr(cx.lint_name.clone().unwrap_or_else(|| "lint".into())), None, &args[1])
                };
                let (message, typed_msg) = lower_expr(cx, msg_arg)?;
                cx.flush_pending(plan, tstmts);
                let row_expr = MetaExpr::LintRow {
                    severity: severity.to_string(),
                    code: Box::new(code),
                    at: Box::new(at),
                    message: Box::new(message),
                };
                *plan = RelPlan::EmitTable { input: Box::new(take(plan)), target: diag_id, row_expr, span };
                let typed = match typed_code {
                    Some(c) => t_prim(PRIM_LINT, vec![typed_at, c, typed_msg], span),
                    None => t_prim(PRIM_LINT_HERE, vec![typed_at, typed_msg], span),
                };
                tstmts.push(TStmt::Then(typed));
                return Ok(());
            }
            (true, "any?" | "none?", 1) => {
                let positive = vp.name.text == "any?";
                let polarity = if positive { EdgePolarity::Positive } else { EdgePolarity::Negative };
                let label = if positive { "any?" } else { "none?" };
                let (sub, typed_q) = lower_query_term(cx, &args[0], RelPlan::UnitRow, polarity, label)?;
                *plan = if positive {
                    RelPlan::SemiJoin { input: Box::new(take(plan)), subplan: Box::new(sub) }
                } else {
                    RelPlan::AntiJoin { input: Box::new(take(plan)), probe_keys: Vec::new(), subplan: Box::new(sub) }
                };
                let prim = if positive { PRIM_ANY } else { PRIM_NONE };
                tstmts.push(TStmt::Then(t_prim(PRIM_GUARD, vec![t_prim(prim, vec![typed_q], span)], span)));
                return Ok(());
            }
            _ => {}
        }
    }
    // `yield e` / `pure e` names the query's result, so its binding is the
    // one `query_rows` projects.
    if let Some(body) = projection_body(expr_t) {
        let (expr, typed) = lower_expr(cx, body)?;
        cx.flush_pending(plan, tstmts);
        let bind = cx.fresh_var("result");
        cx.projection = Some(bind);
        *plan = RelPlan::Let { input: Box::new(take(plan)), bind, expr };
        tstmts.push(TStmt::Pure(typed));
        return Ok(());
    }
    let (expr, typed) = lower_expr(cx, expr_t)?;
    cx.flush_pending(plan, tstmts);
    let bind = cx.fresh_var("_");
    *plan = RelPlan::Let { input: Box::new(take(plan)), bind, expr };
    tstmts.push(TStmt::Then(typed));
    Ok(())
}

/// Recognize a query body's projection: `yield e` or `pure e`, the two
/// spellings a `do` comprehension uses to name its result. `None` for any
/// other term, which then plans as an ordinary statement.
fn projection_body(term: &Term) -> Option<&Term> {
    let Term::App(head, args, _) = peel_parens(term) else {
        return None;
    };
    let Term::Var(vp) = head.as_ref() else {
        return None;
    };
    match (vp.name.text.as_str(), args.len()) {
        ("yield" | "pure", 1) => Some(&args[0]),
        _ => None,
    }
}

/// Lower a standalone read-only query body (`cinch meta query`) to a `RelPlan`
/// plus the binding that names its result, if the body used `yield`/`pure`.
///
/// The body is planned exactly like a `meta rule` body, against the same
/// registry, so a query sees the same tables, keyed probes and joins a rule
/// would. The caller checks the resulting plan for writes, and refuses a
/// plan that needs compiled code ([`plan_has_closure`]): a standalone query
/// runs against the inspected tables, with no checked program to compile it.
pub fn lower_query_body(
    term: &Term,
    registry: &TableRegistry,
) -> Result<(RelPlan, Option<VarId>), PlanError> {
    let mut cx = LowerCx::new(registry, MetaScope::Package, "", None, 0);
    let (plan, _) = lower_query_term(&mut cx, term, RelPlan::UnitRow, EdgePolarity::Positive, "query")?;
    Ok((plan, cx.projection))
}

/// Lower one `meta rule` / `meta lint` to its plan and typed translation.
/// `typing` supplies row types and query functions (absent when planning
/// without a checked program); `site_base` is the checker's index of this
/// rule's first closure site.
#[allow(clippy::too_many_arguments)]
pub fn lower_meta_rule_decl(
    id: RuleId,
    module: &str,
    decl: &MetaDecl,
    attrs: &[Attribute],
    registry: &TableRegistry,
    default_step: TableStep,
    typing: Option<&dyn RuleTyping>,
    site_base: u32,
) -> Result<CompiledRulePlan, PlanError> {
    let annotations = RuleAnnotations::from_attrs(attrs);
    let (scoped, name, body, span, is_lint) = match decl {
        MetaDecl::Rule {
            scoped,
            name,
            body,
            span,
            ..
        } => (*scoped, name.text.clone(), body, *span, false),
        MetaDecl::Lint {
            scoped,
            name,
            body,
            span,
        } => (*scoped, name.text.clone(), body, *span, true),
        _ => {
            return Err(PlanError {
                span: decl.span(),
                message: "only `meta rule` and `meta lint` lower to `RelPlan`".into(),
            })
        }
    };

    let mut cx = LowerCx::new(registry, MetaScope::Package, module, typing, site_base);
    if is_lint {
        cx.lint_name = Some(name.clone());
    }
    let (mut plan, typed) = lower_query_term(
        &mut cx,
        body,
        RelPlan::UnitRow,
        EdgePolarity::Positive,
        "rule",
    )?;
    let typed_body = t_prim(PRIM_RULE, vec![typed], span);
    // `meta lint` automatically anti-joins against `compiler/AllowLint` (per target/module/code).
    if is_lint {
        if let Some(allow_id) = registry.id_of("compiler/AllowLint") {
            cx.reads.push((
                allow_id,
                EdgePolarity::Negative,
                span,
                "allow-lint".into(),
            ));
            #[crate::grows_stack]
            fn wrap_lint_antijoin(
                plan: RelPlan,
                allow_id: TableId,
                lint_name: &str,
                cx: &mut LowerCx<'_>,
            ) -> RelPlan {
                match plan {
                    RelPlan::EmitTable {
                        input,
                        target,
                        row_expr,
                        span: emit_sp,
                    } => {
                        let wrapped_in = wrap_lint_antijoin(*input, allow_id, lint_name, cx);
                        let allow_var = cx.fresh_var("allow");
                        let sub = RelPlan::Scan {
                            table: allow_id,
                            scope: MetaScope::Package,
                            delta: false,
                            bind: allow_var,
                            filters: vec![
                                MetaExpr::BinOp {
                                    op: MetaBinOp::Eq,
                                    lhs: Box::new(MetaExpr::FieldProj {
                                        base: Box::new(MetaExpr::Var(allow_var)),
                                        field: "code".into(),
                                    }),
                                    rhs: Box::new(MetaExpr::LitStr(lint_name.to_string())),
                                },
                                MetaExpr::LintAllowed {
                                    allow: allow_var,
                                    diag: Box::new(row_expr.clone()),
                                },
                            ],
                            used_cols: Vec::new(),
                        };
                        RelPlan::EmitTable {
                            input: Box::new(RelPlan::AntiJoin {
                                input: Box::new(wrapped_in),
                                probe_keys: Vec::new(),
                                subplan: Box::new(sub),
                            }),
                            target,
                            row_expr,
                            span: emit_sp,
                        }
                    }
                    RelPlan::JoinLattice {
                        input,
                        target,
                        key_expr,
                        val_expr,
                        span,
                    } => RelPlan::JoinLattice {
                        input: Box::new(wrap_lint_antijoin(*input, allow_id, lint_name, cx)),
                        target,
                        key_expr,
                        val_expr,
                        span,
                    },
                    other => other,
                }
            }
            plan = wrap_lint_antijoin(plan, allow_id, &name, &mut cx);
        }
    }

    let step = if annotations.world_attr
        || cx.writes_world
        || cx.reads.iter().any(|(tid, ..)| {
            registry
                .get_by_id(*tid)
                .is_some_and(|s| s.step == TableStep::Step4World)
        })
        || cx.writes.iter().any(|(tid, ..)| {
            registry
                .get_by_id(*tid)
                .is_some_and(|s| s.step == TableStep::Step4World)
        })
        || plan_uses_world(&plan)
    {
        TableStep::Step4World
    } else {
        default_step
    };

    Ok(CompiledRulePlan {
        id,
        name,
        module: module.to_string(),
        step,
        scoped,
        annotations,
        plan,
        reads: cx.reads,
        writes: cx.writes,
        var_names: cx.var_names,
        span,
        steps: cx.steps,
        typed_body: Some(typed_body),
        sites: cx.sites,
        site_base,
    })
}

/// The column a reflection table's row names its owning module by: its
/// `module`, or else the symbol (`owner`, `symbol`) whose module part owns
/// it. `None` for a table that is not reflection or has no such column.
fn reflection_owner_col(registry: &TableRegistry, tid: TableId) -> Option<&'static str> {
    let schema = registry.get_by_id(tid)?;
    if !(schema.canonical_name.starts_with("meta/") || schema.canonical_name.starts_with("attr/")) || schema.lattice.is_some() {
        return None;
    }
    ["module", "owner", "symbol"].into_iter().find(|name| {
        schema.col_index(name).is_some_and(|i| {
            matches!(schema.columns[i].col_type, crate::meta_tables::MetaColType::ModulePath | crate::meta_tables::MetaColType::Symbol)
        })
    })
}

/// How a reflection table's row says whether another package's reader may
/// see it, and the column that says it. The instance tables have none:
/// an instance is global, visible wherever its scope reaches, exported or
/// not. A table with an `is_exported` column uses it; the fields and
/// constructors of a type follow the type's representation; any other row
/// follows the export of the declaration its `symbol`, `owner` or `target`
/// names.
fn reflection_export_key(registry: &TableRegistry, tid: TableId) -> Option<(ExportKey, &'static str)> {
    use crate::meta_tables::MetaColType;
    let schema = registry.get_by_id(tid)?;
    match schema.canonical_name.as_str() {
        "meta/instances" | "meta/source-instances" => return None,
        "meta/fields" | "meta/ctors" => return Some((ExportKey::Representation, "owner")),
        _ => {}
    }
    let typed = |name: &str, ty: fn(&MetaColType) -> bool| schema.col_index(name).is_some_and(|i| ty(&schema.columns[i].col_type));
    if typed("is_exported", |t| matches!(t, MetaColType::Bool)) {
        return Some((ExportKey::Flag, "is_exported"));
    }
    ["symbol", "owner", "target"]
        .into_iter()
        .find(|name| typed(name, |t| matches!(t, MetaColType::Symbol)))
        .map(|col| (ExportKey::Symbol, col))
}

/// Make every reflection read see only the rows visible to it
/// (specification section 3.3): a filter on the row's owning module,
/// decided by the engine against the rule's module. A `local` read sees
/// the rule's module and its nested modules; a `package` read the modules
/// of the rule's package and of its direct dependencies; a `world` read
/// every module. Of another package's rows, a `package` or `world` read
/// sees only the exported ones. `packages` says whether the build has more
/// than one package; when it has one, `package` and `world` reads see
/// every row already, and are left unfiltered.
#[crate::grows_stack]
pub fn scope_reflection_reads(plan: &mut RelPlan, registry: &TableRegistry, packages: bool) {
    let filter = |tid: TableId, scope: MetaScope, bind: VarId| -> Option<MetaExpr> {
        if scope != MetaScope::Local && !packages {
            return None;
        }
        let col = reflection_owner_col(registry, tid)?;
        let project = |field: &str| Box::new(MetaExpr::FieldProj { base: Box::new(MetaExpr::Var(bind)), field: field.to_string() });
        let export = match scope {
            MetaScope::Local => None,
            MetaScope::Package | MetaScope::World => reflection_export_key(registry, tid).map(|(key, col)| (key, project(col))),
        };
        if scope == MetaScope::World && export.is_none() {
            return None;
        }
        Some(MetaExpr::InScope { owner: project(col), scope, export })
    };
    let mut in_exprs = |e: &mut MetaExpr| {
        if let MetaExpr::Any(p) | MetaExpr::None(p) | MetaExpr::Count(p) = e {
            scope_reflection_reads(p, registry, packages);
        }
    };
    match plan {
        RelPlan::Scan { table, scope, bind, filters, .. } => {
            if let Some(f) = filter(*table, *scope, *bind) {
                if !filters.contains(&f) {
                    filters.push(f);
                }
            }
            filters.iter_mut().for_each(|e| visit_expr_mut(e, &mut in_exprs));
        }
        RelPlan::HashJoin { left, right_table, right_scope, bind_right, right_filters, left_keys, .. } => {
            scope_reflection_reads(left, registry, packages);
            if let Some(f) = filter(*right_table, *right_scope, *bind_right) {
                if !right_filters.contains(&f) {
                    right_filters.push(f);
                }
            }
            left_keys.iter_mut().chain(right_filters.iter_mut()).for_each(|e| visit_expr_mut(e, &mut in_exprs));
        }
        RelPlan::CrossJoin { left, right } => {
            scope_reflection_reads(left, registry, packages);
            scope_reflection_reads(right, registry, packages);
        }
        RelPlan::Filter { input, pred: e }
        | RelPlan::Let { input, expr: e, .. }
        | RelPlan::FlatMap { input, expr: e, .. }
        | RelPlan::GroupBy { input, key_expr: e, .. }
        | RelPlan::SortBy { input, key_expr: e, .. }
        | RelPlan::EmitTable { input, row_expr: e, .. } => {
            scope_reflection_reads(input, registry, packages);
            visit_expr_mut(e, &mut in_exprs);
        }
        RelPlan::Reach { edge_plan, .. } => scope_reflection_reads(edge_plan, registry, packages),
        RelPlan::SemiJoin { input, subplan } | RelPlan::AntiJoin { input, subplan, .. } => {
            scope_reflection_reads(input, registry, packages);
            scope_reflection_reads(subplan, registry, packages);
        }
        RelPlan::ToList { input, .. } => scope_reflection_reads(input, registry, packages),
        RelPlan::JoinLattice { input, .. } => scope_reflection_reads(input, registry, packages),
        RelPlan::LatticeProbe { .. }
        | RelPlan::ShortestWitness { .. }
        | RelPlan::Empty
        | RelPlan::UnitRow
        | RelPlan::WcojJoin { .. }
        | RelPlan::MaterializeRef { .. } => {}
    }
}

#[crate::grows_stack]
fn plan_uses_world(plan: &RelPlan) -> bool {
    match plan {
        RelPlan::Scan { scope, .. }
        | RelPlan::LatticeProbe { scope, .. }
        | RelPlan::HashJoin {
            right_scope: scope, ..
        }
        | RelPlan::ShortestWitness { scope, .. } => *scope == MetaScope::World,
        RelPlan::WcojJoin { relations, .. } => {
            relations.iter().any(|r| r.scope == MetaScope::World)
        }
        RelPlan::CrossJoin { left, right } => plan_uses_world(left) || plan_uses_world(right),
        RelPlan::Filter { input, pred } => plan_uses_world(input) || expr_uses_world(pred),
        RelPlan::Let { input, expr, .. } | RelPlan::FlatMap { input, expr, .. } => {
            plan_uses_world(input) || expr_uses_world(expr)
        }
        RelPlan::Reach { edge_plan, .. } => plan_uses_world(edge_plan),
        RelPlan::SemiJoin { input, subplan } | RelPlan::AntiJoin { input, subplan, .. } => {
            plan_uses_world(input) || plan_uses_world(subplan)
        }
        RelPlan::GroupBy { input, .. }
        | RelPlan::SortBy { input, .. }
        | RelPlan::ToList { input, .. }
        | RelPlan::EmitTable { input, .. }
        | RelPlan::JoinLattice { input, .. } => plan_uses_world(input),
        RelPlan::Empty | RelPlan::UnitRow | RelPlan::MaterializeRef { .. } => false,
    }
}

#[crate::grows_stack]
fn expr_uses_world(e: &MetaExpr) -> bool {
    match e {
        MetaExpr::Any(p) | MetaExpr::None(p) | MetaExpr::Count(p) => plan_uses_world(p),
        MetaExpr::FieldProj { base, .. } => expr_uses_world(base),
        MetaExpr::BinOp { lhs, rhs, .. } => expr_uses_world(lhs) || expr_uses_world(rhs),
        MetaExpr::Tuple(xs) => xs.iter().any(expr_uses_world),
        MetaExpr::Record { fields, .. } => fields.iter().any(|(_, v)| expr_uses_world(v)),
        MetaExpr::LintRow { code, at, message, .. } => {
            expr_uses_world(code) || expr_uses_world(at) || expr_uses_world(message)
        }
        MetaExpr::LintAllowed { diag, .. } => expr_uses_world(diag),
        MetaExpr::InScope { owner, export, .. } => expr_uses_world(owner) || export.as_ref().is_some_and(|(_, e)| expr_uses_world(e)),
        MetaExpr::ShortestWitness { row_expr, .. } => expr_uses_world(row_expr),
        _ => false,
    }
}

/// Pass 1: Split conjunctions into atomic predicates. A guard's `&&` is
/// already split into one `Filter` per conjunct when the rule is lowered,
/// so a predicate here is atomic.
fn split_conjunctions(expr: &MetaExpr, out: &mut Vec<MetaExpr>) {
    out.push(expr.clone());
}

#[crate::grows_stack]
fn free_vars_expr(e: &MetaExpr, out: &mut BTreeSet<VarId>) {
    match e {
        MetaExpr::Var(v) => {
            out.insert(*v);
        }
        MetaExpr::FieldProj { base, .. } => free_vars_expr(base, out),
        MetaExpr::BinOp { lhs, rhs, .. } => {
            free_vars_expr(lhs, out);
            free_vars_expr(rhs, out);
        }
        MetaExpr::Tuple(xs) => {
            for x in xs {
                free_vars_expr(x, out);
            }
        }
        MetaExpr::Record { fields, .. } => {
            for (_, v) in fields {
                free_vars_expr(v, out);
            }
        }
        MetaExpr::Closure { args, .. } => out.extend(args.iter().copied()),
        MetaExpr::LintRow { code, at, message, .. } => {
            free_vars_expr(code, out);
            free_vars_expr(at, out);
            free_vars_expr(message, out);
        }
        MetaExpr::LintAllowed { allow, diag } => {
            out.insert(*allow);
            free_vars_expr(diag, out);
        }
        MetaExpr::InScope { owner, export, .. } => {
            free_vars_expr(owner, out);
            if let Some((_, e)) = export {
                free_vars_expr(e, out);
            }
        }
        MetaExpr::ShortestWitness { row_expr, .. } => {
            free_vars_expr(row_expr, out);
        }
        MetaExpr::Any(_) | MetaExpr::None(_) | MetaExpr::Count(_) => {}
        MetaExpr::LitBool(_)
        | MetaExpr::LitInt(_)
        | MetaExpr::LitNat(_)
        | MetaExpr::LitStr(_)
        | MetaExpr::LitSym(_)
        | MetaExpr::LitUnit
        | MetaExpr::Const(_) => {}
    }
}

#[crate::grows_stack]
fn collect_used_cols_expr(e: &MetaExpr, out: &mut HashMap<VarId, BTreeSet<String>>) {
    match e {
        MetaExpr::FieldProj { base, field } => {
            if let MetaExpr::Var(v) = base.as_ref() {
                out.entry(*v).or_default().insert(field.clone());
            } else {
                collect_used_cols_expr(base, out);
            }
        }
        MetaExpr::BinOp { lhs, rhs, .. } => {
            collect_used_cols_expr(lhs, out);
            collect_used_cols_expr(rhs, out);
        }
        MetaExpr::Tuple(xs) => {
            for x in xs {
                collect_used_cols_expr(x, out);
            }
        }
        MetaExpr::Record { fields, .. } => {
            for (_, v) in fields {
                collect_used_cols_expr(v, out);
            }
        }
        MetaExpr::LintRow { code, at, message, .. } => {
            collect_used_cols_expr(code, out);
            collect_used_cols_expr(at, out);
            collect_used_cols_expr(message, out);
        }
        MetaExpr::LintAllowed { diag, .. } => collect_used_cols_expr(diag, out),
        MetaExpr::InScope { owner, export, .. } => {
            collect_used_cols_expr(owner, out);
            if let Some((_, e)) = export {
                collect_used_cols_expr(e, out);
            }
        }
        MetaExpr::ShortestWitness { row_expr, .. } => {
            collect_used_cols_expr(row_expr, out);
        }
        _ => {}
    }
}

#[derive(Clone)]
struct ScanAtom {
    table: TableId,
    scope: MetaScope,
    delta: bool,
    bind: VarId,
    filters: Vec<MetaExpr>,
    used_cols: Vec<String>,
}

/// Flatten a join/filter tree of `Scan` atoms + `Filter` predicates when possible,
/// enabling pushdown, cardinality reordering, WCOJ cycle detection, and `HashJoin` lifting.
#[crate::grows_stack]
fn flatten_join_cluster(
    plan: &RelPlan,
    atoms: &mut Vec<ScanAtom>,
    preds: &mut Vec<MetaExpr>,
) -> bool {
    match plan {
        RelPlan::UnitRow => true,
        RelPlan::Scan {
            table,
            scope,
            delta,
            bind,
            filters,
            used_cols,
        } => {
            atoms.push(ScanAtom {
                table: *table,
                scope: *scope,
                delta: *delta,
                bind: *bind,
                filters: filters.clone(),
                used_cols: used_cols.clone(),
            });
            true
        }
        RelPlan::Filter { input, pred } => {
            if !flatten_join_cluster(input, atoms, preds) {
                return false;
            }
            split_conjunctions(pred, preds);
            true
        }
        RelPlan::CrossJoin { left, right } => {
            flatten_join_cluster(left, atoms, preds)
                && flatten_join_cluster(right, atoms, preds)
        }
        RelPlan::HashJoin {
            left,
            left_keys,
            right_table,
            right_scope,
            right_delta,
            right_keys,
            right_filters,
            bind_right,
        } => {
            if !flatten_join_cluster(left, atoms, preds) {
                return false;
            }
            atoms.push(ScanAtom {
                table: *right_table,
                scope: *right_scope,
                delta: *right_delta,
                bind: *bind_right,
                filters: right_filters.clone(),
                used_cols: Vec::new(),
            });
            for (lk, rk) in left_keys.iter().zip(right_keys.iter()) {
                let mut rhs = MetaExpr::Var(*bind_right);
                for seg in &rk.0 {
                    rhs = MetaExpr::FieldProj {
                        base: Box::new(rhs),
                        field: seg.clone(),
                    };
                }
                preds.push(MetaExpr::BinOp {
                    op: MetaBinOp::Eq,
                    lhs: Box::new(lk.clone()),
                    rhs: Box::new(rhs),
                });
            }
            true
        }
        _ => false,
    }
}

fn is_const_like(e: &MetaExpr) -> bool {
    matches!(
        e,
        MetaExpr::LitBool(_)
            | MetaExpr::LitInt(_)
            | MetaExpr::LitNat(_)
            | MetaExpr::LitStr(_)
            | MetaExpr::LitSym(_)
            | MetaExpr::LitUnit
            | MetaExpr::Const(_)
    )
}

fn extract_equijoin_pair(pred: &MetaExpr) -> Option<((VarId, FieldPath), (VarId, FieldPath))> {
    let MetaExpr::BinOp {
        op: MetaBinOp::Eq,
        lhs,
        rhs,
    } = pred
    else {
        return None;
    };
    fn path_of(e: &MetaExpr) -> Option<(VarId, FieldPath)> {
        let mut segs = Vec::new();
        let mut cur = e;
        while let MetaExpr::FieldProj { base, field } = cur {
            segs.push(field.clone());
            cur = base;
        }
        if let MetaExpr::Var(v) = cur {
            segs.reverse();
            Some((*v, FieldPath(segs)))
        } else {
            None
        }
    }
    let l = path_of(lhs)?;
    let r = path_of(rhs)?;
    if l.0 != r.0 {
        Some((l, r))
    } else {
        None
    }
}

/// Check if predicate is `bind_var.col == expr(bound_vars)` (or flipped).
fn extract_probe_against_bound(
    pred: &MetaExpr,
    target_var: VarId,
    bound_vars: &BTreeSet<VarId>,
) -> Option<(FieldPath, MetaExpr)> {
    let MetaExpr::BinOp {
        op: MetaBinOp::Eq,
        lhs,
        rhs,
    } = pred
    else {
        return None;
    };
    fn field_of(e: &MetaExpr, var: VarId) -> Option<FieldPath> {
        let mut segs = Vec::new();
        let mut cur = e;
        while let MetaExpr::FieldProj { base, field } = cur {
            segs.push(field.clone());
            cur = base;
        }
        if let MetaExpr::Var(v) = cur {
            if *v == var && !segs.is_empty() {
                segs.reverse();
                return Some(FieldPath(segs));
            }
        }
        None
    }
    let mut fv_r = BTreeSet::new();
    free_vars_expr(rhs, &mut fv_r);
    if let Some(fp) = field_of(lhs, target_var) {
        if !fv_r.contains(&target_var) && fv_r.is_subset(bound_vars) {
            return Some((fp, (**rhs).clone()));
        }
    }
    let mut fv_l = BTreeSet::new();
    free_vars_expr(lhs, &mut fv_l);
    if let Some(fp) = field_of(rhs, target_var) {
        if !fv_l.contains(&target_var) && fv_l.is_subset(bound_vars) {
            return Some((fp, (**lhs).clone()));
        }
    }
    None
}

/// Detect >= 3-way cyclic joins over shared variables (e.g. triangle `R(x,y), S(y,z), T(z,x)`).
fn detect_wcoj_cycle(atoms: &[ScanAtom], preds: &[MetaExpr]) -> Option<(Vec<WcojAtom>, Vec<VarId>, Vec<MetaExpr>)> {
    if atoms.len() < 3 {
        return None;
    }
    // Union-find over `(VarId, FieldPath)` equivalence classes from equi-joins
    let mut nodes: Vec<(VarId, FieldPath)> = Vec::new();
    let mut eq_edges: Vec<((VarId, FieldPath), (VarId, FieldPath))> = Vec::new();
    let mut non_cycle_preds = Vec::new();

    for p in preds {
        if let Some((a, b)) = extract_equijoin_pair(p) {
            if !a.1 .0.is_empty() && !b.1 .0.is_empty() {
                if !nodes.contains(&a) {
                    nodes.push(a.clone());
                }
                if !nodes.contains(&b) {
                    nodes.push(b.clone());
                }
                eq_edges.push((a, b));
                continue;
            }
        }
        non_cycle_preds.push(p.clone());
    }
    if nodes.is_empty() {
        return None;
    }
    let mut parent: Vec<usize> = (0..nodes.len()).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for (a, b) in &eq_edges {
        let ia = nodes.iter().position(|n| n == a).unwrap();
        let ib = nodes.iter().position(|n| n == b).unwrap();
        let ra = find(&mut parent, ia);
        let rb = find(&mut parent, ib);
        if ra != rb {
            parent[rb] = ra;
        }
    }

    // Assign each equivalence class a canonical join VarId
    let mut class_var: HashMap<usize, VarId> = HashMap::new();
    let mut join_vars: Vec<VarId> = Vec::new();
    let mut next_j = 10_000u32;
    let mut atom_var_cols: Vec<Vec<(String, VarId)>> = vec![Vec::new(); atoms.len()];
    let mut var_degree: HashMap<VarId, BTreeSet<usize>> = HashMap::new();

    for (ni, (v, fp)) in nodes.iter().enumerate() {
        let root = find(&mut parent, ni);
        let jv = *class_var.entry(root).or_insert_with(|| {
            let id = VarId(next_j);
            next_j += 1;
            join_vars.push(id);
            id
        });
        if let Some(ai) = atoms.iter().position(|a| a.bind == *v) {
            let col_name = fp.0.join(".");
            if !atom_var_cols[ai].iter().any(|(c, _)| c == &col_name) {
                atom_var_cols[ai].push((col_name, jv));
            }
            var_degree.entry(jv).or_default().insert(ai);
        }
    }

    // Check cycle condition: >= 3 join variables, each shared by >= 2 atoms,
    // and every atom participates in >= 2 join variables.
    let shared_vars: Vec<VarId> = join_vars
        .into_iter()
        .filter(|jv| var_degree.get(jv).is_some_and(|s| s.len() >= 2))
        .collect();
    if shared_vars.len() < 3 {
        return None;
    }
    if !atom_var_cols.iter().all(|cols| cols.len() >= 2) {
        return None;
    }

    let relations = atoms
        .iter()
        .zip(atom_var_cols.into_iter())
        .map(|(a, var_cols)| WcojAtom {
            table: a.table,
            scope: a.scope,
            bind: a.bind,
            var_cols,
        })
        .collect();
    Some((relations, shared_vars, non_cycle_preds))
}

fn estimate_atom_cardinality(atom: &ScanAtom, stats: &TableStats) -> usize {
    let base = stats.estimate(atom.table).max(1);
    let mut est = base;
    for f in &atom.filters {
        match f {
            MetaExpr::BinOp {
                op: MetaBinOp::Eq,
                lhs,
                rhs,
            } if is_const_like(lhs) || is_const_like(rhs) => {
                let div = (base / 4).max(16);
                est = (est / div).max(1);
            }
            _ => {
                est = (est / 2).max(1);
            }
        }
    }
    est
}

fn optimize_join_cluster(
    mut atoms: Vec<ScanAtom>,
    mut preds: Vec<MetaExpr>,
    stats: &TableStats,
    annotations: &RuleAnnotations,
    rule_span: Span,
    demand: &mut IndexDemand,
    warnings: &mut Vec<PlanWarning>,
    registry: &TableRegistry,
    used_cols_map: &HashMap<VarId, BTreeSet<String>>,
) -> RelPlan {
    if atoms.is_empty() {
        let mut plan = RelPlan::UnitRow;
        for p in preds {
            plan = RelPlan::Filter {
                input: Box::new(plan),
                pred: p,
            };
        }
        return plan;
    }

    // Pass 2: Early Filter Pushdown (single-variable atomic predicates onto leaf Scan)
    let mut remaining_preds = Vec::new();
    for p in preds.drain(..) {
        let mut fvs = BTreeSet::new();
        free_vars_expr(&p, &mut fvs);
        if fvs.len() == 1 {
            let v = *fvs.iter().next().unwrap();
            if let Some(atom) = atoms.iter_mut().find(|a| a.bind == v) {
                atom.filters.push(p);
                continue;
            }
        }
        remaining_preds.push(p);
    }

    // Populate projection pruning `used_cols` on each Scan atom
    for atom in &mut atoms {
        if let Some(cols) = used_cols_map.get(&atom.bind) {
            atom.used_cols = cols.iter().cloned().collect();
        }
    }

    // Check WCOJ for >= 3-way cyclic joins
    if atoms.iter().all(|a| a.filters.is_empty()) {
        if let Some((relations, join_vars, leftover)) = detect_wcoj_cycle(&atoms, &remaining_preds)
        {
            for rel in &relations {
                let fps: Vec<FieldPath> = rel
                    .var_cols
                    .iter()
                    .map(|(c, _)| FieldPath(vec![c.clone()]))
                    .collect();
                demand.request(rel.table, fps);
            }
            let mut plan = RelPlan::WcojJoin {
                relations,
                join_vars,
            };
            for p in leftover {
                plan = RelPlan::Filter {
                    input: Box::new(plan),
                    pred: p,
                };
            }
            return plan;
        }
    }

    // Pass 3 & 4: Cardinality-driven join reordering + HashJoin lifting
    let mut bound_vars: BTreeSet<VarId> = BTreeSet::new();
    // Pick smallest estimated cardinality first
    let first_idx = (0..atoms.len())
        .min_by_key(|&i| (estimate_atom_cardinality(&atoms[i], stats), i))
        .unwrap();
    let first = atoms.remove(first_idx);
    bound_vars.insert(first.bind);
    let mut current: RelPlan = RelPlan::Scan {
        table: first.table,
        scope: first.scope,
        delta: first.delta,
        bind: first.bind,
        filters: first.filters,
        used_cols: first.used_cols,
    };
    let mut prev_table_name = registry
        .get(first.table)
        .map(|s| s.canonical_name.clone())
        .unwrap_or_else(|| format!("table#{}", first.table.0));

    while !atoms.is_empty() {
        // Choose next atom: prefer connected (has equi-join predicate with bound_vars), tie-break by smallest est cardinality
        let mut best_idx = 0usize;
        let mut best_score = (true, usize::MAX, usize::MAX);
        for (i, atom) in atoms.iter().enumerate() {
            let has_join = remaining_preds
                .iter()
                .any(|p| extract_probe_against_bound(p, atom.bind, &bound_vars).is_some());
            let card = estimate_atom_cardinality(atom, stats);
            let score = (!has_join, card, i);
            if score < best_score {
                best_score = score;
                best_idx = i;
            }
        }
        let next = atoms.remove(best_idx);
        let mut join_keys_right: Vec<FieldPath> = Vec::new();
        let mut join_keys_left: Vec<MetaExpr> = Vec::new();
        let mut next_remaining = Vec::with_capacity(remaining_preds.len());
        for p in remaining_preds {
            if let Some((fp, lexpr)) = extract_probe_against_bound(&p, next.bind, &bound_vars) {
                join_keys_right.push(fp);
                join_keys_left.push(lexpr);
            } else {
                next_remaining.push(p);
            }
        }
        remaining_preds = next_remaining;
        bound_vars.insert(next.bind);

        let next_name = registry
            .get(next.table)
            .map(|s| s.canonical_name.clone())
            .unwrap_or_else(|| format!("table#{}", next.table.0));

        if !join_keys_right.is_empty() {
            demand.request(next.table, join_keys_right.clone());
            current = RelPlan::HashJoin {
                left: Box::new(current),
                left_keys: join_keys_left,
                right_table: next.table,
                right_scope: next.scope,
                right_delta: next.delta,
                right_keys: join_keys_right,
                right_filters: next.filters,
                bind_right: next.bind,
            };
        } else {
            if !annotations.allow_cartesian {
                warnings.push(PlanWarning {
                    code: "W-META-CARTESIAN",
                    span: rule_span,
                    message: format!(
                        "W-META-CARTESIAN: joining `{prev_table_name}` and `{next_name}` shares zero join keys; consider adding a keyed `{{ field = ... }}` probe or `#[allow(meta-cartesian)]`"
                    ),
                });
            }
            current = RelPlan::CrossJoin {
                left: Box::new(current),
                right: Box::new(RelPlan::Scan {
                    table: next.table,
                    scope: next.scope,
                    delta: next.delta,
                    bind: next.bind,
                    filters: next.filters,
                    used_cols: next.used_cols,
                }),
            };
        }
        prev_table_name = next_name;
    }

    for p in remaining_preds {
        current = RelPlan::Filter {
            input: Box::new(current),
            pred: p,
        };
    }
    current
}

#[crate::grows_stack]
fn collect_used_cols_plan(plan: &RelPlan, out: &mut HashMap<VarId, BTreeSet<String>>) {
    match plan {
        RelPlan::Filter { input, pred } => {
            collect_used_cols_expr(pred, out);
            collect_used_cols_plan(input, out);
        }
        RelPlan::Let { input, expr, .. } | RelPlan::FlatMap { input, expr, .. } => {
            collect_used_cols_expr(expr, out);
            collect_used_cols_plan(input, out);
        }
        RelPlan::LatticeProbe { key_exprs, .. } => {
            for k in key_exprs {
                collect_used_cols_expr(k, out);
            }
        }
        RelPlan::EmitTable {
            input, row_expr, ..
        } => {
            collect_used_cols_expr(row_expr, out);
            collect_used_cols_plan(input, out);
        }
        RelPlan::JoinLattice {
            input,
            key_expr,
            val_expr,
            ..
        } => {
            collect_used_cols_expr(key_expr, out);
            collect_used_cols_expr(val_expr, out);
            collect_used_cols_plan(input, out);
        }
        RelPlan::CrossJoin { left, right } => {
            collect_used_cols_plan(left, out);
            collect_used_cols_plan(right, out);
        }
        RelPlan::HashJoin {
            left, left_keys, ..
        } => {
            for k in left_keys {
                collect_used_cols_expr(k, out);
            }
            collect_used_cols_plan(left, out);
        }
        RelPlan::SemiJoin { input, subplan } | RelPlan::AntiJoin { input, subplan, .. } => {
            collect_used_cols_plan(input, out);
            collect_used_cols_plan(subplan, out);
        }
        RelPlan::GroupBy {
            input, key_expr, ..
        }
        | RelPlan::SortBy {
            input, key_expr, ..
        } => {
            collect_used_cols_expr(key_expr, out);
            collect_used_cols_plan(input, out);
        }
        RelPlan::ToList { input, .. } => collect_used_cols_plan(input, out),
        RelPlan::Reach { edge_plan, .. } => collect_used_cols_plan(edge_plan, out),
        _ => {}
    }
}

#[crate::grows_stack]
fn optimize_node(
    plan: RelPlan,
    stats: &TableStats,
    annotations: &RuleAnnotations,
    rule_span: Span,
    demand: &mut IndexDemand,
    warnings: &mut Vec<PlanWarning>,
    registry: &TableRegistry,
    used_cols_map: &HashMap<VarId, BTreeSet<String>>,
) -> RelPlan {
    // Try flattening join/filter clusters first
    let mut atoms = Vec::new();
    let mut preds = Vec::new();
    if flatten_join_cluster(&plan, &mut atoms, &mut preds) && !atoms.is_empty() {
        return optimize_join_cluster(
            atoms,
            preds,
            stats,
            annotations,
            rule_span,
            demand,
            warnings,
            registry,
            used_cols_map,
        );
    }

    match plan {
        RelPlan::EmitTable {
            input,
            target,
            row_expr,
            span,
        } => RelPlan::EmitTable {
            input: Box::new(optimize_node(
                *input,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
            target,
            row_expr,
            span,
        },
        RelPlan::JoinLattice {
            input,
            target,
            key_expr,
            val_expr,
            span,
        } => RelPlan::JoinLattice {
            input: Box::new(optimize_node(
                *input,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
            target,
            key_expr,
            val_expr,
            span,
        },
        RelPlan::Filter { input, pred } => {
            let opt_in = optimize_node(
                *input,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            );
            match opt_in {
                RelPlan::CrossJoin { left, right } if matches!(right.as_ref(), RelPlan::Scan { .. }) => {
                    let mut left_vars = Vec::new();
                    collect_bound_vars(&left, &mut left_vars);
                    let left_set: BTreeSet<VarId> = left_vars.into_iter().collect();
                    let right_bind = match right.as_ref() {
                        RelPlan::Scan { bind, .. } => *bind,
                        _ => unreachable!(),
                    };
                    if let Some((fp, lexpr)) = extract_probe_against_bound(&pred, right_bind, &left_set) {
                        let RelPlan::Scan {
                            table,
                            scope,
                            delta,
                            bind,
                            filters,
                            ..
                        } = *right
                        else {
                            unreachable!();
                        };
                        demand.request(table, vec![fp.clone()]);
                        return RelPlan::HashJoin {
                            left,
                            left_keys: vec![lexpr],
                            right_table: table,
                            right_scope: scope,
                            right_delta: delta,
                            right_keys: vec![fp],
                            right_filters: filters,
                            bind_right: bind,
                        };
                    }
                    RelPlan::Filter {
                        input: Box::new(RelPlan::CrossJoin { left, right }),
                        pred,
                    }
                }
                RelPlan::HashJoin {
                    left,
                    mut left_keys,
                    right_table,
                    right_scope,
                    right_delta,
                    mut right_keys,
                    mut right_filters,
                    bind_right,
                } => {
                    let mut left_vars = Vec::new();
                    collect_bound_vars(&left, &mut left_vars);
                    let left_set: BTreeSet<VarId> = left_vars.into_iter().collect();
                    if let Some((fp, lexpr)) = extract_probe_against_bound(&pred, bind_right, &left_set) {
                        left_keys.push(lexpr);
                        right_keys.push(fp);
                        demand.request(right_table, right_keys.clone());
                        return RelPlan::HashJoin {
                            left,
                            left_keys,
                            right_table,
                            right_scope,
                            right_delta,
                            right_keys,
                            right_filters,
                            bind_right,
                        };
                    }
                    let mut fvs = BTreeSet::new();
                    free_vars_expr(&pred, &mut fvs);
                    if fvs.len() == 1 && fvs.contains(&bind_right) {
                        right_filters.push(pred);
                        return RelPlan::HashJoin {
                            left,
                            left_keys,
                            right_table,
                            right_scope,
                            right_delta,
                            right_keys,
                            right_filters,
                            bind_right,
                        };
                    }
                    RelPlan::Filter {
                        input: Box::new(RelPlan::HashJoin {
                            left,
                            left_keys,
                            right_table,
                            right_scope,
                            right_delta,
                            right_keys,
                            right_filters,
                            bind_right,
                        }),
                        pred,
                    }
                }
                other => RelPlan::Filter {
                    input: Box::new(other),
                    pred,
                },
            }
        }
        RelPlan::Let { input, bind, expr } => RelPlan::Let {
            input: Box::new(optimize_node(
                *input,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
            bind,
            expr,
        },
        RelPlan::FlatMap { input, expr, bind } => RelPlan::FlatMap {
            input: Box::new(optimize_node(
                *input,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
            expr,
            bind,
        },
        RelPlan::SemiJoin { input, subplan } => RelPlan::SemiJoin {
            input: Box::new(optimize_node(
                *input,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
            subplan: Box::new(optimize_node(
                *subplan,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
        },
        RelPlan::AntiJoin {
            input,
            probe_keys,
            subplan,
        } => RelPlan::AntiJoin {
            input: Box::new(optimize_node(
                *input,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
            probe_keys,
            subplan: Box::new(optimize_node(
                *subplan,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
        },
        RelPlan::GroupBy {
            input,
            key_expr,
            bind_key,
            bind_rows,
        } => RelPlan::GroupBy {
            input: Box::new(optimize_node(
                *input,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
            key_expr,
            bind_key,
            bind_rows,
        },
        RelPlan::SortBy {
            input,
            key_expr,
            bind_list,
        } => RelPlan::SortBy {
            input: Box::new(optimize_node(
                *input,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
            key_expr,
            bind_list,
        },
        RelPlan::ToList { input, bind_list } => RelPlan::ToList {
            input: Box::new(optimize_node(
                *input,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
            bind_list,
        },
        RelPlan::Reach {
            reflexive,
            edge_plan,
            src_seed,
            dst_seed,
            bind_src,
            bind_dst,
        } => RelPlan::Reach {
            reflexive,
            edge_plan: Box::new(optimize_node(
                *edge_plan,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
            src_seed,
            dst_seed,
            bind_src,
            bind_dst,
        },
        RelPlan::CrossJoin { left, right } => RelPlan::CrossJoin {
            left: Box::new(optimize_node(
                *left,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
            right: Box::new(optimize_node(
                *right,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
        },
        RelPlan::HashJoin {
            left,
            left_keys,
            right_table,
            right_scope,
            right_delta,
            right_keys,
            right_filters,
            bind_right,
        } => RelPlan::HashJoin {
            left: Box::new(optimize_node(
                *left,
                stats,
                annotations,
                rule_span,
                demand,
                warnings,
                registry,
                used_cols_map,
            )),
            left_keys,
            right_table,
            right_scope,
            right_delta,
            right_keys,
            right_filters,
            bind_right,
        },
        other => other,
    }
}

pub fn canonical_plan_hash(plan: &RelPlan) -> u64 {
    let dbg = format!("{plan:?}");
    meta_hash_64(dbg.as_bytes())
}

fn input_of_sink(plan: &RelPlan) -> Option<&RelPlan> {
    match plan {
        RelPlan::EmitTable { input, .. } | RelPlan::JoinLattice { input, .. } => Some(input),
        _ => None,
    }
}

fn replace_sink_input(plan: RelPlan, new_in: RelPlan) -> RelPlan {
    match plan {
        RelPlan::EmitTable {
            target,
            row_expr,
            span,
            ..
        } => RelPlan::EmitTable {
            input: Box::new(new_in),
            target,
            row_expr,
            span,
        },
        RelPlan::JoinLattice {
            target,
            key_expr,
            val_expr,
            span,
            ..
        } => RelPlan::JoinLattice {
            input: Box::new(new_in),
            target,
            key_expr,
            val_expr,
            span,
        },
        other => other,
    }
}

/// Optimize a single rule plan (Passes 1–4).
pub fn optimize_plan(
    rule: &mut CompiledRulePlan,
    stats: &TableStats,
    registry: &TableRegistry,
    demand: &mut IndexDemand,
) -> Vec<PlanWarning> {
    let mut used_cols_map = HashMap::new();
    collect_used_cols_plan(&rule.plan, &mut used_cols_map);
    let mut warnings = Vec::new();
    let old = std::mem::replace(&mut rule.plan, RelPlan::Empty);
    rule.plan = optimize_node(
        old,
        stats,
        &rule.annotations,
        rule.span,
        demand,
        &mut warnings,
        registry,
        &used_cols_map,
    );
    warnings
}

#[crate::grows_stack]
fn plan_contains_sink(plan: &RelPlan) -> bool {
    match plan {
        RelPlan::EmitTable { .. } | RelPlan::JoinLattice { .. } => true,
        RelPlan::Filter { input, .. }
        | RelPlan::Let { input, .. }
        | RelPlan::FlatMap { input, .. }
        | RelPlan::GroupBy { input, .. }
        | RelPlan::SortBy { input, .. }
        | RelPlan::ToList { input, .. } => plan_contains_sink(input),
        RelPlan::HashJoin { left, .. } => plan_contains_sink(left),
        RelPlan::CrossJoin { left, right } => plan_contains_sink(left) || plan_contains_sink(right),
        RelPlan::SemiJoin { input, subplan } | RelPlan::AntiJoin { input, subplan, .. } => {
            plan_contains_sink(input) || plan_contains_sink(subplan)
        }
        RelPlan::Reach { edge_plan, .. } => plan_contains_sink(edge_plan),
        _ => false,
    }
}

#[crate::grows_stack]
fn expr_has_closure(e: &MetaExpr) -> bool {
    match e {
        MetaExpr::Closure { .. } => true,
        MetaExpr::FieldProj { base, .. } => expr_has_closure(base),
        MetaExpr::BinOp { lhs, rhs, .. } => expr_has_closure(lhs) || expr_has_closure(rhs),
        MetaExpr::Tuple(xs) => xs.iter().any(expr_has_closure),
        MetaExpr::Record { fields, .. } => fields.iter().any(|(_, v)| expr_has_closure(v)),
        MetaExpr::LintRow { code, at, message, .. } => {
            expr_has_closure(code) || expr_has_closure(at) || expr_has_closure(message)
        }
        MetaExpr::LintAllowed { diag, .. } => expr_has_closure(diag),
        MetaExpr::InScope { owner, export, .. } => expr_has_closure(owner) || export.as_ref().is_some_and(|(_, e)| expr_has_closure(e)),
        MetaExpr::ShortestWitness { row_expr, .. } => expr_has_closure(row_expr),
        MetaExpr::Any(p) | MetaExpr::None(p) | MetaExpr::Count(p) => plan_has_closure(p),
        _ => false,
    }
}

/// Call `f` on every expression of `plan`, outermost first, including the
/// expressions of sub-plans (aggregates, semi-joins, reachability edges).
/// An expression `f` replaces is not entered further.
#[crate::grows_stack]
pub fn for_each_expr_mut(plan: &mut RelPlan, f: &mut dyn FnMut(&mut MetaExpr)) {
    match plan {
        RelPlan::Scan { filters, .. } => filters.iter_mut().for_each(|e| visit_expr_mut(e, f)),
        RelPlan::LatticeProbe { key_exprs, .. } => key_exprs.iter_mut().for_each(|e| visit_expr_mut(e, f)),
        RelPlan::HashJoin { left, left_keys, right_filters, .. } => {
            for_each_expr_mut(left, f);
            left_keys.iter_mut().chain(right_filters.iter_mut()).for_each(|e| visit_expr_mut(e, f));
        }
        RelPlan::CrossJoin { left, right } => {
            for_each_expr_mut(left, f);
            for_each_expr_mut(right, f);
        }
        RelPlan::Filter { input, pred: e }
        | RelPlan::Let { input, expr: e, .. }
        | RelPlan::FlatMap { input, expr: e, .. }
        | RelPlan::GroupBy { input, key_expr: e, .. }
        | RelPlan::SortBy { input, key_expr: e, .. }
        | RelPlan::EmitTable { input, row_expr: e, .. } => {
            for_each_expr_mut(input, f);
            visit_expr_mut(e, f);
        }
        RelPlan::Reach { edge_plan, src_seed, dst_seed, .. } => {
            for_each_expr_mut(edge_plan, f);
            src_seed.iter_mut().chain(dst_seed.iter_mut()).for_each(|e| visit_expr_mut(e, f));
        }
        RelPlan::SemiJoin { input, subplan } => {
            for_each_expr_mut(input, f);
            for_each_expr_mut(subplan, f);
        }
        RelPlan::AntiJoin { input, probe_keys, subplan } => {
            for_each_expr_mut(input, f);
            probe_keys.iter_mut().for_each(|e| visit_expr_mut(e, f));
            for_each_expr_mut(subplan, f);
        }
        RelPlan::ToList { input, .. } => for_each_expr_mut(input, f),
        RelPlan::ShortestWitness { row_expr, .. } => visit_expr_mut(row_expr, f),
        RelPlan::JoinLattice { input, key_expr, val_expr, .. } => {
            for_each_expr_mut(input, f);
            visit_expr_mut(key_expr, f);
            visit_expr_mut(val_expr, f);
        }
        RelPlan::Empty | RelPlan::UnitRow | RelPlan::WcojJoin { .. } | RelPlan::MaterializeRef { .. } => {}
    }
}

#[crate::grows_stack]
fn visit_expr_mut(e: &mut MetaExpr, f: &mut dyn FnMut(&mut MetaExpr)) {
    f(e);
    match e {
        MetaExpr::FieldProj { base, .. } => visit_expr_mut(base, f),
        MetaExpr::Tuple(xs) => xs.iter_mut().for_each(|x| visit_expr_mut(x, f)),
        MetaExpr::Record { fields, .. } => fields.iter_mut().for_each(|(_, x)| visit_expr_mut(x, f)),
        MetaExpr::BinOp { lhs, rhs, .. } => {
            visit_expr_mut(lhs, f);
            visit_expr_mut(rhs, f);
        }
        MetaExpr::LintRow { code, at, message, .. } => {
            visit_expr_mut(code, f);
            visit_expr_mut(at, f);
            visit_expr_mut(message, f);
        }
        MetaExpr::LintAllowed { diag, .. } => visit_expr_mut(diag, f),
        MetaExpr::InScope { owner, export, .. } => {
            visit_expr_mut(owner, f);
            if let Some((_, e)) = export {
                visit_expr_mut(e, f);
            }
        }
        MetaExpr::Any(p) | MetaExpr::None(p) | MetaExpr::Count(p) => for_each_expr_mut(p, f),
        MetaExpr::ShortestWitness { row_expr, .. } => visit_expr_mut(row_expr, f),
        MetaExpr::Var(_)
        | MetaExpr::LitBool(_)
        | MetaExpr::LitInt(_)
        | MetaExpr::LitNat(_)
        | MetaExpr::LitStr(_)
        | MetaExpr::LitSym(_)
        | MetaExpr::LitUnit
        | MetaExpr::Const(_)
        | MetaExpr::Closure { .. } => {}
    }
}

/// Whether a plan calls compiled closures. A closure is the checker's code
/// for one rule site, so such a plan runs only where its rule was checked:
/// not in a standalone `cinch meta query`, and not in another package.
#[crate::grows_stack]
pub fn plan_has_closure(plan: &RelPlan) -> bool {
    match plan {
        RelPlan::Scan { filters, .. } => filters.iter().any(expr_has_closure),
        RelPlan::LatticeProbe { key_exprs, .. } => key_exprs.iter().any(expr_has_closure),
        RelPlan::HashJoin {
            left,
            left_keys,
            right_filters,
            ..
        } => {
            plan_has_closure(left)
                || left_keys.iter().any(expr_has_closure)
                || right_filters.iter().any(expr_has_closure)
        }
        RelPlan::CrossJoin { left, right } => plan_has_closure(left) || plan_has_closure(right),
        RelPlan::Filter { input, pred } => plan_has_closure(input) || expr_has_closure(pred),
        RelPlan::Let { input, expr, .. } | RelPlan::FlatMap { input, expr, .. } => {
            plan_has_closure(input) || expr_has_closure(expr)
        }
        RelPlan::Reach { edge_plan, src_seed, dst_seed, .. } => {
            plan_has_closure(edge_plan)
                || src_seed.as_ref().is_some_and(expr_has_closure)
                || dst_seed.as_ref().is_some_and(expr_has_closure)
        }
        RelPlan::SemiJoin { input, subplan } | RelPlan::AntiJoin { input, subplan, .. } => {
            plan_has_closure(input) || plan_has_closure(subplan)
        }
        RelPlan::GroupBy {
            input, key_expr, ..
        }
        | RelPlan::SortBy {
            input, key_expr, ..
        } => plan_has_closure(input) || expr_has_closure(key_expr),
        RelPlan::ToList { input, .. } => plan_has_closure(input),
        RelPlan::ShortestWitness { row_expr, .. } => expr_has_closure(row_expr),
        RelPlan::EmitTable {
            input, row_expr, ..
        } => plan_has_closure(input) || expr_has_closure(row_expr),
        RelPlan::JoinLattice {
            input,
            key_expr,
            val_expr,
            ..
        } => plan_has_closure(input) || expr_has_closure(key_expr) || expr_has_closure(val_expr),
        _ => false,
    }
}

#[crate::grows_stack]
fn collect_bound_vars(plan: &RelPlan, out: &mut Vec<VarId>) {
    match plan {
        RelPlan::Scan { bind, .. }
        | RelPlan::LatticeProbe { bind, .. }
        | RelPlan::MaterializeRef { bind, .. } => out.push(*bind),
        RelPlan::HashJoin {
            left, bind_right, ..
        } => {
            collect_bound_vars(left, out);
            out.push(*bind_right);
        }
        RelPlan::CrossJoin { left, right } => {
            collect_bound_vars(left, out);
            collect_bound_vars(right, out);
        }
        RelPlan::WcojJoin {
            relations,
            join_vars,
        } => {
            for r in relations {
                out.push(r.bind);
            }
            for v in join_vars {
                out.push(*v);
            }
        }
        RelPlan::Filter { input, .. }
        | RelPlan::SemiJoin { input, .. }
        | RelPlan::AntiJoin { input, .. } => collect_bound_vars(input, out),
        RelPlan::Let { input, bind, .. } | RelPlan::FlatMap { input, bind, .. } => {
            collect_bound_vars(input, out);
            out.push(*bind);
        }
        RelPlan::Reach {
            bind_src,
            bind_dst,
            ..
        } => {
            out.push(*bind_src);
            out.push(*bind_dst);
        }
        RelPlan::GroupBy {
            bind_key,
            bind_rows,
            ..
        } => {
            out.push(*bind_key);
            out.push(*bind_rows);
        }
        RelPlan::SortBy { bind_list, .. } | RelPlan::ToList { bind_list, .. } => {
            out.push(*bind_list);
        }
        RelPlan::ShortestWitness { bind_path, .. } => {
            out.push(*bind_path);
        }
        RelPlan::EmitTable { input, .. } | RelPlan::JoinLattice { input, .. } => {
            collect_bound_vars(input, out);
        }
        RelPlan::Empty | RelPlan::UnitRow => {}
    }
}

fn cse_subplan_hash(plan: &RelPlan, module: &str) -> u64 {
    let base = canonical_plan_hash(plan);
    if plan_has_closure(plan) {
        meta_hash_64(format!("{base}:{module}").as_bytes())
    } else {
        base
    }
}

/// Pass 5: Cross-rule CSE & `#[materialize]` deduplication across a batch of rules.
pub fn deduplicate_subplans(rules: &mut [CompiledRulePlan]) -> Vec<MaterializedSubquery> {
    let mut counts: BTreeMap<u64, usize> = BTreeMap::new();
    let mut sample: BTreeMap<u64, RelPlan> = BTreeMap::new();
    let mut forced: BTreeSet<u64> = BTreeSet::new();

    for r in rules.iter() {
        if let Some(sub) = input_of_sink(&r.plan) {
            if matches!(sub, RelPlan::Empty | RelPlan::UnitRow | RelPlan::MaterializeRef { .. })
                || plan_contains_sink(sub)
            {
                continue;
            }
            let h = cse_subplan_hash(sub, &r.module);
            *counts.entry(h).or_insert(0) += 1;
            sample.entry(h).or_insert_with(|| sub.clone());
            if r.annotations.materialize {
                forced.insert(h);
            }
        }
    }

    let mut mats = Vec::new();
    let mut hash_to_mat: HashMap<u64, u32> = HashMap::new();
    let mut sample_vars_by_mat: HashMap<u32, Vec<VarId>> = HashMap::new();
    for (h, cnt) in counts {
        if cnt >= 2 || forced.contains(&h) {
            let mat_id = mats.len() as u32;
            let plan = sample.remove(&h).unwrap();
            let mut s_vars = Vec::new();
            collect_bound_vars(&plan, &mut s_vars);
            sample_vars_by_mat.insert(mat_id, s_vars);
            hash_to_mat.insert(h, mat_id);
            mats.push(MaterializedSubquery {
                mat_id,
                fingerprint: h,
                plan,
            });
        }
    }

    for r in rules.iter_mut() {
        if let Some(sub) = input_of_sink(&r.plan) {
            if plan_contains_sink(sub) {
                continue;
            }
            let h = cse_subplan_hash(sub, &r.module);
            if let Some(&mat_id) = hash_to_mat.get(&h) {
                let mut c_vars = Vec::new();
                collect_bound_vars(sub, &mut c_vars);
                let s_vars = sample_vars_by_mat.get(&mat_id).map(Vec::as_slice).unwrap_or(&[]);
                let var_remap: Vec<(VarId, VarId)> =
                    s_vars.iter().copied().zip(c_vars.iter().copied()).collect();
                let bind = c_vars.first().copied().unwrap_or(VarId(0));
                let old = std::mem::replace(&mut r.plan, RelPlan::Empty);
                r.plan = replace_sink_input(
                    old,
                    RelPlan::MaterializeRef {
                        mat_id,
                        bind,
                        var_remap,
                    },
                );
            }
        }
    }
    mats
}

// ============================================================================
// Span-free `RelPlan` / `CompiledRulePlan` JSON codec (for `CINCHPK1` `meta_rules`)
// ============================================================================

fn scope_to_str(s: MetaScope) -> &'static str {
    match s {
        MetaScope::Local => "local",
        MetaScope::Package => "package",
        MetaScope::World => "world",
    }
}

fn scope_from_str(s: &str) -> MetaScope {
    match s {
        "package" => MetaScope::Package,
        "world" => MetaScope::World,
        _ => MetaScope::Local,
    }
}

fn table_name_or_id(reg: &TableRegistry, id: TableId) -> String {
    reg.get_by_id(id)
        .map(|s| s.canonical_name.clone())
        .unwrap_or_else(|| format!("#{}", id.0))
}

fn resolve_table_name_or_id(reg: &TableRegistry, name: &str) -> Option<TableId> {
    if let Some(rest) = name.strip_prefix('#') {
        rest.parse::<u32>().ok().map(TableId)
    } else {
        reg.id_of(name)
    }
}

fn binop_to_str(op: MetaBinOp) -> &'static str {
    match op {
        MetaBinOp::Eq => "Eq",
        MetaBinOp::Ne => "Ne",
    }
}

fn binop_from_str(s: &str) -> Option<MetaBinOp> {
    Some(match s {
        "Eq" => MetaBinOp::Eq,
        "Ne" => MetaBinOp::Ne,
        _ => return None,
    })
}

#[crate::grows_stack]
fn expr_to_serde(e: &MetaExpr, reg: &TableRegistry) -> serde_json::Value {
    use serde_json::json;
    match e {
        MetaExpr::Var(v) => json!({"k": "Var", "id": v.0}),
        MetaExpr::LitBool(b) => json!({"k": "LitBool", "v": b}),
        MetaExpr::LitInt(i) => json!({"k": "LitInt", "v": i.to_string()}),
        MetaExpr::LitNat(n) => json!({"k": "LitNat", "v": n.to_string()}),
        MetaExpr::LitStr(s) => json!({"k": "LitStr", "v": s}),
        MetaExpr::LitSym(s) => json!({"k": "LitSym", "v": s}),
        MetaExpr::LitUnit => json!({"k": "LitUnit"}),
        MetaExpr::Const(v) => json!({"k": "Const", "v": crate::meta_tables::MetaData::to_canonical_json(v)}),
        MetaExpr::FieldProj { base, field } => json!({"k": "FieldProj", "base": expr_to_serde(base, reg), "field": field}),
        MetaExpr::Tuple(xs) => json!({"k": "Tuple", "xs": xs.iter().map(|x| expr_to_serde(x, reg)).collect::<Vec<_>>()}),
        MetaExpr::Closure { site, args } => json!({"k": "Closure", "site": site, "args": args.iter().map(|a| a.0).collect::<Vec<_>>()}),
        MetaExpr::LintRow { severity, code, at, message } => json!({
            "k": "LintRow",
            "severity": severity,
            "code": expr_to_serde(code, reg),
            "at": expr_to_serde(at, reg),
            "message": expr_to_serde(message, reg),
        }),
        MetaExpr::LintAllowed { allow, diag } => json!({"k": "LintAllowed", "allow": allow.0, "diag": expr_to_serde(diag, reg)}),
        MetaExpr::InScope { owner, scope, export } => json!({
            "k": "InScope",
            "owner": expr_to_serde(owner, reg),
            "scope": scope_to_str(*scope),
            "export": export.as_ref().map(|(key, e)| json!({
                "key": match key {
                    ExportKey::Flag => "flag",
                    ExportKey::Symbol => "symbol",
                    ExportKey::Representation => "representation",
                },
                "e": expr_to_serde(e, reg),
            })),
        }),
        MetaExpr::Record { ctor, fields } => json!({
            "k": "Record",
            "ctor": ctor,
            "fields": fields.iter().map(|(n, x)| json!([n, expr_to_serde(x, reg)])).collect::<Vec<_>>(),
        }),
        MetaExpr::BinOp { op, lhs, rhs } => json!({"k": "BinOp", "op": binop_to_str(*op), "lhs": expr_to_serde(lhs, reg), "rhs": expr_to_serde(rhs, reg)}),
        MetaExpr::Any(p) => json!({"k": "Any", "p": rel_plan_to_serde(p, reg)}),
        MetaExpr::None(p) => json!({"k": "None", "p": rel_plan_to_serde(p, reg)}),
        MetaExpr::Count(p) => json!({"k": "Count", "p": rel_plan_to_serde(p, reg)}),
        MetaExpr::ShortestWitness { table, row_expr } => json!({"k": "ShortestWitness", "table": table_name_or_id(reg, *table), "row": expr_to_serde(row_expr, reg)}),
    }
}

#[crate::grows_stack]
fn expr_from_serde(v: &serde_json::Value, reg: &TableRegistry) -> Option<MetaExpr> {
    match v.get("k")?.as_str()? {
        "Var" => Some(MetaExpr::Var(VarId(v.get("id")?.as_u64()? as u32))),
        "LitBool" => Some(MetaExpr::LitBool(v.get("v")?.as_bool()?)),
        "LitInt" => Some(MetaExpr::LitInt(v.get("v")?.as_str()?.parse().ok()?)),
        "LitNat" => Some(MetaExpr::LitNat(v.get("v")?.as_str()?.parse().ok()?)),
        "LitStr" => Some(MetaExpr::LitStr(v.get("v")?.as_str()?.to_string())),
        "LitSym" => Some(MetaExpr::LitSym(v.get("v")?.as_str()?.to_string())),
        "LitUnit" => Some(MetaExpr::LitUnit),
        "Const" => Some(MetaExpr::Const(
            <crate::meta_tables::MetaValue as crate::meta_tables::MetaData>::from_canonical_json(v.get("v")?).ok()?,
        )),
        "FieldProj" => Some(MetaExpr::FieldProj {
            base: Box::new(expr_from_serde(v.get("base")?, reg)?),
            field: v.get("field")?.as_str()?.to_string(),
        }),
        "Tuple" => Some(MetaExpr::Tuple(
            v.get("xs")?.as_array()?.iter().map(|x| expr_from_serde(x, reg)).collect::<Option<Vec<_>>>()?,
        )),
        "Record" => {
            let ctor = v.get("ctor").and_then(|c| c.as_str().map(str::to_string));
            let mut fields = Vec::new();
            for pair in v.get("fields")?.as_array()? {
                let arr = pair.as_array()?;
                fields.push((arr.first()?.as_str()?.to_string(), expr_from_serde(arr.get(1)?, reg)?));
            }
            Some(MetaExpr::Record { ctor, fields })
        }
        "BinOp" => Some(MetaExpr::BinOp {
            op: binop_from_str(v.get("op")?.as_str()?)?,
            lhs: Box::new(expr_from_serde(v.get("lhs")?, reg)?),
            rhs: Box::new(expr_from_serde(v.get("rhs")?, reg)?),
        }),
        "Closure" => Some(MetaExpr::Closure {
            site: v.get("site")?.as_u64()? as u32,
            args: v
                .get("args")?
                .as_array()?
                .iter()
                .map(|a| a.as_u64().map(|n| VarId(n as u32)))
                .collect::<Option<Vec<_>>>()?,
        }),
        "LintRow" => Some(MetaExpr::LintRow {
            severity: v.get("severity")?.as_str()?.to_string(),
            code: Box::new(expr_from_serde(v.get("code")?, reg)?),
            at: Box::new(expr_from_serde(v.get("at")?, reg)?),
            message: Box::new(expr_from_serde(v.get("message")?, reg)?),
        }),
        "LintAllowed" => Some(MetaExpr::LintAllowed {
            allow: VarId(v.get("allow")?.as_u64()? as u32),
            diag: Box::new(expr_from_serde(v.get("diag")?, reg)?),
        }),
        "InScope" => Some(MetaExpr::InScope {
            owner: Box::new(expr_from_serde(v.get("owner")?, reg)?),
            scope: scope_from_str(v.get("scope")?.as_str()?),
            export: match v.get("export") {
                None | Some(serde_json::Value::Null) => None,
                Some(x) => Some((
                    match x.get("key")?.as_str()? {
                        "flag" => ExportKey::Flag,
                        "symbol" => ExportKey::Symbol,
                        "representation" => ExportKey::Representation,
                        _ => return None,
                    },
                    Box::new(expr_from_serde(x.get("e")?, reg)?),
                )),
            },
        }),
        "Any" => Some(MetaExpr::Any(Box::new(rel_plan_from_serde(v.get("p")?, reg)?))),
        "None" => Some(MetaExpr::None(Box::new(rel_plan_from_serde(v.get("p")?, reg)?))),
        "Count" => Some(MetaExpr::Count(Box::new(rel_plan_from_serde(v.get("p")?, reg)?))),
        "ShortestWitness" => Some(MetaExpr::ShortestWitness {
            table: resolve_table_name_or_id(reg, v.get("table")?.as_str()?)?,
            row_expr: Box::new(expr_from_serde(v.get("row")?, reg)?),
        }),
        _ => None,
    }
}

#[crate::grows_stack]
pub fn rel_plan_to_serde(plan: &RelPlan, reg: &TableRegistry) -> serde_json::Value {
    use serde_json::json;
    match plan {
        RelPlan::Empty => json!({"op": "Empty"}),
        RelPlan::UnitRow => json!({"op": "UnitRow"}),
        RelPlan::Scan { table, scope, delta, bind, filters, used_cols } => json!({
            "op": "Scan",
            "table": table_name_or_id(reg, *table),
            "scope": scope_to_str(*scope),
            "delta": delta,
            "bind": bind.0,
            "filters": filters.iter().map(|f| expr_to_serde(f, reg)).collect::<Vec<_>>(),
            "used_cols": used_cols,
        }),
        RelPlan::LatticeProbe { table, scope, key_exprs, bind } => json!({
            "op": "LatticeProbe",
            "table": table_name_or_id(reg, *table),
            "scope": scope_to_str(*scope),
            "keys": key_exprs.iter().map(|k| expr_to_serde(k, reg)).collect::<Vec<_>>(),
            "bind": bind.0,
        }),
        RelPlan::HashJoin { left, left_keys, right_table, right_scope, right_delta, right_keys, right_filters, bind_right } => json!({
            "op": "HashJoin",
            "left": rel_plan_to_serde(left, reg),
            "left_keys": left_keys.iter().map(|k| expr_to_serde(k, reg)).collect::<Vec<_>>(),
            "right_table": table_name_or_id(reg, *right_table),
            "right_scope": scope_to_str(*right_scope),
            "right_delta": right_delta,
            "right_keys": right_keys.iter().map(|fp| &fp.0).collect::<Vec<_>>(),
            "right_filters": right_filters.iter().map(|f| expr_to_serde(f, reg)).collect::<Vec<_>>(),
            "bind_right": bind_right.0,
        }),
        RelPlan::CrossJoin { left, right } => json!({"op": "CrossJoin", "left": rel_plan_to_serde(left, reg), "right": rel_plan_to_serde(right, reg)}),
        RelPlan::WcojJoin { relations, join_vars } => json!({
            "op": "WcojJoin",
            "relations": relations.iter().map(|a| json!({
                "table": table_name_or_id(reg, a.table),
                "scope": scope_to_str(a.scope),
                "bind": a.bind.0,
                "var_cols": a.var_cols.iter().map(|(c, v)| json!([c, v.0])).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "join_vars": join_vars.iter().map(|v| v.0).collect::<Vec<_>>(),
        }),
        RelPlan::Filter { input, pred } => json!({"op": "Filter", "in": rel_plan_to_serde(input, reg), "pred": expr_to_serde(pred, reg)}),
        RelPlan::Let { input, bind, expr } => json!({"op": "Let", "in": rel_plan_to_serde(input, reg), "bind": bind.0, "expr": expr_to_serde(expr, reg)}),
        RelPlan::FlatMap { input, expr, bind } => json!({"op": "FlatMap", "in": rel_plan_to_serde(input, reg), "expr": expr_to_serde(expr, reg), "bind": bind.0}),
        RelPlan::Reach { reflexive, edge_plan, src_seed, dst_seed, bind_src, bind_dst } => json!({
            "op": "Reach",
            "reflexive": reflexive,
            "edge": rel_plan_to_serde(edge_plan, reg),
            "src": src_seed.as_ref().map(|e| expr_to_serde(e, reg)),
            "dst": dst_seed.as_ref().map(|e| expr_to_serde(e, reg)),
            "bind_src": bind_src.0,
            "bind_dst": bind_dst.0,
        }),
        RelPlan::SemiJoin { input, subplan } => json!({"op": "SemiJoin", "in": rel_plan_to_serde(input, reg), "sub": rel_plan_to_serde(subplan, reg)}),
        RelPlan::AntiJoin { input, probe_keys, subplan } => json!({
            "op": "AntiJoin",
            "in": rel_plan_to_serde(input, reg),
            "keys": probe_keys.iter().map(|k| expr_to_serde(k, reg)).collect::<Vec<_>>(),
            "sub": rel_plan_to_serde(subplan, reg),
        }),
        RelPlan::GroupBy { input, key_expr, bind_key, bind_rows } => json!({
            "op": "GroupBy",
            "in": rel_plan_to_serde(input, reg),
            "key": expr_to_serde(key_expr, reg),
            "bind_key": bind_key.0,
            "bind_rows": bind_rows.0,
        }),
        RelPlan::SortBy { input, key_expr, bind_list } => json!({"op": "SortBy", "in": rel_plan_to_serde(input, reg), "key": expr_to_serde(key_expr, reg), "bind": bind_list.0}),
        RelPlan::ToList { input, bind_list } => json!({"op": "ToList", "in": rel_plan_to_serde(input, reg), "bind": bind_list.0}),
        RelPlan::ShortestWitness { table, scope, row_expr, bind_path } => json!({
            "op": "ShortestWitness",
            "table": table_name_or_id(reg, *table),
            "scope": scope_to_str(*scope),
            "row": expr_to_serde(row_expr, reg),
            "bind": bind_path.0,
        }),
        RelPlan::MaterializeRef { mat_id, bind, var_remap } => json!({
            "op": "MaterializeRef",
            "mat_id": mat_id,
            "bind": bind.0,
            "remap": var_remap.iter().map(|(a, b)| json!([a.0, b.0])).collect::<Vec<_>>(),
        }),
        RelPlan::EmitTable { input, target, row_expr, .. } => json!({
            "op": "EmitTable",
            "in": rel_plan_to_serde(input, reg),
            "target": table_name_or_id(reg, *target),
            "row": expr_to_serde(row_expr, reg),
        }),
        RelPlan::JoinLattice { input, target, key_expr, val_expr, .. } => json!({
            "op": "JoinLattice",
            "in": rel_plan_to_serde(input, reg),
            "target": table_name_or_id(reg, *target),
            "key": expr_to_serde(key_expr, reg),
            "val": expr_to_serde(val_expr, reg),
        }),
    }
}

#[crate::grows_stack]
pub fn rel_plan_from_serde(v: &serde_json::Value, reg: &TableRegistry) -> Option<RelPlan> {
    let sp = Span::new(1, 1);
    match v.get("op")?.as_str()? {
        "Empty" => Some(RelPlan::Empty),
        "UnitRow" => Some(RelPlan::UnitRow),
        "Scan" => Some(RelPlan::Scan {
            table: resolve_table_name_or_id(reg, v.get("table")?.as_str()?)?,
            scope: scope_from_str(v.get("scope")?.as_str()?),
            delta: v.get("delta")?.as_bool()?,
            bind: VarId(v.get("bind")?.as_u64()? as u32),
            filters: v.get("filters")?.as_array()?.iter().map(|e| expr_from_serde(e, reg)).collect::<Option<Vec<_>>>()?,
            used_cols: v.get("used_cols")?.as_array()?.iter().map(|s| s.as_str().map(str::to_string)).collect::<Option<Vec<_>>>()?,
        }),
        "LatticeProbe" => Some(RelPlan::LatticeProbe {
            table: resolve_table_name_or_id(reg, v.get("table")?.as_str()?)?,
            scope: scope_from_str(v.get("scope")?.as_str()?),
            key_exprs: v.get("keys")?.as_array()?.iter().map(|e| expr_from_serde(e, reg)).collect::<Option<Vec<_>>>()?,
            bind: VarId(v.get("bind")?.as_u64()? as u32),
        }),
        "HashJoin" => {
            let mut right_keys = Vec::new();
            for fp in v.get("right_keys")?.as_array()? {
                right_keys.push(FieldPath(
                    fp.as_array()?.iter().map(|s| s.as_str().map(str::to_string)).collect::<Option<Vec<_>>>()?,
                ));
            }
            Some(RelPlan::HashJoin {
                left: Box::new(rel_plan_from_serde(v.get("left")?, reg)?),
                left_keys: v.get("left_keys")?.as_array()?.iter().map(|e| expr_from_serde(e, reg)).collect::<Option<Vec<_>>>()?,
                right_table: resolve_table_name_or_id(reg, v.get("right_table")?.as_str()?)?,
                right_scope: scope_from_str(v.get("right_scope")?.as_str()?),
                right_delta: v.get("right_delta")?.as_bool()?,
                right_keys,
                right_filters: v.get("right_filters")?.as_array()?.iter().map(|e| expr_from_serde(e, reg)).collect::<Option<Vec<_>>>()?,
                bind_right: VarId(v.get("bind_right")?.as_u64()? as u32),
            })
        }
        "CrossJoin" => Some(RelPlan::CrossJoin {
            left: Box::new(rel_plan_from_serde(v.get("left")?, reg)?),
            right: Box::new(rel_plan_from_serde(v.get("right")?, reg)?),
        }),
        "WcojJoin" => {
            let mut relations = Vec::new();
            for r in v.get("relations")?.as_array()? {
                let mut var_cols = Vec::new();
                for pair in r.get("var_cols")?.as_array()? {
                    let arr = pair.as_array()?;
                    var_cols.push((arr.first()?.as_str()?.to_string(), VarId(arr.get(1)?.as_u64()? as u32)));
                }
                relations.push(WcojAtom {
                    table: resolve_table_name_or_id(reg, r.get("table")?.as_str()?)?,
                    scope: scope_from_str(r.get("scope")?.as_str()?),
                    bind: VarId(r.get("bind")?.as_u64()? as u32),
                    var_cols,
                });
            }
            let join_vars = v.get("join_vars")?.as_array()?.iter().map(|x| x.as_u64().map(|n| VarId(n as u32))).collect::<Option<Vec<_>>>()?;
            Some(RelPlan::WcojJoin { relations, join_vars })
        }
        "Filter" => Some(RelPlan::Filter {
            input: Box::new(rel_plan_from_serde(v.get("in")?, reg)?),
            pred: expr_from_serde(v.get("pred")?, reg)?,
        }),
        "Let" => Some(RelPlan::Let {
            input: Box::new(rel_plan_from_serde(v.get("in")?, reg)?),
            bind: VarId(v.get("bind")?.as_u64()? as u32),
            expr: expr_from_serde(v.get("expr")?, reg)?,
        }),
        "FlatMap" => Some(RelPlan::FlatMap {
            input: Box::new(rel_plan_from_serde(v.get("in")?, reg)?),
            expr: expr_from_serde(v.get("expr")?, reg)?,
            bind: VarId(v.get("bind")?.as_u64()? as u32),
        }),
        "Reach" => Some(RelPlan::Reach {
            reflexive: v.get("reflexive")?.as_bool()?,
            edge_plan: Box::new(rel_plan_from_serde(v.get("edge")?, reg)?),
            src_seed: v.get("src").filter(|x| !x.is_null()).map(|x| expr_from_serde(x, reg)).flatten(),
            dst_seed: v.get("dst").filter(|x| !x.is_null()).map(|x| expr_from_serde(x, reg)).flatten(),
            bind_src: VarId(v.get("bind_src")?.as_u64()? as u32),
            bind_dst: VarId(v.get("bind_dst")?.as_u64()? as u32),
        }),
        "SemiJoin" => Some(RelPlan::SemiJoin {
            input: Box::new(rel_plan_from_serde(v.get("in")?, reg)?),
            subplan: Box::new(rel_plan_from_serde(v.get("sub")?, reg)?),
        }),
        "AntiJoin" => Some(RelPlan::AntiJoin {
            input: Box::new(rel_plan_from_serde(v.get("in")?, reg)?),
            probe_keys: v.get("keys")?.as_array()?.iter().map(|e| expr_from_serde(e, reg)).collect::<Option<Vec<_>>>()?,
            subplan: Box::new(rel_plan_from_serde(v.get("sub")?, reg)?),
        }),
        "GroupBy" => Some(RelPlan::GroupBy {
            input: Box::new(rel_plan_from_serde(v.get("in")?, reg)?),
            key_expr: expr_from_serde(v.get("key")?, reg)?,
            bind_key: VarId(v.get("bind_key")?.as_u64()? as u32),
            bind_rows: VarId(v.get("bind_rows")?.as_u64()? as u32),
        }),
        "SortBy" => Some(RelPlan::SortBy {
            input: Box::new(rel_plan_from_serde(v.get("in")?, reg)?),
            key_expr: expr_from_serde(v.get("key")?, reg)?,
            bind_list: VarId(v.get("bind")?.as_u64()? as u32),
        }),
        "ToList" => Some(RelPlan::ToList {
            input: Box::new(rel_plan_from_serde(v.get("in")?, reg)?),
            bind_list: VarId(v.get("bind")?.as_u64()? as u32),
        }),
        "ShortestWitness" => Some(RelPlan::ShortestWitness {
            table: resolve_table_name_or_id(reg, v.get("table")?.as_str()?)?,
            scope: scope_from_str(v.get("scope")?.as_str()?),
            row_expr: expr_from_serde(v.get("row")?, reg)?,
            bind_path: VarId(v.get("bind")?.as_u64()? as u32),
        }),
        "MaterializeRef" => {
            let mut remap = Vec::new();
            for pair in v.get("remap")?.as_array()? {
                let arr = pair.as_array()?;
                remap.push((VarId(arr.first()?.as_u64()? as u32), VarId(arr.get(1)?.as_u64()? as u32)));
            }
            Some(RelPlan::MaterializeRef {
                mat_id: v.get("mat_id")?.as_u64()? as u32,
                bind: VarId(v.get("bind")?.as_u64()? as u32),
                var_remap: remap,
            })
        }
        "EmitTable" => Some(RelPlan::EmitTable {
            input: Box::new(rel_plan_from_serde(v.get("in")?, reg)?),
            target: resolve_table_name_or_id(reg, v.get("target")?.as_str()?)?,
            row_expr: expr_from_serde(v.get("row")?, reg)?,
            span: sp,
        }),
        "JoinLattice" => Some(RelPlan::JoinLattice {
            input: Box::new(rel_plan_from_serde(v.get("in")?, reg)?),
            target: resolve_table_name_or_id(reg, v.get("target")?.as_str()?)?,
            key_expr: expr_from_serde(v.get("key")?, reg)?,
            val_expr: expr_from_serde(v.get("val")?, reg)?,
            span: sp,
        }),
        _ => None,
    }
}

/// A rule's plan as its package interface records it. A closure site is
/// written by its stable identity, the defining rule (the module and name
/// recorded beside the plan) and the site's index within that rule, so a
/// consumer resolves it against the checked program that runs the rule
/// ([`rebase_closure_sites`]).
pub fn compiled_rule_to_serde(cr: &CompiledRulePlan, reg: &TableRegistry) -> serde_json::Value {
    use serde_json::json;
    let plan = if plan_has_closure(&cr.plan) {
        let mut local = cr.plan.clone();
        let base = cr.site_base;
        let _ = rebase_closure_sites(&mut local, &mut |site| Some(site - base));
        rel_plan_to_serde(&local, reg)
    } else {
        rel_plan_to_serde(&cr.plan, reg)
    };
    // The wire form is an array, so map iteration order would change
    // the package bytes even for the same rule in two processes.
    let mut var_names: Vec<_> = cr.var_names.iter().map(|(id, name)| (id.0, name)).collect();
    var_names.sort_unstable_by_key(|(id, _)| *id);
    json!({
        "plan": plan,
        "allow_cartesian": cr.annotations.allow_cartesian,
        "materialize": cr.annotations.materialize,
        "max_iterations": cr.annotations.max_iterations,
        "max_rows": cr.annotations.max_rows.map(|n| n as u64),
        "reads": cr.reads.iter().map(|(tid, pol, _, r)| json!([
            table_name_or_id(reg, *tid),
            if matches!(pol, EdgePolarity::Positive) { "pos" } else { "neg" },
            r,
        ])).collect::<Vec<_>>(),
        "writes": cr.writes.iter().map(|(tid, _)| table_name_or_id(reg, *tid)).collect::<Vec<_>>(),
        "var_names": var_names,
    })
}

/// Renumber every closure site of `plan` through `f`; the first site `f`
/// cannot place is returned and the plan is left partly renumbered.
pub fn rebase_closure_sites(plan: &mut RelPlan, f: &mut dyn FnMut(u32) -> Option<u32>) -> Result<(), u32> {
    let mut missing = None;
    for_each_expr_mut(plan, &mut |e| {
        if let MetaExpr::Closure { site, .. } = e {
            if missing.is_none() {
                match f(*site) {
                    Some(s) => *site = s,
                    None => missing = Some(*site),
                }
            }
        }
    });
    missing.map_or(Ok(()), Err)
}

/// A rule read back from a package interface. Its closure sites carry their
/// index within the rule, which the caller rebases onto the sites of the
/// program that runs it.
pub fn compiled_rule_from_serde(
    id: RuleId,
    module: String,
    name: String,
    scoped: bool,
    step: TableStep,
    val: &serde_json::Value,
    reg: &TableRegistry,
) -> Option<CompiledRulePlan> {
    let sp = Span::new(1, 1);
    let plan = rel_plan_from_serde(val.get("plan")?, reg)?;
    let mut reads = Vec::new();
    for row in val.get("reads")?.as_array()? {
        let arr = row.as_array()?;
        let tid = resolve_table_name_or_id(reg, arr.first()?.as_str()?)?;
        let pol = if arr.get(1)?.as_str()? == "neg" {
            EdgePolarity::Negative
        } else {
            EdgePolarity::Positive
        };
        let reason = arr.get(2)?.as_str()?.to_string();
        reads.push((tid, pol, sp, reason));
    }
    let mut writes = Vec::new();
    for w in val.get("writes")?.as_array()? {
        writes.push((resolve_table_name_or_id(reg, w.as_str()?)?, sp));
    }
    let mut var_names = HashMap::new();
    for pair in val.get("var_names")?.as_array()? {
        let arr = pair.as_array()?;
        var_names.insert(VarId(arr.first()?.as_u64()? as u32), arr.get(1)?.as_str()?.to_string());
    }
    Some(CompiledRulePlan {
        id,
        name,
        module,
        step,
        scoped,
        annotations: RuleAnnotations {
            allow_cartesian: val.get("allow_cartesian").and_then(|x| x.as_bool()).unwrap_or(false),
            materialize: val.get("materialize").and_then(|x| x.as_bool()).unwrap_or(false),
            world_attr: step == TableStep::Step4World,
            max_iterations: val.get("max_iterations").and_then(|x| x.as_u64()).map(|n| n as u32),
            max_rows: val.get("max_rows").and_then(|x| x.as_u64()).map(|n| n as usize),
        },
        plan,
        reads,
        writes,
        var_names,
        span: sp,
        // A deserialized plan has no source positions, so no step hovers.
        steps: Vec::new(),
        typed_body: None,
        sites: Vec::new(),
        site_base: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Decl, MetaDecl};
    use crate::layout::layout;
    use crate::lexer::lex;
    use crate::meta_tables::{ColumnSchema, MetaColType, PopulationMode, TableKind, TableSchema};
    use crate::parser::{parse_module, FixityTable};

    fn parse_rules_from_src(src: &str, reg: &TableRegistry) -> Vec<CompiledRulePlan> {
        let toks = layout(lex(src).unwrap()).unwrap();
        let parsed = parse_module(&toks, &FixityTable::new()).unwrap();
        let mut out = Vec::new();
        for d in &parsed.module.decls {
            let (attrs, inner) = match d {
                Decl::Attributed { attrs, inner } => (attrs.as_slice(), inner.as_ref()),
                other => (&[][..], other),
            };
            if let Decl::Meta(md @ (MetaDecl::Rule { .. } | MetaDecl::Lint { .. })) = inner {
                let id = RuleId(out.len() as u32);
                out.push(
                    lower_meta_rule_decl(id, "test", md, attrs, reg, TableStep::Step3CoreLint, None, 0)
                        .expect("lower rule"),
                );
            }
        }
        out
    }

    fn test_registry() -> TableRegistry {
        let mut reg = TableRegistry::with_builtins();
        let mk = |reg: &mut TableRegistry, name: &str, cols: Vec<&str>| {
            let columns = cols
                .into_iter()
                .enumerate()
                .map(|(i, c)| ColumnSchema {
                    name: c.into(),
                    col_type: MetaColType::Symbol,
                    index: i as u16,
                    indexed: true,
                })
                .collect();
            reg.register_schema(TableSchema {
                id: TableId(0),
                canonical_name: name.into(),
                kind: TableKind::SetTable,
                step: TableStep::Step3CoreLint,
                pop_mode: PopulationMode::UserDefined,
                columns,
                key_columns: vec![],
                check_constraints: vec![],
                foreign_keys: vec![],
                lattice: None,
                is_private: false,
                lsp_badge: None,
                exported_to_world: true,
                span: None,
            })
        };
        mk(&mut reg, "user/Route", vec!["method", "path", "handler"]);
        mk(&mut reg, "user/Out", vec!["a", "b"]);
        mk(&mut reg, "user/R", vec!["x", "y"]);
        mk(&mut reg, "user/S", vec!["y", "z"]);
        mk(&mut reg, "user/T", vec!["z", "x"]);
        reg.register_schema(TableSchema {
            id: TableId(0),
            canonical_name: "user/TouchesPii".into(),
            kind: TableKind::Lattice,
            step: TableStep::Step3CoreLint,
            pop_mode: PopulationMode::UserDefined,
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
        reg
    }

    #[test]
    fn lowers_do_comprehensions_and_all_14_combinators() {
        let reg = test_registry();
        let src = r#"infixr 9 +
(+) a b = a
infix 4 ==
(==) a b = True
meta rule all-comb = do
  c <- package/meta/calls
  a <- package/meta/attrs { target = c.caller, name = "route" }
  pii <- package/TouchesPii[c.callee]
  edge <- reach+ package/meta/calls
  (k, grp) <- group-by (.caller) package/meta/calls
  sorted <- sort-by (.callee) package/meta/calls
  all-rows <- to-list package/meta/calls
  wit <- shortest-witness package/meta/calls c
  guard (any? package/meta/calls)
  guard (none? package/meta/source-instances)
  let n = count package/meta/calls
  guard (n == 0)
  join-cell TouchesPii c.caller pii
  insert Route { method = a.name, path = "/x", handler = k }
meta lint my-lint = do
  f <- package/meta/functions
  warn-at f.span "check"
"#;
        let rules = parse_rules_from_src(src, &reg);
        assert_eq!(rules.len(), 2);
        let r0 = &rules[0];
        let dbg = format!("{:?}", r0.plan);
        assert!(dbg.contains("Scan"), "{dbg}");
        assert!(dbg.contains("LatticeProbe"), "{dbg}");
        assert!(dbg.contains("Reach { reflexive: false"), "{dbg}");
        assert!(dbg.contains("GroupBy"), "{dbg}");
        assert!(dbg.contains("SortBy"), "{dbg}");
        assert!(dbg.contains("ToList"), "{dbg}");
        assert!(dbg.contains("ShortestWitness"), "{dbg}");
        assert!(dbg.contains("SemiJoin"), "{dbg}");
        assert!(dbg.contains("AntiJoin"), "{dbg}");
        assert!(dbg.contains("Count("), "{dbg}");
        assert!(dbg.contains("EmitTable"), "{dbg}");
        // `meta lint` automatically adds AntiJoin on compiler/AllowLint
        let r1_dbg = format!("{:?}", rules[1].plan);
        assert!(r1_dbg.contains("AntiJoin"), "{r1_dbg}");
    }

    #[test]
    fn optimizer_conjunction_split_pushdown_reorder_and_hash_join() {
        let reg = test_registry();
        let src = r#"infix 4 ==
(==) a b = True
infixr 3 &&
(&&) a b = a
meta rule bad-order = do
  f <- package/meta/functions
  a <- package/meta/attrs { name = "route" }
  guard (f.symbol == a.target && a.module == "web")
  insert Route { method = a.name, path = "/", handler = f.symbol }
"#;
        let mut rules = parse_rules_from_src(src, &reg);
        let mut stats = TableStats::default();
        stats.row_counts.insert(reg.id_of("meta/functions").unwrap(), 50_000);
        stats.row_counts.insert(reg.id_of("meta/attrs").unwrap(), 1_000);
        let mut demand = IndexDemand::default();
        let warns = optimize_plan(&mut rules[0], &stats, &reg, &mut demand);
        assert!(warns.is_empty(), "expected no cartesian warning, got {warns:?}");
        let dbg = format!("{:?}", rules[0].plan);
        assert!(dbg.contains("HashJoin"), "expected HashJoin lift: {dbg}");
        // Verify small `meta/attrs` is the outer Scan, and `meta/functions` is probed on right!
        let funcs_id = reg.id_of("meta/functions").unwrap();
        let attrs_id = reg.id_of("meta/attrs").unwrap();
        assert!(
            matches!(
                &rules[0].plan,
                RelPlan::EmitTable { input, .. }
                    if matches!(
                        input.as_ref(),
                        RelPlan::HashJoin { left, right_table, .. }
                            if *right_table == funcs_id
                                && matches!(left.as_ref(), RelPlan::Scan { table, filters, .. } if *table == attrs_id && filters.len() == 2)
                    )
            ),
            "unexpected optimized plan: {dbg}"
        );
    }

    #[test]
    fn cartesian_warning_and_allow_suppression() {
        let reg = test_registry();
        let src = r#"meta rule unjoined = do
  m <- package/meta/modules
  f <- package/meta/functions
  insert Out { a = m.path, b = f.symbol }
#[allow(meta-cartesian)]
meta rule allowed = do
  m <- package/meta/modules
  f <- package/meta/functions
  insert Out { a = m.path, b = f.symbol }
"#;
        let mut rules = parse_rules_from_src(src, &reg);
        let stats = TableStats::default();
        let mut demand = IndexDemand::default();
        let w0 = optimize_plan(&mut rules[0], &stats, &reg, &mut demand);
        assert_eq!(w0.len(), 1);
        assert_eq!(w0[0].code, "W-META-CARTESIAN");

        let w1 = optimize_plan(&mut rules[1], &stats, &reg, &mut demand);
        assert!(w1.is_empty());
    }

    #[test]
    fn cse_and_materialize_deduplication() {
        let reg = test_registry();
        let src = r#"meta rule r1 = do
  f <- package/meta/functions
  insert Out { a = f.symbol, b = f.module }
meta rule r2 = do
  f <- package/meta/functions
  insert Out { a = f.symbol, b = f.module }
#[materialize]
meta rule r3 = do
  m <- package/meta/modules
  insert Out { a = m.path, b = m.package }
"#;
        let mut rules = parse_rules_from_src(src, &reg);
        let stats = TableStats::default();
        let mut demand = IndexDemand::default();
        for r in &mut rules {
            optimize_plan(r, &stats, &reg, &mut demand);
        }
        let mats = deduplicate_subplans(&mut rules);
        assert_eq!(mats.len(), 2, "expected 1 CSE group (r1/r2) + 1 #[materialize] (r3)");
        assert!(matches!(
            &rules[0].plan,
            RelPlan::EmitTable { input, .. } if matches!(input.as_ref(), RelPlan::MaterializeRef { .. })
        ));
        assert!(matches!(
            &rules[1].plan,
            RelPlan::EmitTable { input, .. } if matches!(input.as_ref(), RelPlan::MaterializeRef { .. })
        ));
    }

    #[test]
    fn wcoj_detects_triangle_cycle() {
        let reg = test_registry();
        let src = r#"infix 4 ==
(==) a b = True
infixr 3 &&
(&&) a b = a
meta rule tri = do
  r <- package/R
  s <- package/S
  t <- package/T
  guard (r.y == s.y && s.z == t.z && t.x == r.x)
  insert Out { a = r.x, b = s.z }
"#;
        let mut rules = parse_rules_from_src(src, &reg);
        let stats = TableStats::default();
        let mut demand = IndexDemand::default();
        let warns = optimize_plan(&mut rules[0], &stats, &reg, &mut demand);
        assert!(warns.is_empty());
        assert!(
            matches!(
                &rules[0].plan,
                RelPlan::EmitTable { input, .. } if matches!(input.as_ref(), RelPlan::WcojJoin { relations, join_vars } if relations.len() == 3 && join_vars.len() == 3)
            ),
            "expected WcojJoin, got {:?}",
            rules[0].plan
        );
    }

    #[test]
    fn field_equality_guard_lifts_to_a_hash_join() {
        let reg = test_registry();
        let src = r#"infix 4 ==
(==) a b = True
meta rule joined = do
  f <- package/meta/functions
  a <- package/meta/attrs
  guard (f.symbol == a.target)
  insert Route { method = a.name, path = "/", handler = f.symbol }
"#;
        let mut rules = parse_rules_from_src(src, &reg);
        let mut demand = IndexDemand::default();
        let warns = optimize_plan(&mut rules[0], &TableStats::default(), &reg, &mut demand);
        assert!(warns.is_empty(), "a field equality joins the two draws: {warns:?}");
        let dbg = format!("{:?}", rules[0].plan);
        assert!(dbg.contains("HashJoin"), "expected HashJoin lift: {dbg}");
        assert!(!dbg.contains("Closure"), "the join key is the planner's own, not code: {dbg}");
    }

    #[test]
    fn equality_with_a_closed_side_stays_indexable() {
        // `f.module == module-path "M"` compares a row field with a value no
        // binder reaches: the constant side is a parameterless closure site
        // (the checker folds it to a constant once), and the equality stays
        // a filter on the draw rather than a closure over the whole row.
        let reg = test_registry();
        let src = r#"infix 4 ==
(==) a b = True
meta rule filtered = do
  f <- package/meta/functions
  guard (f.module == module-path "M")
  insert Out { a = f.symbol, b = f.module }
"#;
        let rules = parse_rules_from_src(src, &reg);
        let rule = &rules[0];
        assert_eq!(rule.sites.len(), 1);
        assert!(rule.sites[0].params.is_empty(), "the constant side reads no binder: {:?}", rule.sites);
        let mut preds = Vec::new();
        let mut plan = rule.plan.clone();
        for_each_expr_mut(&mut plan, &mut |e| {
            if let MetaExpr::BinOp { op: MetaBinOp::Eq, lhs, rhs } = e {
                preds.push((lhs.as_ref().clone(), rhs.as_ref().clone()));
            }
        });
        assert!(
            matches!(
                preds.as_slice(),
                [(MetaExpr::FieldProj { field, .. }, MetaExpr::Closure { args, .. })] if field == "module" && args.is_empty()
            ),
            "expected `f.module == <closed site>`: {:?}",
            rule.plan
        );
    }

    #[test]
    fn rel_plan_serde_roundtrips() {
        let reg = test_registry();
        let src = r#"infix 4 ==
(==) a b = True

meta rule r = do
  f <- package/meta/functions { symbol = s }
  guard (f.module == "M")
  insert Out { a = f.symbol, b = f.module }
"#;
        let rules = parse_rules_from_src(src, &reg);
        let cr = &rules[0];
        let json = compiled_rule_to_serde(cr, &reg);
        let back = compiled_rule_from_serde(
            cr.id,
            cr.module.clone(),
            cr.name.clone(),
            cr.scoped,
            cr.step,
            &json,
            &reg,
        )
        .expect("roundtrip RelPlan");
        let json_back = compiled_rule_to_serde(&back, &reg);
        assert_eq!(json_back, json);
        assert_eq!(back.reads.len(), cr.reads.len());
        assert_eq!(back.writes.len(), cr.writes.len());
    }
}
