//! Relational query planner, AST `do`-comprehension lowering, and optimization.
//!
//! Mirrors the future self-hosted `Cinch.MetaPlan.cinch` module 1-to-1:
//! - Lowers `MetaDecl::Rule`, `MetaDecl::Lint`, and `Term::Do` + all 14
//!   `Query`/`Rule` combinators (`<-`, `{ k = v }`, `Lattice[k]`, `guard`,
//!   `insert`, `join-cell`, `reach+`/`reach*` in both `App` and `Infix` forms,
//!   `any?`, `none?`, `group-by`, `sort-by`, `count`, `to-list`,
//!   `shortest-witness`) into `RelPlan`.
//! - Applies 5 optimization passes: conjunction splitting, early filter
//!   pushdown, cardinality-driven join reordering, equi-join `HashJoin`
//!   lifting + WCOJ cyclic join detection + projection pruning +
//!   `W-META-CARTESIAN`, and cross-rule CSE / `#[materialize]`.

use crate::ast::{
    Attribute, ConPath, DoStmt, MetaDecl, OpticSeg, Pat, PatRecordField, RecordFieldInit,
    TableQueryKind, TableRef, TableScope, Term,
};
use crate::lexer::Span;
use crate::meta_stratify::{EdgePolarity, RuleId, RuleSummary};
use crate::meta_tables::{meta_hash_64, MetaScope, TableId, TableRegistry, TableStep};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VarId(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldPath(pub Vec<String>);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MetaBinOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Add,
    Sub,
    Mul,
    Concat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MetaUnaryOp {
    Not,
    Neg,
    Show,
    Len,
}

#[derive(crate::StackClone, Debug, PartialEq, Eq)]
pub enum MetaPat {
    Wild,
    Var(VarId),
    Bool(bool),
    Int(i128),
    Str(String),
    Sym(String),
    Tuple(Vec<MetaPat>),
    Con { ctor: String, args: Vec<MetaPat> },
}

#[derive(crate::StackClone, Debug, PartialEq, Eq)]
pub enum MetaExpr {
    Var(VarId),
    LitBool(bool),
    LitInt(i128),
    LitNat(u128),
    LitStr(String),
    LitSym(String),
    LitUnit,
    FieldProj {
        base: Box<MetaExpr>,
        field: String,
    },
    Tuple(Vec<MetaExpr>),
    List(Vec<MetaExpr>),
    Record {
        ctor: Option<String>,
        fields: Vec<(String, MetaExpr)>,
    },
    BinOp {
        op: MetaBinOp,
        lhs: Box<MetaExpr>,
        rhs: Box<MetaExpr>,
    },
    UnaryOp {
        op: MetaUnaryOp,
        arg: Box<MetaExpr>,
    },
    If {
        cond: Box<MetaExpr>,
        then_br: Box<MetaExpr>,
        else_br: Box<MetaExpr>,
    },
    Case {
        scrut: Box<MetaExpr>,
        alts: Vec<(MetaPat, MetaExpr)>,
    },
    CallFn {
        fn_name: String,
        args: Vec<MetaExpr>,
    },
    Any(Box<RelPlan>),
    None(Box<RelPlan>),
    Count(Box<RelPlan>),
    ShortestWitness {
        table: TableId,
        row_expr: Box<MetaExpr>,
    },
    /// Query `meta/ParamNeeds` (`(signature, type_name, param_index)`) across Stratum A -> B.
    DerivedConstraints {
        sig_expr: Box<MetaExpr>,
        type_expr: Box<MetaExpr>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WcojAtom {
    pub table: TableId,
    pub scope: MetaScope,
    pub bind: VarId,
    /// `(column_name, join_var)` pairs participating in the cyclic join.
    pub var_cols: Vec<(String, VarId)>,
}

#[derive(crate::StackClone, Debug, PartialEq, Eq)]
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
}

impl<'a> LowerCx<'a> {
    #[crate::grows_stack]
    fn new(registry: &'a TableRegistry, default_scope: MetaScope) -> Self {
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
        Pat::Unit(_) | Pat::List(..) | Pat::Cons(..) => {}
    }
}

#[crate::grows_stack]
fn lower_meta_pat(cx: &mut LowerCx<'_>, pat: &Pat) -> MetaPat {
    match pat {
        Pat::Wild(_) => MetaPat::Wild,
        Pat::Var(n, _) => MetaPat::Var(cx.push_var(&n.text)),
        Pat::Int(s, _) => MetaPat::Int(s.parse::<i128>().unwrap_or(0)),
        Pat::Str(s, _) => MetaPat::Str(s.clone()),
        Pat::Sym(s, _) => MetaPat::Sym(s.clone()),
        Pat::Tuple(ps, _) => {
            MetaPat::Tuple(ps.iter().map(|p| lower_meta_pat(cx, p)).collect())
        }
        Pat::Con(cp, ps, _) => {
            let ctor = cp.parts().last().copied().unwrap_or("").to_string();
            if ps.is_empty() && (ctor == "True" || ctor == "False") {
                MetaPat::Bool(ctor == "True")
            } else {
                MetaPat::Con {
                    ctor,
                    args: ps.iter().map(|p| lower_meta_pat(cx, p)).collect(),
                }
            }
        }
        _ => MetaPat::Wild,
    }
}

#[crate::grows_stack]
fn lower_expr(cx: &mut LowerCx<'_>, term: &Term) -> Result<MetaExpr, PlanError> {
    let term = peel_parens(term);
    match term {
        Term::Unit(_) => Ok(MetaExpr::LitUnit),
        Term::Int(s, _) => Ok(MetaExpr::LitInt(s.parse::<i128>().unwrap_or(0))),
        Term::Str(s, _) => Ok(MetaExpr::LitStr(s.clone())),
        Term::Sym(s, _) => Ok(MetaExpr::LitSym(s.clone())),
        Term::Var(vp) => {
            if vp.quals.is_empty() {
                if let Some(vid) = cx.lookup_var(&vp.name.text) {
                    return Ok(MetaExpr::Var(vid));
                }
                if vp.name.text == "True" {
                    return Ok(MetaExpr::LitBool(true));
                }
                if vp.name.text == "False" {
                    return Ok(MetaExpr::LitBool(false));
                }
            }
            let full = vp
                .quals
                .iter()
                .map(|q| q.text.as_str())
                .chain(std::iter::once(vp.name.text.as_str()))
                .collect::<Vec<_>>()
                .join("/");
            Ok(MetaExpr::CallFn {
                fn_name: full,
                args: Vec::new(),
            })
        }
        Term::Con(cp) => {
            let parts = cp.parts();
            if parts == ["True"] {
                return Ok(MetaExpr::LitBool(true));
            }
            if parts == ["False"] {
                return Ok(MetaExpr::LitBool(false));
            }
            if parts == ["None"] || parts == ["Nothing"] {
                return Ok(MetaExpr::CallFn {
                    fn_name: "None".to_string(),
                    args: Vec::new(),
                });
            }
            if matches!(
                parts.as_slice(),
                ["TrueBranch"] | ["FalseBranch"] | ["ListElem"] | ["MapKey"] | ["MapValue"] | ["MutCell"]
            ) {
                return Ok(MetaExpr::CallFn {
                    fn_name: parts.join("/"),
                    args: Vec::new(),
                });
            }
            Ok(MetaExpr::LitSym(parts.join("/")))
        }
        Term::Proj(base, field, _) => {
            let b = lower_expr(cx, base)?;
            if let MetaExpr::LitSym(prefix) = b {
                return Ok(MetaExpr::LitSym(format!("{prefix}.{}", field.text)));
            }
            Ok(MetaExpr::FieldProj {
                base: Box::new(b),
                field: field.text.clone(),
            })
        }
        Term::Tuple(xs, _) => {
            let mut out = Vec::with_capacity(xs.len());
            for x in xs {
                out.push(lower_expr(cx, x)?);
            }
            Ok(MetaExpr::Tuple(out))
        }
        Term::List(xs, _) => {
            let mut out = Vec::with_capacity(xs.len());
            for x in xs {
                out.push(lower_expr(cx, x)?);
            }
            Ok(MetaExpr::List(out))
        }
        Term::Record { con, fields, .. } => {
            let mut out = Vec::with_capacity(fields.len());
            for f in fields {
                if let RecordFieldInit::Field { path, value, .. } = f {
                    let fname = match path.last() {
                        Some(OpticSeg::Field(n)) => n.text.clone(),
                        _ => continue,
                    };
                    let val = match value {
                        Some(v) => lower_expr(cx, v)?,
                        None => match cx.lookup_var(&fname) {
                            Some(vid) => MetaExpr::Var(vid),
                            None => MetaExpr::CallFn {
                                fn_name: fname.clone(),
                                args: Vec::new(),
                            },
                        },
                    };
                    out.push((fname, val));
                }
            }
            Ok(MetaExpr::Record {
                ctor: con.as_ref().map(|c| c.parts().join("/")),
                fields: out,
            })
        }
        Term::If { cond, then, els, .. } => Ok(MetaExpr::If {
            cond: Box::new(lower_expr(cx, cond)?),
            then_br: Box::new(lower_expr(cx, then)?),
            else_br: Box::new(lower_expr(cx, els)?),
        }),
        Term::Case(scrut, alts, _) => {
            let s = lower_expr(cx, scrut)?;
            let mut out_alts = Vec::new();
            for alt in alts {
                if let crate::ast::Alt::Arm(arm) = alt {
                    let saved = cx.env.len();
                    let pat = lower_meta_pat(cx, &arm.pat);
                    let body = lower_expr(cx, &arm.body)?;
                    cx.env.truncate(saved);
                    out_alts.push((pat, body));
                }
            }
            Ok(MetaExpr::Case {
                scrut: Box::new(s),
                alts: out_alts,
            })
        }
        Term::Infix(terms, ops, sp) => {
            // Left-fold binary ops cleanly for lowered expressions.
            if terms.is_empty() {
                return Ok(MetaExpr::LitUnit);
            }
            let mut acc = lower_expr(cx, &terms[0])?;
            for (op, rhs_t) in ops.iter().zip(&terms[1..]) {
                let rhs = lower_expr(cx, rhs_t)?;
                let bop = match op.text.as_str() {
                    "==" => Some(MetaBinOp::Eq),
                    "!=" | "/=" => Some(MetaBinOp::Ne),
                    "<" => Some(MetaBinOp::Lt),
                    "<=" => Some(MetaBinOp::Le),
                    ">" => Some(MetaBinOp::Gt),
                    ">=" => Some(MetaBinOp::Ge),
                    "&&" => Some(MetaBinOp::And),
                    "||" => Some(MetaBinOp::Or),
                    "+" => Some(MetaBinOp::Add),
                    "-" => Some(MetaBinOp::Sub),
                    "*" => Some(MetaBinOp::Mul),
                    "<>" => Some(MetaBinOp::Concat),
                    _ => None,
                };
                acc = if let Some(op_kind) = bop {
                    MetaExpr::BinOp {
                        op: op_kind,
                        lhs: Box::new(acc),
                        rhs: Box::new(rhs),
                    }
                } else if op.text == "|>" {
                    match rhs {
                        MetaExpr::CallFn { fn_name, mut args } => {
                            args.insert(0, acc);
                            MetaExpr::CallFn { fn_name, args }
                        }
                        other => MetaExpr::CallFn {
                            fn_name: "|>".into(),
                            args: vec![acc, other],
                        },
                    }
                } else {
                    let _ = sp;
                    MetaExpr::CallFn {
                        fn_name: op.text.clone(),
                        args: vec![acc, rhs],
                    }
                };
            }
            Ok(acc)
        }
        Term::App(head, args, span) => {
            if let Term::Var(vp) = head.as_ref() {
                let fname = vp.name.text.as_str();
                if args.len() == 1 {
                    match fname {
                        "any?" => {
                            let sub = lower_query_term(cx, &args[0], RelPlan::UnitRow, EdgePolarity::Positive, "any?")?;
                            return Ok(MetaExpr::Any(Box::new(sub)));
                        }
                        "none?" => {
                            let sub = lower_query_term(cx, &args[0], RelPlan::UnitRow, EdgePolarity::Negative, "none?")?;
                            return Ok(MetaExpr::None(Box::new(sub)));
                        }
                        "count" => {
                            let sub = lower_query_term(cx, &args[0], RelPlan::UnitRow, EdgePolarity::Negative, "count")?;
                            return Ok(MetaExpr::Count(Box::new(sub)));
                        }
                        "not" => {
                            return Ok(MetaExpr::UnaryOp {
                                op: MetaUnaryOp::Not,
                                arg: Box::new(lower_expr(cx, &args[0])?),
                            });
                        }
                        "show" => {
                            return Ok(MetaExpr::UnaryOp {
                                op: MetaUnaryOp::Show,
                                arg: Box::new(lower_expr(cx, &args[0])?),
                            });
                        }
                        "shortest-witness" => {
                            if let Term::Record {
                                con: Some(cp),
                                spread: None,
                                fields,
                                ..
                            } = peel_parens(&args[0])
                            {
                                if let Some((tid, _scope)) = cx.resolve_con_path_table(cp) {
                                    cx.reads.push((
                                        tid,
                                        EdgePolarity::Negative,
                                        *span,
                                        "shortest-witness".into(),
                                    ));
                                    let row_expr = lower_expr(cx, &args[0])?;
                                    let _ = fields;
                                    return Ok(MetaExpr::ShortestWitness {
                                        table: tid,
                                        row_expr: Box::new(row_expr),
                                    });
                                }
                            }
                            if let Term::TableQuery {
                                table,
                                kind: TableQueryKind::Keyed(fields),
                                ..
                            } = peel_parens(&args[0])
                            {
                                let (tid, _) = cx.resolve_table_ref(table)?;
                                cx.reads.push((
                                    tid,
                                    EdgePolarity::Negative,
                                    *span,
                                    "shortest-witness".into(),
                                ));
                                let rec = Term::Record {
                                    con: Some(table.path.clone()),
                                    fields: fields.clone(),
                                    spread: None,
                                    span: *span,
                                };
                                let row_expr = lower_expr(cx, &rec)?;
                                return Ok(MetaExpr::ShortestWitness {
                                    table: tid,
                                    row_expr: Box::new(row_expr),
                                });
                            }
                        }
                        _ => {}
                    }
                }
                if args.len() == 2 && fname == "|>" {
                    let lhs = lower_expr(cx, &args[0])?;
                    let rhs = lower_expr(cx, &args[1])?;
                    return Ok(match rhs {
                        MetaExpr::CallFn { fn_name, args: mut rargs } => {
                            rargs.insert(0, lhs);
                            MetaExpr::CallFn { fn_name, args: rargs }
                        }
                        other => MetaExpr::CallFn {
                            fn_name: "|>".into(),
                            args: vec![lhs, other],
                        },
                    });
                }
                if args.len() == 2 && fname == "derived-constraints" {
                    if let Some(pn_id) = cx.registry.id_of("meta/ParamNeeds") {
                        cx.reads.push((
                            pn_id,
                            EdgePolarity::Positive,
                            *span,
                            "derived-constraints".into(),
                        ));
                    }
                    let sig_expr = lower_expr(cx, &args[0])?;
                    let type_expr = lower_expr(cx, &args[1])?;
                    return Ok(MetaExpr::DerivedConstraints {
                        sig_expr: Box::new(sig_expr),
                        type_expr: Box::new(type_expr),
                    });
                }
                if args.len() == 2 && fname == "shortest-witness" {
                    let (tid, _) = cx.resolve_table_term(&args[0]).ok_or_else(|| PlanError {
                        span: *span,
                        message: "`shortest-witness` first argument must name a meta table".into(),
                    })?;
                    cx.reads.push((
                        tid,
                        EdgePolarity::Negative,
                        *span,
                        "shortest-witness".into(),
                    ));
                    let row_expr = lower_expr(cx, &args[1])?;
                    return Ok(MetaExpr::ShortestWitness {
                        table: tid,
                        row_expr: Box::new(row_expr),
                    });
                }
                if args.len() == 2 {
                    let bop = match fname {
                        "==" => Some(MetaBinOp::Eq),
                        "!=" | "/=" => Some(MetaBinOp::Ne),
                        "<" => Some(MetaBinOp::Lt),
                        "<=" => Some(MetaBinOp::Le),
                        ">" => Some(MetaBinOp::Gt),
                        ">=" => Some(MetaBinOp::Ge),
                        "&&" => Some(MetaBinOp::And),
                        "||" => Some(MetaBinOp::Or),
                        "+" => Some(MetaBinOp::Add),
                        "-" => Some(MetaBinOp::Sub),
                        "*" => Some(MetaBinOp::Mul),
                        "<>" => Some(MetaBinOp::Concat),
                        _ => None,
                    };
                    if let Some(op_kind) = bop {
                        return Ok(MetaExpr::BinOp {
                            op: op_kind,
                            lhs: Box::new(lower_expr(cx, &args[0])?),
                            rhs: Box::new(lower_expr(cx, &args[1])?),
                        });
                    }
                }
            }
            let _ = span;
            #[crate::grows_stack]
            fn extract_head_name(t: &Term) -> Option<String> {
                match peel_parens(t) {
                    Term::Var(vp) => Some(
                        vp.quals
                            .iter()
                            .map(|q| q.text.as_str())
                            .chain(std::iter::once(vp.name.text.as_str()))
                            .collect::<Vec<_>>()
                            .join("/"),
                    ),
                    Term::Con(cp) => Some(cp.parts().join("/")),
                    Term::Proj(base, field, _) => {
                        extract_head_name(base).map(|b| format!("{b}.{}", field.text))
                    }
                    _ => None,
                }
            }
            let fn_name = extract_head_name(head.as_ref()).unwrap_or_else(|| "<apply>".to_string());
            let mut lowered_args = Vec::with_capacity(args.len());
            for a in args {
                lowered_args.push(lower_expr(cx, a)?);
            }
            Ok(MetaExpr::CallFn {
                fn_name,
                args: lowered_args,
            })
        }
        Term::TableQuery { table, kind, span } => {
            // Subquery used as argument to `any?` / `none?` / `count` or similar
            let (tid, scope) = cx.resolve_table_ref(table)?;
            let _ = (tid, scope, kind, span);
            Ok(MetaExpr::CallFn {
                fn_name: format!("query/{}", table.path.parts().join("/")),
                args: Vec::new(),
            })
        }
        Term::Neg(inner, _) => Ok(MetaExpr::UnaryOp {
            op: MetaUnaryOp::Neg,
            arg: Box::new(lower_expr(cx, inner)?),
        }),
        Term::Do { .. } => {
            let sub = lower_query_term(cx, term, RelPlan::UnitRow, EdgePolarity::Positive, "do")?;
            Ok(MetaExpr::Any(Box::new(sub)))
        }
        other => Ok(MetaExpr::CallFn {
            fn_name: format!("<term@{}:{}>", other.span().line(), other.span().col()),
            args: Vec::new(),
        }),
    }
}

#[crate::grows_stack]
fn lower_keyed_scan_filters(
    cx: &mut LowerCx<'_>,
    tid: TableId,
    scope: MetaScope,
    bind: VarId,
    fields: &[RecordFieldInit],
) -> Result<RelPlan, PlanError> {
    let mut plan = RelPlan::Scan {
        table: tid,
        scope,
        delta: false,
        bind,
        filters: Vec::new(),
        used_cols: Vec::new(),
    };
    for f in fields {
        if let RecordFieldInit::Field { path, value, .. } = f {
            if let Some(OpticSeg::Field(col_name)) = path.last() {
                let rhs = match value {
                    Some(v) => lower_expr(cx, v)?,
                    None => match cx.lookup_var(&col_name.text) {
                        Some(v) => MetaExpr::Var(v),
                        None => MetaExpr::CallFn {
                            fn_name: col_name.text.clone(),
                            args: Vec::new(),
                        },
                    },
                };
                let pred = MetaExpr::BinOp {
                    op: MetaBinOp::Eq,
                    lhs: Box::new(MetaExpr::FieldProj {
                        base: Box::new(MetaExpr::Var(bind)),
                        field: col_name.text.clone(),
                    }),
                    rhs: Box::new(rhs),
                };
                plan = RelPlan::Filter {
                    input: Box::new(plan),
                    pred,
                };
            }
        }
    }
    Ok(plan)
}

#[crate::grows_stack]
fn lower_query_term(
    cx: &mut LowerCx<'_>,
    term: &Term,
    input: RelPlan,
    polarity: EdgePolarity,
    op_label: &str,
) -> Result<RelPlan, PlanError> {
    let term = peel_parens(term);
    match term {
        Term::Do { stmts, .. } => lower_do_stmts(cx, stmts, input),
        Term::TableQuery { table, kind, span } => {
            let (tid, scope) = cx.resolve_table_ref(table)?;
            cx.reads.push((tid, polarity, *span, op_label.to_string()));
            match kind {
                TableQueryKind::Keyed(fields) => {
                    let bind = cx.fresh_var("row");
                    lower_keyed_scan_filters(cx, tid, scope, bind, fields)
                }
                TableQueryKind::LatticeIndex(keys) => {
                    let bind = cx.fresh_var("cell");
                    let mut key_exprs = Vec::with_capacity(keys.len());
                    for k in keys {
                        key_exprs.push(lower_expr(cx, k)?);
                    }
                    Ok(RelPlan::LatticeProbe {
                        table: tid,
                        scope,
                        key_exprs,
                        bind,
                    })
                }
            }
        }
        Term::Record {
            con: Some(cp),
            spread: None,
            fields,
            span,
        } => {
            if let Some((tid, scope)) = cx.resolve_con_path_table(cp) {
                cx.reads.push((tid, polarity, *span, op_label.to_string()));
                let bind = cx.fresh_var("row");
                lower_keyed_scan_filters(cx, tid, scope, bind, fields)
            } else {
                // Unresolved/inactive uppercase table query (e.g. `plug/MyTbl { ... }` without
                // `use meta plug`) must yield 0 rows rather than fabricating a literal `Record`.
                Ok(RelPlan::Empty)
            }
        }
        Term::Con(_) | Term::Var(_) => {
            if let Some((tid, scope)) = cx.resolve_table_term(term) {
                cx.reads.push((tid, polarity, term.span(), op_label.to_string()));
                let bind = cx.fresh_var("row");
                Ok(RelPlan::Scan {
                    table: tid,
                    scope,
                    delta: false,
                    bind,
                    filters: Vec::new(),
                    used_cols: Vec::new(),
                })
            } else if matches!(term, Term::Con(_)) {
                Ok(RelPlan::Empty)
            } else {
                let bind = cx.fresh_var("val");
                let expr = lower_expr(cx, term)?;
                Ok(RelPlan::FlatMap {
                    input: Box::new(input),
                    expr,
                    bind,
                })
            }
        }
        _ => {
            let bind = cx.fresh_var("item");
            let expr = lower_expr(cx, term)?;
            Ok(RelPlan::FlatMap {
                input: Box::new(input),
                expr,
                bind,
            })
        }
    }
}

fn bind_pat_name(pat: &Pat) -> &str {
    match pat {
        Pat::Var(n, _) => n.text.as_str(),
        Pat::As(n, _, _) => n.text.as_str(),
        _ => "row",
    }
}

#[crate::grows_stack]
fn lower_do_stmts(
    cx: &mut LowerCx<'_>,
    stmts: &[DoStmt],
    mut plan: RelPlan,
) -> Result<RelPlan, PlanError> {
    // Only the outermost body records steps; a subquery's statements are
    // evaluated per outer row and their counts are not the rule's.
    let outermost = cx.step_depth == 0;
    cx.step_depth += 1;
    // The plan before each statement is what the *previous* statement left,
    // so statement `k`'s own count is the row count of the prefix recorded
    // for `k + 1`, or of the finished plan for the last statement.
    let mut marks: Vec<(Span, RelPlan)> = Vec::new();
    for stmt in stmts {
        let stmt_span = match stmt {
            DoStmt::Bind { span, .. } | DoStmt::Let { span, .. } | DoStmt::Expr { span, .. } => *span,
            DoStmt::Splice { span, .. } => *span,
        };
        if outermost {
            marks.push((stmt_span, plan.clone()));
        }
        match stmt {
            DoStmt::Bind { pat, term, span, .. } => {
                let rhs = peel_parens(term);
                if let Some((reflexive, edge_q, src_opt, dst_opt)) = match_reach_term(rhs) {
                    let edge_plan = lower_query_term(
                        cx,
                        edge_q,
                        RelPlan::UnitRow,
                        EdgePolarity::Positive,
                        if reflexive { "reach*" } else { "reach+" },
                    )?;
                    let src_seed = match src_opt {
                        Some(s) => Some(lower_expr(cx, s)?),
                        None => None,
                    };
                    let dst_seed = match dst_opt {
                        Some(d) => Some(lower_expr(cx, d)?),
                        None => None,
                    };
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
                    plan = if matches!(plan, RelPlan::UnitRow) {
                        step
                    } else {
                        RelPlan::CrossJoin {
                            left: Box::new(plan),
                            right: Box::new(step),
                        }
                    };
                    continue;
                }
                if let Term::App(head, args, _) = rhs {
                    if let Term::Var(vp) = head.as_ref() {
                        match vp.name.text.as_str() {
                            "group-by" if args.len() == 2 => {
                                let sub = lower_query_term(
                                    cx,
                                    &args[1],
                                    RelPlan::UnitRow,
                                    EdgePolarity::Negative,
                                    "group-by",
                                )?;
                                let key_expr = lower_expr(cx, &args[0])?;
                                let (bk, br) = match pat {
                                    Pat::Tuple(ps, _) if ps.len() == 2 => (
                                        cx.push_var(bind_pat_name(&ps[0])),
                                        cx.push_var(bind_pat_name(&ps[1])),
                                    ),
                                    _ => (cx.push_var(bind_pat_name(pat)), cx.fresh_var("rows")),
                                };
                                let step = RelPlan::GroupBy {
                                    input: Box::new(sub),
                                    key_expr,
                                    bind_key: bk,
                                    bind_rows: br,
                                };
                                plan = if matches!(plan, RelPlan::UnitRow) {
                                    step
                                } else {
                                    RelPlan::CrossJoin {
                                        left: Box::new(plan),
                                        right: Box::new(step),
                                    }
                                };
                                continue;
                            }
                            "sort-by" if args.len() == 2 => {
                                let sub = lower_query_term(
                                    cx,
                                    &args[1],
                                    RelPlan::UnitRow,
                                    EdgePolarity::Negative,
                                    "sort-by",
                                )?;
                                let key_expr = lower_expr(cx, &args[0])?;
                                let bl = cx.push_var(bind_pat_name(pat));
                                let step = RelPlan::SortBy {
                                    input: Box::new(sub),
                                    key_expr,
                                    bind_list: bl,
                                };
                                plan = if matches!(plan, RelPlan::UnitRow) {
                                    step
                                } else {
                                    RelPlan::CrossJoin {
                                        left: Box::new(plan),
                                        right: Box::new(step),
                                    }
                                };
                                continue;
                            }
                            "to-list" if args.len() == 1 => {
                                let sub = lower_query_term(
                                    cx,
                                    &args[0],
                                    RelPlan::UnitRow,
                                    EdgePolarity::Negative,
                                    "to-list",
                                )?;
                                let bl = cx.push_var(bind_pat_name(pat));
                                let step = RelPlan::ToList {
                                    input: Box::new(sub),
                                    bind_list: bl,
                                };
                                plan = if matches!(plan, RelPlan::UnitRow) {
                                    step
                                } else {
                                    RelPlan::CrossJoin {
                                        left: Box::new(plan),
                                        right: Box::new(step),
                                    }
                                };
                                continue;
                            }
                            "shortest-witness" if args.len() == 1 || args.len() == 2 => {
                                let (tid, scope, row_expr) = if args.len() == 2 {
                                    let (tid, scope) =
                                        cx.resolve_table_term(&args[0]).ok_or_else(|| PlanError {
                                            span: *span,
                                            message: "`shortest-witness` first argument must name a meta table".into(),
                                        })?;
                                    (tid, scope, lower_expr(cx, &args[1])?)
                                } else {
                                    let (tid, scope) =
                                        cx.resolve_table_term(&args[0]).ok_or_else(|| PlanError {
                                            span: *span,
                                            message: "`shortest-witness` first argument must name a meta table".into(),
                                        })?;
                                    let re = match peel_parens(&args[0]) {
                                        Term::TableQuery {
                                            table,
                                            kind: TableQueryKind::Keyed(fields),
                                            ..
                                        } => lower_expr(
                                            cx,
                                            &Term::Record {
                                                con: Some(table.path.clone()),
                                                fields: fields.clone(),
                                                spread: None,
                                                span: *span,
                                            },
                                        )?,
                                        _ => lower_expr(cx, &args[0])?,
                                    };
                                    (tid, scope, re)
                                };
                                cx.reads.push((
                                    tid,
                                    EdgePolarity::Negative,
                                    *span,
                                    "shortest-witness".into(),
                                ));
                                let bp = cx.push_var(bind_pat_name(pat));
                                let step = RelPlan::ShortestWitness {
                                    table: tid,
                                    scope,
                                    row_expr,
                                    bind_path: bp,
                                };
                                plan = if matches!(plan, RelPlan::UnitRow) {
                                    step
                                } else {
                                    RelPlan::CrossJoin {
                                        left: Box::new(plan),
                                        right: Box::new(step),
                                    }
                                };
                                continue;
                            }
                            _ => {}
                        }
                    }
                }
                match rhs {
                    Term::TableQuery { table, kind, span: qspan } => {
                        let (tid, scope) = cx.resolve_table_ref(table)?;
                        cx.reads.push((tid, EdgePolarity::Positive, *qspan, "<-".into()));
                        match kind {
                            TableQueryKind::Keyed(fields) => {
                                let bind = cx.push_var(bind_pat_name(pat));
                                let scan = RelPlan::Scan {
                                    table: tid,
                                    scope,
                                    delta: false,
                                    bind,
                                    filters: Vec::new(),
                                    used_cols: Vec::new(),
                                };
                                plan = if matches!(plan, RelPlan::UnitRow) {
                                    scan
                                } else {
                                    RelPlan::CrossJoin {
                                        left: Box::new(plan),
                                        right: Box::new(scan),
                                    }
                                };
                                for f in fields {
                                    if let RecordFieldInit::Field { path, value, .. } = f {
                                        if let Some(OpticSeg::Field(col_name)) = path.last() {
                                            let val_expr = match value {
                                                Some(v) => lower_expr(cx, v)?,
                                                None => match cx.lookup_var(&col_name.text) {
                                                    Some(vid) => MetaExpr::Var(vid),
                                                    None => MetaExpr::CallFn {
                                                        fn_name: col_name.text.clone(),
                                                        args: Vec::new(),
                                                    },
                                                },
                                            };
                                            plan = RelPlan::Filter {
                                                input: Box::new(plan),
                                                pred: MetaExpr::BinOp {
                                                    op: MetaBinOp::Eq,
                                                    lhs: Box::new(MetaExpr::FieldProj {
                                                        base: Box::new(MetaExpr::Var(bind)),
                                                        field: col_name.text.clone(),
                                                    }),
                                                    rhs: Box::new(val_expr),
                                                },
                                            };
                                        }
                                    }
                                }
                                let mut extra = Vec::new();
                                lower_pat_constraints(cx, pat, MetaExpr::Var(bind), &mut extra);
                                for p in extra {
                                    plan = RelPlan::Filter {
                                        input: Box::new(plan),
                                        pred: p,
                                    };
                                }
                            }
                            TableQueryKind::LatticeIndex(keys) => {
                                let bind = cx.push_var(bind_pat_name(pat));
                                let mut key_exprs = Vec::with_capacity(keys.len());
                                for k in keys {
                                    key_exprs.push(lower_expr(cx, k)?);
                                }
                                let probe = RelPlan::LatticeProbe {
                                    table: tid,
                                    scope,
                                    key_exprs,
                                    bind,
                                };
                                plan = if matches!(plan, RelPlan::UnitRow) {
                                    probe
                                } else {
                                    RelPlan::CrossJoin {
                                        left: Box::new(plan),
                                        right: Box::new(probe),
                                    }
                                };
                                let mut extra = Vec::new();
                                lower_pat_constraints(cx, pat, MetaExpr::Var(bind), &mut extra);
                                for p in extra {
                                    plan = RelPlan::Filter {
                                        input: Box::new(plan),
                                        pred: p,
                                    };
                                }
                            }
                        }
                    }
                    Term::Con(_) | Term::Var(_) => {
                        if let Some((tid, scope)) = cx.resolve_table_term(rhs) {
                            cx.reads.push((tid, EdgePolarity::Positive, rhs.span(), "<-".into()));
                            let bind = cx.push_var(bind_pat_name(pat));
                            let scan = RelPlan::Scan {
                                table: tid,
                                scope,
                                delta: false,
                                bind,
                                filters: Vec::new(),
                                used_cols: Vec::new(),
                            };
                            plan = if matches!(plan, RelPlan::UnitRow) {
                                scan
                            } else {
                                RelPlan::CrossJoin {
                                    left: Box::new(plan),
                                    right: Box::new(scan),
                                }
                            };
                            let mut extra = Vec::new();
                            lower_pat_constraints(cx, pat, MetaExpr::Var(bind), &mut extra);
                            for p in extra {
                                plan = RelPlan::Filter {
                                    input: Box::new(plan),
                                    pred: p,
                                };
                            }
                        } else if matches!(rhs, Term::Con(_)) {
                            plan = RelPlan::Empty;
                        } else {
                            let expr = lower_expr(cx, rhs)?;
                            let bind = cx.push_var(bind_pat_name(pat));
                            plan = RelPlan::FlatMap {
                                input: Box::new(plan),
                                expr,
                                bind,
                            };
                        }
                    }
                    Term::Record {
                        con: Some(cp),
                        spread: None,
                        fields,
                        span: rspan,
                    } => {
                        if let Some((tid, scope)) = cx.resolve_con_path_table(cp) {
                            cx.reads.push((tid, EdgePolarity::Positive, *rspan, "<-".into()));
                            let bind = cx.push_var(bind_pat_name(pat));
                            let scan = RelPlan::Scan {
                                table: tid,
                                scope,
                                delta: false,
                                bind,
                                filters: Vec::new(),
                                used_cols: Vec::new(),
                            };
                            plan = if matches!(plan, RelPlan::UnitRow) {
                                scan
                            } else {
                                RelPlan::CrossJoin {
                                    left: Box::new(plan),
                                    right: Box::new(scan),
                                }
                            };
                            for f in fields {
                                if let RecordFieldInit::Field { path, value, .. } = f {
                                    if let Some(OpticSeg::Field(col_name)) = path.last() {
                                        let val_expr = match value {
                                            Some(v) => lower_expr(cx, v)?,
                                            None => match cx.lookup_var(&col_name.text) {
                                                Some(vid) => MetaExpr::Var(vid),
                                                None => MetaExpr::CallFn {
                                                    fn_name: col_name.text.clone(),
                                                    args: Vec::new(),
                                                },
                                            },
                                        };
                                        plan = RelPlan::Filter {
                                            input: Box::new(plan),
                                            pred: MetaExpr::BinOp {
                                                op: MetaBinOp::Eq,
                                                lhs: Box::new(MetaExpr::FieldProj {
                                                    base: Box::new(MetaExpr::Var(bind)),
                                                    field: col_name.text.clone(),
                                                }),
                                                rhs: Box::new(val_expr),
                                            },
                                        };
                                    }
                                }
                            }
                            let mut extra = Vec::new();
                            lower_pat_constraints(cx, pat, MetaExpr::Var(bind), &mut extra);
                            for p in extra {
                                plan = RelPlan::Filter {
                                    input: Box::new(plan),
                                    pred: p,
                                };
                            }
                        } else {
                            // Unresolved/inactive uppercase table query (e.g. `plug/MyTbl { ... }`
                            // without `use meta plug`) must yield 0 rows rather than fabricating
                            // a literal `Record`.
                            plan = RelPlan::Empty;
                        }
                    }
                    _ => {
                        let expr = lower_expr(cx, rhs)?;
                        let bind = cx.push_var(bind_pat_name(pat));
                        plan = RelPlan::FlatMap {
                            input: Box::new(plan),
                            expr,
                            bind,
                        };
                    }
                }
            }
            DoStmt::Let { decls, .. } => {
                for d in decls {
                    match d {
                        crate::ast::LocalDecl::Bind { pat, body, .. }
                        | crate::ast::LocalDecl::Lazy { pat, body, .. } => {
                            let expr = lower_expr(cx, body)?;
                            let bind = cx.push_var(bind_pat_name(pat));
                            plan = RelPlan::Let {
                                input: Box::new(plan),
                                bind,
                                expr,
                            };
                        }
                        crate::ast::LocalDecl::Eq { name, body, .. } => {
                            let expr = lower_expr(cx, body)?;
                            let bind = cx.push_var(&name.text);
                            plan = RelPlan::Let {
                                input: Box::new(plan),
                                bind,
                                expr,
                            };
                        }
                        crate::ast::LocalDecl::Sig { .. } => {}
                    }
                }
            }
            DoStmt::Expr { term, span } => {
                let expr_t = peel_parens(term);
                if let Term::App(head, args, _) = expr_t {
                    if let Term::Var(vp) = head.as_ref() {
                        match vp.name.text.as_str() {
                            "guard" if args.len() == 1 => {
                                let arg = peel_parens(&args[0]);
                                if let Term::App(h2, a2, _) = arg {
                                    if let Term::Var(vp2) = h2.as_ref() {
                                        if vp2.name.text == "any?" && a2.len() == 1 {
                                            let sub = lower_query_term(
                                                cx,
                                                &a2[0],
                                                RelPlan::UnitRow,
                                                EdgePolarity::Positive,
                                                "any?",
                                            )?;
                                            plan = RelPlan::SemiJoin {
                                                input: Box::new(plan),
                                                subplan: Box::new(sub),
                                            };
                                            continue;
                                        }
                                        if vp2.name.text == "none?" && a2.len() == 1 {
                                            let sub = lower_query_term(
                                                cx,
                                                &a2[0],
                                                RelPlan::UnitRow,
                                                EdgePolarity::Negative,
                                                "none?",
                                            )?;
                                            plan = RelPlan::AntiJoin {
                                                input: Box::new(plan),
                                                probe_keys: Vec::new(),
                                                subplan: Box::new(sub),
                                            };
                                            continue;
                                        }
                                    }
                                }
                                let pred = lower_expr(cx, arg)?;
                                plan = RelPlan::Filter {
                                    input: Box::new(plan),
                                    pred,
                                };
                                continue;
                            }
                            "insert" if args.len() == 1 => {
                                let arg = peel_parens(&args[0]);
                                match arg {
                                    Term::Record { con: Some(cp), .. } => {
                                        let parts = cp.parts();
                                        let rest = match parts.as_slice() {
                                            ["local" | "package", tail @ ..] => {
                                                tail.join("/")
                                            }
                                            ["world", tail @ ..] => {
                                                cx.writes_world = true;
                                                tail.join("/")
                                            }
                                            _ => parts.join("/"),
                                        };
                                        let schema = cx.registry.lookup(&rest).ok_or_else(|| {
                                            PlanError {
                                                span: *span,
                                                message: format!(
                                                    "unknown `insert` target table `{}`",
                                                    parts.join("/")
                                                ),
                                            }
                                        })?;
                                        let tid = schema.id;
                                        cx.writes.push((tid, *span));
                                        let row_expr = lower_expr(cx, arg)?;
                                        plan = RelPlan::EmitTable {
                                            input: Box::new(plan),
                                            target: tid,
                                            row_expr,
                                            span: *span,
                                        };
                                        continue;
                                    }
                                    Term::TableQuery {
                                        table,
                                        kind: TableQueryKind::Keyed(fields),
                                        ..
                                    } => {
                                        let (tid, scope) = cx.resolve_table_ref(table)?;
                                        if scope == MetaScope::World {
                                            cx.writes_world = true;
                                        }
                                        cx.writes.push((tid, *span));
                                        let row_expr = lower_expr(
                                            cx,
                                            &Term::Record {
                                                con: Some(table.path.clone()),
                                                fields: fields.clone(),
                                                spread: None,
                                                span: *span,
                                            },
                                        )?;
                                        plan = RelPlan::EmitTable {
                                            input: Box::new(plan),
                                            target: tid,
                                            row_expr,
                                            span: *span,
                                        };
                                        continue;
                                    }
                                    _ => {}
                                }
                            }
                            "insert" if args.len() == 2 => {
                                let (tid, scope) =
                                    cx.resolve_table_term(&args[0]).ok_or_else(|| PlanError {
                                        span: *span,
                                        message: "`insert` target must name a table".into(),
                                    })?;
                                if scope == MetaScope::World {
                                    cx.writes_world = true;
                                }
                                cx.writes.push((tid, *span));
                                let row_expr = lower_expr(cx, &args[1])?;
                                plan = RelPlan::EmitTable {
                                    input: Box::new(plan),
                                    target: tid,
                                    row_expr,
                                    span: *span,
                                };
                                continue;
                            }
                            "join-cell" if args.len() == 3 => {
                                let (tid, scope) =
                                    cx.resolve_table_term(&args[0]).ok_or_else(|| PlanError {
                                        span: *span,
                                        message: "`join-cell` target must name a lattice".into(),
                                    })?;
                                if scope == MetaScope::World {
                                    cx.writes_world = true;
                                }
                                cx.writes.push((tid, *span));
                                let key_expr = lower_expr(cx, &args[1])?;
                                let val_expr = lower_expr(cx, &args[2])?;
                                plan = RelPlan::JoinLattice {
                                    input: Box::new(plan),
                                    target: tid,
                                    key_expr,
                                    val_expr,
                                    span: *span,
                                };
                                continue;
                            }
                            "warn-at" | "error-at" | "hint-at"
                                if args.len() == 2 || args.len() == 3 =>
                            {
                                let diag_id =
                                    cx.registry.id_of("compiler/Diagnostic").ok_or_else(|| {
                                        PlanError {
                                            span: *span,
                                            message: "built-in `compiler/Diagnostic` missing".into(),
                                        }
                                    })?;
                                cx.writes.push((diag_id, *span));
                                let sev = match vp.name.text.as_str() {
                                    "error-at" => "Error",
                                    "hint-at" => "Hint",
                                    _ => "Warning",
                                };
                                let (code_expr, msg_arg) = if args.len() == 3 {
                                    (lower_expr(cx, &args[1])?, &args[2])
                                } else {
                                    let code = cx.lint_name.clone().unwrap_or_else(|| "lint".into());
                                    (MetaExpr::LitStr(code), &args[1])
                                };
                                let raw_sp_expr = lower_expr(cx, &args[0])?;
                                let target_expr = match &raw_sp_expr {
                                    MetaExpr::FieldProj { base, .. } => match base.as_ref() {
                                        MetaExpr::Var(v) => MetaExpr::CallFn {
                                            fn_name: "__meta_diag_target".into(),
                                            args: vec![MetaExpr::Var(*v)],
                                        },
                                        _ => MetaExpr::LitUnit,
                                    },
                                    MetaExpr::Var(v) => MetaExpr::CallFn {
                                        fn_name: "__meta_diag_target".into(),
                                        args: vec![MetaExpr::Var(*v)],
                                    },
                                    _ => MetaExpr::LitUnit,
                                };
                                let sp_expr = if matches!(raw_sp_expr, MetaExpr::Var(_)) {
                                    MetaExpr::CallFn {
                                        fn_name: "__meta_diag_span".into(),
                                        args: vec![raw_sp_expr],
                                    }
                                } else {
                                    raw_sp_expr
                                };
                                let msg_expr = lower_expr(cx, msg_arg)?;
                                let row_expr = MetaExpr::Record {
                                    ctor: None,
                                    fields: vec![
                                        ("severity".into(), MetaExpr::LitSym(sev.into())),
                                        ("code".into(), code_expr),
                                        ("span".into(), sp_expr),
                                        ("message".into(), msg_expr),
                                        ("notes".into(), MetaExpr::List(Vec::new())),
                                        ("code_flow".into(), MetaExpr::List(Vec::new())),
                                        ("suggest_edit".into(), MetaExpr::LitUnit),
                                        ("target".into(), target_expr),
                                    ],
                                };
                                plan = RelPlan::EmitTable {
                                    input: Box::new(plan),
                                    target: diag_id,
                                    row_expr,
                                    span: *span,
                                };
                                continue;
                            }
                            "any?" if args.len() == 1 => {
                                let sub = lower_query_term(
                                    cx,
                                    &args[0],
                                    RelPlan::UnitRow,
                                    EdgePolarity::Positive,
                                    "any?",
                                )?;
                                plan = RelPlan::SemiJoin {
                                    input: Box::new(plan),
                                    subplan: Box::new(sub),
                                };
                                continue;
                            }
                            "none?" if args.len() == 1 => {
                                let sub = lower_query_term(
                                    cx,
                                    &args[0],
                                    RelPlan::UnitRow,
                                    EdgePolarity::Negative,
                                    "none?",
                                )?;
                                plan = RelPlan::AntiJoin {
                                    input: Box::new(plan),
                                    probe_keys: Vec::new(),
                                    subplan: Box::new(sub),
                                };
                                continue;
                            }
                            _ => {}
                        }
                    }
                }
                // `yield e` / `pure e` names the query's result, so its
                // binding is the one `query_rows` projects.
                let (expr, bind) = match projection_body(expr_t) {
                    Some(body) => {
                        let bind = cx.fresh_var("result");
                        cx.projection = Some(bind);
                        (lower_expr(cx, body)?, bind)
                    }
                    None => (lower_expr(cx, expr_t)?, cx.fresh_var("_")),
                };
                plan = RelPlan::Let {
                    input: Box::new(plan),
                    bind,
                    expr,
                };
            }
            DoStmt::Splice { .. } => {}
        }
    }
    cx.step_depth -= 1;
    if outermost {
        // `marks` holds each statement's *incoming* plan; a statement's own
        // count is the row count of its outgoing plan, which is the next
        // statement's incoming plan.
        cx.steps = marks;
    }
    Ok(plan)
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
/// would. The caller checks the resulting plan for writes.
pub fn lower_query_body(
    term: &Term,
    registry: &TableRegistry,
) -> Result<(RelPlan, Option<VarId>), PlanError> {
    let mut cx = LowerCx::new(registry, MetaScope::Package);
    let plan = lower_query_term(&mut cx, term, RelPlan::UnitRow, EdgePolarity::Positive, "query")?;
    Ok((plan, cx.projection))
}

pub fn lower_meta_rule_decl(
    id: RuleId,
    module: &str,
    decl: &MetaDecl,
    attrs: &[Attribute],
    registry: &TableRegistry,
    default_step: TableStep,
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

    let mut cx = LowerCx::new(registry, MetaScope::Package);
    if is_lint {
        cx.lint_name = Some(name.clone());
    }
    let mut plan = lower_query_term(
        &mut cx,
        body,
        RelPlan::UnitRow,
        EdgePolarity::Positive,
        "rule",
    )?;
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
                                MetaExpr::CallFn {
                                    fn_name: "__meta_allow_matches".into(),
                                    args: vec![MetaExpr::Var(allow_var), row_expr.clone()],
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
    })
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
        MetaExpr::FieldProj { base, .. } | MetaExpr::UnaryOp { arg: base, .. } => {
            expr_uses_world(base)
        }
        MetaExpr::BinOp { lhs, rhs, .. } => expr_uses_world(lhs) || expr_uses_world(rhs),
        MetaExpr::Tuple(xs) | MetaExpr::List(xs) => xs.iter().any(expr_uses_world),
        MetaExpr::Record { fields, .. } => fields.iter().any(|(_, v)| expr_uses_world(v)),
        MetaExpr::If {
            cond,
            then_br,
            else_br,
        } => expr_uses_world(cond) || expr_uses_world(then_br) || expr_uses_world(else_br),
        MetaExpr::Case { scrut, alts } => {
            expr_uses_world(scrut) || alts.iter().any(|(_, b)| expr_uses_world(b))
        }
        MetaExpr::CallFn { args, .. } => args.iter().any(expr_uses_world),
        MetaExpr::ShortestWitness { row_expr, .. } => expr_uses_world(row_expr),
        MetaExpr::DerivedConstraints { sig_expr, type_expr } => {
            expr_uses_world(sig_expr) || expr_uses_world(type_expr)
        }
        _ => false,
    }
}

/// Pass 1: Split conjunctions (`a && b` and desugared `if a then b else False`) into atomic predicates.
#[crate::grows_stack]
fn split_conjunctions(expr: &MetaExpr, out: &mut Vec<MetaExpr>) {
    match expr {
        MetaExpr::BinOp {
            op: MetaBinOp::And,
            lhs,
            rhs,
        } => {
            split_conjunctions(lhs, out);
            split_conjunctions(rhs, out);
        }
        MetaExpr::If {
            cond,
            then_br,
            else_br,
        } if matches!(else_br.as_ref(), MetaExpr::LitBool(false)) => {
            split_conjunctions(cond, out);
            split_conjunctions(then_br, out);
        }
        other => out.push(other.clone()),
    }
}

#[crate::grows_stack]
fn free_vars_expr(e: &MetaExpr, out: &mut BTreeSet<VarId>) {
    match e {
        MetaExpr::Var(v) => {
            out.insert(*v);
        }
        MetaExpr::FieldProj { base, .. } | MetaExpr::UnaryOp { arg: base, .. } => {
            free_vars_expr(base, out);
        }
        MetaExpr::BinOp { lhs, rhs, .. } => {
            free_vars_expr(lhs, out);
            free_vars_expr(rhs, out);
        }
        MetaExpr::Tuple(xs) | MetaExpr::List(xs) => {
            for x in xs {
                free_vars_expr(x, out);
            }
        }
        MetaExpr::Record { fields, .. } => {
            for (_, v) in fields {
                free_vars_expr(v, out);
            }
        }
        MetaExpr::If {
            cond,
            then_br,
            else_br,
        } => {
            free_vars_expr(cond, out);
            free_vars_expr(then_br, out);
            free_vars_expr(else_br, out);
        }
        MetaExpr::Case { scrut, alts } => {
            free_vars_expr(scrut, out);
            for (_, b) in alts {
                free_vars_expr(b, out);
            }
        }
        MetaExpr::CallFn { args, .. } => {
            for a in args {
                free_vars_expr(a, out);
            }
        }
        MetaExpr::ShortestWitness { row_expr, .. } => {
            free_vars_expr(row_expr, out);
        }
        MetaExpr::DerivedConstraints { sig_expr, type_expr } => {
            free_vars_expr(sig_expr, out);
            free_vars_expr(type_expr, out);
        }
        MetaExpr::Any(p) | MetaExpr::None(p) | MetaExpr::Count(p) => {
            let _ = p;
        }
        _ => {}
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
        MetaExpr::UnaryOp { arg, .. } => collect_used_cols_expr(arg, out),
        MetaExpr::BinOp { lhs, rhs, .. } => {
            collect_used_cols_expr(lhs, out);
            collect_used_cols_expr(rhs, out);
        }
        MetaExpr::Tuple(xs) | MetaExpr::List(xs) => {
            for x in xs {
                collect_used_cols_expr(x, out);
            }
        }
        MetaExpr::Record { fields, .. } => {
            for (_, v) in fields {
                collect_used_cols_expr(v, out);
            }
        }
        MetaExpr::If {
            cond,
            then_br,
            else_br,
        } => {
            collect_used_cols_expr(cond, out);
            collect_used_cols_expr(then_br, out);
            collect_used_cols_expr(else_br, out);
        }
        MetaExpr::Case { scrut, alts } => {
            collect_used_cols_expr(scrut, out);
            for (_, b) in alts {
                collect_used_cols_expr(b, out);
            }
        }
        MetaExpr::CallFn { args, .. } => {
            for a in args {
                collect_used_cols_expr(a, out);
            }
        }
        MetaExpr::ShortestWitness { row_expr, .. } => {
            collect_used_cols_expr(row_expr, out);
        }
        MetaExpr::DerivedConstraints { sig_expr, type_expr } => {
            collect_used_cols_expr(sig_expr, out);
            collect_used_cols_expr(type_expr, out);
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
fn expr_has_call(e: &MetaExpr) -> bool {
    match e {
        MetaExpr::CallFn { .. } => true,
        MetaExpr::FieldProj { base, .. } | MetaExpr::UnaryOp { arg: base, .. } => {
            expr_has_call(base)
        }
        MetaExpr::BinOp { lhs, rhs, .. } => expr_has_call(lhs) || expr_has_call(rhs),
        MetaExpr::Tuple(xs) | MetaExpr::List(xs) => xs.iter().any(expr_has_call),
        MetaExpr::Record { fields, .. } => fields.iter().any(|(_, v)| expr_has_call(v)),
        MetaExpr::If {
            cond,
            then_br,
            else_br,
        } => expr_has_call(cond) || expr_has_call(then_br) || expr_has_call(else_br),
        MetaExpr::Case { scrut, alts } => {
            expr_has_call(scrut) || alts.iter().any(|(_, b)| expr_has_call(b))
        }
        MetaExpr::ShortestWitness { row_expr, .. } => expr_has_call(row_expr),
        MetaExpr::DerivedConstraints { sig_expr, type_expr } => {
            expr_has_call(sig_expr) || expr_has_call(type_expr)
        }
        MetaExpr::Any(p) | MetaExpr::None(p) | MetaExpr::Count(p) => plan_has_call(p),
        _ => false,
    }
}

#[crate::grows_stack]
fn plan_has_call(plan: &RelPlan) -> bool {
    match plan {
        RelPlan::Scan { filters, .. } => filters.iter().any(expr_has_call),
        RelPlan::LatticeProbe { key_exprs, .. } => key_exprs.iter().any(expr_has_call),
        RelPlan::HashJoin {
            left,
            left_keys,
            right_filters,
            ..
        } => {
            plan_has_call(left)
                || left_keys.iter().any(expr_has_call)
                || right_filters.iter().any(expr_has_call)
        }
        RelPlan::CrossJoin { left, right } => plan_has_call(left) || plan_has_call(right),
        RelPlan::Filter { input, pred } => plan_has_call(input) || expr_has_call(pred),
        RelPlan::Let { input, expr, .. } | RelPlan::FlatMap { input, expr, .. } => {
            plan_has_call(input) || expr_has_call(expr)
        }
        RelPlan::Reach { edge_plan, .. } => plan_has_call(edge_plan),
        RelPlan::SemiJoin { input, subplan } | RelPlan::AntiJoin { input, subplan, .. } => {
            plan_has_call(input) || plan_has_call(subplan)
        }
        RelPlan::GroupBy {
            input, key_expr, ..
        }
        | RelPlan::SortBy {
            input, key_expr, ..
        } => plan_has_call(input) || expr_has_call(key_expr),
        RelPlan::ToList { input, .. } => plan_has_call(input),
        RelPlan::ShortestWitness { row_expr, .. } => expr_has_call(row_expr),
        RelPlan::EmitTable {
            input, row_expr, ..
        } => plan_has_call(input) || expr_has_call(row_expr),
        RelPlan::JoinLattice {
            input,
            key_expr,
            val_expr,
            ..
        } => plan_has_call(input) || expr_has_call(key_expr) || expr_has_call(val_expr),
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
    if plan_has_call(plan) {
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
        MetaBinOp::Lt => "Lt",
        MetaBinOp::Le => "Le",
        MetaBinOp::Gt => "Gt",
        MetaBinOp::Ge => "Ge",
        MetaBinOp::And => "And",
        MetaBinOp::Or => "Or",
        MetaBinOp::Add => "Add",
        MetaBinOp::Sub => "Sub",
        MetaBinOp::Mul => "Mul",
        MetaBinOp::Concat => "Concat",
    }
}

fn binop_from_str(s: &str) -> Option<MetaBinOp> {
    Some(match s {
        "Eq" => MetaBinOp::Eq,
        "Ne" => MetaBinOp::Ne,
        "Lt" => MetaBinOp::Lt,
        "Le" => MetaBinOp::Le,
        "Gt" => MetaBinOp::Gt,
        "Ge" => MetaBinOp::Ge,
        "And" => MetaBinOp::And,
        "Or" => MetaBinOp::Or,
        "Add" => MetaBinOp::Add,
        "Sub" => MetaBinOp::Sub,
        "Mul" => MetaBinOp::Mul,
        "Concat" => MetaBinOp::Concat,
        _ => return None,
    })
}

fn unary_to_str(op: MetaUnaryOp) -> &'static str {
    match op {
        MetaUnaryOp::Not => "Not",
        MetaUnaryOp::Neg => "Neg",
        MetaUnaryOp::Show => "Show",
        MetaUnaryOp::Len => "Len",
    }
}

fn unary_from_str(s: &str) -> Option<MetaUnaryOp> {
    Some(match s {
        "Not" => MetaUnaryOp::Not,
        "Neg" => MetaUnaryOp::Neg,
        "Show" => MetaUnaryOp::Show,
        "Len" => MetaUnaryOp::Len,
        _ => return None,
    })
}

fn pat_to_serde(p: &MetaPat) -> serde_json::Value {
    use serde_json::json;
    match p {
        MetaPat::Wild => json!({"k": "Wild"}),
        MetaPat::Var(v) => json!({"k": "Var", "id": v.0}),
        MetaPat::Bool(b) => json!({"k": "Bool", "v": b}),
        MetaPat::Int(i) => json!({"k": "Int", "v": i.to_string()}),
        MetaPat::Str(s) => json!({"k": "Str", "v": s}),
        MetaPat::Sym(s) => json!({"k": "Sym", "v": s}),
        MetaPat::Tuple(ps) => json!({"k": "Tuple", "xs": ps.iter().map(pat_to_serde).collect::<Vec<_>>()}),
        MetaPat::Con { ctor, args } => json!({"k": "Con", "ctor": ctor, "args": args.iter().map(pat_to_serde).collect::<Vec<_>>()}),
    }
}

fn pat_from_serde(v: &serde_json::Value) -> Option<MetaPat> {
    match v.get("k")?.as_str()? {
        "Wild" => Some(MetaPat::Wild),
        "Var" => Some(MetaPat::Var(VarId(v.get("id")?.as_u64()? as u32))),
        "Bool" => Some(MetaPat::Bool(v.get("v")?.as_bool()?)),
        "Int" => Some(MetaPat::Int(v.get("v")?.as_str()?.parse().ok()?)),
        "Str" => Some(MetaPat::Str(v.get("v")?.as_str()?.to_string())),
        "Sym" => Some(MetaPat::Sym(v.get("v")?.as_str()?.to_string())),
        "Tuple" => Some(MetaPat::Tuple(
            v.get("xs")?.as_array()?.iter().map(pat_from_serde).collect::<Option<Vec<_>>>()?,
        )),
        "Con" => Some(MetaPat::Con {
            ctor: v.get("ctor")?.as_str()?.to_string(),
            args: v.get("args")?.as_array()?.iter().map(pat_from_serde).collect::<Option<Vec<_>>>()?,
        }),
        _ => None,
    }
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
        MetaExpr::FieldProj { base, field } => json!({"k": "FieldProj", "base": expr_to_serde(base, reg), "field": field}),
        MetaExpr::Tuple(xs) => json!({"k": "Tuple", "xs": xs.iter().map(|x| expr_to_serde(x, reg)).collect::<Vec<_>>()}),
        MetaExpr::List(xs) => json!({"k": "List", "xs": xs.iter().map(|x| expr_to_serde(x, reg)).collect::<Vec<_>>()}),
        MetaExpr::Record { ctor, fields } => json!({
            "k": "Record",
            "ctor": ctor,
            "fields": fields.iter().map(|(n, x)| json!([n, expr_to_serde(x, reg)])).collect::<Vec<_>>(),
        }),
        MetaExpr::BinOp { op, lhs, rhs } => json!({"k": "BinOp", "op": binop_to_str(*op), "lhs": expr_to_serde(lhs, reg), "rhs": expr_to_serde(rhs, reg)}),
        MetaExpr::UnaryOp { op, arg } => json!({"k": "UnaryOp", "op": unary_to_str(*op), "arg": expr_to_serde(arg, reg)}),
        MetaExpr::If { cond, then_br, else_br } => json!({"k": "If", "c": expr_to_serde(cond, reg), "t": expr_to_serde(then_br, reg), "e": expr_to_serde(else_br, reg)}),
        MetaExpr::Case { scrut, alts } => json!({
            "k": "Case",
            "scrut": expr_to_serde(scrut, reg),
            "alts": alts.iter().map(|(p, b)| json!([pat_to_serde(p), expr_to_serde(b, reg)])).collect::<Vec<_>>(),
        }),
        MetaExpr::CallFn { fn_name, args } => json!({"k": "CallFn", "fn": fn_name, "args": args.iter().map(|a| expr_to_serde(a, reg)).collect::<Vec<_>>()}),
        MetaExpr::Any(p) => json!({"k": "Any", "p": rel_plan_to_serde(p, reg)}),
        MetaExpr::None(p) => json!({"k": "None", "p": rel_plan_to_serde(p, reg)}),
        MetaExpr::Count(p) => json!({"k": "Count", "p": rel_plan_to_serde(p, reg)}),
        MetaExpr::ShortestWitness { table, row_expr } => json!({"k": "ShortestWitness", "table": table_name_or_id(reg, *table), "row": expr_to_serde(row_expr, reg)}),
        MetaExpr::DerivedConstraints { sig_expr, type_expr } => json!({"k": "DerivedConstraints", "sig": expr_to_serde(sig_expr, reg), "ty": expr_to_serde(type_expr, reg)}),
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
        "FieldProj" => Some(MetaExpr::FieldProj {
            base: Box::new(expr_from_serde(v.get("base")?, reg)?),
            field: v.get("field")?.as_str()?.to_string(),
        }),
        "Tuple" => Some(MetaExpr::Tuple(
            v.get("xs")?.as_array()?.iter().map(|x| expr_from_serde(x, reg)).collect::<Option<Vec<_>>>()?,
        )),
        "List" => Some(MetaExpr::List(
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
        "UnaryOp" => Some(MetaExpr::UnaryOp {
            op: unary_from_str(v.get("op")?.as_str()?)?,
            arg: Box::new(expr_from_serde(v.get("arg")?, reg)?),
        }),
        "If" => Some(MetaExpr::If {
            cond: Box::new(expr_from_serde(v.get("c")?, reg)?),
            then_br: Box::new(expr_from_serde(v.get("t")?, reg)?),
            else_br: Box::new(expr_from_serde(v.get("e")?, reg)?),
        }),
        "Case" => {
            let scrut = Box::new(expr_from_serde(v.get("scrut")?, reg)?);
            let mut alts = Vec::new();
            for pair in v.get("alts")?.as_array()? {
                let arr = pair.as_array()?;
                alts.push((pat_from_serde(arr.first()?)?, expr_from_serde(arr.get(1)?, reg)?));
            }
            Some(MetaExpr::Case { scrut, alts })
        }
        "CallFn" => Some(MetaExpr::CallFn {
            fn_name: v.get("fn")?.as_str()?.to_string(),
            args: v.get("args")?.as_array()?.iter().map(|a| expr_from_serde(a, reg)).collect::<Option<Vec<_>>>()?,
        }),
        "Any" => Some(MetaExpr::Any(Box::new(rel_plan_from_serde(v.get("p")?, reg)?))),
        "None" => Some(MetaExpr::None(Box::new(rel_plan_from_serde(v.get("p")?, reg)?))),
        "Count" => Some(MetaExpr::Count(Box::new(rel_plan_from_serde(v.get("p")?, reg)?))),
        "ShortestWitness" => Some(MetaExpr::ShortestWitness {
            table: resolve_table_name_or_id(reg, v.get("table")?.as_str()?)?,
            row_expr: Box::new(expr_from_serde(v.get("row")?, reg)?),
        }),
        "DerivedConstraints" => Some(MetaExpr::DerivedConstraints {
            sig_expr: Box::new(expr_from_serde(v.get("sig")?, reg)?),
            type_expr: Box::new(expr_from_serde(v.get("ty")?, reg)?),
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

pub fn compiled_rule_to_serde(cr: &CompiledRulePlan, reg: &TableRegistry) -> serde_json::Value {
    use serde_json::json;
    json!({
        "plan": rel_plan_to_serde(&cr.plan, reg),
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
        "var_names": cr.var_names.iter().map(|(k, v)| json!([k.0, v])).collect::<Vec<_>>(),
    })
}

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
                    lower_meta_rule_decl(id, "test", md, attrs, reg, TableStep::Step3CoreLint)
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
