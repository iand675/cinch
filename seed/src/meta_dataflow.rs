//! Parameterized `meta` module instantiation (`use meta mod (args) as alias`)
//! and built-in IFDS `meta/dataflow` / `meta/taint` engine with bounded
//! `AccessPath` (k = 3), two-stage forward ∩ backward pruning, `BarrierGuard`
//! (`meta/core-guards` + `DomTree::dominates`), big-step `FlowSummary`, and
//! `ProvenanceArena` chains for `shortest-witness` -> SARIF `codeFlows`.

use crate::ast::{self, Span};
use crate::interface::FlowEdgeExport;
use crate::meta_driver::{CollectedMetaFact, CollectedMetaRule, MetaState, UseMetaEntry};
use crate::meta_eval::{FactRef, MetaEngine, MetaFnEvaluator};
use crate::meta_tables::{
    meta_symbol, split_meta_symbol, ColumnSchema, MetaColType, MetaScope, MetaValue, PopulationMode,
    TableId, TableKind, TableSchema, TableStep,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

pub const DEFAULT_ACCESS_PATH_K: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(crate::Snap)]
pub enum BuiltinDataflowKind {
    Dataflow,
    Taint,
}

#[derive(Clone, Debug)]
#[derive(crate::Snap)]
pub struct DataflowInstanceSpec {
    pub alias: String,
    pub kind: BuiltinDataflowKind,
    pub config_arg: Option<ast::Term>,
    pub importer_module: String,
    pub span: Span,
}

#[derive(Clone, Debug, Default)]
pub struct ParameterizedMetaResolution {
    pub instantiated_tables: Vec<(String, Vec<ast::Attribute>, ast::Name, Vec<ast::FieldDecl>, Span)>,
    pub instantiated_lattices: Vec<(
        String,
        Vec<ast::Attribute>,
        ast::Name,
        Vec<ast::TypeBinder>,
        ast::Type,
        Span,
    )>,
    pub instantiated_rules: Vec<CollectedMetaRule>,
    pub instantiated_facts: Vec<CollectedMetaFact>,
    pub dataflow_instances: Vec<DataflowInstanceSpec>,
    pub skipped_param_modules: HashSet<String>,
    pub alias_table_stamps: HashMap<String, HashMap<String, String>>,
}

/// Stamp table references & substitute module parameters inside an `ast::Term` for
/// a parameterized `meta` module instantiation `use meta mod (args) as alias`.
#[crate::grows_stack]
fn rewrite_term_for_instantiation(
    term: &ast::Term,
    param_subst: &HashMap<String, ast::Term>,
    table_rename: &HashMap<String, String>,
    method_overrides: &HashMap<(String, String), ast::Term>,
) -> ast::Term {
    use ast::Term;
    let r = |t: &Term| rewrite_term_for_instantiation(t, param_subst, table_rename, method_overrides);
    match term {
        Term::Ann(inner, ty, sp) => Term::Ann(Box::new(r(inner)), ty.clone(), *sp),
        Term::Neg(inner, sp) => Term::Neg(Box::new(r(inner)), *sp),
        Term::Var(vp) => {
            if vp.quals.is_empty() {
                if let Some(sub) = param_subst.get(&vp.name.text) {
                    return sub.clone();
                }
            }
            let full = vp
                .quals
                .iter()
                .map(|q| q.text.as_str())
                .chain(std::iter::once(vp.name.text.as_str()))
                .collect::<Vec<_>>()
                .join("/");
            if let Some(renamed) = table_rename.get(&full) {
                let segs: Vec<ast::Name> = renamed
                    .split('/')
                    .map(|s| ast::Name::new(s, vp.name.span))
                    .collect();
                if let Some((last, quals)) = segs.split_last() {
                    return Term::Var(ast::VarPath {
                        quals: quals.to_vec(),
                        name: last.clone(),
                    });
                }
            }
            term.clone()
        }
        Term::Con(cp) => {
            let full = cp.parts().join("/");
            if let Some(renamed) = table_rename.get(&full) {
                return Term::Con(ast::ConPath {
                    segments: renamed
                        .split('/')
                        .map(|s| ast::Name::new(s, cp.span()))
                        .collect(),
                });
            }
            term.clone()
        }
        Term::Proj(base, field, sp) => {
            if let Term::Var(vp) = base.as_ref() {
                if vp.quals.is_empty() {
                    if let Some(ov) = method_overrides.get(&(vp.name.text.clone(), field.text.clone())) {
                        return ov.clone();
                    }
                }
            }
            Term::Proj(Box::new(r(base)), field.clone(), *sp)
        }
        Term::TableQuery { table, kind, span } => {
            let full = table.path.parts().join("/");
            let new_path = if let Some(renamed) = table_rename.get(&full) {
                ast::ConPath {
                    segments: renamed
                        .split('/')
                        .map(|s| ast::Name::new(s, table.path.span()))
                        .collect(),
                }
            } else {
                table.path.clone()
            };
            let new_kind = match kind {
                ast::TableQueryKind::Keyed(fields) => ast::TableQueryKind::Keyed(
                    fields
                        .iter()
                        .map(|f| match f {
                            ast::RecordFieldInit::Field { path, value, span } => {
                                ast::RecordFieldInit::Field {
                                    path: path.clone(),
                                    value: value.as_ref().map(r),
                                    span: *span,
                                }
                            }
                            ast::RecordFieldInit::Splice(inner, span) => {
                                ast::RecordFieldInit::Splice(Box::new(r(inner)), *span)
                            }
                        })
                        .collect(),
                ),
                ast::TableQueryKind::LatticeIndex(keys) => {
                    ast::TableQueryKind::LatticeIndex(keys.iter().map(r).collect())
                }
            };
            Term::TableQuery {
                table: ast::TableRef {
                    scope: table.scope,
                    path: new_path,
                    span: table.span,
                },
                kind: new_kind,
                span: *span,
            }
        }
        Term::App(h, args, sp) => {
            Term::App(Box::new(r(h)), args.iter().map(r).collect(), *sp)
        }
        Term::Infix(ts, ops, sp) => {
            Term::Infix(ts.iter().map(r).collect(), ops.clone(), *sp)
        }
        Term::Tuple(xs, sp) => Term::Tuple(xs.iter().map(r).collect(), *sp),
        Term::List(xs, sp) => Term::List(xs.iter().map(r).collect(), *sp),
        Term::Record { con, fields, spread, span } => {
            let new_con = con.as_ref().map(|cp| {
                let full = cp.parts().join("/");
                if let Some(renamed) = table_rename.get(&full) {
                    ast::ConPath {
                        segments: renamed
                            .split('/')
                            .map(|s| ast::Name::new(s, cp.span()))
                            .collect(),
                    }
                } else {
                    cp.clone()
                }
            });
            let new_fields = fields
                .iter()
                .map(|f| match f {
                    ast::RecordFieldInit::Field { path, value, span } => {
                        ast::RecordFieldInit::Field {
                            path: path.clone(),
                            value: value.as_ref().map(r),
                            span: *span,
                        }
                    }
                    ast::RecordFieldInit::Splice(inner, span) => {
                        ast::RecordFieldInit::Splice(Box::new(r(inner)), *span)
                    }
                })
                .collect();
            Term::Record {
                con: new_con,
                fields: new_fields,
                spread: spread.as_ref().map(|s| Box::new(r(s))),
                span: *span,
            }
        }
        Term::If {
            cond,
            then,
            els,
            cond_attrs,
            then_attrs,
            else_attrs,
            span,
        } => Term::If {
            cond: Box::new(r(cond)),
            then: Box::new(r(then)),
            els: Box::new(r(els)),
            cond_attrs: cond_attrs.clone(),
            then_attrs: then_attrs.clone(),
            else_attrs: else_attrs.clone(),
            span: *span,
        },
        Term::Lam(pats, body, sp) => Term::Lam(pats.clone(), Box::new(r(body)), *sp),
        Term::Let(decls, body, span) => {
            let new_decls = decls
                .iter()
                .map(|d| match d {
                    ast::LocalDecl::Bind { pat, body, span } => ast::LocalDecl::Bind {
                        pat: pat.clone(),
                        body: r(body),
                        span: *span,
                    },
                    ast::LocalDecl::Lazy { pat, body, span } => ast::LocalDecl::Lazy {
                        pat: pat.clone(),
                        body: r(body),
                        span: *span,
                    },
                    ast::LocalDecl::Eq { name, pats, body, span } => ast::LocalDecl::Eq {
                        name: name.clone(),
                        pats: pats.clone(),
                        body: r(body),
                        span: *span,
                    },
                    other => other.clone(),
                })
                .collect();
            Term::Let(new_decls, Box::new(r(body)), *span)
        }
        Term::Do { provider, stmts, span } => {
            let new_stmts = stmts
                .iter()
                .map(|st| match st {
                    ast::DoStmt::Bind { pat, term, fallible, span } => ast::DoStmt::Bind {
                        pat: pat.clone(),
                        term: r(term),
                        fallible: *fallible,
                        span: *span,
                    },
                    ast::DoStmt::Let { decls, span } => ast::DoStmt::Let {
                        decls: decls
                            .iter()
                            .map(|d| match d {
                                ast::LocalDecl::Bind { pat, body, span } => ast::LocalDecl::Bind {
                                    pat: pat.clone(),
                                    body: r(body),
                                    span: *span,
                                },
                                ast::LocalDecl::Lazy { pat, body, span } => ast::LocalDecl::Lazy {
                                    pat: pat.clone(),
                                    body: r(body),
                                    span: *span,
                                },
                                ast::LocalDecl::Eq { name, pats, body, span } => ast::LocalDecl::Eq {
                                    name: name.clone(),
                                    pats: pats.clone(),
                                    body: r(body),
                                    span: *span,
                                },
                                other => other.clone(),
                            })
                            .collect(),
                        span: *span,
                    },
                    ast::DoStmt::Expr { term, span } => ast::DoStmt::Expr {
                        term: r(term),
                        span: *span,
                    },
                    ast::DoStmt::Splice { body, span } => ast::DoStmt::Splice {
                        body: r(body),
                        span: *span,
                    },
                })
                .collect();
            Term::Do {
                provider: provider.clone(),
                stmts: new_stmts,
                span: *span,
            }
        }
        Term::Case(scrut, alts, sp) => {
            let new_alts = alts
                .iter()
                .map(|alt| match alt {
                    ast::Alt::Arm(arm) => ast::Alt::Arm(ast::AltArm {
                        attrs: arm.attrs.clone(),
                        pat: arm.pat.clone(),
                        guard: arm.guard.as_ref().map(r),
                        guard_attrs: arm.guard_attrs.clone(),
                        body: r(&arm.body),
                        span: arm.span,
                    }),
                    other => other.clone(),
                })
                .collect();
            Term::Case(Box::new(r(scrut)), new_alts, *sp)
        }
        _ => term.clone(),
    }
}

/// Resolve all `use meta <mod> (<args>) as <alias>` instantiations across both
/// user-defined parameterized `meta` modules and built-in `meta/taint` / `meta/dataflow`.
pub fn instantiate_parameterized_meta_state(
    meta_state: &MetaState,
    mod_param_asts: &HashMap<String, Vec<ast::ParamDecl>>,
    named_instance_methods: &HashMap<String, HashMap<String, (Vec<String>, ast::Term)>>,
) -> Result<ParameterizedMetaResolution, crate::Error> {
    let mut res = ParameterizedMetaResolution::default();

    // Any module with `module (params)` that declares meta tables/lattices/rules/facts
    // is treated as a parameterized meta template (never run uninstantiated).
    for (m, params) in mod_param_asts {
        if !params.is_empty() {
            res.skipped_param_modules.insert(m.clone());
        }
    }

    let mut seen_aliases: HashSet<(String, String)> = HashSet::new();
    for (importer_mod, uses) in &meta_state.use_metas {
        for UseMetaEntry {
            plugin_module,
            alias,
            args,
            span,
        } in uses
        {
            let ns = alias.clone().unwrap_or_else(|| {
                plugin_module
                    .rsplit('/')
                    .next()
                    .unwrap_or(plugin_module)
                    .to_string()
            });

            if plugin_module == "meta/taint" || plugin_module == "meta/dataflow" {
                let kind = if plugin_module == "meta/taint" {
                    BuiltinDataflowKind::Taint
                } else {
                    BuiltinDataflowKind::Dataflow
                };
                if seen_aliases.insert((ns.clone(), plugin_module.clone())) {
                    res.dataflow_instances.push(DataflowInstanceSpec {
                        alias: ns,
                        kind,
                        config_arg: args.first().cloned(),
                        importer_module: importer_mod.clone(),
                        span: *span,
                    });
                }
                continue;
            }

            let Some(params) = mod_param_asts.get(plugin_module) else {
                continue;
            };
            if params.is_empty() {
                continue;
            }
            if !args.is_empty() && args.len() != params.len() {
                return Err(crate::Error::at(
                    *span,
                    format!(
                        "E-META-ARITY: parameterized meta module `{plugin_module}` expects {} argument(s), got {}",
                        params.len(),
                        args.len()
                    ),
                ));
            }
            if !seen_aliases.insert((ns.clone(), plugin_module.clone())) {
                continue;
            }

            let mut param_subst: HashMap<String, ast::Term> = HashMap::new();
            let mut method_overrides: HashMap<(String, String), ast::Term> = HashMap::new();
            for (p, arg) in params.iter().zip(args.iter()) {
                param_subst.insert(p.name.text.clone(), arg.clone());
                if let Some(arg_name) = term_symbol_name(arg) {
                    if let Some(methods) = named_instance_methods.get(&arg_name) {
                        for (mname, (_mparams, mbody)) in methods {
                            method_overrides.insert((p.name.text.clone(), mname.clone()), mbody.clone());
                        }
                    }
                }
            }

            // Stamp tables and lattices belonging to `plugin_module` under `<ns>/<Table>`.
            let mut table_rename: HashMap<String, String> = HashMap::new();
            for (tmod, attrs, name, fields, tsp) in &meta_state.tables {
                if tmod == plugin_module {
                    let stamped_name = format!("{ns}/{}", name.text);
                    table_rename.insert(name.text.clone(), stamped_name.clone());
                    table_rename.insert(format!("{tmod}/{}", name.text), stamped_name.clone());
                    res.instantiated_tables.push((
                        ns.clone(),
                        attrs.clone(),
                        ast::Name::new(&stamped_name, name.span),
                        fields.clone(),
                        *tsp,
                    ));
                }
            }
            for (lmod, attrs, name, lparams, ty, lsp) in &meta_state.lattices {
                if lmod == plugin_module {
                    let stamped_name = format!("{ns}/{}", name.text);
                    table_rename.insert(name.text.clone(), stamped_name.clone());
                    table_rename.insert(format!("{lmod}/{}", name.text), stamped_name.clone());
                    res.instantiated_lattices.push((
                        ns.clone(),
                        attrs.clone(),
                        ast::Name::new(&stamped_name, name.span),
                        lparams.clone(),
                        ty.clone(),
                        *lsp,
                    ));
                }
            }
            res.alias_table_stamps.insert(ns.clone(), table_rename.clone());

            // Stamp rules belonging to `plugin_module`.
            for rule in &meta_state.rules {
                if &rule.module == plugin_module {
                    let mut cloned = rule.clone();
                    cloned.module = format!("{plugin_module}#{ns}");
                    cloned.name = format!("{ns}/{}", rule.name);
                    cloned.body = rewrite_term_for_instantiation(
                        &rule.body,
                        &param_subst,
                        &table_rename,
                        &method_overrides,
                    );
                    res.instantiated_rules.push(cloned);
                }
            }

            // Stamp facts belonging to `plugin_module`.
            for fact in &meta_state.facts {
                if &fact.module == plugin_module {
                    let mut cloned = fact.clone();
                    cloned.module = format!("{plugin_module}#{ns}");
                    let raw_tbl = fact.table.path.parts().join("/");
                    if let Some(stamped) = table_rename.get(&raw_tbl) {
                        cloned.table.path = ast::ConPath {
                            segments: stamped
                                .split('/')
                                .map(|s| ast::Name::new(s, fact.table.path.span()))
                                .collect(),
                        };
                    }
                    cloned.payload = match &fact.payload {
                        ast::FactPayload::Row(fields) => ast::FactPayload::Row(
                            fields
                                .iter()
                                .map(|f| match f {
                                    ast::RecordFieldInit::Field { path, value, span } => {
                                        ast::RecordFieldInit::Field {
                                            path: path.clone(),
                                            value: value.as_ref().map(|v| {
                                                rewrite_term_for_instantiation(
                                                    v,
                                                    &param_subst,
                                                    &table_rename,
                                                    &method_overrides,
                                                )
                                            }),
                                            span: *span,
                                        }
                                    }
                                    ast::RecordFieldInit::Splice(inner, span) => {
                                        ast::RecordFieldInit::Splice(
                                            Box::new(rewrite_term_for_instantiation(
                                                inner,
                                                &param_subst,
                                                &table_rename,
                                                &method_overrides,
                                            )),
                                            *span,
                                        )
                                    }
                                })
                                .collect(),
                        ),
                        ast::FactPayload::LatticeCell { keys, value } => {
                            ast::FactPayload::LatticeCell {
                                keys: keys
                                    .iter()
                                    .map(|k| {
                                        rewrite_term_for_instantiation(
                                            k,
                                            &param_subst,
                                            &table_rename,
                                            &method_overrides,
                                        )
                                    })
                                    .collect(),
                                value: rewrite_term_for_instantiation(
                                    value,
                                    &param_subst,
                                    &table_rename,
                                    &method_overrides,
                                ),
                            }
                        }
                    };
                    res.instantiated_facts.push(cloned);
                }
            }
        }
    }

    Ok(res)
}

#[crate::grows_stack]
pub fn term_symbol_name(t: &ast::Term) -> Option<String> {
    match t {
        ast::Term::Ann(i, _, _) => term_symbol_name(i),
        ast::Term::Var(vp) => Some(if vp.quals.is_empty() {
            vp.name.text.clone()
        } else {
            vp.quals
                .iter()
                .map(|q| q.text.as_str())
                .chain(std::iter::once(vp.name.text.as_str()))
                .collect::<Vec<_>>()
                .join("/")
        }),
        ast::Term::Con(cp) => Some(cp.parts().join("/")),
        ast::Term::Sym(s, _) => Some(s.strip_prefix('\'').unwrap_or(s).to_string()),
        _ => None,
    }
}

/// Register stamped `<alias>/{Source,Sink,Sanitizer,Barrier,Summary,ReachFwd,ReachBwd,HasFlow}`
/// tables in `TableRegistry` for each `use meta meta/taint (...) as <alias>` or `meta/dataflow`.
pub fn register_dataflow_instance_tables(
    reg: &mut crate::meta_tables::TableRegistry,
    specs: &[DataflowInstanceSpec],
) {
    let col = |name: &str, col_type: MetaColType, index: u16, indexed: bool| ColumnSchema {
        name: name.to_string(),
        col_type,
        index,
        indexed,
    };
    for spec in specs {
        let ns = &spec.alias;
        let has_flow_name = format!("{ns}/HasFlow");
        if reg.lookup(&has_flow_name).is_some() {
            continue;
        }
        let mut add_tbl = |suffix: &str, cols: Vec<ColumnSchema>, pk: &[&str]| {
            let cname = format!("{ns}/{suffix}");
            let tid = reg.register_schema(TableSchema {
                id: TableId(0),
                canonical_name: cname.clone(),
                kind: TableKind::SetTable,
                step: TableStep::Step3CoreLint,
                pop_mode: PopulationMode::UserDefined,
                columns: cols,
                key_columns: pk.iter().map(|s| (*s).to_string()).collect(),
                check_constraints: Vec::new(),
                foreign_keys: Vec::new(),
                lattice: None,
                is_private: false,
                lsp_badge: None,
                exported_to_world: false,
                span: Some(spec.span),
            });
            reg.by_name.insert(cname, tid);
        };
        add_tbl(
            "Source",
            vec![
                col("fn", MetaColType::Symbol, 0, true),
                col("node", MetaColType::MetaDyn, 1, false),
                col("var_id", MetaColType::CoreVarId, 2, false),
                col("span", MetaColType::Span, 3, false),
            ],
            &["fn", "node", "var_id"],
        );
        add_tbl(
            "Sink",
            vec![
                col("fn", MetaColType::Symbol, 0, true),
                col("node", MetaColType::MetaDyn, 1, false),
                col("var_id", MetaColType::CoreVarId, 2, false),
                col("block", MetaColType::CoreBlockId, 3, false),
                col("expr_id", MetaColType::CoreExprId, 4, false),
                col("span", MetaColType::Span, 5, false),
            ],
            &["fn", "expr_id"],
        );
        add_tbl(
            "Sanitizer",
            vec![
                col("fn", MetaColType::Symbol, 0, true),
                col("expr_id", MetaColType::CoreExprId, 1, true),
                col("span", MetaColType::Span, 2, false),
            ],
            &["fn", "expr_id"],
        );
        add_tbl(
            "Barrier",
            vec![
                col("fn", MetaColType::Symbol, 0, true),
                col("guarded_block", MetaColType::CoreBlockId, 1, true),
                col("tested_var", MetaColType::Option(Box::new(MetaColType::CoreVarId)), 2, false),
                col("span", MetaColType::Span, 3, false),
            ],
            &["fn", "guarded_block"],
        );
        add_tbl(
            "Summary",
            vec![
                col("fn", MetaColType::Symbol, 0, true),
                col("in_pos", MetaColType::String, 1, true),
                col("out_pos", MetaColType::String, 2, true),
                col("kind", MetaColType::String, 3, false),
            ],
            &["fn", "in_pos", "out_pos", "kind"],
        );
        add_tbl(
            "ReachFwd",
            vec![
                col("fn", MetaColType::Symbol, 0, true),
                col("var_id", MetaColType::CoreVarId, 1, true),
                col("access_path", MetaColType::String, 2, false),
                col("source_fn", MetaColType::Symbol, 3, false),
                col("source_span", MetaColType::Span, 4, false),
                col("span", MetaColType::Span, 5, false),
            ],
            &["fn", "var_id", "access_path", "source_fn"],
        );
        add_tbl(
            "HasFlow",
            vec![
                col("source_fn", MetaColType::Symbol, 0, true),
                col("source_span", MetaColType::Span, 1, false),
                col("sink_fn", MetaColType::Symbol, 2, true),
                col("sink_span", MetaColType::Span, 3, false),
                col("sink_expr", MetaColType::CoreExprId, 4, true),
                col("path_kind", MetaColType::String, 5, false),
            ],
            &["source_fn", "sink_fn", "sink_expr", "path_kind"],
        );
    }
}

// ============================================================================
// 2. Bounded AccessPath (k = 3) & IFDS Execution
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AccessSeg {
    Field(String),
    CtorArg(usize),
    ListElem,
    MapKey,
    MapValue,
    ClosureCapture(usize),
    MutCell,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AccessPath(pub Vec<AccessSeg>);

impl AccessPath {
    pub fn push_bounded(&self, seg: AccessSeg, k: usize) -> Self {
        let mut v = Vec::with_capacity((self.0.len() + 1).min(k));
        v.push(seg);
        for s in &self.0 {
            if v.len() >= k {
                break;
            }
            v.push(s.clone());
        }
        AccessPath(v)
    }

    pub fn format_compact(&self) -> String {
        if self.0.is_empty() {
            return "".to_string();
        }
        self.0
            .iter()
            .map(|s| match s {
                AccessSeg::Field(f) => format!(".{f}"),
                AccessSeg::CtorArg(i) => format!(".#{i}"),
                AccessSeg::ListElem => ".[]".to_string(),
                AccessSeg::MapKey => ".key".to_string(),
                AccessSeg::MapValue => ".val".to_string(),
                AccessSeg::ClosureCapture(i) => format!(".env#{i}"),
                AccessSeg::MutCell => ".*".to_string(),
            })
            .collect::<Vec<_>>()
            .join("")
    }

    pub fn from_export_strs(parts: &[String]) -> Self {
        let segs = parts
            .iter()
            .take(DEFAULT_ACCESS_PATH_K)
            .map(|s| {
                if s == "ListElem" || s == ".[]" {
                    AccessSeg::ListElem
                } else if s == "MapKey" || s == ".key" {
                    AccessSeg::MapKey
                } else if s == "MapValue" || s == ".val" {
                    AccessSeg::MapValue
                } else if s == "MutCell" || s == ".*" {
                    AccessSeg::MutCell
                } else if let Some(rest) = s.strip_prefix("slot_") {
                    AccessSeg::CtorArg(rest.parse().unwrap_or(0))
                } else if let Some(rest) = s.strip_prefix("field_") {
                    AccessSeg::CtorArg(rest.parse().unwrap_or(0))
                } else if let Some(rest) = s.strip_prefix("ctor_arg_") {
                    AccessSeg::CtorArg(rest.parse().unwrap_or(0))
                } else if let Some(rest) = s.strip_prefix("env_") {
                    AccessSeg::ClosureCapture(rest.parse().unwrap_or(0))
                } else if let Some(rest) = s.strip_prefix("capture_") {
                    AccessSeg::ClosureCapture(rest.parse().unwrap_or(0))
                } else {
                    AccessSeg::Field(s.clone())
                }
            })
            .collect();
        AccessPath(segs)
    }
}

fn flow_content_to_seg(v: &MetaValue) -> Option<(bool /* is_identity */, AccessSeg)> {
    if let MetaValue::Adt { ctor, fields, .. } = v {
        match ctor.as_str() {
            "FieldContent" => {
                let fname = fields.get(1).and_then(|x| x.as_str_like()).unwrap_or("");
                if fname == "_self" {
                    Some((true, AccessSeg::Field("_self".into())))
                } else {
                    Some((false, AccessSeg::Field(fname.to_string())))
                }
            }
            "CtorArgContent" => {
                let idx = fields.get(1).and_then(|x| x.as_u32()).unwrap_or(0) as usize;
                Some((false, AccessSeg::CtorArg(idx)))
            }
            "ListElem" => Some((false, AccessSeg::ListElem)),
            "MapKey" => Some((false, AccessSeg::MapKey)),
            "MapValue" => Some((false, AccessSeg::MapValue)),
            "ClosureCapture" => {
                let idx = fields.first().and_then(|x| x.as_u32()).unwrap_or(0) as usize;
                Some((false, AccessSeg::ClosureCapture(idx)))
            }
            "MutCell" => Some((false, AccessSeg::MutCell)),
            _ => None,
        }
    } else {
        None
    }
}

#[derive(Clone, Debug, Default)]
struct ConfigHints {
    source_attrs: Vec<String>,
    source_fns: Vec<String>,
    sink_fns: Vec<String>,
    sanitizer_fns: Vec<String>,
    barrier_guard_fns: Vec<String>,
    barrier_sense: Option<String>,
    sink_arg_index: Option<u32>,
}

#[crate::grows_stack]
fn collect_term_hints(term: &ast::Term, hints: &mut ConfigHints, role: &str) {
    use ast::Term;
    match term {
        Term::Ann(i, _, _) => collect_term_hints(i, hints, role),
        Term::Str(s, _) => match role {
            "source" => {
                hints.source_attrs.push(s.clone());
                hints.source_fns.push(s.clone());
            }
            "sink" => hints.sink_fns.push(s.clone()),
            "sanitizer" => hints.sanitizer_fns.push(s.clone()),
            "barrier" => hints.barrier_guard_fns.push(s.clone()),
            _ => {}
        },
        Term::Sym(s, _) => {
            let clean = s.strip_prefix('\'').unwrap_or(s).to_string();
            match role {
                "source" => hints.source_fns.push(clean),
                "sink" => hints.sink_fns.push(clean),
                "sanitizer" => hints.sanitizer_fns.push(clean),
                "barrier" => hints.barrier_guard_fns.push(clean),
                _ => {}
            }
        }
        Term::Con(cp) => {
            let s = cp.parts().join("/");
            if role == "barrier" && (s == "TrueBranch" || s == "FalseBranch") {
                hints.barrier_sense = Some(s);
            }
        }
        Term::Int(n, _) => {
            if role == "sink" {
                if let Ok(idx) = n.parse::<u32>() {
                    hints.sink_arg_index = Some(idx);
                }
            }
        }
        Term::App(h, args, _) => {
            collect_term_hints(h, hints, role);
            for a in args {
                collect_term_hints(a, hints, role);
            }
        }
        Term::Infix(ts, _, _) | Term::Tuple(ts, _) | Term::List(ts, _) => {
            for t in ts {
                collect_term_hints(t, hints, role);
            }
        }
        Term::Record { fields, spread, .. } => {
            for f in fields {
                if let ast::RecordFieldInit::Field { path, value, .. } = f {
                    if let (Some(ast::OpticSeg::Field(fnm)), Some(v)) = (path.last(), value) {
                        if fnm.text == "arg_index" && role == "sink" {
                            if let Term::Int(n, _) = v {
                                if let Ok(idx) = n.parse::<u32>() {
                                    hints.sink_arg_index = Some(idx);
                                }
                            }
                        } else {
                            collect_term_hints(v, hints, role);
                        }
                    }
                }
            }
            if let Some(sp) = spread {
                collect_term_hints(sp, hints, role);
            }
        }
        Term::TableQuery { kind, .. } => {
            if let ast::TableQueryKind::Keyed(fields) = kind {
                for f in fields {
                    if let ast::RecordFieldInit::Field { path, value, .. } = f {
                        if let (Some(ast::OpticSeg::Field(fnm)), Some(v)) = (path.last(), value) {
                            if fnm.text == "arg_index" && role == "sink" {
                                if let Term::Int(n, _) = v {
                                    if let Ok(idx) = n.parse::<u32>() {
                                        hints.sink_arg_index = Some(idx);
                                    }
                                }
                            } else {
                                collect_term_hints(v, hints, role);
                            }
                        }
                    }
                }
            }
        }
        Term::Do { stmts, .. } => {
            for st in stmts {
                match st {
                    ast::DoStmt::Bind { term: rhs, .. } | ast::DoStmt::Expr { term: rhs, .. } => {
                        collect_term_hints(rhs, hints, role);
                    }
                    ast::DoStmt::Let { decls, .. } => {
                        for d in decls {
                            if let ast::LocalDecl::Bind { body, .. }
                            | ast::LocalDecl::Lazy { body, .. }
                            | ast::LocalDecl::Eq { body, .. } = d
                            {
                                collect_term_hints(body, hints, role);
                            }
                        }
                    }
                    ast::DoStmt::Splice { body, .. } => collect_term_hints(body, hints, role),
                }
            }
        }
        Term::Lam(_, body, _) | Term::Neg(body, _) | Term::Proj(body, _, _) => {
            collect_term_hints(body, hints, role);
        }
        Term::If { cond, then, els, .. } => {
            collect_term_hints(cond, hints, role);
            collect_term_hints(then, hints, role);
            collect_term_hints(els, hints, role);
        }
        Term::Case(scrut, alts, _) => {
            collect_term_hints(scrut, hints, role);
            for a in alts {
                if let ast::Alt::Arm(arm) = a {
                    collect_term_hints(&arm.body, hints, role);
                }
            }
        }
        _ => {}
    }
}

/// Whether two meta symbols name the same function: equal, or one of them
/// is a bare name (a taint configuration may write `'exec-raw`) equal to
/// the other's member.
fn sym_matches(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    match (split_meta_symbol(a), split_meta_symbol(b)) {
        (Some((_, member)), None) => member == b,
        (None, Some((_, member))) => member == a,
        _ => false,
    }
}

/// Evaluate IFDS `meta/dataflow` & `meta/taint` instances with two-stage pruning,
/// lazy per-`fn` Core extraction ONLY on surviving functions, field sensitivity (`k=3`),
/// `BarrierGuard` dominance suppression, and full `ProvenanceArena` witness chains.
pub fn run_ifds_dataflow_instances(
    specs: &[DataflowInstanceSpec],
    named_instance_methods: &HashMap<String, HashMap<String, (Vec<String>, ast::Term)>>,
    dep_flow_summaries: &HashMap<String, Vec<FlowEdgeExport>>,
    engine: &mut MetaEngine<'_>,
    _evaluator: &mut dyn MetaFnEvaluator,
) {
    if specs.is_empty() {
        return;
    }

    // Build bidirectional call graph from Step-3 lightweight tables (`meta/calls`, `meta/method-calls`, `meta/effect-ops`, `meta/arg-fns`)
    let mut callers_of: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut callees_of: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut all_fns: BTreeSet<String> = BTreeSet::new();

    if let Some(tid) = engine.registry.id_of("meta/functions") {
        for row in engine.table_rows_decoded(tid) {
            if let Some(sym) = row.first().and_then(|v| v.as_str_like()) {
                if !sym.is_empty() {
                    all_fns.insert(sym.to_string());
                }
            }
        }
    }
    if let Some(tid) = engine.registry.id_of("meta/calls") {
        for row in engine.table_rows_decoded(tid) {
            let caller = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
            let callee = row.get(1).and_then(|v| v.as_str_like()).unwrap_or("");
            if !caller.is_empty() && !callee.is_empty() {
                callees_of.entry(caller.to_string()).or_default().insert(callee.to_string());
                callers_of.entry(callee.to_string()).or_default().insert(caller.to_string());
                all_fns.insert(caller.to_string());
                all_fns.insert(callee.to_string());
            }
        }
    }
    if let Some(tid) = engine.registry.id_of("meta/arg-fns") {
        for row in engine.table_rows_decoded(tid) {
            let caller = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
            let passed = row.get(3).and_then(|v| v.as_str_like()).unwrap_or("");
            if !caller.is_empty() && !passed.is_empty() {
                callees_of.entry(caller.to_string()).or_default().insert(passed.to_string());
                callers_of.entry(passed.to_string()).or_default().insert(caller.to_string());
            }
        }
    }

    // Collect `dataflow/Summary` rows + `dep_flow_summaries`
    let mut fn_summaries: HashMap<String, Vec<FlowEdgeExport>> =
        dep_flow_summaries.iter().map(|(f, edges)| (meta_symbol(f), edges.clone())).collect();
    if let Some(sum_tid) = engine.registry.id_of("dataflow/Summary") {
        for row in engine.table_rows_decoded(sum_tid) {
            let f = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
            let in_p = row.get(1).and_then(|v| v.as_str_like()).unwrap_or("");
            let out_p = row.get(2).and_then(|v| v.as_str_like()).unwrap_or("");
            let kind = row.get(3).and_then(|v| v.as_str_like()).unwrap_or("Summary");
            if let Some(rest) = in_p.strip_prefix("Param") {
                let mut split = rest.splitn(2, '.');
                let pidx_str = split.next().unwrap_or("");
                if let Ok(pidx) = pidx_str.trim().parse::<u16>() {
                    let param_path: Vec<String> = split
                        .next()
                        .map(|s| {
                            s.split('.')
                                .filter(|seg| !seg.is_empty())
                                .map(str::to_string)
                                .collect()
                        })
                        .unwrap_or_default();
                    let ret_path: Vec<String> = if out_p == "Return" {
                        Vec::new()
                    } else if let Some(rrest) = out_p.strip_prefix("Return.") {
                        rrest
                            .split('.')
                            .filter(|seg| !seg.is_empty())
                            .map(str::to_string)
                            .collect()
                    } else {
                        vec![out_p.to_string()]
                    };
                    fn_summaries.entry(f.to_string()).or_default().push(FlowEdgeExport {
                        param_index: pidx,
                        param_path,
                        ret_path,
                        kind: kind.to_string(),
                    });
                }
            }
        }
    }

    // Collect `dataflow/{Source,Sink,Sanitizer}` rows
    let mut df_sources: Vec<(String, String)> = Vec::new();
    if let Some(tid) = engine.registry.id_of("dataflow/Source") {
        for row in engine.table_rows_decoded(tid) {
            if let Some(sym) = row.first().and_then(|v| v.as_str_like()) {
                let kind = row.get(2).and_then(|v| v.as_str_like()).unwrap_or("source");
                df_sources.push((sym.to_string(), kind.to_string()));
            }
        }
    }
    let mut df_sinks: Vec<(String, String)> = Vec::new();
    if let Some(tid) = engine.registry.id_of("dataflow/Sink") {
        for row in engine.table_rows_decoded(tid) {
            if let Some(sym) = row.first().and_then(|v| v.as_str_like()) {
                let kind = row.get(2).and_then(|v| v.as_str_like()).unwrap_or("sink");
                df_sinks.push((sym.to_string(), kind.to_string()));
            }
        }
    }
    let mut df_sanitizers: Vec<String> = Vec::new();
    if let Some(tid) = engine.registry.id_of("dataflow/Sanitizer") {
        for row in engine.table_rows_decoded(tid) {
            if let Some(sym) = row.first().and_then(|v| v.as_str_like()) {
                df_sanitizers.push(sym.to_string());
            }
        }
    }

    // Collect `meta/attrs` for source attribute lookup
    let attrs_rows = engine
        .registry
        .id_of("meta/attrs")
        .map(|tid| engine.table_rows_decoded(tid))
        .unwrap_or_default();

    for spec in specs {
        let mut hints = ConfigHints::default();
        if let Some(cfg_term) = &spec.config_arg {
            #[crate::grows_stack]
            fn extract_inline_record_hints(t: &ast::Term, hints: &mut ConfigHints) {
                match t {
                    ast::Term::Ann(inner, _, _) => extract_inline_record_hints(inner, hints),
                    ast::Term::App(h, args, _) => {
                        extract_inline_record_hints(h, hints);
                        for a in args {
                            extract_inline_record_hints(a, hints);
                        }
                    }
                    ast::Term::Record { fields, spread, .. } => {
                        for f in fields {
                            if let ast::RecordFieldInit::Field { path, value: Some(v), .. } = f {
                                if let Some(ast::OpticSeg::Field(fnm)) = path.last() {
                                    match fnm.text.as_str() {
                                        "source" | "sources" | "is-source" => {
                                            collect_term_hints(v, hints, "source");
                                        }
                                        "sink" | "sinks" | "is-sink" => {
                                            collect_term_hints(v, hints, "sink");
                                        }
                                        "sanitizer" | "sanitizers" | "is-sanitizer" => {
                                            collect_term_hints(v, hints, "sanitizer");
                                        }
                                        "barrier" | "barriers" | "barrier_guard" | "is-barrier-guard" => {
                                            collect_term_hints(v, hints, "barrier");
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                        if let Some(sp) = spread {
                            extract_inline_record_hints(sp, hints);
                        }
                    }
                    ast::Term::TableQuery {
                        kind: ast::TableQueryKind::Keyed(fields),
                        ..
                    } => {
                        for f in fields {
                            if let ast::RecordFieldInit::Field { path, value: Some(v), .. } = f {
                                if let Some(ast::OpticSeg::Field(fnm)) = path.last() {
                                    match fnm.text.as_str() {
                                        "source" | "sources" | "is-source" => {
                                            collect_term_hints(v, hints, "source");
                                        }
                                        "sink" | "sinks" | "is-sink" => {
                                            collect_term_hints(v, hints, "sink");
                                        }
                                        "sanitizer" | "sanitizers" | "is-sanitizer" => {
                                            collect_term_hints(v, hints, "sanitizer");
                                        }
                                        "barrier" | "barriers" | "barrier_guard" | "is-barrier-guard" => {
                                            collect_term_hints(v, hints, "barrier");
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            extract_inline_record_hints(cfg_term, &mut hints);
            if let Some(cfg_name) = term_symbol_name(cfg_term) {
                let lookup_key = if named_instance_methods.contains_key(&cfg_name) {
                    Some(cfg_name.clone())
                } else {
                    named_instance_methods
                        .keys()
                        .find(|k| sym_matches(&meta_symbol(k), &cfg_name))
                        .cloned()
                };
                if let Some(k) = lookup_key {
                    if let Some(methods) = named_instance_methods.get(&k) {
                        if let Some((_ps, body)) = methods.get("is-source") {
                            collect_term_hints(body, &mut hints, "source");
                        }
                        if let Some((_ps, body)) = methods.get("is-sink") {
                            collect_term_hints(body, &mut hints, "sink");
                        }
                        if let Some((_ps, body)) = methods.get("is-sanitizer") {
                            collect_term_hints(body, &mut hints, "sanitizer");
                        }
                        if let Some((_ps, body)) = methods.get("is-barrier-guard") {
                            collect_term_hints(body, &mut hints, "barrier");
                        }
                    }
                }
            }
        }

        // Resolve source symbols from `meta/attrs` + `dataflow/Source`
        let mut source_syms: Vec<(String, Span)> = Vec::new();
        for row in &attrs_rows {
            let target = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
            let aname = row.get(1).and_then(|v| v.as_str_like()).unwrap_or("");
            let sp = match row.get(4) {
                Some(MetaValue::Span(l, c)) => Span::new(*l, *c),
                _ => spec.span,
            };
            if hints.source_attrs.iter().any(|sa| sa == aname) && !target.is_empty() {
                source_syms.push((target.to_string(), sp));
            }
        }
        for sf in &hints.source_fns {
            source_syms.push((sf.clone(), spec.span));
        }
        for (sf, _) in &df_sources {
            source_syms.push((sf.clone(), spec.span));
        }

        let mut sink_syms: Vec<String> = hints.sink_fns.clone();
        for (sk, _) in &df_sinks {
            sink_syms.push(sk.clone());
        }
        let mut sanitizer_syms: Vec<String> = hints.sanitizer_fns.clone();
        sanitizer_syms.extend(df_sanitizers.iter().cloned());

        // Stage 1: Coarse ReachFwd ∩ ReachBwd pruning over call graph
        let expand_sym = |sym: &str| -> Vec<String> {
            all_fns
                .iter()
                .filter(|f| sym_matches(f, sym))
                .cloned()
                .collect()
        };

        let mut reach_fwd: BTreeSet<String> = BTreeSet::new();
        let mut q: VecDeque<String> = VecDeque::new();
        for (src, _) in &source_syms {
            for f in expand_sym(src) {
                if reach_fwd.insert(f.clone()) {
                    q.push_back(f);
                }
            }
        }
        while let Some(cur) = q.pop_front() {
            if let Some(cs) = callers_of.get(&cur) {
                for caller in cs {
                    if reach_fwd.insert(caller.clone()) {
                        q.push_back(caller.clone());
                    }
                }
            }
            if let Some(ds) = callees_of.get(&cur) {
                for callee in ds {
                    if reach_fwd.insert(callee.clone()) {
                        q.push_back(callee.clone());
                    }
                }
            }
        }

        let mut reach_bwd: BTreeSet<String> = BTreeSet::new();
        for sk in &sink_syms {
            for f in expand_sym(sk) {
                if reach_bwd.insert(f.clone()) {
                    q.push_back(f);
                }
            }
        }
        while let Some(cur) = q.pop_front() {
            if let Some(cs) = callers_of.get(&cur) {
                for caller in cs {
                    if reach_bwd.insert(caller.clone()) {
                        q.push_back(caller.clone());
                    }
                }
            }
        }

        let surviving_fns: BTreeSet<String> = if reach_fwd.is_empty() || reach_bwd.is_empty() {
            BTreeSet::new()
        } else {
            reach_fwd.intersection(&reach_bwd).cloned().collect()
        };

        if surviving_fns.is_empty() {
            continue;
        }

        // Lazy Step 3 Core extraction ONLY for `surviving_fns`!
        let core_table_names = [
            "meta/core-exprs",
            "meta/core-call-args",
            "meta/core-params",
            "meta/core-returns",
            "meta/core-ssa",
            "meta/core-ssa-phi",
            "meta/core-stores",
            "meta/core-reads",
            "meta/core-cfg",
            "meta/core-dominates",
            "meta/core-guards",
        ];
        let core_tids: Vec<TableId> = core_table_names
            .iter()
            .filter_map(|n| engine.registry.id_of(n))
            .collect();
        for fn_sym in &surviving_fns {
            for &ctid in &core_tids {
                engine.ensure_core_table_for_fn(fn_sym, ctid);
            }
        }

        let ns = &spec.alias;
        let reach_tid = engine.registry.id_of(&format!("{ns}/ReachFwd"));
        let has_flow_tid = engine.registry.id_of(&format!("{ns}/HasFlow"));
        let source_tid = engine.registry.id_of(&format!("{ns}/Source"));
        let sink_tid = engine.registry.id_of(&format!("{ns}/Sink"));
        let barrier_tid = engine.registry.id_of(&format!("{ns}/Barrier"));
        let summary_tid = engine.registry.id_of(&format!("{ns}/Summary"));

        let rule_id_ifds_seed = 900_000u32;
        let rule_id_ifds_prop = 900_001u32;
        let rule_id_ifds_sink = 900_002u32;
        engine
            .provenance
            .register_rule(rule_id_ifds_seed, format!("{ns}/ifds-seed"), 0);
        engine
            .provenance
            .register_rule(rule_id_ifds_prop, format!("{ns}/ifds-flow"), 0);
        engine
            .provenance
            .register_rule(rule_id_ifds_sink, format!("{ns}/ifds-sink"), 0);

        // Snapshot Core tables for surviving functions
        let core_exprs = engine
            .registry
            .id_of("meta/core-exprs")
            .map(|t| engine.table_rows_decoded(t))
            .unwrap_or_default();
        let core_call_args = engine
            .registry
            .id_of("meta/core-call-args")
            .map(|t| engine.table_rows_decoded(t))
            .unwrap_or_default();
        let core_ssa = engine
            .registry
            .id_of("meta/core-ssa")
            .map(|t| engine.table_rows_decoded(t))
            .unwrap_or_default();
        let core_ssa_phi = engine
            .registry
            .id_of("meta/core-ssa-phi")
            .map(|t| engine.table_rows_decoded(t))
            .unwrap_or_default();
        let core_stores = engine
            .registry
            .id_of("meta/core-stores")
            .map(|t| engine.table_rows_decoded(t))
            .unwrap_or_default();
        let core_reads = engine
            .registry
            .id_of("meta/core-reads")
            .map(|t| engine.table_rows_decoded(t))
            .unwrap_or_default();
        let core_returns = engine
            .registry
            .id_of("meta/core-returns")
            .map(|t| engine.table_rows_decoded(t))
            .unwrap_or_default();
        let core_guards = engine
            .registry
            .id_of("meta/core-guards")
            .map(|t| engine.table_rows_decoded(t))
            .unwrap_or_default();

        // Index Core facts per surviving fn
        // (fn, expr_id) -> (block, kind, type_id/callee, span)
        let mut expr_info: HashMap<(String, u32), (u32, String, String, Span)> = HashMap::new();
        // (fn, expr_id) -> (def_var, block, span)
        let mut expr_to_def_var: HashMap<(String, u32), (u32, u32, Span)> = HashMap::new();
        // (fn, var_id) -> (def_expr, block, span)
        let mut var_to_def: HashMap<(String, u32), (u32, u32, Span)> = HashMap::new();
        for row in &core_exprs {
            let f = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
            if !surviving_fns.contains(f) {
                continue;
            }
            let eid = row.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
            let blk = row.get(3).and_then(|v| v.as_u32()).unwrap_or(0);
            let kind = row.get(4).and_then(|v| v.as_str_like()).unwrap_or("").to_string();
            let tid_s = row.get(5).and_then(|v| v.as_str_like()).unwrap_or("").to_string();
            let sp = match row.get(7) {
                Some(MetaValue::Span(l, c)) => Span::new(*l, *c),
                _ => spec.span,
            };
            expr_info.insert((f.to_string(), eid), (blk, kind, tid_s, sp));
        }
        for row in &core_ssa {
            let f = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
            if !surviving_fns.contains(f) {
                continue;
            }
            let var_id = row.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
            let def_expr = row.get(3).and_then(|v| v.as_u32()).unwrap_or(0);
            let def_blk = row.get(4).and_then(|v| v.as_u32()).unwrap_or(0);
            let sp = match row.get(6) {
                Some(MetaValue::Span(l, c)) => Span::new(*l, *c),
                _ => spec.span,
            };
            expr_to_def_var.insert((f.to_string(), def_expr), (var_id, def_blk, sp));
            var_to_def.insert((f.to_string(), var_id), (def_expr, def_blk, sp));
        }

        // Collect sanitized call expressions
        let mut sanitized_exprs: HashSet<(String, u32)> = HashSet::new();
        for row in &core_call_args {
            let f = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
            if !surviving_fns.contains(f) {
                continue;
            }
            let call_eid = row.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
            let callee = match row.get(3) {
                Some(MetaValue::Option(Some(inner))) => inner.as_str_like().unwrap_or(""),
                other => other.and_then(|v| v.as_str_like()).unwrap_or(""),
            };
            if sanitizer_syms.iter().any(|sz| sym_matches(callee, sz)) {
                sanitized_exprs.insert((f.to_string(), call_eid));
                if let Some(sz_tid) = engine.registry.id_of(&format!("{ns}/Sanitizer")) {
                    let sp = match row.get(7) {
                        Some(MetaValue::Span(l, c)) => Span::new(*l, *c),
                        _ => spec.span,
                    };
                    engine.insert_fact(
                        sz_tid,
                        &[
                            MetaValue::Symbol(f.to_string()),
                            MetaValue::CoreExprId(call_eid),
                            MetaValue::Span(sp.line(), sp.col()),
                        ],
                    );
                }
            }
        }

        // Collect BarrierGuards `(fn, guarded_block, tested_var_opt, span)`
        let mut barriers_by_fn: HashMap<String, Vec<(u32, Option<u32>, Span)>> = HashMap::new();
        for row in &core_guards {
            let f = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
            if !surviving_fns.contains(f) {
                continue;
            }
            let cond_eid = row.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
            let guarded_blk = row.get(3).and_then(|v| v.as_u32()).unwrap_or(0);
            let sense_ctor = match row.get(4) {
                Some(MetaValue::Adt { ctor, .. }) => ctor.as_str(),
                other => other.and_then(|v| v.as_str_like()).unwrap_or(""),
            };
            let tested_var = match row.get(5) {
                Some(MetaValue::Option(Some(inner))) => inner.as_u32(),
                _ => None,
            };
            let sp = match row.get(6) {
                Some(MetaValue::Span(l, c)) => Span::new(*l, *c),
                _ => spec.span,
            };
            let sense_ok = hints
                .barrier_sense
                .as_deref()
                .map(|s| s == sense_ctor)
                .unwrap_or(sense_ctor == "TrueBranch");
            let call_ok = if hints.barrier_guard_fns.is_empty() {
                false
            } else {
                expr_info
                    .get(&(f.to_string(), cond_eid))
                    .is_some_and(|(_, kind, tid_s, _)| {
                        kind == "Call"
                            && hints
                                .barrier_guard_fns
                                .iter()
                                .any(|bg| sym_matches(tid_s, bg))
                    })
            };
            if sense_ok && call_ok {
                barriers_by_fn
                    .entry(f.to_string())
                    .or_default()
                    .push((guarded_blk, tested_var, sp));
                if let Some(btid) = barrier_tid {
                    engine.insert_fact(
                        btid,
                        &[
                            MetaValue::Symbol(f.to_string()),
                            MetaValue::CoreBlockId(guarded_blk),
                            MetaValue::Option(tested_var.map(|v| Box::new(MetaValue::CoreVarId(v)))),
                            MetaValue::Span(sp.line(), sp.col()),
                        ],
                    );
                }
            }
        }

        // Compute intra-procedural flow summaries for surviving functions missing an explicit summary
        for f in &surviving_fns {
            if !fn_summaries.contains_key(f) {
                // Check if any param flows to return via `meta/core-returns` + `meta/core-reads`/`stores`
                let mut ret_vars: Vec<u32> = Vec::new();
                for row in &core_returns {
                    let rf = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
                    if rf == f {
                        let reid = row.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
                        if let Some((_, _, _, _)) = expr_info.get(&(f.clone(), reid)) {
                            // If return expr is a Var, track its `CoreVarId` from `meta/core-exprs` lit_val
                            for erow in &core_exprs {
                                if erow.first().and_then(|v| v.as_str_like()) == Some(f.as_str())
                                    && erow.get(1).and_then(|v| v.as_u32()) == Some(reid)
                                {
                                    if let Some(MetaValue::Option(Some(lv))) = erow.get(6) {
                                        if let Some(v) = lv.as_u32() {
                                            ret_vars.push(v);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(p_tid) = engine.registry.id_of("meta/core-params") {
                    for prow in engine.table_rows_decoded(p_tid) {
                        if prow.first().and_then(|v| v.as_str_like()) == Some(f.as_str()) {
                            let pidx = prow.get(1).and_then(|v| v.as_u32()).unwrap_or(0) as u16;
                            let pvar = prow.get(2).and_then(|v| v.as_u32()).unwrap_or(0);
                            if ret_vars.contains(&pvar) {
                                let edge = FlowEdgeExport {
                                    param_index: pidx,
                                    param_path: Vec::new(),
                                    ret_path: Vec::new(),
                                    kind: "Direct".to_string(),
                                };
                                fn_summaries.entry(f.clone()).or_default().push(edge);
                                if let Some(st) = summary_tid {
                                    engine.insert_fact(
                                        st,
                                        &[
                                            MetaValue::Symbol(f.clone()),
                                            MetaValue::String(format!("Param{pidx}")),
                                            MetaValue::String("Return".to_string()),
                                            MetaValue::String("Direct".to_string()),
                                        ],
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        // Seed taint facts: `(fn, var_id, AccessPath)` -> `(source_fn, source_span, FactRef)`
        #[derive(Clone, Debug)]
        struct TaintOrigin {
            source_fn: String,
            source_span: Span,
            fact_ref: Option<FactRef>,
        }
        let mut tainted: HashMap<(String, u32, AccessPath), TaintOrigin> = HashMap::new();
        let mut work: VecDeque<(String, u32, AccessPath)> = VecDeque::new();

        // Seed 1: Call results of source functions (`Node.ReturnOf a.target`)
        for row in &core_call_args {
            let caller = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
            if !surviving_fns.contains(caller) {
                continue;
            }
            let call_eid = row.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
            let callee = match row.get(3) {
                Some(MetaValue::Option(Some(inner))) => inner.as_str_like().unwrap_or(""),
                other => other.and_then(|v| v.as_str_like()).unwrap_or(""),
            };
            if let Some((_, src_sp)) = source_syms.iter().find(|(s, _)| sym_matches(callee, s)) {
                if let Some((dst_var, _, sp)) = expr_to_def_var.get(&(caller.to_string(), call_eid)) {
                    let exact_src_sp = if sp.line() > 0 { *sp } else { *src_sp };
                    let key = (caller.to_string(), *dst_var, AccessPath::default());
                    if !tainted.contains_key(&key) {
                        if let Some(st) = source_tid {
                            engine.insert_fact(
                                st,
                                &[
                                    MetaValue::Symbol(callee.to_string()),
                                    MetaValue::String(format!("ReturnOf({callee})")),
                                    MetaValue::CoreVarId(*dst_var),
                                    MetaValue::Span(exact_src_sp.line(), exact_src_sp.col()),
                                ],
                            );
                        }
                        let mut fref = None;
                        if let Some(rt) = reach_tid {
                            let rid = engine.insert_fact(
                                rt,
                                &[
                                    MetaValue::Symbol(caller.to_string()),
                                    MetaValue::CoreVarId(*dst_var),
                                    MetaValue::String(String::new()),
                                    MetaValue::Symbol(callee.to_string()),
                                    MetaValue::Span(exact_src_sp.line(), exact_src_sp.col()),
                                    MetaValue::Span(exact_src_sp.line(), exact_src_sp.col()),
                                ],
                            );
                            engine
                                .provenance
                                .record_row(rt, rid, rule_id_ifds_seed, 0, &[]);
                            fref = Some(FactRef {
                                table: rt,
                                row_id: rid,
                                span: exact_src_sp,
                            });
                        }
                        tainted.insert(
                            key.clone(),
                            TaintOrigin {
                                source_fn: callee.to_string(),
                                source_span: exact_src_sp,
                                fact_ref: fref,
                            },
                        );
                        work.push_back(key);
                    }
                }
            }
        }
        // Seed 2: Direct return inside a source function (`Node.ReturnOf`) when `caller` itself is a source
        for row in &core_returns {
            let f = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
            if !surviving_fns.contains(f) {
                continue;
            }
            if let Some((_, src_sp)) = source_syms.iter().find(|(s, _)| sym_matches(f, s)) {
                let reid = row.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
                let sp = match row.get(3) {
                    Some(MetaValue::Span(l, c)) => Span::new(*l, *c),
                    _ => *src_sp,
                };
                if let Some((rv, _, _)) = expr_to_def_var.get(&(f.to_string(), reid)) {
                    let key = (f.to_string(), *rv, AccessPath::default());
                    if !tainted.contains_key(&key) {
                        tainted.insert(
                            key.clone(),
                            TaintOrigin {
                                source_fn: f.to_string(),
                                source_span: sp,
                                fact_ref: None,
                            },
                        );
                        work.push_back(key);
                    }
                }
            }
        }

        // Pre-index `expr_id -> var_id` for `Var` expressions in `meta/core-exprs`
        let mut expr_var_ref: HashMap<(String, u32), u32> = HashMap::new();
        for row in &core_exprs {
            let f = row.first().and_then(|v| v.as_str_like()).unwrap_or("");
            if !surviving_fns.contains(f) {
                continue;
            }
            let eid = row.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
            let kind = row.get(4).and_then(|v| v.as_str_like()).unwrap_or("");
            if kind == "Var" {
                if let Some(MetaValue::Option(Some(lv))) = row.get(6) {
                    if let Some(vid) = lv.as_u32() {
                        expr_var_ref.insert((f.to_string(), eid), vid);
                    }
                }
            }
        }

        // Helper: check if `(fn, var_id, use_block)` is blocked by a dominating `BarrierGuard`
        let is_guarded_by_barrier =
            |engine_ref: &mut MetaEngine<'_>, fn_sym: &str, var_id: u32, use_blk: u32| -> bool {
                let Some(bs) = barriers_by_fn.get(fn_sym) else {
                    return false;
                };
                for &(guarded_blk, tested_var_opt, _) in bs {
                    if let Some(tv) = tested_var_opt {
                        if tv != var_id {
                            continue;
                        }
                    }
                    if engine_ref.check_dominates(fn_sym, guarded_blk, use_blk, false) {
                        return true;
                    }
                }
                false
            };

        // Propagate IFDS fixed point
        let mut iters = 0usize;
        while let Some((cur_fn, cur_var, cur_path)) = work.pop_front() {
            iters += 1;
            if iters > 10_000 {
                break;
            }
            let Some(origin) = tainted.get(&(cur_fn.clone(), cur_var, cur_path.clone())).cloned() else {
                continue;
            };
            let mut pending_pushes: Vec<(String, u32, AccessPath, Span)> = Vec::new();

            // 1. Intraprocedural stores (`meta/core-stores`: src_expr -> dst_var with content)
            for srow in &core_stores {
                if srow.first().and_then(|v| v.as_str_like()) != Some(cur_fn.as_str()) {
                    continue;
                }
                let src_eid = srow.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
                if sanitized_exprs.contains(&(cur_fn.clone(), src_eid)) {
                    continue;
                }
                let src_matches = expr_var_ref.get(&(cur_fn.clone(), src_eid)) == Some(&cur_var)
                    || expr_to_def_var
                        .get(&(cur_fn.clone(), src_eid))
                        .is_some_and(|(v, _, _)| *v == cur_var);
                if !src_matches {
                    continue;
                }
                let dst_var = srow.get(2).and_then(|v| v.as_u32()).unwrap_or(0);
                let sp = match srow.get(4) {
                    Some(MetaValue::Span(l, c)) => Span::new(*l, *c),
                    _ => spec.span,
                };
                if let Some((is_id, seg)) = srow.get(3).and_then(flow_content_to_seg) {
                    let next_path = if is_id {
                        cur_path.clone()
                    } else {
                        cur_path.push_bounded(seg, DEFAULT_ACCESS_PATH_K)
                    };
                    pending_pushes.push((cur_fn.clone(), dst_var, next_path, sp));
                }
            }

            // 2. Intraprocedural field-sensitive reads (`meta/core-reads`: src_var -> dst_var with content)
            for rrow in &core_reads {
                if rrow.first().and_then(|v| v.as_str_like()) != Some(cur_fn.as_str()) {
                    continue;
                }
                let src_var = rrow.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
                if src_var != cur_var {
                    continue;
                }
                let dst_var = rrow.get(2).and_then(|v| v.as_u32()).unwrap_or(0);
                let sp = match rrow.get(4) {
                    Some(MetaValue::Span(l, c)) => Span::new(*l, *c),
                    _ => spec.span,
                };
                let dst_blk = var_to_def
                    .get(&(cur_fn.clone(), dst_var))
                    .map(|(_, b, _)| *b)
                    .unwrap_or(0);
                if is_guarded_by_barrier(engine, &cur_fn, cur_var, dst_blk) {
                    continue;
                }
                if let Some((is_id, seg)) = rrow.get(3).and_then(flow_content_to_seg) {
                    if is_id {
                        pending_pushes.push((cur_fn.clone(), dst_var, cur_path.clone(), sp));
                    } else if cur_path.0.is_empty() {
                        pending_pushes.push((cur_fn.clone(), dst_var, AccessPath::default(), sp));
                    } else if cur_path.0.first() == Some(&seg) {
                        // Field-sensitive match! Pop leading segment; sibling fields do NOT match.
                        let rest = AccessPath(cur_path.0[1..].to_vec());
                        pending_pushes.push((cur_fn.clone(), dst_var, rest, sp));
                    }
                }
            }

            // 3. SSA Phi edges (`meta/core-ssa-phi`)
            for prow in &core_ssa_phi {
                if prow.first().and_then(|v| v.as_str_like()) != Some(cur_fn.as_str()) {
                    continue;
                }
                let inc_var = prow.get(3).and_then(|v| v.as_u32()).unwrap_or(0);
                if inc_var == cur_var {
                    let phi_var = prow.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
                    pending_pushes.push((cur_fn.clone(), phi_var, cur_path.clone(), spec.span));
                }
            }

            // 4. Interprocedural IFDS calls (`meta/core-call-args` + `FlowSummary`)
            for crow in &core_call_args {
                if crow.first().and_then(|v| v.as_str_like()) != Some(cur_fn.as_str()) {
                    continue;
                }
                let call_eid = crow.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
                if sanitized_exprs.contains(&(cur_fn.clone(), call_eid)) {
                    continue;
                }
                let arg_eid = crow.get(5).and_then(|v| v.as_u32()).unwrap_or(0);
                let arg_matches = expr_var_ref.get(&(cur_fn.clone(), arg_eid)) == Some(&cur_var)
                    || expr_to_def_var
                        .get(&(cur_fn.clone(), arg_eid))
                        .is_some_and(|(v, _, _)| *v == cur_var);
                if !arg_matches {
                    continue;
                }
                let callee = match crow.get(3) {
                    Some(MetaValue::Option(Some(inner))) => inner.as_str_like().unwrap_or(""),
                    other => other.and_then(|v| v.as_str_like()).unwrap_or(""),
                };
                let arg_idx = crow.get(4).and_then(|v| v.as_u32()).unwrap_or(0) as u16;
                let sp = match crow.get(7) {
                    Some(MetaValue::Span(l, c)) => Span::new(*l, *c),
                    _ => spec.span,
                };
                let call_blk = expr_info
                    .get(&(cur_fn.clone(), call_eid))
                    .map(|(b, _, _, _)| *b)
                    .unwrap_or(0);
                if is_guarded_by_barrier(engine, &cur_fn, cur_var, call_blk) {
                    continue;
                }

                // 4a. Big-step FlowSummary at call site (context-sensitive & field-preserving!)
                let matched_summaries: Vec<FlowEdgeExport> = fn_summaries
                    .iter()
                    .filter(|(k, _)| sym_matches(k, callee))
                    .flat_map(|(_, edges)| edges.iter().cloned())
                    .filter(|e| e.param_index == arg_idx)
                    .collect();
                if !matched_summaries.is_empty() {
                    if let Some((dst_var, _, _)) = expr_to_def_var.get(&(cur_fn.clone(), call_eid)) {
                        for edge in matched_summaries {
                            let param_ap = AccessPath::from_export_strs(&edge.param_path);
                            let rest: &[AccessSeg] = if cur_path.0.is_empty() {
                                &[]
                            } else if cur_path.0.starts_with(&param_ap.0) {
                                &cur_path.0[param_ap.0.len()..]
                            } else {
                                continue;
                            };
                            let mut segs = AccessPath::from_export_strs(&edge.ret_path).0;
                            segs.extend(rest.iter().cloned());
                            segs.truncate(DEFAULT_ACCESS_PATH_K);
                            pending_pushes.push((cur_fn.clone(), *dst_var, AccessPath(segs), sp));
                        }
                    }
                }

                // 4b. Propagate into callee's parameter if `callee` is a surviving fn
                if let Some(target_fn) = surviving_fns.iter().find(|sf| sym_matches(sf, callee)) {
                    if let Some(p_tid) = engine.registry.id_of("meta/core-params") {
                        for prow in engine.table_rows_decoded(p_tid) {
                            if prow.first().and_then(|v| v.as_str_like()) == Some(target_fn.as_str())
                                && prow.get(1).and_then(|v| v.as_u32()) == Some(arg_idx as u32)
                            {
                                let pvar = prow.get(2).and_then(|v| v.as_u32()).unwrap_or(0);
                                pending_pushes.push((target_fn.clone(), pvar, cur_path.clone(), sp));
                            }
                        }
                    }
                }
            }

            // 4c. Propagate callee return taint back to callers (`meta/core-returns` -> `meta/core-call-args`)
            let returns_cur = core_returns.iter().any(|rrow| {
                if rrow.first().and_then(|v| v.as_str_like()) != Some(cur_fn.as_str()) {
                    return false;
                }
                let reid = rrow.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
                expr_var_ref.get(&(cur_fn.clone(), reid)) == Some(&cur_var)
                    || expr_to_def_var
                        .get(&(cur_fn.clone(), reid))
                        .is_some_and(|(v, _, _)| *v == cur_var)
            });
            if returns_cur {
                for crow in &core_call_args {
                    let caller = crow.first().and_then(|v| v.as_str_like()).unwrap_or("");
                    if !surviving_fns.contains(caller) {
                        continue;
                    }
                    let call_eid = crow.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
                    let callee = match crow.get(3) {
                        Some(MetaValue::Option(Some(inner))) => inner.as_str_like().unwrap_or(""),
                        other => other.and_then(|v| v.as_str_like()).unwrap_or(""),
                    };
                    if sym_matches(callee, &cur_fn) {
                        if let Some((dst_var, _, call_sp)) = expr_to_def_var.get(&(caller.to_string(), call_eid)) {
                            let sp = match crow.get(7) {
                                Some(MetaValue::Span(l, c)) if *l > 0 => Span::new(*l, *c),
                                _ => *call_sp,
                            };
                            pending_pushes.push((caller.to_string(), *dst_var, cur_path.clone(), sp));
                        }
                    }
                }
            }

            for (next_fn, next_var, next_path, hop_span) in pending_pushes {
                let key = (next_fn.clone(), next_var, next_path.clone());
                if tainted.contains_key(&key) {
                    continue;
                }
                let mut next_fref = origin.fact_ref;
                if let Some(rt) = reach_tid {
                    let rid = engine.insert_fact(
                        rt,
                        &[
                            MetaValue::Symbol(next_fn),
                            MetaValue::CoreVarId(next_var),
                            MetaValue::String(next_path.format_compact()),
                            MetaValue::Symbol(origin.source_fn.clone()),
                            MetaValue::Span(origin.source_span.line(), origin.source_span.col()),
                            MetaValue::Span(hop_span.line(), hop_span.col()),
                        ],
                    );
                    let deps: Vec<FactRef> = origin.fact_ref.into_iter().collect();
                    engine
                        .provenance
                        .record_row(rt, rid, rule_id_ifds_prop, 1, &deps);
                    next_fref = Some(FactRef {
                        table: rt,
                        row_id: rid,
                        span: hop_span,
                    });
                }
                tainted.insert(
                    key.clone(),
                    TaintOrigin {
                        source_fn: origin.source_fn.clone(),
                        source_span: origin.source_span,
                        fact_ref: next_fref,
                    },
                );
                work.push_back(key);
            }
        }

        // Check sinks against converged tainted facts (filtering dominating `BarrierGuard`s)
        for crow in &core_call_args {
            let sink_fn = crow.first().and_then(|v| v.as_str_like()).unwrap_or("");
            if !surviving_fns.contains(sink_fn) {
                continue;
            }
            let call_eid = crow.get(1).and_then(|v| v.as_u32()).unwrap_or(0);
            let callee = match crow.get(3) {
                Some(MetaValue::Option(Some(inner))) => inner.as_str_like().unwrap_or(""),
                other => other.and_then(|v| v.as_str_like()).unwrap_or(""),
            };
            let arg_idx = crow.get(4).and_then(|v| v.as_u32()).unwrap_or(0);
            let arg_eid = crow.get(5).and_then(|v| v.as_u32()).unwrap_or(0);
            let sink_sp = match crow.get(7) {
                Some(MetaValue::Span(l, c)) => Span::new(*l, *c),
                _ => spec.span,
            };

            let matches_sink_callee = sink_syms.iter().any(|sk| sym_matches(callee, sk));
            let matches_arg = hints.sink_arg_index.is_none_or(|idx| idx == arg_idx);
            if !matches_sink_callee || !matches_arg {
                continue;
            }
            if sanitized_exprs.contains(&(sink_fn.to_string(), arg_eid)) {
                continue;
            }

            let arg_var_opt = expr_var_ref
                .get(&(sink_fn.to_string(), arg_eid))
                .copied()
                .or_else(|| {
                    expr_to_def_var
                        .get(&(sink_fn.to_string(), arg_eid))
                        .map(|(v, _, _)| *v)
                });
            let Some(arg_var) = arg_var_opt else {
                continue;
            };
            let sink_blk = expr_info
                .get(&(sink_fn.to_string(), call_eid))
                .map(|(b, _, _, _)| *b)
                .unwrap_or(0);

            if is_guarded_by_barrier(engine, sink_fn, arg_var, sink_blk) {
                continue;
            }

            if let Some(sk_tid) = sink_tid {
                engine.insert_fact(
                    sk_tid,
                    &[
                        MetaValue::Symbol(sink_fn.to_string()),
                        MetaValue::String(format!("Expr({arg_eid})")),
                        MetaValue::CoreVarId(arg_var),
                        MetaValue::CoreBlockId(sink_blk),
                        MetaValue::CoreExprId(arg_eid),
                        MetaValue::Span(sink_sp.line(), sink_sp.col()),
                    ],
                );
            }

            let matching_origins: Vec<(AccessPath, TaintOrigin)> = tainted
                .iter()
                .filter(|((f, v, _), _)| f == sink_fn && *v == arg_var)
                .map(|((_, _, ap), org)| (ap.clone(), org.clone()))
                .collect();

            for (ap, org) in matching_origins {
                if let Some(hf_tid) = has_flow_tid {
                    let path_kind = if ap.0.is_empty() {
                        format!("ifds:{callee}")
                    } else {
                        format!("ifds:{callee}{}", ap.format_compact())
                    };
                    let rid = engine.insert_fact(
                        hf_tid,
                        &[
                            MetaValue::Symbol(org.source_fn.clone()),
                            MetaValue::Span(org.source_span.line(), org.source_span.col()),
                            MetaValue::Symbol(sink_fn.to_string()),
                            MetaValue::Span(sink_sp.line(), sink_sp.col()),
                            MetaValue::CoreExprId(arg_eid),
                            MetaValue::String(path_kind),
                        ],
                    );
                    let deps: Vec<FactRef> = org.fact_ref.into_iter().collect();
                    engine
                        .provenance
                        .record_row(hf_tid, rid, rule_id_ifds_sink, 2, &deps);
                }
            }
        }
    }
}
