// Native producer for portable total bodies. Ordinary callable schemes and
// class/slot spellings grant no semantics; resolve the actual closed method
// field, then inspect its checked body and fixed primitive operations.

/// A bounded symbolic execution of an actual checked comparison. Parameters
/// carry their exact scalar type; the only observations admitted below are
/// fixed comparison primitives. A Bool constant is never a numeric equation.
#[derive(crate::StackClone, Debug, PartialEq)]
enum ComparisonReading {
    Argument(usize, Ty),
    Arithmetic(Ty, ITerm),
    Ordering(Ty, usize, usize),
    Predicate(IdxCmp, Ty, usize, usize),
    Word(i64),
    Bool(bool),
    Function(GlobalId, Vec<ComparisonReading>),
    Primitive(PrimOp),
    Dictionary(GlobalId),
}

fn reverse_comparison(cmp: IdxCmp) -> IdxCmp {
    match cmp {
        IdxCmp::Lt => IdxCmp::Gt, IdxCmp::Le => IdxCmp::Ge,
        IdxCmp::Gt => IdxCmp::Lt, IdxCmp::Ge => IdxCmp::Le,
        other => other,
    }
}
fn negate_comparison(cmp: IdxCmp) -> IdxCmp {
    match cmp {
        IdxCmp::Lt => IdxCmp::Ge, IdxCmp::Le => IdxCmp::Gt,
        IdxCmp::Gt => IdxCmp::Le, IdxCmp::Ge => IdxCmp::Lt,
        IdxCmp::Eq => IdxCmp::Ne, IdxCmp::Ne => IdxCmp::Eq,
    }
}

#[derive(crate::StackClone, Debug, PartialEq)]
#[derive(crate::Snap)]
struct ArithmeticCertificate {
    dictionary: GlobalId,
    slot: usize,
    carrier: Ty,
    operation: IdxOp,
}

#[derive(crate::StackClone, Debug, PartialEq)]
#[derive(crate::Snap)]
struct ComparisonCertificate {
    dictionary: GlobalId,
    slot: usize,
    carrier: Ty,
    comparison: IdxCmp,
    arithmetic: Vec<ArithmeticCertificate>,
}

impl Checker {
    /// Recover the two dictionary slots from the actual checked three-way
    /// helper. Its identity alone says nothing about a source replacement.
    fn checked_ordering_helper(&self, id: &GlobalId) -> Option<(usize, usize)> {
        let (parameters, body) = self.erasure_bodies.get(id)?;
        let [dictionary, key, left, right] = parameters.as_slice() else { return None };
        let (less, when_less, otherwise) = ordering_if(body)?;
        let (greater, when_greater, when_equal) = ordering_if(otherwise)?;
        if !ordering_constructor(when_less, crate::known::ORDERING_LT)
            || !ordering_constructor(when_greater, crate::known::ORDERING_GT)
            || !ordering_constructor(when_equal, crate::known::ORDERING_EQ)
        {
            return None;
        }
        let less = ordering_method(less, *dictionary, *key, *left, *right)?;
        let greater = ordering_method(greater, *dictionary, *key, *left, *right)?;
        (less != greater).then_some((less, greater))
    }

    fn checked_comparison_method(&self, want: &Want, slot: usize, ty: &Ty, anticipated: IdxCmp) -> Option<ComparisonCertificate> {
        let wanted = self.uni.zonk_class(&want.class);
        if wanted.args.iter().any(|ty| !self.uni.free_metas(ty).is_empty()) { return None }
        let resolved;
        let id = if let Some(selected) = &want.solved {
            let DictExpr::Instance(id, dictionaries, types) = selected else { return None };
            if !dictionaries.is_empty() || !types.is_empty() { return None; }
            id
        } else {
            // Pending wants retain ordinary lexical selection without
            // committing speculative constraints or proof transfers.
            let (_, _guard) = self.uni.enter_snapshot();
            let mut resolver = DictionaryResolver { checker: self, uni: ResolverUni::Shared(&self.uni), transfers: Vec::new() };
            let Solved(DictExpr::Instance(id, dictionaries, types)) = resolver.solve(&wanted, &want.scope, 0, want.span).ok()? else { return None };
            if !dictionaries.is_empty() || !types.is_empty()
                || resolver.transfers.iter().any(|transfer| !transfer.obligs.is_empty() || transfer.container.is_some() || !transfer.subdicts.is_empty()) { return None; }
            resolved = id;
            &resolved
        };
        // Forward declarations may be selected before their bodies. Their
        // anticipated reading is a proof obligation, never a trusted axiom:
        // only cited facts are checked against actual bodies before finish.
        let comparison = if self.instance_defs.iter().any(|d| d.id == *id) {
            self.comparison_awaits_prim.set(false);
            match self.read_selected_comparison(id, slot, ty) {
                Some(comparison) => comparison,
                // The selected body reaches a `prim` whose plan is validated
                // only after every body (`check_prims`), so its fragment
                // cannot be read yet. That is a forward body too: the same
                // anticipated obligation, checked against the plan at finish.
                None if self.comparison_awaits_prim.replace(false) => anticipated,
                None => return None,
            }
        } else { anticipated };
        Some(ComparisonCertificate { dictionary: id.clone(), slot, carrier: ty.clone(), comparison, arithmetic: Vec::new() })
    }

    /// Runtime operands may denote mathematical index arithmetic only when
    /// the actual callable selected in this lexical scope computes it.
    /// Type-position operators keep their independent mathematical meaning.
    fn with_runtime_arithmetic<T>(&self, apply: impl FnOnce() -> Result<T>) -> Result<(T, Vec<ArithmeticCertificate>)> {
        self.pending_runtime_arithmetic.borrow_mut().push(Vec::new());
        let result = apply();
        let certificates = self.pending_runtime_arithmetic.borrow_mut().pop().expect("arithmetic reading scope");
        result.map(|value| (value, certificates))
    }

    fn use_runtime_arithmetic(&self, certificates: Vec<ArithmeticCertificate>, span: ast::Span) {
        let mut used = self.used_runtime_arithmetic.borrow_mut();
        for certificate in certificates {
            if !used.iter().any(|(old, _, _)| old == &certificate) {
                used.push((certificate, span, self.current_module.clone()));
            }
        }
    }

    #[crate::grows_stack]
    fn required_term_index(&self, term: &ast::Term, env: &Env) -> Result<ITerm> {
        let (index, certificates) = self.with_runtime_arithmetic(|| self.idx_of_term(term, env))?;
        self.use_runtime_arithmetic(certificates, term.span());
        Ok(index)
    }

    fn read_selected_arithmetic(&self, id: &GlobalId, slot: usize, carrier: &Ty, operation: IdxOp) -> bool {
        let Some(implementation) = self.closed_comparison_method(id, slot) else { return false };
        let arguments = vec![ComparisonReading::Argument(0, carrier.clone()), ComparisonReading::Argument(1, carrier.clone())];
        let actual = self.read_comparison_call(implementation, arguments, &mut 4096, &mut Vec::new());
        let expected = ITerm::Bin(operation, Box::new(ITerm::Var("$arithmetic:0".into())), Box::new(ITerm::Var("$arithmetic:1".into()))).normalize();
        matches!(actual, Some(ComparisonReading::Arithmetic(ref ty, ref expression)) if ty == carrier && expression.normalize() == expected)
    }

    #[crate::grows_stack]
    fn runtime_arithmetic_index(&self, term: &ast::Term, arguments: &[ast::Term], env: &Env, operation: IdxOp, span: ast::Span) -> Result<(ITerm, Ty)> {
        let refusal = || Error::at(span, "runtime arithmetic needs an actual checked mathematical implementation before it can appear in a dependent type or refinement fact");
        let ast::Term::App(head, _, _) = term else { return Err(refusal()) };
        let ast::Term::Var(path) = &**head else { return Err(refusal()) };
        let scope = env.locals.iter().map(|(_, local, _)| *local).collect::<Vec<_>>();
        let dictionaries = env.dicts.iter().map(|(local, _)| *local).collect::<Vec<_>>();
        let reading = self.runtime_index_readings.iter().rev().find(|reading|
            reading.name.same_syntax_node(&path.name) && reading.locals == scope && reading.dictionaries == dictionaries).ok_or_else(refusal)?;
        let carrier = self.checked_runtime_arithmetic(reading, operation).ok_or_else(refusal)?;
        Ok((ITerm::Bin(operation, Box::new(self.idx_of_term(&arguments[0], env)?), Box::new(self.idx_of_term(&arguments[1], env)?)), carrier))
    }

    fn checked_runtime_arithmetic(&self, reading: &RuntimeIndexReading, operation: IdxOp) -> Option<Ty> {
        let result = self.uni.zonk(&reading.carrier);
        let result = self.refine_base(&result).unwrap_or(result);
        if !matches!(result, Ty::Nat | Ty::Int) { return None; }
        let head = &reading.core;
        let symbolic = vec![ComparisonReading::Argument(0, result.clone()), ComparisonReading::Argument(1, result.clone())];
        let actual = match head {
            ECore::DictProj(dictionary, slot, _, _) => {
                let resolved;
                let id = match &**dictionary {
                    ECore::Hole(id) => {
                        let want = self.wants.iter().find(|want| want.id == *id)?;
                        let wanted = self.uni.zonk_class(&want.class);
                        if wanted.args.iter().any(|ty| !self.uni.free_metas(ty).is_empty()) { return None; }
                        if let Some(selected) = &want.solved {
                            let DictExpr::Instance(id, contexts, types) = selected else { return None };
                            if !contexts.is_empty() || !types.is_empty() { return None; }
                            id
                        } else {
                            // Pending inspection borrows a snapshot on the
                            // unifier; already selected wants never resolve again.
                            let (_, _guard) = self.uni.enter_snapshot();
                            let mut resolver = DictionaryResolver { checker: self, uni: ResolverUni::Shared(&self.uni), transfers: Vec::new() };
                            let Solved(DictExpr::Instance(id, contexts, types)) = resolver.solve(&wanted, &want.scope, 0, want.span).ok()? else { return None };
                            if !contexts.is_empty() || !types.is_empty() { return None; }
                            resolved = id;
                            &resolved
                        }
                    }
                    ECore::InstDict(id, contexts, types, false) if contexts.is_empty() && types.is_empty() => id,
                    _ => return None,
                };
                if !self.instance_defs.iter().any(|instance| instance.id == *id) {
                    if matches!(&**dictionary, ECore::InstDict(..)) {
                        let (origin, original_slot) = reading.want?;
                        if original_slot != *slot { return None; }
                        let want = self.wants.iter().find(|want| want.id == origin)?;
                        let Some(DictExpr::Instance(selected, contexts, types)) = &want.solved else { return None };
                        if selected != id || !contexts.is_empty() || !types.is_empty() { return None; }
                    }
                    let mut pending = self.pending_runtime_arithmetic.borrow_mut();
                    let certificates = pending.last_mut()?;
                    let certificate = ArithmeticCertificate { dictionary: id.clone(), slot: *slot, carrier: result.clone(), operation };
                    if !certificates.contains(&certificate) { certificates.push(certificate); }
                    return Some(result);
                }
                let implementation = self.closed_comparison_method(id, *slot)?;
                self.read_comparison_call(implementation, symbolic, &mut 4096, &mut Vec::new())
            }
            ECore::Prim(primitive) => comparison_primitive(*primitive, &symbolic),
            ECore::Global(id, types) if types.is_empty() => self.read_comparison_call(id, symbolic, &mut 4096, &mut Vec::new()),
            _ => None,
        };
        let expected = ITerm::Bin(operation, Box::new(ITerm::Var("$arithmetic:0".into())), Box::new(ITerm::Var("$arithmetic:1".into()))).normalize();
        if !matches!(actual, Some(ComparisonReading::Arithmetic(ref carrier, ref expression)) if *carrier == result && expression.normalize() == expected) { return None; }
        Some(result)
    }

    /// Named runtime helpers reduce through their actual checked Core,
    /// whose dictionary holes are already filled. Source syntax alone
    /// cannot certify an overloaded operation after its want scope ends.
    fn reduce_checked_numeric_helper(&self, id: &str, arguments: &[ITerm], fuel: u32) -> Option<ITerm> {
        let id = GlobalId(id.into());
        let (parameters, body) = self.erasure_bodies.get(&id)?;
        if parameters.len() != arguments.len() { return None; }
        let locals = parameters.iter().zip(arguments).map(|(parameter, argument)| {
            let carrier = self.uni.zonk(self.local_tys.get(parameter)?);
            let carrier = self.refine_base(&carrier).unwrap_or(carrier);
            matches!(carrier, Ty::Nat | Ty::Int).then(|| (*parameter, ComparisonReading::Arithmetic(carrier, argument.clone())))
        }).collect::<Option<HashMap<_, _>>>()?;
        let result = self.read_comparison_core(body, &locals, &mut (fuel as usize * 64), &mut vec![id])?;
        match result { ComparisonReading::Arithmetic(_, expression) => Some(expression.normalize()), _ => None }
    }

    fn read_selected_comparison(&self, id: &GlobalId, slot: usize, ty: &Ty) -> Option<IdxCmp> {
        let implementation = self.closed_comparison_method(id, slot)?;
        let args = vec![ComparisonReading::Argument(0, ty.clone()), ComparisonReading::Argument(1, ty.clone())];
        let result = self.read_comparison_call(implementation, args, &mut 4096, &mut Vec::new())?;
        match result {
            ComparisonReading::Predicate(cmp, carrier, 0, 1) if carrier == *ty => Some(cmp),
            ComparisonReading::Predicate(cmp, carrier, 1, 0) if carrier == *ty => Some(reverse_comparison(cmp)),
            _ => None,
        }
    }

    fn note_comparison_use(&self, local: LocalId, span: ast::Span) {
        if let Some(certificates) = self.comparison_facts.get(&local) {
            let mut used = self.used_comparisons.borrow_mut();
            for certificate in certificates {
                if !used.iter().any(|(old, _, _)| old == certificate) {
                    used.push((certificate.clone(), span, self.current_module.clone()));
                }
            }
        }
    }

    fn check_used_comparisons(&self) -> Result<()> {
        for (certificate, span, module) in self.used_comparisons.borrow().iter() {
            for arithmetic in &certificate.arithmetic { self.check_arithmetic_certificate(arithmetic, *span, module)?; }
            if self.read_selected_comparison(&certificate.dictionary, certificate.slot, &certificate.carrier) != Some(certificate.comparison) {
                return Err(Error::at(*span, crate::diagnostic!(
                    "a refinement obligation cites a comparison fact whose actual selected implementation {} at slot {} does not establish {} over {} (in {})",
                    certificate.dictionary.0, certificate.slot, format!("{:?}", certificate.comparison), certificate.carrier, module)));
            }
        }
        for (certificate, span, module) in self.used_runtime_arithmetic.borrow().iter() {
            self.check_arithmetic_certificate(certificate, *span, module)?;
        }
        Ok(())
    }

    fn check_arithmetic_certificate(&self, certificate: &ArithmeticCertificate, span: ast::Span, module: &str) -> Result<()> {
        if !self.read_selected_arithmetic(&certificate.dictionary, certificate.slot, &certificate.carrier, certificate.operation) {
            return Err(Error::at(span, crate::diagnostic!("a dependent index or refinement obligation cites runtime arithmetic whose actual selected implementation {} at slot {} does not establish {} over {} (in {})", certificate.dictionary.0, certificate.slot, format!("{:?}", certificate.operation), certificate.carrier, module)));
        }
        Ok(())
    }

    fn closed_comparison_method(&self, id: &GlobalId, slot: usize) -> Option<&GlobalId> {
        let instance = self.instance_defs.iter().find(|d| d.id == *id)?;
        if instance.tparams != 0 || instance.subdict_count != 0 || *instance.own.get(slot)? != 0 { return None }
        instance.methods.get(slot)
    }

    #[crate::grows_stack]
    fn read_comparison_call(&self, id: &GlobalId, args: Vec<ComparisonReading>, fuel: &mut usize, visiting: &mut Vec<GlobalId>) -> Option<ComparisonReading> {
        *fuel = fuel.checked_sub(1)?;
        if visiting.len() >= 64 || visiting.contains(id) { return None }
        let function = self.fns.iter().find(|function| function.id == *id);
        if let Some(function) = function {
            if let Some(op) = function.prim {
                if function.params.len() != args.len() { return None }
                return comparison_primitive(op, &args);
            }
            if function.meta.prim_body {
                if function.params.len() != args.len() { return None }
                return self.read_comparison_prim_plan(&id.0, &args);
            }
        }
        // A genuine checked primitive wrapper may have no ordinary FnDef.
        // Follow its actual declaration into the SAME validated plan registry
        // used by checked_total_bodies, not a global spelling or class slot.
        if function.is_none() {
            if let Some(value) = self.registered_source_primitive(id) {
                match &value.kind {
                    ValueKind::Prim(operation) => return comparison_primitive(*operation, &args),
                    ValueKind::PrimDecl { unit, arity, .. } => {
                        if *arity != args.len() { return None }
                        return self.read_comparison_prim_plan(unit, &args);
                    }
                    _ => {}
                }
            }
        }
        // These are checked pure bodies retained before runtime lowering,
        // with their real parameter identities. No names or class slots
        // supply an equation, and foreign/effectful/assumed prims are absent.
        let (parameters, body) = self.erasure_bodies.get(id)?;
        if args.len() < parameters.len() { return Some(ComparisonReading::Function(id.clone(), args)) }
        if args.len() != parameters.len() { return None }
        let locals = parameters.iter().copied().zip(args).collect();
        visiting.push(id.clone());
        let result = self.read_comparison_core(body, &locals, fuel, visiting);
        visiting.pop();
        result
    }

    fn registered_source_primitive(&self, id: &GlobalId) -> Option<&ValueInfo> {
        let mut declarations = self.qualified.values().filter(|value|
            id.0.strip_prefix(value.module.as_str())
                .and_then(|suffix| suffix.strip_prefix('.')) == Some(value.name.as_str()));
        let declaration = declarations.next()?;
        if declarations.next().is_some() ||
            !matches!(&declaration.kind, ValueKind::Prim(_) | ValueKind::PrimDecl { .. }) {
            return None;
        }
        Some(declaration)
    }

    fn read_comparison_prim_plan(&self, unit: &str, args: &[ComparisonReading])
        -> Option<ComparisonReading> {
        let mut plans = self.prims.iter().filter(|plan| plan.unit == unit);
        let Some(plan) = plans.next() else {
            if self.is_prim_unit(unit) { self.comparison_awaits_prim.set(true); }
            return None;
        };
        if plans.next().is_some() || plan.args.len() != args.len() { return None }
        if let Some((ty, op)) = prim_plan_cmp_op(plan) {
            return comparison_primitive(PrimOp::Cmp { ty, op }, args);
        }
        if prim_plan_is_value_preserving_cast(plan) && args.len() == 1 {
            return Some(args[0].clone());
        }
        None
    }

    #[crate::grows_stack]
    fn read_comparison_core(&self, body: &ECore, locals: &HashMap<LocalId, ComparisonReading>, fuel: &mut usize, visiting: &mut Vec<GlobalId>) -> Option<ComparisonReading> {
        use ComparisonReading as R;
        *fuel = fuel.checked_sub(1)?;
        Some(match body {
            ECore::Var(id) => locals.get(id)?.clone(),
            ECore::Int(value) => R::Word(*value),
            ECore::ConstBig { nat, digits } => R::Arithmetic(if *nat { Ty::Nat } else { Ty::Int }, ITerm::Num(digits.clone().into())),
            ECore::Bool(value) => R::Bool(*value),
            ECore::Prim(op) => R::Primitive(*op),
            ECore::Global(id, actuals) if actuals.is_empty() => {
                if self.erasure_bodies.get(id).is_some_and(|(params, _)| params.is_empty()) {
                    return self.read_comparison_call(id, Vec::new(), fuel, visiting);
                }
                R::Function(id.clone(), Vec::new())
            }
            ECore::MkClos { fn_id, env } => R::Function(fn_id.clone(), env.iter().map(|arg| self.read_comparison_core(arg, locals, fuel, visiting)).collect::<Option<_>>()?),
            ECore::InstDict(id, dictionaries, types, _) if dictionaries.is_empty() && types.is_empty() => R::Dictionary(id.clone()),
            ECore::DictProj(dictionary, slot, _, _) => {
                let R::Dictionary(id) = self.read_comparison_core(dictionary, locals, fuel, visiting)? else { return None };
                R::Function(self.closed_comparison_method(&id, *slot)?.clone(), Vec::new())
            }
            ECore::Let(id, value, body) => {
                let value = self.read_comparison_core(value, locals, fuel, visiting)?;
                let mut nested = locals.clone(); nested.insert(*id, value);
                return self.read_comparison_core(body, &nested, fuel, visiting);
            }
            ECore::App(function, arguments) => {
                let mut groups = vec![arguments.as_slice()]; let mut head = &**function;
                while let ECore::App(function, arguments) = head { groups.push(arguments.as_slice()); head = function; }
                let function = self.read_comparison_core(head, locals, fuel, visiting)?;
                let mut args = Vec::new();
                for group in groups.into_iter().rev() {
                    for arg in group { args.push(self.read_comparison_core(arg, locals, fuel, visiting)?); }
                }
                return match function {
                    R::Primitive(op) => comparison_primitive(op, &args),
                    R::Function(id, mut captures) => { captures.extend(args); self.read_comparison_call(&id, captures, fuel, visiting) }
                    _ => None,
                };
            }
            ECore::If(condition, yes, no) => {
                match self.read_comparison_core(condition, locals, fuel, visiting)? {
                    R::Bool(true) => return self.read_comparison_core(&yes.body, locals, fuel, visiting),
                    R::Bool(false) => return self.read_comparison_core(&no.body, locals, fuel, visiting),
                    R::Predicate(cmp, ty, a, b) => {
                        let yes = self.read_comparison_core(&yes.body, locals, fuel, visiting)?;
                        let no = self.read_comparison_core(&no.body, locals, fuel, visiting)?;
                        match (yes, no) {
                            (R::Bool(false), R::Bool(true)) => R::Predicate(negate_comparison(cmp), ty, a, b),
                            (R::Bool(true), R::Bool(false)) => R::Predicate(cmp, ty, a, b),
                            (yes, no) if yes == no => yes,
                            _ => return None,
                        }
                    }
                    _ => return None,
                }
            }
            _ => return None,
        })
    }
}

fn ordering_arrow(ty: &Ty) -> Option<(&Ty, &Ty)> {
    match ty {
        Ty::Fun(domain, _, effects, result) if effects.is_pure() => Some((domain, result)),
        _ => None,
    }
}

fn ordering_if(term: &ECore) -> Option<(&ECore, &ECore, &ECore)> {
    match term {
        ECore::If(test, yes, no) => Some((test, &yes.body, &no.body)),
        // The match compiler may materialize the scrutinee once.
        ECore::Let(local, value, body) => match &**body {
            ECore::If(test, yes, no) if matches!(&**test, ECore::Var(id) if id == local) => {
                Some((value, &yes.body, &no.body))
            }
            _ => None,
        },
        _ => None,
    }
}

fn ordering_constructor(term: &ECore, identity: &str) -> bool {
    let term = match term {
        ECore::App(constructor, arguments) if arguments.is_empty() => &**constructor,
        other => other,
    };
    matches!(term, ECore::Ctor(id, actuals) if id.0 == identity && actuals.is_empty())
}

fn ordering_method(term: &ECore, dictionary: LocalId, key: LocalId, left: LocalId, right: LocalId) -> Option<usize> {
    let ECore::App(method, arguments) = term else { return None };
    let ECore::DictProj(receiver, slot, _, _) = &**method else { return None };
    if !matches!(&**receiver, ECore::Var(id) if *id == dictionary) { return None; }
    let [first, second] = arguments.as_slice() else { return None };
    let keyed = |term: &ECore, value: LocalId| match term {
        ECore::App(function, inputs) => matches!(&**function, ECore::Var(id) if *id == key)
            && matches!(inputs.as_slice(), [ECore::Var(id)] if *id == value),
        _ => false,
    };
    (keyed(first, left) && keyed(second, right)).then_some(*slot)
}

fn comparison_primitive(op: PrimOp, arguments: &[ComparisonReading]) -> Option<ComparisonReading> {
    use ComparisonReading as R;
    let cmp = |op| match op {
        CmpOp::Eq => IdxCmp::Eq, CmpOp::Ne => IdxCmp::Ne, CmpOp::Lt => IdxCmp::Lt,
        CmpOp::Le => IdxCmp::Le, CmpOp::Gt => IdxCmp::Gt, CmpOp::Ge => IdxCmp::Ge,
    };
    let numeric = |value: &R, carrier: &Ty| match value {
        R::Argument(slot, ty) if ty == carrier => Some(ITerm::Var(format!("$arithmetic:{slot}").into())),
        R::Arithmetic(ty, expression) if ty == carrier => Some(expression.clone()),
        _ => None,
    };
    let arithmetic = match op {
        PrimOp::Nat(NatOp::Add) => Some((Ty::Nat, IdxOp::Add)),
        PrimOp::Nat(NatOp::Sub) => Some((Ty::Nat, IdxOp::Sub)),
        PrimOp::Nat(NatOp::Mul) => Some((Ty::Nat, IdxOp::Mul)),
        PrimOp::Int(IntOp::Add) => Some((Ty::Int, IdxOp::Add)),
        PrimOp::Int(IntOp::Sub) => Some((Ty::Int, IdxOp::Sub)),
        PrimOp::Int(IntOp::Mul) => Some((Ty::Int, IdxOp::Mul)),
        _ => None,
    };
    if let (Some((carrier, operation)), [left, right]) = (arithmetic, arguments) {
        let expression = ITerm::Bin(operation, Box::new(numeric(left, &carrier)?), Box::new(numeric(right, &carrier)?)).normalize();
        return Some(R::Arithmetic(carrier, expression));
    }
    match (op, arguments) {
        (PrimOp::Nat(NatOp::Cmp), [R::Argument(a, Ty::Nat), R::Argument(b, Ty::Nat)]) => Some(R::Ordering(Ty::Nat, *a, *b)),
        (PrimOp::Int(IntOp::Cmp), [R::Argument(a, Ty::Int), R::Argument(b, Ty::Int)]) => Some(R::Ordering(Ty::Int, *a, *b)),
        (PrimOp::Cmp { ty: Scalar::I64, op }, [R::Ordering(ty, a, b), R::Word(0)]) => Some(R::Predicate(cmp(op), ty.clone(), *a, *b)),
        (PrimOp::Cmp { ty: Scalar::I64, op }, [R::Word(0), R::Ordering(ty, a, b)]) => Some(R::Predicate(reverse_comparison(cmp(op)), ty.clone(), *a, *b)),
        (PrimOp::Cmp { ty, op }, [R::Argument(a, Ty::Prim(left)), R::Argument(b, Ty::Prim(right))])
            if (ty.is_int_like() || ty == Scalar::Char)
                && left == right
                && (ty == *left
                    || (*left == Scalar::Char && !ty.is_signed() && ty.width() >= 32)
                    || (*left == Scalar::Usize && !ty.is_signed() && ty.width() >= 64)
                    || (*left == Scalar::Isize && ty.is_signed() && ty.width() >= 64)) =>
        {
            Some(R::Predicate(cmp(op), Ty::Prim(*left), *a, *b))
        }
        (PrimOp::NotBool, [R::Predicate(cmp, ty, a, b)]) => Some(R::Predicate(negate_comparison(*cmp), ty.clone(), *a, *b)),
        (PrimOp::NotBool, [R::Bool(value)]) => Some(R::Bool(!value)),
        _ => None,
    }
}

/// Structurally recognize a pure 2-arg inline LLVM comparison fragment
/// (`%c = icmp <pred> i<N> %0, %1; %r = zext i1 %c to i8; ret i8 %r`).
fn prim_plan_cmp_op(plan: &crate::core::PrimPlan) -> Option<(Scalar, CmpOp)> {
    use crate::core::PrimAbiTy;
    if !plan.pure || !plan.res_bool || plan.args.len() != 2 || plan.args[0] != plan.args[1] {
        return None;
    }
    let &PrimAbiTy::Int { bits, signed } = &plan.args[0] else { return None };
    let body = plan.bodies.get(plan.selected)?;
    if body.family != "llvm" { return None }
    let lines: Vec<&str> = body
        .fragment
        .lines()
        .map(|l| l.split(';').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() != 3 { return None }
    let (c_var, icmp_rhs) = lines[0].split_once('=')?;
    let c_var = c_var.trim();
    let icmp_tokens: Vec<&str> = icmp_rhs.split_whitespace().collect();
    let ty_str = format!("i{bits}");
    if icmp_tokens.len() != 5
        || icmp_tokens[0] != "icmp"
        || icmp_tokens[2] != ty_str
        || icmp_tokens[3].trim_end_matches(',') != "%0"
        || icmp_tokens[4] != "%1"
    {
        return None;
    }
    let (op, pred_signed) = match icmp_tokens[1] {
        "eq" => (CmpOp::Eq, signed),
        "ne" => (CmpOp::Ne, signed),
        "slt" => (CmpOp::Lt, true),
        "sle" => (CmpOp::Le, true),
        "sgt" => (CmpOp::Gt, true),
        "sge" => (CmpOp::Ge, true),
        "ult" => (CmpOp::Lt, false),
        "ule" => (CmpOp::Le, false),
        "ugt" => (CmpOp::Gt, false),
        "uge" => (CmpOp::Ge, false),
        _ => return None,
    };
    if pred_signed != signed { return None }
    let (r_var, zext_rhs) = lines[1].split_once('=')?;
    let r_var = r_var.trim();
    let zext_tokens: Vec<&str> = zext_rhs.split_whitespace().collect();
    if zext_tokens != ["zext", "i1", c_var, "to", "i8"] { return None }
    let ret_tokens: Vec<&str> = lines[2].split_whitespace().collect();
    if ret_tokens != ["ret", "i8", r_var] { return None }
    let scalar = match (bits, signed) {
        (8, true) => Scalar::I8,
        (16, true) => Scalar::I16,
        (32, true) => Scalar::I32,
        (64, true) => Scalar::I64,
        (128, true) => Scalar::I128,
        (8, false) => Scalar::U8,
        (16, false) => Scalar::U16,
        (32, false) => Scalar::U32,
        (64, false) => Scalar::U64,
        (128, false) => Scalar::U128,
        _ => return None,
    };
    Some((scalar, op))
}

/// Structurally recognize a pure 1-arg value-preserving identity or widening
/// inline LLVM fragment (`ret i<N> %0`, or `zext`/`sext` of `%0` to a wider int).
fn prim_plan_is_value_preserving_cast(plan: &crate::core::PrimPlan) -> bool {
    use crate::core::PrimAbiTy;
    if !plan.pure || plan.res_bool || plan.args.len() != 1 { return false }
    let (&PrimAbiTy::Int { bits: src_bits, signed: src_signed }, &PrimAbiTy::Int { bits: dst_bits, signed: dst_signed }) =
        (&plan.args[0], &plan.res)
    else { return false };
    if dst_bits < src_bits || src_signed != dst_signed { return false }
    let Some(body) = plan.bodies.get(plan.selected) else { return false };
    if body.family != "llvm" { return false }
    let lines: Vec<&str> = body
        .fragment
        .lines()
        .map(|l| l.split(';').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .collect();
    let src_ty = format!("i{src_bits}");
    let dst_ty = format!("i{dst_bits}");
    if lines.len() == 1 && src_bits == dst_bits {
        let toks: Vec<&str> = lines[0].split_whitespace().collect();
        return toks == ["ret", dst_ty.as_str(), "%0"];
    }
    if lines.len() == 2 && dst_bits > src_bits {
        let Some((r_var, cast_rhs)) = lines[0].split_once('=') else { return false };
        let r_var = r_var.trim();
        let cast_op = if src_signed { "sext" } else { "zext" };
        let cast_toks: Vec<&str> = cast_rhs.split_whitespace().collect();
        let ret_toks: Vec<&str> = lines[1].split_whitespace().collect();
        return cast_toks == [cast_op, src_ty.as_str(), "%0", "to", dst_ty.as_str()]
            && ret_toks == ["ret", dst_ty.as_str(), r_var];
    }
    false
}

impl Checker {
    fn prim_plan_total_op(&self, unit: &str) -> Option<crate::total::Op> {
        let plan = self.prims.iter().find(|p| p.unit == unit)?;
        let (Scalar::I64, op) = prim_plan_cmp_op(plan)? else { return None };
        total_primitive(PrimOp::Cmp { ty: Scalar::I64, op })
    }
    #[crate::grows_stack]
    fn total_sort(&self, ty: &Ty, seen: &mut Vec<Ty>) -> Option<crate::total::Sort> {
        use crate::total::Sort;
        Some(match ty {
            Ty::Nat => Sort::Nat,
            Ty::Int => Sort::Int,
            Ty::Bool => Sort::Bool,
            Ty::Bytes => Sort::Bytes,
            Ty::Prim(Scalar::I64) => Sort::I64,
            Ty::Adt(..) if !seen.contains(ty) => {
                seen.push(ty.clone());
                let base = self.refine_view(ty)?.base?;
                return self.total_sort(&base, seen);
            }
            _ => return None,
        })
    }
    #[crate::grows_stack]
    fn remember_total_body(&mut self, id: &GlobalId, parameters: &[LocalId], result: crate::total::Sort, body: &ECore) {
        let parameters_sort = parameters.iter().map(|id| {
            let ty = self.uni.zonk(self.local_tys.get(id)?);
            self.total_sort(&ty, &mut Vec::new())
        }).collect::<Option<Vec<_>>>();
        let Some(parameters_sort) = parameters_sort else { self.interface_guarded_bodies.remove(id.0.as_str()); return };
        // Rechecking an unsupported replacement must remove old authority.
        self.interface_guarded_bodies.remove(id.0.as_str());
        if result == crate::total::Sort::Nat && parameters.iter().all(|id| self.local_tys.get(id).is_some_and(|ty| self.uni.zonk(ty) == Ty::Nat)) {
            let scope = parameters.iter().enumerate().map(|(slot, id)| (*id, slot)).collect::<Vec<_>>();
            if let Some(expression) = pending_guarded_nat(body, &scope) {
                self.interface_guarded_bodies.insert(id.0.to_string(), (parameters.len(), expression));
            }
        }
        let Some(body) = pending_total_expr(body, parameters) else { return };
        self.interface_total_bodies.insert(id.0.to_string(), crate::total::PendingDefinition {
            identity: id.0.to_string(), parameters: parameters_sort, result, body,
        });
    }
    // A method identity contains both the instance and method after the
    // module prefix. Modules themselves may be nested.
    fn unit_owner<'a>(&self, identity: &'a str) -> Option<&'a str> {
        identity.rmatch_indices('.').map(|(i, _)| &identity[..i])
            .find(|prefix| self.module_names.contains(*prefix))
    }

    #[crate::grows_stack]
    fn checked_total_bodies(&self, imported: &HashMap<String, crate::interface::Iface>) -> Result<crate::total::CheckedGraph> {
        let mut primitives: std::collections::BTreeMap<String, crate::total::Op> = self.fns.iter().filter_map(|function| {
            let operation = function
                .prim
                .and_then(total_primitive)
                .or_else(|| function.meta.prim_body.then(|| self.prim_plan_total_op(&function.id.0)).flatten())?;
            if function.params.len() != operation.signature().0.len() { return None }
            Some((function.id.0.to_string(), operation))
        }).collect();
        let mut roots = self.interface_total_bodies.keys().cloned().collect::<Vec<_>>();
        // Primitive calls are inlined in checked Core. Their public defining
        // values still have real ABI-checked bodies even when no ordinary
        // function keeps a call edge to the primitive wrapper.
        for value in self.qualified.values() {
            let operation = match &value.kind {
                ValueKind::Prim(primitive) => total_primitive(*primitive),
                ValueKind::PrimDecl { unit, .. } => self.prim_plan_total_op(unit),
                _ => None,
            };
            let Some(operation) = operation else { continue };
            let identity = fn_id(&value.module, &value.name).0;
            let parameters = operation.signature().0.to_vec();
            let definition = crate::total::Definition {
                identity: identity.to_string(), parameters: parameters.clone(), result: operation.signature().1,
                body: crate::total::Expr::Primitive(operation, (0..parameters.len()).map(crate::total::Expr::Local).collect()),
            };
            // The full actual callable must match the plain graph tier.
            // Hidden arguments, ownership, effects, dependent binders and
            // refined/partial signatures cannot disappear through the sort.
            if !value.scheme.evidence_params.is_empty()
                || render_scheme(&value.scheme) != crate::interface::total_declaration(&definition) { continue }
            primitives.insert(identity.to_string(), operation);
            roots.push(identity.to_string());
        }
        let mut producer = TotalProducer {
            pending: &self.interface_total_bodies, instances: &self.instance_defs,
            primitives, graph: crate::total::CheckedGraph::empty(),
            visiting: std::collections::BTreeSet::new(), refused: std::collections::BTreeSet::new(),
        };
        // A consumer's own total graph may call an imported value or
        // dictionary method. Its checked closure travels in the contract.
        // A dependency cannot supply a replacement for another module:
        // check each foreign member against the defining interface or
        // against the body built here (for example a base arithmetic op).
        if !imported.is_empty() {
            let mut owners = HashMap::new();
            for iface in imported.values() {
                for graph in interface_total_graphs(iface) {
                    for def in graph.definitions() {
                        if self.unit_owner(&def.identity) == Some(iface.module.as_str()) {
                            owners.insert(def.identity.as_str(), def);
                        }
                    }
                }
            }
            let mut modules = imported.keys().collect::<Vec<_>>();
            modules.sort_unstable();
            for module in modules {
                for graph in interface_total_graphs(&imported[module]) {
                    for def in graph.definitions() {
                        let actual = match owners.get(def.identity.as_str()) {
                            Some(owned) => Some(*owned),
                            None => {
                                producer.definition(&def.identity);
                                producer.graph.get(&def.identity)
                            }
                        };
                        if actual != Some(def) {
                            return Err(Error::plain(format!("{module}: total body for {} differs from its definition", def.identity)));
                        }
                    }
                    producer.graph.merge(graph).map_err(|error| Error::plain(error.0))?;
                }
            }
        }
        // Roots come from hash maps; a recursive group admits whichever
        // member is visited first, so the visit runs in identity order.
        roots.sort_unstable();
        roots.dedup();
        for identity in roots { producer.definition(&identity); }
        Ok(producer.graph)
    }
}

fn total_primitive(primitive: PrimOp) -> Option<crate::total::Op> {
    use crate::total::Op;
    Some(match primitive {
        PrimOp::Nat(NatOp::Add) => Op::NatAdd,
        PrimOp::Nat(NatOp::Mul) => Op::NatMul,
        PrimOp::Nat(NatOp::Cmp) => Op::NatCmp,
        PrimOp::Int(IntOp::Add) => Op::IntAdd,
        PrimOp::Int(IntOp::Sub) => Op::IntSub,
        PrimOp::Int(IntOp::Mul) => Op::IntMul,
        PrimOp::Int(IntOp::Neg) => Op::IntNeg,
        PrimOp::Int(IntOp::Cmp) => Op::IntCmp,
        PrimOp::Int(IntOp::FromNat) => Op::IntFromNat,
        PrimOp::Int(IntOp::FromI64) => Op::IntFromI64,
        PrimOp::Bytes(BytesOp::Len | BytesOp::LenI64) => Op::BytesLen,
        PrimOp::Cmp { ty: Scalar::I64, op } => match op {
            CmpOp::Eq => Op::I64Eq, CmpOp::Ne => Op::I64Ne,
            CmpOp::Lt => Op::I64Lt, CmpOp::Le => Op::I64Le,
            CmpOp::Gt => Op::I64Gt, CmpOp::Ge => Op::I64Ge,
        },
        PrimOp::EqBool => Op::BoolEq, PrimOp::NeBool => Op::BoolNe,
        PrimOp::NotBool => Op::BoolNot, PrimOp::AndBool => Op::BoolAnd, PrimOp::OrBool => Op::BoolOr,
        _ => return None,
    })
}

#[crate::grows_stack]
fn pending_total_expr(body: &ECore, scope: &[LocalId]) -> Option<crate::total::PendingExpr> {
    pending_total_expr_inner(body, scope, &[])
}
fn total_dictionary(expression: &ECore, dictionaries: &[(LocalId, String)]) -> Option<String> {
    match expression {
        ECore::InstDict(id, contexts, actuals, _) if contexts.is_empty() && actuals.is_empty() => Some(id.0.to_string()),
        ECore::Var(id) => dictionaries.iter().rev().find(|(local, _)| local == id).map(|(_, name)| name.clone()),
        _ => None,
    }
}
#[crate::grows_stack]
fn pending_total_expr_inner(body: &ECore, scope: &[LocalId], dictionaries: &[(LocalId, String)]) -> Option<crate::total::PendingExpr> {
    use crate::total::{PendingExpr as P, Sort};
    let arguments = |args: &[ECore]| args.iter().map(|arg| pending_total_expr_inner(arg, scope, dictionaries)).collect::<Option<Vec<_>>>();
    // A proof consumer can cause the checker to name a result with
    // `let r = e in r`. The producer's total graph must not depend on
    // that consumer. Project e once; keep all non-identity bindings.
    Some(match identity_let_value(body) {
        ECore::Var(id) => P::Local(scope.iter().rposition(|bound| bound == id)?),
        ECore::ConstBig { nat, digits } => P::Number(if *nat { Sort::Nat } else { Sort::Int }, digits.clone()),
        ECore::Int(value) => P::Number(Sort::I64, value.to_string()),
        ECore::Bool(value) => P::Bool(*value),
        ECore::Global(id, actuals) if actuals.is_empty() => P::Call(id.0.to_string(), Vec::new()),
        ECore::If(condition, yes, no) => P::If(Box::new(pending_total_expr_inner(condition, scope, dictionaries)?), Box::new(pending_total_expr_inner(&yes.body, scope, dictionaries)?), Box::new(pending_total_expr_inner(&no.body, scope, dictionaries)?)),
        ECore::Let(id, value, body) => {
            if let Some(dictionary) = total_dictionary(value, dictionaries) {
                let mut nested = dictionaries.to_vec(); nested.push((*id, dictionary));
                return pending_total_expr_inner(body, scope, &nested);
            }
            let value = pending_total_expr_inner(value, scope, dictionaries)?;
            let mut inner = scope.to_vec(); inner.push(*id);
            P::Let(Box::new(value), Box::new(pending_total_expr_inner(body, &inner, dictionaries)?))
        }
        ECore::App(function, args) => {
            // Recover the actual curried spine, preserving argument order.
            let mut groups = vec![args.as_slice()]; let mut head = &**function;
            while let ECore::App(function, args) = head { groups.push(args.as_slice()); head = function; }
            let mut args = Vec::new();
            for group in groups.into_iter().rev() { args.extend(arguments(group)?); }
            match head {
                ECore::Prim(operation) => P::Primitive(total_primitive(*operation)?, args),
                ECore::Global(id, actuals) if actuals.is_empty() => P::Call(id.0.to_string(), args),
                ECore::DictProj(dictionary, slot, _, _) => P::Selected { dictionary: total_dictionary(dictionary, dictionaries)?, slot: *slot, arguments: args },
                _ => return None,
            }
        }
        // No holes, unknown dictionary providers, effects, content reads,
        // closure environments, foreign calls or unchecked partial operations.
        _ => return None,
    })
}

struct TotalProducer<'a> {
    pending: &'a std::collections::BTreeMap<String, crate::total::PendingDefinition>,
    instances: &'a [crate::core::InstanceDef],
    primitives: std::collections::BTreeMap<String, crate::total::Op>,
    graph: crate::total::CheckedGraph,
    visiting: std::collections::BTreeSet<String>,
    refused: std::collections::BTreeSet<String>,
}
impl TotalProducer<'_> {
    #[crate::grows_stack]
    fn definition(&mut self, identity: &str) -> Option<()> {
        use crate::total::Expr;
        if self.graph.get(identity).is_some() { return Some(()) }
        if self.refused.contains(identity) || !self.visiting.insert(identity.to_string()) { return None }
        let candidate = if let Some(pending) = self.pending.get(identity).cloned() {
            self.expression(&pending.body).map(|body| (pending.identity, pending.parameters, pending.result, body))
        } else if let Some(operation) = self.primitives.get(identity) {
            let parameters = operation.signature().0.to_vec();
            let arguments = (0..parameters.len()).map(Expr::Local).collect();
            Some((identity.to_string(), parameters, operation.signature().1, Expr::Primitive(*operation, arguments)))
        } else { None };
        self.visiting.remove(identity);
        if let Some((identity, parameters, result, body)) = candidate {
            if self.graph.infer(&body, &parameters).ok() == Some(result) && self.graph.define(identity.clone(), parameters, body).is_ok() { return Some(()) }
        }
        self.refused.insert(identity.to_string()); None
    }
    #[crate::grows_stack]
    fn expression(&mut self, expression: &crate::total::PendingExpr) -> Option<crate::total::Expr> {
        use crate::total::{PendingExpr as P, Expr as E};
        Some(match expression {
            P::Local(slot) => E::Local(*slot),
            P::Number(sort, decimal) => E::Number { sort: *sort, decimal: decimal.clone() },
            P::Bool(value) => E::Bool(*value),
            P::Primitive(op, arguments) => E::Primitive(*op, self.arguments(arguments)?),
            P::Call(target, arguments) => {
                if let Some(&op) = self.primitives.get(target) {
                    if arguments.len() == op.signature().0.len() {
                        return Some(E::Primitive(op, self.arguments(arguments)?));
                    }
                }
                self.definition(target)?;
                E::Call { target: target.clone(), arguments: self.arguments(arguments)? }
            }
            P::Selected { dictionary, slot, arguments } => {
                let instance = self.instances.iter().find(|instance| instance.id.0 == *dictionary)?;
                if instance.tparams != 0 || instance.subdict_count != 0 { return None }
                let target = instance.methods.get(*slot)?.0.clone();
                self.definition(&target)?;
                E::Call { target: target.to_string(), arguments: self.arguments(arguments)? }
            }
            P::Let(value, body) => E::Let { value: Box::new(self.expression(value)?), body: Box::new(self.expression(body)?) },
            P::If(condition, yes, no) => E::If { condition: Box::new(self.expression(condition)?), yes: Box::new(self.expression(yes)?), no: Box::new(self.expression(no)?) },
        })
    }
    #[crate::grows_stack]
    fn arguments(&mut self, arguments: &[crate::total::PendingExpr]) -> Option<Vec<crate::total::Expr>> {
        arguments.iter().map(|argument| self.expression(argument)).collect()
    }
}

impl Checker {
    fn interface_method_bodies(&self, instance: &InstanceInfo, definition: &InstanceDef) -> Vec<crate::interface::InstanceMethodBody> {
        if instance.base || !instance.params.is_empty() || !instance.ctx.is_empty() || !instance.method_contracts.is_empty() { return Vec::new(); }
        if definition.tparams != 0 || definition.subdict_count != 0 { return Vec::new(); }
        definition.methods.iter().enumerate().filter_map(|(slot, implementation)| {
            if *definition.own.get(slot)? != 0 { return None; }
            let scheme = self.interface_method_schemes.get(implementation)?;
            if !scheme.params.is_empty() || !scheme.idx_params.is_empty() || !scheme.val_params.is_empty()
                || !scheme.prop_params.is_empty() || !scheme.evidence_params.is_empty() || !scheme.region_params.is_empty()
                || !scheme.row_params.is_empty() || !scheme.ctx.is_empty() || !scheme.obligs.is_empty() { return None; }
            let graph = self.interface_checked_bodies.as_ref()?;
            let actual = graph.get(&implementation.0)?;
            let mut ty = &scheme.ty; let mut parameters = Vec::new();
            while let Ty::Fun(domain, _, row, result) = ty {
                if !row.is_pure() { return None; }
                parameters.push(plain_total_sort(domain)?); ty = result;
            }
            if parameters != actual.parameters || plain_total_sort(ty)? != actual.result { return None; }
            let declaration = render_scheme(scheme);
            if declaration != crate::interface::total_declaration(actual) { return None; }
            Some(crate::interface::InstanceMethodBody {
                slot: slot as u64, implementation: implementation.0.to_string(),
                resolved: crate::interface::ResolvedScheme {
                    scheme: declaration,
                    nominals: Vec::new(),
                    measures: Vec::new(),
                    quantifiers: Vec::new(),
                },
                total_body: graph.closure([implementation.0.as_str()]).ok()?,
            })
        }).collect()
    }

    fn interface_keyed_ordering(
        &self,
        value: &ValueInfo,
        resolved: &crate::interface::ResolvedScheme,
    ) -> Option<crate::interface::KeyedOrderingBody> {
        let scheme = &value.scheme;
        let [input, key] = scheme.params.as_slice() else { return None };
        let [(_, order)] = scheme.ctx.as_slice() else { return None };
        let input = Ty::Param(input.clone().into());
        let key = Ty::Param(key.clone().into());
        if order.class != crate::known::ORD || order.args.as_slice() != std::slice::from_ref(&key)
            || !scheme.con_params.is_empty() || !scheme.idx_params.is_empty() || !scheme.val_params.is_empty()
            || !scheme.prop_params.is_empty() || !scheme.evidence_params.is_empty() || !scheme.region_params.is_empty()
            || !scheme.row_params.is_empty() || !scheme.obligs.is_empty()
        {
            return None;
        }
        let (project, rest) = ordering_arrow(&scheme.ty)?;
        let (domain, codomain) = ordering_arrow(project)?;
        let (first, rest) = ordering_arrow(rest)?;
        let (second, result) = ordering_arrow(rest)?;
        // The checked result and the portable declaration both name the
        // base `Ordering` by its nominal identity.
        if domain != &input || codomain != &key || first != &input || second != &input
            || !matches!(result, Ty::Adt(name, args) if name == crate::known::ORDERING && args.is_empty())
            || !resolved.nominals.iter().any(|nominal| nominal.kind == "data" && nominal.identity == crate::known::ORDERING)
        {
            return None;
        }
        let (less_slot, greater_slot) = self.checked_ordering_helper(&fn_id(&value.module, &value.name))?;
        Some(crate::interface::KeyedOrderingBody {
            less_slot: less_slot as u64,
            greater_slot: greater_slot as u64,
        })
    }

    #[crate::grows_stack]
    fn interface_value_body(&self, value: &ValueInfo) -> Option<crate::total::CheckedGraph> {
        let scheme = &value.scheme;
        if !scheme.params.is_empty() || !scheme.idx_params.is_empty() || !scheme.val_params.is_empty()
            || !scheme.prop_params.is_empty() || !scheme.region_params.is_empty() || !scheme.row_params.is_empty()
            || !scheme.ctx.is_empty() || !scheme.obligs.is_empty() { return None }
        self.resolved_interface_scheme(&value.module, &value.name)?;
        let identity = fn_id(&value.module, &value.name).0;
        let graph = self.interface_checked_bodies.as_ref()?;
        let definition = graph.get(&identity)?;
        let mut ty = &scheme.ty;
        let mut parameters = Vec::new();
        while let Ty::Fun(domain, _, row, result) = ty {
            if !row.is_pure() { return None }
            // Refinement domains, Pi binders and hidden proof/dictionary
            // contexts must never disappear through a base-sort projection.
            parameters.push(plain_total_sort(domain)?);
            ty = result;
        }
        if parameters != definition.parameters { return None }
        if let Some(sort) = plain_total_sort(ty) {
            if sort != definition.result { return None }
        } else {
            let view = self.refine_view(ty)?;
            let base = view.base?;
            let sort = plain_total_sort(&base)?;
            if !matches!(sort, crate::total::Sort::Nat | crate::total::Sort::Int | crate::total::Sort::I64)
                || sort != definition.result || !literal_result_predicate(&view.pred, &view.binder) { return None }
            // This mirrors the independent consumer's supported finite
            // envelope tier. More general refinements retain their scheme
            // without advertising executable index authority.
            let mut fuel = 4096;
            if !finite_total_result(graph, &definition.body, &vec![false; parameters.len()], &mut fuel) { return None }
        }
        graph.closure([identity.as_str()]).ok()
    }
}
fn plain_total_sort(ty: &Ty) -> Option<crate::total::Sort> {
    use crate::total::Sort;
    Some(match ty { Ty::Nat => Sort::Nat, Ty::Int => Sort::Int, Ty::Bool => Sort::Bool,
        Ty::Bytes => Sort::Bytes, Ty::Prim(Scalar::I64) => Sort::I64, _ => return None })
}
#[crate::grows_stack]
fn literal_result_predicate(predicate: &PTerm, binder: &str) -> bool {
    fn atom(term: &ITerm, binder: &str) -> bool { matches!(term, ITerm::Num(_)) || matches!(term, ITerm::Var(name) if name == binder) }
    match predicate {
        PTerm::Cmp(op, a, b) => *op != IdxCmp::Ne && atom(a, binder) && atom(b, binder),
        PTerm::Eq(a, b) => atom(a, binder) && atom(b, binder),
        PTerm::And(a, b) => literal_result_predicate(a, binder) && literal_result_predicate(b, binder),
        _ => false,
    }
}
#[crate::grows_stack]
fn finite_total_result(graph: &crate::total::CheckedGraph, expression: &crate::total::Expr, scope: &[bool], fuel: &mut usize) -> bool {
    use crate::total::Expr;
    if *fuel == 0 { return false }
    *fuel -= 1;
    match expression {
        Expr::Number { .. } => true,
        Expr::Local(slot) => scope.get(*slot).copied().unwrap_or(false),
        Expr::If { yes, no, .. } => finite_total_result(graph, yes, scope, fuel) && finite_total_result(graph, no, scope, fuel),
        Expr::Let { value, body } => {
            let value = finite_total_result(graph, value, scope, fuel);
            let mut nested = scope.to_vec(); nested.push(value);
            finite_total_result(graph, body, &nested, fuel)
        }
        Expr::Call { target, arguments } => {
            let actual = arguments.iter().map(|argument| finite_total_result(graph, argument, scope, fuel)).collect::<Vec<_>>();
            graph.get(target).is_some_and(|callee| finite_total_result(graph, &callee.body, &actual, fuel))
        }
        _ => false,
    }
}


#[derive(crate::StackClone)]
#[derive(crate::Snap)]
enum PendingGuardedNat {
    Argument(usize),
    Subtract(Box<PendingGuardedNat>, Box<PendingGuardedNat>),
    Call(String, Vec<PendingGuardedNat>),
}
#[crate::grows_stack]
fn pending_guarded_nat(body: &ECore, scope: &[(LocalId, usize)]) -> Option<PendingGuardedNat> {
    use PendingGuardedNat as P;
    Some(match body {
        ECore::Var(id) => P::Argument(scope.iter().rev().find(|(bound, _)| bound == id)?.1),
        ECore::Let(id, value, body) => {
            // Only a pure parameter alias can disappear from a strict let;
            // a discarded partial computation must never be erased here.
            let ECore::Var(original) = &**value else { return None };
            let slot = scope.iter().rev().find(|(bound, _)| bound == original)?.1;
            let mut inner = scope.to_vec(); inner.push((*id, slot));
            return pending_guarded_nat(body, &inner);
        }
        ECore::App(function, arguments) => {
            let mut groups = vec![arguments.as_slice()]; let mut head = &**function;
            while let ECore::App(function, arguments) = head { groups.push(arguments.as_slice()); head = function; }
            let mut values = Vec::new();
            for group in groups.into_iter().rev() {
                for value in group { values.push(pending_guarded_nat(value, scope)?); }
            }
            match head {
                ECore::Prim(PrimOp::Nat(NatOp::Sub)) if values.len() == 2 => {
                    let mut values = values.into_iter(); P::Subtract(Box::new(values.next()?), Box::new(values.next()?))
                }
                ECore::Global(identity, actuals) if actuals.is_empty() => P::Call(identity.0.to_string(), values),
                _ => return None,
            }
        }
        _ => return None,
    })
}
impl Checker {
    fn guarded_nat_arity(scheme: &Scheme) -> Option<usize> {
        let mut ty = &scheme.ty; let mut arity = 0usize;
        loop {
            match ty {
                Ty::Fun(domain, _, row, result) | Ty::Pi { dom: domain, eff: row, cod: result, .. } => {
                    if **domain != Ty::Nat || !row.is_pure() { return None }
                    arity += 1; ty = result;
                }
                Ty::Nat => break,
                _ => return None,
            }
        }
        Some(arity)
    }

    fn guarded_nat_body(&self, identity: &GlobalId, scheme: &Scheme) -> Option<crate::interface::GuardedNatBody> {
        let arity = Self::guarded_nat_arity(scheme)?;
        let (count, pending) = self.interface_guarded_bodies.get(identity.0.as_str())?;
        if *count != arity { return None }
        #[crate::grows_stack]
        fn resolve(checker: &Checker, term: &PendingGuardedNat, depth: usize) -> Option<crate::interface::GuardedNatExpr> {
            if depth > 64 { return None }
            use crate::interface::GuardedNatExpr as E;
            Some(match term {
                PendingGuardedNat::Argument(slot) => E::Argument(*slot as u64),
                PendingGuardedNat::Subtract(a, b) => E::Subtract(Box::new(resolve(checker, a, depth + 1)?), Box::new(resolve(checker, b, depth + 1)?)),
                PendingGuardedNat::Call(identity, args) => {
                    let function = checker.fns.iter().find(|f| f.id.0 == *identity)?;
                    if function.prim != Some(PrimOp::Nat(NatOp::Sub)) || function.params.len() != 2 || args.len() != 2 { return None }
                    E::Subtract(Box::new(resolve(checker, &args[0], depth + 1)?), Box::new(resolve(checker, &args[1], depth + 1)?))
                }
            })
        }
        Some(crate::interface::GuardedNatBody { parameters: arity as u64, root: resolve(self, pending, 0)? })
    }
}

impl Checker {
    // A strict Nat result is evaluated once. Its equation comes from the
    // checked primitive/body selected by its actual dictionary, never from
    // the source operator spelling. The ordinary deferred call discharge
    // still checks the call's original, pre-binding evidence snapshot.
    fn checked_nat_let_fact(&self, env: &Env, name: &str, local: LocalId, core: &ECore, ty: &Ty) -> Option<Fact> {
        let core = identity_let_value(core);
        let ty = self.uni.zonk(ty);
        let carrier = self.refine_view(&ty).and_then(|r| r.base).unwrap_or(ty);
        if carrier != Ty::Nat || !matches!(core, ECore::App(..) | ECore::Var(_)) { return None }
        let value = self.checked_nat_reading(env, core, 0)?;
        let mut names = self.term_names(env, &value)?;
        names.push((name.to_owned(), local));
        Some(Fact { prop: PTerm::Cmp(IdxCmp::Eq, Box::new(ITerm::Var(name.to_owned().into())), Box::new(value)), at: self.ev_writes.len(), names, comparisons: Vec::new() })
    }
    #[crate::grows_stack]
    fn checked_nat_reading(&self, env: &Env, core: &ECore, depth: usize) -> Option<ITerm> {
        let core = identity_let_value(core);
        if depth > 64 { return None }
        match core {
            ECore::Var(local) => {
                let (name, _, scheme) = env.locals.iter().rev().find(|(_, id, _)| id == local)?;
                let ty = self.uni.zonk(&scheme.ty);
                let carrier = self.refine_view(&ty).and_then(|r| r.base).unwrap_or(ty);
                if carrier != Ty::Nat || !scheme.params.is_empty() || env.lookup(name)?.0 != *local { return None }
                Some(ITerm::Var(name.clone().into()))
            }
            ECore::ConstBig { nat: true, digits } => Some(ITerm::Num(digits.clone().into())),
            ECore::Lit(id) => {
                let literal = self.literal_pends.get(*id)?;
                if self.uni.zonk(&literal.ty) != Ty::Nat { return None }
                Some(ITerm::Num(literal.value.clone().into()))
            }
            ECore::App(function, arguments) => {
                let mut groups = vec![arguments.as_slice()]; let mut head = &**function;
                while let ECore::App(function, arguments) = head { groups.push(arguments.as_slice()); head = function; }
                let arguments = groups.into_iter().rev().flatten().collect::<Vec<_>>();
                let primitive = match head {
                    ECore::Prim(op) => Some(*op),
                    ECore::Global(id, actuals) if actuals.is_empty() => self.fns.iter().find(|f| f.id == *id).and_then(|f| f.prim),
                    _ => None,
                };
                if matches!(primitive, Some(PrimOp::Bytes(BytesOp::Len | BytesOp::LenI64))) && arguments.len() == 1 {
                    let ECore::Var(local) = arguments[0] else { return None };
                    let (name, _, scheme) = env.locals.iter().rev().find(|(_, id, _)| id == local)?;
                    let ty = self.uni.zonk(&scheme.ty);
                    let carrier = self.refine_view(&ty).and_then(|r| r.base).unwrap_or(ty);
                    if carrier != Ty::Bytes || !scheme.params.is_empty() || env.lookup(name)?.0 != *local { return None }
                    return Some(ITerm::app_fn(BYTE_LENGTH_INDEX, vec![ITerm::Var(name.clone().into())]))
                }
                let values = arguments.into_iter().map(|argument| self.checked_nat_reading(env, argument, depth + 1)).collect::<Option<Vec<_>>>()?;
                if let Some(operation) = primitive { return Self::checked_nat_primitive_reading(operation, &values) }
                if let ECore::Global(identity, actuals) = head {
                    return if actuals.is_empty() { self.checked_nat_function_reading(identity, &values, depth + 1) } else { None }
                }
                let ECore::DictProj(dictionary, slot, _, _) = head else { return None };
                let selected_instance = |id: &GlobalId| self.instance_list.iter().find(|instance|
                    instance.base_id == *id && !instance.base && instance.params.is_empty() && instance.ctx.is_empty());
                let instance = match &**dictionary {
                    ECore::InstDict(id, contexts, types, false) if contexts.is_empty() && types.is_empty() => selected_instance(id)?,
                    ECore::Hole(want) => {
                        let want = self.wants.iter().find(|w| w.id == *want)?;
                        let wanted = self.uni.zonk_class(&want.class);
                        if wanted.args.iter().any(|ty| !self.uni.free_metas(ty).is_empty()) || want.scope.iter().any(|(_, given)| given.class == wanted.class) { return None }
                        if let Some(selected) = &want.solved {
                            let DictExpr::Instance(id, contexts, types) = selected else { return None };
                            if !contexts.is_empty() || !types.is_empty() { return None; }
                            selected_instance(id)?
                        } else {
                            let mut selected = None;
                            for instance in self.instance_list.iter().filter(|i| i.implicit && !i.base && i.target.class == wanted.class) {
                                // General factories need captured-body reconstruction.
                                if !instance.params.is_empty() { return None }
                                let matched = self.uni.with_snapshot_val(|uni| {
                                    self.lattice_match(&instance.target.args, &wanted.args, uni)
                                });
                                if !matched { continue }
                                if !instance.ctx.is_empty() || selected.is_some() { return None }
                                selected = Some(instance);
                            }
                            selected?
                        }
                    }
                    _ => return None,
                };
                let definition = self.instance_defs.iter().find(|d| d.id == instance.base_id && d.tparams == 0 && d.subdict_count == 0)?;
                let implementation = definition.methods.get(*slot)?;
                let Some((_, _, scheme)) = instance.method_contracts.iter().find(|(index, _, _)| index == slot) else {
                    return self.checked_nat_function_reading(implementation, &values, depth + 1)
                };
                let body = self.guarded_nat_body(implementation, scheme)?;
                if body.parameters as usize != values.len() { return None }
                #[crate::grows_stack]
                fn instantiate(expression: &crate::interface::GuardedNatExpr, values: &[ITerm]) -> Option<ITerm> {
                    use crate::interface::GuardedNatExpr as E;
                    Some(match expression {
                        E::Argument(slot) => values.get(*slot as usize)?.clone(),
                        E::Subtract(a, b) => ITerm::Bin(IdxOp::Sub, Box::new(instantiate(a, values)?), Box::new(instantiate(b, values)?)),
                    })
                }
                instantiate(&body.root, &values)
            }
            _ => None,
        }
    }
    fn checked_nat_primitive_reading(operation: PrimOp, values: &[ITerm]) -> Option<ITerm> {
        let [a, b] = values else { return None };
        let operation = match operation { PrimOp::Nat(NatOp::Add) => IdxOp::Add, PrimOp::Nat(NatOp::Sub) => IdxOp::Sub, PrimOp::Nat(NatOp::Mul) => IdxOp::Mul, _ => return None };
        Some(ITerm::Bin(operation, Box::new(a.clone()), Box::new(b.clone())))
    }
    #[crate::grows_stack]
    fn checked_nat_function_reading(&self, identity: &GlobalId, values: &[ITerm], depth: usize) -> Option<ITerm> {
        if depth > 64 { return None }
        if let Some(function) = self.fns.iter().find(|f| f.id == *identity) {
            if let Some(operation) = function.prim {
                if function.params.len() != values.len() { return None }
                return Self::checked_nat_primitive_reading(operation, values)
            }
        }
        if let Some(definition) = self.interface_total_bodies.get(identity.0.as_str()) {
            if definition.result == crate::total::Sort::Nat && definition.parameters.len() == values.len() && definition.parameters.iter().all(|s| *s == crate::total::Sort::Nat) {
                if let Some(reading) = self.checked_nat_pending_reading(&definition.body, values, depth + 1) { return Some(reading) }
            }
        }
        // This is an equation about the original strict call's successful
        // result, not a reduction, termination proof or permission to replay
        // arbitrary "pure" code. Retain the checked callee and arguments only
        // when its existing closed body has fixed functional semantics.
        self.checked_nat_functional_call(identity, values.len(), &mut Vec::new(), &mut Vec::new(), &mut 4096)
            .then(|| ITerm::app_fn(identity.0.clone(), values.to_vec()))
    }
    fn checked_nat_functional_primitive(operation: PrimOp) -> bool {
        matches!(operation,
            PrimOp::Nat(_) | PrimOp::Int(_) | PrimOp::Cmp { .. }
            | PrimOp::EqBool | PrimOp::NeBool | PrimOp::NotBool | PrimOp::AndBool | PrimOp::OrBool
            | PrimOp::Bound { .. } | PrimOp::CharToU32
            | PrimOp::Arith { mode: ArithMode::Wrapping | ArithMode::Saturating, .. }
            | PrimOp::Neg { mode: ArithMode::Wrapping | ArithMode::Saturating, .. }
            | PrimOp::Shift { checked: false, .. } | PrimOp::Rotate { .. }
            | PrimOp::Bit { .. } | PrimOp::BitNot { .. } | PrimOp::BitScan { .. }
            | PrimOp::Conv { mode: crate::core::ConvMode::Total | crate::core::ConvMode::Wrapping | crate::core::ConvMode::Saturating, .. })
    }

    fn checked_nat_functional_plan(&self, unit: &str, arity: usize) -> bool {
        let mut plans = self.prims.iter().filter(|plan| plan.unit == unit);
        let Some(plan) = plans.next() else { return false };
        plans.next().is_none() && plan.args.len() == arity
            && (prim_plan_cmp_op(plan).is_some() || prim_plan_is_value_preserving_cast(plan))
    }

    #[crate::grows_stack]
    fn checked_nat_functional_call<'a>(
        &'a self, identity: &'a GlobalId, arity: usize,
        aliases: &mut Vec<(LocalId, &'a ECore)>, visiting: &mut Vec<&'a GlobalId>, fuel: &mut usize,
    ) -> bool {
        let Some(remaining) = fuel.checked_sub(1) else { return false };
        *fuel = remaining;
        if visiting.len() >= 64 { return false }
        let function = self.fns.iter().find(|f| f.id == *identity);
        if function.is_none() {
            return match self.registered_source_primitive(identity).map(|value| &value.kind) {
                Some(ValueKind::Prim(operation)) => operation.arity() == arity && Self::checked_nat_functional_primitive(*operation),
                Some(ValueKind::PrimDecl { unit, arity: declared, .. }) => *declared == arity && self.checked_nat_functional_plan(unit, arity),
                _ => false,
            };
        }
        let function = function.unwrap();
        if function.params.len() != arity { return false }
        if let Some(operation) = function.prim { return Self::checked_nat_functional_primitive(operation) }
        if function.meta.prim_body {
            return self.checked_nat_functional_plan(&identity.0, arity);
        }
        let Some((parameters, body)) = self.erasure_bodies.get(identity) else { return false };
        if parameters.len() != arity || self.erasure_type_params.get(identity).is_none_or(|types| !types.is_empty())
            || parameters.iter().any(|parameter| {
                let Some(ty) = self.local_tys.get(parameter) else { return true };
                let ty = self.uni.zonk(ty);
                let carrier = self.refine_base(&ty).unwrap_or(ty);
                !matches!(carrier, Ty::Nat | Ty::Int | Ty::Bool | Ty::Prim(_))
            }) { return false }
        // Scalar parameters cannot smuggle a new dictionary or callback into
        // a recursive invocation. A backedge only ends graph traversal: every
        // ancestor still checks all its remaining branches and callees.
        if visiting.contains(&identity) { return true }
        visiting.push(identity);
        let result = self.checked_nat_functional_expr(body, aliases, visiting, fuel);
        visiting.pop();
        result
    }

    #[crate::grows_stack]
    fn checked_nat_functional_expr<'a>(
        &'a self, expression: &'a ECore, aliases: &mut Vec<(LocalId, &'a ECore)>,
        visiting: &mut Vec<&'a GlobalId>, fuel: &mut usize,
    ) -> bool {
        let Some(remaining) = fuel.checked_sub(1) else { return false };
        *fuel = remaining;
        match expression {
            ECore::Int(_) | ECore::Wide(_) | ECore::ConstBig { .. } | ECore::Bool(_)
            | ECore::Unit | ECore::Var(_) | ECore::Fault => true,
            ECore::Global(identity, actuals) if actuals.is_empty() =>
                self.checked_nat_functional_call(identity, 0, aliases, visiting, fuel),
            ECore::Let(local, value, body) => {
                if !self.checked_nat_functional_expr(value, aliases, visiting, fuel) { return false }
                aliases.push((*local, value));
                let result = self.checked_nat_functional_expr(body, aliases, visiting, fuel);
                aliases.pop();
                result
            }
            ECore::If(condition, yes, no) =>
                self.checked_nat_functional_expr(condition, aliases, visiting, fuel)
                    && self.checked_nat_functional_expr(&yes.body, aliases, visiting, fuel)
                    && self.checked_nat_functional_expr(&no.body, aliases, visiting, fuel),
            ECore::Case { scrut, alts } =>
                self.checked_nat_functional_expr(scrut, aliases, visiting, fuel)
                    && alts.iter().all(|alt| self.checked_nat_functional_expr(&alt.body, aliases, visiting, fuel)),
            ECore::InstDict(identity, contexts, actuals, _) if contexts.is_empty() && actuals.is_empty() =>
                self.instance_defs.iter().any(|instance| instance.id == *identity && instance.tparams == 0 && instance.subdict_count == 0),
            ECore::App(function, arguments) => {
                let mut arity = 0;
                let mut head = &**function;
                let mut group = arguments.as_slice();
                loop {
                    if !group.iter().all(|arg| self.checked_nat_functional_expr(arg, aliases, visiting, fuel)) { return false }
                    arity += group.len();
                    match head {
                        ECore::App(function, arguments) => { head = function; group = arguments; }
                        _ => break,
                    }
                }
                match head {
                    ECore::Prim(operation) => operation.arity() == arity && Self::checked_nat_functional_primitive(*operation),
                    ECore::Global(identity, actuals) if actuals.is_empty() =>
                        self.checked_nat_functional_call(identity, arity, aliases, visiting, fuel),
                    ECore::DictProj(dictionary, slot, _, _) => {
                        let mut dictionary = &**dictionary;
                        while let ECore::Var(local) = dictionary {
                            let Some(remaining) = fuel.checked_sub(1) else { return false };
                            *fuel = remaining;
                            let Some((_, value)) = aliases.iter().rev().find(|(bound, _)| bound == local) else { return false };
                            dictionary = value;
                        }
                        let ECore::InstDict(identity, contexts, actuals, _) = dictionary else { return false };
                        if !contexts.is_empty() || !actuals.is_empty() { return false }
                        self.closed_comparison_method(identity, *slot).is_some_and(|implementation|
                            self.checked_nat_functional_call(implementation, arity, aliases, visiting, fuel))
                    }
                    _ => false,
                }
            }
            // In particular, no foreign/callback, memory, address, memo,
            // quotation or unresolved node inherits functional authority.
            _ => false,
        }
    }
    #[crate::grows_stack]
    fn checked_nat_pending_reading(&self, body: &crate::total::PendingExpr, values: &[ITerm], depth: usize) -> Option<ITerm> {
        use crate::total::{PendingExpr as P, Op, Sort};
        if depth > 64 { return None }
        Some(match body {
            P::Local(slot) => values.get(*slot)?.clone(),
            P::Number(Sort::Nat, number) => ITerm::Num(number.clone().into()),
            P::Primitive(operation, arguments) => {
                let operation = match operation { Op::NatAdd => PrimOp::Nat(NatOp::Add), Op::NatMul => PrimOp::Nat(NatOp::Mul), _ => return None };
                let arguments = arguments.iter().map(|argument| self.checked_nat_pending_reading(argument, values, depth + 1)).collect::<Option<Vec<_>>>()?;
                Self::checked_nat_primitive_reading(operation, &arguments)?
            }
            P::Call(identity, arguments) => {
                let arguments = arguments.iter().map(|argument| self.checked_nat_pending_reading(argument, values, depth + 1)).collect::<Option<Vec<_>>>()?;
                self.checked_nat_function_reading(&GlobalId(identity.clone().into()), &arguments, depth + 1)?
            }
            P::Selected { dictionary, slot, arguments } => {
                let definition = self.instance_defs.iter().find(|d| d.id.0 == *dictionary && d.tparams == 0 && d.subdict_count == 0)?;
                let implementation = definition.methods.get(*slot)?;
                let arguments = arguments.iter().map(|argument| self.checked_nat_pending_reading(argument, values, depth + 1)).collect::<Option<Vec<_>>>()?;
                self.checked_nat_function_reading(implementation, &arguments, depth + 1)?
            }
            P::Let(value, body) => {
                let value = self.checked_nat_pending_reading(value, values, depth + 1)?;
                let mut nested = values.to_vec(); nested.push(value);
                self.checked_nat_pending_reading(body, &nested, depth + 1)?
            }
            _ => return None,
        })
    }

}
