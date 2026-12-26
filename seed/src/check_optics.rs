// Deep record updates (§5.1/§5.4) and native concrete Optic/IxOptic lattice (§5.3).

#[derive(crate::StackClone)]
struct UpdateChild<'a> {
    seg: &'a ast::OpticSeg,
    span: ast::Span,
    sub: UpdateFieldTree<'a>,
}

#[derive(crate::StackClone, Default)]
struct UpdateFieldTree<'a> {
    leaf: Option<(ast::Span, ast::Term)>,
    children: Vec<UpdateChild<'a>>,
}

#[allow(dead_code)]
#[derive(Clone)]
enum OpticStep {
    Field {
        info: TypeKind,
        ctor_gid: GlobalId,
        ctor_ptys_in: Vec<Ty>,
        ctor_ptys_out: Vec<Ty>,
        field_name: String,
        field_idx: usize,
        runtime_idx: usize,
        all_runtime_tys_in: Vec<Ty>,
        all_runtime_tys_out: Vec<Ty>,
        codata: bool,
        read_only_reason: Option<String>,
        s_ty: Ty,
        t_ty: Ty,
        a_ty: Ty,
        b_ty: Ty,
    },
    Ctor {
        info: TypeKind,
        ctor_gid: GlobalId,
        ctor_name: String,
        ctor_tag: usize,
        runtime_arity: usize,
        field_tys_in: Vec<Ty>,
        field_tys_out: Vec<Ty>,
        s_ty: Ty,
        t_ty: Ty,
        a_ty: Ty,
        b_ty: Ty,
        s_args: Vec<Ty>,
        t_args: Vec<Ty>,
        type_changing: bool,
    },
    ListEach {
        list_id: String,
        nil_gid: GlobalId,
        cons_gid: GlobalId,
        nil_tag: usize,
        cons_tag: usize,
        a_ty: Ty,
        b_ty: Ty,
        s_ty: Ty,
        t_ty: Ty,
    },
    OptionEach {
        opt_id: String,
        none_gid: GlobalId,
        some_gid: GlobalId,
        none_tag: usize,
        some_tag: usize,
        a_ty: Ty,
        b_ty: Ty,
        s_ty: Ty,
        t_ty: Ty,
    },
    ClassEach {
        s_ty: Ty,
        t_ty: Ty,
        i_ty: Ty,
        a_ty: Ty,
        b_ty: Ty,
        dict_fold_hole: usize,
        dict_over_hole: usize,
    },
    ListIx {
        list_id: String,
        nil_gid: GlobalId,
        cons_gid: GlobalId,
        nil_tag: usize,
        cons_tag: usize,
        key_local: LocalId,
        a_ty: Ty,
        s_ty: Ty,
    },
    ClassIx {
        s_ty: Ty,
        key_ty: Ty,
        a_ty: Ty,
        key_local: LocalId,
        dict_preview_hole: usize,
        dict_over_hole: usize,
    },
}

struct ResolvedOpticPlan {
    steps: Vec<OpticStep>,
    cum_kind: &'static str,
    ix_tys: Vec<Ty>,
    s_ty: Ty,
    t_ty: Ty,
    a_ty: Ty,
    b_ty: Ty,
    provenance: (Vec<OpticSegmentFact>, Option<OpticTypeChangeFact>),
}

impl Checker {
    fn is_optic_builtin_name(name: &str) -> bool {
        matches!(
            name,
            "get"
                | "iget"
                | "preview"
                | "ipreview"
                | "review"
                | "to-list"
                | "ito-list"
                | "ifold"
                | "set"
                | "iset"
                | "over"
                | "iover"
                | ">>>"
                | "compose"
                | "filtered"
                | "no-ix"
                | "reindexed"
                | "mapped"
        )
    }

    fn optic_builtin(&self, env: &Env, f: &ast::Term, args: &[ast::Term]) -> Option<ValueInfo> {
        let ast::Term::Var(p) = f else { return None };
        if env.lookup_name(&p.name).is_some() && p.quals.is_empty() {
            return None;
        }
        let v = self.resolve_var(p, p.span()).ok()?;
        // Prelude also exports the byte-buffer reader. A literal optic
        // selects the getter, without changing ordinary calls or aliases.
        if p.quals.is_empty() && p.name.text == "get" && v.module == "data/bytes"
            && v.name == "get" && args.first().is_some_and(|a| Self::extract_literal_optic_chain(env, a).is_some())
        {
            return self.qualified.get(&("optic".into(), "get".into())).cloned();
        }
        if matches!(v.module.as_str(), "<builtin>" | "optic") && Self::is_optic_builtin_name(&v.name)
        {
            Some(v)
        } else {
            None
        }
    }

    fn is_optic_value_info(v: &ValueInfo) -> bool {
        matches!(v.module.as_str(), "<builtin>" | "optic") && Self::is_optic_builtin_name(&v.name)
    }

    fn resolved_option_type_and_ctors(&self, span: ast::Span) -> Result<(String, GlobalId, GlobalId, usize, usize)> {
        let info = self
            .known_type(crate::known::OPTION)
            .cloned()
            .or_else(|| self.lookup_type(&["Option"]).ok())
            .ok_or_else(|| Error::at(span, "optic operation requires `Option` (`None` / `Some`) in scope"))?;
        let none_entry = info
            .ctors
            .iter()
            .find(|(c, _)| c == "None")
            .or_else(|| info.ctors.first())
            .ok_or_else(|| Error::at(span, "Option type has no None constructor"))?;
        let some_entry = info
            .ctors
            .iter()
            .find(|(c, _)| c == "Some")
            .or_else(|| info.ctors.get(1))
            .ok_or_else(|| Error::at(span, "Option type has no Some constructor"))?;
        Ok((
            self.type_key(&info),
            fn_id(&info.module, &none_entry.0),
            fn_id(&info.module, &some_entry.0),
            none_entry.1,
            some_entry.1,
        ))
    }

    fn resolved_list_type_and_ctors(&self, span: ast::Span) -> Result<(String, GlobalId, GlobalId, usize, usize)> {
        let info = self
            .known_type(crate::known::LIST)
            .cloned()
            .or_else(|| self.lookup_type(&["List"]).ok())
            .ok_or_else(|| Error::at(span, "optic operation requires `List` (`Nil` / `Cons`) in scope"))?;
        let nil_entry = info
            .ctors
            .iter()
            .find(|(c, _)| c == "Nil")
            .or_else(|| info.ctors.first())
            .ok_or_else(|| Error::at(span, "List type has no Nil constructor"))?;
        let cons_entry = info
            .ctors
            .iter()
            .find(|(c, _)| c == "Cons")
            .or_else(|| info.ctors.get(1))
            .ok_or_else(|| Error::at(span, "List type has no Cons constructor"))?;
        Ok((
            self.type_key(&info),
            fn_id(&info.module, &nil_entry.0),
            fn_id(&info.module, &cons_entry.0),
            nil_entry.1,
            cons_entry.1,
        ))
    }

    fn resolved_opticseq_ctors(&self) -> (GlobalId, GlobalId, usize, usize) {
        (
            fn_id("<builtin>", "OpticNil"),
            fn_id("<builtin>", "OpticCons"),
            0,
            1,
        )
    }

    fn remap_builtin_container_ty(&self, ty: &Ty) -> Ty {
        let opt_target = self
            .known_type(crate::known::OPTION)
            .or_else(|| self.lookup_type(&["Option"]).ok().as_ref().and_then(|_| None));
        let opt_id = if opt_target.is_some() {
            None
        } else {
            self.lookup_type(&["Option"]).ok().map(|i| self.type_key(&i))
        };
        let list_id = if self.known_type(crate::known::LIST).is_some() {
            None
        } else {
            self.lookup_type(&["List"]).ok().map(|i| self.type_key(&i))
        };
        if opt_id.is_none() && list_id.is_none() {
            return ty.clone();
        }
        #[crate::grows_stack]
        fn walk(t: &Ty, opt_id: Option<&str>, list_id: Option<&str>) -> Ty {
            match t {
                Ty::Adt(n, args) => {
                    let n2 = if n.as_str() == crate::known::OPTION {
                        opt_id.unwrap_or(n.as_str()).to_string().into()
                    } else if n.as_str() == crate::known::LIST {
                        list_id.unwrap_or(n.as_str()).to_string().into()
                    } else {
                        n.clone()
                    };
                    Ty::Adt(n2, args.iter().map(|a| walk(a, opt_id, list_id)).collect())
                }
                Ty::Tuple(args) => Ty::Tuple(args.iter().map(|a| walk(a, opt_id, list_id)).collect()),
                Ty::Fun(a, m, e, b) => Ty::fun_mult(
                    walk(a, opt_id, list_id),
                    *m,
                    e.clone(),
                    walk(b, opt_id, list_id),
                ),
                Ty::App(h, args) => Ty::App(
                    Box::new(walk(h, opt_id, list_id)),
                    args.iter().map(|a| walk(a, opt_id, list_id)).collect(),
                ),
                _ => t.clone(),
            }
        }
        walk(ty, opt_id.as_deref(), list_id.as_deref())
    }

    fn instantiate_optic_value_scheme(&mut self, v: &ValueInfo) -> (Ty, Vec<(String, ClassApp)>, Vec<Ty>, Vec<Ty>) {
        let (ty, ctx, val_args, ptys) = self.instantiate_at(&v.scheme);
        self.remap_optic_scheme_parts(ty, ctx, val_args, ptys)
    }

    #[crate::grows_stack]
    fn instantiate_optic_value_scheme_with(
        &mut self,
        env: &Env,
        v: &ValueInfo,
        insts: &[HeadInst<'_>],
        span: ast::Span,
    ) -> Result<(Ty, Vec<(String, ClassApp)>, Vec<Ty>, Vec<Ty>)> {
        if insts.is_empty() {
            return Ok(self.instantiate_optic_value_scheme(v));
        }
        let (explicit_slots, _cap_supplies, consumed) =
            self.resolve_scheme_insts(env, &v.scheme, insts, &v.name, span)?;
        if consumed < insts.len() {
            return Err(Error::at(
                span,
                format!("too many explicit type arguments for `{}`", v.name),
            ));
        }
        let (ty, ctx, val_args, ptys) = self.instantiate_at_with(&v.scheme, &explicit_slots);
        Ok(self.remap_optic_scheme_parts(ty, ctx, val_args, ptys))
    }

    fn remap_optic_scheme_parts(
        &self,
        ty: Ty,
        ctx: Vec<InstantiatedConstraint>,
        val_args: Vec<Ty>,
        ptys: Vec<Ty>,
    ) -> (Ty, Vec<(String, ClassApp)>, Vec<Ty>, Vec<Ty>) {
        let ty = self.remap_builtin_container_ty(&ty);
        let ctx = ctx
            .into_iter()
            .map(|c| {
                (
                    c.name,
                    ClassApp {
                        class: c.class.class,
                        args: c.class.args.iter().map(|a| self.remap_builtin_container_ty(a)).collect(),
                    },
                )
            })
            .collect();
        (ty, ctx, val_args, ptys)
    }

    fn optic_edit_distance(a: &str, b: &str) -> usize {
        let a: Vec<char> = a.chars().collect();
        let b: Vec<char> = b.chars().collect();
        let mut prev: Vec<usize> = (0..=b.len()).collect();
        let mut cur = vec![0; b.len() + 1];
        for (i, ca) in a.iter().enumerate() {
            cur[0] = i + 1;
            for (j, cb) in b.iter().enumerate() {
                let cost = usize::from(ca != cb);
                cur[j + 1] = (cur[j] + 1).min(prev[j + 1] + 1).min(prev[j] + cost);
            }
            std::mem::swap(&mut prev, &mut cur);
        }
        prev[b.len()]
    }

    fn optic_seg_text(seg: &ast::OpticSeg) -> String {
        match seg {
            ast::OpticSeg::Field(n) | ast::OpticSeg::Ctor(n) => format!(".{}", n.text),
            ast::OpticSeg::Each(_) => ".[]".to_string(),
            ast::OpticSeg::Ix(_, _) => ".[_]".to_string(),
            ast::OpticSeg::Incomplete(_) => ".".to_string(),
        }
    }

    fn optic_path_text(segs: &[ast::OpticSeg]) -> String {
        segs.iter().map(Self::optic_seg_text).collect::<String>()
    }

    fn optic_focus_desc(k: &str) -> &'static str {
        match k {
            "K_Iso" => "isomorphism, 1 focus",
            "K_Lens" => "1 focus",
            "K_Prism" => "0 or 1 focus, constructible",
            "K_Review" => "write/construct only, 0 reads",
            "K_Affine" => "0 or 1 focus",
            "K_Traversal" => "0 or more focuses",
            "K_Getter" => "read-only, 1 focus",
            "K_Fold" => "read-only, 0 or more focuses",
            "K_Setter" => "write-only",
            _ => "optic",
        }
    }

    fn optic_suggested_op(k: &str, op: &str) -> &'static str {
        match (k, op) {
            ("K_Prism" | "K_Affine", "get" | "iget") => "preview",
            ("K_Traversal" | "K_Fold", "get" | "iget" | "preview" | "ipreview") => "to-list",
            ("K_Getter" | "K_Fold", "set" | "iset" | "over" | "iover") => "get`/`to-list",
            ("K_Lens" | "K_Affine" | "K_Traversal" | "K_Getter" | "K_Fold" | "K_Setter", "review") => "set",
            _ => "a matching combinator",
        }
    }

    fn pack_ix_list_type(items: &[Ty]) -> Ty {
        let mut acc = Ty::Adt(crate::types::PROMOTED_NIL.into(), Vec::new());
        for it in items.iter().rev() {
            acc = Ty::Adt(crate::types::PROMOTED_CONS.into(), vec![it.clone(), acc]);
        }
        acc
    }

    fn unpack_ix_list_ty(this: &Checker, is_ty: &Ty) -> Ty {
        let mut cur = this.uni.zonk(is_ty);
        let mut items = Vec::new();
        while let Ty::Adt(ref n, ref args) = cur {
            if n.as_str() == crate::types::PROMOTED_CONS && args.len() == 2 {
                items.push(this.uni.zonk(&args[0]));
                cur = this.uni.zonk(&args[1]);
            } else {
                break;
            }
        }
        if !items.is_empty() {
            Self::pack_ix_tuple_type(&items)
        } else if matches!(&cur, Ty::Adt(n, _) if n.as_str() == crate::types::PROMOTED_NIL) {
            Ty::Unit
        } else {
            // Unresolved/polymorphic `is`: default boxed `Class::Ptr` so RC treats it safely.
            Ty::Tuple(vec![Ty::Unit, Ty::Unit])
        }
    }

    #[crate::grows_stack]
    fn pack_ix_tuple_type(items: &[Ty]) -> Ty {
        match items {
            [] => Ty::Unit,
            [a] => a.clone(),
            [a, b] => Ty::Tuple(vec![a.clone(), b.clone()]),
            [a, b, c] => Ty::Tuple(vec![a.clone(), b.clone(), c.clone()]),
            [a, b, c, d] => Ty::Tuple(vec![a.clone(), b.clone(), c.clone(), d.clone()]),
            [a, rest @ ..] => Ty::Tuple(vec![a.clone(), Self::pack_ix_tuple_type(rest)]),
        }
    }

    #[crate::grows_stack]
    fn pack_ix_tuple_ecore(&mut self, items: Vec<(ECore, Ty)>, span: ast::Span) -> Result<(ECore, Ty)> {
        match items.as_slice() {
            [] => Ok((ECore::Unit, Ty::Unit)),
            [_] => Ok(items.into_iter().next().unwrap()),
            _ if items.len() <= 4 => {
                let tys: Vec<Ty> = items.iter().map(|(_, t)| t.clone()).collect();
                let cores: Vec<ECore> = items.into_iter().map(|(c, _)| c).collect();
                let gid = self.tuple_ctor(tys.len(), span)?;
                Ok((app_spine(ECore::Ctor(gid, tys.clone()), cores), Ty::Tuple(tys)))
            }
            _ => {
                let mut iter = items.into_iter();
                let (c0, t0) = iter.next().unwrap();
                let rest: Vec<(ECore, Ty)> = iter.collect();
                let (crest, trest) = self.pack_ix_tuple_ecore(rest, span)?;
                let gid = self.tuple_ctor(2, span)?;
                let pair_tys = vec![t0, trest];
                Ok((
                    app_spine(ECore::Ctor(gid, pair_tys.clone()), vec![c0, crest]),
                    Ty::Tuple(pair_tys),
                ))
            }
        }
    }

    fn record_field_metadata(
        &self,
        info: &TypeKind,
        v: &ValueInfo,
    ) -> Result<(Vec<String>, Vec<bool>, Vec<Option<String>>)> {
        let fields = info
            .fields
            .clone()
            .ok_or_else(|| Error::plain(format!("{} is not a record", info.name)))?;
        let mut erased_vec = Vec::with_capacity(fields.len());
        let mut dep_refs: Vec<Option<String>> = vec![None; fields.len()];
        let mut pi_names: Vec<(usize, String)> = Vec::new();
        let mut cur = &v.scheme.ty;
        for (i, fname) in fields.iter().enumerate() {
            match cur {
                Ty::Fun(dom, _, _, cod) => {
                    let erased = info.field_erased.get(i).copied().unwrap_or_else(|| erased_ty(dom));
                    erased_vec.push(erased);
                    for (prev_i, prev_var) in &pi_names {
                        if dep_refs[*prev_i].is_none() && dom.mentions_idx(prev_var) {
                            dep_refs[*prev_i] = Some(fname.clone());
                        }
                    }
                    cur = cod;
                }
                Ty::Pi { var, dom, cod, .. } => {
                    let erased = info.field_erased.get(i).copied().unwrap_or_else(|| erased_ty(dom));
                    erased_vec.push(erased);
                    for (prev_i, prev_var) in &pi_names {
                        if dep_refs[*prev_i].is_none() && dom.mentions_idx(prev_var) {
                            dep_refs[*prev_i] = Some(fname.clone());
                        }
                    }
                    if cod.mentions_idx(var) {
                        pi_names.push((i, var.to_string()));
                    }
                    cur = cod;
                }
                _ => {
                    erased_vec.push(info.field_erased.get(i).copied().unwrap_or(false));
                }
            }
        }
        // Fallback label if Pi codomain mentions var in final result type/refinement
        for (prev_i, _) in pi_names {
            if dep_refs[prev_i].is_none() {
                dep_refs[prev_i] = Some("a dependent type/proof constraint".to_string());
            }
        }
        Ok((fields, erased_vec, dep_refs))
    }

    fn record_instantiated_fields(
        &self,
        v: &ValueInfo,
        ty_args: &[Ty],
        fields: &[String],
        erased_vec: &[bool],
    ) -> Vec<Ty> {
        // ADT arguments follow declaration order, including regions and
        // indices. Scheme.params contains only the ordinary type slots.
        let ValueKind::Ctor { ty_params, .. } = &v.kind else {
            unreachable!("record fields require a constructor")
        };
        let map = ty_params.iter().cloned().zip(ty_args.iter().cloned()).collect();
        let mut tys = Vec::with_capacity(fields.len());
        let mut cur = v.scheme.ty.clone();
        for i in 0..fields.len() {
            match cur {
                Ty::Fun(dom, _, _, cod) | Ty::Pi { dom, cod, .. } => {
                    let dt = Self::subst_ty(&dom, &map);
                    tys.push(dt);
                    cur = *cod;
                }
                _ => {
                    let _ = erased_vec.get(i);
                    tys.push(Ty::Unit);
                }
            }
        }
        tys
    }

    fn record_field_exclusive_param_shares(
        &self,
        v: &ValueInfo,
        fields: &[String],
        target_field_idx: usize,
    ) -> Vec<Option<String>> {
        let raw_tys = self.record_raw_field_tys(v, fields.len());
        v.scheme
            .params
            .iter()
            .map(|param| {
                raw_tys
                    .iter()
                    .enumerate()
                    .find(|(j, fty)| *j != target_field_idx && fty.mentions_param(param))
                    .and_then(|(j, _)| fields.get(j).cloned())
            })
            .collect()
    }

    fn record_raw_field_tys(&self, v: &ValueInfo, count: usize) -> Vec<Ty> {
        let mut out = Vec::with_capacity(count);
        let mut cur = &v.scheme.ty;
        for _ in 0..count {
            match cur {
                Ty::Fun(dom, _, _, cod) | Ty::Pi { dom, cod, .. } => {
                    out.push((**dom).clone());
                    cur = cod;
                }
                _ => out.push(Ty::Unit),
            }
        }
        out
    }

    fn adt_ctor_exclusive_param_shares(
        &self,
        info: &TypeKind,
        ctor_name: &str,
        v: &ValueInfo,
    ) -> Vec<Option<String>> {
        v.scheme
            .params
            .iter()
            .map(|param| {
                info.ctors.iter().find_map(|(other_cname, _)| {
                    if other_cname == ctor_name {
                        return None;
                    }
                    let other_val = self.qualified.get(&(info.module.clone(), other_cname.clone()))?;
                    let mut cur = &other_val.scheme.ty;
                    loop {
                        match cur {
                            Ty::Fun(dom, _, _, cod) | Ty::Pi { dom, cod, .. } => {
                                if dom.mentions_param(param) {
                                    return Some(other_cname.clone());
                                }
                                cur = cod;
                            }
                            _ => break,
                        }
                    }
                    None
                })
            })
            .collect()
    }

    fn instantiate_type_kind_args(&self, info: &TypeKind) -> Vec<Ty> {
        (0..info.arity)
            .map(|i| match info.param_kinds.get(i) {
                Some(ParamKind::Val(_)) => self.uni.fresh_idx(),
                Some(ParamKind::Prop) => self.uni.fresh_prop(),
                Some(ParamKind::Region) => Ty::Region(self.fresh_region().into()),
                _ => self.uni.fresh(),
            })
            .collect()
    }

    fn resolve_record_for_adt(&self, adt_id: &str, span: ast::Span) -> Result<(TypeKind, ValueInfo)> {
        let info = self
            .lookup_known_type(adt_id)
            .map_err(|e| Error::at(span, e.message))?;
        let Some((cname, _)) = info.ctors.first() else {
            return Err(Error::at(
                span,
                format!("type `{}` has no record constructor", info.name),
            ));
        };
        let v = self
            .qualified
            .get(&(info.module.clone(), cname.clone()))
            .cloned()
            .ok_or_else(|| Error::at(span, format!("missing constructor `{cname}` for `{}`", info.name)))?;
        Ok((info, v))
    }

    #[crate::grows_stack]
    fn insert_update_path<'a>(
        tree: &mut UpdateFieldTree<'a>,
        path: &'a [ast::OpticSeg],
        val: ast::Term,
        span: ast::Span,
    ) -> Result<()> {
        if path.is_empty() {
            if tree.leaf.is_some() || !tree.children.is_empty() {
                return Err(Error::at(
                    span,
                    "conflicting or duplicate field path in record update",
                ));
            }
            tree.leaf = Some((span, val));
            return Ok(());
        }
        if tree.leaf.is_some() {
            return Err(Error::at(
                span,
                "conflicting record update path: cannot update both a parent field and its nested path",
            ));
        }
        let head = &path[0];
        let match_seg = |a: &ast::OpticSeg, b: &ast::OpticSeg| -> bool {
            match (a, b) {
                (ast::OpticSeg::Field(n1), ast::OpticSeg::Field(n2)) => n1.text == n2.text,
                (ast::OpticSeg::Ctor(n1), ast::OpticSeg::Ctor(n2)) => n1.text == n2.text,
                (ast::OpticSeg::Each(_), ast::OpticSeg::Each(_)) => true,
                _ => false,
            }
        };
        if let Some(child) = tree.children.iter_mut().find(|c| match_seg(c.seg, head)) {
            Self::insert_update_path(&mut child.sub, &path[1..], val, span)
        } else {
            let mut sub = UpdateFieldTree::default();
            Self::insert_update_path(&mut sub, &path[1..], val, span)?;
            tree.children.push(UpdateChild {
                seg: head,
                span,
                sub,
            });
            Ok(())
        }
    }

    #[crate::grows_stack]
    fn elab_record_update(
        &mut self,
        env: &mut Env,
        con: Option<&ast::ConPath>,
        spread_expr: &ast::Term,
        fields: &[ast::RecordFieldInit],
        expected_ty: Option<&Ty>,
        span: ast::Span,
    ) -> Result<(ECore, Ty)> {
        let (base_core, base_ty) = self.infer(env, spread_expr)?;
        let inferred;
        let path = match con {
            Some(path) => path,
            None => {
                inferred = self.anonymous_record_path(Some(&base_ty), span)?;
                &inferred
            }
        };
        let parts = path.parts();
        let v = match self.resolve_con(path, span) {
            Ok(v) => v,
            Err(e) => {
                if let Ok(tk) = self.lookup_type(&parts) {
                    if tk.fields.is_some() {
                        if let Some((cname, _)) = tk.ctors.first() {
                            if cname != &tk.name {
                                return Err(Error::at(
                                    span,
                                    format!(
                                        "record `{}` has explicit constructor `{}`; write `{} {{ ..base, ... }}`",
                                        tk.name, cname, cname
                                    ),
                                ));
                            }
                        }
                    }
                }
                return Err(e);
            }
        };
        let info = self.owning_record_type_for_ctor(&v, path, span)?;
        if self
            .codata_types
            .contains(&(info.module.clone(), info.name.clone()))
        {
            return Err(Error::at(
                span,
                format!(
                    "codata `{}` observations cannot be updated with record update syntax",
                    info.name
                ),
            ));
        }
        let mut tree = UpdateFieldTree::default();
        for f in fields {
            match f {
                ast::RecordFieldInit::Splice(_, sspan) => {
                    return Err(Error::at(
                        *sspan,
                        "spliced fields `$(#fields ...)` are not supported inside record update spreads",
                    ));
                }
                ast::RecordFieldInit::Field {
                    path: fpath,
                    value,
                    span: fspan,
                } => {
                    if fpath.is_empty() {
                        return Err(Error::at(*fspan, "empty field path in record update"));
                    }
                    let rhs = match value {
                        Some(tm) => tm.clone(),
                        None => match fpath.as_slice() {
                            [ast::OpticSeg::Field(n)] => ast::Term::Var(ast::VarPath {
                                quals: Vec::new(),
                                name: n.clone(),
                            }),
                            _ => {
                                return Err(Error::at(
                                    *fspan,
                                    "field punning in record update only applies to single field names",
                                ))
                            }
                        },
                    };
                    Self::insert_update_path(&mut tree, fpath, rhs, *fspan)?;
                }
            }
        }
        let (core, res_ty) =
            self.apply_field_update_tree(env, &v, &info, base_core, &base_ty, &tree, expected_ty, span)?;
        Ok((core, res_ty))
    }

    #[crate::grows_stack]
    fn apply_field_update_tree(
        &mut self,
        env: &mut Env,
        v: &ValueInfo,
        info: &TypeKind,
        scrut_expr: ECore,
        scrut_ty: &Ty,
        tree: &UpdateFieldTree<'_>,
        expected_ty: Option<&Ty>,
        span: ast::Span,
    ) -> Result<(ECore, Ty)> {
        if let Some((_, leaf_term)) = &tree.leaf {
            let exp = match expected_ty {
                Some(t) => t.clone(),
                None => self.uni.fresh(),
            };
            let rhs = self.check(env, leaf_term, &exp)?;
            return Ok((rhs, exp));
        }
        let (field_names, erased_vec, dep_refs) = self.record_field_metadata(info, v)?;
        let (old_ret_ty, _, _, old_ptys) = self.instantiate_at(&v.scheme);
        let mut cur_old = old_ret_ty;
        for _ in 0..field_names.len() {
            cur_old = match cur_old {
                Ty::Fun(_, _, _, cod) | Ty::Pi { cod, .. } => *cod,
                other => other,
            };
        }
        self.uni.unify(&cur_old, scrut_ty).map_err(|m| Error::at(span, m))?;
        let old_ty_args = match self.uni.zonk(scrut_ty) {
            Ty::Adt(_, args) => args,
            _ => old_ptys.clone(),
        };

        let (new_ret_ty, _, _, new_ptys) = self.instantiate_at(&v.scheme);
        let mut cur_new = new_ret_ty;
        for _ in 0..field_names.len() {
            cur_new = match cur_new {
                Ty::Fun(_, _, _, cod) | Ty::Pi { cod, .. } => *cod,
                other => other,
            };
        }
        if let Some(exp) = expected_ty {
            let snap = self.uni.snapshot();
            if self.uni.unify(&cur_new, exp).is_ok() {
                self.uni.commit(snap);
            } else {
                self.uni.rollback_to(snap);
            }
        }
        let new_ty_args = match self.uni.zonk(&cur_new) {
            Ty::Adt(_, args) => args,
            _ => new_ptys.clone(),
        };

        let old_field_tys = self.record_instantiated_fields(v, &old_ty_args, &field_names, &erased_vec);
        let new_field_tys = self.record_instantiated_fields(v, &new_ty_args, &field_names, &erased_vec);

        let mut field_children: HashMap<usize, &UpdateChild<'_>> = HashMap::new();
        for child in &tree.children {
            let ast::OpticSeg::Field(fname) = child.seg else {
                return Err(Error::at(
                    child.span,
                    format!(
                        "expected a record field name on `{}`, got `{}`",
                        info.name,
                        Self::optic_seg_text(child.seg)
                    ),
                ));
            };
            let Some(fidx) = field_names.iter().position(|f| f == &fname.text) else {
                let near = field_names
                    .iter()
                    .min_by_key(|f| Self::optic_edit_distance(f, &fname.text))
                    .filter(|f| Self::optic_edit_distance(f, &fname.text) <= 2);
                let hint = near
                    .map(|f| format!(" (did you mean `{f}`?)"))
                    .unwrap_or_default();
                return Err(Error::at(
                    fname.span,
                    format!("record `{}` has no field `{}`{hint}", info.name, fname.text),
                ));
            };
            if erased_vec[fidx] {
                return Err(Error::at(
                    fname.span,
                    format!("cannot update erased proof/index field `{}`", fname.text),
                ));
            }
            if let Some(later) = &dep_refs[fidx] {
                return Err(Error::at(
                    fname.span,
                    format!(
                        "cannot update field `{}`: referenced by dependent/proof field `{}`",
                        fname.text, later
                    ),
                ));
            }
            field_children.insert(fidx, child);
        }

        // Unify unchanged field types so shared type parameters stay fixed while exclusive ones may vary.
        for (i, _) in field_names.iter().enumerate() {
            if !field_children.contains_key(&i) {
                self.uni
                    .unify(&old_field_tys[i], &new_field_tys[i])
                    .map_err(|_| {
                        Error::at(
                            span,
                            crate::diagnostic!(
                                "cannot change type of record `{}` because unchanged field `{}` fixes its type parameter ({} vs {})",
                                info.name,
                                field_names[i],
                                self.uni.zonk(&old_field_tys[i]),
                                self.uni.zonk(&new_field_tys[i])
                            ),
                        )
                    })?;
            }
        }

        // Pre-evaluate direct leaf RHS expressions in source order BEFORE destructuring `scrut`.
        let mut pre_lets: Vec<(LocalId, ECore)> = Vec::new();
        let scrut_local = match scrut_expr {
            ECore::Var(l) => l,
            other => {
                let l = self.fresh_local();
                self.note_local_ty(l, scrut_ty);
                pre_lets.push((l, other));
                l
            }
        };

        let mut leaf_locals: HashMap<usize, LocalId> = HashMap::new();
        for child in &tree.children {
            let ast::OpticSeg::Field(fname) = child.seg else { continue };
            let fidx = field_names.iter().position(|f| f == &fname.text).unwrap();
            if let Some((_, leaf_term)) = &child.sub.leaf {
                let rhs_core = self.check(env, leaf_term, &new_field_tys[fidx]).map_err(|e| {
                    let shares = self.record_field_exclusive_param_shares(v, &field_names, fidx);
                    if let Some((pi, shared_f)) = shares.iter().enumerate().find_map(|(pi, s)| s.as_ref().map(|sf| (pi, sf))) {
                        let old_ft = self.uni.zonk(&old_field_tys[fidx]);
                        let new_ft = self.uni.zonk(&new_field_tys[fidx]);
                        if old_ft == new_ft {
                            let param_name = v.scheme.params.get(pi).map(String::as_str).unwrap_or("a");
                            return Error::at(
                                leaf_term.span(),
                                format!(
                                    "cannot change field `{}` from `{}`: type parameter `{}` of `{}` is also used by field `{}` ({})",
                                    fname.text, old_ft, param_name, info.name, shared_f, e.message
                                ),
                            );
                        }
                    }
                    e
                })?;
                let rl = self.fresh_local();
                self.note_local_ty(rl, &new_field_tys[fidx]);
                pre_lets.push((rl, rhs_core));
                leaf_locals.insert(fidx, rl);
            }
        }

        let is_value_record = self
            .value_records
            .contains_key(&(info.module.clone(), info.name.clone()));
        let ctor_gid = fn_id(&v.module, &v.name);
        let ctor_tag = info
            .ctors
            .iter()
            .find(|(c, _)| c == &v.name)
            .map(|(_, t)| *t)
            .unwrap_or(0);

        let mut runtime_locals: Vec<LocalId> = Vec::new();
        let mut runtime_old_tys: Vec<Ty> = Vec::new();
        let mut runtime_field_map: HashMap<usize, usize> = HashMap::new();
        for (i, erased) in erased_vec.iter().enumerate() {
            if !*erased {
                let fl = self.fresh_local();
                self.note_local_ty(fl, &old_field_tys[i]);
                runtime_field_map.insert(i, runtime_locals.len());
                runtime_locals.push(fl);
                runtime_old_tys.push(old_field_tys[i].clone());
            }
        }

        let mut rebuilt_fields: Vec<ECore> = Vec::with_capacity(runtime_locals.len());
        for (i, erased) in erased_vec.iter().enumerate() {
            if *erased {
                continue;
            }
            let ridx = runtime_field_map[&i];
            let fl = runtime_locals[ridx];
            if let Some(rl) = leaf_locals.get(&i) {
                rebuilt_fields.push(ECore::Var(*rl));
            } else if let Some(child) = field_children.get(&i) {
                let (updated_core, updated_ty) = self.apply_sub_update_on_value(
                    env,
                    ECore::Var(fl),
                    &old_field_tys[i],
                    &child.sub,
                    Some(&new_field_tys[i]),
                    child.span,
                )?;
                self.uni
                    .unify(&updated_ty, &new_field_tys[i])
                    .map_err(|m| Error::at(child.span, m))?;
                rebuilt_fields.push(updated_core);
            } else {
                rebuilt_fields.push(ECore::Var(fl));
            }
        }

        let new_ptys_final: Vec<Ty> = new_ptys.iter().map(|t| self.uni.zonk(t)).collect();
        let constructed = if let Some(&lid) = self.value_records.get(&(info.module.clone(), info.name.clone())) {
            ECore::App(
                Box::new(ECore::Prim(PrimOp::Value(crate::core::ValOp::Construct {
                    layout: lid,
                    arity: rebuilt_fields.len() as u16,
                }))),
                rebuilt_fields,
            )
        } else if rebuilt_fields.is_empty() {
            ECore::Ctor(ctor_gid.clone(), new_ptys_final)
        } else {
            app_spine(ECore::Ctor(ctor_gid.clone(), new_ptys_final), rebuilt_fields)
        };

        let body_core = if is_value_record {
            let mut proj_binds = Vec::new();
            let mut before_tys = Vec::new();
            for (ridx, fl) in runtime_locals.iter().enumerate() {
                let proj = self.project_single_ctor_field(
                    info,
                    scrut_local,
                    scrut_ty,
                    ridx,
                    &runtime_old_tys[ridx],
                    &before_tys,
                    span,
                )?;
                proj_binds.push((*fl, proj));
                before_tys.push(runtime_old_tys[ridx].clone());
            }
            wrap_lets(proj_binds, constructed)
        } else if self.unboxed_payload(info).is_some() && runtime_locals.len() == 1 {
            ECore::Let(runtime_locals[0], Box::new(ECore::Var(scrut_local)), Box::new(constructed))
        } else {
            ECore::Case {
                scrut: Box::new(ECore::Var(scrut_local)),
                alts: vec![self.optic_ctor_alt(info, scrut_ty, ctor_tag, runtime_locals, constructed)],
            }
        };

        Ok((wrap_lets(pre_lets, body_core), self.uni.zonk(&cur_new)))
    }

    #[crate::grows_stack]
    fn apply_sub_update_on_value(
        &mut self,
        env: &mut Env,
        cur_core: ECore,
        cur_ty: &Ty,
        tree: &UpdateFieldTree<'_>,
        expected_ty: Option<&Ty>,
        span: ast::Span,
    ) -> Result<(ECore, Ty)> {
        if let Some((_, leaf_term)) = &tree.leaf {
            let exp = match expected_ty {
                Some(t) => t.clone(),
                None => self.uni.fresh(),
            };
            let rhs = self.check(env, leaf_term, &exp)?;
            return Ok((rhs, exp));
        }
        let all_fields = tree
            .children
            .iter()
            .all(|c| matches!(c.seg, ast::OpticSeg::Field(_)));
        if all_fields {
            if let Ty::Adt(adt_id, _) = self.uni.zonk(cur_ty) {
                if let Ok((sub_info, sub_v)) = self.resolve_record_for_adt(&adt_id, span) {
                    if sub_info.fields.is_some()
                        && !self
                            .codata_types
                            .contains(&(sub_info.module.clone(), sub_info.name.clone()))
                    {
                        return self.apply_field_update_tree(
                            env,
                            &sub_v,
                            &sub_info,
                            cur_core,
                            cur_ty,
                            tree,
                            expected_ty,
                            span,
                        );
                    }
                }
            }
        }
        // Handle mixed optic segments (`.Ctor`, `.[]`, `.[k]`), chaining through each child.
        let mut running_core = cur_core;
        let mut running_ty = cur_ty.clone();
        for child in &tree.children {
            let (ix_binds, ix_keys) = self.eval_ix_keys_binds(env, std::slice::from_ref(child.seg))?;
            let segs_slice = std::slice::from_ref(child.seg);
            let plan = self.resolve_optic_plan(segs_slice, &ix_keys, Some(&running_ty), None, child.span)?;
            if !Self::optic_is_subkind(plan.cum_kind, "K_Setter") {
                return Err(Error::at(
                    child.span,
                    format!(
                        "cannot update through read-only `{}` segment `{}`",
                        Self::optic_display_kind(plan.cum_kind),
                        Self::optic_seg_text(child.seg)
                    ),
                ));
            }
            if let Some((_, leaf_term)) = &child.sub.leaf {
                let val_core = self.check(env, leaf_term, &plan.b_ty).map_err(|e| {
                    if matches!(child.seg, ast::OpticSeg::Ix(..)) {
                        let a_z = self.uni.zonk(&plan.a_ty);
                        return Error::at(
                            leaf_term.span(),
                            format!(
                                "cannot change element type from `{a_z}` through single-element index `.[_]`; use `.[]` to transform all elements ({})",
                                e.message
                            ),
                        );
                    }
                    e
                })?;
                let val_local = self.fresh_local();
                self.note_local_ty(val_local, &plan.b_ty);
                let updated = self.emit_optic_modify_plan(
                    &plan,
                    &mut |_this, _ix_locals, _old_focus| Ok(ECore::Var(val_local)),
                    running_core,
                    child.span,
                )?;
                running_core = wrap_lets(
                    ix_binds,
                    ECore::Let(val_local, Box::new(val_core), Box::new(updated)),
                );
                running_ty = self.uni.zonk(&plan.t_ty);
            } else {
                let elem_local = self.fresh_local();
                let elem_ty = self.uni.zonk(&plan.a_ty);
                self.note_local_ty(elem_local, &elem_ty);
                let (inner_body, inner_out_ty) = self.apply_sub_update_on_value(
                    env,
                    ECore::Var(elem_local),
                    &elem_ty,
                    &child.sub,
                    Some(&plan.b_ty),
                    child.span,
                )?;
                self.uni
                    .unify(&inner_out_ty, &plan.b_ty)
                    .map_err(|m| Error::at(child.span, m))?;
                let lam_local = self.fresh_local();
                self.note_local_ty(lam_local, &Ty::fun(elem_ty, plan.b_ty.clone()));
                let lam = ECore::Lam {
                    params: vec![elem_local],
                    body: Box::new(inner_body),
                };
                let updated = self.emit_optic_modify_plan(
                    &plan,
                    &mut |_this, _ix_locals, old_focus| Ok(app_spine(ECore::Var(lam_local), vec![old_focus])),
                    running_core,
                    child.span,
                )?;
                running_core = wrap_lets(
                    ix_binds,
                    ECore::Let(lam_local, Box::new(lam), Box::new(updated)),
                );
                running_ty = self.uni.zonk(&plan.t_ty);
            }
        }
        Ok((running_core, running_ty))
    }

    // Track pre-evaluated ix keys temporarily per optic call, drained cleanly.
    #[crate::grows_stack]
    fn eval_ix_keys_binds(
        &mut self,
        env: &mut Env,
        segs: &[ast::OpticSeg],
    ) -> Result<(Vec<(LocalId, ECore)>, Vec<(LocalId, Ty, ast::Span)>)> {
        let mut binds = Vec::new();
        let mut keys = Vec::new();
        for seg in segs {
            if let ast::OpticSeg::Ix(k_term, kspan) = seg {
                let (kcore, kty) = self.infer(env, k_term)?;
                let kl = self.fresh_local();
                self.note_local_ty(kl, &kty);
                binds.push((kl, kcore));
                keys.push((kl, kty, *kspan));
            }
        }
        Ok((binds, keys))
    }

    fn optic_segs_blocked_on_meta(&self, segs: &[ast::OpticSeg], s_ty: &Ty) -> bool {
        let mut cur = self.uni.zonk(s_ty);
        for seg in segs {
            cur = self.uni.zonk(&cur);
            match seg {
                ast::OpticSeg::Field(fname) => {
                    if matches!(cur, Ty::Meta(_)) {
                        return true;
                    }
                    let Ty::Adt(adt_id, s_args) = &cur else {
                        return false;
                    };
                    let Ok((info, v)) = self.resolve_record_for_adt(adt_id, fname.span) else {
                        return false;
                    };
                    let Ok((field_names, erased_vec, _)) = self.record_field_metadata(&info, &v) else {
                        return false;
                    };
                    let Some(fidx) = field_names.iter().position(|f| f == &fname.text) else {
                        return false;
                    };
                    let f_in = self.record_instantiated_fields(&v, s_args, &field_names, &erased_vec);
                    cur = f_in[fidx].clone();
                }
                ast::OpticSeg::Ctor(cname) => {
                    if matches!(cur, Ty::Meta(_)) {
                        return true;
                    }
                    let Ty::Adt(adt_id, s_args) = &cur else {
                        return false;
                    };
                    let Ok(info) = self.lookup_known_type(adt_id) else {
                        return false;
                    };
                    if info.ctors.iter().all(|(c, _)| c != &cname.text) {
                        return false;
                    }
                    let Some(v) = self.qualified.get(&(info.module.clone(), cname.text.clone())) else {
                        return false;
                    };
                    let mut map = HashMap::new();
                    for (p, a) in v.scheme.params.iter().zip(s_args.iter()) {
                        map.insert(p.clone(), a.clone());
                    }
                    let mut ctor_fields = Vec::new();
                    let mut ty = &v.scheme.ty;
                    loop {
                        match ty {
                            Ty::Fun(dom, _, _, cod) | Ty::Pi { dom, cod, .. } => {
                                let dt = Self::subst_ty(dom, &map);
                                if !erased_ty(&dt) {
                                    ctor_fields.push(dt);
                                }
                                ty = cod;
                            }
                            _ => break,
                        }
                    }
                    cur = match ctor_fields.as_slice() {
                        [] => Ty::Unit,
                        [single] => single.clone(),
                        many => Ty::Tuple(many.to_vec()),
                    };
                }
                ast::OpticSeg::Each(espan) => {
                    if matches!(cur, Ty::Meta(_)) {
                        cur = Ty::Meta(crate::types::MetaId(usize::MAX));
                    } else if let Some(elem) = self
                        .resolved_list_type_and_ctors(*espan)
                        .ok()
                        .filter(|(lid, ..)| matches!(&cur, Ty::Adt(sid, _) if sid.as_str() == lid.as_str()))
                        .or_else(|| {
                            self.resolved_option_type_and_ctors(*espan)
                                .ok()
                                .filter(|(oid, ..)| matches!(&cur, Ty::Adt(sid, _) if sid.as_str() == oid.as_str()))
                        })
                        .and_then(|_| match &cur {
                            Ty::Adt(_, args) if args.len() == 1 => Some(args[0].clone()),
                            _ => None,
                        })
                    {
                        cur = elem;
                    } else {
                        return false;
                    }
                }
                ast::OpticSeg::Ix(_, kspan) => {
                    if matches!(cur, Ty::Meta(_)) {
                        cur = Ty::Meta(crate::types::MetaId(usize::MAX));
                    } else if let Some(elem) = self
                        .resolved_list_type_and_ctors(*kspan)
                        .ok()
                        .filter(|(lid, ..)| matches!(&cur, Ty::Adt(sid, _) if sid.as_str() == lid.as_str()))
                        .and_then(|_| match &cur {
                            Ty::Adt(_, args) if args.len() == 1 => Some(args[0].clone()),
                            _ => None,
                        })
                    {
                        cur = elem;
                    } else {
                        return false;
                    }
                }
                ast::OpticSeg::Incomplete(_) => return false,
            }
        }
        false
    }

    fn resolve_optic_plan(
        &mut self,
        segs: &[ast::OpticSeg],
        ix_keys: &[(LocalId, Ty, ast::Span)],
        initial_s: Option<&Ty>,
        initial_t: Option<&Ty>,
        span: ast::Span,
    ) -> Result<ResolvedOpticPlan> {
        if segs.is_empty() {
            return Err(Error::at(span, "empty optic path"));
        }
        let s0 = match initial_s {
            Some(t) => self.uni.zonk(t),
            None => self.uni.fresh(),
        };
        let t0 = match initial_t {
            Some(t) => self.uni.zonk(t),
            None => self.uni.fresh(),
        };
        let mut cur_s = s0.clone();
        let mut cur_t = t0.clone();
        let mut steps_meta: Vec<(usize, usize)> = Vec::new();
        // We link step `i`'s output `(a_i, b_i)` to step `i+1`'s input `(s_{i+1}, t_{i+1})`,
        // propagating `t_{i+1}` back into `t_i` if needed.
        // Because `cur_t` is a meta unified with `step.t_ty` at every step, unification updates
        // outer `t` parameters automatically!
        let mut steps: Vec<OpticStep> = Vec::with_capacity(segs.len());
        let mut cum_kind = "K_Iso";
        let mut ix_tys: Vec<Ty> = Vec::new();
        let mut facts: Vec<OpticSegmentFact> = Vec::new();
        let mut tc_fact: Option<OpticTypeChangeFact> = None;
        let mut ix_cursor = 0usize;

        for seg in segs {
            let step_s = self.uni.zonk(&cur_s);
            let step_t = self.uni.zonk(&cur_t);
            let prev_kind = cum_kind;
            match seg {
                ast::OpticSeg::Incomplete(ispan) => {
                    return Err(Error::at(
                        *ispan,
                        "incomplete optic path ending with `.`",
                    ));
                }
                ast::OpticSeg::Field(fname) => {
                    let Ty::Adt(adt_id, _) = &step_s else {
                        return Err(Error::at(
                            fname.span,
                            crate::diagnostic!(
                                "cannot access field `.{}` on non-record type `{}`",
                                fname.text,
                                step_s
                            ),
                        ));
                    };
                    let (info, v) = self.resolve_record_for_adt(adt_id, fname.span)?;
                    let (field_names, erased_vec, dep_refs) = self.record_field_metadata(&info, &v)?;
                    let Some(fidx) = field_names.iter().position(|f| f == &fname.text) else {
                        let near = field_names
                            .iter()
                            .min_by_key(|f| Self::optic_edit_distance(f, &fname.text))
                            .filter(|f| Self::optic_edit_distance(f, &fname.text) <= 2);
                        let hint = near
                            .map(|f| format!(" (did you mean `{f}`?)"))
                            .unwrap_or_default();
                        return Err(Error::at(
                            fname.span,
                            format!("record `{}` has no field `{}`{hint}", info.name, fname.text),
                        ));
                    };
                    if erased_vec[fidx] {
                        return Err(Error::at(
                            fname.span,
                            format!("cannot focus erased proof/index field `{}` in optic", fname.text),
                        ));
                    }
                    let runtime_idx = erased_vec[..fidx].iter().filter(|e| !**e).count();
                    let codata = self
                        .codata_types
                        .contains(&(info.module.clone(), info.name.clone()));
                    let read_only_reason = if codata {
                        Some(format!("codata `{}` observations are read-only Getter", info.name))
                    } else {
                        dep_refs[fidx].as_ref().map(|later| {
                            format!(
                                "field `{}` is referenced by dependent field `{later}`, so `.{}` is a read-only Getter",
                                fname.text, fname.text
                            )
                        })
                    };
                    let step_kind = if read_only_reason.is_some() {
                        "K_Getter"
                    } else {
                        "K_Lens"
                    };
                    cum_kind = Self::optic_join_kind(prev_kind, step_kind).ok_or_else(|| {
                        Error::at(
                            fname.span,
                            format!(
                                "cannot compose {} optic with {} `.{}`",
                                Self::optic_display_kind(prev_kind),
                                Self::optic_display_kind(step_kind),
                                fname.text
                            ),
                        )
                    })?;
                    let reason = read_only_reason
                        .clone()
                        .unwrap_or_else(|| format!("record field lens ({})", Self::optic_focus_desc(cum_kind)));
                    if cum_kind != prev_kind {
                        facts.push(OpticSegmentFact {
                            seg_text: format!(".{}", fname.text),
                            span: fname.span,
                            prev_kind,
                            new_kind: cum_kind,
                            reason,
                        });
                    }
                    let s_args = match &step_s {
                        Ty::Adt(_, a) => a.clone(),
                        _ => Vec::new(),
                    };
                    let shares = self.record_field_exclusive_param_shares(&v, &field_names, fidx);
                    let t_args: Vec<Ty> = if read_only_reason.is_some() {
                        s_args.clone()
                    } else {
                        s_args
                            .iter()
                            .enumerate()
                            .map(|(pi, sa)| {
                                if shares.get(pi).is_some_and(|s| s.is_some()) {
                                    sa.clone()
                                } else {
                                    self.uni.fresh()
                                }
                            })
                            .collect()
                    };
                    for (pi, shared) in shares.iter().enumerate() {
                        if let Some(sf) = shared {
                            if tc_fact.is_none() {
                                let pname = v.scheme.params.get(pi).map(String::as_str).unwrap_or("a");
                                tc_fact = Some(OpticTypeChangeFact {
                                    seg_text: format!(".{}", fname.text),
                                    record_or_adt: info.name.clone(),
                                    type_param: pname.to_string(),
                                    shared_member: sf.clone(),
                                });
                            }
                        }
                    }
                    let built_t = Ty::Adt(adt_id.clone(), t_args.clone());
                    self.uni.unify(&step_t, &built_t).map_err(|m| Error::at(fname.span, m))?;

                    let f_in = self.record_instantiated_fields(&v, &s_args, &field_names, &erased_vec);
                    let f_out = self.record_instantiated_fields(&v, &t_args, &field_names, &erased_vec);
                    let a_ty = f_in[fidx].clone();
                    let b_ty = f_out[fidx].clone();
                    let rt_in: Vec<Ty> = f_in
                        .iter()
                        .zip(&erased_vec)
                        .filter(|(_, e)| !**e)
                        .map(|(t, _)| t.clone())
                        .collect();
                    let rt_out: Vec<Ty> = f_out
                        .iter()
                        .zip(&erased_vec)
                        .filter(|(_, e)| !**e)
                        .map(|(t, _)| t.clone())
                        .collect();
                    let ctor_gid = fn_id(&v.module, &v.name);
                    steps.push(OpticStep::Field {
                        info,
                        ctor_gid,
                        ctor_ptys_in: s_args,
                        ctor_ptys_out: t_args,
                        field_name: fname.text.clone(),
                        field_idx: fidx,
                        runtime_idx,
                        all_runtime_tys_in: rt_in,
                        all_runtime_tys_out: rt_out,
                        codata,
                        read_only_reason,
                        s_ty: step_s,
                        t_ty: built_t,
                        a_ty: a_ty.clone(),
                        b_ty: b_ty.clone(),
                    });
                    cur_s = a_ty;
                    cur_t = b_ty;
                }
                ast::OpticSeg::Ctor(cname) => {
                    let Ty::Adt(adt_id, s_args) = &step_s else {
                        return Err(Error::at(
                            cname.span,
                            crate::diagnostic!(
                                "cannot match constructor `.{}` on non-ADT type `{}`",
                                cname.text,
                                step_s
                            ),
                        ));
                    };
                    let info = self
                        .lookup_known_type(adt_id)
                        .map_err(|e| Error::at(cname.span, e.message))?;
                    if self
                        .codata_types
                        .contains(&(info.module.clone(), info.name.clone()))
                    {
                        return Err(Error::at(
                            cname.span,
                            format!("codata `{}` has no constructor patterns", info.name),
                        ));
                    }
                    let Some((_, ctor_tag)) = info.ctors.iter().find(|(c, _)| c == &cname.text).map(|(c, t)| (c, *t)) else {
                        let avail: Vec<&str> = info.ctors.iter().map(|(c, _)| c.as_str()).collect();
                        return Err(Error::at(
                            cname.span,
                            format!(
                                "type `{}` has no constructor `{}` (available: `{}`)",
                                info.name,
                                cname.text,
                                avail.join("`, `")
                            ),
                        ));
                    };
                    let v = self
                        .qualified
                        .get(&(info.module.clone(), cname.text.clone()))
                        .cloned()
                        .ok_or_else(|| Error::at(cname.span, format!("unknown constructor `{}`", cname.text)))?;
                    let step_kind = "K_Prism";
                    cum_kind = Self::optic_join_kind(prev_kind, step_kind).ok_or_else(|| {
                        Error::at(
                            cname.span,
                            format!(
                                "cannot compose {} optic with Prism `.{}`",
                                Self::optic_display_kind(prev_kind),
                                cname.text
                            ),
                        )
                    })?;
                    if cum_kind != prev_kind {
                        facts.push(OpticSegmentFact {
                            seg_text: format!(".{}", cname.text),
                            span: cname.span,
                            prev_kind,
                            new_kind: cum_kind,
                            reason: format!(
                                "constructor prism weakens this optic to {} ({})",
                                Self::optic_display_kind(cum_kind),
                                Self::optic_focus_desc(cum_kind)
                            ),
                        });
                    }
                    let shares = self.adt_ctor_exclusive_param_shares(&info, &cname.text, &v);
                    let mut type_changing = false;
                    let t_args: Vec<Ty> = s_args
                        .iter()
                        .enumerate()
                        .map(|(pi, sa)| {
                            if shares.get(pi).is_some_and(|s| s.is_some()) {
                                sa.clone()
                            } else {
                                type_changing = true;
                                self.uni.fresh()
                            }
                        })
                        .collect();
                    let built_t = Ty::Adt(adt_id.clone(), t_args.clone());
                    self.uni.unify(&step_t, &built_t).map_err(|m| Error::at(cname.span, m))?;

                    let ctor_fields_in = {
                        let mut map = HashMap::new();
                        for (p, a) in v.scheme.params.iter().zip(s_args.iter()) {
                            map.insert(p.clone(), a.clone());
                        }
                        let mut out = Vec::new();
                        let mut cur = &v.scheme.ty;
                        loop {
                            match cur {
                                Ty::Fun(dom, _, _, cod) | Ty::Pi { dom, cod, .. } => {
                                    let dt = Self::subst_ty(dom, &map);
                                    if !erased_ty(&dt) {
                                        out.push(dt);
                                    }
                                    cur = cod;
                                }
                                _ => break,
                            }
                        }
                        out
                    };
                    let ctor_fields_out = {
                        let mut map = HashMap::new();
                        for (p, a) in v.scheme.params.iter().zip(t_args.iter()) {
                            map.insert(p.clone(), a.clone());
                        }
                        let mut out = Vec::new();
                        let mut cur = &v.scheme.ty;
                        loop {
                            match cur {
                                Ty::Fun(dom, _, _, cod) | Ty::Pi { dom, cod, .. } => {
                                    let dt = Self::subst_ty(dom, &map);
                                    if !erased_ty(&dt) {
                                        out.push(dt);
                                    }
                                    cur = cod;
                                }
                                _ => break,
                            }
                        }
                        out
                    };
                    let runtime_arity = ctor_fields_in.len();
                    let a_ty = match ctor_fields_in.as_slice() {
                        [] => Ty::Unit,
                        [single] => single.clone(),
                        many => Ty::Tuple(many.to_vec()),
                    };
                    let b_ty = match ctor_fields_out.as_slice() {
                        [] => Ty::Unit,
                        [single] => single.clone(),
                        many => Ty::Tuple(many.to_vec()),
                    };
                    let s_args_cloned = s_args.clone();
                    let adt_id_cloned = adt_id.clone();
                    steps.push(OpticStep::Ctor {
                        info,
                        ctor_gid: fn_id(&v.module, &v.name),
                        ctor_name: cname.text.clone(),
                        ctor_tag,
                        runtime_arity,
                        field_tys_in: ctor_fields_in,
                        field_tys_out: ctor_fields_out,
                        s_ty: step_s,
                        t_ty: built_t,
                        a_ty: a_ty.clone(),
                        b_ty: b_ty.clone(),
                        s_args: s_args_cloned,
                        t_args,
                        type_changing,
                    });
                    let _ = adt_id_cloned;
                    cur_s = a_ty;
                    cur_t = b_ty;
                }
                ast::OpticSeg::Each(espan) => {
                    let step_kind = "K_Traversal";
                    cum_kind = Self::optic_join_kind(prev_kind, step_kind).ok_or_else(|| {
                        Error::at(
                            *espan,
                            format!(
                                "cannot compose {} optic with Traversal `.[]`",
                                Self::optic_display_kind(prev_kind)
                            ),
                        )
                    })?;
                    if cum_kind != prev_kind {
                        facts.push(OpticSegmentFact {
                            seg_text: ".[]".to_string(),
                            span: *espan,
                            prev_kind,
                            new_kind: cum_kind,
                            reason: format!(
                                "traversal `.[]` weakens this optic to {} ({})",
                                Self::optic_display_kind(cum_kind),
                                Self::optic_focus_desc(cum_kind)
                            ),
                        });
                    }
                    let list_match = self.resolved_list_type_and_ctors(*espan).ok().filter(|(lid, ..)| {
                        matches!(&step_s, Ty::Adt(sid, _) if sid.as_str() == lid.as_str())
                    });
                    let opt_match = if list_match.is_none() {
                        self.resolved_option_type_and_ctors(*espan).ok().filter(|(oid, ..)| {
                            matches!(&step_s, Ty::Adt(sid, _) if sid.as_str() == oid.as_str())
                        })
                    } else {
                        None
                    };
                    if let Some((list_id, nil_gid, cons_gid, nil_tag, cons_tag)) = list_match {
                        let a_ty = match &step_s {
                            Ty::Adt(_, args) if args.len() == 1 => args[0].clone(),
                            _ => self.uni.fresh(),
                        };
                        let b_ty = self.uni.fresh();
                        let built_t = Ty::Adt(list_id.clone().into(), vec![b_ty.clone()]);
                        self.uni.unify(&step_t, &built_t).map_err(|m| Error::at(*espan, m))?;
                        ix_tys.push(Ty::Nat);
                        steps.push(OpticStep::ListEach {
                            list_id,
                            nil_gid,
                            cons_gid,
                            nil_tag,
                            cons_tag,
                            a_ty: a_ty.clone(),
                            b_ty: b_ty.clone(),
                            s_ty: step_s,
                            t_ty: built_t,
                        });
                        cur_s = a_ty;
                        cur_t = b_ty;
                    } else if let Some((opt_id, none_gid, some_gid, none_tag, some_tag)) = opt_match {
                        let a_ty = match &step_s {
                            Ty::Adt(_, args) if args.len() == 1 => args[0].clone(),
                            _ => self.uni.fresh(),
                        };
                        let b_ty = self.uni.fresh();
                        let built_t = Ty::Adt(opt_id.clone().into(), vec![b_ty.clone()]);
                        self.uni.unify(&step_t, &built_t).map_err(|m| Error::at(*espan, m))?;
                        steps.push(OpticStep::OptionEach {
                            opt_id,
                            none_gid,
                            some_gid,
                            none_tag,
                            some_tag,
                            a_ty: a_ty.clone(),
                            b_ty: b_ty.clone(),
                            s_ty: step_s,
                            t_ty: built_t,
                        });
                        cur_s = a_ty;
                        cur_t = b_ty;
                    } else {
                        let i_ty = self.uni.fresh();
                        let a_ty = self.uni.fresh();
                        let b_ty = self.uni.fresh();
                        let each_class = ClassApp {
                            class: "Each".into(),
                            args: vec![
                                step_s.clone(),
                                step_t.clone(),
                                i_ty.clone(),
                                a_ty.clone(),
                                b_ty.clone(),
                            ],
                        };
                        let fold_want = self.want_counter;
                        self.want_counter += 1;
                        self.wants.push(Want {
                            id: fold_want,
                            class: each_class.clone(),
                            scope: Vec::new(),
                            span: *espan,
                            method: false,
                            method_slot: None,
                            evidence_index: None,
                            solved: None,
                            in_cancellable_scope: self.cancellable_scope_depth > 0,
                            unguarded_in_diverges: self.cur_def_diverges_span.is_some()
                                && !self.branch_has_cancel_checkpoint,
                        });
                        let over_want = self.want_counter;
                        self.want_counter += 1;
                        self.wants.push(Want {
                            id: over_want,
                            class: each_class,
                            scope: Vec::new(),
                            span: *espan,
                            method: false,
                            method_slot: None,
                            evidence_index: None,
                            solved: None,
                            in_cancellable_scope: self.cancellable_scope_depth > 0,
                            unguarded_in_diverges: self.cur_def_diverges_span.is_some()
                                && !self.branch_has_cancel_checkpoint,
                        });
                        ix_tys.push(i_ty.clone());
                        steps.push(OpticStep::ClassEach {
                            s_ty: step_s,
                            t_ty: step_t,
                            i_ty,
                            a_ty: a_ty.clone(),
                            b_ty: b_ty.clone(),
                            dict_fold_hole: fold_want,
                            dict_over_hole: over_want,
                        });
                        cur_s = a_ty;
                        cur_t = b_ty;
                    }
                }
                ast::OpticSeg::Ix(_, kspan) => {
                    let (key_local, ref key_ty_ref, _) = ix_keys[ix_cursor];
                    let key_ty = key_ty_ref.clone();
                    ix_cursor += 1;
                    let step_kind = "K_Affine";
                    cum_kind = Self::optic_join_kind(prev_kind, step_kind).ok_or_else(|| {
                        Error::at(
                            *kspan,
                            format!(
                                "cannot compose {} optic with indexed Affine `.[_]`",
                                Self::optic_display_kind(prev_kind)
                            ),
                        )
                    })?;
                    if cum_kind != prev_kind {
                        facts.push(OpticSegmentFact {
                            seg_text: ".[_]".to_string(),
                            span: *kspan,
                            prev_kind,
                            new_kind: cum_kind,
                            reason: format!(
                                "index `.[_]` weakens this optic to {} ({})",
                                Self::optic_display_kind(cum_kind),
                                Self::optic_focus_desc(cum_kind)
                            ),
                        });
                    }
                    // `.[k]` is strictly type-preserving!
                    self.uni.unify(&step_s, &step_t).map_err(|m| Error::at(*kspan, m))?;
                    let list_match = self.resolved_list_type_and_ctors(*kspan).ok().filter(|(lid, ..)| {
                        matches!(&step_s, Ty::Adt(sid, _) if sid.as_str() == lid.as_str())
                    });
                    if let Some((list_id, nil_gid, cons_gid, nil_tag, cons_tag)) = list_match {
                        self.uni
                            .unify(&key_ty, &Ty::Nat)
                            .map_err(|m| Error::at(*kspan, m))?;
                        let a_ty = match &step_s {
                            Ty::Adt(_, args) if args.len() == 1 => args[0].clone(),
                            _ => self.uni.fresh(),
                        };
                        ix_tys.push(Ty::Nat);
                        steps.push(OpticStep::ListIx {
                            list_id,
                            nil_gid,
                            cons_gid,
                            nil_tag,
                            cons_tag,
                            key_local,
                            a_ty: a_ty.clone(),
                            s_ty: step_s,
                        });
                        cur_s = a_ty.clone();
                        cur_t = a_ty;
                    } else {
                        let a_ty = self.uni.fresh();
                        let ix_class = ClassApp {
                            class: "Ix".into(),
                            args: vec![step_s.clone(), key_ty.clone(), a_ty.clone()],
                        };
                        let p_want = self.want_counter;
                        self.want_counter += 1;
                        self.wants.push(Want {
                            id: p_want,
                            class: ix_class.clone(),
                            scope: Vec::new(),
                            span: *kspan,
                            method: false,
                            method_slot: None,
                            evidence_index: None,
                            solved: None,
                            in_cancellable_scope: self.cancellable_scope_depth > 0,
                            unguarded_in_diverges: self.cur_def_diverges_span.is_some()
                                && !self.branch_has_cancel_checkpoint,
                        });
                        let o_want = self.want_counter;
                        self.want_counter += 1;
                        self.wants.push(Want {
                            id: o_want,
                            class: ix_class,
                            scope: Vec::new(),
                            span: *kspan,
                            method: false,
                            method_slot: None,
                            evidence_index: None,
                            solved: None,
                            in_cancellable_scope: self.cancellable_scope_depth > 0,
                            unguarded_in_diverges: self.cur_def_diverges_span.is_some()
                                && !self.branch_has_cancel_checkpoint,
                        });
                        ix_tys.push(self.uni.zonk(&key_ty));
                        steps.push(OpticStep::ClassIx {
                            s_ty: step_s,
                            key_ty,
                            a_ty: a_ty.clone(),
                            key_local,
                            dict_preview_hole: p_want,
                            dict_over_hole: o_want,
                        });
                        cur_s = a_ty.clone();
                        cur_t = a_ty;
                    }
                }
            }
            steps_meta.push((steps.len() - 1, ix_tys.len()));
        }
        let a_ty = self.uni.zonk(&cur_s);
        let b_ty = self.uni.zonk(&cur_t);
        Ok(ResolvedOpticPlan {
            steps,
            cum_kind,
            ix_tys,
            s_ty: self.uni.zonk(&s0),
            t_ty: self.uni.zonk(&t0),
            a_ty,
            b_ty,
            provenance: (facts, tc_fact),
        })
    }

    fn emit_nat_lit(&self, n: i64) -> ECore {
        ECore::App(
            Box::new(ECore::Prim(PrimOp::Nat(NatOp::FromI64))),
            vec![ECore::Int(n)],
        )
    }

    // Optics bind source fields, just like ordinary constructor patterns.
    // The record may store several slots per field, or all fields in one word.
    fn optic_ctor_alt(
        &mut self,
        info: &TypeKind,
        ty: &Ty,
        tag: usize,
        locals: Vec<LocalId>,
        body: ECore,
    ) -> CAlt<ECore> {
        if let Some(plan) = self.unpacked_record(info).cloned() {
            let (slots, body) = plan.pattern(locals, body, self);
            return CAlt::new(CPat::con(tag, slots), body);
        }
        if info.fields.is_some() {
            if let Some([(_, _, NicheCtorPlan::Packed { fields, .. })]) =
                self.niche_plan(info).map(|p| p.by_tag.as_slice())
            {
                let fields = fields.clone();
                let word = self.fresh_local();
                self.note_local_ty(word, ty);
                let bindings = locals.into_iter().zip(&fields)
                    .map(|(local, field)| (local, decode_packed_field_ecore(field, word)))
                    .collect();
                return CAlt::new(CPat::Var(word, Class::Raw), wrap_lets(bindings, body));
            }
        }
        if self.unboxed_payload(info).is_some() && locals.len() == 1 {
            CAlt::new(CPat::Var(locals[0], Class::Raw), body)
        } else {
            CAlt::new(CPat::con(tag, locals), body)
        }
    }

    fn emit_optic_getter_chain(&mut self, steps: &[OpticStep], mut cur: ECore, span: ast::Span) -> Result<ECore> {
        for step in steps {
            let OpticStep::Field {
                info,
                runtime_idx,
                all_runtime_tys_in,
                codata,
                s_ty,
                a_ty,
                ..
            } = step
            else {
                return Err(Error::at(span, "internal error: non-getter step in direct optic getter"));
            };
            let scrut_local = self.fresh_local();
            self.note_local_ty(scrut_local, s_ty);
            let before_tys = all_runtime_tys_in[..*runtime_idx].to_vec();
            let stored_ty = if *codata {
                Ty::fun(Ty::Unit, a_ty.clone())
            } else {
                a_ty.clone()
            };
            let proj = self.project_single_ctor_field(
                info,
                scrut_local,
                s_ty,
                *runtime_idx,
                &stored_ty,
                &before_tys,
                span,
            )?;
            let projected = if *codata {
                app_spine(proj, vec![ECore::Unit])
            } else {
                proj
            };
            cur = ECore::Let(scrut_local, Box::new(cur), Box::new(projected));
        }
        Ok(cur)
    }

    #[crate::grows_stack]
    fn emit_optic_collect_seq_steps(
        &mut self,
        steps: &[OpticStep],
        ix_vars: Vec<(LocalId, Ty)>,
        cur_core: ECore,
        span: ast::Span,
    ) -> Result<ECore> {
        let (nil_gid, cons_gid, _, _) = self.resolved_opticseq_ctors();
        if steps.is_empty() {
            let ix_pairs: Vec<(ECore, Ty)> = ix_vars
                .iter()
                .map(|(l, t)| (ECore::Var(*l), t.clone()))
                .collect();
            let (ix_ecore, ix_ty) = self.pack_ix_tuple_ecore(ix_pairs, span)?;
            let a_ty = ix_vars
                .last()
                .map(|_| Ty::Unit)
                .unwrap_or(Ty::Unit);
            let _ = a_ty;
            // Wrap `(ix, val)` in OpticCons((ix, val), OpticNil)
            let pair_gid = self.tuple_ctor(2, span)?;
            let val_local = self.fresh_local();
            let val_ty = self.uni.fresh();
            self.note_local_ty(val_local, &val_ty);
            let pair_tys = vec![ix_ty.clone(), val_ty];
            let pair_core = app_spine(
                ECore::Ctor(pair_gid, pair_tys.clone()),
                vec![ix_ecore, ECore::Var(val_local)],
            );
            let elem_ty = Ty::Tuple(pair_tys);
            let nil_core = ECore::Ctor(nil_gid, vec![elem_ty.clone()]);
            let cons_core = app_spine(ECore::Ctor(cons_gid, vec![elem_ty]), vec![pair_core, nil_core]);
            return Ok(ECore::Let(val_local, Box::new(cur_core), Box::new(cons_core)));
        }
        let head = &steps[0];
        let rest = &steps[1..];
        match head {
            OpticStep::Field { a_ty, .. } => {
                let field_core = self.emit_optic_getter_chain(std::slice::from_ref(head), cur_core, span)?;
                if rest.is_empty() {
                    return self.emit_optic_collect_leaf(ix_vars, field_core, a_ty, span);
                }
                self.emit_optic_collect_seq_steps(rest, ix_vars, field_core, span)
            }
            OpticStep::Ctor {
                info,
                ctor_tag,
                field_tys_in,
                s_ty,
                a_ty,
                ..
            } => {
                let scrut_l = self.fresh_local();
                self.note_local_ty(scrut_l, s_ty);
                let mut field_locals = Vec::with_capacity(field_tys_in.len());
                for ft in field_tys_in {
                    let fl = self.fresh_local();
                    self.note_local_ty(fl, ft);
                    field_locals.push(fl);
                }
                let payload = match field_locals.as_slice() {
                    [] => ECore::Unit,
                    [single] => ECore::Var(*single),
                    many => {
                        let gid = self.tuple_ctor(many.len(), span)?;
                        app_spine(
                            ECore::Ctor(gid, field_tys_in.clone()),
                            many.iter().map(|l| ECore::Var(*l)).collect(),
                        )
                    }
                };
                let match_body = if rest.is_empty() {
                    self.emit_optic_collect_leaf(ix_vars, payload, a_ty, span)?
                } else {
                    self.emit_optic_collect_seq_steps(rest, ix_vars, payload, span)?
                };
                let nil_ty = Ty::Tuple(vec![Ty::Unit, Ty::Unit]);
                let wild_nil = ECore::Ctor(nil_gid, vec![nil_ty]);
                Ok(ECore::Let(
                    scrut_l,
                    Box::new(cur_core),
                    Box::new(ECore::Case {
                        scrut: Box::new(ECore::Var(scrut_l)),
                        alts: vec![
                            self.optic_ctor_alt(info, s_ty, *ctor_tag, field_locals, match_body),
                            CAlt::new(CPat::Wild, wild_nil),
                        ],
                    }),
                ))
            }
            OpticStep::OptionEach {
                none_tag,
                some_tag,
                a_ty,
                s_ty,
                ..
            } => {
                let scrut_l = self.fresh_local();
                self.note_local_ty(scrut_l, s_ty);
                let x_l = self.fresh_local();
                self.note_local_ty(x_l, a_ty);
                let some_body = if rest.is_empty() {
                    self.emit_optic_collect_leaf(ix_vars, ECore::Var(x_l), a_ty, span)?
                } else {
                    self.emit_optic_collect_seq_steps(rest, ix_vars, ECore::Var(x_l), span)?
                };
                let wild_nil = ECore::Ctor(nil_gid, vec![Ty::Unit]);
                Ok(ECore::Let(
                    scrut_l,
                    Box::new(cur_core),
                    Box::new(ECore::Case {
                        scrut: Box::new(ECore::Var(scrut_l)),
                        alts: vec![
                            CAlt::new(CPat::con(*none_tag, Vec::new()), wild_nil),
                            CAlt::new(CPat::con(*some_tag, vec![x_l]), some_body),
                        ],
                    }),
                ))
            }
            OpticStep::ListEach {
                nil_tag,
                cons_tag,
                a_ty,
                s_ty,
                ..
            } => {
                // Build a recursive `pending_rec` loop that traverses the list and appends sub-sequences.
                let append_gid = self.optic_unit_id("seq_app");
                let box_pair_ty = Ty::Tuple(vec![Ty::Unit, Ty::Unit]);
                let box_seq_ty = Ty::Adt("OpticSeq".into(), vec![box_pair_ty.clone()]);
                let p_xs = self.fresh_local();
                let p_ys = self.fresh_local();
                let p_h = self.fresh_local();
                let p_t = self.fresh_local();
                self.note_local_ty(p_xs, &box_seq_ty);
                self.note_local_ty(p_ys, &box_seq_ty);
                self.note_local_ty(p_h, &box_pair_ty);
                self.note_local_ty(p_t, &box_seq_ty);
                let rec_tail = app_spine(
                    ECore::MkClos { fn_id: append_gid.clone(), env: Vec::new() },
                    vec![ECore::Var(p_t), ECore::Var(p_ys)],
                );
                let append_body = ECore::Case {
                    scrut: Box::new(ECore::Var(p_xs)),
                    alts: vec![
                        CAlt::new(CPat::con(0, Vec::new()), ECore::Var(p_ys)),
                        CAlt::new(
                            CPat::con(1, vec![p_h, p_t]),
                            app_spine(
                                ECore::Ctor(cons_gid.clone(), vec![box_pair_ty.clone()]),
                                vec![ECore::Var(p_h), rec_tail],
                            ),
                        ),
                    ],
                };
                self.pending_rec.push((
                    append_gid.clone(),
                    ECore::Lam {
                        params: vec![p_xs, p_ys],
                        body: Box::new(append_body),
                    },
                ));

                let loop_gid = self.optic_unit_id("each_col");
                let idx_l = self.fresh_local();
                let list_l = self.fresh_local();
                let hd_l = self.fresh_local();
                let tl_l = self.fresh_local();
                self.note_local_ty(idx_l, &Ty::Nat);
                self.note_local_ty(list_l, s_ty);
                self.note_local_ty(hd_l, a_ty);
                self.note_local_ty(tl_l, s_ty);
                let mut inner_ix = ix_vars.clone();
                inner_ix.push((idx_l, Ty::Nat));
                let hd_seq = if rest.is_empty() {
                    self.emit_optic_collect_leaf(inner_ix, ECore::Var(hd_l), a_ty, span)?
                } else {
                    self.emit_optic_collect_seq_steps(rest, inner_ix, ECore::Var(hd_l), span)?
                };
                let next_idx = ECore::App(
                    Box::new(ECore::Prim(PrimOp::Nat(NatOp::Add))),
                    vec![ECore::Var(idx_l), self.emit_nat_lit(1)],
                );
                // Find free outer locals in `hd_seq` (captured ix_vars/key_locals)
                let mut free_l = Vec::new();
                let mut bound_l = vec![idx_l, list_l, hd_l, tl_l];
                free_locals(&hd_seq, &mut bound_l, &mut free_l);
                free_l.sort_by_key(|l| l.0);
                let rec_clos = ECore::MkClos {
                    fn_id: loop_gid.clone(),
                    env: free_l.iter().map(|l| ECore::Var(*l)).collect(),
                };
                let tl_seq = app_spine(rec_clos, vec![next_idx, ECore::Var(tl_l)]);
                let appended = app_spine(
                    ECore::MkClos { fn_id: append_gid, env: Vec::new() },
                    vec![hd_seq, tl_seq],
                );
                let loop_body = ECore::Case {
                    scrut: Box::new(ECore::Var(list_l)),
                    alts: vec![
                        CAlt::new(CPat::con(*nil_tag, Vec::new()), ECore::Ctor(nil_gid, vec![box_pair_ty])),
                        CAlt::new(CPat::con(*cons_tag, vec![hd_l, tl_l]), appended),
                    ],
                };
                self.pending_rec.push((
                    loop_gid.clone(),
                    ECore::Lam {
                        params: vec![idx_l, list_l],
                        body: Box::new(loop_body),
                    },
                ));
                let entry_clos = ECore::MkClos {
                    fn_id: loop_gid,
                    env: free_l.into_iter().map(ECore::Var).collect(),
                };
                Ok(app_spine(entry_clos, vec![self.emit_nat_lit(0), cur_core]))
            }
            OpticStep::ListIx {
                nil_tag,
                cons_tag,
                key_local,
                a_ty,
                s_ty,
                ..
            } => {
                let loop_gid = self.optic_unit_id("ix_col");
                let rem_l = self.fresh_local();
                let list_l = self.fresh_local();
                let hd_l = self.fresh_local();
                let tl_l = self.fresh_local();
                self.note_local_ty(rem_l, &Ty::Nat);
                self.note_local_ty(list_l, s_ty);
                self.note_local_ty(hd_l, a_ty);
                self.note_local_ty(tl_l, s_ty);
                let mut inner_ix = ix_vars.clone();
                inner_ix.push((*key_local, Ty::Nat));
                let hit_seq = if rest.is_empty() {
                    self.emit_optic_collect_leaf(inner_ix, ECore::Var(hd_l), a_ty, span)?
                } else {
                    self.emit_optic_collect_seq_steps(rest, inner_ix, ECore::Var(hd_l), span)?
                };
                let mut free_l = Vec::new();
                let mut bound_l = vec![rem_l, list_l, hd_l, tl_l];
                free_locals(&hit_seq, &mut bound_l, &mut free_l);
                free_l.sort_by_key(|l| l.0);
                let cmp_res = ECore::App(
                    Box::new(ECore::Prim(PrimOp::Nat(NatOp::Cmp))),
                    vec![ECore::Var(rem_l), self.emit_nat_lit(0)],
                );
                let is_zero = ECore::App(
                    Box::new(ECore::Prim(PrimOp::Cmp { ty: Scalar::I64, op: CmpOp::Eq })),
                    vec![cmp_res, ECore::Int(0)],
                );
                let next_k = ECore::App(
                    Box::new(ECore::Prim(PrimOp::Nat(NatOp::Sub))),
                    vec![ECore::Var(rem_l), self.emit_nat_lit(1)],
                );
                let rec_call = app_spine(
                    ECore::MkClos {
                        fn_id: loop_gid.clone(),
                        env: free_l.iter().map(|l| ECore::Var(*l)).collect(),
                    },
                    vec![next_k, ECore::Var(tl_l)],
                );
                let branch = ECore::If(
                    Box::new(is_zero),
                    CBranch::new(hit_seq),
                    CBranch::new(rec_call),
                );
                let loop_body = ECore::Case {
                    scrut: Box::new(ECore::Var(list_l)),
                    alts: vec![
                        CAlt::new(CPat::con(*nil_tag, Vec::new()), ECore::Ctor(nil_gid, vec![Ty::Tuple(vec![Ty::Unit, Ty::Unit])])),
                        CAlt::new(CPat::con(*cons_tag, vec![hd_l, tl_l]), branch),
                    ],
                };
                self.pending_rec.push((
                    loop_gid.clone(),
                    ECore::Lam {
                        params: vec![rem_l, list_l],
                        body: Box::new(loop_body),
                    },
                ));
                let entry_clos = ECore::MkClos {
                    fn_id: loop_gid,
                    env: free_l.into_iter().map(ECore::Var).collect(),
                };
                Ok(app_spine(entry_clos, vec![ECore::Var(*key_local), cur_core]))
            }
            OpticStep::ClassEach {
                s_ty,
                t_ty,
                i_ty,
                a_ty,
                b_ty,
                dict_fold_hole,
                ..
            } => {
                // Use each-fold to collect `OpticSeq` via append.
                let (_, _, opt_pair_nil, _) = (0, 0, nil_gid.clone(), cons_gid.clone());
                let i_l = self.fresh_local();
                let a_l = self.fresh_local();
                let acc_l = self.fresh_local();
                let box_pair_ty = Ty::Tuple(vec![Ty::Unit, Ty::Unit]);
                let seq_ty = Ty::Adt("OpticSeq".into(), vec![box_pair_ty.clone()]);
                self.note_local_ty(i_l, i_ty);
                self.note_local_ty(a_l, a_ty);
                self.note_local_ty(acc_l, &seq_ty);
                let mut inner_ix = ix_vars.clone();
                inner_ix.push((i_l, i_ty.clone()));
                let elem_seq = if rest.is_empty() {
                    self.emit_optic_collect_leaf(inner_ix, ECore::Var(a_l), a_ty, span)?
                } else {
                    self.emit_optic_collect_seq_steps(rest, inner_ix, ECore::Var(a_l), span)?
                };
                // Cons/append into acc
                let append_gid = self.optic_unit_id("cls_app");
                let p_xs = self.fresh_local();
                let p_ys = self.fresh_local();
                let p_h = self.fresh_local();
                let p_t = self.fresh_local();
                self.note_local_ty(p_xs, &seq_ty);
                self.note_local_ty(p_ys, &seq_ty);
                self.note_local_ty(p_h, &box_pair_ty);
                self.note_local_ty(p_t, &seq_ty);
                let rec_tail = app_spine(
                    ECore::MkClos { fn_id: append_gid.clone(), env: Vec::new() },
                    vec![ECore::Var(p_t), ECore::Var(p_ys)],
                );
                let append_body = ECore::Case {
                    scrut: Box::new(ECore::Var(p_xs)),
                    alts: vec![
                        CAlt::new(CPat::con(0, Vec::new()), ECore::Var(p_ys)),
                        CAlt::new(
                            CPat::con(1, vec![p_h, p_t]),
                            app_spine(
                                ECore::Ctor(cons_gid, vec![box_pair_ty.clone()]),
                                vec![ECore::Var(p_h), rec_tail],
                            ),
                        ),
                    ],
                };
                self.pending_rec.push((
                    append_gid.clone(),
                    ECore::Lam {
                        params: vec![p_xs, p_ys],
                        body: Box::new(append_body),
                    },
                ));
                let step_fn = ECore::Lam {
                    params: vec![i_l, a_l, acc_l],
                    body: Box::new(app_spine(
                        ECore::MkClos { fn_id: append_gid, env: Vec::new() },
                        vec![elem_seq, ECore::Var(acc_l)],
                    )),
                };
                let proj_fn = ECore::DictProj(
                    Box::new(ECore::Hole(*dict_fold_hole)),
                    0,
                    Some(("Each".into(), vec![seq_ty.clone()])),
                    Ty::fun(
                        Ty::fun(i_ty.clone(), Ty::fun(a_ty.clone(), Ty::fun(seq_ty.clone(), seq_ty.clone()))),
                        Ty::fun(seq_ty.clone(), Ty::fun(s_ty.clone(), seq_ty.clone())),
                    ),
                );
                let _ = (t_ty, b_ty);
                Ok(app_spine(
                    proj_fn,
                    vec![step_fn, ECore::Ctor(opt_pair_nil, vec![box_pair_ty]), cur_core],
                ))
            }
            OpticStep::ClassIx {
                s_ty,
                key_ty,
                a_ty,
                key_local,
                dict_preview_hole,
                ..
            } => {
                let (opt_id, _, _, none_tag, some_tag) = self.resolved_option_type_and_ctors(span)?;
                let x_l = self.fresh_local();
                self.note_local_ty(x_l, a_ty);
                let mut inner_ix = ix_vars;
                inner_ix.push((*key_local, key_ty.clone()));
                let some_seq = if rest.is_empty() {
                    self.emit_optic_collect_leaf(inner_ix, ECore::Var(x_l), a_ty, span)?
                } else {
                    self.emit_optic_collect_seq_steps(rest, inner_ix, ECore::Var(x_l), span)?
                };
                let proj_fn = ECore::DictProj(
                    Box::new(ECore::Hole(*dict_preview_hole)),
                    0,
                    None,
                    Ty::fun(
                        key_ty.clone(),
                        Ty::fun(s_ty.clone(), Ty::Adt(opt_id.into(), vec![a_ty.clone()])),
                    ),
                );
                let opt_core = app_spine(proj_fn, vec![ECore::Var(*key_local), cur_core]);
                Ok(ECore::Case {
                    scrut: Box::new(opt_core),
                    alts: vec![
                        CAlt::new(CPat::con(none_tag, Vec::new()), ECore::Ctor(nil_gid, vec![Ty::Tuple(vec![Ty::Unit, Ty::Unit])])),
                        CAlt::new(CPat::con(some_tag, vec![x_l]), some_seq),
                    ],
                })
            }
        }
    }

    fn emit_optic_collect_leaf(
        &mut self,
        ix_vars: Vec<(LocalId, Ty)>,
        val_core: ECore,
        val_ty: &Ty,
        span: ast::Span,
    ) -> Result<ECore> {
        let (nil_gid, cons_gid, _, _) = self.resolved_opticseq_ctors();
        let ix_pairs: Vec<(ECore, Ty)> = ix_vars
            .into_iter()
            .map(|(l, t)| (ECore::Var(l), t))
            .collect();
        let (ix_ecore, ix_ty) = self.pack_ix_tuple_ecore(ix_pairs, span)?;
        let pair_gid = self.tuple_ctor(2, span)?;
        let pair_tys = vec![ix_ty, val_ty.clone()];
        let pair_core = app_spine(ECore::Ctor(pair_gid, pair_tys.clone()), vec![ix_ecore, val_core]);
        let elem_ty = Ty::Tuple(pair_tys);
        let nil_core = ECore::Ctor(nil_gid, vec![elem_ty.clone()]);
        Ok(app_spine(
            ECore::Ctor(cons_gid, vec![elem_ty]),
            vec![pair_core, nil_core],
        ))
    }

    fn emit_optic_modify_plan<F>(
        &mut self,
        plan: &ResolvedOpticPlan,
        leaf_fn: &mut F,
        cur_core: ECore,
        span: ast::Span,
    ) -> Result<ECore>
    where
        F: FnMut(&mut Self, &[(LocalId, Ty)], ECore) -> Result<ECore>,
    {
        self.emit_optic_modify_steps(&plan.steps, Vec::new(), leaf_fn, cur_core, span)
    }

    #[crate::grows_stack]
    fn emit_optic_modify_steps<F>(
        &mut self,
        steps: &[OpticStep],
        ix_vars: Vec<(LocalId, Ty)>,
        leaf_fn: &mut F,
        cur_core: ECore,
        span: ast::Span,
    ) -> Result<ECore>
    where
        F: FnMut(&mut Self, &[(LocalId, Ty)], ECore) -> Result<ECore>,
    {
        if steps.is_empty() {
            return leaf_fn(self, &ix_vars, cur_core);
        }
        let head = &steps[0];
        let rest = &steps[1..];
        match head {
            OpticStep::Field {
                info,
                ctor_gid,
                ctor_ptys_out,
                runtime_idx,
                all_runtime_tys_in,
                s_ty,
                ..
            } => {
                let scrut_l = self.fresh_local();
                self.note_local_ty(scrut_l, s_ty);
                let ctor_tag = info
                    .ctors
                    .iter()
                    .find(|(c, _)| fn_id(&info.module, c) == *ctor_gid)
                    .map(|(_, t)| *t)
                    .unwrap_or(0);
                let mut field_locals = Vec::with_capacity(all_runtime_tys_in.len());
                for rt in all_runtime_tys_in {
                    let fl = self.fresh_local();
                    self.note_local_ty(fl, rt);
                    field_locals.push(fl);
                }
                let updated_field = self.emit_optic_modify_steps(
                    rest,
                    ix_vars,
                    leaf_fn,
                    ECore::Var(field_locals[*runtime_idx]),
                    span,
                )?;
                let mut new_args: Vec<ECore> = field_locals.iter().map(|l| ECore::Var(*l)).collect();
                new_args[*runtime_idx] = updated_field;
                let rebuilt = if let Some(&lid) = self.value_records.get(&(info.module.clone(), info.name.clone())) {
                    ECore::App(
                        Box::new(ECore::Prim(PrimOp::Value(crate::core::ValOp::Construct {
                            layout: lid,
                            arity: new_args.len() as u16,
                        }))),
                        new_args,
                    )
                } else {
                    app_spine(ECore::Ctor(ctor_gid.clone(), ctor_ptys_out.clone()), new_args)
                };
                let body = if self.value_records.contains_key(&(info.module.clone(), info.name.clone())) {
                    let mut proj_binds = Vec::new();
                    let mut before_tys = Vec::new();
                    for (ri, fl) in field_locals.iter().enumerate() {
                        let p = self.project_single_ctor_field(
                            info,
                            scrut_l,
                            s_ty,
                            ri,
                            &all_runtime_tys_in[ri],
                            &before_tys,
                            span,
                        )?;
                        proj_binds.push((*fl, p));
                        before_tys.push(all_runtime_tys_in[ri].clone());
                    }
                    wrap_lets(proj_binds, rebuilt)
                } else if self.unboxed_payload(info).is_some() && field_locals.len() == 1 {
                    ECore::Let(field_locals[0], Box::new(ECore::Var(scrut_l)), Box::new(rebuilt))
                } else {
                    ECore::Case {
                        scrut: Box::new(ECore::Var(scrut_l)),
                        alts: vec![self.optic_ctor_alt(info, s_ty, ctor_tag, field_locals, rebuilt)],
                    }
                };
                Ok(ECore::Let(scrut_l, Box::new(cur_core), Box::new(body)))
            }
            OpticStep::Ctor {
                info,
                ctor_gid,
                ctor_name,
                ctor_tag,
                runtime_arity,
                field_tys_in,
                field_tys_out,
                s_ty,
                t_args,
                s_args,
                type_changing,
                ..
            } => {
                let scrut_l = self.fresh_local();
                self.note_local_ty(scrut_l, s_ty);
                let mut field_locals = Vec::with_capacity(*runtime_arity);
                for ft in field_tys_in {
                    let fl = self.fresh_local();
                    self.note_local_ty(fl, ft);
                    field_locals.push(fl);
                }
                let payload = match field_locals.as_slice() {
                    [] => ECore::Unit,
                    [single] => ECore::Var(*single),
                    many => {
                        let gid = self.tuple_ctor(many.len(), span)?;
                        app_spine(
                            ECore::Ctor(gid, field_tys_in.clone()),
                            many.iter().map(|l| ECore::Var(*l)).collect(),
                        )
                    }
                };
                let new_payload = self.emit_optic_modify_steps(rest, ix_vars, leaf_fn, payload, span)?;
                let rebuilt = match *runtime_arity {
                    0 => {
                        let dummy = self.fresh_local();
                        self.note_local_ty(dummy, &Ty::Unit);
                        ECore::Let(
                            dummy,
                            Box::new(new_payload),
                            Box::new(ECore::Ctor(ctor_gid.clone(), t_args.clone())),
                        )
                    }
                    1 => app_spine(ECore::Ctor(ctor_gid.clone(), t_args.clone()), vec![new_payload]),
                    n => {
                        let pl = self.fresh_local();
                        let bty = Ty::Tuple(field_tys_out.clone());
                        self.note_local_ty(pl, &bty);
                        let mut elem_ls = Vec::with_capacity(n);
                        for ft in field_tys_out {
                            let el = self.fresh_local();
                            self.note_local_ty(el, ft);
                            elem_ls.push(el);
                        }
                        let rebuilt_c = app_spine(
                            ECore::Ctor(ctor_gid.clone(), t_args.clone()),
                            elem_ls.iter().map(|l| ECore::Var(*l)).collect(),
                        );
                        ECore::Let(
                            pl,
                            Box::new(new_payload),
                            Box::new(ECore::Case {
                                scrut: Box::new(ECore::Var(pl)),
                                alts: vec![CAlt::new(CPat::con(0, elem_ls), rebuilt_c)],
                            }),
                        )
                    }
                };
                let mut alts = vec![self.optic_ctor_alt(info, s_ty, *ctor_tag, field_locals, rebuilt)];
                if *type_changing {
                    for (oc_name, oc_tag) in &info.ctors {
                        if oc_name == ctor_name {
                            continue;
                        }
                        if let Some(ov) = self.qualified.get(&(info.module.clone(), oc_name.clone())).cloned() {
                            let mut map_in = HashMap::new();
                            for (p, a) in ov.scheme.params.iter().zip(s_args.iter()) {
                                map_in.insert(p.clone(), a.clone());
                            }
                            let mut o_locals = Vec::new();
                            let mut cur = &ov.scheme.ty;
                            loop {
                                match cur {
                                    Ty::Fun(dom, _, _, cod) | Ty::Pi { dom, cod, .. } => {
                                        let dt = Self::subst_ty(dom, &map_in);
                                        if !erased_ty(&dt) {
                                            let fl = self.fresh_local();
                                            self.note_local_ty(fl, &dt);
                                            o_locals.push(fl);
                                        }
                                        cur = cod;
                                    }
                                    _ => break,
                                }
                            }
                            let oc_gid = fn_id(&ov.module, &ov.name);
                            let oc_args: Vec<ECore> = o_locals.iter().map(|l| ECore::Var(*l)).collect();
                            let oc_core = if oc_args.is_empty() {
                                ECore::Ctor(oc_gid, t_args.clone())
                            } else {
                                app_spine(ECore::Ctor(oc_gid, t_args.clone()), oc_args)
                            };
                            alts.push(CAlt::new(CPat::con(*oc_tag, o_locals), oc_core));
                        }
                    }
                } else {
                    alts.push(CAlt::new(CPat::Wild, ECore::Var(scrut_l)));
                }
                Ok(ECore::Let(
                    scrut_l,
                    Box::new(cur_core),
                    Box::new(ECore::Case {
                        scrut: Box::new(ECore::Var(scrut_l)),
                        alts,
                    }),
                ))
            }
            OpticStep::OptionEach {
                none_gid,
                some_gid,
                none_tag,
                some_tag,
                a_ty,
                b_ty,
                s_ty,
                ..
            } => {
                let scrut_l = self.fresh_local();
                self.note_local_ty(scrut_l, s_ty);
                let x_l = self.fresh_local();
                self.note_local_ty(x_l, a_ty);
                let updated = self.emit_optic_modify_steps(rest, ix_vars, leaf_fn, ECore::Var(x_l), span)?;
                Ok(ECore::Let(
                    scrut_l,
                    Box::new(cur_core),
                    Box::new(ECore::Case {
                        scrut: Box::new(ECore::Var(scrut_l)),
                        alts: vec![
                            CAlt::new(
                                CPat::con(*none_tag, Vec::new()),
                                ECore::Ctor(none_gid.clone(), vec![b_ty.clone()]),
                            ),
                            CAlt::new(
                                CPat::con(*some_tag, vec![x_l]),
                                app_spine(ECore::Ctor(some_gid.clone(), vec![b_ty.clone()]), vec![updated]),
                            ),
                        ],
                    }),
                ))
            }
            OpticStep::ListEach {
                nil_gid,
                cons_gid,
                nil_tag,
                cons_tag,
                a_ty,
                b_ty,
                s_ty,
                ..
            } => {
                let loop_gid = self.optic_unit_id("each_ov");
                let idx_l = self.fresh_local();
                let list_l = self.fresh_local();
                let hd_l = self.fresh_local();
                let tl_l = self.fresh_local();
                self.note_local_ty(idx_l, &Ty::Nat);
                self.note_local_ty(list_l, s_ty);
                self.note_local_ty(hd_l, a_ty);
                self.note_local_ty(tl_l, s_ty);
                let mut inner_ix = ix_vars.clone();
                inner_ix.push((idx_l, Ty::Nat));
                let updated_hd = self.emit_optic_modify_steps(rest, inner_ix, leaf_fn, ECore::Var(hd_l), span)?;
                let mut free_l = Vec::new();
                let mut bound_l = vec![idx_l, list_l, hd_l, tl_l];
                free_locals(&updated_hd, &mut bound_l, &mut free_l);
                free_l.sort_by_key(|l| l.0);
                let next_idx = ECore::App(
                    Box::new(ECore::Prim(PrimOp::Nat(NatOp::Add))),
                    vec![ECore::Var(idx_l), self.emit_nat_lit(1)],
                );
                let updated_tl = app_spine(
                    ECore::MkClos {
                        fn_id: loop_gid.clone(),
                        env: free_l.iter().map(|l| ECore::Var(*l)).collect(),
                    },
                    vec![next_idx, ECore::Var(tl_l)],
                );
                let loop_body = ECore::Case {
                    scrut: Box::new(ECore::Var(list_l)),
                    alts: vec![
                        CAlt::new(
                            CPat::con(*nil_tag, Vec::new()),
                            ECore::Ctor(nil_gid.clone(), vec![b_ty.clone()]),
                        ),
                        CAlt::new(
                            CPat::con(*cons_tag, vec![hd_l, tl_l]),
                            app_spine(
                                ECore::Ctor(cons_gid.clone(), vec![b_ty.clone()]),
                                vec![updated_hd, updated_tl],
                            ),
                        ),
                    ],
                };
                self.pending_rec.push((
                    loop_gid.clone(),
                    ECore::Lam {
                        params: vec![idx_l, list_l],
                        body: Box::new(loop_body),
                    },
                ));
                let entry = ECore::MkClos {
                    fn_id: loop_gid,
                    env: free_l.into_iter().map(ECore::Var).collect(),
                };
                Ok(app_spine(entry, vec![self.emit_nat_lit(0), cur_core]))
            }
            OpticStep::ListIx {
                cons_gid,
                nil_gid,
                nil_tag,
                cons_tag,
                key_local,
                a_ty,
                s_ty,
                ..
            } => {
                let loop_gid = self.optic_unit_id("ix_ov");
                let rem_l = self.fresh_local();
                let list_l = self.fresh_local();
                let hd_l = self.fresh_local();
                let tl_l = self.fresh_local();
                self.note_local_ty(rem_l, &Ty::Nat);
                self.note_local_ty(list_l, s_ty);
                self.note_local_ty(hd_l, a_ty);
                self.note_local_ty(tl_l, s_ty);
                let mut inner_ix = ix_vars.clone();
                inner_ix.push((*key_local, Ty::Nat));
                let updated_hd = self.emit_optic_modify_steps(rest, inner_ix, leaf_fn, ECore::Var(hd_l), span)?;
                let mut free_l = Vec::new();
                let mut bound_l = vec![rem_l, list_l, hd_l, tl_l];
                free_locals(&updated_hd, &mut bound_l, &mut free_l);
                free_l.sort_by_key(|l| l.0);
                let cmp_res = ECore::App(
                    Box::new(ECore::Prim(PrimOp::Nat(NatOp::Cmp))),
                    vec![ECore::Var(rem_l), self.emit_nat_lit(0)],
                );
                let is_zero = ECore::App(
                    Box::new(ECore::Prim(PrimOp::Cmp { ty: Scalar::I64, op: CmpOp::Eq })),
                    vec![cmp_res, ECore::Int(0)],
                );
                let hit_cons = app_spine(
                    ECore::Ctor(cons_gid.clone(), vec![a_ty.clone()]),
                    vec![updated_hd, ECore::Var(tl_l)],
                );
                let next_k = ECore::App(
                    Box::new(ECore::Prim(PrimOp::Nat(NatOp::Sub))),
                    vec![ECore::Var(rem_l), self.emit_nat_lit(1)],
                );
                let rec_tl = app_spine(
                    ECore::MkClos {
                        fn_id: loop_gid.clone(),
                        env: free_l.iter().map(|l| ECore::Var(*l)).collect(),
                    },
                    vec![next_k, ECore::Var(tl_l)],
                );
                let miss_cons = app_spine(
                    ECore::Ctor(cons_gid.clone(), vec![a_ty.clone()]),
                    vec![ECore::Var(hd_l), rec_tl],
                );
                let branch = ECore::If(
                    Box::new(is_zero),
                    CBranch::new(hit_cons),
                    CBranch::new(miss_cons),
                );
                let loop_body = ECore::Case {
                    scrut: Box::new(ECore::Var(list_l)),
                    alts: vec![
                        CAlt::new(CPat::con(*nil_tag, Vec::new()), ECore::Ctor(nil_gid.clone(), vec![a_ty.clone()])),
                        CAlt::new(CPat::con(*cons_tag, vec![hd_l, tl_l]), branch),
                    ],
                };
                self.pending_rec.push((
                    loop_gid.clone(),
                    ECore::Lam {
                        params: vec![rem_l, list_l],
                        body: Box::new(loop_body),
                    },
                ));
                let entry = ECore::MkClos {
                    fn_id: loop_gid,
                    env: free_l.into_iter().map(ECore::Var).collect(),
                };
                Ok(app_spine(entry, vec![ECore::Var(*key_local), cur_core]))
            }
            OpticStep::ClassEach {
                s_ty,
                t_ty,
                i_ty,
                a_ty,
                b_ty,
                dict_over_hole,
                ..
            } => {
                let i_l = self.fresh_local();
                let a_l = self.fresh_local();
                self.note_local_ty(i_l, i_ty);
                self.note_local_ty(a_l, a_ty);
                let mut inner_ix = ix_vars.clone();
                inner_ix.push((i_l, i_ty.clone()));
                let body = self.emit_optic_modify_steps(rest, inner_ix, leaf_fn, ECore::Var(a_l), span)?;
                let lam = ECore::Lam {
                    params: vec![i_l, a_l],
                    body: Box::new(body),
                };
                let proj_fn = ECore::DictProj(
                    Box::new(ECore::Hole(*dict_over_hole)),
                    1,
                    None,
                    Ty::fun(
                        Ty::fun(i_ty.clone(), Ty::fun(a_ty.clone(), b_ty.clone())),
                        Ty::fun(s_ty.clone(), t_ty.clone()),
                    ),
                );
                Ok(app_spine(proj_fn, vec![lam, cur_core]))
            }
            OpticStep::ClassIx {
                s_ty,
                key_ty,
                a_ty,
                key_local,
                dict_over_hole,
                ..
            } => {
                let a_l = self.fresh_local();
                self.note_local_ty(a_l, a_ty);
                let mut inner_ix = ix_vars;
                inner_ix.push((*key_local, key_ty.clone()));
                let body = self.emit_optic_modify_steps(rest, inner_ix, leaf_fn, ECore::Var(a_l), span)?;
                let lam = ECore::Lam {
                    params: vec![a_l],
                    body: Box::new(body),
                };
                let proj_fn = ECore::DictProj(
                    Box::new(ECore::Hole(*dict_over_hole)),
                    1,
                    None,
                    Ty::fun(
                        key_ty.clone(),
                        Ty::fun(Ty::fun(a_ty.clone(), a_ty.clone()), Ty::fun(s_ty.clone(), s_ty.clone())),
                    ),
                );
                Ok(app_spine(proj_fn, vec![ECore::Var(*key_local), lam, cur_core]))
            }
        }
    }

    fn emit_optic_review_plan(&mut self, plan: &ResolvedOpticPlan, mut cur: ECore, span: ast::Span) -> Result<ECore> {
        for step in plan.steps.iter().rev() {
            let OpticStep::Ctor {
                ctor_gid,
                runtime_arity,
                field_tys_out,
                t_args,
                ..
            } = step
            else {
                return Err(Error::at(span, "internal error: non-ctor step in optic review"));
            };
            cur = match *runtime_arity {
                0 => {
                    let dummy = self.fresh_local();
                    self.note_local_ty(dummy, &Ty::Unit);
                    ECore::Let(
                        dummy,
                        Box::new(cur),
                        Box::new(ECore::Ctor(ctor_gid.clone(), t_args.clone())),
                    )
                }
                1 => app_spine(ECore::Ctor(ctor_gid.clone(), t_args.clone()), vec![cur]),
                n => {
                    let pl = self.fresh_local();
                    let pty = Ty::Tuple(field_tys_out.clone());
                    self.note_local_ty(pl, &pty);
                    let mut els = Vec::with_capacity(n);
                    for ft in field_tys_out {
                        let el = self.fresh_local();
                        self.note_local_ty(el, ft);
                        els.push(el);
                    }
                    let rebuilt = app_spine(
                        ECore::Ctor(ctor_gid.clone(), t_args.clone()),
                        els.iter().map(|l| ECore::Var(*l)).collect(),
                    );
                    ECore::Let(
                        pl,
                        Box::new(cur),
                        Box::new(ECore::Case {
                            scrut: Box::new(ECore::Var(pl)),
                            alts: vec![CAlt::new(CPat::con(0, els), rebuilt)],
                        }),
                    )
                }
            };
        }
        Ok(cur)
    }

    fn emit_first_class_optic(&mut self, plan: &ResolvedOpticPlan, span: ast::Span) -> Result<ECore> {
        let ix_tuple_ty = Self::pack_ix_tuple_type(&plan.ix_tys);
        let ix_list_ty = Self::pack_ix_list_type(&plan.ix_tys);
        let k_ty = Self::optic_kind_ctor(plan.cum_kind);
        let mk_gid = fn_id("<builtin>", "MkIxOptic");

        // 1. collect_fn : s -> OpticSeq (IxTuple is, a)
        let s_col = self.fresh_local();
        self.note_local_ty(s_col, &plan.s_ty);
        let collect_body = if Self::optic_is_subkind(plan.cum_kind, "K_Fold") {
            self.emit_optic_collect_seq_steps(&plan.steps, Vec::new(), ECore::Var(s_col), span)?
        } else {
            let (nil_gid, _, _, _) = self.resolved_opticseq_ctors();
            let pair_ty = Ty::Tuple(vec![ix_tuple_ty.clone(), plan.a_ty.clone()]);
            ECore::Ctor(nil_gid, vec![pair_ty])
        };
        let collect_fn = ECore::Lam {
            params: vec![s_col],
            body: Box::new(collect_body),
        };

        // 2. over_fn : (IxTuple is -> a -> b) -> s -> t
        let f_ov = self.fresh_local();
        let s_ov = self.fresh_local();
        let ov_fn_ty = Ty::fun(ix_tuple_ty.clone(), Ty::fun(plan.a_ty.clone(), plan.b_ty.clone()));
        self.note_local_ty(f_ov, &ov_fn_ty);
        self.note_local_ty(s_ov, &plan.s_ty);
        let over_body = if Self::optic_is_subkind(plan.cum_kind, "K_Setter") {
            self.emit_optic_modify_plan(
                plan,
                &mut |this, ix_vars, focus_core| {
                    let pairs: Vec<(ECore, Ty)> = ix_vars
                        .iter()
                        .map(|(l, t)| (ECore::Var(*l), t.clone()))
                        .collect();
                    let (ix_ecore, _) = this.pack_ix_tuple_ecore(pairs, span)?;
                    Ok(app_spine(ECore::Var(f_ov), vec![ix_ecore, focus_core]))
                },
                ECore::Var(s_ov),
                span,
            )?
        } else {
            ECore::Var(s_ov)
        };
        let over_fn = ECore::Lam {
            params: vec![f_ov, s_ov],
            body: Box::new(over_body),
        };

        // 3. review_fn : b -> t
        let b_rev = self.fresh_local();
        self.note_local_ty(b_rev, &plan.b_ty);
        let review_body = if Self::optic_is_subkind(plan.cum_kind, "K_Review") {
            self.emit_optic_review_plan(plan, ECore::Var(b_rev), span)?
        } else {
            ECore::Fault
        };
        let review_fn = ECore::Lam {
            params: vec![b_rev],
            body: Box::new(review_body),
        };

        let ptys = vec![
            k_ty,
            ix_list_ty,
            plan.s_ty.clone(),
            plan.t_ty.clone(),
            plan.a_ty.clone(),
            plan.b_ty.clone(),
        ];
        Ok(app_spine(
            ECore::Ctor(mk_gid, ptys),
            vec![collect_fn, over_fn, review_fn],
        ))
    }

    #[crate::grows_stack]
    fn infer_optic_term(
        &mut self,
        env: &mut Env,
        segs: &[ast::OpticSeg],
        span: ast::Span,
    ) -> Result<(ECore, Ty)> {
        let (binds, ix_keys) = self.eval_ix_keys_binds(env, segs)?;
        let s_ty = self.uni.fresh();
        let t_ty = self.uni.fresh();
        let a_ty = self.uni.fresh();
        let b_ty = self.uni.fresh();
        let kind_ty = self.uni.fresh();
        let is_ty = self.uni.fresh();
        let optic_ty = Ty::Adt(
            "IxOptic".into(),
            vec![
                kind_ty.clone(),
                is_ty.clone(),
                s_ty.clone(),
                t_ty.clone(),
                a_ty.clone(),
                b_ty.clone(),
            ],
        );
        let id = self.pending_optic_counter;
        self.pending_optic_counter += 1;
        let synth_name = format!("<pending_optic#{id}>");
        let captured_args: Vec<ECore> = ix_keys.iter().map(|(l, _, _)| ECore::Var(*l)).collect();
        self.pending_optics.push(PendingOptic {
            id,
            synth_name: synth_name.clone(),
            segs: segs.to_vec(),
            ix_keys,
            s_ty,
            t_ty,
            a_ty,
            b_ty,
            kind_ty,
            is_ty,
            as_getter_fn: false,
            span,
        });
        let placeholder = if captured_args.is_empty() {
            ECore::Global(GlobalId::from_interned(synth_name.into()), Vec::new())
        } else {
            ECore::App(
                Box::new(ECore::Global(GlobalId::from_interned(synth_name.into()), Vec::new())),
                captured_args,
            )
        };
        Ok((wrap_lets(binds, placeholder), optic_ty))
    }

    #[crate::grows_stack]
    fn check_optic_term(
        &mut self,
        env: &mut Env,
        segs: &[ast::OpticSeg],
        expected: &Ty,
        span: ast::Span,
    ) -> Result<ECore> {
        let (binds, ix_keys) = self.eval_ix_keys_binds(env, segs)?;
        let exp_z = self.uni.zonk(expected);
        if let Ty::Fun(dom, _mult, eff, cod) = exp_z {
            self.uni
                .unify_rows(&eff, &EffRow::pure())
                .map_err(|_| Error::at(span, "an optic coerced to a function is pure"))?;
            let dom_z = self.uni.zonk(&dom);
            if !matches!(dom_z, Ty::Meta(_)) {
                let plan = self.resolve_optic_plan(segs, &ix_keys, Some(&dom_z), Some(&dom_z), span)?;
                if !Self::optic_is_subkind(plan.cum_kind, "K_Getter") {
                    let path_s = Self::optic_path_text(segs);
                    let disp = Self::optic_display_kind(plan.cum_kind);
                    let extra = plan
                        .provenance
                        .0
                        .iter()
                        .rfind(|f| !Self::optic_is_subkind(f.new_kind, "K_Getter"))
                        .map(|f| format!(": `{}` ({})", f.seg_text, f.reason))
                        .unwrap_or_default();
                    return Err(Error::at(
                        span,
                        format!(
                            "cannot coerce optic `{path_s}` of kind `{disp}` to a function `{dom_z} -> ...`{extra}; a function requires 1 focus (`Lens`/`Getter`/`Iso`)"
                        ),
                    ));
                }
                self.uni.unify(&plan.a_ty, &cod).map_err(|m| Error::at(span, m))?;
                let s_param = self.fresh_local();
                self.note_local_ty(s_param, &plan.s_ty);
                let body = self.emit_optic_getter_chain(&plan.steps, ECore::Var(s_param), span)?;
                let lam = ECore::Lam {
                    params: vec![s_param],
                    body: Box::new(body),
                };
                return Ok(wrap_lets(binds, lam));
            }
            let id = self.pending_optic_counter;
            self.pending_optic_counter += 1;
            let synth_name = format!("<pending_optic#{id}>");
            let captured_args: Vec<ECore> = ix_keys.iter().map(|(l, _, _)| ECore::Var(*l)).collect();
            self.pending_optics.push(PendingOptic {
                id,
                synth_name: synth_name.clone(),
                segs: segs.to_vec(),
                ix_keys,
                s_ty: dom_z,
                t_ty: self.uni.fresh(),
                a_ty: (*cod).clone(),
                b_ty: (*cod).clone(),
                kind_ty: self.uni.fresh(),
                is_ty: self.uni.fresh(),
                as_getter_fn: true,
                span,
            });
            let placeholder = if captured_args.is_empty() {
                ECore::Global(GlobalId::from_interned(synth_name.into()), Vec::new())
            } else {
                ECore::App(
                    Box::new(ECore::Global(GlobalId::from_interned(synth_name.into()), Vec::new())),
                    captured_args,
                )
            };
            return Ok(wrap_lets(binds, placeholder));
        }

        let s_ty = self.uni.fresh();
        let t_ty = self.uni.fresh();
        let a_ty = self.uni.fresh();
        let b_ty = self.uni.fresh();
        let kind_ty = self.uni.fresh();
        let is_ty = self.uni.fresh();
        let optic_ty = Ty::Adt(
            "IxOptic".into(),
            vec![
                kind_ty.clone(),
                is_ty.clone(),
                s_ty.clone(),
                t_ty.clone(),
                a_ty.clone(),
                b_ty.clone(),
            ],
        );
        self.uni.unify(&optic_ty, &exp_z).map_err(|m| Error::at(span, m))?;
        let s_z = self.uni.zonk(&s_ty);
        if !matches!(s_z, Ty::Meta(_)) {
            let plan = self.resolve_optic_plan(segs, &ix_keys, Some(&s_z), Some(&self.uni.zonk(&t_ty)), span)?;
            self.uni
                .unify(&kind_ty, &Self::optic_kind_ctor(plan.cum_kind))
                .map_err(|m| Error::at(span, m))?;
            self.uni
                .unify(&is_ty, &Self::pack_ix_list_type(&plan.ix_tys))
                .map_err(|m| Error::at(span, m))?;
            self.uni.unify(&a_ty, &plan.a_ty).map_err(|m| Error::at(span, m))?;
            self.uni.unify(&b_ty, &plan.b_ty).map_err(|m| Error::at(span, m))?;
            self.optic_span_provenances
                .insert((span.line(), span.col()), plan.provenance.clone());
            let fc = self.emit_first_class_optic(&plan, span)?;
            return Ok(wrap_lets(binds, fc));
        }
        let id = self.pending_optic_counter;
        self.pending_optic_counter += 1;
        let synth_name = format!("<pending_optic#{id}>");
        let captured_args: Vec<ECore> = ix_keys.iter().map(|(l, _, _)| ECore::Var(*l)).collect();
        self.pending_optics.push(PendingOptic {
            id,
            synth_name: synth_name.clone(),
            segs: segs.to_vec(),
            ix_keys,
            s_ty,
            t_ty,
            a_ty,
            b_ty,
            kind_ty,
            is_ty,
            as_getter_fn: false,
            span,
        });
        let placeholder = if captured_args.is_empty() {
            ECore::Global(GlobalId::from_interned(synth_name.into()), Vec::new())
        } else {
            ECore::App(
                Box::new(ECore::Global(GlobalId::from_interned(synth_name.into()), Vec::new())),
                captured_args,
            )
        };
        Ok(wrap_lets(binds, placeholder))
    }

    #[crate::grows_stack]
    fn subst_pending_core(
        node: &mut ECore,
        replacements: &HashMap<String, (Vec<LocalId>, ECore)>,
    ) {
        match node {
            ECore::Global(gid, _) => {
                if let Some((kls, repl)) = replacements.get(gid.as_str()) {
                    if kls.is_empty() {
                        let mut replaced = repl.clone();
                        Self::subst_pending_core(&mut replaced, replacements);
                        *node = replaced;
                        return;
                    }
                }
            }
            ECore::App(head, args) => {
                for a in args.iter_mut() {
                    Self::subst_pending_core(a, replacements);
                }
                if let ECore::Global(gid, _) = head.as_ref() {
                    if let Some((kls, repl)) = replacements.get(gid.as_str()) {
                        if !kls.is_empty() {
                            let k = kls.len().min(args.len());
                            let mut binds = Vec::with_capacity(k);
                            for (kl, arg) in kls.iter().zip(args[..k].iter()) {
                                if !matches!(arg, ECore::Var(v) if v == kl) {
                                    binds.push((*kl, arg.clone()));
                                }
                            }
                            let mut replaced = wrap_lets(binds, repl.clone());
                            Self::subst_pending_core(&mut replaced, replacements);
                            if args.len() > k {
                                replaced = app_spine(replaced, args[k..].to_vec());
                            }
                            *node = replaced;
                            return;
                        }
                    }
                }
                Self::subst_pending_core(head, replacements);
            }
            ECore::LitFold { body, .. }
            | ECore::WithRepr { body, .. }
            | ECore::At(_, body)
            | ECore::Lam { body, .. }
            | ECore::PolyIntro { body, .. }
            | ECore::DictProj(body, ..)
            | ECore::Proj(body, ..)
            | ECore::Demand(body, ..)
            | ECore::LazyInit(_, body)
            | ECore::BoxInit(_, body, _)
            | ECore::BoxGet(body, _)
            | ECore::BoxClear(body, _)
            | ECore::RefSet(_, body, _)
            | ECore::EffCheck(body, _)
            | ECore::AbortCleanup { body, .. } => Self::subst_pending_core(body, replacements),
            ECore::HandleEvidence { handler, body, .. } => {
                Self::subst_pending_core(handler, replacements);
                Self::subst_pending_core(body, replacements);
            }
            ECore::Perform { args, .. } => {
                for a in args {
                    Self::subst_pending_core(a, replacements);
                }
            }
            ECore::Ctor(..)
            | ECore::Var(_)
            | ECore::Int(_)
            | ECore::Wide(_)
            | ECore::ConstBig { .. }
            | ECore::ConstBytes(_)
            | ECore::ConstString { .. }
            | ECore::ConstSym(_)
            | ECore::Lit(_)
            | ECore::Bool(_)
            | ECore::Unit
            | ECore::Prim(_)
            | ECore::Foreign(_)
            | ECore::Hole(_)
            | ECore::QuoteHole(_)
            | ECore::IdxPending(_)
            | ECore::Fault
            | ECore::LazyAlloc
            | ECore::BoxAlloc
            | ECore::SyntaxLit(..)
            | ECore::StrLit(_) => {}
            ECore::InstDict(_, args, _, _) | ECore::MkClos { env: args, .. } => {
                for a in args {
                    Self::subst_pending_core(a, replacements);
                }
            }
            ECore::Let(_, rhs, b) => {
                Self::subst_pending_core(rhs, replacements);
                Self::subst_pending_core(b, replacements);
            }
            ECore::Join { body, rest, .. } => {
                Self::subst_pending_core(body, replacements);
                Self::subst_pending_core(rest, replacements);
            }
            ECore::Jump { args, .. } => {
                for a in args {
                    Self::subst_pending_core(a, replacements);
                }
            }
            ECore::If(c, t, f) => {
                Self::subst_pending_core(c, replacements);
                Self::subst_pending_core(&mut t.body, replacements);
                Self::subst_pending_core(&mut f.body, replacements);
            }
            ECore::Case { scrut, alts } => {
                Self::subst_pending_core(scrut, replacements);
                for a in alts {
                    Self::subst_pending_core(&mut a.body, replacements);
                }
            }
            ECore::Quote { body, holes, .. } => {
                Self::subst_pending_core(body, replacements);
                for h in holes {
                    Self::subst_pending_core(h, replacements);
                }
            }
            ECore::DeclsQuote { holes, .. } => {
                for h in holes {
                    Self::subst_pending_core(h, replacements);
                }
            }
        }
    }

    fn resolve_pending_optic_literals(
        &mut self,
        body: &mut ECore,
        recs: &mut [(GlobalId, ECore)],
        allow_defer_on_wants: bool,
    ) -> Result<()> {
        if self.pending_optics.is_empty() {
            return Ok(());
        }
        let mut remaining = std::mem::take(&mut self.pending_optics);
        let mut replacements: HashMap<String, (Vec<LocalId>, ECore)> = HashMap::new();
        while !remaining.is_empty() {
            let mut deferred = Vec::new();
            let mut progressed = false;
            for po in remaining {
                let s_z = self.uni.zonk(&po.s_ty);
                if matches!(s_z, Ty::Meta(_)) || self.optic_segs_blocked_on_meta(&po.segs, &s_z) {
                    deferred.push(po);
                    continue;
                }
                progressed = true;
                let init_t = if po.as_getter_fn {
                    Some(s_z.clone())
                } else {
                    Some(self.uni.zonk(&po.t_ty))
                };
                let prev_span = self.uni.set_family_eq_span(Some(po.span));
                let po_res = (|| -> Result<()> {
                    let plan = self.resolve_optic_plan(&po.segs, &po.ix_keys, Some(&s_z), init_t.as_ref(), po.span)?;
                    if po.as_getter_fn {
                        if !Self::optic_is_subkind(plan.cum_kind, "K_Getter") {
                            let path_s = Self::optic_path_text(&po.segs);
                            let disp = Self::optic_display_kind(plan.cum_kind);
                            let extra = plan
                                .provenance
                                .0
                                .iter()
                                .rfind(|f| !Self::optic_is_subkind(f.new_kind, "K_Getter"))
                                .map(|f| format!(": `{}` ({})", f.seg_text, f.reason))
                                .unwrap_or_default();
                            return Err(Error::at(
                                po.span,
                                format!(
                                    "cannot coerce optic `{path_s}` of kind `{disp}` to a function{extra}; a function requires 1 focus (`Lens`/`Getter`/`Iso`)"
                                ),
                            ));
                        }
                        self.uni.unify(&plan.a_ty, &po.a_ty).map_err(|m| Error::at(po.span, m))?;
                        let s_param = self.fresh_local();
                        self.note_local_ty(s_param, &plan.s_ty);
                        let gbody = self.emit_optic_getter_chain(&plan.steps, ECore::Var(s_param), po.span)?;
                        let lam = ECore::Lam {
                            params: vec![s_param],
                            body: Box::new(gbody),
                        };
                        let key_locals: Vec<LocalId> = po.ix_keys.iter().map(|(l, _, _)| *l).collect();
                        replacements.insert(po.synth_name, (key_locals, lam));
                    } else {
                        self.uni
                            .unify(&po.kind_ty, &Self::optic_kind_ctor(plan.cum_kind))
                            .map_err(|m| Error::at(po.span, m))?;
                        self.uni
                            .unify(&po.is_ty, &Self::pack_ix_list_type(&plan.ix_tys))
                            .map_err(|m| Error::at(po.span, m))?;
                        self.uni.unify(&po.a_ty, &plan.a_ty).map_err(|m| Error::at(po.span, m))?;
                        self.uni.unify(&po.b_ty, &plan.b_ty).map_err(|m| Error::at(po.span, m))?;
                        self.optic_span_provenances
                            .insert((po.span.line(), po.span.col()), plan.provenance.clone());
                        let fc = self.emit_first_class_optic(&plan, po.span)?;
                        let key_locals: Vec<LocalId> = po.ix_keys.iter().map(|(l, _, _)| *l).collect();
                        replacements.insert(po.synth_name, (key_locals, fc));
                    }
                    Ok(())
                })();
                self.uni.set_family_eq_span(prev_span);
                po_res?;
            }
            if !progressed {
                if allow_defer_on_wants {
                    self.pending_optics = deferred;
                    break;
                }
                if let Some(po) = deferred.into_iter().next() {
                    return Err(Error::at(
                        po.span,
                        format!(
                            "cannot infer source type for optic `{}`: add a type annotation or apply it to a value",
                            Self::optic_path_text(&po.segs)
                        ),
                    ));
                }
                break;
            }
            remaining = deferred;
        }
        if !replacements.is_empty() {
            Self::subst_pending_core(body, &replacements);
            for (_, rcore) in recs.iter_mut() {
                Self::subst_pending_core(rcore, &replacements);
            }
            for (_, rcore) in self.pending_rec.iter_mut() {
                Self::subst_pending_core(rcore, &replacements);
            }
        }
        Ok(())
    }

    fn resolve_pending_optic_combinators(
        &mut self,
        body: &mut ECore,
        recs: &mut [(GlobalId, ECore)],
    ) -> Result<()> {
        if self.pending_optic_combinators.is_empty() {
            return Ok(());
        }
        let mut replacements: HashMap<String, (Vec<LocalId>, ECore)> = HashMap::new();
        let combs = std::mem::take(&mut self.pending_optic_combinators);
        for pc in combs {
            let core = if pc.op_name == "mapped" {
                let (list_id, nil_gid, cons_gid, nil_tag, cons_tag) = self.resolved_list_type_and_ctors(pc.span)?;
                let a_ty = self.uni.zonk(&pc.mapped_a.unwrap_or_else(|| self.uni.fresh()));
                let b_ty = self.uni.zonk(&pc.mapped_b.unwrap_or_else(|| self.uni.fresh()));
                let s_ty = Ty::Adt(list_id.clone().into(), vec![a_ty.clone()]);
                let t_ty = Ty::Adt(list_id.clone().into(), vec![b_ty.clone()]);
                let plan = ResolvedOpticPlan {
                    steps: vec![OpticStep::ListEach {
                        list_id,
                        nil_gid,
                        cons_gid,
                        nil_tag,
                        cons_tag,
                        a_ty: a_ty.clone(),
                        b_ty: b_ty.clone(),
                        s_ty: s_ty.clone(),
                        t_ty: t_ty.clone(),
                    }],
                    cum_kind: "K_Setter",
                    ix_tys: Vec::new(),
                    s_ty,
                    t_ty,
                    a_ty,
                    b_ty,
                    provenance: (Vec::new(), None),
                };
                let fc = self.emit_first_class_optic(&plan, pc.span)?;
                if pc.args.is_empty() {
                    fc
                } else {
                    app_spine(fc, pc.args.into_iter().map(ECore::Var).collect())
                }
            } else {
                let z_arg_tys: Vec<Ty> = pc.arg_tys.iter().map(|t| self.uni.zonk(t)).collect();
                let z_res_ty = self.uni.zonk(&pc.res_ty);
                for (l, ty) in pc.args.iter().zip(z_arg_tys.iter()) {
                    self.note_local_ty(*l, ty);
                }
                self.emit_first_class_combinator_body(
                    &pc.op_name,
                    &pc.args,
                    &z_arg_tys,
                    &z_res_ty,
                    &pc.wants,
                    pc.span,
                )?
            };
            replacements.insert(pc.synth_name, (Vec::new(), core));
        }
        Self::subst_pending_core(body, &replacements);
        for (_, rcore) in recs.iter_mut() {
            Self::subst_pending_core(rcore, &replacements);
        }
        for (_, rcore) in self.pending_rec.iter_mut() {
            Self::subst_pending_core(rcore, &replacements);
        }
        Ok(())
    }

    fn try_drain_pending_family_eqs(&mut self) -> Result<()> {
        let fallback_span = self.uni.family_eq_span().unwrap_or_else(|| ast::Span::new(0, 0));
        self.drain_pending_family_eqs_inner(fallback_span, false)
    }

    fn drain_pending_family_eqs(&mut self, span: ast::Span) -> Result<()> {
        self.drain_pending_family_eqs_inner(span, true)
    }

    fn drain_pending_family_eqs_inner(&mut self, span: ast::Span, strict: bool) -> Result<()> {
        let saved_defer = self.uni.defer_stuck_families();
        self.uni.set_defer_stuck_families(false);
        let mut pending = self.uni.take_pending_family_eqs();
        let res = (|| -> Result<()> {
            if pending.is_empty() {
                return Ok(());
            }
            let nil_ty = Ty::Adt(crate::types::PROMOTED_NIL.into(), Vec::new());
            let cons_ty = |h: Ty, t: Ty| Ty::Adt(crate::types::PROMOTED_CONS.into(), vec![h, t]);
            for _pass in 0..8 {
                if pending.is_empty() {
                    break;
                }
                let mut still = Vec::new();
                let mut progressed = false;
                for (lhs, rhs, eq_span) in pending.drain(..) {
                    let err_span = eq_span.unwrap_or(span);
                    let lz = self.uni.zonk(&lhs);
                    let rz = self.uni.zonk(&rhs);
                    if let Some((m, other)) = match (&lz, &rz) {
                        (Ty::Adt(h, args), o) if h.as_str() == "IxTuple" && args.len() == 1 => {
                            if let Ty::Meta(m) = self.uni.zonk(&args[0]) {
                                Some((m, o.clone()))
                            } else {
                                None
                            }
                        }
                        (o, Ty::Adt(h, args)) if h.as_str() == "IxTuple" && args.len() == 1 => {
                            if let Ty::Meta(m) = self.uni.zonk(&args[0]) {
                                Some((m, o.clone()))
                            } else {
                                None
                            }
                        }
                        _ => None,
                    } {
                        let other_z = self.uni.zonk(&other);
                        let is_other_family = matches!(
                            &other_z,
                            Ty::Adt(h, _) if self.uni.is_type_family(h.as_str())
                        );
                        if !is_other_family && self.uni.free_metas(&other_z).is_empty() {
                            let list_ty = match &other_z {
                                Ty::Unit => nil_ty.clone(),
                                Ty::Tuple(ts) => ts
                                    .iter()
                                    .rev()
                                    .fold(nil_ty.clone(), |acc, t| cons_ty(t.clone(), acc)),
                                t => cons_ty(t.clone(), nil_ty.clone()),
                            };
                            self.uni
                                .unify(&Ty::Meta(m), &list_ty)
                                .map_err(|msg| Error::at(err_span, msg))?;
                            progressed = true;
                            continue;
                        }
                    }
                    let lz2 = self.uni.zonk(&lhs);
                    let rz2 = self.uni.zonk(&rhs);
                    if !self.uni.free_metas(&lz2).is_empty() || !self.uni.free_metas(&rz2).is_empty() {
                        let snap = self.uni.snapshot();
                        if self.uni.unify(&lz2, &rz2).is_ok() {
                            self.uni.commit(snap);
                            progressed = true;
                        } else {
                            self.uni.rollback_to(snap);
                            still.push((lz2, rz2, eq_span));
                        }
                    } else {
                        self.uni
                            .unify(&lz2, &rz2)
                            .map_err(|msg| Error::at(err_span, msg))?;
                        progressed = true;
                    }
                }
                pending = still;
                if !progressed {
                    break;
                }
            }
            if strict {
                for (lhs, rhs, eq_span) in pending {
                    let err_span = eq_span.unwrap_or(span);
                    let lz = self.uni.zonk(&lhs);
                    let rz = self.uni.zonk(&rhs);
                    self.uni.unify(&lz, &rz).map_err(|msg| Error::at(err_span, msg))?;
                }
            } else if !pending.is_empty() {
                let mut existing = self.uni.take_pending_family_eqs();
                existing.extend(pending);
                self.uni.set_pending_family_eqs(existing);
            }
            Ok(())
        })();
        self.uni.set_defer_stuck_families(saved_defer);
        res
    }

    #[crate::grows_stack]
    fn elab_optic_builtin_value(
        &mut self,
        env: &Env,
        v: &ValueInfo,
        insts: &[HeadInst<'_>],
        span: ast::Span,
    ) -> Result<(ECore, Ty)> {
        // Standalone higher-order/partial use (`let f = preview`, `optic/mapped`, `get @K_Setter`): defer until types zonk.
        let (ty, ctx, _obligs, _ptys) = self.instantiate_optic_value_scheme_with(env, v, insts, span)?;
        if v.name == "mapped" {
            let (list_id, _, _, _, _) = self.resolved_list_type_and_ctors(span)?;
            let (a_ty, b_ty) = match self.uni.zonk(&ty) {
                Ty::Adt(_, as_) if as_.len() == 6 => (as_[4].clone(), as_[5].clone()),
                _ => (self.uni.fresh(), self.uni.fresh()),
            };
            let s_ty = Ty::Adt(list_id.clone().into(), vec![a_ty.clone()]);
            let t_ty = Ty::Adt(list_id.into(), vec![b_ty.clone()]);
            let mapped_ty = Ty::Adt(
                "IxOptic".into(),
                vec![
                    Self::optic_kind_ctor("K_Setter"),
                    Self::pack_ix_list_type(&[]),
                    s_ty,
                    t_ty,
                    a_ty.clone(),
                    b_ty.clone(),
                ],
            );
            let id = self.pending_optic_counter;
            self.pending_optic_counter += 1;
            let synth_name = format!("__pending_optic_comb_{}_{}", self.cur_def_name, id);
            self.pending_optic_combinators.push(PendingOpticCombinator {
                synth_name: synth_name.clone(),
                op_name: "mapped".to_string(),
                args: Vec::new(),
                arg_tys: Vec::new(),
                res_ty: mapped_ty.clone(),
                wants: Vec::new(),
                mapped_a: Some(a_ty),
                mapped_b: Some(b_ty),
                span,
            });
            return Ok((ECore::Global(GlobalId::from_interned(synth_name.into()), Vec::new()), mapped_ty));
        }
        // Emit `Is`/`Compose` wants cleanly and eta-expand combinator over concrete params.
        let mut dict_args = Vec::new();
        for (_, c) in &ctx {
            let w_id = self.want_counter;
            self.want_counter += 1;
            self.wants.push(Want {
                id: w_id,
                class: c.clone(),
                scope: env.dicts.clone(),
                span,
                method: false,
                method_slot: None,
                evidence_index: None,
                solved: None,
                in_cancellable_scope: self.cancellable_scope_depth > 0,
                unguarded_in_diverges: self.cur_def_diverges_span.is_some()
                    && !self.branch_has_cancel_checkpoint,
            });
            dict_args.push((w_id, c.clone()));
        }
        let mut param_locals = Vec::new();
        let mut param_tys = Vec::new();
        let mut cur = &ty;
        while let Ty::Fun(dom, _, _, cod) = cur {
            let l = self.fresh_local();
            self.note_local_ty(l, dom);
            param_locals.push(l);
            param_tys.push((**dom).clone());
            cur = cod;
        }
        let id = self.pending_optic_counter;
        self.pending_optic_counter += 1;
        let synth_name = format!("__pending_optic_comb_{}_{}", self.cur_def_name, id);
        self.pending_optic_combinators.push(PendingOpticCombinator {
            synth_name: synth_name.clone(),
            op_name: v.name.clone(),
            args: param_locals.clone(),
            arg_tys: param_tys,
            res_ty: cur.clone(),
            wants: dict_args,
            mapped_a: None,
            mapped_b: None,
            span,
        });
        let placeholder = ECore::Global(GlobalId::from_interned(synth_name.into()), Vec::new());
        let core = if param_locals.is_empty() {
            placeholder
        } else {
            ECore::Lam {
                params: param_locals,
                body: Box::new(placeholder),
            }
        };
        Ok((core, ty))
    }

    fn emit_first_class_combinator_body(
        &mut self,
        name: &str,
        args: &[LocalId],
        arg_tys: &[Ty],
        res_ty: &Ty,
        wants: &[(usize, ClassApp)],
        span: ast::Span,
    ) -> Result<ECore> {
        let mk_gid = fn_id("<builtin>", "MkIxOptic");
        let (nil_seq, cons_seq, seq_nil_tag, seq_cons_tag) = self.resolved_opticseq_ctors();
        let optic_ix_a_pair = |this: &Self, opt_ty: &Ty| -> (Ty, Ty, Ty) {
            match this.uni.zonk(opt_ty) {
                Ty::Adt(_, as_) if as_.len() == 6 => {
                    (
                        Self::unpack_ix_list_ty(this, &as_[1]),
                        this.uni.zonk(&as_[4]),
                        this.uni.zonk(&as_[5]),
                    )
                }
                _ => (
                    Ty::Tuple(vec![Ty::Unit, Ty::Unit]),
                    Ty::Tuple(vec![Ty::Unit, Ty::Unit]),
                    Ty::Tuple(vec![Ty::Unit, Ty::Unit]),
                ),
            }
        };
        let unpack_optic = |this: &mut Self, opt_l: LocalId, opt_ty: &Ty, mk_body: &mut dyn FnMut(&mut Self, LocalId, LocalId, LocalId) -> Result<ECore>| -> Result<ECore> {
            let (k, is, s, t, a, b) = match this.uni.zonk(opt_ty) {
                Ty::Adt(_, args) if args.len() == 6 => (
                    args[0].clone(),
                    args[1].clone(),
                    args[2].clone(),
                    args[3].clone(),
                    args[4].clone(),
                    args[5].clone(),
                ),
                _ => {
                    let f = || this.uni.fresh();
                    (f(), f(), f(), f(), f(), f())
                }
            };
            let ix_tup = Self::unpack_ix_list_ty(this, &is);
            let col_ty = Ty::fun(s.clone(), Ty::Adt("OpticSeq".into(), vec![Ty::Tuple(vec![ix_tup.clone(), a.clone()])]));
            let ov_ty = Ty::fun(Ty::fun(ix_tup, Ty::fun(a, b.clone())), Ty::fun(s, t.clone()));
            let rev_ty = Ty::fun(b, t);
            let f_col = this.fresh_local();
            let f_ov = this.fresh_local();
            let f_rev = this.fresh_local();
            this.note_local_ty(f_col, &col_ty);
            this.note_local_ty(f_ov, &ov_ty);
            this.note_local_ty(f_rev, &rev_ty);
            let _ = k;
            let body = mk_body(this, f_col, f_ov, f_rev)?;
            Ok(ECore::Case {
                scrut: Box::new(ECore::Var(opt_l)),
                alts: vec![CAlt::new(CPat::con(0, vec![f_col, f_ov, f_rev]), body)],
            })
        };
        if matches!(name, "iget" | "ipreview" | "ito-list" | "ifold" | "iset" | "iover") {
            if let Some(opt_ty) = arg_tys.first() {
                if let Ty::Adt(_, as_) = self.uni.zonk(opt_ty) {
                    if let Some(is_arg) = as_.get(1) {
                        if matches!(&self.uni.zonk(is_arg), Ty::Adt(n, _) if n.as_str() == crate::types::PROMOTED_NIL) {
                            let unindexed_alt = name.strip_prefix('i').unwrap_or("over");
                            return Err(Error::at(
                                span,
                                format!(
                                    "optic has no index; use `{unindexed_alt}` (or compose an indexed optic like `.[]`)"
                                ),
                            ));
                        }
                    }
                }
            }
        }
        let core = match name {
            "get" | "iget" => {
                let with_ix = name == "iget";
                let opt_l = args[0];
                let s_l = args[1];
                let (p_ix_ty, p_a_ty, _) = optic_ix_a_pair(self, &arg_tys[0]);
                let p_pair_ty = Ty::Tuple(vec![p_ix_ty.clone(), p_a_ty.clone()]);
                let p_seq_ty = Ty::Adt("OpticSeq".into(), vec![p_pair_ty.clone()]);
                unpack_optic(self, opt_l, &arg_tys[0], &mut |this, f_col, _, _| {
                    let seq_core = app_spine(ECore::Var(f_col), vec![ECore::Var(s_l)]);
                    let pair_l = this.fresh_local();
                    let tail_l = this.fresh_local();
                    this.note_local_ty(pair_l, &p_pair_ty);
                    this.note_local_ty(tail_l, &p_seq_ty);
                    let out = if with_ix {
                        ECore::Var(pair_l)
                    } else {
                        let ix_l = this.fresh_local();
                        let val_l = this.fresh_local();
                        this.note_local_ty(ix_l, &p_ix_ty);
                        this.note_local_ty(val_l, &p_a_ty);
                        ECore::Case {
                            scrut: Box::new(ECore::Var(pair_l)),
                            alts: vec![CAlt::new(CPat::con(0, vec![ix_l, val_l]), ECore::Var(val_l))],
                        }
                    };
                    Ok(ECore::Case {
                        scrut: Box::new(seq_core),
                        alts: vec![
                            CAlt::new(CPat::con(seq_cons_tag, vec![pair_l, tail_l]), out),
                            CAlt::new(CPat::con(seq_nil_tag, Vec::new()), ECore::Fault),
                        ],
                    })
                })?
            }
            "preview" | "ipreview" => {
                let with_ix = name == "ipreview";
                let (opt_id, none_gid, some_gid, _, _) = self.resolved_option_type_and_ctors(span)?;
                let _ = opt_id;
                let opt_l = args[0];
                let s_l = args[1];
                let (p_ix_ty, p_a_ty, _) = optic_ix_a_pair(self, &arg_tys[0]);
                let p_pair_ty = Ty::Tuple(vec![p_ix_ty.clone(), p_a_ty.clone()]);
                let p_seq_ty = Ty::Adt("OpticSeq".into(), vec![p_pair_ty.clone()]);
                unpack_optic(self, opt_l, &arg_tys[0], &mut |this, f_col, _, _| {
                    let seq_core = app_spine(ECore::Var(f_col), vec![ECore::Var(s_l)]);
                    let pair_l = this.fresh_local();
                    let tail_l = this.fresh_local();
                    let elem_ty = match this.uni.zonk(res_ty) {
                        Ty::Adt(_, a) if a.len() == 1 => a[0].clone(),
                        _ => this.uni.fresh(),
                    };
                    this.note_local_ty(pair_l, &p_pair_ty);
                    this.note_local_ty(tail_l, &p_seq_ty);
                    let some_val = if with_ix {
                        ECore::Var(pair_l)
                    } else {
                        let ix_l = this.fresh_local();
                        let val_l = this.fresh_local();
                        this.note_local_ty(ix_l, &p_ix_ty);
                        this.note_local_ty(val_l, &p_a_ty);
                        ECore::Case {
                            scrut: Box::new(ECore::Var(pair_l)),
                            alts: vec![CAlt::new(CPat::con(0, vec![ix_l, val_l]), ECore::Var(val_l))],
                        }
                    };
                    Ok(ECore::Case {
                        scrut: Box::new(seq_core),
                        alts: vec![
                            CAlt::new(
                                CPat::con(seq_nil_tag, Vec::new()),
                                ECore::Ctor(none_gid.clone(), vec![elem_ty.clone()]),
                            ),
                            CAlt::new(
                                CPat::con(seq_cons_tag, vec![pair_l, tail_l]),
                                app_spine(ECore::Ctor(some_gid.clone(), vec![elem_ty]), vec![some_val]),
                            ),
                        ],
                    })
                })?
            }
            "review" => {
                let opt_l = args[0];
                let a_l = args[1];
                unpack_optic(self, opt_l, &arg_tys[0], &mut |_, _, _, f_rev| {
                    Ok(app_spine(ECore::Var(f_rev), vec![ECore::Var(a_l)]))
                })?
            }
            "to-list" | "ito-list" => {
                let with_ix = name == "ito-list";
                let (list_id, nil_gid, cons_gid, _, _) = self.resolved_list_type_and_ctors(span)?;
                let _ = list_id;
                let elem_ty = match self.uni.zonk(res_ty) {
                    Ty::Adt(_, a) if a.len() == 1 => a[0].clone(),
                    _ => self.uni.fresh(),
                };
                let (p_ix_ty, p_a_ty, _) = optic_ix_a_pair(self, &arg_tys[0]);
                let p_pair_ty = Ty::Tuple(vec![p_ix_ty.clone(), p_a_ty.clone()]);
                let p_seq_ty = Ty::Adt("OpticSeq".into(), vec![p_pair_ty.clone()]);
                let opt_l = args[0];
                let s_l = args[1];
                unpack_optic(self, opt_l, &arg_tys[0], &mut |this, f_col, _, _| {
                    let conv_gid = this.optic_unit_id("seq2list");
                    let seq_l = this.fresh_local();
                    let p_l = this.fresh_local();
                    let t_l = this.fresh_local();
                    this.note_local_ty(seq_l, &p_seq_ty);
                    this.note_local_ty(p_l, &p_pair_ty);
                    this.note_local_ty(t_l, &p_seq_ty);
                    let hd_expr = if with_ix {
                        ECore::Var(p_l)
                    } else {
                        let ix_l = this.fresh_local();
                        let val_l = this.fresh_local();
                        this.note_local_ty(ix_l, &p_ix_ty);
                        this.note_local_ty(val_l, &p_a_ty);
                        ECore::Case {
                            scrut: Box::new(ECore::Var(p_l)),
                            alts: vec![CAlt::new(CPat::con(0, vec![ix_l, val_l]), ECore::Var(val_l))],
                        }
                    };
                    let rec_call = app_spine(
                        ECore::MkClos { fn_id: conv_gid.clone(), env: Vec::new() },
                        vec![ECore::Var(t_l)],
                    );
                    let conv_body = ECore::Case {
                        scrut: Box::new(ECore::Var(seq_l)),
                        alts: vec![
                            CAlt::new(
                                CPat::con(seq_nil_tag, Vec::new()),
                                ECore::Ctor(nil_gid.clone(), vec![elem_ty.clone()]),
                            ),
                            CAlt::new(
                                CPat::con(seq_cons_tag, vec![p_l, t_l]),
                                app_spine(
                                    ECore::Ctor(cons_gid.clone(), vec![elem_ty.clone()]),
                                    vec![hd_expr, rec_call],
                                ),
                            ),
                        ],
                    };
                    this.pending_rec.push((
                        conv_gid.clone(),
                        ECore::Lam {
                            params: vec![seq_l],
                            body: Box::new(conv_body),
                        },
                    ));
                    let seq_core = app_spine(ECore::Var(f_col), vec![ECore::Var(s_l)]);
                    Ok(app_spine(
                        ECore::MkClos { fn_id: conv_gid, env: Vec::new() },
                        vec![seq_core],
                    ))
                })?
            }
            "ifold" => {
                let opt_l = args[0];
                let fn_l = args[1];
                let init_l = args[2];
                let s_l = args[3];
                let (p_ix_ty, p_a_ty, _) = optic_ix_a_pair(self, &arg_tys[0]);
                let p_pair_ty = Ty::Tuple(vec![p_ix_ty.clone(), p_a_ty.clone()]);
                let p_seq_ty = Ty::Adt("OpticSeq".into(), vec![p_pair_ty.clone()]);
                unpack_optic(self, opt_l, &arg_tys[0], &mut |this, f_col, _, _| {
                    let fold_gid = this.optic_unit_id("seqfold");
                    let seq_l = this.fresh_local();
                    let p_l = this.fresh_local();
                    let t_l = this.fresh_local();
                    let ix_l = this.fresh_local();
                    let a_l = this.fresh_local();
                    this.note_local_ty(seq_l, &p_seq_ty);
                    this.note_local_ty(p_l, &p_pair_ty);
                    this.note_local_ty(t_l, &p_seq_ty);
                    this.note_local_ty(ix_l, &p_ix_ty);
                    this.note_local_ty(a_l, &p_a_ty);
                    let rest_acc = app_spine(
                        ECore::MkClos { fn_id: fold_gid.clone(), env: vec![ECore::Var(fn_l), ECore::Var(init_l)] },
                        vec![ECore::Var(t_l)],
                    );
                    let step_call = app_spine(
                        ECore::Var(fn_l),
                        vec![ECore::Var(ix_l), ECore::Var(a_l), rest_acc],
                    );
                    let pair_match = ECore::Case {
                        scrut: Box::new(ECore::Var(p_l)),
                        alts: vec![CAlt::new(CPat::con(0, vec![ix_l, a_l]), step_call)],
                    };
                    let fold_body = ECore::Case {
                        scrut: Box::new(ECore::Var(seq_l)),
                        alts: vec![
                            CAlt::new(CPat::con(seq_nil_tag, Vec::new()), ECore::Var(init_l)),
                            CAlt::new(CPat::con(seq_cons_tag, vec![p_l, t_l]), pair_match),
                        ],
                    };
                    this.pending_rec.push((
                        fold_gid.clone(),
                        ECore::Lam {
                            params: vec![seq_l],
                            body: Box::new(fold_body),
                        },
                    ));
                    let seq_core = app_spine(ECore::Var(f_col), vec![ECore::Var(s_l)]);
                    Ok(app_spine(
                        ECore::MkClos { fn_id: fold_gid, env: vec![ECore::Var(fn_l), ECore::Var(init_l)] },
                        vec![seq_core],
                    ))
                })?
            }
            "set" | "iset" => {
                let opt_l = args[0];
                let val_l = args[1];
                let s_l = args[2];
                let (p_ix_ty, p_a_ty, _) = optic_ix_a_pair(self, &arg_tys[0]);
                unpack_optic(self, opt_l, &arg_tys[0], &mut |this, _, f_ov, _| {
                    let ix_l = this.fresh_local();
                    let a_l = this.fresh_local();
                    this.note_local_ty(ix_l, &p_ix_ty);
                    this.note_local_ty(a_l, &p_a_ty);
                    let const_fn = ECore::Lam {
                        params: vec![ix_l, a_l],
                        body: Box::new(ECore::Var(val_l)),
                    };
                    Ok(app_spine(ECore::Var(f_ov), vec![const_fn, ECore::Var(s_l)]))
                })?
            }
            "over" => {
                let opt_l = args[0];
                let fn_l = args[1];
                let s_l = args[2];
                let (p_ix_ty, p_a_ty, _) = optic_ix_a_pair(self, &arg_tys[0]);
                unpack_optic(self, opt_l, &arg_tys[0], &mut |this, _, f_ov, _| {
                    let ix_l = this.fresh_local();
                    let a_l = this.fresh_local();
                    this.note_local_ty(ix_l, &p_ix_ty);
                    this.note_local_ty(a_l, &p_a_ty);
                    let wrap_fn = ECore::Lam {
                        params: vec![ix_l, a_l],
                        body: Box::new(app_spine(ECore::Var(fn_l), vec![ECore::Var(a_l)])),
                    };
                    Ok(app_spine(ECore::Var(f_ov), vec![wrap_fn, ECore::Var(s_l)]))
                })?
            }
            "iover" => {
                let opt_l = args[0];
                let fn_l = args[1];
                let s_l = args[2];
                unpack_optic(self, opt_l, &arg_tys[0], &mut |_, _, f_ov, _| {
                    Ok(app_spine(ECore::Var(f_ov), vec![ECore::Var(fn_l), ECore::Var(s_l)]))
                })?
            }
            "filtered" => {
                let pred_l = args[0];
                let a_ty = match self.uni.zonk(&arg_tys[0]) {
                    Ty::Fun(d, _, _, _) => *d,
                    _ => self.uni.fresh(),
                };
                let s_col = self.fresh_local();
                self.note_local_ty(s_col, &a_ty);
                let leaf = self.emit_optic_collect_leaf(Vec::new(), ECore::Var(s_col), &a_ty, span)?;
                let nil_core = ECore::Ctor(nil_seq.clone(), vec![Ty::Tuple(vec![Ty::Unit, a_ty.clone()])]);
                let col_fn = ECore::Lam {
                    params: vec![s_col],
                    body: Box::new(ECore::If(
                        Box::new(app_spine(ECore::Var(pred_l), vec![ECore::Var(s_col)])),
                        CBranch::new(leaf),
                        CBranch::new(nil_core),
                    )),
                };
                let f_ov = self.fresh_local();
                let s_ov = self.fresh_local();
                self.note_local_ty(f_ov, &Ty::fun(Ty::Unit, Ty::fun(a_ty.clone(), a_ty.clone())));
                self.note_local_ty(s_ov, &a_ty);
                let ov_fn = ECore::Lam {
                    params: vec![f_ov, s_ov],
                    body: Box::new(ECore::If(
                        Box::new(app_spine(ECore::Var(pred_l), vec![ECore::Var(s_ov)])),
                        CBranch::new(app_spine(ECore::Var(f_ov), vec![ECore::Unit, ECore::Var(s_ov)])),
                        CBranch::new(ECore::Var(s_ov)),
                    )),
                };
                let b_rev = self.fresh_local();
                self.note_local_ty(b_rev, &a_ty);
                let rev_fn = ECore::Lam {
                    params: vec![b_rev],
                    body: Box::new(ECore::Fault),
                };
                let ptys = vec![
                    Self::optic_kind_ctor("K_Traversal"),
                    Self::pack_ix_list_type(&[]),
                    a_ty.clone(),
                    a_ty.clone(),
                    a_ty.clone(),
                    a_ty,
                ];
                app_spine(ECore::Ctor(mk_gid, ptys), vec![col_fn, ov_fn, rev_fn])
            }
            "no-ix" => {
                let opt_l = args[0];
                let (_, is, s, t, a, b) = match self.uni.zonk(&arg_tys[0]) {
                    Ty::Adt(_, as_) if as_.len() == 6 => (
                        as_[0].clone(), as_[1].clone(), as_[2].clone(), as_[3].clone(), as_[4].clone(), as_[5].clone(),
                    ),
                    _ => {
                        let f = || self.uni.fresh();
                        (f(), f(), f(), f(), f(), f())
                    }
                };
                let p_ix_ty = Self::unpack_ix_list_ty(self, &is);
                let in_pair_ty = Ty::Tuple(vec![p_ix_ty.clone(), a.clone()]);
                let out_pair_ty = Ty::Tuple(vec![Ty::Unit, a.clone()]);
                let in_seq_ty = Ty::Adt("OpticSeq".into(), vec![in_pair_ty.clone()]);
                let out_seq_ty = Ty::Adt("OpticSeq".into(), vec![out_pair_ty.clone()]);
                unpack_optic(self, opt_l, &arg_tys[0], &mut |this, f_col, f_ov, f_rev| {
                    let s_l = this.fresh_local();
                    this.note_local_ty(s_l, &s);
                    let map_gid = this.optic_unit_id("noix");
                    let seq_l = this.fresh_local();
                    let p_l = this.fresh_local();
                    let t_l = this.fresh_local();
                    let ix_l = this.fresh_local();
                    let v_l = this.fresh_local();
                    this.note_local_ty(seq_l, &in_seq_ty);
                    this.note_local_ty(p_l, &in_pair_ty);
                    this.note_local_ty(t_l, &in_seq_ty);
                    this.note_local_ty(ix_l, &p_ix_ty);
                    this.note_local_ty(v_l, &a);
                    let pair_gid = this.tuple_ctor(2, span)?;
                    let new_pair = app_spine(ECore::Ctor(pair_gid, vec![Ty::Unit, a.clone()]), vec![ECore::Unit, ECore::Var(v_l)]);
                    let rec_tl = app_spine(ECore::MkClos { fn_id: map_gid.clone(), env: Vec::new() }, vec![ECore::Var(t_l)]);
                    let rebuilt_seq = app_spine(ECore::Ctor(cons_seq.clone(), vec![out_pair_ty.clone()]), vec![new_pair, rec_tl]);
                    let map_body = ECore::Case {
                        scrut: Box::new(ECore::Var(seq_l)),
                        alts: vec![
                            CAlt::new(CPat::con(seq_nil_tag, Vec::new()), ECore::Ctor(nil_seq.clone(), vec![out_pair_ty.clone()])),
                            CAlt::new(
                                CPat::con(seq_cons_tag, vec![p_l, t_l]),
                                ECore::Case {
                                    scrut: Box::new(ECore::Var(p_l)),
                                    alts: vec![CAlt::new(CPat::con(0, vec![ix_l, v_l]), rebuilt_seq)],
                                },
                            ),
                        ],
                    };
                    this.pending_rec.push((
                        map_gid.clone(),
                        ECore::Lam { params: vec![seq_l], body: Box::new(map_body) },
                    ));
                    let _ = out_seq_ty;
                    let col_fn = ECore::Lam {
                        params: vec![s_l],
                        body: Box::new(app_spine(
                            ECore::MkClos { fn_id: map_gid, env: Vec::new() },
                            vec![app_spine(ECore::Var(f_col), vec![ECore::Var(s_l)])],
                        )),
                    };
                    let f2_l = this.fresh_local();
                    let s2_l = this.fresh_local();
                    let ix2_l = this.fresh_local();
                    let v2_l = this.fresh_local();
                    this.note_local_ty(f2_l, &Ty::fun(Ty::Unit, Ty::fun(a.clone(), b.clone())));
                    this.note_local_ty(s2_l, &s);
                    this.note_local_ty(ix2_l, &p_ix_ty);
                    this.note_local_ty(v2_l, &a);
                    let ov_wrap = ECore::Lam {
                        params: vec![ix2_l, v2_l],
                        body: Box::new(app_spine(ECore::Var(f2_l), vec![ECore::Unit, ECore::Var(v2_l)])),
                    };
                    let ov_fn = ECore::Lam {
                        params: vec![f2_l, s2_l],
                        body: Box::new(app_spine(ECore::Var(f_ov), vec![ov_wrap, ECore::Var(s2_l)])),
                    };
                    let res_args = match this.uni.zonk(res_ty) {
                        Ty::Adt(_, as_) if as_.len() == 6 => as_,
                        _ => vec![
                            this.uni.fresh(),
                            Self::pack_ix_list_type(&[]),
                            s.clone(),
                            t.clone(),
                            a.clone(),
                            b.clone(),
                        ],
                    };
                    Ok(app_spine(ECore::Ctor(mk_gid.clone(), res_args), vec![col_fn, ov_fn, ECore::Var(f_rev)]))
                })?
            }
            "reindexed" => {
                let g_l = args[0];
                let opt_l = args[1];
                let (_, is, s, t, a, b) = match self.uni.zonk(&arg_tys[1]) {
                    Ty::Adt(_, as_) if as_.len() == 6 => (
                        as_[0].clone(), as_[1].clone(), as_[2].clone(), as_[3].clone(), as_[4].clone(), as_[5].clone(),
                    ),
                    _ => {
                        let f = || self.uni.fresh();
                        (f(), f(), f(), f(), f(), f())
                    }
                };
                let new_ix_ty = match self.uni.zonk(&arg_tys[0]) {
                    Ty::Fun(_, _, _, cod) => *cod,
                    _ => self.uni.fresh(),
                };
                let p_ix_ty = Self::unpack_ix_list_ty(self, &is);
                let in_pair_ty = Ty::Tuple(vec![p_ix_ty.clone(), a.clone()]);
                let out_pair_ty = Ty::Tuple(vec![new_ix_ty.clone(), a.clone()]);
                let in_seq_ty = Ty::Adt("OpticSeq".into(), vec![in_pair_ty.clone()]);
                unpack_optic(self, opt_l, &arg_tys[1], &mut |this, f_col, f_ov, f_rev| {
                    let s_l = this.fresh_local();
                    this.note_local_ty(s_l, &s);
                    let map_gid = this.optic_unit_id("reix");
                    let seq_l = this.fresh_local();
                    let p_l = this.fresh_local();
                    let t_l = this.fresh_local();
                    let ix_l = this.fresh_local();
                    let v_l = this.fresh_local();
                    this.note_local_ty(seq_l, &in_seq_ty);
                    this.note_local_ty(p_l, &in_pair_ty);
                    this.note_local_ty(t_l, &in_seq_ty);
                    this.note_local_ty(ix_l, &p_ix_ty);
                    this.note_local_ty(v_l, &a);
                    let pair_gid = this.tuple_ctor(2, span)?;
                    let new_ix = app_spine(ECore::Var(g_l), vec![ECore::Var(ix_l)]);
                    let new_pair = app_spine(ECore::Ctor(pair_gid, vec![new_ix_ty.clone(), a.clone()]), vec![new_ix, ECore::Var(v_l)]);
                    let rec_tl = app_spine(ECore::MkClos { fn_id: map_gid.clone(), env: vec![ECore::Var(g_l)] }, vec![ECore::Var(t_l)]);
                    let rebuilt_seq = app_spine(ECore::Ctor(cons_seq.clone(), vec![out_pair_ty.clone()]), vec![new_pair, rec_tl]);
                    let map_body = ECore::Case {
                        scrut: Box::new(ECore::Var(seq_l)),
                        alts: vec![
                            CAlt::new(CPat::con(seq_nil_tag, Vec::new()), ECore::Ctor(nil_seq.clone(), vec![out_pair_ty.clone()])),
                            CAlt::new(
                                CPat::con(seq_cons_tag, vec![p_l, t_l]),
                                ECore::Case {
                                    scrut: Box::new(ECore::Var(p_l)),
                                    alts: vec![CAlt::new(CPat::con(0, vec![ix_l, v_l]), rebuilt_seq)],
                                },
                            ),
                        ],
                    };
                    this.pending_rec.push((
                        map_gid.clone(),
                        ECore::Lam { params: vec![seq_l], body: Box::new(map_body) },
                    ));
                    let col_fn = ECore::Lam {
                        params: vec![s_l],
                        body: Box::new(app_spine(
                            ECore::MkClos { fn_id: map_gid, env: vec![ECore::Var(g_l)] },
                            vec![app_spine(ECore::Var(f_col), vec![ECore::Var(s_l)])],
                        )),
                    };
                    let f2_l = this.fresh_local();
                    let s2_l = this.fresh_local();
                    let ix2_l = this.fresh_local();
                    let v2_l = this.fresh_local();
                    this.note_local_ty(f2_l, &Ty::fun(new_ix_ty.clone(), Ty::fun(a.clone(), b.clone())));
                    this.note_local_ty(s2_l, &s);
                    this.note_local_ty(ix2_l, &p_ix_ty);
                    this.note_local_ty(v2_l, &a);
                    let ov_wrap = ECore::Lam {
                        params: vec![ix2_l, v2_l],
                        body: Box::new(app_spine(
                            ECore::Var(f2_l),
                            vec![app_spine(ECore::Var(g_l), vec![ECore::Var(ix2_l)]), ECore::Var(v2_l)],
                        )),
                    };
                    let ov_fn = ECore::Lam {
                        params: vec![f2_l, s2_l],
                        body: Box::new(app_spine(ECore::Var(f_ov), vec![ov_wrap, ECore::Var(s2_l)])),
                    };
                    let res_args = match this.uni.zonk(res_ty) {
                        Ty::Adt(_, as_) if as_.len() == 6 => as_,
                        _ => vec![this.uni.fresh(), this.uni.fresh(), s.clone(), t.clone(), a.clone(), b.clone()],
                    };
                    Ok(app_spine(ECore::Ctor(mk_gid.clone(), res_args), vec![col_fn, ov_fn, ECore::Var(f_rev)]))
                })?
            }
            ">>>" | "compose" => {
                let f_l = args[0];
                let g_l = args[1];
                let f_ty = self.uni.zonk(&arg_tys[0]);
                let g_ty = self.uni.zonk(&arg_tys[1]);
                match (&f_ty, &g_ty) {
                    (Ty::Adt(id1, a1), Ty::Adt(id2, a2))
                        if id1.as_str() == "IxOptic" && id2.as_str() == "IxOptic" =>
                    {
                        let (is1_ty, is2_ty) = (
                            a1.get(1).cloned().unwrap_or(Ty::Unit),
                            a2.get(1).cloned().unwrap_or(Ty::Unit),
                        );
                        let (s1, _t1, a1_ty, b1_ty) = (
                            a1.get(2).cloned().unwrap_or(Ty::Unit),
                            a1.get(3).cloned().unwrap_or(Ty::Unit),
                            a1.get(4).cloned().unwrap_or(Ty::Unit),
                            a1.get(5).cloned().unwrap_or(Ty::Unit),
                        );
                        let (_a2, _b2, c2_ty, d2_ty) = (
                            a2.get(2).cloned().unwrap_or(Ty::Unit),
                            a2.get(3).cloned().unwrap_or(Ty::Unit),
                            a2.get(4).cloned().unwrap_or(Ty::Unit),
                            a2.get(5).cloned().unwrap_or(Ty::Unit),
                        );
                        unpack_optic(self, f_l, &f_ty, &mut |this, f1_col, f1_ov, f1_rev| {
                            unpack_optic(this, g_l, &g_ty, &mut |this, f2_col, f2_ov, f2_rev| {
                                let ix1_el_ty = Self::unpack_ix_list_ty(this, &is1_ty);
                                let ix2_el_ty = Self::unpack_ix_list_ty(this, &is2_ty);
                                let z1_nil = matches!(&this.uni.zonk(&is1_ty), Ty::Adt(n, _) if n.as_str() == crate::types::PROMOTED_NIL);
                                let z2_nil = matches!(&this.uni.zonk(&is2_ty), Ty::Adt(n, _) if n.as_str() == crate::types::PROMOTED_NIL);
                                let combined_ix_ty = if z1_nil {
                                    ix2_el_ty.clone()
                                } else if z2_nil {
                                    ix1_el_ty.clone()
                                } else {
                                    Ty::Tuple(vec![ix1_el_ty.clone(), ix2_el_ty.clone()])
                                };
                                let combine_ix_fn = |this: &mut Self, ix1_l: LocalId, ix2_l: LocalId| -> Result<ECore> {
                                    if z1_nil {
                                        return Ok(ECore::Var(ix2_l));
                                    }
                                    if z2_nil {
                                        return Ok(ECore::Var(ix1_l));
                                    }
                                    let pair_gid = this.tuple_ctor(2, span)?;
                                    Ok(app_spine(
                                        ECore::Ctor(pair_gid, vec![ix1_el_ty.clone(), ix2_el_ty.clone()]),
                                        vec![ECore::Var(ix1_l), ECore::Var(ix2_l)],
                                    ))
                                };
                                let out_pair_ty = Ty::Tuple(vec![combined_ix_ty.clone(), c2_ty.clone()]);
                                let out_seq_ty = Ty::Adt("OpticSeq".into(), vec![out_pair_ty.clone()]);
                                // fold
                                let app_gid = this.optic_unit_id("capp");
                                let ap_x = this.fresh_local();
                                let ap_y = this.fresh_local();
                                let ap_h = this.fresh_local();
                                let ap_t = this.fresh_local();
                                this.note_local_ty(ap_x, &out_seq_ty);
                                this.note_local_ty(ap_y, &out_seq_ty);
                                this.note_local_ty(ap_h, &out_pair_ty);
                                this.note_local_ty(ap_t, &out_seq_ty);
                                let app_body = ECore::Case {
                                    scrut: Box::new(ECore::Var(ap_x)),
                                    alts: vec![
                                        CAlt::new(CPat::con(seq_nil_tag, Vec::new()), ECore::Var(ap_y)),
                                        CAlt::new(
                                            CPat::con(seq_cons_tag, vec![ap_h, ap_t]),
                                            app_spine(
                                                ECore::Ctor(cons_seq.clone(), vec![out_pair_ty.clone()]),
                                                vec![
                                                    ECore::Var(ap_h),
                                                    app_spine(
                                                        ECore::MkClos { fn_id: app_gid.clone(), env: Vec::new() },
                                                        vec![ECore::Var(ap_t), ECore::Var(ap_y)],
                                                    ),
                                                ],
                                            ),
                                        ),
                                    ],
                                };
                                this.pending_rec.push((
                                    app_gid.clone(),
                                    ECore::Lam { params: vec![ap_x, ap_y], body: Box::new(app_body) },
                                ));

                                let inner_map_gid = this.optic_unit_id("cmap");
                                let m_ix1 = this.fresh_local();
                                let m_seq = this.fresh_local();
                                let m_p = this.fresh_local();
                                let m_t = this.fresh_local();
                                let m_ix2 = this.fresh_local();
                                let m_c = this.fresh_local();
                                let mid_pair_ty = Ty::Tuple(vec![ix2_el_ty.clone(), c2_ty.clone()]);
                                let mid_seq_ty = Ty::Adt("OpticSeq".into(), vec![mid_pair_ty.clone()]);
                                this.note_local_ty(m_ix1, &ix1_el_ty);
                                this.note_local_ty(m_seq, &mid_seq_ty);
                                this.note_local_ty(m_p, &mid_pair_ty);
                                this.note_local_ty(m_t, &mid_seq_ty);
                                this.note_local_ty(m_ix2, &ix2_el_ty);
                                this.note_local_ty(m_c, &c2_ty);
                                let combined_ix = combine_ix_fn(this, m_ix1, m_ix2)?;
                                let pair_gid = this.tuple_ctor(2, span)?;
                                let new_pair = app_spine(ECore::Ctor(pair_gid, vec![combined_ix_ty.clone(), c2_ty.clone()]), vec![combined_ix, ECore::Var(m_c)]);
                                let m_rec = app_spine(
                                    ECore::MkClos { fn_id: inner_map_gid.clone(), env: Vec::new() },
                                    vec![ECore::Var(m_ix1), ECore::Var(m_t)],
                                );
                                let m_body = ECore::Case {
                                    scrut: Box::new(ECore::Var(m_seq)),
                                    alts: vec![
                                        CAlt::new(CPat::con(seq_nil_tag, Vec::new()), ECore::Ctor(nil_seq.clone(), vec![out_pair_ty.clone()])),
                                        CAlt::new(
                                            CPat::con(seq_cons_tag, vec![m_p, m_t]),
                                            ECore::Case {
                                                scrut: Box::new(ECore::Var(m_p)),
                                                alts: vec![CAlt::new(
                                                    CPat::con(0, vec![m_ix2, m_c]),
                                                    app_spine(ECore::Ctor(cons_seq.clone(), vec![out_pair_ty.clone()]), vec![new_pair, m_rec]),
                                                )],
                                            },
                                        ),
                                    ],
                                };
                                this.pending_rec.push((
                                    inner_map_gid.clone(),
                                    ECore::Lam { params: vec![m_ix1, m_seq], body: Box::new(m_body) },
                                ));

                                let flat_gid = this.optic_unit_id("cflat");
                                let fl_seq = this.fresh_local();
                                let fl_p = this.fresh_local();
                                let fl_t = this.fresh_local();
                                let fl_ix1 = this.fresh_local();
                                let fl_a = this.fresh_local();
                                let fst_pair_ty = Ty::Tuple(vec![ix1_el_ty.clone(), a1_ty.clone()]);
                                let fst_seq_ty = Ty::Adt("OpticSeq".into(), vec![fst_pair_ty.clone()]);
                                this.note_local_ty(fl_seq, &fst_seq_ty);
                                this.note_local_ty(fl_p, &fst_pair_ty);
                                this.note_local_ty(fl_t, &fst_seq_ty);
                                this.note_local_ty(fl_ix1, &ix1_el_ty);
                                this.note_local_ty(fl_a, &a1_ty);
                                let sub_seq = app_spine(
                                    ECore::MkClos { fn_id: inner_map_gid, env: Vec::new() },
                                    vec![ECore::Var(fl_ix1), app_spine(ECore::Var(f2_col), vec![ECore::Var(fl_a)])],
                                );
                                let rest_seq = app_spine(
                                    ECore::MkClos { fn_id: flat_gid.clone(), env: vec![ECore::Var(f2_col)] },
                                    vec![ECore::Var(fl_t)],
                                );
                                let fl_body = ECore::Case {
                                    scrut: Box::new(ECore::Var(fl_seq)),
                                    alts: vec![
                                        CAlt::new(CPat::con(seq_nil_tag, Vec::new()), ECore::Ctor(nil_seq.clone(), vec![out_pair_ty.clone()])),
                                        CAlt::new(
                                            CPat::con(seq_cons_tag, vec![fl_p, fl_t]),
                                            ECore::Case {
                                                scrut: Box::new(ECore::Var(fl_p)),
                                                alts: vec![CAlt::new(
                                                    CPat::con(0, vec![fl_ix1, fl_a]),
                                                    app_spine(
                                                        ECore::MkClos { fn_id: app_gid, env: Vec::new() },
                                                        vec![sub_seq, rest_seq],
                                                    ),
                                                )],
                                            },
                                        ),
                                    ],
                                };
                                this.pending_rec.push((
                                    flat_gid.clone(),
                                    ECore::Lam { params: vec![fl_seq], body: Box::new(fl_body) },
                                ));

                                let cs_l = this.fresh_local();
                                this.note_local_ty(cs_l, &s1);
                                let col_fn = ECore::Lam {
                                    params: vec![cs_l],
                                    body: Box::new(app_spine(
                                        ECore::MkClos { fn_id: flat_gid, env: vec![ECore::Var(f2_col)] },
                                        vec![app_spine(ECore::Var(f1_col), vec![ECore::Var(cs_l)])],
                                    )),
                                };

                                // over: `\f s -> f1_ov (\i1 a -> f2_ov (\i2 c -> f (combine i1 i2) c) a) s`
                                let ov_f = this.fresh_local();
                                let ov_s = this.fresh_local();
                                let ov_i1 = this.fresh_local();
                                let ov_a = this.fresh_local();
                                let ov_i2 = this.fresh_local();
                                let ov_c = this.fresh_local();
                                this.note_local_ty(ov_f, &Ty::fun(combined_ix_ty, Ty::fun(c2_ty.clone(), d2_ty.clone())));
                                this.note_local_ty(ov_s, &s1);
                                this.note_local_ty(ov_i1, &ix1_el_ty);
                                this.note_local_ty(ov_a, &a1_ty);
                                this.note_local_ty(ov_i2, &ix2_el_ty);
                                this.note_local_ty(ov_c, &c2_ty);
                                let cix_ov = combine_ix_fn(this, ov_i1, ov_i2)?;
                                let inner_ov = ECore::Lam {
                                    params: vec![ov_i2, ov_c],
                                    body: Box::new(app_spine(ECore::Var(ov_f), vec![cix_ov, ECore::Var(ov_c)])),
                                };
                                let outer_ov = ECore::Lam {
                                    params: vec![ov_i1, ov_a],
                                    body: Box::new(app_spine(ECore::Var(f2_ov), vec![inner_ov, ECore::Var(ov_a)])),
                                };
                                let ov_fn = ECore::Lam {
                                    params: vec![ov_f, ov_s],
                                    body: Box::new(app_spine(ECore::Var(f1_ov), vec![outer_ov, ECore::Var(ov_s)])),
                                };

                                // review: `\d -> f1_rev (f2_rev d)`
                                let rev_d = this.fresh_local();
                                this.note_local_ty(rev_d, &d2_ty);
                                let rev_fn = ECore::Lam {
                                    params: vec![rev_d],
                                    body: Box::new(app_spine(
                                        ECore::Var(f1_rev),
                                        vec![app_spine(ECore::Var(f2_rev), vec![ECore::Var(rev_d)])],
                                    )),
                                };
                                let _ = b1_ty;
                                let res_args = match this.uni.zonk(res_ty) {
                                    Ty::Adt(_, as_) if as_.len() == 6 => as_,
                                    _ => vec![this.uni.fresh(); 6],
                                };
                                Ok(app_spine(ECore::Ctor(mk_gid.clone(), res_args), vec![col_fn, ov_fn, rev_fn]))
                            })
                        })?
                    }
                    (Ty::Adt(id1, a1), Ty::Fun(_ga, fm, fe, gb)) if id1.as_str() == "IxOptic" => {
                        self.uni.unify_rows(fe, &EffRow::pure()).map_err(|m| Error::at(span, m))?;
                        crate::types::unify_mults(*fm, Mult::Many).map_err(|m| Error::at(span, m))?;
                        let is1 = a1.get(1).cloned().unwrap_or(Ty::Unit);
                        let s1 = a1.get(2).cloned().unwrap_or(Ty::Unit);
                        let a1_ty = a1.get(4).cloned().unwrap_or(Ty::Unit);
                        let ix1_el_ty = Self::unpack_ix_list_ty(self, &is1);
                        let in_pair_ty = Ty::Tuple(vec![ix1_el_ty.clone(), a1_ty.clone()]);
                        let out_pair_ty = Ty::Tuple(vec![ix1_el_ty.clone(), (**gb).clone()]);
                        let in_seq_ty = Ty::Adt("OpticSeq".into(), vec![in_pair_ty.clone()]);
                        unpack_optic(self, f_l, &f_ty, &mut |this, f1_col, _, _| {
                            let s_l = this.fresh_local();
                            this.note_local_ty(s_l, &s1);
                            let map_gid = this.optic_unit_id("fmap");
                            let seq_l = this.fresh_local();
                            let p_l = this.fresh_local();
                            let t_l = this.fresh_local();
                            let ix_l = this.fresh_local();
                            let v_l = this.fresh_local();
                            this.note_local_ty(seq_l, &in_seq_ty);
                            this.note_local_ty(p_l, &in_pair_ty);
                            this.note_local_ty(t_l, &in_seq_ty);
                            this.note_local_ty(ix_l, &ix1_el_ty);
                            this.note_local_ty(v_l, &a1_ty);
                            let pair_gid = this.tuple_ctor(2, span)?;
                            let new_val = app_spine(ECore::Var(g_l), vec![ECore::Var(v_l)]);
                            let new_pair = app_spine(ECore::Ctor(pair_gid, vec![ix1_el_ty.clone(), (**gb).clone()]), vec![ECore::Var(ix_l), new_val]);
                            let rec_tl = app_spine(ECore::MkClos { fn_id: map_gid.clone(), env: vec![ECore::Var(g_l)] }, vec![ECore::Var(t_l)]);
                            let map_body = ECore::Case {
                                scrut: Box::new(ECore::Var(seq_l)),
                                alts: vec![
                                    CAlt::new(CPat::con(seq_nil_tag, Vec::new()), ECore::Ctor(nil_seq.clone(), vec![out_pair_ty.clone()])),
                                    CAlt::new(
                                        CPat::con(seq_cons_tag, vec![p_l, t_l]),
                                        ECore::Case {
                                            scrut: Box::new(ECore::Var(p_l)),
                                            alts: vec![CAlt::new(
                                                CPat::con(0, vec![ix_l, v_l]),
                                                app_spine(ECore::Ctor(cons_seq.clone(), vec![out_pair_ty.clone()]), vec![new_pair, rec_tl]),
                                            )],
                                        },
                                    ),
                                ],
                            };
                            this.pending_rec.push((
                                map_gid.clone(),
                                ECore::Lam { params: vec![seq_l], body: Box::new(map_body) },
                            ));
                            let col_fn = ECore::Lam {
                                params: vec![s_l],
                                body: Box::new(app_spine(
                                    ECore::MkClos { fn_id: map_gid, env: vec![ECore::Var(g_l)] },
                                    vec![app_spine(ECore::Var(f1_col), vec![ECore::Var(s_l)])],
                                )),
                            };
                            let ov_f = this.fresh_local();
                            let ov_s = this.fresh_local();
                            this.note_local_ty(ov_f, &Ty::fun(ix1_el_ty.clone(), Ty::fun((**gb).clone(), (**gb).clone())));
                            this.note_local_ty(ov_s, &s1);
                            let ov_fn = ECore::Lam { params: vec![ov_f, ov_s], body: Box::new(ECore::Var(ov_s)) };
                            let rev_b = this.fresh_local();
                            this.note_local_ty(rev_b, gb);
                            let rev_fn = ECore::Lam { params: vec![rev_b], body: Box::new(ECore::Fault) };
                            let res_args = match this.uni.zonk(res_ty) {
                                Ty::Adt(_, as_) if as_.len() == 6 => as_,
                                _ => vec![this.uni.fresh(); 6],
                            };
                            Ok(app_spine(ECore::Ctor(mk_gid.clone(), res_args), vec![col_fn, ov_fn, rev_fn]))
                        })?
                    }
                    (Ty::Fun(fa, fm1, fe1, _), Ty::Fun(_, fm2, fe2, _)) => {
                        self.uni.unify_rows(fe1, fe2).map_err(|m| Error::at(span, m))?;
                        crate::types::unify_mults(*fm1, Mult::Many).map_err(|m| Error::at(span, m))?;
                        crate::types::unify_mults(*fm2, Mult::Many).map_err(|m| Error::at(span, m))?;
                        if let Some(&x_l) = args.get(2) {
                            app_spine(
                                ECore::Var(g_l),
                                vec![app_spine(ECore::Var(f_l), vec![ECore::Var(x_l)])],
                            )
                        } else {
                            let x_l = self.fresh_local();
                            self.note_local_ty(x_l, fa);
                            ECore::Lam {
                                params: vec![x_l],
                                body: Box::new(app_spine(
                                    ECore::Var(g_l),
                                    vec![app_spine(ECore::Var(f_l), vec![ECore::Var(x_l)])],
                                )),
                            }
                        }
                    }
                    _ => {
                        return Err(Error::at(
                            span,
                            crate::diagnostic!("cannot compose `{}` with `{}`", f_ty, g_ty),
                        ))
                    }
                }
            }
            _ => ECore::Fault,
        };
        let mut acc = core;
        for (wid, _) in wants.iter().rev() {
            let d = self.fresh_local();
            self.note_local_ty(d, &Ty::Unit);
            acc = ECore::Let(d, Box::new(ECore::Hole(*wid)), Box::new(acc));
        }
        Ok(acc)
    }

    #[crate::grows_stack]
    fn extract_literal_optic_chain(env: &Env, term: &ast::Term) -> Option<(Vec<ast::OpticSeg>, ast::Span)> {
        match term {
            ast::Term::Optic(segs, span) => Some((segs.clone(), *span)),
            ast::Term::App(f, args, span) if args.len() == 2 => {
                let ast::Term::Var(p) = &**f else {
                    return None;
                };
                if !p.quals.is_empty()
                    || !matches!(p.name.text.as_str(), ">>>" | "compose")
                    || env.lookup_name(&p.name).is_some()
                {
                    return None;
                }
                let (mut lhs, _) = Self::extract_literal_optic_chain(env, &args[0])?;
                let (rhs, _) = Self::extract_literal_optic_chain(env, &args[1])?;
                lhs.extend(rhs);
                Some((lhs, *span))
            }
            _ => None,
        }
    }

    #[crate::grows_stack]
    fn elab_optic_builtin_app(
        &mut self,
        env: &mut Env,
        v: &ValueInfo,
        args: &[ast::Term],
        span: ast::Span,
    ) -> Result<(ECore, Ty)> {
        // Saturated zero-overhead static fusion when `args[0]` is a literal `Term::Optic`
        // or pure `(>>>)` / `compose` chain of `Term::Optic`s and target `s` is supplied!
        let needed = match v.name.as_str() {
            "get" | "iget" | "preview" | "ipreview" | "review" | "to-list" | "ito-list" => 2,
            "set" | "iset" | "over" | "iover" => 3,
            "ifold" => 4,
            _ => 99,
        };
        let mut pre_target: Option<(usize, ECore, Ty)> = None;
        if args.len() >= needed {
            if let Some((ref segs_owned, ospan_val)) = Self::extract_literal_optic_chain(env, &args[0]) {
                let segs = segs_owned.as_slice();
                let ospan = &ospan_val;
                let is_indexed_op = matches!(
                    v.name.as_str(),
                    "iget" | "ipreview" | "ito-list" | "ifold" | "iset" | "iover"
                );
                let required_kind = match v.name.as_str() {
                    "get" | "iget" => "K_Getter",
                    "preview" | "ipreview" => "K_Affine",
                    "review" => "K_Review",
                    "to-list" | "ito-list" | "ifold" => "K_Fold",
                    "set" | "iset" | "over" | "iover" => "K_Setter",
                    _ => "K_Iso",
                };
                if v.name == "review" {
                    let (ix_binds, ix_keys) = self.eval_ix_keys_binds(env, segs)?;
                    let (val_core, val_ty) = self.infer(env, &args[1])?;
                    // Note: for `review .Some 42`, `s_ty` is fresh (`Option ?a`), resolved via `.Some`!
                    // Inspect `segs` for `.Ctor` directly to instantiate `s_ty` when target `s` is unknown.
                    let plan = if let Some(ast::OpticSeg::Ctor(cname)) = segs.first() {
                        let cval = self.resolve_con(
                            &ast::ConPath { segments: vec![cname.clone()] },
                            cname.span,
                        )?;
                        let cinfo = self.owning_type_for_ctor(&cval, cname.span)?;
                        let cargs = self.instantiate_type_kind_args(&cinfo);
                        let seed_s = Ty::Adt(self.type_key(&cinfo).into(), cargs);
                        self.resolve_optic_plan(segs, &ix_keys, Some(&seed_s), None, *ospan)?
                    } else {
                        self.resolve_optic_plan(segs, &ix_keys, None, None, *ospan)?
                    };
                    if !Self::optic_is_subkind(plan.cum_kind, "K_Review") {
                        return Err(Error::at(
                            *ospan,
                            format!(
                                "cannot `review` through `{}`: optic has kind `{}`, not `Review`/`Prism`/`Iso`",
                                Self::optic_path_text(segs),
                                Self::optic_display_kind(plan.cum_kind)
                            ),
                        ));
                    }
                    self.uni.unify(&val_ty, &plan.b_ty).map_err(|m| Error::at(args[1].span(), m))?;
                    let built = self.emit_optic_review_plan(&plan, val_core, span)?;
                    let base_core = wrap_lets(ix_binds, built);
                    return self.apply_trailing_optic_args(env, base_core, self.uni.zonk(&plan.t_ty), &args[needed..], span);
                }
                // For all target-taking combinators (`get`, `preview`, `to-list`, `set`, `over`, `ifold`, ...)
                let target_idx = needed - 1;
                let (s_core, s_ty) = self.infer(env, &args[target_idx])?;
                if self.optic_segs_blocked_on_meta(segs, &s_ty) {
                    pre_target = Some((target_idx, s_core, s_ty));
                } else {
                let (ix_binds, ix_keys) = self.eval_ix_keys_binds(env, segs)?;
                let plan = self.resolve_optic_plan(segs, &ix_keys, Some(&s_ty), None, *ospan)?;
                if is_indexed_op && plan.ix_tys.is_empty() {
                    let unindexed_alt = v.name.strip_prefix('i').unwrap_or("over");
                    return Err(Error::at(
                        *ospan,
                        format!(
                            "optic `{}` has no index; use `{unindexed_alt}` (or compose an indexed optic like `.[]`)",
                            Self::optic_path_text(segs)
                        ),
                    ));
                }
                if !Self::optic_is_subkind(plan.cum_kind, required_kind) {
                    let path_s = Self::optic_path_text(segs);
                    let disp = Self::optic_display_kind(plan.cum_kind);
                    let sug = Self::optic_suggested_op(plan.cum_kind, &v.name);
                    if let Some(weak) = plan.provenance.0.iter().rfind(|f| !Self::optic_is_subkind(f.new_kind, required_kind)) {
                        return Err(Error::at(
                            weak.span,
                            format!(
                                "cannot `{}` through `{path_s}`: `{}` weakens this optic to `{disp}` ({}); use `{sug}` instead",
                                v.name, weak.seg_text, weak.reason
                            ),
                        ));
                    }
                    return Err(Error::at(
                        *ospan,
                        format!(
                            "cannot `{}` through `{path_s}`: `{disp}` ({}); use `{sug}` instead",
                            v.name,
                            Self::optic_focus_desc(plan.cum_kind)
                        ),
                    ));
                }
                let (res_core, res_ty) = match v.name.as_str() {
                    "get" | "iget" => {
                        let getter = self.emit_optic_getter_chain(&plan.steps, s_core, span)?;
                        if is_indexed_op {
                            let (ix_ecore, ix_ty) = self.pack_ix_tuple_ecore(Vec::new(), span)?;
                            let pair_gid = self.tuple_ctor(2, span)?;
                            let pair_tys = vec![ix_ty, plan.a_ty.clone()];
                            (
                                app_spine(ECore::Ctor(pair_gid, pair_tys.clone()), vec![ix_ecore, getter]),
                                Ty::Tuple(pair_tys),
                            )
                        } else {
                            (getter, plan.a_ty.clone())
                        }
                    }
                    "preview" | "ipreview" => {
                        let (opt_id, none_gid, some_gid, none_tag, some_tag) =
                            self.resolved_option_type_and_ctors(span)?;
                        let ix_tup_ty = Self::pack_ix_tuple_type(&plan.ix_tys);
                        let res_elem_ty = if is_indexed_op {
                            Ty::Tuple(vec![ix_tup_ty, plan.a_ty.clone()])
                        } else {
                            plan.a_ty.clone()
                        };
                        let seq_core =
                            self.emit_optic_collect_seq_steps(&plan.steps, Vec::new(), s_core, span)?;
                        let (_, _, seq_nil_tag, seq_cons_tag) = self.resolved_opticseq_ctors();
                        let pair_l = self.fresh_local();
                        let tail_l = self.fresh_local();
                        self.note_local_ty(pair_l, &Ty::Tuple(vec![Self::pack_ix_tuple_type(&plan.ix_tys), plan.a_ty.clone()]));
                        self.note_local_ty(tail_l, &Ty::Adt("OpticSeq".into(), vec![Ty::Unit]));
                        let some_val = if is_indexed_op {
                            ECore::Var(pair_l)
                        } else {
                            let ix_l = self.fresh_local();
                            let val_l = this_val_local(self, &plan.a_ty);
                            self.note_local_ty(ix_l, &Self::pack_ix_tuple_type(&plan.ix_tys));
                            ECore::Case {
                                scrut: Box::new(ECore::Var(pair_l)),
                                alts: vec![CAlt::new(CPat::con(0, vec![ix_l, val_l]), ECore::Var(val_l))],
                            }
                        };
                        let _ = (none_tag, some_tag);
                        let matched = ECore::Case {
                            scrut: Box::new(seq_core),
                            alts: vec![
                                CAlt::new(
                                    CPat::con(seq_nil_tag, Vec::new()),
                                    ECore::Ctor(none_gid, vec![res_elem_ty.clone()]),
                                ),
                                CAlt::new(
                                    CPat::con(seq_cons_tag, vec![pair_l, tail_l]),
                                    app_spine(
                                        ECore::Ctor(some_gid, vec![res_elem_ty.clone()]),
                                        vec![some_val],
                                    ),
                                ),
                            ],
                        };
                        (matched, Ty::Adt(opt_id.into(), vec![res_elem_ty]))
                    }
                    "to-list" | "ito-list" => {
                        let (list_id, nil_gid, cons_gid, _, _) =
                            self.resolved_list_type_and_ctors(span)?;
                        let (_, _, seq_nil_tag, seq_cons_tag) = self.resolved_opticseq_ctors();
                        let ix_tup_ty = Self::pack_ix_tuple_type(&plan.ix_tys);
                        let res_elem_ty = if is_indexed_op {
                            Ty::Tuple(vec![ix_tup_ty.clone(), plan.a_ty.clone()])
                        } else {
                            plan.a_ty.clone()
                        };
                        let seq_core =
                            self.emit_optic_collect_seq_steps(&plan.steps, Vec::new(), s_core, span)?;
                        let conv_gid = self.optic_unit_id("s2l");
                        let seq_l = self.fresh_local();
                        let p_l = self.fresh_local();
                        let t_l = self.fresh_local();
                        self.note_local_ty(seq_l, &Ty::Adt("OpticSeq".into(), vec![Ty::Unit]));
                        self.note_local_ty(p_l, &Ty::Tuple(vec![ix_tup_ty.clone(), plan.a_ty.clone()]));
                        self.note_local_ty(t_l, &Ty::Adt("OpticSeq".into(), vec![Ty::Unit]));
                        let hd_expr = if is_indexed_op {
                            ECore::Var(p_l)
                        } else {
                            let ix_l = self.fresh_local();
                            let val_l = self.fresh_local();
                            self.note_local_ty(ix_l, &ix_tup_ty);
                            self.note_local_ty(val_l, &plan.a_ty);
                            ECore::Case {
                                scrut: Box::new(ECore::Var(p_l)),
                                alts: vec![CAlt::new(CPat::con(0, vec![ix_l, val_l]), ECore::Var(val_l))],
                            }
                        };
                        let rec_call = app_spine(
                            ECore::MkClos { fn_id: conv_gid.clone(), env: Vec::new() },
                            vec![ECore::Var(t_l)],
                        );
                        let conv_body = ECore::Case {
                            scrut: Box::new(ECore::Var(seq_l)),
                            alts: vec![
                                CAlt::new(
                                    CPat::con(seq_nil_tag, Vec::new()),
                                    ECore::Ctor(nil_gid, vec![res_elem_ty.clone()]),
                                ),
                                CAlt::new(
                                    CPat::con(seq_cons_tag, vec![p_l, t_l]),
                                    app_spine(
                                        ECore::Ctor(cons_gid, vec![res_elem_ty.clone()]),
                                        vec![hd_expr, rec_call],
                                    ),
                                ),
                            ],
                        };
                        self.pending_rec.push((
                            conv_gid.clone(),
                            ECore::Lam {
                                params: vec![seq_l],
                                body: Box::new(conv_body),
                            },
                        ));
                        let list_core = app_spine(
                            ECore::MkClos { fn_id: conv_gid, env: Vec::new() },
                            vec![seq_core],
                        );
                        (list_core, Ty::Adt(list_id.into(), vec![res_elem_ty]))
                    }
                    "ifold" => {
                        let ix_tup_ty = Self::pack_ix_tuple_type(&plan.ix_tys);
                        let r_ty = self.uni.fresh();
                        let eff_r = self.uni.fresh_row();
                        let fn_expected = Ty::fun(
                            ix_tup_ty.clone(),
                            Ty::fun(
                                plan.a_ty.clone(),
                                Ty::fun_mult(r_ty.clone(), Mult::Many, eff_r.clone(), r_ty.clone()),
                            ),
                        );
                        let fn_core = self.check(env, &args[1], &fn_expected)?;
                        let init_core = self.check(env, &args[2], &r_ty)?;
                        self.uni.unify_rows(&self.perf, &eff_r).ok();
                        let fn_l = self.fresh_local();
                        let init_l = self.fresh_local();
                        self.note_local_ty(fn_l, &fn_expected);
                        self.note_local_ty(init_l, &r_ty);
                        let seq_core =
                            self.emit_optic_collect_seq_steps(&plan.steps, Vec::new(), s_core, span)?;
                        let (_, _, seq_nil_tag, seq_cons_tag) = self.resolved_opticseq_ctors();
                        let fold_gid = self.optic_unit_id("sfold");
                        let seq_l = self.fresh_local();
                        let p_l = self.fresh_local();
                        let t_l = this_val_local(self, &Ty::Adt("OpticSeq".into(), vec![Ty::Unit]));
                        let ix_l = self.fresh_local();
                        let a_l = self.fresh_local();
                        self.note_local_ty(seq_l, &Ty::Adt("OpticSeq".into(), vec![Ty::Unit]));
                        self.note_local_ty(p_l, &Ty::Tuple(vec![ix_tup_ty.clone(), plan.a_ty.clone()]));
                        self.note_local_ty(ix_l, &ix_tup_ty);
                        self.note_local_ty(a_l, &plan.a_ty);
                        let rest_acc = app_spine(
                            ECore::MkClos {
                                fn_id: fold_gid.clone(),
                                env: vec![ECore::Var(fn_l), ECore::Var(init_l)],
                            },
                            vec![ECore::Var(t_l)],
                        );
                        let step_call = app_spine(
                            ECore::Var(fn_l),
                            vec![ECore::Var(ix_l), ECore::Var(a_l), rest_acc],
                        );
                        let fold_body = ECore::Case {
                            scrut: Box::new(ECore::Var(seq_l)),
                            alts: vec![
                                CAlt::new(CPat::con(seq_nil_tag, Vec::new()), ECore::Var(init_l)),
                                CAlt::new(
                                    CPat::con(seq_cons_tag, vec![p_l, t_l]),
                                    ECore::Case {
                                        scrut: Box::new(ECore::Var(p_l)),
                                        alts: vec![CAlt::new(CPat::con(0, vec![ix_l, a_l]), step_call)],
                                    },
                                ),
                            ],
                        };
                        self.pending_rec.push((
                            fold_gid.clone(),
                            ECore::Lam {
                                params: vec![seq_l],
                                body: Box::new(fold_body),
                            },
                        ));
                        let folded = app_spine(
                            ECore::MkClos {
                                fn_id: fold_gid,
                                env: vec![ECore::Var(fn_l), ECore::Var(init_l)],
                            },
                            vec![seq_core],
                        );
                        (
                            wrap_lets(vec![(fn_l, fn_core), (init_l, init_core)], folded),
                            self.uni.zonk(&r_ty),
                        )
                    }
                    "set" | "iset" => {
                        let val_core = self.check(env, &args[1], &plan.b_ty).map_err(|e| {
                            if let Some((_, Some(tc))) = (!plan.provenance.1.is_none()).then_some(&plan.provenance) {
                                return Error::at(
                                    args[1].span(),
                                    format!(
                                        "cannot change `{}`: type parameter `{}` of `{}` is also used by `{}` ({})",
                                        tc.seg_text, tc.type_param, tc.record_or_adt, tc.shared_member, e.message
                                    ),
                                );
                            }
                            if segs.iter().any(|sg| matches!(sg, ast::OpticSeg::Ix(..))) {
                                let a_z = self.uni.zonk(&plan.a_ty);
                                return Error::at(
                                    args[1].span(),
                                    format!(
                                        "cannot change element type from `{a_z}` through single-element index `.[_]`; use `.[]` to transform all elements ({})",
                                        e.message
                                    ),
                                );
                            }
                            e
                        })?;
                        let val_l = self.fresh_local();
                        self.note_local_ty(val_l, &plan.b_ty);
                        let mod_core = self.emit_optic_modify_plan(
                            &plan,
                            &mut |_this, _ix, _focus| Ok(ECore::Var(val_l)),
                            s_core,
                            span,
                        )?;
                        (
                            ECore::Let(val_l, Box::new(val_core), Box::new(mod_core)),
                            self.uni.zonk(&plan.t_ty),
                        )
                    }
                    "over" | "iover" => {
                        let ix_tup_ty = Self::pack_ix_tuple_type(&plan.ix_tys);
                        let fn_eff = self.uni.fresh_row();
                        let mult = match plan.cum_kind {
                            "K_Iso" | "K_Lens" => Mult::One,
                            "K_Prism" | "K_Affine" => Mult::Aff,
                            _ => Mult::Many,
                        };
                        let fn_expected = if is_indexed_op {
                            Ty::fun(
                                ix_tup_ty.clone(),
                                Ty::fun_mult(plan.a_ty.clone(), mult, fn_eff.clone(), plan.b_ty.clone()),
                            )
                        } else {
                            Ty::fun_mult(plan.a_ty.clone(), mult, fn_eff.clone(), plan.b_ty.clone())
                        };
                        let fn_core = self.check(env, &args[1], &fn_expected).map_err(|e| {
                            if let Some(tc) = &plan.provenance.1 {
                                return Error::at(
                                    args[1].span(),
                                    format!(
                                        "cannot change `{}`: type parameter `{}` of `{}` is also used by `{}` ({})",
                                        tc.seg_text, tc.type_param, tc.record_or_adt, tc.shared_member, e.message
                                    ),
                                );
                            }
                            e
                        })?;
                        let merged_perf = self
                            .uni
                            .union_rows(&self.perf, &fn_eff)
                            .map_err(|m| Error::at(span, m))?;
                        self.perf = merged_perf;
                        let fn_l = self.fresh_local();
                        self.note_local_ty(fn_l, &fn_expected);
                        let mod_core = self.emit_optic_modify_plan(
                            &plan,
                            &mut |this, ix_vars, focus| {
                                if is_indexed_op {
                                    let pairs: Vec<(ECore, Ty)> = ix_vars
                                        .iter()
                                        .map(|(l, t)| (ECore::Var(*l), t.clone()))
                                        .collect();
                                    let (ix_ecore, _) = this.pack_ix_tuple_ecore(pairs, span)?;
                                    Ok(app_spine(ECore::Var(fn_l), vec![ix_ecore, focus]))
                                } else {
                                    Ok(app_spine(ECore::Var(fn_l), vec![focus]))
                                }
                            },
                            s_core,
                            span,
                        )?;
                        (
                            ECore::Let(fn_l, Box::new(fn_core), Box::new(mod_core)),
                            self.uni.zonk(&plan.t_ty),
                        )
                    }
                    _ => unreachable!(),
                };
                let full_core = wrap_lets(ix_binds, res_core);
                return self.apply_trailing_optic_args(env, full_core, res_ty, &args[needed..], span);
                }
            }
        }

        // General path: first-class optic or combinator (`>>>`, `compose`, `filtered`, `no-ix`, `reindexed`, `mapped`, partial calls).
        let (head_args, tail_args) = if pre_target.is_some() {
            (&args[..needed], &args[needed..])
        } else {
            (args, &[][..])
        };
        let (ty, ctx, _obligs, _ptys) = self.instantiate_optic_value_scheme(v);
        let mut wants = Vec::new();
        for (_, c) in &ctx {
            let wid = self.want_counter;
            self.want_counter += 1;
            self.wants.push(Want {
                id: wid,
                class: c.clone(),
                scope: env.dicts.clone(),
                span,
                method: false,
                method_slot: None,
                evidence_index: None,
                solved: None,
                in_cancellable_scope: self.cancellable_scope_depth > 0,
                unguarded_in_diverges: self.cur_def_diverges_span.is_some()
                    && !self.branch_has_cancel_checkpoint,
            });
            wants.push((wid, c.clone()));
        }
        let mut cur_ty = ty;
        let mut arg_locals = Vec::new();
        let mut arg_tys = Vec::new();
        let mut binds = Vec::new();
        for (i, a) in head_args.iter().enumerate() {
            let zcur = self.uni.zonk(&cur_ty);
            let Ty::Fun(dom, _m, eff, cod) = zcur else {
                return Err(Error::at(
                    a.span(),
                    crate::diagnostic!("too many arguments to `{}` (result type `{}`)", v.name, zcur),
                ));
            };
            let acore = if pre_target.as_ref().is_some_and(|(idx, _, _)| *idx == i) {
                let (_, s_core, s_ty) = pre_target.take().unwrap();
                self.unify_arg(&s_ty, &dom).map_err(|m| Error::at(a.span(), m))?;
                s_core
            } else {
                self.check(env, a, &dom)?
            };
            let merged = self.uni.union_rows(&self.perf, &eff).map_err(|m| Error::at(span, m))?;
            self.perf = merged;
            let al = self.fresh_local();
            let dt = self.uni.zonk(&dom);
            self.note_local_ty(al, &dt);
            binds.push((al, acore));
            arg_locals.push(al);
            arg_tys.push(dt);
            cur_ty = *cod;
        }
        if matches!(v.name.as_str(), ">>>" | "compose") && arg_tys.len() >= 2 {
            let f_z = self.uni.zonk(&arg_tys[0]);
            let g_z = self.uni.zonk(&arg_tys[1]);
            match (&f_z, &g_z) {
                (Ty::Adt(id1, a1), Ty::Adt(id2, a2))
                    if id1.as_str() == "IxOptic" && id2.as_str() == "IxOptic" =>
                {
                    if let (Some(a1_in), Some(b1_out), Some(s2_in), Some(t2_out)) =
                        (a1.get(4), a1.get(5), a2.get(2), a2.get(3))
                    {
                        self.uni.unify(a1_in, s2_in).map_err(|m| Error::at(span, m))?;
                        self.uni.unify(b1_out, t2_out).map_err(|m| Error::at(span, m))?;
                    }
                }
                (Ty::Adt(id1, a1), Ty::Fun(ga, fm, fe, _)) if id1.as_str() == "IxOptic" => {
                    if let (Some(s1), Some(t1), Some(a1_in), Some(b1_out)) =
                        (a1.get(2), a1.get(3), a1.get(4), a1.get(5))
                    {
                        self.uni.unify(s1, t1).map_err(|m| Error::at(span, m))?;
                        self.uni.unify(a1_in, b1_out).map_err(|m| Error::at(span, m))?;
                        self.uni.unify(a1_in, ga).map_err(|m| Error::at(span, m))?;
                        self.uni.unify_rows(fe, &EffRow::pure()).map_err(|m| Error::at(span, m))?;
                        crate::types::unify_mults(*fm, Mult::Many).map_err(|m| Error::at(span, m))?;
                    }
                }
                (Ty::Fun(_, m1, e1, res1), Ty::Fun(arg2, m2, e2, _)) => {
                    self.uni.unify(res1, arg2).map_err(|m| Error::at(span, m))?;
                    self.uni.unify_rows(e1, e2).map_err(|m| Error::at(span, m))?;
                    crate::types::unify_mults(*m1, Mult::Many).map_err(|m| Error::at(span, m))?;
                    crate::types::unify_mults(*m2, Mult::Many).map_err(|m| Error::at(span, m))?;
                }
                _ => {}
            }
        }
        let res_ty_z = self.uni.zonk(&cur_ty);
        // If saturated, emit direct body; if partial, wrap remaining lambda params!
        let mut rem_params = Vec::new();
        let mut rem_tys = Vec::new();
        let mut final_ret = res_ty_z.clone();
        let is_saturated = needed < 99 && arg_locals.len() >= needed;
        if !is_saturated {
            while let Ty::Fun(dom, _, _, cod) = self.uni.zonk(&final_ret) {
                let pl = self.fresh_local();
                self.note_local_ty(pl, &dom);
                rem_params.push(pl);
                rem_tys.push(*dom);
                final_ret = *cod;
            }
        }
        let mut all_locals = arg_locals;
        all_locals.extend(rem_params.iter().copied());
        let mut all_tys = arg_tys;
        all_tys.extend(rem_tys);
        let body = if v.name == "mapped" {
            let (mapped_core, _) = self.elab_optic_builtin_value(env, v, &[], span)?;
            let mut app_c = mapped_core;
            if !all_locals.is_empty() {
                app_c = app_spine(app_c, all_locals.into_iter().map(ECore::Var).collect());
            }
            app_c
        } else {
            let id = self.pending_optic_counter;
            self.pending_optic_counter += 1;
            let synth_name = format!("__pending_optic_comb_{}_{}", self.cur_def_name, id);
            self.pending_optic_combinators.push(PendingOpticCombinator {
                synth_name: synth_name.clone(),
                op_name: v.name.clone(),
                args: all_locals,
                arg_tys: all_tys,
                res_ty: final_ret,
                wants,
                mapped_a: None,
                mapped_b: None,
                span,
            });
            ECore::Global(GlobalId::from_interned(synth_name.into()), Vec::new())
        };
        let wrapped = if rem_params.is_empty() {
            body
        } else {
            ECore::Lam {
                params: rem_params,
                body: Box::new(body),
            }
        };
        let core = wrap_lets(binds, wrapped);
        if !tail_args.is_empty() {
            self.apply_trailing_optic_args(env, core, res_ty_z, tail_args, span)
        } else {
            Ok((core, res_ty_z))
        }
    }

    #[crate::grows_stack]
    fn apply_trailing_optic_args(
        &mut self,
        env: &mut Env,
        mut core: ECore,
        mut ty: Ty,
        rest: &[ast::Term],
        span: ast::Span,
    ) -> Result<(ECore, Ty)> {
        for a in rest {
            let zty = self.uni.zonk(&ty);
            let (dom, eff, cod) = match zty {
                Ty::Fun(dom, _, eff, cod) => (*dom, eff, *cod),
                other
                    if matches!(other, Ty::Meta(_))
                        || (self.uni.defer_stuck_families()
                            && self.uni.is_stuck_family_ty(&other)) =>
                {
                    let dom = self.uni.fresh();
                    let eff = self.uni.fresh_row();
                    let cod = self.uni.fresh();
                    let prev_span = self.uni.set_family_eq_span(Some(span));
                    let ures = self
                        .uni
                        .unify(&other, &Ty::fun_mult(dom.clone(), Mult::Flex, eff.clone(), cod.clone()))
                        .map_err(|m| Error::at(span, m));
                    self.uni.set_family_eq_span(prev_span);
                    ures?;
                    (dom, eff, cod)
                }
                other => {
                    return Err(Error::at(
                        a.span(),
                        crate::diagnostic!("cannot apply extra argument to `{}`", other),
                    ));
                }
            };
            let acore = self.check(env, a, &dom)?;
            let merged = self.uni.union_rows(&self.perf, &eff).map_err(|m| Error::at(span, m))?;
            self.perf = merged;
            core = app_spine(core, vec![acore]);
            ty = self.uni.zonk(&cod);
        }
        Ok((core, ty))
    }
}

fn this_val_local(checker: &mut Checker, ty: &Ty) -> LocalId {
    let l = checker.fresh_local();
    checker.note_local_ty(l, ty);
    l
}
