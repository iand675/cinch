// Specialization of family-layout dependent code
// (design/family-layout-specialization.md): copies of a generic definition
// at the closed types of a use, and dictionaries of an instance whose
// methods read type-family-typed fields, specialized at the instance's
// types so each method reads its instantiation's layout.

/// The refusal for code whose family-layout dependence is on a
/// generalisation site's own type parameters (a rank-n argument).
fn family_layout_rank_n_refusal(id: &GlobalId, reason: &str) -> String {
    format!(
        "E-FAMILY-LAYOUT: `{}` {reason}, where the type parameters left open are those of a rank-n argument (a `forall` inside a type), which each call of the argument chooses anew, so no copy of its code can be specialized to one layout. Take the family's index as an ordinary type parameter of a function (one argument per instantiation, or a definition generic over the index), so each use fixes it",
        id.symbol()
    )
}

/// The refusal for an instance method whose family-layout dependence is
/// on the method's own type parameters, which the dictionary leaves open.
fn family_layout_method_refusal(method: &GlobalId, instance: &GlobalId, reason: &str) -> String {
    format!(
        "E-FAMILY-LAYOUT: method `{}` of instance `{}` {reason}, where the type parameters left open are the method's own (or a rank-n argument's), which each call through the dictionary chooses anew, so no copy of the method can be specialized to one layout. Make the family's index a type parameter of the instance, so building the dictionary at a concrete instantiation fixes it",
        method.symbol(), instance.symbol()
    )
}

impl Checker {
    /// Whether finishing `id` retains its checked body for a specialized
    /// dictionary to copy: an instance method that is itself family-layout
    /// dependent, or that reaches its own instance's dictionary (and so
    /// runs that instance's other methods, which a later method may make
    /// dependent).
    fn retains_family_method(&self, id: &GlobalId, body: &ECore, hoisted: &[HoistedFn]) -> bool {
        let Some(index) = self.self_instance else { return false };
        if !self.uni.has_type_families() {
            return false;
        }
        if self.family_layout_defs.contains_key(id) {
            return true;
        }
        let base = &self.instance_list[index].base_id;
        std::iter::once(body).chain(hoisted.iter().map(|h| &h.body)).any(|b| {
            let mut reaches = false;
            ecore_walk(b, &mut |seen| {
                if let ESeen::Node(ECore::InstDict(g, ..)) = seen {
                    reaches |= g == base;
                }
            });
            reaches
        })
    }

    /// Record, once an instance's methods are checked, whether its
    /// dictionary needs specializing: when one of its methods is
    /// family-layout dependent. A method that reaches the instance's own
    /// dictionary runs that method's generic code too, so it becomes
    /// dependent with it. An instance with no type parameters of its own
    /// has nothing a dictionary could fix, so a dependent method of it is
    /// refused here.
    fn note_family_layout_instance(&mut self, def: &InstanceDef) -> Result<()> {
        let dependent = def.methods.iter()
            .find_map(|m| self.family_layout_defs.get(m).map(|reason| (m.clone(), reason.clone())));
        let Some((method, reason)) = dependent else {
            for m in &def.methods {
                self.family_method_defs.remove(m);
            }
            return Ok(());
        };
        if def.tparams == 0 {
            return Err(Error::plain(family_layout_method_refusal(&method, &def.id, &reason)));
        }
        for m in &def.methods {
            if self.family_layout_defs.contains_key(m) {
                continue;
            }
            let Some(body) = self.family_method_defs.get(m) else { continue };
            let why = format!("reaches its own instance's dictionary, whose method `{}` {reason}", method.symbol());
            for h in &body.hoisted {
                self.family_layout_defs.insert(h.id.clone(), why.clone());
            }
            self.family_layout_defs.insert(m.clone(), why);
        }
        self.family_layout_instances.insert(def.id.clone(), format!("method `{}` {reason}", method.symbol()));
        Ok(())
    }

    /// Rewrite a dictionary of a family-layout dependent instance, built
    /// at closed types, to the instance's copy specialized at them: each
    /// dependent method's body with the instance's type parameters
    /// substituted, so its projections and constructions use that
    /// instantiation's layout. The dictionary is then a value like any
    /// other: a class-polymorphic function it is passed to, or a record
    /// that holds it, runs the specialized methods. A dictionary at types
    /// that mention the user's own parameters made the user dependent
    /// (`family_layout_dependence`), and the user's copies build it at
    /// closed types in turn.
    fn specialize_family_instance(&mut self, inst: &mut GlobalId, tys: &[Ty]) -> Result<()> {
        if !self.family_layout_instances.contains_key(inst) {
            return Ok(());
        }
        let zonked: Vec<Ty> = tys.iter().map(|t| self.uni.zonk(t)).collect();
        if !zonked.iter().all(ty_is_closed) {
            return Ok(());
        }
        let Some(def) = self.instance_defs.iter().find(|d| d.id == *inst).cloned() else {
            return Ok(());
        };
        if def.tparams != zonked.len() {
            return Ok(());
        }
        let key: String = zonked.iter().map(|t| format!("{t};")).collect();
        let tag = crate::types::effect_label_hash(&key, None) as u64;
        let suffix = format!("$fl_{tag:x}");
        let spec = GlobalId::from_interned(format!("{}{suffix}", inst.symbol()).into());
        self.record_body_dependency(&inst.symbol(), None);
        if self.family_instances_emitted.insert(spec.clone()) {
            let mut methods = Vec::with_capacity(def.methods.len());
            for m in &def.methods {
                let body = match self.family_method_defs.get(m) {
                    Some(body) if self.family_layout_defs.contains_key(m) => Arc::clone(body),
                    _ => {
                        methods.push(m.clone());
                        continue;
                    }
                };
                // The method's vector is the instance's parameters, then
                // its own, which stay generic.
                let map: HashMap<String, Ty> = body.tparams.iter().take(def.tparams).cloned()
                    .zip(zonked.iter().cloned())
                    .collect();
                let spec_method = GlobalId::from_interned(format!("{}{suffix}", m.symbol()).into());
                if let Some(reason) = self.emit_specialized_copy(m, &spec_method, &body, &map, &suffix)? {
                    let at: Vec<String> = zonked.iter().map(|t| t.to_string()).collect();
                    let reason = format!("{reason} (at the instance's types `{}`)", at.join(", "));
                    return Err(Error::plain(family_layout_method_refusal(m, inst, &reason)));
                }
                methods.push(spec_method);
            }
            self.instance_defs.push(InstanceDef { id: spec.clone(), methods, ..def });
        }
        *inst = spec;
        Ok(())
    }

    /// A module's instances are checked after its top-level definitions,
    /// so a definition building the dictionary of one of them would not
    /// know yet whether that dictionary needs specializing (or makes the
    /// definition dependent). An instance of the module being checked
    /// whose head reaches a data type with type-family-typed fields (the
    /// instances that can read such a field at the instance's own
    /// parameters) is checked before the definition that builds its
    /// dictionary instead. Any other instance that turns out dependent is
    /// refused where such a definition used it.
    fn check_family_instances_early(&mut self, bodies: &[&ECore]) -> Result<()> {
        if self.compile_time || !self.uni.has_type_families()
            || self.instance_defs_pending.get(&self.current_module).is_none_or(Vec::is_empty)
        {
            return Ok(());
        }
        let mut built: Vec<GlobalId> = Vec::new();
        for body in bodies {
            ecore_walk(body, &mut |seen| {
                if let ESeen::Node(ECore::InstDict(g, ..)) = seen {
                    if !built.contains(g) {
                        built.push(g.clone());
                    }
                }
            });
        }
        for inst in built {
            let Some(info) = self.instance_header(&inst) else { continue };
            if info.module != self.current_module || info.params.is_empty() {
                continue;
            }
            let (module, name) = (info.module.clone(), info.name.clone());
            if self.represent_instances.contains_key(&format!("{module}.{name}")) {
                continue;
            }
            let mut seen = HashSet::new();
            if !info.target.args.iter().any(|t| self.reaches_family_fields(t, &mut seen)) {
                continue;
            }
            self.check_pending_instance(&module, &name)?;
        }
        Ok(())
    }

    /// Check an instance of the module being checked now, if it is still
    /// pending, for a definition that needs its methods.
    fn check_pending_instance(&mut self, module: &str, name: &str) -> Result<()> {
        let Some(decl) = self.instance_defs_pending.get(module)
            .and_then(|pending| pending.iter().find(|i| inst_decl_name(i) == name))
            .cloned()
        else {
            return Ok(());
        };
        self.discard_pending_instance(module, name);
        let saved_self = self.self_instance.take();
        let saved_method_tparams = self.method_tparams.take();
        let saved_tparams = self.cur_tparams.clone();
        let result = self.check_instance(module, &decl);
        self.self_instance = saved_self;
        self.method_tparams = saved_method_tparams;
        self.cur_tparams = saved_tparams;
        result
    }

    /// Whether `t` mentions a type family application, or a data type
    /// some constructor of which has a field whose type does (through
    /// other data types' fields too). `seen` holds the data types already
    /// visited.
    #[crate::grows_stack]
    fn reaches_family_fields(&self, t: &Ty, seen: &mut HashSet<String>) -> bool {
        if let Ty::Adt(n, _) = t {
            if self.uni.is_type_family(n) {
                return true;
            }
            if seen.insert(n.to_string()) {
                if let Some(kind) = self.known_type(n.as_str()) {
                    for (ctor, _) in &kind.ctors {
                        let Ok(info) = self.ctor_of_type(kind, ctor) else { continue };
                        let ValueKind::Ctor { field_tys, .. } = &info.kind else { continue };
                        if field_tys.iter().any(|f| self.reaches_family_fields(&self.uni.zonk(f), seen)) {
                            return true;
                        }
                    }
                }
            }
        }
        let mut reaches = false;
        t.visit_shallow(&mut |s| reaches = reaches || self.reaches_family_fields(s, seen));
        reaches
    }

    /// Emit `spec_id`, a copy of `g` (whose checked body is `def`) with
    /// its type parameters substituted by `map`, its hoisted units (and
    /// their generalisation sites' anonymous instances) renamed by
    /// `suffix`. For a family-layout dependent `g`, the copy is checked
    /// once more against the type parameters `map` leaves open, with its
    /// generalisation sites' own: the reason it still needs a layout they
    /// leave unreduced is returned, and nothing is emitted.
    fn emit_specialized_copy(
        &mut self,
        g: &GlobalId,
        spec_id: &GlobalId,
        def: &EvPolyDef,
        map: &HashMap<String, Ty>,
        suffix: &str,
    ) -> Result<Option<String>> {
        let mut rename_units: HashMap<GlobalId, GlobalId> = HashMap::new();
        rename_units.insert(g.clone(), spec_id.clone());
        for h in &def.hoisted {
            let renamed = GlobalId::from_interned(format!("{}{suffix}", h.id.symbol()).into());
            if h.poly.is_some() {
                rename_units.insert(crate::check::poly_instance_id(&h.id), crate::check::poly_instance_id(&renamed));
            }
            rename_units.insert(h.id.clone(), renamed);
        }
        let mut spec_body = subst_ev_ecore(&def.body, map, &rename_units);
        let mut spec_hoisted: Vec<HoistedFn> = def
            .hoisted
            .iter()
            .map(|h| HoistedFn {
                id: rename_units.get(&h.id).cloned().unwrap_or_else(|| h.id.clone()),
                params: h.params.clone(),
                capture_prefix: h.capture_prefix,
                closure_original: h.closure_original,
                body: subst_ev_ecore(&h.body, map, &rename_units),
                extra: h.extra.clone(),
                poly: h.poly,
                result: h.result.as_ref().map(|t| Checker::subst_ty(t, map)),
            })
            .collect();
        self.specialize_ev_poly_ecore(&mut spec_body)?;
        for h in &mut spec_hoisted {
            self.specialize_ev_poly_ecore(&mut h.body)?;
        }
        let saved_local_tys = std::mem::replace(
            &mut self.local_tys,
            def.local_tys
                .iter()
                .map(|(k, v)| (*k, Checker::subst_ty(&self.uni.zonk(v), map)))
                .collect(),
        );
        if self.family_layout_defs.contains_key(g) {
            let mut open: Vec<String> = def.tparams.iter().filter(|p| !map.contains_key(*p)).cloned().collect();
            open.extend(spec_hoisted.iter().flat_map(|h| h.extra.iter().cloned()));
            let bodies: Vec<&ECore> = std::iter::once(&spec_body).chain(spec_hoisted.iter().map(|h| &h.body)).collect();
            let locals: Vec<LocalId> = self.local_tys.keys().copied().collect();
            if let Some(reason) = self.family_layout_dependence(&bodies, &locals, &open, &self.family_layout_defs) {
                self.local_tys = saved_local_tys;
                return Ok(Some(reason));
            }
        }
        // The binders recorded by class alone (dictionaries, evidence) were
        // reclaimed with the generic definition; the copy lowers them too.
        let mut restored_classes: Vec<LocalId> = Vec::new();
        for (local, class) in &def.local_cls {
            if !self.local_cls.contains_key(local) {
                self.local_cls.insert(*local, *class);
                restored_classes.push(*local);
            }
        }
        // Retain identities at this actual semantic substitution,
        // not by inheriting the generic units' lowered ABI maps.
        if let Some(source) = self.source_captures.get(g) {
            let mut captures = Vec::with_capacity(spec_hoisted.len() + 1);
            captures.push((spec_id.clone(), source.instantiated(g, &def.param_ids, None)));
            captures.extend(spec_hoisted.iter().map(|unit|
                (unit.id.clone(), source.instantiated(g, &unit.params, Some(unit.capture_prefix))
                    .with_closure_type(unit.closure_original))));
            self.source_captures.extend(captures);
        }
        let own: HashSet<GlobalId> = spec_hoisted.iter().map(|h| h.id.clone()).collect();
        let (spec_cfn, spec_unit_cfns) = {
            let ctor_lookup = |gid_str: &str| self.lookup_cancel_ctor_repr(gid_str);
            let zonk_ty = |t: &Ty| self.uni.zonk(t);
            let main_cfn = crate::cancellable::lower_ecore_fn(
                &def.param_ids,
                false,
                &spec_body,
                &self.supplied_dicts,
                &ctor_lookup,
                &zonk_ty,
            );
            let mut unit_cfns = Vec::with_capacity(spec_hoisted.len());
            for h in &spec_hoisted {
                let suspended = h.poly.is_none() && h.params.len() == h.capture_prefix;
                let u_cfn = crate::cancellable::lower_ecore_fn(
                    &h.params,
                    suspended,
                    &h.body,
                    &self.supplied_dicts,
                    &ctor_lookup,
                    &zonk_ty,
                );
                unit_cfns.push((h.id.to_string(), u_cfn));
            }
            (main_cfn, unit_cfns)
        };
        let mut done = Vec::with_capacity(spec_hoisted.len() + 1);
        let mut polys = Vec::new();
        let mut spec_suspended = Vec::new();
        let mut spec_poly_map = Vec::new();
        {
            let mut cx = LowerCx::new(self, &def.tparams, &own);
            done.push(finalize_fn(
                spec_id.clone(),
                def.param_ids.clone(),
                spec_body,
                None,
                None,
                def.hints,
                def.meta.clone(),
                &mut cx,
            )?);
            for h in spec_hoisted {
                let unit_tparams: Vec<String> = def.tparams.iter().chain(&h.extra).cloned().collect();
                if h.poly.is_none() && h.params.len() == h.capture_prefix {
                    spec_suspended.push(h.id.to_string());
                }
                if let Some((k, captures)) = h.poly {
                    let poly_id = crate::check::poly_instance_id(&h.id);
                    spec_poly_map.push((poly_id.to_string(), h.id.to_string()));
                    polys.push(InstanceDef {
                        id: poly_id,
                        method_count: 1,
                        subdict_count: captures,
                        methods: vec![h.id.clone()],
                        class: crate::check::poly_family_of(k),
                        tparams: unit_tparams.len() - k,
                        own: vec![k],
                        own_formers: Vec::new(),
                    });
                }
                let result = h.result.as_ref().map(|ty| {
                    crate::repr::repr_of(&self.uni.zonk(ty), &unit_tparams, self, &mut |_| {})
                });
                let mut unit = if h.extra.is_empty() {
                    finalize_fn(h.id, h.params, h.body, None, None, crate::core::FnHints::default(), crate::core::FnMeta::default(), &mut cx)?
                } else {
                    let mut unit_cx = LowerCx::new(self, &unit_tparams, &own);
                    let f = finalize_fn(h.id, h.params, h.body, None, None, crate::core::FnHints::default(), crate::core::FnMeta::default(), &mut unit_cx)?;
                    done.extend(unit_cx.extra_fns.borrow_mut().drain(..));
                    f
                };
                if result.is_some() {
                    unit.repr.result = result;
                }
                done.push(unit);
            }
            done.extend(cx.extra_fns.borrow_mut().drain(..));
        }
        let parent_span = self
            .cancel_spans
            .get(g.as_str())
            .copied()
            .unwrap_or_else(|| ast::Span::new(0, 0));
        self.cancel_fns.insert(spec_id.to_string(), spec_cfn);
        self.cancel_spans.insert(spec_id.to_string(), parent_span);
        self.cancel_owned_fns.insert(spec_id.to_string());
        for (uid, u_cfn) in spec_unit_cfns {
            self.cancel_fns.insert(uid.clone(), u_cfn);
            self.cancel_spans.insert(uid.clone(), parent_span);
            self.cancel_owned_fns.insert(uid);
        }
        // Move the one canonical substituted checker environment;
        // all units finalized against it share that same authority.
        let instantiated_locals = std::mem::replace(&mut self.local_tys, saved_local_tys);
        for local in restored_classes {
            self.local_cls.remove(&local);
        }
        if self.source_captures.contains_key(spec_id) {
            let locals = std::sync::Arc::new(instantiated_locals);
            for unit in &done {
                if let Some(capture) = self.source_captures.get(&unit.id) {
                    capture.bind_instantiated_locals(std::sync::Arc::clone(&locals))
                        .map_err(Error::plain)?;
                }
            }
        }
        for unit in &done {
            self.specialization_owners.insert(unit.id, self.current_module.clone());
        }
        self.cancel_suspended_fns.extend(spec_suspended);
        self.cancel_poly_instances.extend(spec_poly_map);
        self.fns.extend(done);
        self.instance_defs.extend(polys);
        Ok(None)
    }
}
