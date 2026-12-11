// Typed `meta rule` / `meta lint` bodies (relational metaprogramming
// specification section 2.3).
//
// A rule body is ordinary typed Cinch. The planner (`meta_plan.rs`) lowers
// it to the relational skeleton and, in the same pass, to a typed
// translation spelled with the relational primitives below; the checker
// checks that translation as a hidden definition of the rule's module, so
// a mistyped rule is an ordinary type error at its source span, reported
// before any rule runs. Every non-relational subterm of the body is a
// closure site, `__meta-site 'tag (\binders -> subterm)`: checking the
// hidden definition compiles each site into a hoisted lambda, which the
// engine calls through the compile-time interpreter once per row.
//
// The relational primitives and the context functions (`decl/here`,
// `diag/*`, `hide/symbol`, the name and string helpers) are builtins of the
// compile-time interpreter with their specification types. A context
// function runs its existing implementation
// (`meta_driver::eval_meta_dsl_builtin`, `meta_eval::eval_builtin_meta_fn`)
// with its arguments and result crossing at those types.

/// The unit prefix of the relational builtins: a `Foreign` unit the
/// compile-time interpreter applies itself and runtime code never names.
const META_UNIT_PREFIX: &str = "<builtin>.Meta.";

/// The parameter count of a relational builtin's unit, `None` for any other
/// unit.
fn meta_builtin_arity(unit: &str) -> Option<usize> {
    let name = unit.strip_prefix(META_UNIT_PREFIX)?;
    meta_builtin_specs().iter().find(|(n, _)| *n == name).map(|(_, arity)| *arity)
}

/// Every relational builtin by its unit name, with its parameter count.
fn meta_builtin_specs() -> &'static [(&'static str, usize)] {
    use crate::meta_plan::*;
    &[
        (PRIM_TABLE, 0),
        (PRIM_LATTICE, 0),
        (PRIM_SCAN, 1),
        (PRIM_PROBE, 2),
        (PRIM_EACH, 1),
        (PRIM_EMPTY, 0),
        (PRIM_BIND, 2),
        (PRIM_THEN, 2),
        (PRIM_PURE, 1),
        (PRIM_GUARD, 1),
        (PRIM_EQ, 2),
        (PRIM_NE, 2),
        (PRIM_INSERT, 2),
        (PRIM_JOIN_CELL, 3),
        (PRIM_REACH, 1),
        (PRIM_SEED, 2),
        (PRIM_ANY, 1),
        (PRIM_NONE, 1),
        (PRIM_COUNT, 1),
        (PRIM_GROUP_BY, 2),
        (PRIM_SORT_BY, 2),
        (PRIM_TO_LIST, 1),
        (PRIM_WITNESS, 2),
        (PRIM_DERIVED, 2),
        (PRIM_LINT, 3),
        (PRIM_LINT_HERE, 2),
        (PRIM_RULE, 1),
        (PRIM_SITE, 2),
        // The aggregates under their source spellings, for a `meta fn`
        // body: a query function runs inlined into the rule that calls it.
        ("any?", 1),
        ("none?", 1),
        ("count", 1),
        // Scopes, the argument a query function's scope parameter takes.
        ("local", 0),
        ("package", 0),
        ("world", 0),
        // Context functions.
        ("decl/here", 1),
        ("decl/in", 3),
        ("hide/symbol", 3),
        ("diag/error", 3),
        ("diag/warning", 3),
        ("diag/warn", 3),
        ("diag/hint", 3),
        ("diag/info", 3),
        ("diag/note", 3),
        ("diag/path", 2),
        ("diag/fix", 4),
        ("diag/for-symbol", 2),
        ("lint/allow", 3),
        ("lint/deny", 2),
        ("kebab-case", 1),
        ("pascal-case", 1),
        ("snake-to-kebab", 1),
        ("snake-to-pascal", 1),
        ("str-lower", 1),
        ("str-upper", 1),
        ("str-starts-with", 2),
        ("str-ends-with", 2),
        ("str-contains", 2),
        ("str-replace", 3),
        ("to-str", 1),
        ("show", 1),
        ("not", 1),
        ("meta-hash", 1),
    ]
}

/// The context functions whose implementation reads the diagnostic first,
/// while their Cinch type takes it last (so `d |> diag/note s m` reads in
/// order).
const META_DIAG_MODIFIERS: [&str; 4] = ["diag/note", "diag/path", "diag/fix", "diag/for-symbol"];

/// What the planner asks the checker while lowering a rule: the row types
/// the checker installed, and the query functions it resolves.
struct MetaRuleTyping<'c> {
    rows: &'c HashMap<crate::meta_tables::TableId, crate::meta_plan::RowTyping>,
    checker: &'c Checker,
}

impl crate::meta_plan::RuleTyping for MetaRuleTyping<'_> {
    fn row_typing(&self, table: crate::meta_tables::TableId) -> Option<crate::meta_plan::RowTyping> {
        self.rows.get(&table).cloned()
    }

    fn query_fn(&self, module: &str, name: &str) -> Option<crate::meta_plan::QueryFn> {
        self.checker.meta_query_fn(module, name)
    }
}

/// Whether a function body reads a relation: a table query or an
/// aggregate over one.
fn meta_body_reads_relations(body: &ast::Term) -> bool {
    let mut found = false;
    let _ = crate::syntax::walk_term(body, &mut |t| {
        match t {
            ast::Term::TableQuery { .. } => found = true,
            ast::Term::App(head, _, _) => {
                if let ast::Term::Var(vp) = head.as_ref() {
                    if vp.quals.is_empty()
                        && matches!(
                            vp.name.text.as_str(),
                            "any?" | "none?" | "count" | "group-by" | "sort-by" | "to-list"
                        )
                    {
                        found = true;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    });
    found
}

/// The parameter and result types of a function type `a1 -> .. -> an -> r`
/// taken at `n` parameters.
fn meta_fn_parts(ty: &Ty, n: usize) -> (Vec<Ty>, Option<Ty>) {
    let mut params = Vec::with_capacity(n);
    let mut current = ty;
    while params.len() < n {
        match current {
            Ty::Fun(a, _, _, rest) => {
                params.push(a.as_ref().clone());
                current = rest;
            }
            Ty::Pi { dom, cod, .. } => {
                params.push(dom.as_ref().clone());
                current = cod;
            }
            Ty::Qual(_, inner) => current = inner,
            _ => return (params, None),
        }
    }
    (params, Some(current.clone()))
}

/// The Cinch type of a lattice's cells.
#[crate::grows_stack]
fn meta_lattice_value_ty(kind: &crate::meta_tables::LatticeKind) -> Ty {
    use crate::meta_tables::LatticeKind as K;
    let adt = |identity: &str, args: Vec<Ty>| Ty::Adt(identity.to_string().into(), args);
    match kind {
        K::BoolOr | K::BoolAnd => Ty::Bool,
        K::MaxNat | K::MinNat => Ty::Nat,
        K::Set { elem_type, .. } => adt(crate::known::SET, vec![meta_col_ty(elem_type)]),
        K::Map { key_type, val_lattice } => {
            adt(crate::known::MAP, vec![meta_col_ty(key_type), meta_lattice_value_ty(val_lattice)])
        }
        K::Const { val_type, .. } => meta_col_ty(val_type),
        K::Priority { prio_type, val_type } => Ty::Tuple(vec![meta_col_ty(prio_type), meta_col_ty(val_type)]),
        K::Interval => Ty::Tuple(vec![Ty::Int, Ty::Int]),
        K::ProductRecord { .. } | K::Custom { .. } => adt(crate::known::META_DYN, Vec::new()),
    }
}

/// The column type of a lattice's joined value, where one exists.
fn lattice_value_col(kind: &crate::meta_tables::LatticeKind) -> Option<crate::meta_tables::MetaColType> {
    use crate::meta_tables::{LatticeKind as K, MetaColType as C};
    Some(match kind {
        K::BoolOr | K::BoolAnd => C::Bool,
        K::MaxNat | K::MinNat => C::Nat,
        K::Set { elem_type, .. } => C::Set(Box::new(elem_type.clone())),
        K::Const { val_type, .. } => val_type.clone(),
        K::Priority { prio_type, val_type } => C::Tuple(vec![prio_type.clone(), val_type.clone()]),
        K::Interval => C::Tuple(vec![C::Int, C::Int]),
        K::Map { .. } | K::ProductRecord { .. } | K::Custom { .. } => return None,
    })
}

impl Checker {
    /// The builtin types and values of typed rule bodies: `Table row`,
    /// `Lat key value`, the `MetaScope` of a query function's scope
    /// argument, the `WitnessStep` row `shortest-witness` returns and the
    /// `DerivedConstraint` row `derived-constraints` returns, the
    /// relational primitives of the typed translation, and the context
    /// functions with their specification types.
    fn install_meta_rule_api(&mut self) {
        for (n, arity) in [("Table", 1usize), ("Lat", 2), ("MetaScope", 0)] {
            self.types.entry(n.to_string()).or_default().push(TypeKind {
                strict_positive_payload: None,
                data_family: false,
                module: "<builtin>".into(),
                name: n.into(),
                identity: n.into(),
                arity,
                param_kinds: vec![ParamKind::Type; arity],
                ctors: Vec::new(),
                fields: None,
                field_erased: Vec::new(),
                opaque: false,
                refine: None,
            });
        }
        {
            use crate::meta_tables::{ColumnSchema, MetaColType as C};
            let col = |name: &str, col_type: C, index: u16| ColumnSchema {
                name: name.to_string(),
                col_type,
                index,
                indexed: false,
            };
            self.install_builtin_row_type(
                "witness-step",
                &[
                    col("table", C::Nat, 0),
                    col("row", C::Nat, 1),
                    col("rule", C::String, 2),
                    col("span", C::Span, 3),
                    col("message", C::String, 4),
                ],
            );
            self.install_builtin_row_type(
                "derived-constraint",
                &[
                    col("constraint", C::String, 0),
                    col("param", C::Symbol, 1),
                    col("param_index", C::Nat, 2),
                    col("signature", C::Symbol, 3),
                ],
            );
        }
        use crate::meta_plan::*;
        let p = |n: &str| Ty::Param(n.to_string().into());
        let adt = |n: &str, args: Vec<Ty>| Ty::Adt(n.to_string().into(), args);
        let row = |n: &str| Ty::Adt(n.to_string().into(), Vec::new());
        let query = |t: Ty| adt("Query", vec![t]);
        let table = |t: Ty| adt("Table", vec![t]);
        let lat = |k: Ty, v: Ty| adt("Lat", vec![k, v]);
        let list = |t: Ty| adt(crate::known::LIST, vec![t]);
        let string = || adt(crate::known::STRING, Vec::new());
        let rule = || adt("Rule", Vec::new());
        let span = || adt(crate::known::SPAN, Vec::new());
        let module = || adt(crate::known::MODULE_PATH, Vec::new());
        let diag = || row("CompilerDiagnostic");
        let f = Ty::funs;
        let prims: Vec<(&str, &[&str], Ty)> = vec![
            (PRIM_TABLE, &["r"], table(p("r"))),
            (PRIM_LATTICE, &["k", "v"], lat(p("k"), p("v"))),
            (PRIM_SCAN, &["r"], f(&[table(p("r"))], query(p("r")))),
            (PRIM_PROBE, &["k", "v"], f(&[lat(p("k"), p("v")), p("k")], query(p("v")))),
            (PRIM_EACH, &["a"], f(&[list(p("a"))], query(p("a")))),
            (PRIM_EMPTY, &["a"], query(p("a"))),
            (PRIM_BIND, &["a", "m"], f(&[query(p("a")), Ty::fun(p("a"), p("m"))], p("m"))),
            (PRIM_THEN, &["s", "m"], f(&[p("s"), p("m")], p("m"))),
            (PRIM_PURE, &["a"], f(&[p("a")], query(p("a")))),
            (PRIM_GUARD, &[], f(&[Ty::Bool], query(Ty::Unit))),
            (PRIM_EQ, &["a"], f(&[p("a"), p("a")], Ty::Bool)),
            (PRIM_NE, &["a"], f(&[p("a"), p("a")], Ty::Bool)),
            (PRIM_INSERT, &["r"], f(&[table(p("r")), p("r")], rule())),
            (PRIM_JOIN_CELL, &["k", "v"], f(&[lat(p("k"), p("v")), p("k"), p("v")], rule())),
            (PRIM_REACH, &["e", "a"], f(&[query(p("e"))], query(Ty::Tuple(vec![p("a"), p("a")])))),
            (
                PRIM_SEED,
                &["a"],
                f(&[p("a"), query(Ty::Tuple(vec![p("a"), p("a")]))], query(Ty::Tuple(vec![p("a"), p("a")]))),
            ),
            (PRIM_ANY, &["a"], f(&[query(p("a"))], Ty::Bool)),
            (PRIM_NONE, &["a"], f(&[query(p("a"))], Ty::Bool)),
            (PRIM_COUNT, &["a"], f(&[query(p("a"))], Ty::Nat)),
            (
                PRIM_GROUP_BY,
                &["a", "k"],
                f(&[query(p("a")), Ty::fun(p("a"), p("k"))], query(Ty::Tuple(vec![p("k"), list(p("a"))]))),
            ),
            // The query comes before the key function, so the key's row
            // type is known when the key is checked (`(.f)` reads a field).
            (PRIM_SORT_BY, &["a", "k"], f(&[query(p("a")), Ty::fun(p("a"), p("k"))], query(list(p("a"))))),
            (PRIM_TO_LIST, &["a"], f(&[query(p("a"))], query(list(p("a"))))),
            (PRIM_WITNESS, &["r"], f(&[table(p("r")), p("r")], query(list(row("WitnessStep"))))),
            (PRIM_DERIVED, &[], f(&[Ty::Sym, Ty::Sym], list(row("DerivedConstraint")))),
            (PRIM_LINT, &["t"], f(&[p("t"), string(), string()], rule())),
            (PRIM_LINT_HERE, &["t"], f(&[p("t"), string()], rule())),
            (PRIM_RULE, &["m"], f(&[p("m")], Ty::Unit)),
            (PRIM_SITE, &["a"], f(&[Ty::Sym, p("a")], p("a"))),
            ("any?", &["a"], f(&[query(p("a"))], Ty::Bool)),
            ("none?", &["a"], f(&[query(p("a"))], Ty::Bool)),
            ("count", &["a"], f(&[query(p("a"))], Ty::Nat)),
            ("local", &[], row("MetaScope")),
            ("package", &[], row("MetaScope")),
            ("world", &[], row("MetaScope")),
            ("decl/here", &["d", "r"], f(&[p("d")], p("r"))),
            ("decl/in", &["d", "r"], f(&[module(), span(), p("d")], p("r"))),
            ("hide/symbol", &[], f(&[module(), Ty::Sym, string()], row("CompilerHideSymbol"))),
            ("diag/error", &[], f(&[string(), span(), string()], diag())),
            ("diag/warning", &[], f(&[string(), span(), string()], diag())),
            ("diag/warn", &[], f(&[string(), span(), string()], diag())),
            ("diag/hint", &[], f(&[string(), span(), string()], diag())),
            ("diag/info", &[], f(&[string(), span(), string()], diag())),
            ("diag/note", &[], f(&[span(), string(), diag()], diag())),
            ("diag/path", &["s"], f(&[list(p("s")), diag()], diag())),
            ("diag/fix", &[], f(&[span(), string(), string(), diag()], diag())),
            ("diag/for-symbol", &[], f(&[Ty::Sym, diag()], diag())),
            ("lint/allow", &["t"], f(&[p("t"), string(), string()], row("CompilerAllowLint"))),
            ("lint/deny", &["t"], f(&[p("t"), string()], row("CompilerDenyLint"))),
            ("kebab-case", &[], f(&[string()], string())),
            ("pascal-case", &[], f(&[string()], string())),
            ("snake-to-kebab", &[], f(&[string()], string())),
            ("snake-to-pascal", &[], f(&[string()], string())),
            ("str-lower", &[], f(&[string()], string())),
            ("str-upper", &[], f(&[string()], string())),
            ("str-starts-with", &[], f(&[string(), string()], Ty::Bool)),
            ("str-ends-with", &[], f(&[string(), string()], Ty::Bool)),
            ("str-contains", &[], f(&[string(), string()], Ty::Bool)),
            ("str-replace", &[], f(&[string(), string(), string()], string())),
            ("to-str", &["a"], f(&[p("a")], string())),
            ("show", &["a"], f(&[p("a")], string())),
            ("not", &[], f(&[Ty::Bool], Ty::Bool)),
            ("meta-hash", &["a"], f(&[p("a")], Ty::Nat)),
        ];
        for (name, params, ty) in prims {
            let arity = meta_builtin_specs()
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, a)| *a)
                .expect("every relational builtin has a spec");
            let scheme = Scheme {
                params: params.iter().map(|n| (*n).to_string()).collect(),
                ty,
                ..Scheme::mono(Ty::Unit)
            }
            .sync_legacy_quantifiers();
            let info = ValueInfo {
                module: "<builtin>".into(),
                name: name.into(),
                scheme: Arc::new(scheme),
                kind: ValueKind::Foreign { unit: format!("{META_UNIT_PREFIX}{name}"), arity },
            };
            // A qualified context function (`diag/error`) resolves through
            // its qualifier; a bare one is a fallback every scope reaches
            // after its own and imported names.
            match name.split_once('/') {
                Some((qual, member)) => {
                    self.insert_qualified((qual.to_string(), member.to_string()), info);
                }
                None => {
                    self.values.entry(name.to_string()).or_default().push(info.clone());
                    self.insert_qualified(("<builtin>".to_string(), name.to_string()), info);
                }
            }
        }
    }

    /// The scheme of the relational builtin `name`.
    fn meta_builtin_scheme(&self, name: &str) -> Option<Arc<Scheme>> {
        let key = match name.split_once('/') {
            Some((qual, member)) => (qual.to_string(), member.to_string()),
            None => ("<builtin>".to_string(), name.to_string()),
        };
        self.qualified.get(&key).map(|v| v.scheme.clone())
    }

    /// The row type of every table in `registry`, for the typed
    /// translation: a user `meta table`'s own row record, and a built-in
    /// row record (installed here when the table has none yet) for every
    /// other table, including a user table whose name or column vocabulary
    /// left it without a record of its own.
    fn meta_rule_rows(
        &mut self,
        registry: &crate::meta_tables::TableRegistry,
    ) -> HashMap<crate::meta_tables::TableId, crate::meta_plan::RowTyping> {
        let user: HashMap<String, (String, String)> = self
            .meta_state
            .tables
            .iter()
            .filter(|(module, _, name, _, _)| {
                self.meta_state.user_row_types.contains(&(module.clone(), name.text.clone()))
            })
            .map(|(module, _, name, _, _)| {
                let canonical = if name.text.contains('/') {
                    name.text.clone()
                } else {
                    format!("user/{module}/{}", name.text)
                };
                (canonical, (module.clone(), name.text.clone()))
            })
            .collect();
        let mut rows = HashMap::new();
        for schema in registry.all_schemas() {
            let own = user.get(&schema.canonical_name).and_then(|(module, name)| {
                self.types
                    .get(name)
                    .and_then(|ts| ts.iter().find(|t| t.module == *module))
                    .map(|t| (Ty::Adt(t.identity.clone().into(), Vec::new()), None))
            });
            let (ty, ctor) = match own {
                Some(found) => found,
                None => {
                    let name = crate::meta_tables::row_type_name(&schema.canonical_name);
                    // A lattice's `value` column is registered untyped; its
                    // row type takes the lattice's value type where the
                    // kind names one.
                    let mut columns = schema.columns.clone();
                    if let Some(kind) = &schema.lattice {
                        if let (Some(col), Some(vt)) =
                            (columns.iter_mut().find(|c| c.name == "value"), lattice_value_col(&kind.kind))
                        {
                            col.col_type = vt;
                        }
                    }
                    self.install_builtin_row_type(&schema.canonical_name, &columns);
                    let installed = self.types.get(&name).and_then(|ts| {
                        ts.iter()
                            .find(|t| t.module == "<builtin>" && self.meta_state.row_types.contains(&t.identity))
                    });
                    match installed {
                        Some(t) => (Ty::Adt(t.identity.clone().into(), Vec::new()), Some(name)),
                        None => continue,
                    }
                }
            };
            let (key, value) = match (&schema.lattice, schema.columns.split_last()) {
                (Some(spec), Some((last, keys))) if last.name == "value" => {
                    let key_tys: Vec<Ty> = keys.iter().map(|c| meta_col_ty(&c.col_type)).collect();
                    let key = match key_tys.len() {
                        0 => Ty::Unit,
                        1 => key_tys.into_iter().next().unwrap(),
                        _ => Ty::Tuple(key_tys),
                    };
                    (Some(key), Some(meta_lattice_value_ty(&spec.kind)))
                }
                _ => (None, None),
            };
            rows.insert(schema.id, crate::meta_plan::RowTyping { ty, ctor, key, value });
        }
        rows
    }

    /// A query function a rule inlines: `name`, as `module` resolves it,
    /// with one equation over variable patterns, whose result is a `Query`
    /// or whose body reads a relation.
    fn meta_query_fn(&self, module: &str, name: &str) -> Option<crate::meta_plan::QueryFn> {
        let (m, n) = self.resolve_meta_fn_target(module, name)?;
        let eqs: Vec<&Arc<ast::Equation>> = self.top_equations(&m, &n).collect();
        let [eq] = eqs.as_slice() else { return None };
        if eq.guard.is_some() {
            return None;
        }
        let params: Vec<String> = eq
            .pats
            .iter()
            .map(|p| match p {
                ast::Pat::Var(x, _) => Some(x.text.clone()),
                ast::Pat::Wild(_) => Some("_".to_string()),
                _ => None,
            })
            .collect::<Option<_>>()?;
        let scheme = self.top_schemes.get(&(m.clone(), n.clone()))?;
        let (_, result) = meta_fn_parts(&scheme.ty, params.len());
        let query_result = matches!(&result, Some(Ty::Adt(q, _)) if q.as_str() == "Query");
        if !query_result && !meta_body_reads_relations(&eq.body) {
            return None;
        }
        let body = if eq.locals.is_empty() {
            eq.body.clone()
        } else {
            ast::Term::Let(eq.locals.clone(), Box::new(eq.body.clone()), eq.span)
        };
        Some(crate::meta_plan::QueryFn { module: m, params, body, returns_query: query_result })
    }

    /// The type of a closure site's lambda, checked against the types its
    /// parameters, the rule binders of the same names, already have, so
    /// the subterm types in its context: `__meta-site 'tag (\b1 .. bn ->
    /// e)`. When the site's application is checked against a known type
    /// (a row field's column type), the lambda's body is checked against
    /// it, so a form that needs its type from context (a `quote-decls`
    /// block for a `DeclAst` column, a quotation for an `ExprAst`) gets
    /// it. The lambda type is recorded for the site's argument and result
    /// crossings.
    fn infer_meta_site(
        &mut self,
        env: &mut Env,
        f: &ast::Term,
        args: &[ast::Term],
        span: ast::Span,
    ) -> Option<Result<(ECore, Ty)>> {
        let ast::Term::Var(head) = f else { return None };
        if !head.quals.is_empty() || head.name.text != crate::meta_plan::PRIM_SITE || args.len() != 2 {
            return None;
        }
        let ast::Term::Sym(tag, _) = &args[0] else { return None };
        let ast::Term::Lam(pats, _, _) = &args[1] else { return None };
        let mut param_tys = Vec::with_capacity(pats.len());
        for pat in pats {
            let ty = match pat {
                ast::Pat::Var(n, _) => match env.lookup(&n.text) {
                    Some((_, scheme)) => scheme.ty.clone(),
                    None => self.uni.fresh(),
                },
                _ => Ty::Unit,
            };
            param_tys.push(ty);
        }
        // The site is the head of its own application to the binders, and
        // `app_expected` holds that application's expected type while the
        // head is inferred.
        let result = self.app_expected.take().unwrap_or_else(|| self.uni.fresh());
        let want = Ty::funs(&param_tys, result);
        Some((|| {
            let core = self.check(env, &args[1], &want)?;
            self.meta_state.site_types.push((tag.clone(), want.clone()));
            let marker = app_spine(
                ECore::Foreign(format!("{META_UNIT_PREFIX}{}", crate::meta_plan::PRIM_SITE)),
                vec![ECore::ConstSym(tag.clone()), core],
            );
            let _ = span;
            Ok((marker, want))
        })())
    }

    /// Check a rule's typed translation as a hidden definition of its module
    /// and compile its closure sites.
    fn check_meta_rule_body(&mut self, rule: &crate::meta_plan::CompiledRulePlan) -> Result<()> {
        let Some(body) = rule.typed_body.clone() else { return Ok(()) };
        let name = format!("__meta-rule-{}", rule.name);
        let id = fn_id(&rule.module, &name);
        let eq = ast::Equation {
            attrs: Vec::new(),
            name: ast::Name::new(&name, rule.span),
            pats: Vec::new(),
            guard: None,
            body,
            locals: Vec::new(),
            span: rule.span,
        };
        self.set_scope(&rule.module);
        let before = self.fns.len();
        let saved_compile_time = std::mem::replace(&mut self.compile_time, true);
        self.meta_state.site_types.clear();
        let checked = self.check_equations(&name, &id, &Scheme::mono(Ty::Unit), &[&eq], Vec::new());
        self.compile_time = saved_compile_time;
        let fns: Vec<crate::core::FnDef> = self.fns.drain(before..).collect();
        checked?;
        // Each site's hoisted lambda, found where the hidden definition
        // marks it.
        let mut lambdas: HashMap<String, GlobalId> = HashMap::new();
        for f in &fns {
            collect_meta_site_lambdas(&f.body, &mut lambdas);
        }
        let types: HashMap<String, Ty> = std::mem::take(&mut self.meta_state.site_types)
            .into_iter()
            .map(|(tag, ty)| {
                let ty = self.uni.zonk(&ty);
                (tag, ty)
            })
            .collect();
        for f in fns {
            self.meta_state.site_fns.insert(f.id.0.to_string(), f);
        }
        self.meta_state
            .rule_sites
            .insert((rule.module.clone(), rule.name.clone()), (rule.site_base, rule.sites.len() as u32));
        let needed = rule.site_base as usize + rule.sites.len();
        if self.meta_state.sites.len() < needed {
            self.meta_state.sites.resize(needed, None);
        }
        for (k, site) in rule.sites.iter().enumerate() {
            let index = rule.site_base + k as u32;
            let tag = crate::meta_plan::site_tag(index);
            let fn_id = lambdas.get(&tag).cloned().ok_or_else(|| {
                Error::at(site.span, "internal error: a rule site has no compiled closure")
            })?;
            let arity = site.params.len().max(1);
            let (params, result) = match types.get(&tag) {
                Some(ty) => meta_fn_parts(ty, arity),
                None => (Vec::new(), None),
            };
            if let Some(r) = &result {
                if matches!(r, Ty::Fun(..) | Ty::Pi { .. }) {
                    return Err(Error::at(
                        site.span,
                        crate::diagnostic!(
                            "a rule computes data, and this is a function ({}): apply it, or bind it in a top-level definition",
                            r
                        ),
                    ));
                }
            }
            let concrete = |t: Ty| match t {
                Ty::Param(_) | Ty::Meta(_) => None,
                other => Some(other),
            };
            self.meta_state.sites[index as usize] = Some(crate::meta_driver::MetaSiteFn {
                fn_id,
                params: params.into_iter().map(concrete).collect(),
                result: result.and_then(concrete),
                module: rule.module.clone(),
                span: site.span,
            });
        }
        Ok(())
    }

    /// Fold every closure site of `rule` that reads no rule binder to the
    /// constant it computes, once, now that the rule is checked: the
    /// planner then treats it like a literal (an indexable equality, a
    /// probe key, a constant field), and a plan exported in a package
    /// interface carries the value rather than code. A site whose code
    /// fails keeps running per row, where the failure is reported against
    /// the row that reaches it.
    fn fold_closed_meta_sites(&mut self, cx: &mut StageCx, rule: &mut crate::meta_plan::CompiledRulePlan) {
        use crate::meta_plan::MetaExpr;
        let mut folded: HashMap<u32, crate::meta_tables::MetaValue> = HashMap::new();
        let mut fold = |e: &mut MetaExpr| {
            let MetaExpr::Closure { site, args } = e else { return };
            if !args.is_empty() {
                return;
            }
            let value = match folded.get(site) {
                Some(v) => v.clone(),
                None => match self.eval_meta_site(cx, *site, &[]) {
                    Ok(v) => {
                        folded.insert(*site, v.clone());
                        v
                    }
                    Err(_) => return,
                },
            };
            *e = MetaExpr::Const(value);
        };
        crate::meta_plan::for_each_expr_mut(&mut rule.plan, &mut fold);
        for (_, step) in &mut rule.steps {
            crate::meta_plan::for_each_expr_mut(step, &mut fold);
        }
    }

    /// Renumber the closure sites of `rule`, read from a package interface
    /// with each site numbered within its rule, onto the sites this program
    /// compiled for that rule. A site runs the checked code of the rule's
    /// hidden definition, so the rule's defining module must be part of
    /// this program; when it is not, the rule is refused.
    fn resolve_imported_meta_sites(&self, rule: &mut crate::meta_plan::CompiledRulePlan) -> Result<()> {
        if !crate::meta_plan::plan_has_closure(&rule.plan) {
            return Ok(());
        }
        let compiled = self.meta_state.rule_sites.get(&(rule.module.clone(), rule.name.clone())).copied();
        let (base, count) = compiled.unwrap_or((0, 0));
        let resolved = crate::meta_plan::rebase_closure_sites(&mut rule.plan, &mut |k| {
            compiled.filter(|_| k < count).map(|_| base + k)
        });
        resolved.map_err(|k| {
            Error::plain(format!(
                "the `meta rule` `{}` of module `{}` comes from a package interface and computes values with Cinch code (its closure site {k}), which runs only where the rule was checked; module `{}` is not part of this program, so build the package that defines it from source with this one",
                rule.name, rule.module, rule.module
            ))
        })
    }

    /// Run rule site `site`'s closure on the relational values of the
    /// binders it reads.
    #[crate::grows_stack]
    fn eval_meta_site(
        &mut self,
        cx: &mut StageCx,
        site: u32,
        args: &[crate::meta_tables::MetaValue],
    ) -> std::result::Result<crate::meta_tables::MetaValue, String> {
        let s = self
            .meta_state
            .sites
            .get(site as usize)
            .cloned()
            .flatten()
            .ok_or_else(|| format!("internal error: rule site {site} has no compiled closure"))?;
        if !cx.fns.contains_key(s.fn_id.0.as_str()) {
            for (k, f) in &self.meta_state.site_fns {
                cx.fns.entry(k.clone()).or_insert_with(|| f.clone());
            }
        }
        let values: Vec<Value> = if args.is_empty() {
            vec![Value::Unit]
        } else {
            args.iter()
                .enumerate()
                .map(|(i, a)| self.meta_to_value(a, s.params.get(i).and_then(Option::as_ref)))
                .collect::<std::result::Result<_, _>>()?
        };
        let saved = (
            cx.in_meta_rule,
            cx.meta_rule.replace((s.module.clone(), s.span)),
            std::mem::replace(&mut cx.def_module, s.module.clone()),
            std::mem::replace(&mut cx.origin, s.module.clone()),
        );
        cx.in_meta_rule = true;
        let closure = Value::Clos { fn_id: s.fn_id.clone(), env: Vec::new(), args: Vec::new(), arity: usize::MAX };
        let result = self.apply_value(cx, closure, values);
        cx.in_meta_rule = saved.0;
        cx.meta_rule = saved.1;
        cx.def_module = saved.2;
        cx.origin = saved.3;
        let value = result.map_err(|e| e.message)?;
        Ok(self.value_to_meta(&value, s.result.as_ref()))
    }

    /// Apply a relational builtin in the compile-time interpreter: a scope
    /// value, or a context function running its existing implementation
    /// with arguments and result crossing at its specification type. The
    /// relational primitives themselves are not code: a query runs as part
    /// of the rule that reads it.
    #[crate::grows_stack]
    fn eval_meta_builtin(&mut self, cx: &mut StageCx, unit: &str, args: &[Value]) -> Result<Value> {
        let name = unit.strip_prefix(META_UNIT_PREFIX).unwrap_or(unit);
        if matches!(name, "local" | "package" | "world") {
            return Ok(Value::Sym(name.to_string()));
        }
        if name.starts_with("__meta-") || matches!(name, "any?" | "none?" | "count") {
            return Err(Error::plain(format!(
                "`{name}` reads a relation: it runs only as part of a rule, where a query function is inlined into the rule that calls it"
            )));
        }
        let scheme = self
            .meta_builtin_scheme(name)
            .ok_or_else(|| Error::plain(format!("internal error: no type for `{name}`")))?;
        let (param_tys, result_ty) = meta_fn_parts(&scheme.ty, args.len());
        let mut margs: Vec<crate::meta_tables::MetaValue> = args
            .iter()
            .zip(param_tys.iter())
            .map(|(a, t)| self.value_to_meta(a, Some(t)))
            .collect();
        if META_DIAG_MODIFIERS.contains(&name) {
            if let Some(d) = margs.pop() {
                margs.insert(0, d);
            }
        }
        let (module, span) = cx
            .meta_rule
            .clone()
            .unwrap_or_else(|| (cx.origin.clone(), ast::Span::new(1, 1)));
        let res = crate::meta_driver::eval_meta_dsl_builtin(name, &margs, &module, span)
            .or_else(|| crate::meta_eval::eval_builtin_meta_fn(name, &margs).map(Ok))
            .ok_or_else(|| Error::plain(format!("internal error: `{name}` has no implementation")))?
            .map_err(Error::plain)?;
        self.meta_to_value(&res, result_ty.as_ref()).map_err(Error::plain)
    }
}

/// The hoisted lambda of every closure site the hidden definition marks
/// (`__meta-site 'tag lambda`), by tag.
#[crate::grows_stack]
fn collect_meta_site_lambdas(core: &crate::core::Core, out: &mut HashMap<String, GlobalId>) {
    use crate::core::Core;
    match core {
        Core::App(head, args) => {
            if let Core::Foreign(unit) = head.as_ref() {
                if unit.strip_prefix(META_UNIT_PREFIX) == Some(crate::meta_plan::PRIM_SITE) {
                    if let (Some(Core::ConstSym(tag)), Some(Core::Lam { fn_id, .. })) = (args.first(), args.get(1)) {
                        out.insert(tag.clone(), fn_id.clone());
                    }
                }
            }
            collect_meta_site_lambdas(head, out);
            for a in args {
                collect_meta_site_lambdas(a, out);
            }
        }
        Core::DictProj(d, ..) | Core::Proj(d, _) | Core::ClosureIs { closure: d, .. }
        | Core::ClosureEnv { closure: d, .. } | Core::Demand(d, _) | Core::BoxGet(d, _) | Core::BoxClear(d, _)
        | Core::LazyInit(_, d) | Core::BoxInit(_, d, _) | Core::RefSet(_, d, _) | Core::Dup(_, _, d)
        | Core::Drop(_, _, d) => collect_meta_site_lambdas(d, out),
        Core::InstDict(_, args, _) | Core::Lam { env: args, .. } => {
            for a in args {
                collect_meta_site_lambdas(a, out);
            }
        }
        Core::Jump { args, .. } => {
            for a in args {
                collect_meta_site_lambdas(a, out);
            }
        }
        Core::Reuse { args, .. } => {
            for a in args.iter() {
                collect_meta_site_lambdas(a, out);
            }
        }
        Core::Let(_, _, v, body) => {
            collect_meta_site_lambdas(v, out);
            collect_meta_site_lambdas(body, out);
        }
        Core::Join { body, rest, .. } => {
            collect_meta_site_lambdas(body, out);
            collect_meta_site_lambdas(rest, out);
        }
        Core::Release(rel) => collect_meta_site_lambdas(&rel.body, out),
        Core::If(c, t, e) => {
            collect_meta_site_lambdas(c, out);
            collect_meta_site_lambdas(&t.body, out);
            collect_meta_site_lambdas(&e.body, out);
        }
        Core::Case { scrut, alts } => {
            collect_meta_site_lambdas(scrut, out);
            for a in alts {
                collect_meta_site_lambdas(&a.body, out);
            }
        }
        Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
            for h in holes {
                collect_meta_site_lambdas(h, out);
            }
        }
        _ => {}
    }
}
