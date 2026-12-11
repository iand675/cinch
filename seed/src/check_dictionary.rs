// Dictionary selection with an explicit inference store, reusable by index checks.
// Each resolver owns its inference store; term elaboration commits it explicitly.
struct DictionaryTransfer {
    instance: usize,
    obligs: Vec<PropOblig>,
    container: Option<GlobalId>,
    wanted: ClassApp,
    subdicts: Vec<(String, Vec<Ty>)>,
    span: ast::Span,
}

enum ResolverUni<'a> {
    Owned(Unifier),
    Shared(&'a CheckerUnifier),
}

impl ResolverUni<'_> {
    fn into_owned(self) -> Unifier {
        match self {
            ResolverUni::Owned(uni) => uni,
            ResolverUni::Shared(uni) => uni.clone_unifier(),
        }
    }

    fn with_ref<R>(&self, f: impl FnOnce(&Unifier) -> R) -> R {
        match self {
            ResolverUni::Owned(uni) => f(uni),
            ResolverUni::Shared(uni) => f(&uni.borrow()),
        }
    }

    fn with_mut<R>(&mut self, f: impl FnOnce(&mut Unifier) -> R) -> R {
        match self {
            ResolverUni::Owned(uni) => f(uni),
            ResolverUni::Shared(uni) => f(&mut uni.borrow_mut()),
        }
    }

    #[crate::grows_stack]
    fn zonk(&self, ty: &Ty) -> Ty { self.with_ref(|u| u.zonk(ty)) }
    fn zonk_class(&self, class: &ClassApp) -> ClassApp { self.with_ref(|u| u.zonk_class(class)) }
    fn zonk_row(&self, r: &EffRow) -> EffRow { self.with_ref(|u| u.zonk_row(r)) }
    #[crate::grows_stack]
    fn free_metas(&self, ty: &Ty) -> Vec<EitherMeta> { self.with_ref(|u| u.free_metas(ty)) }
    #[crate::grows_stack]
    fn resolve_prop(&self, p: &PTerm) -> PTerm { self.with_ref(|u| u.resolve_prop(p)) }
    fn snapshot(&mut self) -> crate::types::Snapshot { self.with_mut(|u| u.snapshot()) }
    fn commit(&mut self, s: crate::types::Snapshot) { self.with_mut(|u| u.commit(s)) }
    #[crate::grows_stack]
    fn rollback_to(&mut self, s: crate::types::Snapshot) { self.with_mut(|u| u.rollback_to(s)) }
    #[crate::grows_stack]
    fn unify(&mut self, a: &Ty, b: &Ty) -> std::result::Result<(), String> { self.with_mut(|u| u.unify(a, b)) }
    fn unify_rows(&mut self, a: &EffRow, b: &EffRow) -> std::result::Result<(), String> { self.with_mut(|u| u.unify_rows(a, b)) }
    #[crate::grows_stack]
    fn unify_idx(&mut self, a: &ITerm, b: &ITerm) -> std::result::Result<(), String> { self.with_mut(|u| u.unify_idx(a, b)) }
    fn fresh(&mut self) -> Ty { self.with_mut(|u| u.fresh()) }
    #[crate::grows_stack]
    fn fresh_idx(&mut self) -> Ty { self.with_mut(|u| u.fresh_idx()) }
    #[crate::grows_stack]
    fn fresh_prop(&mut self) -> Ty { self.with_mut(|u| u.fresh_prop()) }
    #[crate::grows_stack]
    fn fresh_row(&mut self) -> EffRow { self.with_mut(|u| u.fresh_row()) }
    #[crate::grows_stack]
    fn note_flex_region(&mut self, name: impl Into<crate::intern::Interned>) { self.with_mut(|u| u.note_flex_region(name)); }
    #[crate::grows_stack]
    fn defer_stuck_families(&self) -> bool { self.with_ref(|u| u.defer_stuck_families()) }
    #[crate::grows_stack]
    fn set_defer_stuck_families(&mut self, enabled: bool) { self.with_mut(|u| u.set_defer_stuck_families(enabled)); }
}

struct DictionaryResolver<'a> {
    checker: &'a Checker,
    uni: ResolverUni<'a>,
    transfers: Vec<DictionaryTransfer>,
}

impl DictionaryResolver<'_> {
    fn literal_metas(&self) -> Vec<EitherMeta> {
        let mut result = Vec::new();
        for pending in &self.checker.literal_pends {
            for meta in self.uni.free_metas(&pending.ty) {
                if !result.contains(&meta) {
                    result.push(meta);
                }
            }
        }
        for po in &self.checker.pending_optics {
            for ty in [&po.s_ty, &po.t_ty, &po.a_ty, &po.b_ty, &po.kind_ty, &po.is_ty] {
                for meta in self.uni.free_metas(ty) {
                    if !result.contains(&meta) {
                        result.push(meta);
                    }
                }
            }
        }
        result
    }

    fn lexical<B: Clone>(&mut self, wanted: &ClassApp, scope: &[(B, ClassApp)]) -> Option<DictExpr<B>> {
        let wanted_z = self.uni.zonk_class(wanted);
        for (local, binder) in scope.iter().rev() {
            let binder_z = self.uni.zonk_class(binder);
            if binder_z.class == wanted_z.class {
                let trial = self.uni.snapshot();
                let ok = self.uni.unify(
                    &Ty::Adt(binder_z.class.clone().into(), binder_z.args.clone()),
                    &Ty::Adt(wanted_z.class.clone().into(), wanted_z.args.clone()),
                );
                if ok.is_ok() {
                    self.uni.commit(trial);
                    return Some(DictExpr::Binder(local.clone()));
                }
                self.uni.rollback_to(trial);
            }
        }
        None
    }

    fn solve<B: Clone + From<LocalId>>(
        &mut self,
        wanted: &ClassApp,
        scope: &[(B, ClassApp)],
        depth: usize,
        span: ast::Span,
    ) -> Result<SolveOutcome<B>> {
        let saved_defer = self.uni.defer_stuck_families();
        self.uni.set_defer_stuck_families(false);
        let res = self.solve_inner(wanted, scope, depth, span);
        self.uni.set_defer_stuck_families(saved_defer);
        res
    }

    /// `HasField "f" r a` (surface syntax v2 section 4.6): undetermined
    /// while `r` is unknown, so the obligation waits for the binding's
    /// other constraints to fix it; a record type answers it with its
    /// field, whose type `a` takes; any other type needs a `HasField`
    /// constraint in scope. A record's evidence is never guessed from the
    /// field name, so records may share field names freely.
    fn solve_has_field<B: Clone>(
        &mut self,
        wanted: &ClassApp,
        scope: &[(B, ClassApp)],
        span: ast::Span,
    ) -> Result<SolveOutcome<B>> {
        let [label, record, result] = wanted.args.as_slice() else {
            return Err(Error::at(span, crate::diagnostic!("HasField takes a field name, a record and its type, got {}", wanted)));
        };
        let field = match label {
            Ty::Adt(text, args) if args.is_empty() && text.as_str().len() >= 2 && text.as_str().starts_with('"') && text.as_str().ends_with('"') => {
                text.as_str()[1..text.as_str().len() - 1].to_string()
            }
            other => {
                return Err(Error::at(
                    span,
                    crate::diagnostic!("HasField's first argument is a field name, a string literal such as \"name\", not {}", other),
                ))
            }
        };
        match record {
            Ty::Meta(_) => Ok(Ambiguous),
            Ty::Adt(name, args) => {
                let info = self.checker.lookup_known_type(name).map_err(|e| Error::at(span, e.message))?;
                let Some(fields) = info.fields.as_ref() else {
                    return Err(Error::at(
                        span,
                        crate::diagnostic!(
                            "{} is not a record; it has no field {}",
                            crate::spelling::Nominal(name),
                            field
                        ),
                    ));
                };
                let Some(index) = fields.iter().position(|f| f == &field) else {
                    return Err(Error::at(
                        span,
                        crate::diagnostic!("unknown record field {} on {}", field, crate::spelling::Nominal(name)),
                    ));
                };
                let ctor = info.ctors.first().map(|(n, _)| n.as_str()).unwrap_or(&info.name);
                let field_ty = match self.checker.qualified.get(&(info.module.clone(), ctor.to_string())).map(|v| &v.kind) {
                    Some(ValueKind::Ctor { field_tys, ty_params, .. }) => {
                        let map: HashMap<String, Ty> = ty_params.iter().cloned().zip(args.iter().cloned()).collect();
                        Checker::subst_ty(&field_tys[index], &map)
                    }
                    _ => {
                        return Err(Error::at(
                            span,
                            crate::diagnostic!("{} has no constructor", crate::spelling::Nominal(name)),
                        ))
                    }
                };
                self.uni.unify(result, &field_ty).map_err(|m| Error::at(span, m))?;
                Ok(Solved(DictExpr::Field(record.clone(), field, span)))
            }
            _ => match self.lexical(wanted, scope) {
                Some(dictionary) => Ok(Solved(dictionary)),
                None => {
                    // A rigid parameter reads as its source name.
                    let shown = match record {
                        Ty::Param(name) => name.as_str().split('#').next().unwrap_or(name.as_str()).to_string(),
                        other => crate::diagnostic!("{}", other),
                    };
                    Err(Error::at(
                        span,
                        format!(
                            "{shown} has no field {field} here: a function that reads `.{field}` of a type parameter takes a `HasField \"{field}\" {shown} a` constraint"
                        ),
                    ))
                }
            },
        }
    }

    fn solve_inner<B: Clone + From<LocalId>>(
        &mut self,
        wanted: &ClassApp,
        scope: &[(B, ClassApp)],
        depth: usize,
        span: ast::Span,
    ) -> Result<SolveOutcome<B>> {
        if depth > 64 {
            return Err(Error::at(
                span,
                "dictionary resolution too deep (recursive instance?)",
            ));
        }
        let wanted_z = self.uni.zonk_class(wanted);
        if wanted_z.class == "HasField" {
            return self.solve_has_field(&wanted_z, scope, span);
        }
        // The same lexical matcher serves term calls and law telescopes.
        if let Some(dictionary) = self.lexical(&wanted_z, scope) { return Ok(Solved(dictionary)); }
        // Runtime and user lexical capabilities are lexical evidence only:
        // there are no global instances (decision D21).
        if self.checker.is_capability(&wanted_z.class) {
            let hint = if wanted_z.class == "Runtime" {
                "supply one lexically with `with (rt = ...) in` or `f @{rt = ...}`, or take a `Runtime r =>` constraint"
            } else {
                "supply one lexically with `with (cap = ...) in` or `f @{cap = ...}`, or take it in a constraint"
            };
            return Err(Error::at(
                span,
                crate::diagnostic!("no {} capability in scope; {}", wanted_z, hint),
            ));
        }
        let class = wanted_z.class.clone();
        // The `Copy` class is compiler-known with structural instances
        // (ownership and usage design, section 3); there are no user
        // instances and its dictionary is a marker.
        if class == "Copy" {
            if let [t] = wanted_z.args.as_slice() {
                if !self.uni.free_metas(t).is_empty() {
                    // An undetermined literal may still fix the type.
                    return Ok(Ambiguous);
                }
                return if self.checker.copy_structural(t, scope, &mut Vec::new()) {
                    Ok(Solved(DictExpr::Marker))
                } else {
                    Err(Error::at(
                        span,
                        crate::diagnostic!(
                            "no Copy evidence for {} (copying needs a Copy type or a `Copy a =>` constraint)",
                            t
                        ),
                    ))
                };
            }
            return Err(Error::at(
                span,
                crate::diagnostic!("Copy expects exactly one type argument, got {}", wanted_z),
            ));
        }
        if class == "Share" {
            if let [t] = wanted_z.args.as_slice() {
                if !self.uni.free_metas(t).is_empty() {
                    return Ok(Ambiguous);
                }
                return if self.checker.share_structural(t, scope, &mut Vec::new()) {
                    Ok(Solved(DictExpr::Marker))
                } else {
                    Err(Error::at(
                        span,
                        crate::diagnostic!(
                            "no Share evidence for {} (sharing across concurrent/abandoned workers requires a Share type or a `Share a =>` constraint)",
                            t
                        ),
                    ))
                };
            }
            return Err(Error::at(
                span,
                crate::diagnostic!("Share expects exactly one type argument, got {}", wanted_z),
            ));
        }
        // `Nonempty a` is compiler-known with structural instances: a type
        // is inhabited when one of its constructors has every field
        // inhabited (surface syntax v2 section 7.7). `#[diverges]` states
        // it of its return type so `#[diverges] loop: False` is rejected.
        if class == "Nonempty" {
            if let [t] = wanted_z.args.as_slice() {
                if !self.uni.free_metas(t).is_empty() {
                    return Ok(Ambiguous);
                }
                return if !self.checker.type_is_uninhabited(t, &mut std::collections::HashSet::new()) {
                    Ok(Solved(DictExpr::Marker))
                } else {
                    Err(Error::at(
                        span,
                        crate::diagnostic!(
                            "no Nonempty evidence for {} (a `#[diverges]` return type must be provably inhabited)",
                            t
                        ),
                    ))
                };
            }
            return Err(Error::at(
                span,
                crate::diagnostic!("Nonempty expects exactly one type argument, got {}", wanted_z),
            ));
        }
        if class == "Kernel" {
            if let [t] = wanted_z.args.as_slice() {
                if !self.uni.free_metas(t).is_empty() {
                    return Ok(Ambiguous);
                }
                return match self.checker.kernel_structural(t, scope) {
                    Ok(()) => Ok(Solved(DictExpr::Marker)),
                    Err(reason) => Err(Error::at(
                        span,
                        crate::diagnostic!("no Kernel evidence for {}: {}", t, reason),
                    )),
                };
            }
            return Err(Error::at(
                span,
                crate::diagnostic!("Kernel expects exactly one type argument, got {}", wanted_z),
            ));
        }
        if class == "Boxed" {
            if let [t] = wanted_z.args.as_slice() {
                if !self.uni.free_metas(t).is_empty() {
                    return Ok(Ambiguous);
                }
                return match self.checker.boxed_structural(t, scope) {
                    Ok(()) => Ok(Solved(DictExpr::Marker)),
                    Err(reason) => Err(Error::at(
                        span,
                        crate::diagnostic!("no Boxed evidence for {}: {}", t, reason),
                    )),
                };
            }
            return Err(Error::at(
                span,
                crate::diagnostic!("Boxed expects exactly one type argument, got {}", wanted_z),
            ));
        }
        if matches!(class.as_str(), "Direct" | "Concurrent" | "ParSafe") {
            if let [r] = wanted_z.args.as_slice() {
                if let Ty::Row(row) = r {
                    let rz = self.uni.zonk_row(row);
                    // Wait on unresolved meta tails unless already satisfied lexically in scope.
                    if matches!(rz.tail, RowTail::Meta(_)) {
                        return Ok(Ambiguous);
                    }
                    // Also wait on type metas inside label type arguments (`State ?a`).
                    if rz.labels.iter().any(|l| {
                        l.ty_arg
                            .as_ref()
                            .is_some_and(|t| !self.uni.free_metas(t).is_empty())
                    }) {
                        return Ok(Ambiguous);
                    }
                }
                let res = match class.as_str() {
                    "Direct" => self.checker.direct_row_structural(r, scope),
                    "Concurrent" => self.checker.concurrent_row_structural(r, scope),
                    _ => self.checker.par_safe_row_structural(r, scope),
                };
                return match res {
                    Ok(()) => Ok(Solved(DictExpr::Marker)),
                    Err(reason) => Err(Error::at(
                        span,
                        crate::diagnostic!("no {} evidence for {}: {}", class, r, reason),
                    )),
                };
            }
            return Err(Error::at(
                span,
                crate::diagnostic!("{} expects exactly one row argument, got {}", class, wanted_z),
            ));
        }
        if class == "Is" {
            if let [have, need] = wanted_z.args.as_slice() {
                let have_z = self.uni.zonk(have);
                let need_z = self.uni.zonk(need);
                if have_z == need_z {
                    return Ok(Solved(DictExpr::Marker));
                }
                if let Some(nn) = Checker::optic_kind_name(&need_z) {
                    for (_, binder) in scope.iter().rev() {
                        let bz = self.uni.zonk_class(binder);
                        if bz.class == "Is" {
                            if let [b_have, b_need] = bz.args.as_slice() {
                                if self.uni.zonk(b_have) == have_z {
                                    if let Some(bn) = Checker::optic_kind_name(&self.uni.zonk(b_need)) {
                                        if Checker::optic_is_subkind(bn, nn) {
                                            return Ok(Solved(DictExpr::Marker));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if !self.uni.free_metas(&have_z).is_empty() || !self.uni.free_metas(&need_z).is_empty() {
                    return Ok(Ambiguous);
                }
                if let (Some(h), Some(n)) = (
                    Checker::optic_kind_name(&have_z),
                    Checker::optic_kind_name(&need_z),
                ) {
                    if Checker::optic_is_subkind(h, n) {
                        return Ok(Solved(DictExpr::Marker));
                    }
                    let have_disp = Checker::optic_display_kind(h);
                    let need_disp = Checker::optic_display_kind(n);
                    if let Some((facts, _)) = self
                        .checker
                        .optic_span_provenances
                        .get(&(span.line(), span.col()))
                    {
                        if let Some(weak) = facts.iter().rfind(|f| !Checker::optic_is_subkind(f.new_kind, n)) {
                            return Err(Error::at(
                                weak.span,
                                format!(
                                    "optic has kind `{have_disp}`, not `{need_disp}`: `{}` ({})",
                                    weak.seg_text, weak.reason
                                ),
                            ));
                        }
                    }
                    return Err(Error::at(
                        span,
                        format!(
                            "optic has kind `{have_disp}`, which cannot be used as `{need_disp}`"
                        ),
                    ));
                }
                return Err(Error::at(
                    span,
                    crate::diagnostic!("optic kind `{}` does not satisfy `{}`", have_z, need_z),
                ));
            }
        }
        // Collection literals default their container when nothing else
        // determines it (surface grammar local amendments section 10):
        // `[..]` unconstrained is a `List`, `{..}` a `Map`.
        if class == crate::known::FROM_LIST && wanted_z.args.len() == 2 {
            if matches!(self.uni.zonk(&wanted_z.args[0]), Ty::Meta(_)) {
                let list = Ty::Adt(crate::known::LIST.into(), vec![wanted_z.args[1].clone()]);
                self.uni
                    .unify(&wanted_z.args[0], &list)
                    .map_err(|m| Error::at(span, m))?;
            }
        } else if class == crate::known::FROM_MAP && wanted_z.args.len() == 3 {
            if matches!(self.uni.zonk(&wanted_z.args[0]), Ty::Meta(_)) {
                let map = Ty::Adt(
                    crate::known::MAP.into(),
                    vec![wanted_z.args[1].clone(), wanted_z.args[2].clone()],
                );
                self.uni
                    .unify(&wanted_z.args[0], &map)
                    .map_err(|m| Error::at(span, m))?;
            }
        }
        let wanted_z = self.uni.zonk_class(wanted);
        let wanted_app = Ty::Adt(class.clone().into(), wanted_z.args.clone());
        let mut matches: Vec<MatchCand> = Vec::new();
        // Candidate trials run inside `outer`. Every trial is rolled back
        // after its candidate is measured, so between trials the store only
        // gains the candidates' fresh instance parameters. The counters
        // let the winner be replayed on exactly the store its trial saw.
        let outer = self.uni.snapshot();
        let (mut fresh_types, mut fresh_props, mut fresh_idxs, mut fresh_rows) = (0usize, 0usize, 0usize, 0usize);
        let mut fresh_reg_counter = 0usize;
        // The searched bucket is a dependency (design/compilation-speed.md
        // section 3, "negative lookups are dependencies"): record it before
        // the trials so a search that finds nothing is recorded exactly
        // like one that finds a candidate. The head comes from the wanted
        // class application; an undetermined head records `*`, which makes
        // the dependency coarser rather than absent.
        let bucket_head = wanted_z
            .args
            .first()
            .map(|t| self.uni.zonk(t).to_string())
            .and_then(|t| crate::driver::query::head_symbol(&t))
            .unwrap_or_else(|| "*".to_string());
        self.checker.record_instance_search(&class, &bucket_head);
        let mut star_search = None;
        if self.checker.base_instance_buckets.is_some() {
            let head = wanted_z.args.first().map(|t| crate::check::base_bucket_head(&self.uni.zonk(t)));
            match head.as_deref() {
                None | Some("*") => star_search = self.checker.base_star_search(&class),
                Some(head) => self.checker.note_base_bucket(&class, head),
            }
        }
        if let Some(idxs) = self.checker.resolution_class_indices(&class) {
            for &i in idxs {
                if !self.checker.resolution_instances()[i].implicit && Some(i) != self.checker.self_instance
                {
                    continue;
                }
                // A parameterized module's declared instance needs its
                // module's parameters: it resolves only inside that module,
                // where the parameters are the definition's leading
                // dictionary binders (module parameters as module
                // arguments). Each instantiation publishes its own copy.
                if self.checker.resolution_instances()[i].base
                    && self.checker.resolution_instances()[i].module != self.checker.current_module
                    && Some(i) != self.checker.self_instance
                {
                    continue;
                }
                let inst = &self.checker.resolution_instances()[i];
                // One-way match: the instance's parameters become fresh
                // metavariables and the target is unified with the wanted
                // class application in a trial scope, so a candidate that
                // fails leaves no bindings. A wanted metavariable is
                // determined by the unique matching instance, which is what
                // fixes literal types (primitive types specification,
                // section 7). Predicate parameters (`refined p T`'s `p`)
                // become proposition metavariables and bind by proposition
                // unification in the lattice match.
                let prop_params = Checker::prop_param_names(&inst.params, &inst.target);
                let mut fresh: HashMap<String, Ty> = HashMap::new();
                let mut fresh_r: HashMap<String, RowTail> = HashMap::new();
                let mut fresh_regs: HashMap<String, String> = HashMap::new();
                let fresh_before = (fresh_types, fresh_props, fresh_idxs, fresh_rows);
                for p in &inst.params {
                    fresh.insert(
                        p.clone(),
                        if prop_params.contains(p) {
                            fresh_props += 1;
                            self.uni.fresh_prop()
                        } else {
                            fresh_types += 1;
                            self.uni.fresh()
                        },
                    );
                }
                for (p, _) in &inst.val_params {
                    fresh_idxs += 1;
                    fresh.insert(p.clone(), self.uni.fresh_idx());
                }
                for p in &inst.prop_params {
                    fresh_props += 1;
                    fresh.insert(p.clone(), self.uni.fresh_prop());
                }
                for r in &inst.row_params {
                    fresh_rows += 1;
                    fresh_r.insert(r.clone(), self.uni.fresh_row().tail);
                }
                for r in &inst.region_params {
                    fresh_reg_counter += 1;
                    let fr = format!("{r}#d{depth}_{fresh_reg_counter}");
                    self.uni.note_flex_region(fr.as_str());
                    fresh_regs.insert(r.clone(), fr);
                }
                let target = Checker::subst_full_class(&inst.target, &fresh, &fresh_r, &fresh_regs);
                let trial = self.uni.snapshot();
                let target_app = Ty::Adt(class.clone().into(), target.args.clone());
                // Structural matching first (the ordinary case), then the
                // refinement lattice: a head at `refined h` serves every
                // want whose predicate implies `h` (the value weakens to
                // the head), and a plain head serves refined wants (the
                // container's methods at the point).
                let matched = self.uni.unify(&target_app, &wanted_app).is_ok()
                    || self
                        .uni
                        .with_mut(|u| self.checker.lattice_match(&target.args, &wanted_z.args, u));
                if !matched {
                    self.uni.rollback_to(trial);
                    continue;
                }
                // A candidate whose target leaves an instance parameter
                // bound only to an UNDETERMINED metavariable is not
                // applicable to THIS want; it is not a malformed
                // instance. `Eq (Down a)` structurally matches a want
                // `Eq ?x` (from an unannotated literal, say) by binding
                // `?x := Down ?a`, which determines nothing, and the
                // wanted type is meant to come from the context (literal
                // defaulting, D7) rather than from an instance chosen
                // here. Skipping the candidate lets a later candidate or
                // the deferral below handle the want; erroring here
                // aborted the whole obligation as soon as any instance
                // with a parameter sat earlier in the family than the
                // nullary instance that used to answer it.
                let mut sub = HashMap::new();
                let mut determined = true;
                for p in inst
                    .params
                    .iter()
                    .chain(inst.val_params.iter().map(|(n, _)| n))
                    .chain(inst.prop_params.iter())
                {
                    let t = self.uni.zonk(&fresh[p]);
                    if t == fresh[p] {
                        determined = false;
                        break;
                    }
                    sub.insert(p.clone(), t);
                }
                if !determined {
                    self.uni.rollback_to(trial);
                    continue;
                }
                let mut cond = self.uni.with_ref(|u| self.checker.head_cond(&target.args, u));
                for item in &inst.ctx {
                    if let InstCtx::Oblig(PropOblig::Pred(p)) = item {
                        // A constraint-form instance's applicability
                        // condition is its obligation set (ordered by the
                        // same implication lattice).
                        let p = Checker::subst_prop_full(p, &sub, &fresh_r, &fresh_regs);
                        let p = self.uni.resolve_prop(&p);
                        cond = Some(match cond {
                            None => p,
                            Some(q) => PTerm::And(Box::new(q), Box::new(p)),
                        });
                    }
                }
                self.uni.rollback_to(trial);
                matches.push(MatchCand {
                    idx: i,
                    sub,
                    fresh,
                    fresh_rows: fresh_r,
                    fresh_regs,
                    fresh_before,
                    cond,
                    generic_head: !prop_params.is_empty() || !inst.prop_params.is_empty(),
                });
            }
        }
        if matches.is_empty() {
            if class == "Compose" {
                if let [f_arg, g_arg] = wanted_z.args.as_slice() {
                    let f_z = self.uni.zonk(f_arg);
                    let g_z = self.uni.zonk(g_arg);
                    if matches!(f_z, Ty::Meta(_)) || matches!(g_z, Ty::Meta(_)) {
                        self.uni.commit(outer);
                        return Ok(Ambiguous);
                    }
                    match (&f_z, &g_z) {
                        (Ty::Adt(id1, a1), Ty::Adt(id2, a2))
                            if id1.as_str() == "IxOptic" && id2.as_str() == "IxOptic" =>
                        {
                            if let (Some(k1), Some(k2)) = (a1.first(), a2.first()) {
                                let k1z = self.uni.zonk(k1);
                                let k2z = self.uni.zonk(k2);
                                if !self.uni.free_metas(&k1z).is_empty()
                                    || !self.uni.free_metas(&k2z).is_empty()
                                {
                                    self.uni.commit(outer);
                                    return Ok(Ambiguous);
                                }
                                if let (Some(n1), Some(n2)) = (
                                    Checker::optic_kind_name(&k1z),
                                    Checker::optic_kind_name(&k2z),
                                ) {
                                    if Checker::optic_join_kind(n1, n2).is_some() {
                                        if let (Some(a1_in), Some(b1_out), Some(s2_in), Some(t2_out)) =
                                            (a1.get(4), a1.get(5), a2.get(2), a2.get(3))
                                        {
                                            if self.uni.unify(a1_in, s2_in).is_err()
                                                || self.uni.unify(b1_out, t2_out).is_err()
                                            {
                                                self.uni.commit(outer);
                                                return Err(Error::at(
                                                    span,
                                                    format!(
                                                        "cannot compose incompatible optics `{}` and `{}`",
                                                        self.uni.zonk(f_arg),
                                                        self.uni.zonk(g_arg),
                                                    ),
                                                ));
                                            }
                                        }
                                        self.uni.commit(outer);
                                        return Ok(Solved(DictExpr::Marker));
                                    }
                                    self.uni.commit(outer);
                                    return Err(Error::at(
                                        span,
                                        format!(
                                            "cannot compose {} optic with {} optic",
                                            Checker::optic_display_kind(n1),
                                            Checker::optic_display_kind(n2),
                                        ),
                                    ));
                                }
                            }
                        }
                        (Ty::Adt(id1, a1), Ty::Fun(ga, fm, fe, _)) if id1.as_str() == "IxOptic" => {
                            if let (Some(k1), Some(s), Some(t), Some(a), Some(b)) =
                                (a1.first(), a1.get(2), a1.get(3), a1.get(4), a1.get(5))
                            {
                                if let Err(msg) = self.uni.unify_rows(fe, &EffRow::pure()) {
                                    self.uni.rollback_to(outer);
                                    return Err(Error::at(span, msg));
                                }
                                if let Err(msg) = crate::types::unify_mults(*fm, Mult::Many) {
                                    self.uni.rollback_to(outer);
                                    return Err(Error::at(span, msg));
                                }
                                if self.uni.unify(s, t).is_err()
                                    || self.uni.unify(a, b).is_err()
                                    || self.uni.unify(a, ga).is_err()
                                {
                                    self.uni.rollback_to(outer);
                                    return Err(Error::at(
                                        span,
                                        crate::diagnostic!(
                                            "cannot compose incompatible optics `{}` and `{}`",
                                            self.uni.zonk(f_arg),
                                            self.uni.zonk(g_arg),
                                        ),
                                    ));
                                }
                                let k1z = self.uni.zonk(k1);
                                if !self.uni.free_metas(&k1z).is_empty() {
                                    self.uni.commit(outer);
                                    return Ok(Ambiguous);
                                }
                                if let Some(n1) = Checker::optic_kind_name(&k1z) {
                                    if Checker::optic_join_kind(n1, "K_Getter").is_none() {
                                        self.uni.commit(outer);
                                        return Err(Error::at(
                                            span,
                                            format!(
                                                "cannot compose {} optic with plain function (Getter)",
                                                Checker::optic_display_kind(n1),
                                            ),
                                        ));
                                    }
                                }
                                self.uni.commit(outer);
                                return Ok(Solved(DictExpr::Marker));
                            }
                        }
                        (Ty::Fun(_, m1, e1, res1), Ty::Fun(arg2, m2, e2, _)) => {
                            if let Err(msg) = self.uni.unify_rows(e1, e2) {
                                self.uni.rollback_to(outer);
                                return Err(Error::at(span, msg));
                            }
                            if let Err(msg) = crate::types::unify_mults(*m1, Mult::Many) {
                                self.uni.rollback_to(outer);
                                return Err(Error::at(span, msg));
                            }
                            if let Err(msg) = crate::types::unify_mults(*m2, Mult::Many) {
                                self.uni.rollback_to(outer);
                                return Err(Error::at(span, msg));
                            }
                            if self.uni.unify(res1, arg2).is_ok() {
                                self.uni.commit(outer);
                                return Ok(Solved(DictExpr::Marker));
                            }
                        }
                        _ => {}
                    }
                }
            }
            self.uni.commit(outer);
            return Err(Error::at(
                span,
                crate::diagnostic!(
                    "no instance for {}{}",
                    wanted_z,
                    self.uni.with_ref(|u| undetermined_hint(u, &wanted_z))
                ),
            ));
        }
        // Most-specific lattice resolution (refinement types design,
        // "instance heads at refinements"): among the candidates whose
        // heads the want matches, the strongest head condition wins (the
        // implication lattice); a predicate-parameterized head (the
        // generic transfer) loses a tie to a stated head. Incomparable
        // strongest candidates have no winner: the coherence error.
        let stronger = |a: &Option<PTerm>, b: &Option<PTerm>| {
            Checker::cond_implies(a, b) && !Checker::cond_implies(b, a)
        };
        let maximal: Vec<usize> = (0..matches.len())
            .filter(|&c| {
                !(0..matches.len()).any(|o| o != c && stronger(&matches[o].cond, &matches[c].cond))
            })
            .collect();
        // The maximal candidates group into strength-equivalence classes
        // (mutually implying head conditions); classes are pairwise
        // incomparable.
        let mut classes: Vec<Vec<usize>> = Vec::new();
        for &c in &maximal {
            match classes
                .iter_mut()
                .find(|cl| Checker::cond_implies(&matches[c].cond, &matches[cl[0]].cond))
            {
                Some(cl) => cl.push(c),
                None => classes.push(vec![c]),
            }
        }
        let ground = self.uni.free_metas(&wanted_app).is_empty();
        let ambiguous = if classes.len() > 1 {
            if !ground {
                // A plain instance is the weakest head: it joins a plain
                // class or loses, so the outcome stays ambiguous.
                if let Some(search) = star_search.as_mut() { search.only_conditional = true; }
                self.uni.commit(outer);
                return Ok(Ambiguous);
            }
            // Incomparable strongest heads at a common refinement: no
            // winner (the coherence rule, D119 extended).
            let a = &self.checker.resolution_instances()[matches[classes[0][0]].idx];
            let b = &self.checker.resolution_instances()[matches[classes[1][0]].idx];
            let refinement = wanted_z
                .args
                .iter()
                .find_map(|t| self.checker.refine_view(t))
                .map(|v| v.pred);
            let point: &dyn crate::spelling::Spell = match &refinement {
                Some(pred) => pred,
                None => &wanted_z,
            };
            self.uni.commit(outer);
            return Err(Error::at(
                span,
                crate::diagnostic!(
                    "coherence: instances `{}` (head {}) and `{}` (head {}) are incomparable constrained instances, and both match this refinement ({}) (the coherence rule: a use at a common refinement needs one most-specific instance; state one head with a predicate implying the other)",
                    a.name, a.target, b.name, b.target, point
                ),
            ));
        } else {
            // One strongest class: a stated head beats the generic
            // transfer (most-specific, like typeclass instance selection);
            // unresolved ties defer to the fixpoint like any
            // underdetermined want.
            let class = &classes[0];
            let stated: Vec<usize> = class
                .iter()
                .copied()
                .filter(|&c| !matches[c].generic_head)
                .collect();
            match stated.as_slice() {
                [only] => Some(*only),
                [] if class.len() == 1 => Some(class[0]),
                _ => None,
            }
        };
        let pick = match ambiguous {
            Some(p) => p,
            None => {
                // Several stated candidates tie; another plain one ties too.
                if !ground && classes[0].iter().filter(|&&c| !matches[c].generic_head).count() >= 2 {
                    if let Some(search) = star_search.as_mut() { search.only_conditional = true; }
                }
                self.uni.commit(outer);
                return Ok(Ambiguous);
            }
        };
        let cand = &matches[pick];
        let (idx, sub) = (cand.idx, cand.sub.clone());
        // A unique match that leaves an instance parameter bound
        // only to an undetermined literal defers to literal
        // defaulting (decision D7): `[1]` with no other constraint
        // is a `List Int`, not an unsolved literal type.
        let lits = self.literal_metas();
        let undetermined = sub
            .values()
            .any(|t| matches!(t, Ty::Meta(m) if lits.contains(&EitherMeta::Type(*m))));
        if undetermined {
            self.uni.commit(outer);
            return Ok(Ambiguous);
        }
        let (ctx, base_id, base) = {
            let inst = &self.checker.resolution_instances()[idx];
            (inst.ctx.clone(), inst.base_id.clone(), inst.base)
        };
        // Replay the winner: drop every allocation and binding since
        // `outer`, allocate as many instance parameters as existed when
        // the winner's trial ran (its own last, in the same order, so they
        // get the same ids), and redo its deterministic match.
        self.uni.rollback_to(outer);
        // The winner's context is solved under this snapshot: a context
        // want the binding's other obligations have not determined yet
        // (`Eq a` for `Eq (List a)` while a field access still decides
        // `a`) undoes the selection and leaves the want to the fixpoint.
        let selection = self.uni.snapshot();
        let (types_before, props_before, idxs_before, rows_before) = cand.fresh_before;
        for _ in 0..types_before {
            self.uni.fresh();
        }
        for _ in 0..props_before {
            self.uni.fresh_prop();
        }
        for _ in 0..idxs_before {
            self.uni.fresh_idx();
        }
        for _ in 0..rows_before {
            self.uni.fresh_row();
        }
        {
            let inst = &self.checker.resolution_instances()[idx];
            let prop_params = Checker::prop_param_names(&inst.params, &inst.target);
            for p in &inst.params {
                let meta = if prop_params.contains(p) { self.uni.fresh_prop() } else { self.uni.fresh() };
                debug_assert!(meta == cand.fresh[p], "replayed instance parameter ids match the trial's");
            }
            for (p, _) in &inst.val_params {
                let meta = self.uni.fresh_idx();
                debug_assert!(meta == cand.fresh[p], "replayed instance val parameter ids match the trial's");
            }
            for p in &inst.prop_params {
                let meta = self.uni.fresh_prop();
                debug_assert!(meta == cand.fresh[p], "replayed instance prop parameter ids match the trial's");
            }
            for r in &inst.row_params {
                let meta = self.uni.fresh_row().tail;
                debug_assert!(meta == cand.fresh_rows[r], "replayed instance row parameter ids match the trial's");
            }
            for r in &inst.region_params {
                self.uni.note_flex_region(cand.fresh_regs[r].as_str());
            }
            let target = Checker::subst_full_class(&inst.target, &cand.fresh, &cand.fresh_rows, &cand.fresh_regs);
            let target_app = Ty::Adt(class.clone().into(), target.args.clone());
            let matched = self.uni.unify(&target_app, &wanted_app).is_ok()
                || self.uni.with_mut(|u| self.checker.lattice_match(&target.args, &wanted_z.args, u));
            debug_assert!(matched, "replaying the winning candidate's match succeeds");
        }
        let mut sub_row_exprs: HashMap<String, EffRow> = HashMap::new();
        for (r, tail) in &cand.fresh_rows {
            let resolved = self.uni.with_ref(|u| {
                u.resolve_row(&EffRow {
                    labels: Vec::new(),
                    tail: tail.clone(),
                })
            });
            sub_row_exprs.insert(r.clone(), resolved);
        }
        let mut sub_regs: HashMap<String, String> = HashMap::new();
        for (r, fr) in &cand.fresh_regs {
            let resolved = self.uni.with_ref(|u| u.resolve_region(fr.as_str()).to_string());
            sub_regs.insert(r.clone(), resolved);
        }
        let mut subs = Vec::new();
        // The module's own instance dictionary closes over the
        // module's parameters (the definition's leading binders).
        if base {
            for (_, l, _) in &self.checker.cur_mod_params {
                subs.push(DictExpr::Binder(B::from(*l)));
            }
        }
        let mut obligs: Vec<PropOblig> = Vec::new();
        let mut container: Option<GlobalId> = None;
        let mut subdicts: Vec<(String, Vec<Ty>)> = Vec::new();
        for item in &ctx {
            let c = match item {
                InstCtx::Dict(_, c) => Checker::subst_class_namespaces_rows(
                    c,
                    &sub,
                    &cand.fresh_rows,
                    &sub_row_exprs,
                    &sub_regs,
                    &HashMap::new(),
                ),
                InstCtx::Oblig(o) => {
                    obligs.push(match o {
                        PropOblig::Pred(p) => {
                            PropOblig::Pred(Checker::subst_prop_full(p, &sub, &cand.fresh_rows, &sub_regs))
                        }
                        PropOblig::Preserves { method, pred } => PropOblig::Preserves {
                            method: method.clone(),
                            pred: Checker::subst_prop_full(pred, &sub, &cand.fresh_rows, &sub_regs),
                        },
                    });
                    continue;
                }
            };
            let outcome = match self.solve(&c, scope, depth + 1, span) {
                Ok(outcome) => outcome,
                Err(error) => {
                    self.uni.commit(selection);
                    return Err(error);
                }
            };
            match outcome {
                Solved(d) => {
                    // A sub-dictionary is applied inside the
                    // outer instance's methods, never at a call
                    // the caller sees: an instance whose methods
                    // carry obligations over their own arguments
                    // cannot serve one.
                    if let DictExpr::Instance(id, _, _) = &d {
                        if let Some(si) = self
                            .checker
                            .resolution_instances()
                            .iter()
                            .find(|i| i.base_id == *id && !i.method_obligs.is_empty())
                        {
                            let cz = self.uni.zonk_class(&c);
                            self.uni.commit(selection);
                            return Err(Error::at(
                                span,
                                Checker::method_oblig_refusal(si, &cz),
                            ));
                        }
                    }
                    // The generic transfer's rep-identity
                    // dictionary is the container's: the same-class
                    // sub-dictionary names its owner for the law
                    // rows.
                    if container.is_none() && c.class == class {
                        if let DictExpr::Instance(id, _, _) = &d {
                            container = Some(id.clone());
                        }
                    }
                    subdicts.push((c.class.clone(), c.args.clone()));
                    subs.push(d);
                }
                Ambiguous => {
                    self.uni.rollback_to(selection);
                    return Ok(Ambiguous);
                }
            }
        }
        self.uni.commit(selection);
        let inst_info = self.checker.resolution_instances()[idx].clone();
        self.transfers.push(DictionaryTransfer {
            instance: idx,
            obligs,
            container,
            wanted: wanted.clone(),
            subdicts,
            span,
        });
        // The dictionary's class vector ranges over the instance's
        // own parameters, as the match bound them.
        let tys: Vec<Ty> = inst_info
            .params
            .iter()
            .map(|p| sub.get(p).cloned().unwrap_or(Ty::Unit))
            .collect();
        Ok(Solved(DictExpr::Instance(base_id, subs, tys)))
    }
}
