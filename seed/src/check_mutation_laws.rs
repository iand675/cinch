// Complete finite-carrier discharge is deliberately separate from sampled law
// observations. Only this pass can create mutation equivalence capabilities.
const MUTATION_CARRIER_BUDGET: usize = 4096;

impl Checker {
    fn with_law_scope<T>(&mut self, module: &str, action: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let saved = (std::mem::take(&mut self.current_module), std::mem::take(&mut self.prelude_module),
            std::mem::take(&mut self.visible), std::mem::take(&mut self.scope_views));
        self.set_scope(module);
        let result = action(self);
        (self.current_module, self.prelude_module, self.visible, self.scope_views) = saved;
        result
    }
    fn prepare_mutation_laws(&mut self) -> Result<()> {
        if self.mutation_laws_ready { return Ok(()); }
        // Reconstruct obligations from checked class/instance registries only
        // when mutation generation asks for capabilities. Ordinary checking
        // keeps its existing sampled-law work and retains no extra site data.
        let mut obligations = Vec::new();
        for definition in &self.instance_defs {
            if definition.subdict_count != 0 { continue; }
            let Some(instance) = self.instance_list.iter().find(|instance| instance.base_id == definition.id) else { continue };
            if !matches!(instance.target.class.as_str(), "Algebra.Semigroup.Semigroup" | "Algebra.Commutative.Commutative" | "Algebra.Commutative.Idempotent") { continue; }
            let Some((module, class)) = instance.target.class.rsplit_once('.') else { continue };
            let Some(signature) = self.qualified_sigs.get(&(module.into(), class.into())) else { continue };
            for (law, scheme) in &signature.laws {
                obligations.push(LawObligation {
                    instance: instance.name.clone(), module: instance.module.clone(),
                    class: instance.target.class.clone(), law: law.clone(), scheme: scheme.clone(),
                    class_params: signature.params.clone(), class_args: instance.target.args.clone(),
                    method_units: definition.methods.clone(),
                    subdicts: InstCtx::dicts(&instance.ctx).into_iter().map(|(_, class)| (class.class.clone(), class.args.clone())).collect(),
                    span: ast::Span::new(1, 1),
                });
            }
        }
        for obligation in &obligations {
            self.with_law_scope(&obligation.module, |checker| checker.check_mutation_law(obligation))?;
        }
        self.mutation_laws_ready = true;
        Ok(())
    }
    fn mutation_finite_values(&mut self, cx: &mut StageCx, ty: &Ty, active: &mut Vec<Ty>) -> Result<Option<Vec<Value>>> {
        let ty = self.uni.zonk(ty);
        if active.contains(&ty) { return Ok(None); }
        match &ty {
            Ty::Bool => return Ok(Some(vec![Value::Bool(false), Value::Bool(true)])),
            Ty::Unit => return Ok(Some(vec![Value::Unit])),
            Ty::Prim(Scalar::U8) => return Ok(Some((0..=255).map(Value::Word).collect())),
            Ty::Prim(Scalar::I8) => return Ok(Some((-128..=127).map(Value::Word).collect())),
            _ => {}
        }
        let (constructors, types) = match &ty {
            Ty::Tuple(fields) => {
                let ctor = self.tuple_ctor(fields.len(), ast::Span::new(0, 0))?;
                (vec![(ctor, fields.clone())], Vec::new())
            }
            Ty::Adt(name, args) => {
                let Some(kind) = self.known_type(name).cloned() else { return Ok(None) };
                if kind.opaque || kind.refine.is_some() || !kind.data_family || kind.ctors.is_empty()
                    || self.open_data_families.contains(&kind.identity) || kind.arity != args.len() { return Ok(None); }
                let mut constructors = Vec::new();
                for (name, _) in &kind.ctors {
                    let Some(value) = self.qualified.get(&(kind.module.clone(), name.clone())) else { return Ok(None) };
                    let ValueKind::Ctor { field_tys, field_erased, ty_params, local_idx, .. } = &value.kind else { return Ok(None) };
                    // Existential indices and erased proof fields require a
                    // separate inhabitance proof, not guessed sample values.
                    if !local_idx.is_empty() || field_erased.iter().any(|erased| *erased) || ty_params.len() != args.len() { return Ok(None); }
                    let map: HashMap<_, _> = ty_params.iter().cloned().zip(args.iter().cloned()).collect();
                    constructors.push((fn_id(&kind.module, name), field_tys.iter().map(|field| Self::subst_ty(field, &map)).collect()));
                }
                (constructors, args.clone())
            }
            _ => return Ok(None),
        };
        active.push(ty);
        let mut values = Vec::new();
        for (constructor, fields) in constructors {
            let mut products = vec![Vec::new()];
            for field in fields {
                let Some(field_values) = self.mutation_finite_values(cx, &field, active)? else { active.pop(); return Ok(None) };
                if products.len().checked_mul(field_values.len()).is_none_or(|size| size > MUTATION_CARRIER_BUDGET) { active.pop(); return Ok(None); }
                let mut next = Vec::new();
                for prefix in products { for value in &field_values { let mut row = prefix.clone(); row.push(value.clone()); next.push(row); } }
                products = next;
            }
            if values.len() + products.len() > MUTATION_CARRIER_BUDGET { active.pop(); return Ok(None); }
            // Run the actual constructor through the ordinary evaluator,
            // including transparent, packed and niche representations.
            for arguments in products {
                let expression = ECore::App(Box::new(ECore::Ctor(constructor.clone(), types.clone())), arguments.iter().enumerate().map(|(i, _)| ECore::Var(LocalId(i))).collect());
                let own = HashSet::new();
                let expression = lower(&expression, &LowerCx::compile_time(self, &[], &own));
                let mut frame = arguments;
                values.push(self.eval_core(cx, &expression, &mut frame)?);
            }
        }
        active.pop();
        Ok(Some(values))
    }

    fn mutation_law_context(&mut self, cx: &mut StageCx, ob: &LawObligation, map: &HashMap<String, Ty>) -> Result<Option<(LawFrame, HashMap<String, (GlobalId, Vec<Value>)>)>> {
        let mut methods = HashMap::new();
        let Some(dictionary) = self.law_collect_methods(ob, 0, &mut methods, &mut Vec::new())? else { return Ok(None) };
        let mut frame = LawFrame::default();
        for (name, class) in &ob.scheme.ctx {
            let value = if name == "#class" { dictionary.clone() } else {
                let class = Self::subst_class(class, map);
                let selected = match self.solve(&class, &[], 0, ob.span)? { Solved(selected) => selected, Ambiguous => return Ok(None) };
                let own = HashSet::new();
                let expression = lower(&dict_expr_ecore(&selected), &LowerCx::compile_time(self, &[], &own));
                self.eval_core(cx, &expression, &mut Vec::new())?
            };
            frame.dictionaries.insert(dictionary_parameter(name), value);
        }
        Ok(Some((frame, methods)))
    }

    fn check_mutation_law(&mut self, ob: &LawObligation) -> Result<()> {
        let identity = format!("{}.{}", ob.class, ob.law);
        let arity = match identity.as_str() {
            "Algebra.Commutative.Commutative.comm" => 2,
            "Algebra.Semigroup.Semigroup.assoc" => 3,
            "Algebra.Commutative.Idempotent.idempotent" => 1,
            _ => return Ok(()),
        };
        if self.module_params.get(&ob.module).is_some_and(|parameters| !parameters.is_empty()) { return Ok(()); }
        let map: HashMap<_, _> = ob.class_params.iter().cloned().zip(ob.class_args.iter().cloned()).collect();
        let Some(carrier) = ob.class_args.first().map(|ty| self.uni.zonk(ty)) else { return Ok(()) };
        let mut law = Self::subst_ty(&ob.scheme.ty, &map);
        let mut binders = Vec::new();
        while let Ty::Pi { var, dom, cod, .. } = law { binders.push((var.to_string(), self.uni.zonk(&dom))); law = *cod; }
        let Ty::Prp(equation) = law else { return Ok(()) };
        let PTerm::Eq(lhs, rhs) = &*equation else { return Ok(()) };
        if binders.len() != arity || binders.iter().any(|(_, ty)| *ty != carrier) { return Ok(()); }
        let scx = self.fold_scx.clone().unwrap_or_default();
        let mut cx = StageCx::new(&scx);
        let Some(values) = self.mutation_finite_values(&mut cx, &carrier, &mut Vec::new())? else { return Ok(()) };
        let Some(product_size) = values.len().checked_pow(arity as u32) else { return Ok(()) };
        if product_size > MUTATION_CARRIER_BUDGET { return Ok(()); }
        let Some((initial, methods)) = self.mutation_law_context(&mut cx, ob, &map)? else { return Ok(()) };
        let dictionary = ob.scheme.ctx.iter().find_map(|(name, class)| {
            let selected = Self::subst_class(class, &map);
            (selected.class == "Algebra.Semigroup.Semigroup" && selected.args == vec![carrier.clone()])
                .then(|| initial.dictionaries.get(&dictionary_parameter(name))).flatten()
        });
        let Some(Value::Dict { methods: operations }) = dictionary else { return Ok(()) };
        let Some(operation) = operations.first().cloned() else { return Ok(()) };
        let Value::Clos { fn_id: operator, .. } = &operation else { return Ok(()) };
        let operator = operator.clone();
        // Both the declared equation and the exact transformation represented
        // by the capability must hold. A same-named, trivial law cannot grant
        // a stronger capability merely by occupying a canonical module name.
        for ordinal in 0..product_size {
            let mut cursor = ordinal;
            let mut arguments = Vec::with_capacity(arity);
            let mut frame = initial.clone();
            for (name, _) in &binders {
                let value = values[cursor % values.len()].clone(); cursor /= values.len();
                frame.insert(name.clone(), value.clone()); arguments.push(value);
            }
            let left = self.eval_law_idx(&mut cx, lhs, &frame, &methods)?;
            let right = self.eval_law_idx(&mut cx, rhs, &frame, &methods)?;
            if !matches!(law_value_eq(&left, &right), LawCmp::Equal) { return Ok(()); }
            let (left, right) = match arity {
                1 => (self.apply_value(&mut cx, operation.clone(), vec![arguments[0].clone(), arguments[0].clone()])?, arguments[0].clone()),
                2 => (self.apply_value(&mut cx, operation.clone(), arguments.clone())?, self.apply_value(&mut cx, operation.clone(), vec![arguments[1].clone(), arguments[0].clone()])?),
                _ => {
                    let ab = self.apply_value(&mut cx, operation.clone(), vec![arguments[0].clone(), arguments[1].clone()])?;
                    let bc = self.apply_value(&mut cx, operation.clone(), vec![arguments[1].clone(), arguments[2].clone()])?;
                    (self.apply_value(&mut cx, operation.clone(), vec![ab, arguments[2].clone()])?, self.apply_value(&mut cx, operation.clone(), vec![arguments[0].clone(), bc])?)
                }
            };
            if !matches!(law_value_eq(&left, &right), LawCmp::Equal) { return Ok(()); }
        }
        self.mutation_laws.push(MutationLaw { identity, carrier, operator });
        Ok(())
    }

    fn check_generated_law_samples(&mut self, ob: &LawObligation, binders: &[(String, Ty)], lhs: &ITerm, rhs: &ITerm, map: &HashMap<String, Ty>) -> Result<Option<String>> {
        self.with_law_scope(&ob.module, |checker| checker.generated_law_samples(ob, binders, lhs, rhs, map))
    }

    fn generated_law_samples(&mut self, ob: &LawObligation, binders: &[(String, Ty)], lhs: &ITerm, rhs: &ITerm, map: &HashMap<String, Ty>) -> Result<Option<String>> {
        let scx = self.fold_scx.clone().unwrap_or_default();
        let mut cx = StageCx::new(&scx);
        let mut generators = Vec::new();
        for (_, carrier) in binders {
            let wanted = ClassApp { class: "Effect.Test.Property.Sample".into(), args: vec![carrier.clone()] };
            let selected = match self.solve(&wanted, &[], 0, ob.span) { Ok(Solved(selected)) => selected, _ => return Ok(None) };
            let dictionary = dict_expr_ecore(&selected);
            let own = HashSet::new();
            let dictionary = lower(&dictionary, &LowerCx::compile_time(self, &[], &own));
            let Value::Dict { methods } = self.eval_core(&mut cx, &dictionary, &mut Vec::new())? else { return Err(Error::at(ob.span, "Sample did not produce its checked dictionary")) };
            let sample = methods.first().cloned().ok_or_else(|| Error::at(ob.span, "Sample dictionary has no generator"))?;
            generators.push(self.deref_value(&mut cx, sample)?);
        }
        let Some((initial, _)) = self.mutation_law_context(&mut cx, ob, map)? else { return Ok(None) };
        let mut scope = IndexRuntimeScope::default();
        let mut evidence = HashMap::new();
        let mut parameters = Vec::new();
        let mut arguments = Vec::new();
        // Dictionary parameters become actual captured closure arguments.
        for (name, _) in &ob.scheme.ctx {
            let local = self.fresh_local();
            parameters.push(local);
            let key = dictionary_parameter(name);
            let value = initial.dictionaries.get(&key).cloned().ok_or_else(|| Error::at(ob.span, "law predicate lost its checked dictionary"))?;
            scope.dictionaries.insert(local);
            evidence.insert(key, ITerm::Evidence(IndexEvidence::Local(local.0)));
            arguments.push(value);
        }
        let product = self.fresh_local();
        parameters.push(product);
        let mut patterns = Vec::new();
        let mut tail = product;
        for (name, carrier) in binders {
            let value = self.fresh_local(); let rest = self.fresh_local();
            scope.values.insert(name.clone(), value); scope.locals.insert(value);
            self.local_tys.insert(value, carrier.clone());
            patterns.push((tail, value, rest)); tail = rest;
        }
        let carrier = if let ITerm::Var(name) = lhs { binders.iter().find(|(binder, _)| binder == name.as_str()).map(|(_, ty)| ty.clone()) } else { self.index_function_carrier(lhs, ob.span)? }
            .or_else(|| binders.first().map(|(_, ty)| ty.clone()));
        let Some(mut carrier) = carrier else { return Ok(None) };
        while let Ty::Fun(_, _, _, result) | Ty::Pi { cod: result, .. } = carrier { carrier = *result; }
        let Some(equality) = self.native_law_equality(&mut cx, &carrier, ob.span)? else { return Ok(None) };
        let left = self.reify_index_value(&lhs.subst_evidence(&evidence), &scope, &carrier, ob.span)?;
        let right = self.reify_index_value(&rhs.subst_evidence(&evidence), &scope, &carrier, ob.span)?;
        let mut body = app_spine(equality, vec![left, right]);
        for (scrutinee, value, rest) in patterns.into_iter().rev() {
            body = ECore::Case { scrut: Box::new(ECore::Var(scrutinee)), alts: vec![CAlt { pat: CPat::con(0, vec![value, rest]), weight: None, body: Box::new(body) }] };
        }
        let own = HashSet::new();
        let (body, numbering) = renumber_fn(&body, &parameters);
        let mut lower_cx = LowerCx::compile_time(self, &[], &own);
        lower_cx.orig = numbering.into_iter().map(|(old, new)| (new, old)).collect();
        let body = lower(&body, &lower_cx);
        let identity = GlobalId(format!("<law-predicate>.{}", self.lam_counter)); self.lam_counter += 1;
        let arity = arguments.len() + 1;
        cx.fns.insert(identity.0.clone(), FnDef { id: identity.clone(), params: (0..arity).map(|index| format!("p{index}")).collect(), body, prim: None, ctor: None, hints: Default::default(), meta: Default::default(), repr: Default::default() });
        let predicate = Value::Clos { fn_id: identity, env: Vec::new(), args: arguments, arity };
        let result = crate::property_laws::check_generated_law(&generators, predicate, |name, args|
            self.eval_fn(&mut cx, &GlobalId(name.into()), args).map_err(|error| error.to_string()))
            .map_err(|error| Error::at(ob.span, format!("native generated law check failed: {error}")))?;
        match result {
            Value::Adt { ctor, fields, .. } if ctor == "Data.Core.Ok" && fields.len() == 1 => Ok(Some(format!("checked (native Sample generator, {} trials; sampled, not universal)", law_value_render(&fields[0])))),
            Value::Adt { ctor, fields, .. } if ctor == "Data.Core.Err" && fields.len() == 1 => {
                let Value::Adt { ctor, fields, .. } = &fields[0] else { return Err(Error::at(ob.span, "native property check returned malformed failure")) };
                if ctor != "Effect.Test.Property.PropFailure" || fields.len() != 5 { return Err(Error::at(ob.span, "native property check returned malformed PropFailure")); }
                Err(Error::at(ob.span, format!("instance `{}.{}` breaks class law `{}.{}`: native generated counterexample: trial={}, witness={}, shrunk witness {}, shrink count {}, replay choices {}", ob.module, ob.instance, ob.class, ob.law, law_value_render(&fields[0]), law_value_render(&fields[1]), law_value_render(&fields[2]), law_value_render(&fields[3]), law_value_render(&fields[4]))))
            }
            _ => Err(Error::at(ob.span, "native property check returned a malformed Result")),
        }
    }
}
