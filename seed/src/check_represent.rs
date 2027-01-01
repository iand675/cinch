// Custom ADT representation instances ("ADT subclassing" / `Represent t c`):
//
// An instance `implicit instance Bits :: Represent (List Bool) BitList where ...`
// (or a named `instance Dense :: Represent (List Bool) BitList where ...` selected
// via `List Bool via Dense` or `with (List Bool via Dense) in ...`) connects a
// source ADT `T` to a denser carrier `C` via:
//   1. Constructor builders (`Nil = ...`, `Cons b bs = ...`)
//   2. An O(1) shallow 1-step `view` (`C -> Inst$View`, where recursive `T`
//      positions remain in carrier `C`)
//   3. Mandatory `justify` clauses proving the section (`view (K ...) == K ...`)
//      and retraction (`reconstruct (view x) == x`) isomorphism laws
//   4. Fast-path `specialize f = fast_f justify ...` entries with mandatory proofs
//
// Lowering operates in three tiers:
//   - Tier 1 (monomorphic / in-scope `T` and `T via Inst`): builders, shallow
//     `view` (CSR-unboxed in registers), and `specialize` fast paths directly.
//   - Tier 2 (direct polymorphic calls like `head`, `take`, `foldl`, `map`,
//     `filter`, `reverse` at `List Bool`): demand-driven polymorphic
//     specialization so `case` uses `view` and constructors use builders with
//     zero `List` allocation.
//   - Tier 3 (opaque / dynamic polymorphic boundaries such as Rank-2 closures
//     or unspecializable imports): O(1) lazy 1-step view proxy (`tag = 254`,
//     forced one constructor at a time on `case`) on outgoing edges and O(1)
//     proxy-unwrapping `inject` on incoming edges.

/// Implicit representations form a directed forest. Compress terminal
/// lookups but keep actual edges separate for named overrides that can
/// target an intermediate node. Never synthesize an inverse conversion.
#[derive(Clone, Default)]
struct CarrierPaths {
    next: HashMap<String, String>,
    terminal: HashMap<String, String>,
}

impl CarrierPaths {
    fn reaches(&mut self, from: &str, target: &str) -> bool {
        if self.next.contains_key(target) {
            let mut cursor = from;
            while let Some(next) = self.next.get(cursor) {
                if cursor == target { return true; }
                cursor = next;
            }
            return false;
        }
        let mut path = Vec::new();
        let mut cursor = from;
        while let Some(next) = self.terminal.get(cursor) {
            path.push(cursor.to_owned());
            cursor = next;
        }
        let end = cursor.to_owned();
        for key in path { self.terminal.insert(key, end.clone()); }
        end == target
    }

    fn link(&mut self, target: String, carrier: String) {
        self.next.insert(target.clone(), carrier.clone());
        self.terminal.insert(target, carrier);
    }
}

#[test]
fn carrier_paths_keep_suffixes_and_named_intermediate_targets() {
    let mut paths = CarrierPaths::default();
    for (a, b) in [("A", "B"), ("B", "C"), ("C", "D"), ("X", "B")] {
        assert!(!paths.reaches(b, a));
        paths.link(a.into(), b.into());
    }
    assert!(paths.reaches("A", "D"));
    assert_eq!(paths.terminal["A"], "D");
    assert!(paths.reaches("A", "B"));
    assert!(!paths.reaches("D", "A"));
    assert!(!paths.reaches("X", "A"));
    paths.link("D".into(), "E".into());
    assert!(paths.reaches("X", "E"));
    assert!(paths.reaches("A", "E"));
}

#[derive(Clone, Debug)]
struct RepresentCtorInfo {
    ctor_name: String,
    orig_ctor_id: GlobalId,
    tag: usize,
    orig_field_tys: Vec<Ty>,
    carrier_field_tys: Vec<Ty>,
    is_recursive_field: Vec<bool>,
    builder_id: GlobalId,
    view_ctor_id: GlobalId,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
struct RepresentSpecInfo {
    target_fn: GlobalId,
    source_fn_ty: Ty,
    fast_fn_ty: Ty,
    param_is_target: Vec<bool>,
    result_is_target: bool,
    spec_fn_id: GlobalId,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
struct RepresentInfo {
    id: String,
    module: String,
    name: String,
    implicit: bool,
    target_ty: Ty,
    target_key: String,
    target_adt_name: String,
    target_adt_args: Vec<Ty>,
    carrier_ty: Ty,
    view_adt_name: String,
    view_fn_id: GlobalId,
    proxy_step_id: GlobalId,
    inject_fn_id: GlobalId,
    from_carrier_id: GlobalId,
    ctors: Vec<RepresentCtorInfo>,
    specializations: HashMap<GlobalId, RepresentSpecInfo>,
    span: ast::Span,
}

#[derive(Clone)]
struct PolyReprTemplate {
    #[allow(dead_code)]
    id: GlobalId,
    tparams: Vec<String>,
    param_ids: Vec<LocalId>,
    param_tys: Vec<Ty>,
    result_ty: Ty,
    local_tys: HashMap<LocalId, Ty>,
    /// The classes of its dictionaries, which have no type.
    local_cls: HashMap<LocalId, Class>,
    body: ECore,
    /// Its local recursive functions.
    recs: Vec<(GlobalId, ECore)>,
    meta: crate::core::FnMeta,
}

impl Checker {
    /// Replace occurrences of `target` (stripped of `Via`) with `carrier`.
    #[crate::grows_stack]
    fn repr_replace_ty(ty: &Ty, target_key: &str, carrier: &Ty) -> Ty {
        if crate::types::repr_type_key(ty) == target_key {
            return carrier.clone();
        }
        match ty {
            Ty::Adt(n, args) => Ty::Adt(
                n.clone(),
                args.iter()
                    .map(|a| Self::repr_replace_ty(a, target_key, carrier))
                    .collect(),
            ),
            Ty::Tuple(args) => Ty::Tuple(
                args.iter()
                    .map(|a| Self::repr_replace_ty(a, target_key, carrier))
                    .collect(),
            ),
            Ty::Fun(a, m, e, b) => Ty::Fun(
                Box::new(Self::repr_replace_ty(a, target_key, carrier)),
                *m,
                e.clone(),
                Box::new(Self::repr_replace_ty(b, target_key, carrier)),
            ),
            Ty::Via(inner, _) => Self::repr_replace_ty(inner, target_key, carrier),
            other => other.clone(),
        }
    }

    /// Look up the active `RepresentInfo` for `ty` under an explicit scope map.
    /// An `In r T` is stored as its `T`.
    fn active_repr_for_in<'a>(
        &'a self,
        ty: &Ty,
        scope: &HashMap<String, String>,
    ) -> Option<&'a RepresentInfo> {
        let z = self.uni.zonk(ty);
        let z = z.strip_in();
        if let Some(inst_id) = z.via_inst() {
            return self.represent_instances.get(inst_id);
        }
        let key = crate::types::repr_type_key(z);
        let inst_id = scope.get(&key)?;
        self.represent_instances.get(inst_id)
    }

    /// Look up the active `RepresentInfo` for `ty` in the current lexical scope
    /// (`with (T via Inst)` stack + implicit `Represent` instances).
    fn active_repr_for(&self, ty: &Ty) -> Option<&RepresentInfo> {
        let z = self.uni.zonk(ty);
        if let Some(inst_id) = z.via_inst() {
            return self.represent_instances.get(inst_id);
        }
        let key = crate::types::repr_type_key(&z);
        for (k, inst_id) in self.repr_scope_stack.iter().rev() {
            if k == &key {
                return self.represent_instances.get(inst_id);
            }
        }
        let inst_id = self.implicit_reprs.get(&key)?;
        self.represent_instances.get(inst_id)
    }

    /// Rebuild `self.uni.active_reprs` from `implicit_reprs` + `repr_scope_stack`.
    fn sync_uni_active_reprs(&mut self) {
        let mut uni = self.uni.borrow_mut();
        uni.active_reprs = self.implicit_reprs.clone();
        for (k, inst_id) in &self.repr_scope_stack {
            uni.active_reprs.insert(k.clone(), inst_id.clone());
        }
    }

    /// Resolve a `ConPath` naming a `Represent` instance (`Dense` or `Mod.Dense`).
    fn resolve_represent_instance_path(
        &self,
        path: &ast::ConPath,
        span: ast::Span,
    ) -> Result<String> {
        let parts = path.parts();
        if parts.len() >= 2 {
            let full = format!("{}.{}", parts[..parts.len() - 1].join("/"), parts[parts.len() - 1]);
            if self.represent_instances.contains_key(&full) {
                return Ok(full);
            }
            return Err(Error::at(
                span,
                format!("unknown `Represent` instance `{}`", parts.join("/")),
            ));
        }
        let bare = parts[0];
        let mut matches: Vec<String> = Vec::new();
        // Prefer current module first.
        let local_key = format!("{}.{bare}", self.current_module);
        if self.represent_instances.contains_key(&local_key) {
            return Ok(local_key);
        }
        for vis in &self.visible {
            let candidate = format!("{vis}.{bare}");
            if self.represent_instances.contains_key(&candidate) && !matches.contains(&candidate) {
                matches.push(candidate);
            }
        }
        match matches.len() {
            1 => Ok(matches.remove(0)),
            0 => Err(Error::at(
                span,
                format!("unknown `Represent` instance `{bare}`"),
            )),
            _ => Err(Error::at(
                span,
                format!(
                    "ambiguous `Represent` instance `{bare}` (candidates: {})",
                    matches.join(", ")
                ),
            )),
        }
    }

    /// Register a `Represent T C` instance head during `convert_instance_heads`.
    fn register_represent_head(
        &mut self,
        module: &str,
        inst: &ast::InstDecl,
        args: &[Ty],
    ) -> Result<()> {
        if args.len() != 2 {
            return Err(Error::at(
                inst.span,
                "`Represent` takes two type arguments: `Represent <TargetType> <CarrierType>`",
            ));
        }
        let target_ty = self.uni.zonk(&args[0]).strip_via().clone();
        let carrier_ty = self.uni.zonk(&args[1]).strip_via().clone();
        let Ty::Adt(adt_name, adt_args) = &target_ty else {
            return Err(Error::at(
                inst.span,
                crate::diagnostic!(
                    "`Represent` target type {} must be a `data` ADT",
                    target_ty
                ),
            ));
        };
        let kind = self.lookup_known_type(adt_name)?.clone();
        if kind.ctors.is_empty()
            || kind.opaque
            || kind.refine.is_some()
            || kind.fields.is_some()
            || self.codata_types.contains(&(kind.module.clone(), kind.name.clone()))
            || self.layout_recipes.contains_key(&(kind.module.clone(), kind.name.clone()))
        {
            return Err(Error::at(
                inst.span,
                crate::diagnostic!(
                    "`Represent` target type {} must be a native `data` ADT with constructors",
                    target_ty
                ),
            ));
        }
        let target_key = crate::types::repr_type_key(&target_ty);
        let carrier_key = crate::types::repr_type_key(&carrier_ty);
        if target_key == carrier_key {
            return Err(Error::at(
                inst.span,
                crate::diagnostic!(
                    "`Represent` carrier {} cannot be the same as target type {}",
                    carrier_ty,
                    target_ty
                ),
            ));
        }
        if self.carrier_paths.reaches(&carrier_key, &target_key) {
            return Err(Error::at(inst.span, crate::diagnostic!(
                "cyclic `Represent` chain involving {} and {}", target_ty, carrier_ty
            )));
        }
        let inst_name = inst_decl_name(inst);
        let inst_id = format!("{module}.{inst_name}");
        if !inst.named {
            if let Some(existing) = self.implicit_reprs.get(&target_key) {
                if existing != &inst_id {
                    return Err(Error::at(
                        inst.span,
                        crate::diagnostic!(
                            "overlapping implicit `Represent` instance for {}: `{}` conflicts with `{}` (make one a `named instance` selected via `via`)",
                            target_ty,
                            inst_id,
                            existing
                        ),
                    ));
                }
            }
        }

        // Synthesize the internal 1-step view ADT (`Module.Inst$View`) with the
        // exact constructor names and tag order of the target ADT, replacing
        // recursive `target_ty` field occurrences with `carrier_ty`.
        let view_adt_short = format!("{inst_name}$View");
        let view_adt_name = format!("{module}.{view_adt_short}");
        let view_adt_ty = Ty::Adt(view_adt_name.clone().into(), Vec::new());

        let mut ctors = Vec::with_capacity(kind.ctors.len());
        let mut view_kind_ctors = Vec::with_capacity(kind.ctors.len());

        for (tag, (cname, _arity)) in kind.ctors.iter().enumerate() {
            let orig_info = self
                .qualified
                .get(&(kind.module.clone(), cname.clone()))
                .cloned()
                .ok_or_else(|| {
                    Error::at(
                        inst.span,
                        format!("internal error: missing constructor {}.{}", kind.module, cname),
                    )
                })?;
            let ValueKind::Ctor {
                field_tys,
                field_erased,
                ty_params,
                ..
            } = &orig_info.kind
            else {
                return Err(Error::at(
                    inst.span,
                    format!("internal error: {}.{} is not a constructor", kind.module, cname),
                ));
            };
            let subst: HashMap<String, Ty> = ty_params
                .iter()
                .cloned()
                .zip(adt_args.iter().cloned())
                .collect();
            let mut orig_fields = Vec::new();
            let mut carrier_fields = Vec::new();
            let mut is_rec = Vec::new();
            for (fty, erased) in field_tys.iter().zip(field_erased) {
                if *erased {
                    continue;
                }
                let inst_fty = Self::subst_ty(fty, &subst);
                let rec = crate::types::repr_type_key(&inst_fty) == target_key;
                let c_fty = if rec {
                    carrier_ty.clone()
                } else {
                    Self::repr_replace_ty(&inst_fty, &target_key, &carrier_ty)
                };
                orig_fields.push(inst_fty);
                carrier_fields.push(c_fty);
                is_rec.push(rec);
            }
            let view_ctor_short = format!("{inst_name}$View${cname}");
            let view_ctor_id = fn_id(module, &view_ctor_short);
            let builder_id = GlobalId::new(format!("{inst_id}$ctor_{cname}"));

            let view_ctor_ty = Ty::funs(&carrier_fields, view_adt_ty.clone());
            let view_ctor_info = ValueInfo {
                module: module.to_string(),
                name: view_ctor_short.clone(),
                scheme: Arc::new(Scheme::mono(view_ctor_ty)),
                kind: ValueKind::Ctor {
                    tag,
                    arity: carrier_fields.len(),
                    runtime_arity: carrier_fields.len(),
                    field_tys: carrier_fields.clone(),
                    field_erased: vec![false; carrier_fields.len()],
                    field_binders: (0..carrier_fields.len()).map(|i| format!("f{i}")).collect(),
                    ty_params: Vec::new(),
                    local_idx: Vec::new(),
                    res_args: Vec::new(),
                    refine: None,
                },
            };
            self.qualified
                .insert((module.to_string(), view_ctor_short.clone()), view_ctor_info);
            view_kind_ctors.push((view_ctor_short, carrier_fields.len()));

            ctors.push(RepresentCtorInfo {
                ctor_name: cname.clone(),
                orig_ctor_id: fn_id(&kind.module, cname),
                tag,
                orig_field_tys: orig_fields,
                carrier_field_tys: carrier_fields,
                is_recursive_field: is_rec,
                builder_id,
                view_ctor_id,
            });
        }

        let view_type_kind = TypeKind {
            strict_positive_payload: None,
            data_family: false,
            module: module.to_string(),
            name: view_adt_short.clone(),
            identity: view_adt_name.clone(),
            arity: 0,
            param_kinds: Vec::new(),
            ctors: view_kind_ctors,
            fields: None,
            field_erased: Vec::new(),
            opaque: false,
            refine: None,
        };
        self.qualified_types
            .insert((module.to_string(), view_adt_short.clone()), view_type_kind.clone());
        self.types
            .entry(view_adt_short)
            .or_default()
            .push(view_type_kind);

        let target_adt_name = adt_name.to_string();
        let target_adt_args = adt_args.clone();
        let info = RepresentInfo {
            id: inst_id.clone(),
            module: module.to_string(),
            name: inst_name.to_string(),
            implicit: !inst.named,
            target_ty,
            target_key: target_key.clone(),
            target_adt_name,
            target_adt_args,
            carrier_ty,
            view_adt_name,
            view_fn_id: GlobalId::new(format!("{inst_id}$view")),
            proxy_step_id: GlobalId::new(format!("{inst_id}$proxy_step")),
            inject_fn_id: GlobalId::new(format!("{inst_id}$inject")),
            from_carrier_id: GlobalId::new(format!("{inst_id}$from_carrier")),
            ctors,
            specializations: HashMap::new(),
            span: inst.span,
        };
        self.represent_instances.insert(inst_id.clone(), info);
        if !inst.named {
            self.carrier_paths.link(target_key.clone(), carrier_key);
            self.implicit_reprs.insert(target_key, inst_id);
            self.sync_uni_active_reprs();
        }
        Ok(())
    }

    /// Check a `Represent` instance body: builders, shallow 1-step `view`,
    /// mandatory `justify` clauses on every constructor and `view`, fast-path
    /// `specialize` clauses (with mandatory `justify`), and synthesize
    /// `Inst$View` ctor units, `Inst$proxy_step`, `Inst$inject`, and dictionary.
    #[crate::grows_stack]
    fn check_represent_instance(
        &mut self,
        module: &str,
        inst: &ast::InstDecl,
        declaration: &GlobalId,
    ) -> Result<()> {
        let inst_name = inst_decl_name(inst);
        let inst_id = format!("{module}.{inst_name}");
        let info = self
            .represent_instances
            .get(&inst_id)
            .cloned()
            .ok_or_else(|| {
                Error::at(
                    inst.span,
                    format!("internal error: Represent head `{inst_id}` not registered"),
                )
            })?;

        let saved_in_repr = self.in_repr_impl.replace(info.target_key.clone());
        let saved_repr_scope = self.repr_scope_stack.clone();
        let saved_self = self.self_instance;
        self.self_instance = self
            .instance_declarations
            .get(declaration)
            .and_then(|idxs| idxs.first().copied());
        let saved_active = {
            let mut uni = self.uni.borrow_mut();
            let saved = uni.active_reprs.clone();
            // Suppress automatic rewriting of `target_ty` while checking the
            // representation instance's own implementation helpers.
            uni.active_reprs.remove(&info.target_key);
            saved
        };
        let result = self.check_represent_instance_inner(module, inst, declaration, &info);
        self.in_repr_impl = saved_in_repr;
        self.repr_scope_stack = saved_repr_scope;
        self.uni.borrow_mut().active_reprs = saved_active;
        self.self_instance = saved_self;
        result
    }

    #[crate::grows_stack]
    fn check_represent_instance_inner(
        &mut self,
        module: &str,
        inst: &ast::InstDecl,
        declaration: &GlobalId,
        info: &RepresentInfo,
    ) -> Result<()> {
        let view_adt_ty = Ty::Adt(info.view_adt_name.clone().into(), Vec::new());

        // 1. Emit the synthesized `Inst$View` constructor `FnDef`s.
        for c in &info.ctors {
            let classes: Vec<Class> = c
                .carrier_field_tys
                .iter()
                .map(|t| crate::repr::repr_of(t, &[], self, &mut |_| {}))
                .collect();
            self.fns.push(FnDef {
                id: c.view_ctor_id.clone(),
                params: (0..classes.len()).map(|i| format!("f{i}")).collect(),
                body: Core::Unit,
                prim: None,
                ctor: Some((c.tag, classes.len())),
                hints: Default::default(),
                meta: Default::default(),
                repr: crate::core::UnitRepr {
                    params: classes.clone(),
                    fields: classes,
                    data: Some(info.view_adt_name.clone()),
                    result: Some(Class::Obj),
                    ..Default::default()
                },
            });
        }

        // 2. Validate and check constructor builders (one per constructor of T).
        let inst_name = inst_decl_name(inst);
        let mut builders_by_ctor: HashMap<String, &ast::ReprBuilder> = HashMap::new();
        for b in &inst.repr_builders {
            if !info.ctors.iter().any(|c| c.ctor_name == b.ctor.text) {
                return Err(Error::at(
                    b.span,
                    format!(
                        "`Represent` instance `{}` defines builder for unknown constructor `{}` of `{}`",
                        inst_name, b.ctor.text, info.target_adt_name
                    ),
                ));
            }
            if builders_by_ctor.insert(b.ctor.text.clone(), b).is_some() {
                return Err(Error::at(
                    b.span,
                    format!(
                        "`Represent` instance `{}` defines constructor `{}` more than once",
                        inst_name, b.ctor.text
                    ),
                ));
            }
        }
        for c in &info.ctors {
            let Some(b) = builders_by_ctor.get(&c.ctor_name) else {
                return Err(Error::at(
                    inst.span,
                    format!(
                        "`Represent` instance `{}` is missing builder for constructor `{}`",
                        inst_name, c.ctor_name
                    ),
                ));
            };
            if b.pats.len() != c.carrier_field_tys.len() {
                return Err(Error::at(
                    b.span,
                    format!(
                        "builder `{}` in `Represent` instance `{}` expects {} argument(s), got {}",
                        c.ctor_name,
                        inst_name,
                        c.carrier_field_tys.len(),
                        b.pats.len()
                    ),
                ));
            }
            let builder_ty = Ty::funs(&c.carrier_field_tys, info.carrier_ty.clone());
            let eq = ast::Equation {
                attrs: Vec::new(),
                name: b.ctor.clone(),
                pats: b.pats.clone(),
                guard: None,
                body: b.body.clone(),
                locals: Vec::new(),
                span: b.span,
            };
            self.check_equations(
                &c.ctor_name,
                &c.builder_id,
                &Scheme::mono(builder_ty.clone()),
                &[&eq],
                Vec::new(),
            )?;
            self.register_internal_repr_fn(module, &c.builder_id, builder_ty);
        }

        // 3. Validate and check shallow 1-step `view`.
        let mut view_eqs: Vec<&ast::Equation> = Vec::new();
        for m in &inst.methods {
            if m.name.text == "view" {
                view_eqs.push(m);
            } else {
                return Err(Error::at(
                    m.span,
                    format!(
                        "unexpected method `{}` in `Represent` instance `{}` (expected constructor builders, `view`, `justify`, or `specialize`)",
                        m.name.text, inst_name
                    ),
                ));
            }
        }
        if view_eqs.is_empty() {
            return Err(Error::at(
                inst.span,
                format!(
                    "`Represent` instance `{}` must define a shallow 1-step `view` function",
                    inst_name
                ),
            ));
        }
        let view_ty = Ty::funs(&[info.carrier_ty.clone()], view_adt_ty.clone());
        let saved_values = self.shadow_view_ctors(module, info);
        let view_res = self.check_equations(
            "view",
            &info.view_fn_id,
            &Scheme::mono(view_ty.clone()),
            &view_eqs,
            Vec::new(),
        );
        self.restore_view_ctors(saved_values);
        view_res?;
        self.register_internal_repr_fn(module, &info.view_fn_id, view_ty.clone());

        // 4. Check MANDATORY `justify` clauses on the isomorphism (section for
        //    every constructor + retraction for `view`).
        let mut ctor_justifies: HashMap<String, &ast::ReprJustify> = HashMap::new();
        let mut view_justify: Option<&ast::ReprJustify> = None;
        for j in &inst.repr_justifies {
            match &j.target {
                ast::ReprJustifyTarget::Ctor(cname) => {
                    if !info.ctors.iter().any(|c| c.ctor_name == cname.text) {
                        return Err(Error::at(
                            j.span,
                            format!(
                                "`justify {}` in `Represent` instance `{}` names unknown constructor",
                                cname.text, inst_name
                            ),
                        ));
                    }
                    if ctor_justifies.insert(cname.text.clone(), j).is_some() {
                        return Err(Error::at(
                            j.span,
                            format!(
                                "duplicate `justify {}` clause in `Represent` instance `{}`",
                                cname.text, inst_name
                            ),
                        ));
                    }
                }
                ast::ReprJustifyTarget::View => {
                    if view_justify.is_some() {
                        return Err(Error::at(
                            j.span,
                            format!(
                                "duplicate `justify view` clause in `Represent` instance `{}`",
                                inst_name
                            ),
                        ));
                    }
                    view_justify = Some(j);
                }
            }
        }
        // Extract single-equation `view` parameter name & body for unfolding.
        let (view_param_name, view_body_ast) = self.extract_single_param_ast(&view_eqs, inst.span, "view")?;

        // 4a. Section justification for every constructor:
        //     Eq (view (builder_K p1..pm)) (View.K p1..pm)
        for c in &info.ctors {
            let Some(j) = ctor_justifies.get(&c.ctor_name) else {
                return Err(Error::at(
                    inst.span,
                    format!(
                        "`Represent` instance `{}` is missing mandatory `justify {}` isomorphism clause",
                        inst_name, c.ctor_name
                    ),
                ));
            };
            if j.pats.len() != c.carrier_field_tys.len() {
                return Err(Error::at(
                    j.span,
                    format!(
                        "`justify {}` in `Represent` instance `{}` expects {} binder(s), got {}",
                        c.ctor_name,
                        inst_name,
                        c.carrier_field_tys.len(),
                        j.pats.len()
                    ),
                ));
            }
            let builder = builders_by_ctor[&c.ctor_name];
            let j_param_names = Self::pat_var_names(&j.pats, j.span)?;
            let b_param_names = Self::pat_var_names(&builder.pats, builder.span)?;
            // Substitute builder's param names with justify's param names in builder.body
            let mut b_sub = HashMap::new();
            for (bn, jn) in b_param_names.iter().zip(&j_param_names) {
                b_sub.insert(
                    bn.clone(),
                    ast::Term::Var(ast::VarPath {
                        quals: Vec::new(),
                        name: ast::Name::new(jn.clone(), j.span),
                    }),
                );
            }
            let builder_applied = Self::subst_ast_term(&builder.body, &b_sub);
            // Inline `view` applied to `builder_applied`
            let mut v_sub = HashMap::new();
            v_sub.insert(view_param_name.clone(), builder_applied);
            let lhs_ast = Self::subst_ast_term(&view_body_ast, &v_sub);
            let ctor_con = ast::Term::Con(ast::ConPath {
                segments: vec![ast::Name::new(c.ctor_name.clone(), j.span)],
            });
            let rhs_ast = if j_param_names.is_empty() {
                ctor_con
            } else {
                ast::Term::App(
                    Box::new(ctor_con),
                    j_param_names
                        .iter()
                        .map(|jn| {
                            ast::Term::Var(ast::VarPath {
                                quals: Vec::new(),
                                name: ast::Name::new(jn.clone(), j.span),
                            })
                        })
                        .collect(),
                    j.span,
                )
            };
            let binders: Vec<(String, Ty)> = j_param_names
                .into_iter()
                .zip(c.carrier_field_tys.iter().cloned())
                .collect();
            let saved = self.shadow_view_ctors(module, info);
            let jres = self.check_repr_justify_clause(
                info,
                &binders,
                &lhs_ast,
                &rhs_ast,
                &j.proof,
                &view_adt_ty,
                j.span,
                &format!("`{}` section (`justify {}`)", inst_name, c.ctor_name),
            );
            self.restore_view_ctors(saved);
            jres?;
        }

        // 4b. Retraction / round-trip justification for `view`:
        //     Eq (reconstruct (view x)) x
        let Some(vj) = view_justify else {
            return Err(Error::at(
                inst.span,
                format!(
                    "`Represent` instance `{}` is missing mandatory `justify view` round-trip clause",
                    inst_name
                ),
            ));
        };
        if vj.pats.len() != 1 {
            return Err(Error::at(
                vj.span,
                format!(
                    "`justify view` in `Represent` instance `{}` expects 1 binder, got {}",
                    inst_name,
                    vj.pats.len()
                ),
            ));
        }
        let vj_names = Self::pat_var_names(&vj.pats, vj.span)?;
        let x_name = vj_names[0].clone();
        let x_term = ast::Term::Var(ast::VarPath {
            quals: Vec::new(),
            name: ast::Name::new(x_name.clone(), vj.span),
        });
        let mut vx_sub = HashMap::new();
        vx_sub.insert(view_param_name.clone(), x_term.clone());
        let view_x_ast = Self::subst_ast_term(&view_body_ast, &vx_sub);
        let reconstructed_ast = Self::reconstruct_view_ast(&view_x_ast, info, &builders_by_ctor, vj.span);
        self.check_repr_justify_clause(
            info,
            &[(x_name, info.carrier_ty.clone())],
            &reconstructed_ast,
            &x_term,
            &vj.proof,
            &info.carrier_ty,
            vj.span,
            &format!("`{}` round-trip (`justify view`)", inst_name),
        )?;

        // 5. Synthesize `Inst$proxy_step`, `Inst$inject`, `Inst$from_carrier`,
        //    and the `Represent` dictionary so `represent-to` / `represent-from`
        //    work immediately (including inside `specialize ... justify ...`).
        self.emit_represent_runtime_helpers(module, info)?;
        let dict_id = declaration.clone();
        let inst_def = InstanceDef {
            id: dict_id.clone(),
            class: "Represent".into(),
            tparams: 0,
            method_count: 2,
            subdict_count: 0,
            methods: vec![info.inject_fn_id.clone(), info.from_carrier_id.clone()],
            own: vec![0, 0],
            own_formers: Vec::new(),
        };
        self.instance_defs.push(inst_def);

        // 6. Check every `specialize` clause (with MANDATORY `justify`!).
        let mut checked_specs: HashMap<GlobalId, RepresentSpecInfo> = HashMap::new();
        for spec in &inst.repr_specializes {
            let Some(justify_tm) = &spec.justify else {
                return Err(Error::at(
                    spec.span,
                    format!(
                        "`specialize {}` in `Represent` instance `{}` requires a `justify` clause",
                        spec.target.name.text, inst_name
                    ),
                ));
            };
            let target_val = self.resolve_var(&spec.target, spec.span)?;
            let target_gid = fn_id(&target_val.module, &target_val.name);
            let (inst_ty, _ctx, _targs) = self.instantiate(&target_val.scheme);
            let (param_tys, ret_ty) = Self::split_fun_ty(&self.uni.zonk(&inst_ty));
            // Unify any parameter or return type whose head matches `target_adt_name`
            // with `info.target_ty` (e.g. `List ?a` unified with `List Bool` -> `?a = Bool`).
            let mut matched_any = false;
            for pt in &param_tys {
                let p = self.uni.zonk(pt);
                if matches!(p.strip_via(), Ty::Adt(n, _) if n.as_str() == info.target_adt_name) {
                    self.uni
                        .unify(p.strip_via(), &info.target_ty)
                        .map_err(|m| Error::at(spec.span, m))?;
                    matched_any = true;
                }
            }
            {
                let r = self.uni.zonk(&ret_ty);
                if matches!(r.strip_via(), Ty::Adt(n, _) if n.as_str() == info.target_adt_name) {
                    self.uni
                        .unify(r.strip_via(), &info.target_ty)
                        .map_err(|m| Error::at(spec.span, m))?;
                    matched_any = true;
                }
            }
            if !matched_any {
                return Err(Error::at(
                    spec.span,
                    crate::diagnostic!(
                        "`specialize {}` in `Represent` instance `{}`: function type {} does not mention {}",
                        spec.target.name.text,
                        inst_name,
                        self.uni.zonk(&inst_ty),
                        info.target_ty
                    ),
                ));
            }
            let z_params: Vec<Ty> = param_tys.iter().map(|t| self.uni.zonk(t)).collect();
            let z_ret = self.uni.zonk(&ret_ty);
            let param_is_target: Vec<bool> = z_params
                .iter()
                .map(|t| crate::types::repr_type_key(t) == info.target_key)
                .collect();
            let result_is_target = crate::types::repr_type_key(&z_ret) == info.target_key;
            let source_fn_ty = Ty::funs(&z_params, z_ret.clone());
            let fast_params: Vec<Ty> = z_params
                .iter()
                .map(|t| Self::repr_replace_ty(t, &info.target_key, &info.carrier_ty))
                .collect();
            let fast_ret = Self::repr_replace_ty(&z_ret, &info.target_key, &info.carrier_ty);
            let fast_fn_ty = Ty::funs(&fast_params, fast_ret.clone());

            let spec_fn_id = GlobalId::from_interned(format!("{}$spec_{}", info.id, spec.target.name.text).into());
            let spec_eq = ast::Equation {
                attrs: Vec::new(),
                name: spec.target.name.clone(),
                pats: spec.pats.clone(),
                guard: None,
                body: spec.rhs.clone(),
                locals: Vec::new(),
                span: spec.span,
            };
            self.check_equations(
                &spec.target.name.text,
                &spec_fn_id,
                &Scheme::mono(fast_fn_ty.clone()),
                &[&spec_eq],
                Vec::new(),
            )?;
            self.register_internal_repr_fn(module, &spec_fn_id, fast_fn_ty.clone());

            // Check MANDATORY `justify` for this `specialize` entry!
            self.check_specialize_justify(
                info,
                spec,
                &z_params,
                &fast_params,
                &z_ret,
                &fast_ret,
                &param_is_target,
                result_is_target,
                justify_tm,
            )?;

            checked_specs.insert(
                target_gid.clone(),
                RepresentSpecInfo {
                    target_fn: target_gid,
                    source_fn_ty,
                    fast_fn_ty,
                    param_is_target,
                    result_is_target,
                    spec_fn_id,
                },
            );
        }

        if let Some(slot) = self.represent_instances.get_mut(&info.id) {
            slot.specializations = checked_specs;
        }
        Ok(())
    }

    fn register_internal_repr_fn(&mut self, module: &str, id: &GlobalId, ty: Ty) {
        let short = id
            .symbol()
            .strip_prefix(&format!("{module}."))
            .unwrap_or(&id.symbol())
            .to_string();
        let vinfo = ValueInfo {
            module: module.to_string(),
            name: short.clone(),
            scheme: Arc::new(Scheme::mono(ty)),
            kind: ValueKind::TopFn,
        };
        self.qualified.insert((module.to_string(), short), vinfo);
    }

    fn shadow_view_ctors(
        &mut self,
        module: &str,
        info: &RepresentInfo,
    ) -> Vec<(String, Option<Vec<ValueInfo>>)> {
        let mut saved = Vec::new();
        for c in &info.ctors {
            let prev = self.values.get(&c.ctor_name).cloned();
            saved.push((c.ctor_name.clone(), prev));
            let short = format!("{}$View${}", info.name, c.ctor_name);
            if let Some(vinfo) = self.qualified.get(&(module.to_string(), short)).cloned() {
                self.values.insert(c.ctor_name.clone(), vec![vinfo]);
            }
        }
        saved
    }

    fn restore_view_ctors(&mut self, saved: Vec<(String, Option<Vec<ValueInfo>>)>) {
        for (name, prev) in saved {
            match prev {
                Some(vs) => {
                    self.values.insert(name, vs);
                }
                None => {
                    self.values.remove(&name);
                }
            }
        }
    }

    fn pat_var_names(pats: &[ast::Pat], span: ast::Span) -> Result<Vec<String>> {
        let mut names = Vec::with_capacity(pats.len());
        for (i, p) in pats.iter().enumerate() {
            match p {
                ast::Pat::Var(n, _) => names.push(n.text.clone()),
                ast::Pat::Wild(_) => names.push(format!("$_repr_{i}")),
                _ => {
                    return Err(Error::at(
                        span,
                        "`Represent` builder and `justify` binders must be variable or wildcard patterns",
                    ))
                }
            }
        }
        Ok(names)
    }

    fn extract_single_param_ast(
        &self,
        eqs: &[&ast::Equation],
        span: ast::Span,
        label: &str,
    ) -> Result<(String, ast::Term)> {
        if eqs.len() != 1 {
            return Err(Error::at(
                span,
                format!("`{label}` in a `Represent` instance must be defined as a single equation"),
            ));
        }
        let eq = eqs[0];
        if eq.pats.len() == 1 {
            let names = Self::pat_var_names(&eq.pats, eq.span)?;
            Ok((names[0].clone(), eq.body.clone()))
        } else if eq.pats.is_empty() {
            let p = "$_view_arg".to_string();
            let app = ast::Term::App(
                Box::new(eq.body.clone()),
                vec![ast::Term::Var(ast::VarPath {
                    quals: Vec::new(),
                    name: ast::Name::new(p.clone(), eq.span),
                })],
                eq.span,
            );
            Ok((p, app))
        } else {
            Err(Error::at(
                eq.span,
                format!("`{label}` in a `Represent` instance takes 1 argument"),
            ))
        }
    }

    #[crate::grows_stack]
    fn subst_ast_term(t: &ast::Term, env: &HashMap<String, ast::Term>) -> ast::Term {
        match t {
            ast::Term::Var(vp) if vp.quals.is_empty() => {
                if let Some(rep) = env.get(&vp.name.text) {
                    rep.clone()
                } else {
                    t.clone()
                }
            }
            ast::Term::App(f, args, sp) => ast::Term::App(
                Box::new(Self::subst_ast_term(f, env)),
                args.iter().map(|a| Self::subst_ast_term(a, env)).collect(),
                *sp,
            ),
            ast::Term::Lam(pats, body, sp) => {
                let mut sub = env.clone();
                for p in pats {
                    Self::remove_pat_vars(p, &mut sub);
                }
                ast::Term::Lam(pats.clone(), Box::new(Self::subst_ast_term(body, &sub)), *sp)
            }
            ast::Term::Case(scrut, alts, sp) => {
                let s = Box::new(Self::subst_ast_term(scrut, env));
                let new_alts = alts
                    .iter()
                    .map(|a| match a {
                        ast::Alt::Arm(a) => {
                            let mut sub = env.clone();
                            Self::remove_pat_vars(&a.pat, &mut sub);
                            ast::Alt::Arm(ast::AltArm {
                                attrs: a.attrs.clone(),
                                pat: a.pat.clone(),
                                guard: a.guard.as_ref().map(|g| Self::subst_ast_term(g, &sub)),
                                guard_attrs: a.guard_attrs.clone(),
                                body: Self::subst_ast_term(&a.body, &sub),
                                span: a.span,
                            })
                        }
                        ast::Alt::Splice(tm, sp) => {
                            ast::Alt::Splice(Box::new(Self::subst_ast_term(tm, env)), *sp)
                        }
                    })
                    .collect();
                ast::Term::Case(s, new_alts, *sp)
            }
            ast::Term::If {
                cond,
                then,
                els,
                cond_attrs,
                then_attrs,
                else_attrs,
                span,
            } => ast::Term::If {
                cond: Box::new(Self::subst_ast_term(cond, env)),
                then: Box::new(Self::subst_ast_term(then, env)),
                els: Box::new(Self::subst_ast_term(els, env)),
                cond_attrs: cond_attrs.clone(),
                then_attrs: then_attrs.clone(),
                else_attrs: else_attrs.clone(),
                span: *span,
            },
            ast::Term::Tuple(es, sp) => ast::Term::Tuple(
                es.iter().map(|e| Self::subst_ast_term(e, env)).collect(),
                *sp,
            ),
            ast::Term::Let(decls, body, sp) => {
                let mut sub = env.clone();
                let mut new_decls = Vec::new();
                for d in decls {
                    match d {
                        ast::LocalDecl::Bind { pat, body: b, span } => {
                            let nb = Self::subst_ast_term(b, &sub);
                            Self::remove_pat_vars(pat, &mut sub);
                            new_decls.push(ast::LocalDecl::Bind {
                                pat: pat.clone(),
                                body: nb,
                                span: *span,
                            });
                        }
                        other => new_decls.push(other.clone()),
                    }
                }
                ast::Term::Let(new_decls, Box::new(Self::subst_ast_term(body, &sub)), *sp)
            }
            ast::Term::Proj(e, f, sp) => {
                ast::Term::Proj(Box::new(Self::subst_ast_term(e, env)), f.clone(), *sp)
            }
            ast::Term::Ann(e, ty, sp) => {
                ast::Term::Ann(Box::new(Self::subst_ast_term(e, env)), ty.clone(), *sp)
            }
            other => other.clone(),
        }
    }

    #[crate::grows_stack]
    fn remove_pat_vars(p: &ast::Pat, env: &mut HashMap<String, ast::Term>) {
        match p {
            ast::Pat::Var(n, _) => {
                env.remove(&n.text);
            }
            ast::Pat::Con(_, ps, _) | ast::Pat::Tuple(ps, _) | ast::Pat::List(ps, _) => {
                for sub in ps {
                    Self::remove_pat_vars(sub, env);
                }
            }
            ast::Pat::As(n, sub, _) => {
                env.remove(&n.text);
                Self::remove_pat_vars(sub, env);
            }
            ast::Pat::Record { fields, .. } => {
                for f in fields {
                    match f {
                        ast::PatRecordField::Field(_, Some(p)) => Self::remove_pat_vars(p, env),
                        ast::PatRecordField::Field(fname, None) => {
                            env.remove(&fname.text);
                        }
                        ast::PatRecordField::Splice(..) => {}
                    }
                }
            }
            _ => {}
        }
    }

    /// Replace every view constructor leaf (`Nil`, `Cons b bs`, ...) in the
    /// result positions of `view`'s body with the corresponding builder body.
    #[crate::grows_stack]
    fn reconstruct_view_ast(
        t: &ast::Term,
        info: &RepresentInfo,
        builders: &HashMap<String, &ast::ReprBuilder>,
        span: ast::Span,
    ) -> ast::Term {
        match t {
            ast::Term::Con(cp) if cp.segments.len() == 1 => {
                let cname = &cp.segments[0].text;
                if let Some(b) = builders.get(cname) {
                    if b.pats.is_empty() {
                        return b.body.clone();
                    }
                }
                t.clone()
            }
            ast::Term::App(f, args, _) => {
                if let ast::Term::Con(cp) = f.as_ref() {
                    if cp.segments.len() == 1 {
                        let cname = &cp.segments[0].text;
                        if let Some(b) = builders.get(cname) {
                            if b.pats.len() == args.len() {
                                if let Ok(pnames) = Self::pat_var_names(&b.pats, b.span) {
                                    let mut sub = HashMap::new();
                                    for (pn, arg) in pnames.into_iter().zip(args) {
                                        sub.insert(pn, arg.clone());
                                    }
                                    return Self::subst_ast_term(&b.body, &sub);
                                }
                            }
                        }
                    }
                }
                t.clone()
            }
            ast::Term::Case(scrut, alts, sp) => ast::Term::Case(
                scrut.clone(),
                alts.iter()
                    .map(|a| match a {
                        ast::Alt::Arm(a) => ast::Alt::Arm(ast::AltArm {
                            attrs: a.attrs.clone(),
                            pat: a.pat.clone(),
                            guard: a.guard.clone(),
                            guard_attrs: a.guard_attrs.clone(),
                            body: Self::reconstruct_view_ast(&a.body, info, builders, span),
                            span: a.span,
                        }),
                        ast::Alt::Splice(tm, sp) => ast::Alt::Splice(
                            Box::new(Self::reconstruct_view_ast(tm, info, builders, span)),
                            *sp,
                        ),
                    })
                    .collect(),
                *sp,
            ),
            ast::Term::If {
                cond,
                then,
                els,
                cond_attrs,
                then_attrs,
                else_attrs,
                span: sp,
            } => ast::Term::If {
                cond: cond.clone(),
                then: Box::new(Self::reconstruct_view_ast(then, info, builders, span)),
                els: Box::new(Self::reconstruct_view_ast(els, info, builders, span)),
                cond_attrs: cond_attrs.clone(),
                then_attrs: then_attrs.clone(),
                else_attrs: else_attrs.clone(),
                span: *sp,
            },
            ast::Term::Let(decls, body, sp) => ast::Term::Let(
                decls.clone(),
                Box::new(Self::reconstruct_view_ast(body, info, builders, span)),
                *sp,
            ),
            other => other.clone(),
        }
    }

    #[crate::grows_stack]
    fn flatten_ast_app<'a>(t: &'a ast::Term, args: &mut Vec<&'a ast::Term>) -> &'a ast::Term {
        match t {
            ast::Term::App(f, a, _) => {
                let head = Self::flatten_ast_app(f, args);
                for x in a {
                    args.push(x);
                }
                head
            }
            other => other,
        }
    }

    /// Structurally compare two AST terms up to currying and alpha-renaming.
    #[crate::grows_stack]
    fn ast_term_eq(a: &ast::Term, b: &ast::Term) -> bool {
        if matches!(a, ast::Term::App(..)) || matches!(b, ast::Term::App(..)) {
            let mut a_args = Vec::new();
            let mut b_args = Vec::new();
            let a_head = Self::flatten_ast_app(a, &mut a_args);
            let b_head = Self::flatten_ast_app(b, &mut b_args);
            return a_args.len() == b_args.len()
                && Self::ast_term_eq(a_head, b_head)
                && a_args
                    .iter()
                    .zip(&b_args)
                    .all(|(x, y)| Self::ast_term_eq(x, y));
        }
        match (a, b) {
            (ast::Term::Var(x), ast::Term::Var(y)) => {
                x.name.text == y.name.text
                    && (x.quals.is_empty()
                        || y.quals.is_empty()
                        || (x.quals.len() == y.quals.len()
                            && x.quals.iter().zip(&y.quals).all(|(p, q)| p.text == q.text)))
            }
            (ast::Term::Con(x), ast::Term::Con(y)) => x.parts().last() == y.parts().last(),
            (ast::Term::Int(x, _), ast::Term::Int(y, _)) => x == y,
            (ast::Term::Str(x, _), ast::Term::Str(y, _)) => x == y,
            (ast::Term::Char(x, _), ast::Term::Char(y, _)) => x == y,
            (ast::Term::Unit(_), ast::Term::Unit(_)) => true,
            (ast::Term::Tuple(xs, _), ast::Term::Tuple(ys, _)) => {
                xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| Self::ast_term_eq(x, y))
            }
            (ast::Term::Proj(e1, f1, _), ast::Term::Proj(e2, f2, _)) => {
                f1.text == f2.text && Self::ast_term_eq(e1, e2)
            }
            (ast::Term::Case(s1, alts1, _), ast::Term::Case(s2, alts2, _)) => {
                Self::ast_term_eq(s1, s2)
                    && alts1.len() == alts2.len()
                    && alts1.iter().zip(alts2).all(|(x, y)| match (x, y) {
                        (ast::Alt::Arm(ax), ast::Alt::Arm(ay)) => Self::ast_term_eq(&ax.body, &ay.body),
                        (ast::Alt::Splice(tx, _), ast::Alt::Splice(ty, _)) => Self::ast_term_eq(tx, ty),
                        _ => false,
                    })
            }
            (ast::Term::If { cond: c1, then: t1, els: e1, .. }, ast::Term::If { cond: c2, then: t2, els: e2, .. }) => {
                Self::ast_term_eq(c1, c2) && Self::ast_term_eq(t1, t2) && Self::ast_term_eq(e1, e2)
            }
            _ => false,
        }
    }

    /// Rewrite occurrences of `from` -> `to` inside `term` (one-step congruence).
    #[crate::grows_stack]
    fn ast_rewrite(term: &ast::Term, from: &ast::Term, to: &ast::Term) -> ast::Term {
        if Self::ast_term_eq(term, from) {
            return to.clone();
        }
        match term {
            ast::Term::App(f, args, sp) => ast::Term::App(
                Box::new(Self::ast_rewrite(f, from, to)),
                args.iter().map(|a| Self::ast_rewrite(a, from, to)).collect(),
                *sp,
            ),
            ast::Term::Case(s, alts, sp) => ast::Term::Case(
                Box::new(Self::ast_rewrite(s, from, to)),
                alts.iter()
                    .map(|a| match a {
                        ast::Alt::Arm(a) => ast::Alt::Arm(ast::AltArm {
                            attrs: a.attrs.clone(),
                            pat: a.pat.clone(),
                            guard: a.guard.as_ref().map(|g| Self::ast_rewrite(g, from, to)),
                            guard_attrs: a.guard_attrs.clone(),
                            body: Self::ast_rewrite(&a.body, from, to),
                            span: a.span,
                        }),
                        ast::Alt::Splice(tm, sp) => {
                            ast::Alt::Splice(Box::new(Self::ast_rewrite(tm, from, to)), *sp)
                        }
                    })
                    .collect(),
                *sp,
            ),
            ast::Term::If {
                cond,
                then,
                els,
                cond_attrs,
                then_attrs,
                else_attrs,
                span,
            } => ast::Term::If {
                cond: Box::new(Self::ast_rewrite(cond, from, to)),
                then: Box::new(Self::ast_rewrite(then, from, to)),
                els: Box::new(Self::ast_rewrite(els, from, to)),
                cond_attrs: cond_attrs.clone(),
                then_attrs: then_attrs.clone(),
                else_attrs: else_attrs.clone(),
                span: *span,
            },
            ast::Term::Tuple(es, sp) => ast::Term::Tuple(
                es.iter().map(|e| Self::ast_rewrite(e, from, to)).collect(),
                *sp,
            ),
            ast::Term::Proj(e, f, sp) => {
                ast::Term::Proj(Box::new(Self::ast_rewrite(e, from, to)), f.clone(), *sp)
            }
            other => other.clone(),
        }
    }

    /// Unfold a single-equation top-level function call once without reducing its body.
    fn ast_unfold_head(&self, term: &ast::Term) -> ast::Term {
        let mut args = Vec::new();
        let head = Self::flatten_ast_app(term, &mut args);
        if let ast::Term::Var(vp) = head {
            if let Ok(v) = self.resolve_var(vp, vp.span()) {
                let eqs: Vec<&Arc<ast::Equation>> = self
                    .top_eqs
                    .iter()
                    .filter(|(m, n, _)| m == &v.module && n == &v.name)
                    .map(|(_, _, e)| e)
                    .collect();
                if eqs.len() == 1 && eqs[0].pats.len() == args.len() && eqs[0].guard.is_none() {
                    let mut sub = HashMap::new();
                    let mut ok = true;
                    for (pat, arg) in eqs[0].pats.iter().zip(&args) {
                        if let Some(b) = Self::match_ast_pat(pat, arg) {
                            sub.extend(b);
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        return Self::subst_ast_term(&eqs[0].body, &sub);
                    }
                }
            }
        }
        term.clone()
    }

    /// Perform beta/case-iota/if-reduction on an AST term (and unfold simple
    /// single-equation pure top-level definitions up to `fuel` steps).
    #[crate::grows_stack]
    fn ast_reduce(&self, term: &ast::Term, fuel: usize) -> ast::Term {
        if fuel == 0 {
            return term.clone();
        }
        match term {
            ast::Term::Case(scrut, alts, sp) => {
                let s = self.ast_reduce(scrut, fuel - 1);
                for alt in alts {
                    if let ast::Alt::Arm(arm) = alt {
                        if let Some(bindings) = Self::match_ast_pat(&arm.pat, &s) {
                            let body = Self::subst_ast_term(&arm.body, &bindings);
                            return self.ast_reduce(&body, fuel - 1);
                        }
                    }
                }
                ast::Term::Case(Box::new(s), alts.clone(), *sp)
            }
            ast::Term::If { cond, then, els, .. } => {
                let c = self.ast_reduce(cond, fuel - 1);
                match &c {
                    ast::Term::Con(cp) if cp.parts() == ["True"] => self.ast_reduce(then, fuel - 1),
                    ast::Term::Con(cp) if cp.parts() == ["False"] => self.ast_reduce(els, fuel - 1),
                    _ => term.clone(),
                }
            }
            ast::Term::App(f, args, sp) => {
                let f_red = self.ast_reduce(f, fuel - 1);
                let args_red: Vec<ast::Term> = args
                    .iter()
                    .map(|a| self.ast_reduce(a, fuel - 1))
                    .collect();
                // Try unfolding a single-equation pure function from `top_eqs`.
                if let ast::Term::Var(vp) = &f_red {
                    if let Ok(v) = self.resolve_var(vp, vp.span()) {
                        let eqs: Vec<&Arc<ast::Equation>> = self
                            .top_eqs
                            .iter()
                            .filter(|(m, n, _)| m == &v.module && n == &v.name)
                            .map(|(_, _, e)| e)
                            .collect();
                        if eqs.len() == 1 && eqs[0].pats.len() == args_red.len() && eqs[0].guard.is_none() {
                            let mut sub = HashMap::new();
                            let mut ok = true;
                            for (pat, arg) in eqs[0].pats.iter().zip(&args_red) {
                                if let Some(b) = Self::match_ast_pat(pat, arg) {
                                    sub.extend(b);
                                } else {
                                    ok = false;
                                    break;
                                }
                            }
                            if ok {
                                let unfolded = Self::subst_ast_term(&eqs[0].body, &sub);
                                return self.ast_reduce(&unfolded, fuel - 1);
                            }
                        }
                    }
                }
                ast::Term::App(Box::new(f_red), args_red, *sp)
            }
            ast::Term::Var(vp) => {
                if let Ok(v) = self.resolve_var(vp, vp.span()) {
                    let eqs: Vec<&Arc<ast::Equation>> = self
                        .top_eqs
                        .iter()
                        .filter(|(m, n, _)| m == &v.module && n == &v.name)
                        .map(|(_, _, e)| e)
                        .collect();
                    if eqs.len() == 1 && eqs[0].pats.is_empty() && eqs[0].guard.is_none() {
                        return self.ast_reduce(&eqs[0].body, fuel - 1);
                    }
                }
                term.clone()
            }
            ast::Term::Tuple(es, sp) => ast::Term::Tuple(
                es.iter().map(|e| self.ast_reduce(e, fuel - 1)).collect(),
                *sp,
            ),
            other => other.clone(),
        }
    }

    #[crate::grows_stack]
    fn match_ast_pat(pat: &ast::Pat, term: &ast::Term) -> Option<HashMap<String, ast::Term>> {
        match pat {
            ast::Pat::Wild(_) => Some(HashMap::new()),
            ast::Pat::Var(n, _) => {
                let mut m = HashMap::new();
                m.insert(n.text.clone(), term.clone());
                Some(m)
            }
            ast::Pat::Tuple(ps, _) => {
                let ast::Term::Tuple(ts, _) = term else {
                    return None;
                };
                if ps.len() != ts.len() {
                    return None;
                }
                let mut m = HashMap::new();
                for (p, t) in ps.iter().zip(ts) {
                    m.extend(Self::match_ast_pat(p, t)?);
                }
                Some(m)
            }
            ast::Pat::Con(cp, ps, _) => match term {
                ast::Term::Con(tp) if ps.is_empty() && cp.parts().last() == tp.parts().last() => {
                    Some(HashMap::new())
                }
                ast::Term::App(..) => {
                    let mut args = Vec::new();
                    let head = Self::flatten_ast_app(term, &mut args);
                    let ast::Term::Con(tp) = head else {
                        return None;
                    };
                    if cp.parts().last() != tp.parts().last() || ps.len() != args.len() {
                        return None;
                    }
                    let mut m = HashMap::new();
                    for (p, a) in ps.iter().zip(args) {
                        m.extend(Self::match_ast_pat(p, a)?);
                    }
                    Some(m)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Convert a checked `ITerm` back to an approximate AST term for congruence
    /// matching against `view` / `reconstruct` bodies.
    #[crate::grows_stack]
    fn iterm_to_ast(it: &ITerm, env: &Env, span: ast::Span) -> Option<ast::Term> {
        match it {
            ITerm::Var(v) => Some(ast::Term::Var(ast::VarPath {
                quals: Vec::new(),
                name: ast::Name::new(v.to_string(), span),
            })),
            ITerm::LocalValue(lid) => {
                let name = env
                    .locals
                    .iter()
                    .rev()
                    .find(|(_, l, _)| l == lid)
                    .map(|(n, _, _)| n.clone())?;
                Some(ast::Term::Var(ast::VarPath {
                    quals: Vec::new(),
                    name: ast::Name::new(name, span),
                }))
            }
            ITerm::Num(n) => Some(ast::Term::Int(n.to_string(), span)),
            ITerm::Fn(name) => {
                let stripped = name
                    .strip_prefix("ctor:")
                    .or_else(|| name.strip_prefix(crate::promote::PROMOTED_FN_PREFIX))
                    .or_else(|| name.strip_prefix(crate::promote::PROMOTED_FNREF_PREFIX))
                    .unwrap_or(name);
                let bare = stripped.rsplit('.').next().unwrap_or(stripped).to_string();
                if bare.chars().next().is_some_and(|c| c.is_uppercase()) {
                    Some(ast::Term::Con(ast::ConPath {
                        segments: vec![ast::Name::new(bare, span)],
                    }))
                } else {
                    Some(ast::Term::Var(ast::VarPath {
                        quals: Vec::new(),
                        name: ast::Name::new(bare, span),
                    }))
                }
            }
            ITerm::Inst(inst) => match &inst.head {
                IndexHead::Function(s) => {
                    let head = Self::iterm_to_ast(&ITerm::Fn(s.as_str().into()), env, span)?;
                    let rvals: Vec<&ITerm> = inst.runtime_values().map(|(v, _)| v).collect();
                    if rvals.is_empty() {
                        Some(head)
                    } else {
                        let as_ast: Option<Vec<_>> =
                            rvals.into_iter().map(|a| Self::iterm_to_ast(a, env, span)).collect();
                        Some(ast::Term::App(Box::new(head), as_ast?, span))
                    }
                }
                _ => None,
            },
            ITerm::App(f, args) => {
                if let ITerm::Fn(name) = f.as_ref() {
                    if name.as_str() == "Tuple" || name.starts_with("Tuple") {
                        let as_ast: Option<Vec<_>> =
                            args.iter().map(|a| Self::iterm_to_ast(a, env, span)).collect();
                        return Some(ast::Term::Tuple(as_ast?, span));
                    }
                }
                let f_ast = Self::iterm_to_ast(f, env, span)?;
                let as_ast: Option<Vec<_>> =
                    args.iter().map(|a| Self::iterm_to_ast(a, env, span)).collect();
                Some(ast::Term::App(Box::new(f_ast), as_ast?, span))
            }
            ITerm::TyFamily(name, args) => {
                let stripped = name
                    .as_str()
                    .strip_prefix(crate::promote::PROMOTED_FN_PREFIX)
                    .unwrap_or(name.as_str());
                let head = Self::iterm_to_ast(&ITerm::Fn(stripped.into()), env, span)?;
                if args.is_empty() {
                    Some(head)
                } else {
                    let mut ast_args = Vec::with_capacity(args.len());
                    for a in args {
                        let arg_ast = match a {
                            Ty::Idx(it) => Self::iterm_to_ast(it, env, span)?,
                            Ty::Param(p) => ast::Term::Var(ast::VarPath {
                                quals: Vec::new(),
                                name: ast::Name::new(p.to_string(), span),
                            }),
                            Ty::Adt(n, sub) => Self::iterm_to_ast(
                                &ITerm::TyFamily(n.clone(), sub.clone()),
                                env,
                                span,
                            )?,
                            _ => return None,
                        };
                        ast_args.push(arg_ast);
                    }
                    Some(ast::Term::App(Box::new(head), ast_args, span))
                }
            }
            _ => None,
        }
    }

    /// Check a `justify` clause (`justify Nil = ...`, `justify Cons b bs = ...`,
    /// or `justify view xs = ...`) proving `Eq lhs_ast rhs_ast`.
    #[crate::grows_stack]
    fn check_repr_justify_clause(
        &mut self,
        info: &RepresentInfo,
        binders: &[(String, Ty)],
        lhs_ast: &ast::Term,
        rhs_ast: &ast::Term,
        proof: &ast::Term,
        eq_ty: &Ty,
        span: ast::Span,
        label: &str,
    ) -> Result<()> {
        let saved_wants = std::mem::take(&mut self.wants);
        let saved_logical = self.current_logical.clone();
        let saved_pending_refs_len = self.pending_refs.len();
        if self.current_logical.is_none() {
            self.current_logical = Some((self.current_module.clone(), "<represent justify>".into()));
        }
        let res = self.check_repr_justify_clause_inner(
            info, binders, lhs_ast, rhs_ast, proof, eq_ty, span, label,
        );
        self.pending_refs.truncate(saved_pending_refs_len);
        self.current_logical = saved_logical;
        self.wants = saved_wants;
        res
    }

    #[allow(clippy::too_many_arguments)]
    #[crate::grows_stack]
    fn check_repr_justify_clause_inner(
        &mut self,
        info: &RepresentInfo,
        binders: &[(String, Ty)],
        lhs_ast: &ast::Term,
        rhs_ast: &ast::Term,
        proof: &ast::Term,
        eq_ty: &Ty,
        span: ast::Span,
        label: &str,
    ) -> Result<()> {
        let mut env = Env::default();
        let dict_local = self.fresh_local();
        env.dicts.push((
            dict_local,
            ClassApp {
                class: "Represent".into(),
                args: vec![info.target_ty.clone(), info.carrier_ty.clone()],
            },
        ));
        for (name, ty) in binders {
            let l = self.fresh_local();
            self.note_local_ty(l, ty);
            env.locals.push((name.clone(), l, Scheme::mono(ty.clone())));
        }
        // Check that both sides typecheck cleanly at `eq_ty`.
        let _ = self.check(&mut env, lhs_ast, eq_ty)?;
        let _ = self.check(&mut env, rhs_ast, eq_ty)?;

        // Case 1: `justify refl` — definitional / beta-iota reduction!
        if matches!(proof, ast::Term::Var(vp) if vp.quals.is_empty() && vp.name.text == "refl") {
            let l_red = self.ast_reduce(lhs_ast, 16);
            let r_red = self.ast_reduce(rhs_ast, 16);
            if Self::ast_term_eq(&l_red, &r_red) {
                return Ok(());
            }
            // Also try kernel index normalization.
            if let (Ok(li), Ok(ri)) = (
                self.checked_term_index(lhs_ast, &env, Some(eq_ty)),
                self.checked_term_index(rhs_ast, &env, Some(eq_ty)),
            ) {
                let eq = PTerm::Eq(Box::new(li), Box::new(ri));
                if self.check_proof(&mut env, proof, &eq).is_ok() {
                    return Ok(());
                }
            }
            return Err(Error::at(
                span,
                format!(
                    "{label}: `refl` does not prove the isomorphism equation (LHS did not reduce to RHS)"
                ),
            ));
        }

        // Case 2: Law citation (`Sig.law args...`) or general proof term.
        let head: &ast::Term = match proof {
            ast::Term::App(f, _, _) => f,
            other => other,
        };
        let mut cited_assumption: Option<String> = None;
        let proved_prop: PTerm = if let ast::Term::Var(p) = head {
            if let Ok(v) = self.resolve_var(p, p.span()) {
                if matches!(v.kind, ValueKind::Method { .. } | ValueKind::Law) {
                    cited_assumption = Some(format!("{}.{}", v.module, v.name));
                    self.extract_law_prop(&mut env, proof, &v, span)?
                } else if self.logical.contains(&(v.module.clone(), v.name.clone())) {
                    self.extract_law_prop(&mut env, proof, &v, span)?
                } else {
                    let (_, pty) = self.infer(&mut env, proof)?;
                    match self.uni.zonk(&pty) {
                        Ty::Prp(pr) => *pr,
                        other => {
                            return Err(Error::at(
                                span,
                                crate::diagnostic!(
                                    "{label}: justification must prove an `Eq` proposition, got {}",
                                    other
                                ),
                            ))
                        }
                    }
                }
            } else {
                let (_, pty) = self.infer(&mut env, proof)?;
                match self.uni.zonk(&pty) {
                    Ty::Prp(pr) => *pr,
                    other => {
                        return Err(Error::at(
                            span,
                            crate::diagnostic!(
                                "{label}: justification must prove an `Eq` proposition, got {}",
                                other
                            ),
                        ))
                    }
                }
            }
        } else {
            let (_, pty) = self.infer(&mut env, proof)?;
            match self.uni.zonk(&pty) {
                Ty::Prp(pr) => *pr,
                other => {
                    return Err(Error::at(
                        span,
                        crate::diagnostic!(
                            "{label}: justification must prove an `Eq` proposition, got {}",
                            other
                        ),
                    ))
                }
            }
        };

        let PTerm::Eq(e1, e2) = self.uni.resolve_prop(&proved_prop) else {
            return Err(Error::at(
                span,
                format!("{label}: justification must establish an `Eq` equation"),
            ));
        };

        // 2a. Direct index-level match (either orientation).
        if let (Ok(li), Ok(ri)) = (
            self.checked_term_index(lhs_ast, &env, Some(eq_ty)),
            self.checked_term_index(rhs_ast, &env, Some(eq_ty)),
        ) {
            let direct_fwd = self.uni.unify_prop(
                &PTerm::Eq(e1.clone(), e2.clone()),
                &PTerm::Eq(Box::new(li.clone()), Box::new(ri.clone())),
            );
            let direct_rev = if direct_fwd.is_err() {
                self.uni.unify_prop(
                    &PTerm::Eq(e2.clone(), e1.clone()),
                    &PTerm::Eq(Box::new(li), Box::new(ri)),
                )
            } else {
                Ok(())
            };
            if direct_fwd.is_ok() || direct_rev.is_ok() {
                if let Some(a) = cited_assumption {
                    if !self.repr_assumptions.contains(&a) {
                        self.repr_assumptions.push(a);
                    }
                }
                return Ok(());
            }
        }

        // 2b. Congruence + case-iota reduction: rewrite `e1 -> e2` (or `e2 -> e1`)
        //     inside `lhs_ast` and reduce! Also try unfolding a single-equation
        //     helper named on `from` (e.g. `bit-list-reconstruct xs`).
        if let (Some(a1), Some(a2)) = (
            Self::iterm_to_ast(&e1, &env, span),
            Self::iterm_to_ast(&e2, &env, span),
        ) {
            let r_red = self.ast_reduce(rhs_ast, 16);
            let l_pre = self.ast_reduce(lhs_ast, 8);
            let a1_one = self.ast_unfold_head(&a1);
            let a2_one = self.ast_unfold_head(&a2);
            let a1_unfold = self.ast_reduce(&a1, 4);
            let a2_unfold = self.ast_reduce(&a2, 4);
            for (from, to) in [
                (&a1, &a2),
                (&a2, &a1),
                (&a1_one, &a2),
                (&a2_one, &a1),
                (&a1_unfold, &a2),
                (&a2_unfold, &a1),
                (&a1_unfold, &a2_unfold),
                (&a2_unfold, &a1_unfold),
            ] {
                let rw1 = Self::ast_rewrite(lhs_ast, from, to);
                let red1 = self.ast_reduce(&rw1, 16);
                if Self::ast_term_eq(&red1, &r_red) {
                    if let Some(a) = cited_assumption {
                        if !self.repr_assumptions.contains(&a) {
                            self.repr_assumptions.push(a);
                        }
                    }
                    return Ok(());
                }
                let rw2 = Self::ast_rewrite(&l_pre, from, to);
                let red2 = self.ast_reduce(&rw2, 16);
                if Self::ast_term_eq(&red2, &r_red) {
                    if let Some(a) = cited_assumption {
                        if !self.repr_assumptions.contains(&a) {
                            self.repr_assumptions.push(a);
                        }
                    }
                    return Ok(());
                }
            }
        }

        Err(Error::at(
            span,
            format!(
                "{label}: the justification proves `Eq {e1} {e2}`, which does not establish the required isomorphism equation"
            ),
        ))
    }

    /// Instantiate a cited law (`Sig.law args...`) and extract its `PTerm`.
    #[crate::grows_stack]
    fn extract_law_prop(
        &mut self,
        env: &mut Env,
        tm: &ast::Term,
        v: &ValueInfo,
        span: ast::Span,
    ) -> Result<PTerm> {
        let args: Vec<ast::Term> = match tm {
            ast::Term::App(_, args, _) => args.clone(),
            _ => Vec::new(),
        };
        let (mut ty, _context, _) = self.instantiate(&v.scheme);
        for a in &args {
            let zt = self.uni.zonk(&ty);
            let (var, dom, cod) = match zt {
                Ty::Fun(d, _, _, c) => (String::from("$"), *d, *c),
                Ty::Pi { var, dom, cod, .. } => (var.to_string(), *dom, *cod),
                other => {
                    return Err(Error::at(
                        a.span(),
                        crate::diagnostic!(
                            "the justification takes no further arguments (remaining type {})",
                            other
                        ),
                    ))
                }
            };
            self.check(env, a, &dom)?;
            let subst = self.checked_term_index(a, env, Some(&self.uni.zonk(&dom)))?;
            let mut smap = HashMap::new();
            smap.insert(var.clone(), Ty::Idx(Box::new(subst.clone())));
            ty = Checker::subst_ty(&cod, &smap).subst_idx(&var, &subst);
        }
        // Support point-free law citation (`specialize f = fast justify Sig.law`):
        // if no explicit arguments were written, apply the binders in `env.locals`.
        if args.is_empty() && !env.locals.is_empty() {
            let mut local_iter = env.locals.iter();
            while matches!(self.uni.zonk(&ty), Ty::Fun(..) | Ty::Pi { .. }) {
                let Some((_, lid, lscheme)) = local_iter.next() else {
                    break;
                };
                let zt = self.uni.zonk(&ty);
                let (var, dom, cod) = match zt {
                    Ty::Fun(d, _, _, c) => (String::from("$"), *d, *c),
                    Ty::Pi { var, dom, cod, .. } => (var.to_string(), *dom, *cod),
                    _ => break,
                };
                self.uni
                    .unify(&lscheme.ty, &dom)
                    .map_err(|m| Error::at(span, m))?;
                let subst = ITerm::LocalValue(*lid);
                let mut smap = HashMap::new();
                smap.insert(var.clone(), Ty::Idx(Box::new(subst.clone())));
                ty = Checker::subst_ty(&cod, &smap).subst_idx(&var, &subst);
            }
        }
        match self.uni.zonk(&ty) {
            Ty::Prp(p) => Ok(*p),
            other => Err(Error::at(
                span,
                crate::diagnostic!(
                    "the justification must state a proposition, but has type {}",
                    other
                ),
            )),
        }
    }

    /// Check the mandatory `justify` clause on `specialize f = fast justify pf`.
    #[allow(clippy::too_many_arguments)]
    #[crate::grows_stack]
    fn check_specialize_justify(
        &mut self,
        info: &RepresentInfo,
        spec: &ast::ReprSpecialize,
        source_params: &[Ty],
        fast_params: &[Ty],
        source_ret: &Ty,
        fast_ret: &Ty,
        param_is_target: &[bool],
        result_is_target: bool,
        justify_tm: &ast::Term,
    ) -> Result<()> {
        let span = spec.span;
        let label = format!(
            "`specialize {}` in `Represent` instance `{}`",
            spec.target.name.text, info.name
        );
        // Determine argument binder names: either from `spec.pats` or fresh `$s0..`.
        let binder_names: Vec<String> = if spec.pats.len() == fast_params.len() {
            Self::pat_var_names(&spec.pats, span)?
        } else {
            (0..fast_params.len()).map(|i| format!("$s{i}")).collect()
        };
        // Fast-path term applied to binder_names (if point-free, apply `spec.rhs`).
        let fast_app = |names: &[String]| -> ast::Term {
            if spec.pats.len() == fast_params.len() {
                spec.rhs.clone()
            } else if names.is_empty() {
                spec.rhs.clone()
            } else {
                ast::Term::App(
                    Box::new(spec.rhs.clone()),
                    names
                        .iter()
                        .map(|n| {
                            ast::Term::Var(ast::VarPath {
                                quals: Vec::new(),
                                name: ast::Name::new(n.clone(), span),
                            })
                        })
                        .collect(),
                    span,
                )
            }
        };
        let wrap_call = |fname: &str, arg: ast::Term| -> ast::Term {
            ast::Term::App(
                Box::new(ast::Term::Var(ast::VarPath {
                    quals: Vec::new(),
                    name: ast::Name::new(fname.to_string(), span),
                })),
                vec![arg],
                span,
            )
        };
        // Build BOTH canonical equations:
        // (A) Carrier-quantified: Eq (target_fn (represent-from? x_i)...) (represent-from? (fast x_i...))
        let mut carrier_env = Env::default();
        let mut carrier_binders = Vec::new();
        for (nm, ty) in binder_names.iter().zip(fast_params) {
            let l = self.fresh_local();
            self.note_local_ty(l, ty);
            carrier_env.locals.push((nm.clone(), l, Scheme::mono(ty.clone())));
            carrier_binders.push((nm.clone(), ty.clone()));
        }
        let orig_args_c: Vec<ast::Term> = binder_names
            .iter()
            .zip(param_is_target)
            .map(|(nm, is_t)| {
                let v = ast::Term::Var(ast::VarPath {
                    quals: Vec::new(),
                    name: ast::Name::new(nm.clone(), span),
                });
                if *is_t { wrap_call("represent-from", v) } else { v }
            })
            .collect();
        let orig_head = ast::Term::Var(spec.target.clone());
        let lhs_c = if orig_args_c.is_empty() {
            orig_head.clone()
        } else {
            ast::Term::App(Box::new(orig_head.clone()), orig_args_c, span)
        };
        let raw_fast_c = fast_app(&binder_names);
        let rhs_c = if result_is_target {
            wrap_call("represent-from", raw_fast_c)
        } else {
            raw_fast_c
        };

        // (B) Source-quantified: Eq (represent-to? (target_fn y_i...)) (fast (represent-to? y_i)...)
        let mut source_env = Env::default();
        let mut source_binders = Vec::new();
        for (nm, ty) in binder_names.iter().zip(source_params) {
            let l = self.fresh_local();
            self.note_local_ty(l, ty);
            source_env.locals.push((nm.clone(), l, Scheme::mono(ty.clone())));
            source_binders.push((nm.clone(), ty.clone()));
        }
        let orig_args_s: Vec<ast::Term> = binder_names
            .iter()
            .map(|nm| {
                ast::Term::Var(ast::VarPath {
                    quals: Vec::new(),
                    name: ast::Name::new(nm.clone(), span),
                })
            })
            .collect();
        let raw_orig_s = if orig_args_s.is_empty() {
            orig_head
        } else {
            ast::Term::App(Box::new(orig_head), orig_args_s, span)
        };
        let lhs_s = if result_is_target {
            wrap_call("represent-to", raw_orig_s)
        } else {
            raw_orig_s
        };
        let fast_args_s: Vec<ast::Term> = binder_names
            .iter()
            .zip(param_is_target)
            .map(|(nm, is_t)| {
                let v = ast::Term::Var(ast::VarPath {
                    quals: Vec::new(),
                    name: ast::Name::new(nm.clone(), span),
                });
                if *is_t { wrap_call("represent-to", v) } else { v }
            })
            .collect();
        let rhs_s = if spec.pats.len() == fast_params.len() {
            let mut sub = HashMap::new();
            for (nm, arg) in binder_names.iter().zip(fast_args_s) {
                sub.insert(nm.clone(), arg);
            }
            Self::subst_ast_term(&spec.rhs, &sub)
        } else if fast_args_s.is_empty() {
            spec.rhs.clone()
        } else {
            ast::Term::App(Box::new(spec.rhs.clone()), fast_args_s, span)
        };

        // Auto-apply point-free justification if the user wrote `justify Sig.law`
        // (with fewer explicit arguments than `fast_params.len()`).
        let apply_pointfree = |jtm: &ast::Term, names: &[String]| -> ast::Term {
            if names.is_empty() {
                return jtm.clone();
            }
            if matches!(jtm, ast::Term::Var(vp) if vp.quals.is_empty() && vp.name.text == "refl") {
                return jtm.clone();
            }
            let extra: Vec<ast::Term> = names
                .iter()
                .map(|n| {
                    ast::Term::Var(ast::VarPath {
                        quals: Vec::new(),
                        name: ast::Name::new(n.clone(), span),
                    })
                })
                .collect();
            match jtm {
                ast::Term::App(h, existing, sp) => {
                    let mut all = existing.clone();
                    all.extend(extra);
                    ast::Term::App(h.clone(), all, *sp)
                }
                other => ast::Term::App(Box::new(other.clone()), extra, span),
            }
        };

        // Try carrier-quantified form first (direct or auto-applied point-free),
        // then source-quantified form (direct or auto-applied point-free).
        let candidates: Vec<(&[(String, Ty)], &ast::Term, &ast::Term, &Ty, ast::Term)> = vec![
            (&carrier_binders, &lhs_c, &rhs_c, source_ret, justify_tm.clone()),
            (&carrier_binders, &lhs_c, &rhs_c, source_ret, apply_pointfree(justify_tm, &binder_names)),
            (&source_binders, &lhs_s, &rhs_s, fast_ret, justify_tm.clone()),
            (&source_binders, &lhs_s, &rhs_s, fast_ret, apply_pointfree(justify_tm, &binder_names)),
        ];
        let mut last_err: Option<Error> = None;
        for (bs, lhs, rhs, eq_ty, pf) in candidates {
            let saved_uni = self.uni.clone_unifier();
            let saved_wants = self.wants.clone();
            let saved_assump_len = self.repr_assumptions.len();
            match self.check_repr_justify_clause(info, bs, lhs, rhs, &pf, eq_ty, span, &label) {
                Ok(()) => return Ok(()),
                Err(e) => {
                    self.uni.set(saved_uni);
                    self.wants = saved_wants;
                    self.repr_assumptions.truncate(saved_assump_len);
                    if last_err.is_none() {
                        last_err = Some(e);
                    }
                }
            }
        }
        Err(last_err.unwrap_or_else(|| {
            Error::at(
                span,
                format!("{label}: justification failed to establish specialization equivalence"),
            )
        }))
    }

    /// Split a function type `A1 -> A2 -> ... -> R` into `([A1, A2, ...], R)`.
    fn split_fun_ty(ty: &Ty) -> (Vec<Ty>, Ty) {
        let mut params = Vec::new();
        let mut cur = ty.clone();
        loop {
            match cur {
                Ty::Fun(a, _, _, b) => {
                    params.push(*a);
                    cur = *b;
                }
                Ty::Pi { dom, cod, .. } => {
                    params.push(*dom);
                    cur = *cod;
                }
                other => return (params, other),
            }
        }
    }

    /// Emit `Inst$proxy_step :: C -> T`, `Inst$inject :: T -> C`, and
    /// `Inst$from_carrier :: C -> T` (wrapping in O(1) lazy 1-step view proxy).
    fn emit_represent_runtime_helpers(&mut self, module: &str, info: &RepresentInfo) -> Result<()> {
        let carrier_class = crate::repr::repr_of(&info.carrier_ty, &[], self, &mut |_| {});
        let target_arg_classes: Vec<Class> = info
            .target_adt_args
            .iter()
            .map(|t| crate::repr::repr_of(t, &[], self, &mut |_| {}))
            .collect();

        // 1. `Inst$proxy_step(c: C) -> T`:
        //    case Inst$view(c) of
        //      K_i f0..fm -> Orig_K_i (wrap_if_rec f0) ... (wrap_if_rec fm)
        let mut step_alts = Vec::with_capacity(info.ctors.len());
        let mut next_loc = 1usize;
        for c in &info.ctors {
            let mut fields = Vec::with_capacity(c.carrier_field_tys.len());
            let mut fclasses = Vec::with_capacity(c.carrier_field_tys.len());
            let mut ctor_args = Vec::with_capacity(c.carrier_field_tys.len());
            for (fty, &is_rec) in c.carrier_field_tys.iter().zip(&c.is_recursive_field) {
                let loc = LocalId(next_loc);
                next_loc += 1;
                let cls = crate::repr::repr_of(fty, &[], self, &mut |_| {});
                fields.push(loc);
                fclasses.push(cls);
                if is_rec {
                    ctor_args.push(Core::App(
                        Box::new(Core::Prim(PrimOp::ViewProxyNew { carrier_class })),
                        vec![
                            Core::Var(loc),
                            Core::Global(info.proxy_step_id.clone(), Vec::new()),
                        ],
                    ));
                } else {
                    ctor_args.push(Core::Var(loc));
                }
            }
            let ctor_head = Core::Ctor(c.orig_ctor_id.clone(), target_arg_classes.clone());
            let arm_body = if ctor_args.is_empty() {
                ctor_head
            } else {
                Core::App(Box::new(ctor_head), ctor_args)
            };
            step_alts.push(CAlt::new(
                CPat::Con {
                    tag: c.tag,
                    fields: fields.into(),
                    classes: (fclasses).into(),
                },
                arm_body,
            ));
        }
        let step_body = Core::Case {
            scrut: Box::new(Core::App(
                Box::new(Core::Global(info.view_fn_id.clone(), Vec::new())),
                vec![Core::Var(LocalId(0))],
            )),
            alts: step_alts,
        };
        self.fns.push(FnDef {
            id: info.proxy_step_id.clone(),
            params: vec!["carrier".into()],
            body: step_body,
            prim: None,
            ctor: None,
            hints: Default::default(),
            meta: crate::core::FnMeta {
                pure: true,
                ..Default::default()
            },
            repr: crate::core::UnitRepr {
                params: vec![carrier_class],
                result: Some(Class::Obj),
                ..Default::default()
            },
        });
        self.register_internal_repr_fn(
            module,
            &info.proxy_step_id,
            Ty::funs(&[info.carrier_ty.clone()], info.target_ty.clone()),
        );

        // 2. `Inst$from_carrier(c: C) -> T`:
        //    ViewProxyNew(c, Inst$proxy_step)
        let from_body = Core::App(
            Box::new(Core::Prim(PrimOp::ViewProxyNew { carrier_class })),
            vec![
                Core::Var(LocalId(0)),
                Core::Global(info.proxy_step_id.clone(), Vec::new()),
            ],
        );
        self.fns.push(FnDef {
            id: info.from_carrier_id.clone(),
            params: vec!["carrier".into()],
            body: from_body,
            prim: None,
            ctor: None,
            hints: Default::default(),
            meta: crate::core::FnMeta {
                pure: true,
                ..Default::default()
            },
            repr: crate::core::UnitRepr {
                params: vec![carrier_class],
                result: Some(Class::Obj),
                ..Default::default()
            },
        });
        self.register_internal_repr_fn(
            module,
            &info.from_carrier_id,
            Ty::funs(&[info.carrier_ty.clone()], info.target_ty.clone()),
        );

        // 3. `Inst$inject(x: T) -> C`:
        //    if ViewProxyIs(x, Inst$proxy_step) then ViewProxyCarrier(x)
        //    else case x of K_i f0..fm -> Inst$ctor_K_i (inject_if_rec f0) ...
        let mut inject_alts = Vec::with_capacity(info.ctors.len());
        let mut next_inj = 1usize;
        for c in &info.ctors {
            let mut fields = Vec::with_capacity(c.orig_field_tys.len());
            let mut fclasses = Vec::with_capacity(c.orig_field_tys.len());
            let mut bargs = Vec::with_capacity(c.orig_field_tys.len());
            for (fty, &is_rec) in c.orig_field_tys.iter().zip(&c.is_recursive_field) {
                let loc = LocalId(next_inj);
                next_inj += 1;
                // NOTE: fields come from an unrepresented source ADT block!
                let cls = if is_rec {
                    Class::Obj
                } else {
                    crate::repr::repr_of(fty, &[], self, &mut |_| {})
                };
                fields.push(loc);
                fclasses.push(cls);
                if is_rec {
                    bargs.push(Core::App(
                        Box::new(Core::Global(info.inject_fn_id.clone(), Vec::new())),
                        vec![Core::Var(loc)],
                    ));
                } else {
                    bargs.push(Core::Var(loc));
                }
            }
            let b_head = Core::Global(c.builder_id.clone(), Vec::new());
            let arm_body = if bargs.is_empty() {
                b_head
            } else {
                Core::App(Box::new(b_head), bargs)
            };
            inject_alts.push(CAlt::new(
                CPat::Con {
                    tag: c.tag,
                    fields: fields.into(),
                    classes: (fclasses).into(),
                },
                arm_body,
            ));
        }
        let inject_body = Core::If(
            Box::new(Core::App(
                Box::new(Core::Prim(PrimOp::ViewProxyIs)),
                vec![
                    Core::Var(LocalId(0)),
                    Core::Global(info.proxy_step_id.clone(), Vec::new()),
                ],
            )),
            CBranch::new(Core::App(
                Box::new(Core::Prim(PrimOp::ViewProxyCarrier { carrier_class })),
                vec![Core::Var(LocalId(0))],
            )),
            CBranch::new(Core::Case {
                scrut: Box::new(Core::Var(LocalId(0))),
                alts: inject_alts,
            }),
        );
        self.fns.push(FnDef {
            id: info.inject_fn_id.clone(),
            params: vec!["source".into()],
            body: inject_body,
            prim: None,
            ctor: None,
            hints: Default::default(),
            meta: crate::core::FnMeta {
                pure: true,
                ..Default::default()
            },
            repr: crate::core::UnitRepr {
                params: vec![Class::Obj],
                result: Some(carrier_class),
                ..Default::default()
            },
        });
        self.register_internal_repr_fn(
            module,
            &info.inject_fn_id,
            Ty::funs(&[info.target_ty.clone()], info.carrier_ty.clone()),
        );
        Ok(())
    }

    /// Save a polymorphic function's zonked `ECore` template for demand-driven
    /// `Represent` specialization (Tier 2). It outlives the definition's
    /// metavariables, so none of them may stay in it.
    fn maybe_save_poly_repr_template(
        &mut self,
        id: &GlobalId,
        tparams: &[String],
        param_ids: &[LocalId],
        body: &ECore,
        recs: &[(GlobalId, ECore)],
        meta: &crate::core::FnMeta,
    ) {
        if self.represent_instances.is_empty()
            || tparams.is_empty()
            || id.as_str().contains("$repr_")
            || id.as_str().contains("$ctor_")
            || id.as_str().contains("$view")
            || id.as_str().contains("$proxy_step")
            || id.as_str().contains("$inject")
            || id.as_str().contains("$spec_")
        {
            return;
        }
        let param_tys: Vec<Ty> = param_ids
            .iter()
            .map(|l| {
                self.local_tys
                    .get(l)
                    .map(|t| self.uni.zonk(t))
                    .unwrap_or(Ty::Unit)
            })
            .collect();
        let result_ty = self
            .cur_fn_result_ty
            .as_ref()
            .map(|t| self.uni.zonk(t))
            .unwrap_or(Ty::Unit);
        let mut needed: HashSet<LocalId> = param_ids.iter().copied().collect();
        let zonked = |e: &ECore| {
            let mut e = e.clone();
            zonk_ecore(&mut e, &self.uni.borrow());
            e
        };
        let body = zonked(body);
        let recs: Vec<(GlobalId, ECore)> =
            recs.iter().map(|(id, body)| (id.clone(), zonked(body))).collect();
        for body in std::iter::once(&body).chain(recs.iter().map(|(_, body)| body)) {
            collect_ecore_locals(body, &mut needed);
        }
        let local_cls: HashMap<LocalId, Class> = needed
            .iter()
            .filter_map(|k| self.local_cls.get(k).map(|c| (*k, *c)))
            .collect();
        let local_tys: HashMap<LocalId, Ty> = needed
            .into_iter()
            .filter_map(|k| self.local_tys.get(&k).map(|v| (k, self.uni.zonk(v))))
            .collect();
        self.poly_repr_templates.insert(
            id.clone(),
            PolyReprTemplate {
                id: id.clone(),
                tparams: tparams.to_vec(),
                param_ids: param_ids.to_vec(),
                param_tys,
                result_ty,
                local_tys,
                local_cls,
                body,
                recs,
                meta: meta.clone(),
            },
        );
    }

    /// Lower `Represent` constructors, `case` views, `specialize` fast paths,
    /// `with (T via Inst)` scopes, demand-driven polymorphic specializations,
    /// and lazy 1-step view proxy boundaries in `body` (and any `letrec` recs).
    #[crate::grows_stack]
    fn lower_represent_in_fn(
        &mut self,
        id: &GlobalId,
        body: &mut ECore,
        recs: &mut [(GlobalId, ECore)],
    ) -> Result<()> {
        // A copy was lowered already, in the scope of the call that needs it.
        if self.represent_instances.is_empty()
            || self.in_repr_impl.is_some()
            || id.as_str().contains("$repr_")
        {
            return Ok(());
        }
        let scope = self.implicit_reprs.clone();
        self.lower_represent_ecore(id, body, &scope)?;
        for (mid, core) in recs.iter_mut() {
            self.lower_represent_ecore(mid, core, &scope)?;
        }
        Ok(())
    }

    #[crate::grows_stack]
    fn lower_represent_ecore(
        &mut self,
        enclosing: &GlobalId,
        e: &mut ECore,
        scope: &HashMap<String, String>,
    ) -> Result<()> {
        match e {
            ECore::WithRepr {
                target_key,
                inst,
                body,
                result_ty,
            } => {
                let mut inner_scope = scope.clone();
                inner_scope.insert(target_key.clone(), inst.clone());
                self.lower_represent_ecore(enclosing, body, &inner_scope)?;
                let inner = std::mem::replace(body.as_mut(), ECore::Unit);
                let z_res = self.uni.zonk(result_ty);
                let res_key = crate::types::repr_type_key(&z_res);
                // If the result has type `target_key` (unannotated with `via inst`)
                // and exits to an outer scope with a DIFFERENT representation,
                // project/inject across the boundary cleanly!
                let out = if res_key == *target_key && z_res.via_inst().is_none() {
                    let outer_inst = scope.get(target_key).cloned();
                    if outer_inst.as_deref() != Some(inst.as_str()) {
                        if let Some(info) = self.represent_instances.get(inst).cloned() {
                            let carrier_class =
                                crate::repr::repr_of(&info.carrier_ty, &[], self, &mut |_| {});
                            let proxied = ECore::App(
                                Box::new(ECore::Prim(PrimOp::ViewProxyNew { carrier_class })),
                                vec![inner, ECore::Global(info.proxy_step_id, Vec::new())],
                            );
                            if let Some(outer_id) = outer_inst {
                                if let Some(outer_info) = self.represent_instances.get(&outer_id) {
                                    ECore::App(
                                        Box::new(ECore::Global(
                                            outer_info.inject_fn_id.clone(),
                                            Vec::new(),
                                        )),
                                        vec![proxied],
                                    )
                                } else {
                                    proxied
                                }
                            } else {
                                proxied
                            }
                        } else {
                            inner
                        }
                    } else {
                        inner
                    }
                } else {
                    inner
                };
                *e = out;
                return Ok(());
            }
            ECore::LitFold { idx, body } => {
                let res_ty = self.uni.zonk(&self.literal_folds[*idx].result_ty);
                // Bypass `FromList_List.from-list` identity wrapper for represented `List` literals!
                if let Some(info) = self.active_repr_for_in(&res_ty, scope).cloned() {
                    if info.target_adt_name == crate::known::LIST {
                        if let ECore::App(head, args) = body.as_mut() {
                            if args.len() == 1 && matches!(head.as_ref(), ECore::DictProj(_, 0, _, _)) {
                                let mut inner = std::mem::replace(&mut args[0], ECore::Unit);
                                self.lower_represent_ecore(enclosing, &mut inner, scope)?;
                                *e = inner;
                                return Ok(());
                            }
                        }
                    }
                }
                self.lower_represent_ecore(enclosing, body, scope)?;
                return Ok(());
            }
            ECore::Ctor(cid, targs) => {
                let zargs: Vec<Ty> = targs.iter().map(|t| self.uni.zonk(t)).collect();
                if let Some(builder_id) = self.repr_builder_for_ctor(cid, &zargs, scope) {
                    *e = ECore::Global(builder_id, Vec::new());
                }
                return Ok(());
            }
            ECore::Case { scrut, alts } => {
                let scrut_ty = self.ecore_ty_of(scrut);
                self.lower_represent_ecore(enclosing, scrut, scope)?;
                for a in alts.iter_mut() {
                    self.lower_represent_ecore(enclosing, &mut a.body, scope)?;
                }
                let has_con = alts.iter().any(|a| matches!(a.pat, CPat::Con { .. }));
                if has_con {
                    if let Some(sty) = scrut_ty {
                        if let Some(info) = self.active_repr_for_in(&sty, scope).cloned() {
                            let inner = std::mem::replace(scrut.as_mut(), ECore::Unit);
                            **scrut = ECore::App(
                                Box::new(ECore::Global(info.view_fn_id.clone(), Vec::new())),
                                vec![inner],
                            );
                            // Update pattern binder local_tys and classes to carrier fields.
                            for a in alts.iter_mut() {
                                if let CPat::Con { tag, fields, classes } = &mut a.pat {
                                    if let Some(cinfo) = info.ctors.iter().find(|c| c.tag == *tag) {
                                        let new_classes: Vec<Class> = cinfo
                                            .carrier_field_tys
                                            .iter()
                                            .map(|t| crate::repr::repr_of(t, &[], self, &mut |_| {}))
                                            .collect();
                                        *classes = (new_classes).into();
                                        for (loc, cty) in fields.iter().zip(&cinfo.carrier_field_tys) {
                                            if !self.local_tys.contains_key(loc) {
                                                self.local_tys.insert(*loc, cty.clone());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                return Ok(());
            }
            ECore::App(head, args) => {
                let placed = match head.as_ref() {
                    ECore::Prim(PrimOp::HeapCtorIn { .. }) => self
                        .ecore_ty_of(&args[1])
                        .and_then(|ty| self.active_repr_for_in(&ty, scope).cloned()),
                    _ => None,
                };
                // First lower all arguments.
                for a in args.iter_mut() {
                    self.lower_represent_ecore(enclosing, a, scope)?;
                }
                if let Some(info) = placed {
                    // The builder returns an ordinary value, which then moves into the region.
                    let mut args = std::mem::take(args).into_iter();
                    let handle = args.next().expect("the region's handle");
                    let builder = args.next().expect("the constructor's builder");
                    let built = ECore::App(Box::new(builder), args.collect());
                    let class = crate::repr::repr_of(&info.carrier_ty, &[], self, &mut |_| {});
                    *e = if matches!(class, Class::Raw | Class::Wide | Class::Val { .. }) {
                        built
                    } else {
                        ECore::App(Box::new(ECore::Prim(PrimOp::HeapPromoteIn { class })), vec![handle, built])
                    };
                    return Ok(());
                }
                // Check static `represent-to` / `represent-from` on a known `Represent` dictionary!
                if let ECore::DictProj(dict, slot, _, _) = head.as_ref() {
                    if let ECore::InstDict(inst_gid, _, _, _) = dict.as_ref() {
                        if let Some(info) = self.represent_instances.get(inst_gid.as_str()).cloned() {
                            if *slot == 0 && args.len() == 1 {
                                // `represent-to`: if argument is ALREADY represented by `info`, zero-cost identity!
                                let arg_ty = self.ecore_ty_of(&args[0]);
                                let already_same = arg_ty
                                    .as_ref()
                                    .and_then(|t| self.active_repr_for_in(t, scope))
                                    .is_some_and(|r| r.id == info.id);
                                if already_same {
                                    *e = std::mem::replace(&mut args[0], ECore::Unit);
                                    return Ok(());
                                }
                                *head = Box::new(ECore::Global(info.inject_fn_id, Vec::new()));
                                return Ok(());
                            }
                            if *slot == 1 && args.len() == 1 {
                                // `represent-from`: if `info` is active in scope, zero-cost identity!
                                if scope.get(&info.target_key).map(|s| s.as_str())
                                    == Some(info.id.as_str())
                                {
                                    *e = std::mem::replace(&mut args[0], ECore::Unit);
                                    return Ok(());
                                }
                                *head = Box::new(ECore::Global(info.from_carrier_id, Vec::new()));
                                return Ok(());
                            }
                        }
                    }
                }
                // The head is the function itself, a `specialize` entry or a copy
                // (Tier 2). Convert at a call of any other one (Tier 3).
                self.lower_represent_ecore(enclosing, head, scope)?;
                if let Some((name, declared, used)) = self.opaque_callee(head) {
                    self.coerce_opaque_call(e, &name, &declared, &used, scope)?;
                }
                return Ok(());
            }
            ECore::Global(gid, targs) => {
                let gid_c = gid.clone();
                let zargs: Vec<Ty> = targs.iter().map(|t| self.uni.zonk(t)).collect();
                if let Some((inst_id, spec_fn_id)) =
                    self.find_represent_specialization(&gid_c, &zargs, scope)
                {
                    self.repr_sites.push(crate::core::OptSite {
                        fn_id: enclosing.to_string(),
                        kind: format!("represent:{inst_id}.{}", gid_c.symbol()),
                        stop: None,
                    });
                    *e = ECore::Global(spec_fn_id, Vec::new());
                    return Ok(());
                }
                if !zargs.is_empty() && self.poly_repr_templates.contains_key(&gid_c) {
                    if let Some(spec_id) =
                        self.try_specialize_poly_for_represent(&gid_c, &zargs, scope)?
                    {
                        *e = ECore::Global(spec_id, Vec::new());
                        return Ok(());
                    }
                }
                return Ok(());
            }
            ECore::DictProj(dict, slot, site, _) => {
                let method = self.specialize_method_for_represent(dict, *slot, site.as_ref(), scope)?;
                match (method, dict.as_mut()) {
                    (Some(method), ECore::InstDict(_, dicts, ..)) => {
                        for dict in dicts.iter_mut() {
                            self.lower_represent_ecore(enclosing, dict, scope)?;
                        }
                        let (method, dicts) = (ECore::Global(method, Vec::new()), std::mem::take(dicts));
                        *e = if dicts.is_empty() { method } else { ECore::App(Box::new(method), dicts) };
                    }
                    (_, dict) => self.lower_represent_ecore(enclosing, dict, scope)?,
                }
            }
            ECore::InstDict(inst, args, tys, _) => {
                for a in args.iter_mut() {
                    self.lower_represent_ecore(enclosing, a, scope)?;
                }
                if let Some(spec) = self.specialize_instance_for_represent(inst, tys, scope)? {
                    *inst = spec;
                    tys.clear();
                }
            }
            other => {
                let mut children = Vec::new();
                push_ecore_children(other, &mut children);
                for child in children.into_iter().rev() {
                    self.lower_represent_ecore(enclosing, child, scope)?;
                }
            }
        }
        Ok(())
    }

    fn repr_builder_for_ctor(
        &self,
        ctor_id: &GlobalId,
        targs: &[Ty],
        scope: &HashMap<String, String>,
    ) -> Option<GlobalId> {
        let (mod_name, ctor_short) = ctor_id.parts()?;
        let vinfo = self
            .qualified
            .get(&(mod_name.to_string(), ctor_short.to_string()))?;
        if !matches!(&vinfo.kind, ValueKind::Ctor { .. }) {
            return None;
        }
        let (_, ret) = Self::split_fun_ty(&vinfo.scheme.ty);
        let Ty::Adt(data, _) = ret else {
            return None;
        };
        let constructed = Ty::Adt(data, targs.to_vec());
        let info = self.active_repr_for_in(&constructed, scope)?;
        info.ctors
            .iter()
            .find(|c| c.orig_ctor_id == *ctor_id)
            .map(|c| c.builder_id.clone())
    }

    #[crate::grows_stack]
    fn ecore_ty_of(&self, e: &ECore) -> Option<Ty> {
        match e {
            ECore::Var(l) => self.local_tys.get(l).map(|t| self.uni.zonk(t)),
            ECore::WithRepr { result_ty, .. } => Some(self.uni.zonk(result_ty)),
            ECore::Ctor(cid, targs) => {
                let (m, n) = cid.parts()?;
                let v = self.qualified.get(&(m.to_string(), n.to_string()))?;
                if !matches!(&v.kind, ValueKind::Ctor { .. }) {
                    return None;
                }
                let (_, ret) = Self::split_fun_ty(&v.scheme.ty);
                let Ty::Adt(data, _) = ret else {
                    return None;
                };
                Some(Ty::Adt(
                    data,
                    targs.iter().map(|t| self.uni.zonk(t)).collect(),
                ))
            }
            ECore::Global(gid, targs) => {
                let (m, n) = gid.parts()?;
                let v = self.qualified.get(&(m.to_string(), n.to_string()))?;
                if targs.is_empty() {
                    Some(self.uni.zonk(&v.scheme.ty))
                } else {
                    let sub: HashMap<String, Ty> = v
                        .scheme
                        .params
                        .iter()
                        .cloned()
                        .zip(targs.iter().map(|t| self.uni.zonk(t)))
                        .collect();
                    Some(Self::subst_ty(&v.scheme.ty, &sub))
                }
            }
            ECore::App(head, args) => {
                if let Some((_, _, used)) = self.opaque_callee(e) {
                    return Some(used);
                }
                let mut ty = self.ecore_ty_of(head)?;
                for _ in args {
                    ty = Self::split_fun_param(ty)?.1;
                }
                Some(ty)
            }
            ECore::LitFold { idx, .. } => {
                self.literal_folds.get(*idx).map(|f| self.uni.zonk(&f.result_ty))
            }
            ECore::DictProj(_, _, _, ty)
            | ECore::Proj(_, _, ty, _)
            | ECore::EffCheck(_, ty)
            | ECore::Demand(_, ty)
            | ECore::BoxGet(_, ty)
            | ECore::HandleEvidence { out_ty: ty, .. }
            | ECore::Perform { ret_ty: ty, .. }
            | ECore::AbortCleanup { ret_ty: ty, .. } => Some(self.uni.zonk(ty)),
            ECore::At(_, body) | ECore::Let(_, _, body) => self.ecore_ty_of(body),
            ECore::Join { body, rest, .. } => self.ecore_ty_of(body).or_else(|| self.ecore_ty_of(rest)),
            ECore::If(_, yes, no) => self.ecore_ty_of(&yes.body).or_else(|| self.ecore_ty_of(&no.body)),
            ECore::Case { alts, .. } => alts.iter().find_map(|alt| self.ecore_ty_of(&alt.body)),
            _ => None,
        }
    }

    fn find_represent_specialization(
        &self,
        gid: &GlobalId,
        targs: &[Ty],
        scope: &HashMap<String, String>,
    ) -> Option<(String, GlobalId)> {
        let (m, n) = gid.parts()?;
        let v = self.qualified.get(&(m.to_string(), n.to_string()))?;
        let sub: HashMap<String, Ty> = v
            .scheme
            .params
            .iter()
            .cloned()
            .zip(targs.iter().cloned())
            .collect();
        let inst_ty = Self::subst_ty(&v.scheme.ty, &sub);
        let (inst_params, inst_ret) = Self::split_fun_ty(&inst_ty);
        // Check every active representation in `scope` (and any `Via` in `inst_ty`).
        let mut candidate_insts: Vec<String> = Vec::new();
        for ty in inst_params.iter().chain(std::iter::once(&inst_ret)) {
            if let Some(r) = self.active_repr_for_in(ty, scope) {
                if !candidate_insts.contains(&r.id) {
                    candidate_insts.push(r.id.clone());
                }
            }
        }
        for inst_id in candidate_insts {
            if let Some(info) = self.represent_instances.get(&inst_id) {
                if let Some(spec) = info.specializations.get(gid) {
                    let (sp_params, sp_ret) = Self::split_fun_ty(&spec.source_fn_ty);
                    if sp_params.len() == inst_params.len()
                        && sp_params.iter().zip(&inst_params).all(|(a, b)| {
                            crate::types::repr_type_key(a) == crate::types::repr_type_key(b)
                        })
                        && crate::types::repr_type_key(&sp_ret)
                            == crate::types::repr_type_key(&inst_ret)
                    {
                        return Some((info.id.clone(), spec.spec_fn_id.clone()));
                    }
                }
            }
        }
        None
    }

    /// The represented type in `ty` that code for `declared`, the generic form
    /// of it, has as the plain type. `List a` is one for a `List Bool`. A bare
    /// `a` isn't, and neither is a type without parameters: code for that one
    /// uses the representation too.
    #[crate::grows_stack]
    fn exposed_repr(
        &self,
        declared: &Ty,
        ty: &Ty,
        scope: &HashMap<String, String>,
    ) -> Option<&RepresentInfo> {
        if matches!(declared, Ty::Param(_)) || ty_is_closed(declared) {
            return None;
        }
        self.active_repr_for_in(ty, scope).or_else(|| self.exposed_repr_inside(declared, ty, scope))
    }

    #[crate::grows_stack]
    fn exposed_repr_inside(
        &self,
        declared: &Ty,
        ty: &Ty,
        scope: &HashMap<String, String>,
    ) -> Option<&RepresentInfo> {
        match (declared, &self.uni.zonk(ty)) {
            (
                Ty::Fun(a, _, _, b) | Ty::Pi { dom: a, cod: b, .. },
                Ty::Fun(x, _, _, y) | Ty::Pi { dom: x, cod: y, .. },
            ) => self.exposed_repr(a, x, scope).or_else(|| self.exposed_repr(b, y, scope)),
            // In `t a`, the arguments are the last ones of the type that it is.
            (
                Ty::Adt(_, args) | Ty::Tuple(args) | Ty::App(_, args),
                Ty::Adt(_, used) | Ty::Tuple(used) | Ty::App(_, used),
            ) => args
                .iter()
                .rev()
                .zip(used.iter().rev())
                .find_map(|(a, x)| self.exposed_repr(a, x, scope)),
            (Ty::Thunk { inner: a, .. }, Ty::Thunk { inner: x, .. })
            | (Ty::Lazy { inner: a, .. }, Ty::Lazy { inner: x, .. })
            | (Ty::Later { inner: a, .. }, Ty::Later { inner: x, .. })
            | (Ty::Ref(_, a), Ty::Ref(_, x))
            | (Ty::Mut(_, a), Ty::Mut(_, x)) => self.exposed_repr(a, x, scope),
            _ => None,
        }
    }

    /// Demand-driven Tier 2 specialization of a polymorphic function `gid`
    /// instantiated at concrete `targs` when at least one instantiated type
    /// has an active `Represent` instance in `scope`.
    #[crate::grows_stack]
    fn try_specialize_poly_for_represent(
        &mut self,
        gid: &GlobalId,
        targs: &[Ty],
        scope: &HashMap<String, String>,
    ) -> Result<Option<GlobalId>> {
        self.specialize_poly_for_represent(gid, targs, scope, false)
    }

    /// The instance to use for a represented type that the head of `inst` takes
    /// apart: a copy of it whose methods are specialized at `tys`, like a
    /// polymorphic function that is called with the type.
    fn specialize_instance_for_represent(
        &mut self,
        inst: &GlobalId,
        tys: &[Ty],
        scope: &HashMap<String, String>,
    ) -> Result<Option<GlobalId>> {
        let targs: Vec<Ty> = tys.iter().map(|t| self.uni.zonk(t)).collect();
        let Some(header) = self.instance_header(inst) else {
            return Ok(None);
        };
        if targs.is_empty()
            || header.params.len() != targs.len()
            || !targs.iter().all(ty_is_closed)
        {
            return Ok(None);
        }
        let sub: HashMap<String, Ty> =
            header.params.iter().cloned().zip(targs.iter().cloned()).collect();
        let Some(repr) = header
            .target
            .args
            .iter()
            .find_map(|head| self.exposed_repr(head, &Self::subst_ty(head, &sub), scope))
        else {
            return Ok(None);
        };
        let targs_key: Vec<String> = targs.iter().map(crate::types::repr_type_key).collect();
        let key = (inst.clone(), format!("{}|{}", targs_key.join(","), repr.id));
        if let Some(existing) = self.repr_poly_specs.get(&key) {
            return Ok(Some(existing.clone()));
        }
        let refusal = format!(
            "instance `{}` can't be used with `{}`, which `{}` stores as `{}`: one of its methods has type parameters of its own, or needs the function that uses it here",
            inst.symbol(),
            repr.target_ty,
            repr.id,
            repr.carrier_ty,
        );
        let (module, name) = (header.module.clone(), header.name.clone());
        if module == self.current_module {
            self.check_pending_instance(&module, &name)?;
        }
        let Some(def) = self
            .instance_defs
            .iter()
            .find(|def| def.id == *inst && def.own.iter().all(|own| *own == 0))
            .cloned()
        else {
            return Err(Error::plain(refusal));
        };
        let spec = GlobalId::from_interned(
            format!("{}$repr_{}", inst.symbol(), self.repr_poly_specs.len()).into(),
        );
        self.repr_poly_specs.insert(key, spec.clone());
        let mut methods = Vec::with_capacity(def.methods.len());
        for method in &def.methods {
            match self.specialize_poly_for_represent(method, &targs, scope, true)? {
                Some(method) => methods.push(method),
                None => return Err(Error::plain(refusal)),
            }
        }
        self.instance_defs.push(InstanceDef { id: spec.clone(), methods, tparams: 0, ..def });
        Ok(Some(spec))
    }

    /// The copy of a known instance's method for the types of this selection,
    /// such as `foldl` of `Foldable List` for a represented `List Bool`.
    fn specialize_method_for_represent(
        &mut self,
        dict: &ECore,
        slot: usize,
        site: Option<&(String, Vec<Ty>)>,
        scope: &HashMap<String, String>,
    ) -> Result<Option<GlobalId>> {
        let (ECore::InstDict(inst, _, tys, _), Some((_, own))) = (dict, site) else { return Ok(None) };
        let Some(def) = self.instance_defs.iter().find(|def| def.id == *inst) else { return Ok(None) };
        let Some(method) = def.methods.get(slot).cloned() else { return Ok(None) };
        let targs: Vec<Ty> = tys.iter().chain(own).map(|t| self.uni.zonk(t)).collect();
        self.try_specialize_poly_for_represent(&method, &targs, scope)
    }

    /// The copy itself. Without `always`, there is none when no type in the
    /// function has an active representation.
    #[crate::grows_stack]
    fn specialize_poly_for_represent(
        &mut self,
        gid: &GlobalId,
        targs: &[Ty],
        scope: &HashMap<String, String>,
        always: bool,
    ) -> Result<Option<GlobalId>> {
        let Some(tmpl) = self.poly_repr_templates.get(gid).cloned() else {
            return Ok(None);
        };
        if tmpl.tparams.len() != targs.len() {
            return Ok(None);
        }
        // Only specialize when concrete type args have no free params/metas.
        if !targs.iter().all(ty_is_closed) {
            return Ok(None);
        }
        let sub: HashMap<String, Ty> = tmpl
            .tparams
            .iter()
            .cloned()
            .zip(targs.iter().cloned())
            .collect();
        let inst_params: Vec<Ty> = tmpl
            .param_tys
            .iter()
            .map(|t| Self::subst_ty(t, &sub))
            .collect();
        let inst_ret = Self::subst_ty(&tmpl.result_ty, &sub);
        let inst_locals: HashMap<LocalId, Ty> = tmpl
            .local_tys
            .iter()
            .map(|(l, t)| (*l, Self::subst_ty(t, &sub)))
            .collect();

        // Check if any parameter, return, or local type hits an active `Represent`!
        let mut active_hits: Vec<String> = Vec::new();
        for ty in inst_params
            .iter()
            .chain(std::iter::once(&inst_ret))
            .chain(inst_locals.values())
        {
            if let Some(r) = self.active_repr_for_in(ty, scope) {
                if !active_hits.contains(&r.id) {
                    active_hits.push(r.id.clone());
                }
            }
        }
        if active_hits.is_empty() && !always {
            return Ok(None);
        }
        active_hits.sort();
        let targs_key: String = targs
            .iter()
            .map(crate::types::repr_type_key)
            .collect::<Vec<_>>()
            .join(",");
        let key_str = format!("{}|{}", targs_key, active_hits.join("+"));
        if let Some(existing) = self.repr_poly_specs.get(&(gid.clone(), key_str.clone())) {
            return Ok(Some(existing.clone()));
        }
        // Create unique specialized unit id and memoize BEFORE recursing
        // (breaks recursion cycles for `take`, `foldl`, `map`, `filter`, etc.!).
        let spec_idx = self.repr_poly_specs.len();
        let spec_id = GlobalId::from_interned(format!("{}$repr_{spec_idx}", gid.symbol()).into());
        self.repr_poly_specs
            .insert((gid.clone(), key_str), spec_id.clone());

        // The local recursive functions of the copy are its own.
        let units: HashMap<GlobalId, GlobalId> = tmpl
            .recs
            .iter()
            .map(|(id, _)| {
                (id.clone(), GlobalId::from_interned(format!("{}$repr_{spec_idx}", id.symbol()).into()))
            })
            .collect();
        let mut spec_body = subst_ev_ecore(&tmpl.body, &sub, &units);
        let mut spec_recs: Vec<(GlobalId, ECore)> = tmpl
            .recs
            .iter()
            .map(|(id, body)| (units[id].clone(), subst_ev_ecore(body, &sub, &units)))
            .collect();

        // Save/restore checker per-function state cleanly while finishing the copy.
        let saved_locals = std::mem::replace(&mut self.local_tys, inst_locals);
        let restored_classes: Vec<LocalId> =
            tmpl.local_cls.keys().filter(|local| !self.local_cls.contains_key(local)).copied().collect();
        self.local_cls.extend(restored_classes.iter().map(|local| (*local, tmpl.local_cls[local])));
        let saved_tparams = std::mem::replace(&mut self.cur_tparams, Vec::new());
        let saved_res = self.cur_fn_result_ty.replace(inst_ret.clone());
        let saved_wants = std::mem::take(&mut self.wants);
        let saved_lits = std::mem::take(&mut self.literal_pends);
        let saved_idx = std::mem::take(&mut self.idx_pends);
        let saved_pending_rec = std::mem::take(&mut self.pending_rec);

        let lower_res = std::iter::once((&spec_id, &mut spec_body))
            .chain(spec_recs.iter_mut().map(|(id, body)| (&*id, body)))
            .try_for_each(|(id, body)| self.lower_represent_ecore(id, body, scope));
        let finish_res = lower_res.and_then(|()| {
            self.pending_rec = spec_recs;
            self.finish_fn(
                spec_id.clone(),
                tmpl.param_ids.clone(),
                spec_body,
                None,
                None,
                false,
                tmpl.meta.clone(),
                None,
            )
        });

        self.local_tys = saved_locals;
        for local in restored_classes {
            self.local_cls.remove(&local);
        }
        self.cur_tparams = saved_tparams;
        self.cur_fn_result_ty = saved_res;
        self.wants = saved_wants;
        self.literal_pends = saved_lits;
        self.idx_pends = saved_idx;
        self.pending_rec = saved_pending_rec;

        finish_res?;
        Ok(Some(spec_id))
    }

    /// A function, method or polymorphic value that a call applies to values,
    /// so with the dictionaries that it takes first: its name, its type as
    /// declared and its type here.
    fn opaque_callee(&self, head: &ECore) -> Option<(String, Ty, Ty)> {
        let (callee, has_dictionaries) = match head {
            ECore::App(inner, _) => (inner.as_ref(), true),
            other => (other, false),
        };
        match callee {
            ECore::Global(id, targs) => {
                let (module, name) = id.parts()?;
                let scheme = &self.qualified.get(&(module.to_string(), name.to_string()))?.scheme;
                let takes_dictionaries = !scheme.ctx.is_empty() || !scheme.val_params.is_empty();
                if scheme.params.is_empty() || takes_dictionaries != has_dictionaries {
                    return None;
                }
                let sub = scheme
                    .params
                    .iter()
                    .cloned()
                    .zip(targs.iter().map(|t| self.uni.zonk(t)))
                    .collect();
                Some((id.to_string(), scheme.ty.clone(), Self::subst_ty(&scheme.ty, &sub)))
            }
            ECore::DictProj(value, slot, Some((family, _)), used) => {
                // The constraint of its class comes first in a method's scheme.
                let (name, scheme, own) = match self.class_sigs.get(family).and_then(|sigs| sigs.first()) {
                    Some(sig) => {
                        let (name, scheme) = sig.methods.get(*slot)?;
                        (format!("{family}.{name}"), scheme.clone(), 1)
                    }
                    None => match self.ecore_ty_of(value)? {
                        Ty::Forall(scheme) => ("the polymorphic argument".into(), *scheme, 0),
                        _ => return None,
                    },
                };
                let takes_dictionaries = scheme.ctx.len() > own || !scheme.val_params.is_empty();
                if takes_dictionaries != has_dictionaries {
                    return None;
                }
                let mut used = self.uni.zonk(used);
                if takes_dictionaries {
                    // A unit stands for them in the type here.
                    used = Self::split_fun_param(used)?.1;
                }
                Some((name, scheme.ty.clone(), used))
            }
            _ => None,
        }
    }

    /// Tier 3 boundary coercion for an opaque/unspecializable polymorphic call:
    /// wraps represented arguments in O(1) `ViewProxyNew` and injects represented
    /// results, where `declared` takes the type apart. `used` is the type here.
    fn coerce_opaque_call(
        &self,
        call: &mut ECore,
        name: &str,
        declared: &Ty,
        used: &Ty,
        scope: &HashMap<String, String>,
    ) -> Result<()> {
        let ECore::App(_, args) = call else { return Ok(()) };
        if self.exposed_repr(declared, used, scope).is_none() {
            return Ok(());
        }
        let refusal = |repr: &RepresentInfo| {
            Error::plain(format!(
                "`{name}` works on a plain `{}`, and `{}` stores the one inside a value that it gets here as `{}`",
                repr.target_ty, repr.id, repr.carrier_ty,
            ))
        };
        let crossing = |declared: &Ty, ty: &Ty| match (
            self.exposed_repr(declared, ty, scope),
            self.active_repr_for_in(ty, scope),
        ) {
            (Some(_), Some(repr)) => Ok(Some(repr.clone())),
            (Some(repr), None) => Err(refusal(repr)),
            (None, _) => Ok(None),
        };
        let (mut declared, mut used) = (declared.clone(), self.uni.zonk(used));
        for arg in args.iter_mut() {
            let (Some((d, declared_rest)), Some((u, used_rest))) =
                (Self::split_fun_param(declared.clone()), Self::split_fun_param(used.clone()))
            else {
                break;
            };
            if let Some(repr) = crossing(&d, &u)? {
                let carrier_class = crate::repr::repr_of(&repr.carrier_ty, &[], self, &mut |_| {});
                let packed = std::mem::replace(arg, ECore::Unit);
                *arg = ECore::App(
                    Box::new(ECore::Prim(PrimOp::ViewProxyNew { carrier_class })),
                    vec![packed, ECore::Global(repr.proxy_step_id, Vec::new())],
                );
            }
            (declared, used) = (declared_rest, used_rest);
        }
        if let Some(repr) = crossing(&declared, &used)? {
            let plain = std::mem::replace(call, ECore::Unit);
            *call = ECore::App(
                Box::new(ECore::Global(repr.inject_fn_id, Vec::new())),
                vec![plain],
            );
        }
        Ok(())
    }

    fn split_fun_param(ty: Ty) -> Option<(Ty, Ty)> {
        match ty {
            Ty::Fun(param, _, _, result) => Some((*param, *result)),
            Ty::Pi { dom, cod, .. } => Some((*dom, *cod)),
            _ => None,
        }
    }
}
