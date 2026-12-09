// Computations discarded with a proof must terminate as well as being pure.
// Inspect checked bodies, retaining the ordinary structural recursion check;
// an arrow's effect row is not a certificate that an arbitrary body terminates.
impl Checker {
    fn check_erased_computations(&self, module: &str) -> Result<()> {
        for (span, expression) in self.erasure_checks.get(module).into_iter().flatten() {
            self.erased_computation(expression, &HashMap::new(), &mut Vec::new(), *span)?;
        }
        Ok(())
    }

    #[crate::grows_stack]
    fn erased_computation(
        &self, expression: &ECore, locals: &HashMap<LocalId, ECore>,
        visiting: &mut Vec<GlobalId>, span: ast::Span,
    ) -> Result<()> {
        self.erased_computation_in(expression, locals, visiting, span, &[], &mut Vec::new())
    }

    #[crate::grows_stack]
    fn erased_computation_in<'a>(
        &self, expression: &'a ECore, locals: &HashMap<LocalId, ECore>,
        visiting: &mut Vec<GlobalId>, span: ast::Span,
        joins: &[(crate::core::JoinId, &'a [(LocalId, Ty)], &'a ECore)],
        jumping: &mut Vec<crate::core::JoinId>,
    ) -> Result<()> {
        let unsupported = || Error::at(span,
            "an erased proof let must terminate: this computation has no checked termination argument");
        match expression {
            ECore::Int(_) | ECore::ConstBig { .. } | ECore::ConstBytes(_)
            | ECore::ConstString { .. } | ECore::ConstSym(_) | ECore::StrLit(_)
            | ECore::Lit(_) | ECore::IdxPending(_) | ECore::Bool(_)
            | ECore::Unit | ECore::Var(_) | ECore::Ctor(..) | ECore::BoxAlloc => Ok(()),
            ECore::Global(id, _) => self.erased_call(id, &[], locals, visiting, span),
            ECore::Prim(operation) if total_primitive(*operation).is_some() => Ok(()),
            ECore::Let(local, value, body) => {
                self.erased_computation_in(value, locals, visiting, span, joins, jumping)?;
                let mut nested = locals.clone();
                nested.insert(*local, *value.clone());
                self.erased_computation_in(body, &nested, visiting, span, joins, jumping)
            }
            ECore::Join { id, params, body, rest } => {
                let mut nested = joins.to_vec();
                nested.push((*id, params.as_slice(), body.as_ref()));
                self.erased_computation_in(rest, locals, visiting, span, &nested, jumping)
            }
            ECore::Jump { id, args } => {
                for arg in args {
                    self.erased_computation_in(arg, locals, visiting, span, joins, jumping)?;
                }
                let target = joins.iter().rposition(|(target, ..)| target == id).ok_or_else(unsupported)?;
                let (_, parameters, body) = joins[target];
                // A Core join may be recursive. Sharing a terminating
                // suffix is not a new termination argument for a cycle.
                if parameters.len() != args.len() || jumping.contains(id) { return Err(unsupported()); }
                let mut nested = locals.clone();
                for ((parameter, _), arg) in parameters.iter().zip(args) {
                    nested.insert(*parameter, arg.clone());
                }
                jumping.push(*id);
                let result = self.erased_computation_in(body, &nested, visiting, span, &joins[..=target], jumping);
                jumping.pop();
                result
            }
            ECore::If(condition, yes, no) => {
                self.erased_computation_in(condition, locals, visiting, span, joins, jumping)?;
                self.erased_computation_in(&yes.body, locals, visiting, span, joins, jumping)?;
                self.erased_computation_in(&no.body, locals, visiting, span, joins, jumping)
            }
            ECore::Case { scrut, alts } => {
                self.erased_computation_in(scrut, locals, visiting, span, joins, jumping)?;
                for alt in alts { self.erased_computation_in(&alt.body, locals, visiting, span, joins, jumping)?; }
                Ok(())
            }
            ECore::Lam { .. } => Ok(()),
            ECore::MkClos { env, .. } => {
                for value in env { self.erased_computation_in(value, locals, visiting, span, joins, jumping)?; }
                Ok(())
            }
            ECore::Proj(value, ..) | ECore::BoxInit(_, value, _)
            | ECore::LitFold { body: value, .. }
            | ECore::WithRepr { body: value, .. } => self.erased_computation_in(value, locals, visiting, span, joins, jumping),
            ECore::InstDict(_, contexts, _, _) => {
                for value in contexts { self.erased_computation_in(value, locals, visiting, span, joins, jumping)?; }
                Ok(())
            }
            ECore::App(function, arguments) => {
                let mut groups = vec![arguments.as_slice()];
                let mut function = &**function;
                while let ECore::App(head, arguments) = function {
                    groups.push(arguments);
                    function = head;
                }
                let arguments: Vec<_> = groups.into_iter().rev().flatten().collect();
                for argument in &arguments { self.erased_computation_in(argument, locals, visiting, span, joins, jumping)?; }
                let mut aliases = HashSet::new();
                while let ECore::Var(local) = function {
                    if !aliases.insert(*local) { return Err(unsupported()); }
                    function = locals.get(local).ok_or_else(unsupported)?;
                }
                match function {
                    ECore::Global(id, _) => self.erased_call(id, &arguments, locals, visiting, span),
                    ECore::MkClos { fn_id, env } => {
                        let mut applied: Vec<_> = env.iter().collect();
                        applied.extend(arguments);
                        self.erased_call(fn_id, &applied, locals, visiting, span)
                    }
                    ECore::Ctor(..) => Ok(()),
                    ECore::Prim(operation) if total_primitive(*operation).is_some() => Ok(()),
                    ECore::Prim(PrimOp::Force)
                        if arguments.len() == 1
                            && matches!(self.ecore_result_ty(arguments[0]), Some(Ty::Later { .. })) =>
                    {
                        Ok(())
                    }
                    ECore::Proj(base, _, ty, _)
                        if matches!(
                            self.ecore_applied_ty(ty, arguments.len(), true),
                            Some(Ty::Later { .. })
                        ) =>
                    {
                        self.erased_computation(base, locals, visiting, span)
                    }
                    ECore::DictProj(dict, slot, _, _) => {
                        let mut d = &**dict;
                        let mut d_aliases = HashSet::new();
                        while let ECore::Var(local) = d {
                            if !d_aliases.insert(*local) { return Err(unsupported()); }
                            d = locals.get(local).ok_or_else(unsupported)?;
                        }
                        if let ECore::InstDict(base_id, contexts, _, _) = d {
                            for ctx in contexts {
                                self.erased_computation(ctx, locals, visiting, span)?;
                            }
                            let Some(inst) = self.instance_defs.iter().find(|i| i.id == *base_id) else {
                                return Err(unsupported());
                            };
                            let Some(method_id) = inst.methods.get(*slot) else {
                                return Err(unsupported());
                            };
                            let mut applied: Vec<&ECore> = contexts.iter().collect();
                            applied.extend(arguments);
                            self.erased_call(method_id, &applied, locals, visiting, span)
                        } else {
                            Err(unsupported())
                        }
                    }
                    ECore::Lam { params, body } if arguments.len() == params.len() => {
                        let mut nested = locals.clone();
                        for (parameter, argument) in params.iter().zip(arguments) {
                            nested.insert(*parameter, argument.clone());
                        }
                        self.erased_computation(body, &nested, visiting, span)
                    }
                    ECore::DictProj(dictionary, slot, _, _) => {
                        self.erased_computation_in(dictionary, locals, visiting, span, joins, jumping)?;
                        let ECore::InstDict(id, contexts, types, _) = &**dictionary else {
                            return Err(unsupported());
                        };
                        if !contexts.is_empty() || !types.is_empty() {
                            return Err(unsupported());
                        }
                        let method = self.closed_comparison_method(id, *slot).ok_or_else(unsupported)?;
                        self.erased_call(method, &arguments, locals, visiting, span)
                    }
                    // Higher-order values without a checked body must not
                    // become a new termination axiom through erasure.
                    _ => Err(unsupported()),
                }
            }
            _ => Err(unsupported()),
        }
    }

    fn ecore_applied_ty(&self, ty: &Ty, arity: usize, require_pure: bool) -> Option<Ty> {
        let mut cur = self.uni.zonk(ty);
        for _ in 0..arity {
            match cur {
                Ty::Fun(_, _, eff, cod) | Ty::Pi { eff, cod, .. } => {
                    if require_pure && !eff.is_pure() {
                        return None;
                    }
                    cur = self.uni.zonk(&cod);
                }
                _ => return None,
            }
        }
        Some(cur)
    }

    #[crate::grows_stack]
    fn ecore_result_ty(&self, expr: &ECore) -> Option<Ty> {
        match expr {
            ECore::Proj(_, _, ty, _) => Some(self.uni.zonk(ty)),
            ECore::Var(local) => self.local_tys.get(local).map(|t| self.uni.zonk(t)),
            ECore::App(f, args) => {
                let mut groups = vec![args.len()];
                let mut head = &**f;
                while let ECore::App(inner, inner_args) = head {
                    groups.push(inner_args.len());
                    head = inner;
                }
                let total_arity: usize = groups.into_iter().sum();
                let head_ty = self.ecore_result_ty(head)?;
                self.ecore_applied_ty(&head_ty, total_arity, true)
            }
            _ => None,
        }
    }

    #[crate::grows_stack]
    fn erased_call(
        &self, id: &GlobalId, arguments: &[&ECore], locals: &HashMap<LocalId, ECore>,
        visiting: &mut Vec<GlobalId>, span: ast::Span,
    ) -> Result<()> {
        let unsupported = || Error::at(span, format!(
            "an erased proof let must terminate: {} has no checked termination argument", id.0));
        if let Some((module, name)) = id.0.rsplit_once('.') {
            if self.corec.contains(&(module.to_string(), name.to_string())) {
                // Productive `corec` definitions construct one codata layer in finite steps.
                return Ok(());
            }
        }
        if let Some(unit) = self.fns.iter().find(|unit| unit.id == *id) {
            if unit.ctor.is_some()
                || unit.prim.is_some_and(|op| total_primitive(op).is_some())
                || (unit.meta.prim_body && self.lookup_prim(&unit.id.0).is_some_and(|p| p.pure))
            {
                return Ok(());
            }
        }
        let (parameters, body) = self.erasure_bodies.get(id).ok_or_else(unsupported)?;
        // A result function needs its own body/argument certificate. Do not
        // mistake a verified first-order call for arbitrary overapplication.
        if arguments.len() < parameters.len() { return Ok(()) }
        if arguments.len() > parameters.len() { return Err(unsupported()); }
        self.check_termination(id, parameters, body, span, &id.0)?;
        if visiting.last() == Some(id) { return Ok(()) }
        if visiting.contains(id) { return Err(unsupported()); }
        visiting.push(id.clone());
        let mut nested = locals.clone();
        for (parameter, argument) in parameters.iter().zip(arguments) {
            nested.insert(*parameter, (*argument).clone());
        }
        let result = self.erased_computation(body, &nested, visiting, span);
        visiting.pop();
        result
    }
}
