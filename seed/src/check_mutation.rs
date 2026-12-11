// Included at checker scope. Mutation sites are retained checked elaborations;
// source syntax is only the final projection used by the ordinary recheck.

#[derive(Clone)]
#[derive(crate::Snap)]
struct MutationSite {
    core: ECore,
    ty: Ty,
    env: Env,
    source: ast::Term,
    global: Option<GlobalId>,
}

#[derive(Clone)]
#[derive(crate::Snap)]
struct MutationLaw {
    identity: String,
    carrier: Ty,
    operator: GlobalId,
}

#[derive(Default)]
struct MutationArena {
    globals: Vec<(GlobalId, Ty, ast::Term)>,
    opaque: Vec<usize>,
    quoted: bool,
}

fn mutation_ctor(name: &str, fields: Vec<ECore>) -> ECore {
    app_spine(ECore::Ctor(GlobalId(format!("effect/test/mutate.{name}").into()), Vec::new()), fields)
}
fn mutation_nat(n: usize) -> ECore {
    ECore::ConstBig { nat: true, digits: n.to_string() }
}
fn mutation_list(items: Vec<ECore>) -> ECore {
    items.into_iter().rev().fold(ECore::Ctor(GlobalId("data/core.Nil".into()), Vec::new()), |tail, head|
        app_spine(ECore::Ctor(GlobalId("data/core.Cons".into()), Vec::new()), vec![head, tail]))
}
fn mutation_fields<'a>(value: &'a Value, name: &str, count: usize) -> Result<&'a [Value]> {
    match value {
        Value::Adt { ctor, fields, .. } if ctor == &format!("effect/test/mutate.{name}") && fields.len() == count => Ok(fields),
        _ => Err(Error::plain(format!("mutation plugin returned malformed `{name}`"))),
    }
}
fn mutation_index(value: &Value) -> Result<usize> {
    match value {
        Value::Big { nat: true, digits } => digits.parse().map_err(|_| Error::plain("mutation handle is out of range")),
        _ => Err(Error::plain("mutation handle is not a Nat")),
    }
}
fn mutation_string(value: &Value) -> Result<String> {
    match value {
        Value::Str(text) => Ok(text.clone()),
        Value::Adt { fields, .. } if fields.len() == 1 => match &fields[0] {
            Value::Bytes(bytes) => String::from_utf8(bytes.borrow().clone()).map_err(|_| Error::plain("mutation string is not UTF-8")),
            _ => Err(Error::plain("mutation string has no native byte payload")),
        },
        _ => Err(Error::plain("mutation plugin returned a non-string label")),
    }
}
fn mutation_values(value: &Value) -> Result<Vec<&Value>> {
    let mut out = Vec::new();
    let mut tail = value;
    loop {
        match tail {
            Value::Adt { ctor, fields, .. } if ctor == "data/core.Nil" && fields.is_empty() => return Ok(out),
            Value::Adt { ctor, fields, .. } if ctor == "data/core.Cons" && fields.len() == 2 => {
                out.push(&fields[0]); tail = &fields[1];
            }
            _ => return Err(Error::plain("mutation plugin returned an improper native list")),
        }
    }
}
fn mutation_symbol(value: &Value) -> Result<String> {
    mutation_string(&mutation_fields(value, "MkCoreSymbol", 1)?[0])
}


#[crate::grows_stack]
fn mutation_closed(core: &ECore) -> bool {
    match identity_let_value(core) {
        ECore::Int(_) | ECore::Wide(_) | ECore::ConstBig { .. } | ECore::Bool(_) | ECore::Unit
        | ECore::Global(..) | ECore::Ctor(..) | ECore::Prim(_) => true,
        ECore::App(head, arguments) => mutation_closed(head) && arguments.iter().all(mutation_closed),
        ECore::DictProj(dictionary, _, _, _) => mutation_closed(dictionary),
        ECore::InstDict(_, arguments, _, _) => arguments.iter().all(mutation_closed),
        ECore::If(condition, yes, no) => mutation_closed(condition) && mutation_closed(&yes.body) && mutation_closed(&no.body),
        _ => false,
    }
}
impl Checker {
    fn capture_mutation_site(&mut self, env: &Env, source: &ast::Term, core: &ECore, ty: &Ty) {
        let Some((target, sites)) = &mut self.mutation_capture else { return };
        if self.checking_definitions.last() != Some(target) { return; }
        let global = sites.iter().rev().find(|site| site.source.span() == source.span()
            && std::mem::discriminant(&site.source) == std::mem::discriminant(source)).and_then(|site| site.global.clone());
        sites.push(MutationSite { core: core.clone(), ty: ty.clone(), env: env.clone(), source: source.clone(), global });
    }

    fn capture_mutation_global(&mut self, env: &Env, source: &ast::Term, core: &ECore, ty: &Ty, global: GlobalId) {
        if !self.mutation_capture.as_ref().is_some_and(|(target, _)| self.checking_definitions.last() == Some(target)) { return; }
        if !matches!(core, ECore::Prim(_) | ECore::Global(..) | ECore::Ctor(..)) { return; }
        self.capture_mutation_site(env, source, core, ty);
        if let Some((_, sites)) = &mut self.mutation_capture {
            if let Some(site) = sites.last_mut() { site.global = Some(global); }
        }
    }

    #[crate::grows_stack]
    fn infer_mutation_quote(&mut self, env: &mut Env, arguments: &[ast::Term], span: &ast::Span) -> Result<(ECore, Ty)> {
        if arguments.len() != 1 { return Err(Error::at(*span, "core-value requires one checked expression")); }
        let saved_capture = self.mutation_capture.take();
        let saved_perf = std::mem::take(&mut self.perf);
        let saved_record = self.record_quote_bindings;
        self.record_quote_bindings = true;
        let inferred = self.infer(&mut env.clone(), &arguments[0]);
        self.record_quote_bindings = saved_record;
        self.perf = saved_perf;
        self.mutation_capture = saved_capture;
        let (core, ty) = inferred?;
        if !mutation_closed(&core) {
            return Err(Error::at(*span, "core-value requires a supported closed checked operand; runtime or plugin-local identities cannot escape"));
        }
        let global = match &arguments[0] {
            ast::Term::Var(path) if env.lookup_name(&path.name).is_none() => {
                let value = self.resolve_var(path, *span)?; Some(fn_id(&value.module, &value.name))
            }
            _ => self.mutation_selected_global(&core),
        };
        let site = MutationSite { core, ty: self.uni.zonk(&ty), env: env.clone(), source: arguments[0].clone(), global };
        let mut arena = MutationArena { quoted: true, ..MutationArena::default() };
        let reflected = self.mutation_lift(&site, std::slice::from_ref(&site), &mut arena, 0)?;
        Ok((reflected, Ty::Adt("effect/test/mutate.CoreExpr".into(), Vec::new())))
    }

    #[crate::grows_stack]
    fn mutation_type(&self, ty: &Ty, arena: &mut MutationArena) -> ECore {
        let ty = self.uni.zonk(ty);
        if ty == Ty::Bool { return mutation_ctor("CTBool", Vec::new()); }
        if let Ty::Fun(domain, multiplicity, effects, result) = &ty {
            if *multiplicity == default_mult(domain) {
                let domain = self.mutation_type(domain, arena);
                let result = self.mutation_type(result, arena);
                let handle = self.mutation_type_handle(Ty::Thunk { eff: effects.clone(), inner: Box::new(Ty::Unit) });
                return mutation_ctor("CTFunction", vec![domain, mutation_ctor("CTOpaque", vec![mutation_nat(handle)]), result]);
            }
        }
        if matches!(ty, Ty::Param(_)) {
            return mutation_ctor("CTVariable", vec![mutation_nat(self.mutation_type_handle(ty))]);
        }
        let nominal = match &ty {
            Ty::Int => Some(("Int".to_string(), Vec::new())),
            Ty::Nat => Some(("Nat".to_string(), Vec::new())),
            Ty::Unit => Some(("Unit".to_string(), Vec::new())),
            Ty::Prim(scalar) => Some((scalar.name().to_string(), Vec::new())),
            Ty::Adt(name, args) => Some((name.to_string(), args.clone())),
            _ => None,
        };
        if let Some((name, args)) = nominal {
            let symbol = mutation_ctor("MkCoreSymbol", vec![self.string_const(&name)]);
            let args = args.iter().map(|ty| self.mutation_type(ty, arena)).collect();
            return mutation_ctor("CTNominal", vec![symbol, mutation_list(args)]);
        }
        if let Ty::Tuple(types) = &ty {
            let types = types.iter().map(|ty| self.mutation_type(ty, arena)).collect();
            return mutation_ctor("CTTuple", vec![mutation_list(types)]);
        }
        // Multiplicities, dependent binders, effect rows and rigid variables
        // retain their full checked identity rather than a lossy encoding.
        let index = self.mutation_type_handle(ty);
        mutation_ctor("CTOpaque", vec![mutation_nat(index)])
    }

    fn mutation_type_handle(&self, ty: Ty) -> usize {
        let ty = self.uni.zonk(&ty);
        let mut handles = self.mutation_type_handles.borrow_mut();
        handles.iter().position(|known| self.uni.zonk(known) == ty).unwrap_or_else(|| {
            handles.push(ty); handles.len() - 1
        })
    }

    #[crate::grows_stack]
    fn mutation_decode_type(&self, value: &Value, arena: &MutationArena) -> Result<Ty> {
        if mutation_fields(value, "CTBool", 0).is_ok() { return Ok(Ty::Bool); }
        if let Ok(fields) = mutation_fields(value, "CTFunction", 3) {
            let domain = self.mutation_decode_type(&fields[0], arena)?;
            let retained = mutation_fields(&fields[1], "CTOpaque", 1)?;
            let handle = mutation_index(&retained[0])?;
            let row = self.mutation_type_handles.borrow().get(handle).map(|ty| self.uni.zonk(ty)).ok_or_else(|| Error::plain("plugin invented an effect handle"))?;
            let Ty::Thunk { eff: effects, inner } = row else { return Err(Error::plain("plugin supplied a type handle in an effect-row position")) };
            if *inner != Ty::Unit { return Err(Error::plain("plugin supplied a non-effect handle in an effect-row position")); }
            let result = self.mutation_decode_type(&fields[2], arena)?;
            let multiplicity = default_mult(&domain);
            return Ok(Ty::Fun(Box::new(domain), multiplicity, effects, Box::new(result)));
        }
        if let Ok(fields) = mutation_fields(value, "CTOpaque", 1) {
            return self.mutation_type_handles.borrow().get(mutation_index(&fields[0])?).map(|ty| self.uni.zonk(ty)).ok_or_else(|| Error::plain("plugin invented an opaque type handle"));
        }
        if let Ok(fields) = mutation_fields(value, "CTVariable", 1) {
            let variable = self.mutation_type_handles.borrow().get(mutation_index(&fields[0])?).map(|ty| self.uni.zonk(ty)).ok_or_else(|| Error::plain("plugin invented a type-variable handle"))?;
            if !matches!(variable, Ty::Param(_)) { return Err(Error::plain("plugin supplied a non-variable type handle")); }
            return Ok(variable);
        }
        if let Ok(fields) = mutation_fields(value, "CTTuple", 1) {
            return Ok(Ty::Tuple(mutation_values(&fields[0])?.into_iter().map(|v| self.mutation_decode_type(v, arena)).collect::<Result<_>>()?));
        }
        let fields = mutation_fields(value, "CTNominal", 2)?;
        let name = mutation_symbol(&fields[0])?;
        let args = mutation_values(&fields[1])?.into_iter().map(|v| self.mutation_decode_type(v, arena)).collect::<Result<Vec<_>>>()?;
        let builtin = match name.as_str() {
            "Int" => Some(Ty::Int), "Nat" => Some(Ty::Nat),
            "Unit" => Some(Ty::Unit), _ => None,
        };
        if let Some(ty) = builtin {
            if !args.is_empty() { return Err(Error::plain("plugin applied a scalar type to arguments")); }
            return Ok(ty);
        }
        if let Some(scalar) = Scalar::ALL.into_iter().find(|scalar| scalar.name() == name) {
            if !args.is_empty() { return Err(Error::plain("plugin applied a scalar type to arguments")); }
            return Ok(Ty::Prim(scalar));
        }
        let known = self.known_type(&name).filter(|kind| kind.identity == name && kind.arity == args.len());
        if known.is_none() { return Err(Error::plain(format!("plugin invented nominal type or changed its checked arity: `{name}`"))); }
        Ok(Ty::Adt(name.into(), args))
    }

    fn mutation_same_core(&self, left: &ECore, right: &ECore) -> bool {
        #[crate::grows_stack]
        fn same(left: &ECore, right: &ECore, depth: usize) -> bool {
            if depth > 256 { return false; }
            let (left, right) = (identity_let_value(left), identity_let_value(right));
            match (left, right) {
                (ECore::Int(a), ECore::Int(b)) => a == b,
                (ECore::Wide(a), ECore::Wide(b)) => a == b,
                (ECore::ConstBig { nat: a, digits: x }, ECore::ConstBig { nat: b, digits: y }) => a == b && x == y,
                (ECore::Bool(a), ECore::Bool(b)) => a == b,
                (ECore::Unit, ECore::Unit) => true,
                (ECore::Var(a), ECore::Var(b)) => a == b,
                (ECore::Global(a, x), ECore::Global(b, y)) | (ECore::Ctor(a, x), ECore::Ctor(b, y)) => a == b && x == y,
                (ECore::Prim(a), ECore::Prim(b)) => a == b,
                (ECore::InstDict(a, xs, ts, x), ECore::InstDict(b, ys, us, y)) => a == b && ts == us && x == y && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| same(x, y, depth + 1)),
                (ECore::DictProj(a, x, _, t), ECore::DictProj(b, y, _, u)) => x == y && t == u && same(a, b, depth + 1),
                (ECore::App(a, xs), ECore::App(b, ys)) => xs.len() == ys.len() && same(a, b, depth + 1) && xs.iter().zip(ys).all(|(x, y)| same(x, y, depth + 1)),
                (ECore::If(a, x, y), ECore::If(b, u, v)) => x.weight == u.weight && y.weight == v.weight && same(a, b, depth + 1) && same(&x.body, &u.body, depth + 1) && same(&y.body, &v.body, depth + 1),
                _ => false,
            }
        }
        same(left, right, 0)
    }

    #[crate::grows_stack]
    fn mutation_selected_global(&self, core: &ECore) -> Option<GlobalId> {
        match identity_let_value(core) {
            ECore::Global(id, _) | ECore::Ctor(id, _) => Some(id.clone()),
            ECore::App(head, arguments) if arguments.is_empty() => self.mutation_selected_global(head),
            ECore::DictProj(dictionary, slot, _, _) => match &**dictionary {
                ECore::InstDict(id, arguments, _, _) if arguments.is_empty() => self.instance_defs.iter().find(|inst| &inst.id == id)
                    .and_then(|inst| inst.methods.get(*slot)).cloned(),
                _ => None,
            },
            _ => None,
        }
    }

    fn mutation_global_source(&self, id: &GlobalId, span: ast::Span) -> Result<ast::Term> {
        let (module, name) = id.0.rsplit_once('.').ok_or_else(|| Error::at(span, "checked mutation global has no defining module"))?;
        let value = self.qualified.get(&(module.into(), name.into())).ok_or_else(|| Error::at(span, "mutation global has no source-level binding"))?;
        let name = ast::Name::new(&value.name, span);
        name.record_binding(ast::RefKind::Value, &value.module, &value.name);
        if matches!(value.kind, ValueKind::Ctor { .. } | ValueKind::BoolLit(_)) {
            Ok(ast::Term::Con(ast::ConPath { segments: vec![name] }))
        } else {
            Ok(ast::Term::Var(ast::VarPath { quals: Vec::new(), name }))
        }
    }

    #[crate::grows_stack]
    fn mutation_lift(&self, site: &MutationSite, sites: &[MutationSite], arena: &mut MutationArena, depth: usize) -> Result<ECore> {
        if depth > 256 { return Err(Error::at(site.source.span(), "typed mutation expression exceeds its depth budget")); }
        let ty = self.mutation_type(&site.ty, arena);
        if !self.mutation_pure(&site.core, sites, 0)
            && !matches!(identity_let_value(&site.core), ECore::If(condition, _, _) if self.mutation_pure(condition, sites, 0))
        { return self.mutation_opaque(site, arena); }
        if let Some(id) = site.global.clone().or_else(|| self.mutation_selected_global(&site.core)) {
            arena.globals.push((id.clone(), site.ty.clone(), site.source.clone()));
            return Ok(mutation_ctor("CGlobal", vec![ty, mutation_ctor("MkCoreSymbol", vec![self.string_const(&id.0)])]));
        }
        // Checked call provenance names the result with an identity let.
        // Read its actual value without changing the retained checked tree.
        match identity_let_value(&site.core) {
            ECore::Var(local) => Ok(mutation_ctor("CLocal", vec![ty, mutation_nat(local.0)])),
            ECore::Int(word) => match self.mutation_integer_digits(&site.ty, *word) {
                Some(digits) => Ok(mutation_ctor("CInt", vec![ty, ECore::ConstBig { nat: false, digits }])),
                None => self.mutation_opaque(site, arena),
            },
            ECore::ConstBig { digits, .. } => Ok(mutation_ctor("CInt", vec![ty, ECore::ConstBig { nat: false, digits: digits.clone() }])),
            ECore::Bool(value) => Ok(mutation_ctor("CBool", vec![ECore::Bool(*value)])),
            ECore::App(function, arguments) => {
                let mut selected = identity_let_value(function);
                let mut args: Vec<&ECore> = arguments.iter().collect();
                while let ECore::App(head, prefix) = selected {
                    let mut all: Vec<_> = prefix.iter().collect(); all.extend(args); args = all;
                    selected = identity_let_value(head);
                }
                let mut lifted = Vec::new();
                for (index, argument) in args.iter().enumerate() {
                    let source_span = match &site.source {
                        ast::Term::App(_, arguments, _) => arguments.get(index).map(ast::Term::span),
                        ast::Term::Infix(arguments, _, _) => arguments.get(index).map(ast::Term::span),
                        _ => None,
                    };
                    let child = sites.iter().rev().find(|candidate| source_span.is_none_or(|span| candidate.source.span() == span) && self.mutation_same_core(&candidate.core, argument));
                    let Some(child) = child else { return self.mutation_opaque(site, arena) };
                    lifted.push(self.mutation_lift(child, sites, arena, depth + 1)?);
                }
                let head_span = match &site.source {
                    ast::Term::App(head, _, _) => Some(head.span()),
                    ast::Term::Infix(_, operators, _) if operators.len() == 1 => Some(operators[0].span),
                    _ => None,
                };
                let function_site = if let Some(child) = sites.iter().rev().find(|candidate| head_span.is_none_or(|span| candidate.source.span() == span) && self.mutation_same_core(&candidate.core, selected)) {
                    child.clone()
                } else {
                    let source = match &site.source {
                        ast::Term::App(head, _, _) => (**head).clone(),
                        ast::Term::Infix(_, operators, span) if operators.len() == 1 => ast::Term::Var(ast::VarPath { quals: Vec::new(), name: operators[0].clone() }),
                        _ => return self.mutation_opaque(site, arena),
                    };
                    let actual = match selected {
                        ECore::DictProj(_, _, _, ty) => self.uni.zonk(ty),
                        _ => return self.mutation_opaque(site, arena),
                    };
                    MutationSite { core: selected.clone(), ty: actual, env: site.env.clone(), source, global: None }
                };
                let function = self.mutation_lift(&function_site, sites, arena, depth + 1)?;
                Ok(mutation_ctor("CCall", vec![ty, function, mutation_list(lifted)]))
            }
            ECore::If(condition, yes, no) => {
                let mut children = Vec::new();
                for core in [&**condition, &yes.body, &no.body] {
                    let Some(child) = sites.iter().rev().find(|candidate| self.mutation_same_core(&candidate.core, core)) else { return self.mutation_opaque(site, arena) };
                    children.push(if self.mutation_pure(core, sites, 0) {
                        self.mutation_lift(child, sites, arena, depth + 1)?
                    } else { self.mutation_opaque(child, arena)? });
                }
                let mut fields = vec![ty]; fields.extend(children);
                Ok(mutation_ctor("CIf", fields))
            }
            _ => self.mutation_opaque(site, arena),
        }
    }

    // Only the condition of an effectful conditional is replaceable. Branch
    // values below are the original site-owned checked handles, not new bodies.
    fn mutation_preserves_effects(&self, site: &MutationSite, original: &Value, candidate: &Value, sites: &[MutationSite]) -> bool {
        if self.mutation_pure(&site.core, sites, 0) || matches!(law_value_eq(original, candidate), LawCmp::Equal) { return true; }
        let (Ok(before), Ok(after)) = (mutation_fields(original, "CIf", 4), mutation_fields(candidate, "CIf", 4)) else { return false };
        matches!(law_value_eq(&before[2], &after[2]), LawCmp::Equal)
            && matches!(law_value_eq(&before[3], &after[3]), LawCmp::Equal)
            && self.mutation_condition_pure(&before[1], sites, 0)
            && self.mutation_condition_pure(&after[1], sites, 0)
    }

    // Called after decoding, which checks every constructor, type and call row.
    // Opaque handles still need their actual retained evaluation checked here.
    #[crate::grows_stack]
    fn mutation_condition_pure(&self, expression: &Value, sites: &[MutationSite], depth: usize) -> bool {
        if depth > 256 { return false; }
        if let Ok(fields) = mutation_fields(expression, "COpaque", 2) {
            let Ok(index) = mutation_index(&fields[1]) else { return false };
            let handles = self.mutation_opaque_handles.borrow();
            let Some((retained, _)) = handles.get(index) else { return false };
            return self.mutation_pure(&retained.core, sites, depth + 1);
        }
        if let Ok(fields) = mutation_fields(expression, "CIf", 4) {
            return fields[1..].iter().all(|child| self.mutation_condition_pure(child, sites, depth + 1));
        }
        if let Ok(fields) = mutation_fields(expression, "CCall", 3) {
            if !self.mutation_condition_pure(&fields[1], sites, depth + 1) { return false; }
            let mut arguments = &fields[2];
            loop {
                match arguments {
                    Value::Adt { ctor, fields, .. } if ctor == "data/core.Nil" && fields.is_empty() => return true,
                    Value::Adt { ctor, fields, .. } if ctor == "data/core.Cons" && fields.len() == 2 => {
                        if !self.mutation_condition_pure(&fields[0], sites, depth + 1) { return false; }
                        arguments = &fields[1];
                    }
                    _ => return false,
                }
            }
        }
        mutation_fields(expression, "CLocal", 2).is_ok()
            || mutation_fields(expression, "CGlobal", 2).is_ok()
            || mutation_fields(expression, "CInt", 2).is_ok()
            || mutation_fields(expression, "CBool", 1).is_ok()
    }

    #[crate::grows_stack]
    fn mutation_pure(&self, core: &ECore, sites: &[MutationSite], depth: usize) -> bool {
        if depth > 256 { return false; }
        match identity_let_value(core) {
            ECore::Int(_) | ECore::Wide(_) | ECore::ConstBig { .. } | ECore::Bool(_) | ECore::Unit
            | ECore::ConstString { .. } | ECore::ConstSym(_) | ECore::Var(_) | ECore::Global(..)
            | ECore::Ctor(..) | ECore::Prim(_) => true,
            ECore::DictProj(dictionary, _, _, _) => match &**dictionary {
                ECore::InstDict(_, arguments, _, _) => arguments.iter().all(|argument| self.mutation_pure(argument, sites, depth + 1)),
                ECore::Var(_) => true,
                _ => false,
            },
            ECore::App(head, arguments) if arguments.is_empty() => self.mutation_pure(head, sites, depth + 1),
            ECore::App(head, arguments) => {
                let head = identity_let_value(head);
                let ty = match head {
                    ECore::DictProj(_, _, _, ty) => Some(self.uni.zonk(ty)),
                    _ => sites.iter().rev().find(|site| self.mutation_same_core(&site.core, head)).map(|site| site.ty.clone()),
                };
                let Some(mut ty) = ty else { return false };
                for argument in arguments {
                    match ty {
                        Ty::Fun(_, _, effects, result) | Ty::Pi { eff: effects, cod: result, .. } if effects.is_pure() => ty = *result,
                        _ => return false,
                    }
                    if !self.mutation_pure(argument, sites, depth + 1) { return false; }
                }
                self.mutation_pure(head, sites, depth + 1)
            }
            ECore::If(condition, yes, no) => [&**condition, &*yes.body, &*no.body].into_iter().all(|child| self.mutation_pure(child, sites, depth + 1)),
            _ => false,
        }
    }

    fn mutation_comparisons(&mut self, arena: &mut MutationArena) -> Result<Vec<ECore>> {
        let mut alternatives = Vec::new();
        let originals = arena.globals.clone();
        for (operator, ty, _) in originals {
            let mut replacement = None;
            if let Some((module, name)) = operator.0.rsplit_once('.') {
                if let Some(ValueInfo { kind: ValueKind::Prim(op), .. }) = self.qualified.get(&(module.into(), name.into())) {
                    let opposite = match *op {
                        PrimOp::EqBool => Some(PrimOp::NeBool), PrimOp::NeBool => Some(PrimOp::EqBool),
                        PrimOp::Cmp { ty, op } => Some(PrimOp::Cmp { ty, op: match op {
                            CmpOp::Eq => CmpOp::Ne, CmpOp::Ne => CmpOp::Eq,
                            CmpOp::Lt => CmpOp::Le, CmpOp::Le => CmpOp::Lt,
                            CmpOp::Gt => CmpOp::Ge, CmpOp::Ge => CmpOp::Gt,
                        } }),
                        _ => None,
                    };
                    if let Some(opposite) = opposite {
                        let mut values: Vec<_> = self.qualified.values().filter(|value|
                            matches!(value.kind, ValueKind::Prim(op) if op == opposite)
                            && self.uni.zonk(&value.scheme.ty) == ty).cloned().collect();
                        values.sort_by(|a, b| (&a.module, &a.name).cmp(&(&b.module, &b.name)));
                        if let Some(value) = values.first() {
                            let id = fn_id(&value.module, &value.name);
                            replacement = Some((id.clone(), self.mutation_global_source(&id, ast::Span::new(0, 0))?));
                        }
                    }
                }
            }
            if replacement.is_none() {
                for definition in &self.instance_defs {
                    let Some(slot) = definition.methods.iter().position(|method| method == &operator) else { continue };
                    let Some(instance) = self.instance_list.iter().find(|instance| instance.base_id == definition.id) else { continue };
                    if instance.target.class != crate::known::EQ { continue; }
                    let Some(signature) = self.qualified_sigs.get(&("relation/eq".into(), "Eq".into())) else { continue };
                    let Some((name, _)) = signature.methods.get(slot) else { continue };
                    let wanted = match name.as_str() { "==" => "/=", "/=" => "==", _ => continue };
                    let Some((other_slot, (_, scheme))) = signature.methods.iter().enumerate().find(|(_, (name, _))| name == wanted) else { continue };
                    let substitutions: HashMap<_, _> = signature.params.iter().cloned().zip(instance.target.args.iter().cloned()).collect();
                    if self.uni.zonk(&Self::subst_ty(&scheme.ty, &substitutions)) != ty { continue; }
                    let Some(other) = definition.methods.get(other_slot).cloned() else { continue };
                    replacement = Some((other, self.mutation_global_source(&fn_id("relation/eq", wanted), ast::Span::new(0, 0))?));
                    break;
                }
            }
            if let Some((replacement, source)) = replacement {
                arena.globals.push((replacement.clone(), ty, source));
                let pair = self.tuple_ctor(2, ast::Span::new(0, 0))?;
                alternatives.push(app_spine(ECore::Ctor(pair, Vec::new()), vec![
                    mutation_ctor("MkCoreSymbol", vec![self.string_const(&operator.0)]),
                    mutation_ctor("MkCoreSymbol", vec![self.string_const(&replacement.0)]),
                ]));
            }
        }
        Ok(alternatives)
    }

    fn mutation_integer_digits(&self, ty: &Ty, word: i64) -> Option<String> {
        let ty = self.uni.zonk(ty);
        let ty = self.refine_base(&ty).unwrap_or(ty);
        match ty {
            Ty::Int | Ty::Nat => Some(word.to_string()),
            Ty::Prim(scalar) if Scalar::INT_LIKE.contains(&scalar) => {
                let (bits, signed) = scalar_shape(scalar.name(), self.usize_bits)?;
                if bits > 64 { None }
                else if signed { Some(word.to_string()) }
                else if bits == 64 { Some((word as u64).to_string()) }
                else { Some(((word as u64) & ((1u64 << bits) - 1)).to_string()) }
            }
            _ => None,
        }
    }

    fn mutation_opaque(&self, site: &MutationSite, arena: &mut MutationArena) -> Result<ECore> {
        let ty = self.mutation_type(&site.ty, arena);
        let mut handles = self.mutation_opaque_handles.borrow_mut();
        let index = handles.len();
        handles.push((site.clone(), arena.quoted));
        arena.opaque.push(index);
        Ok(mutation_ctor("COpaque", vec![ty, mutation_nat(index)]))
    }

    #[crate::grows_stack]
    fn mutation_decode(&self, value: &Value, site: &MutationSite, arena: &MutationArena, depth: usize) -> Result<(ast::Term, Ty)> {
        if depth > 256 { return Err(Error::at(site.source.span(), "plugin candidate exceeds its depth budget")); }
        let span = site.source.span();
        if let Ok(fields) = mutation_fields(value, "CBool", 1) {
            let Value::Bool(value) = fields[0] else { return Err(Error::at(span, "CBool has a non-Bool payload")) };
            return Ok((ast::Term::Con(ast::ConPath { segments: vec![ast::Name::new(if value { "True" } else { "False" }, span)] }), Ty::Bool));
        }
        if let Ok(fields) = mutation_fields(value, "CLocal", 2) {
            let ty = self.mutation_decode_type(&fields[0], arena)?;
            let local = LocalId(mutation_index(&fields[1])?);
            let (name, _, scheme) = site.env.locals.iter().rev().find(|(_, id, _)| *id == local)
                .ok_or_else(|| Error::at(span, "plugin candidate refers to a local outside this checked site"))?;
            if self.uni.zonk(&scheme.ty) != ty { return Err(Error::at(span, "plugin changed a local's checked type")); }
            if site.env.locals.iter().rev().find(|(spelling, _, _)| spelling == name).is_none_or(|(_, id, _)| *id != local) {
                return Err(Error::at(span, "plugin candidate refers to a shadowed local identity"));
            }
            return Ok((ast::Term::Var(ast::VarPath { quals: Vec::new(), name: ast::Name::new(name, span) }), ty));
        }
        if let Ok(fields) = mutation_fields(value, "CGlobal", 2) {
            let ty = self.mutation_decode_type(&fields[0], arena)?;
            let id = GlobalId(mutation_symbol(&fields[1])?.into());
            if let Some((_, _, source)) = arena.globals.iter().find(|(known, actual, _)| known == &id && *actual == ty) {
                return Ok((source.clone(), ty));
            }
            let (module, name) = id.0.rsplit_once('.').ok_or_else(|| Error::at(span, "plugin invented a global identity"))?;
            let value = self.qualified.get(&(module.into(), name.into())).ok_or_else(|| Error::at(span, "plugin invented a global identity"))?;
            if self.uni.zonk(&value.scheme.ty) != ty || !value.scheme.ctx.is_empty() || !value.scheme.params.is_empty() {
                return Err(Error::at(span, "plugin global has a different checked telescope"));
            }
            return Ok((self.mutation_global_source(&id, span)?, ty));
        }
        if let Ok(fields) = mutation_fields(value, "CInt", 2) {
            let ty = self.mutation_decode_type(&fields[0], arena)?;
            let Value::Big { nat: false, digits } = &fields[1] else { return Err(Error::at(span, "CInt has a non-Int payload")) };
            self.literal_const(&ty, digits, span)?;
            return Ok((ast::Term::Int(digits.clone(), span), ty));
        }
        if let Ok(fields) = mutation_fields(value, "COpaque", 2) {
            let ty = self.mutation_decode_type(&fields[0], arena)?;
            let index = mutation_index(&fields[1])?;
            let handles = self.mutation_opaque_handles.borrow();
            let (retained, quoted) = handles.get(index).ok_or_else(|| Error::at(span, "plugin invented an opaque expression handle"))?;
            if !quoted && !arena.opaque.contains(&index) {
                return Err(Error::at(span, "opaque expression escapes its owning mutation site"));
            }
            if self.uni.zonk(&retained.ty) != ty { return Err(Error::at(span, "plugin changed an opaque expression's checked type")); }
            if !quoted && !retained.env.locals.iter().all(|(_, local, _)|
                site.env.locals.iter().any(|(_, current, _)| current == local))
            { return Err(Error::at(span, "opaque expression escapes its checked local scope")); }
            return Ok((retained.source.clone(), ty));
        }
        if let Ok(fields) = mutation_fields(value, "CCall", 3) {
            let ty = self.mutation_decode_type(&fields[0], arena)?;
            let (head, mut function_type) = self.mutation_decode(&fields[1], site, arena, depth + 1)?;
            let mut arguments = Vec::new();
            for argument in mutation_values(&fields[2])? {
                let (argument, actual) = self.mutation_decode(argument, site, arena, depth + 1)?;
                let (domain, result) = match function_type {
                    Ty::Fun(domain, _, effects, result) | Ty::Pi { dom: domain, eff: effects, cod: result, .. } => {
                        if !effects.is_pure() { return Err(Error::at(span, "plugin candidate introduces an effectful call into a pure checked site")); }
                        (*domain, *result)
                    }
                    _ => return Err(Error::at(span, "plugin applies a non-function checked type")),
                };
                if actual != domain { return Err(Error::at(span, "plugin call argument has the wrong checked type")); }
                function_type = result; arguments.push(argument);
            }
            if function_type != ty { return Err(Error::at(span, "plugin changed a call's checked result type")); }
            return Ok((ast::Term::App(Box::new(head), arguments, span), ty));
        }
        if let Ok(fields) = mutation_fields(value, "CIf", 4) {
            let ty = self.mutation_decode_type(&fields[0], arena)?;
            let (condition, condition_type) = self.mutation_decode(&fields[1], site, arena, depth + 1)?;
            let (yes, yes_type) = self.mutation_decode(&fields[2], site, arena, depth + 1)?;
            let (no, no_type) = self.mutation_decode(&fields[3], site, arena, depth + 1)?;
            if condition_type != Ty::Bool || yes_type != ty || no_type != ty { return Err(Error::at(span, "plugin changed a branch's checked type")); }
            return Ok((ast::Term::If { cond: Box::new(condition), then: Box::new(yes), els: Box::new(no), cond_attrs: crate::core::CompactVec::new(), then_attrs: crate::core::CompactVec::new(), else_attrs: crate::core::CompactVec::new(), span }, ty));
        }
        Err(Error::at(span, "plugin returned an unknown typed Core expression"))
    }

    pub(crate) fn eval_user_mutator_plugins(&mut self, scx: &StagingCx, modules: &[ast::Module], module: &str, function: &str, selectors: &[String], next_id: &mut usize) -> Result<Vec<crate::mutate::AstMutant>> {
        self.prepare_mutation_laws()?;
        let id = fn_id(module, function);
        let scheme = self.top_schemes.get(&(module.into(), function.into())).cloned().ok_or_else(|| Error::plain("mutation target has no checked signature"))?;
        let equations: Vec<_> = self.top_equations(module, function).map(|eq| eq.as_ref().clone()).collect();
        self.set_scope(module);
        let before = self.fns.len();
        self.mutation_capture = Some((id.clone(), Vec::new()));
        let captured = self.check_equations(function, &id, &scheme, &equations.iter().collect::<Vec<_>>(), Vec::new());
        let mut sites = self.mutation_capture.take().map(|(_, sites)| sites).unwrap_or_default();
        self.fns.truncate(before);
        captured?;
        // Desugaring can check internal intermediary expressions too. Select
        // only retained checked sites that have an original source position.
        sites.retain(|site| equations.iter().any(|equation| {
            let mut equation = equation.clone();
            let mut found = false;
            for term in equation.terms_mut() { mutation_project(term, &site.source, &site.source, &mut found); }
            for local in &mut equation.locals { mutation_project_local(local, &site.source, &site.source, &mut found); }
            found
        }));
        let defaults = vec!["effect/test/mutate.default-mutators".to_string()];
        let canonical_default = selectors.is_empty();
        let selectors = if selectors.is_empty() { &defaults } else { selectors };
        let mut cx = StageCx::new(scx);
        let mut results = Vec::new();
        let mut seen = HashSet::new();
        for selector in selectors {
            self.set_scope(module);
            let span = ast::Span::new(1, 1);
            let (qualifier, name) = selector
                .rsplit_once('/')
                .or_else(|| selector.rsplit_once('.'))
                .map_or((None, selector.as_str()), |(q, n)| (Some(q), n));
            let resolved = if canonical_default {
                self.qualified.get(&("effect/test/mutate".into(), "default-mutators".into())).cloned()
                    .ok_or_else(|| Error::at(span, "native default-mutators definition is not loaded"))?
            } else {
                self.resolve_var(
                    &ast::VarPath {
                        quals: qualifier
                            .into_iter()
                            .flat_map(|q| q.split('/').map(|seg| ast::Name::new(seg, span)))
                            .collect(),
                        name: ast::Name::new(name, span),
                    },
                    span,
                )?
            };
            let plugin = fn_id(&resolved.module, &resolved.name);
            if !self.mutation_plugin_ids.contains(&plugin) { return Err(Error::at(span, format!("`{selector}` is not a declared #[mutator] plugin"))); }
            let expected_ctx = Ty::Adt("effect/test/mutate.MutateCtx".into(), Vec::new());
            let expected_expr = Ty::Adt("effect/test/mutate.CoreExpr".into(), Vec::new());
            let expected_result = Ty::Adt(crate::known::LIST.into(), vec![Ty::Adt("effect/test/mutate.Mutant".into(), Vec::new())]);
            let expected = Ty::Fun(Box::new(expected_ctx), Mult::Many, EffRow::pure(), Box::new(Ty::Fun(Box::new(expected_expr), Mult::Many, EffRow::pure(), Box::new(expected_result))));
            let trial = self.uni.snapshot();
            let valid = resolved.scheme.ctx.is_empty() && resolved.scheme.params.is_empty() && self.uni.unify(&resolved.scheme.ty, &expected).is_ok();
            self.uni.rollback_to(trial);
            if !valid { return Err(Error::at(span, format!("`{selector}` must have pure type MutateCtx -> CoreExpr -> List Mutant"))); }
            let callable = self.global_value(&mut cx, &plugin.0)?;
            for site in &sites {
                let own = HashSet::new();
                if !seen.insert((plugin.0.clone(), site.source.span().line(), site.source.span().col(), std::mem::discriminant(&site.source))) { continue; }
                let mut arena = MutationArena::default();
                let expression = self.mutation_lift(site, &sites, &mut arena, 0)?;
                let mut evidence = Vec::new();
                for law in &self.mutation_laws {
                    let law_id = mutation_ctor("MkLawId", vec![mutation_ctor("MkCoreSymbol", vec![self.string_const(&law.identity)])]);
                    let carrier = self.mutation_type(&law.carrier, &mut arena);
                    let operator = mutation_ctor("MkCoreSymbol", vec![self.string_const(&law.operator.0)]);
                    evidence.push(mutation_ctor("MkVerifiedLaw", vec![law_id, carrier, operator]));
                }
                let home = mutation_ctor("MkCoreSymbol", vec![self.string_const(module)]);
                let comparisons = self.mutation_comparisons(&mut arena)?;
                let context = mutation_ctor("MkMutateCtx", vec![home, mutation_list(evidence), mutation_list(comparisons)]);
                let lower_cx = LowerCx::compile_time(self, &[], &own);
                let expression = lower(&expression, &lower_cx);
                let context = lower(&context, &lower_cx);
                let expression = self.eval_core(&mut cx, &expression, &mut Vec::new())?;
                let context = self.eval_core(&mut cx, &context, &mut Vec::new())?;
                let candidates = self.apply_value(&mut cx, callable.clone(), vec![context, expression.clone()])?;
                for candidate in mutation_values(&candidates)? {
                    let fields = mutation_fields(candidate, "MkMutant", 2)?;
                    let label = mutation_string(&fields[0])?;
                    let (replacement, ty) = self.mutation_decode(&fields[1], site, &arena, 0)?;
                    if !self.mutation_preserves_effects(site, &expression, &fields[1], &sites) {
                        return Err(Error::at(site.source.span(), "plugin cannot change evaluation of an effectful or opaque checked site"));
                    }
                    if ty != site.ty { return Err(Error::at(site.source.span(), "plugin candidate changes the selected site's checked type")); }
                    let mut candidate_modules = modules.to_vec();
                    let mut replaced = false;
                    for m in &mut candidate_modules {
                        if m.name.text != module { continue; }
                        for declaration in &mut m.decls {
                            mutation_project_decl(declaration, function, &site.source, &replacement, &mut replaced);
                        }
                    }
                    if !replaced { return Err(Error::at(site.source.span(), "checked mutation site has no source projection")); }
                    results.push(crate::mutate::AstMutant { id: *next_id, module: module.into(), fn_name: function.into(), description: format!("[{selector}] {label}"), span: site.source.span(), mutated_modules: candidate_modules });
                    *next_id += 1;
                }
            }
        }
        Ok(results)
    }
}

#[crate::grows_stack]
fn mutation_project_decl(decl: &mut ast::Decl, function: &str, original: &ast::Term, replacement: &ast::Term, replaced: &mut bool) {
    match decl {
        ast::Decl::Attributed { inner, .. } => mutation_project_decl(inner, function, original, replacement, replaced),
        ast::Decl::Equation { eq, .. } if eq.name.text == function => {
            let eq = std::sync::Arc::make_mut(eq);
            for term in eq.terms_mut() { mutation_project(term, original, replacement, replaced); }
            for local in &mut eq.locals { mutation_project_local(local, original, replacement, replaced); }
        }
        _ => {}
    }
}
fn mutation_project_local(local: &mut ast::LocalDecl, original: &ast::Term, replacement: &ast::Term, replaced: &mut bool) {
    match local {
        ast::LocalDecl::Eq { body, .. } | ast::LocalDecl::Bind { body, .. } | ast::LocalDecl::Lazy { body, .. } => mutation_project(body, original, replacement, replaced),
        _ => {}
    }
}
#[crate::grows_stack]
fn mutation_project(term: &mut ast::Term, original: &ast::Term, replacement: &ast::Term, replaced: &mut bool) {
    if *replaced { return; }
    if term.span() == original.span() && std::mem::discriminant(term) == std::mem::discriminant(original) { *term = replacement.clone(); *replaced = true; return; }
    let mut visit = |child: &mut ast::Term| mutation_project(child, original, replacement, replaced);
    match term {
        ast::Term::App(head, args, _) => { visit(head); for arg in args { visit(arg); } }
        ast::Term::If { cond, then, els, .. } => { visit(cond); visit(then); visit(els); }
        ast::Term::Lam(_, body, _) | ast::Term::Ann(body, _, _) | ast::Term::Neg(body, _) | ast::Term::Proj(body, _, _) | ast::Term::CpsWrap(body, _) => visit(body),
        ast::Term::Let(locals, body, _) | ast::Term::Letrec(locals, body, _) => {
            for local in locals { match local { ast::LocalDecl::Eq { body, .. } | ast::LocalDecl::Bind { body, .. } | ast::LocalDecl::Lazy { body, .. } => visit(body), _ => {} } } visit(body);
        }
        ast::Term::Case(scrut, alts, _) => {
            visit(scrut);
            for alt in alts {
                match alt {
                    ast::Alt::Arm(arm) => {
                        if let Some(guard) = &mut arm.guard { visit(guard); }
                        visit(&mut arm.body);
                    }
                    ast::Alt::Splice(body, _) => visit(body),
                }
            }
        }
        ast::Term::Infix(terms, _, _) | ast::Term::Tuple(terms, _) | ast::Term::List(terms, _) => for term in terms { visit(term); },
        ast::Term::Map(entries, _) => for (key, value) in entries { visit(key); visit(value); },
        ast::Term::Range(first, step, last, _) => { visit(first); if let Some(step) = step { visit(step); } visit(last); }
        ast::Term::Record { spread, fields, .. } => {
            if let Some(s) = spread { visit(s); }
            for field in fields {
                match field {
                    ast::RecordFieldInit::Field { value: Some(value), .. } => visit(value),
                    ast::RecordFieldInit::Splice(value, _) => visit(value),
                    ast::RecordFieldInit::Field { value: None, .. } => {}
                }
            }
        }
        ast::Term::Handle(body, handler, _) | ast::Term::With { value: body, body: handler, .. } => { visit(body); visit(handler); }
        ast::Term::Do { stmts, .. } => for statement in stmts {
            match statement {
                ast::DoStmt::Bind { term, .. } | ast::DoStmt::Expr { term, .. } => visit(term),
                ast::DoStmt::Splice { body, .. } => visit(body),
                ast::DoStmt::Let { decls, .. } => for local in decls {
                    match local { ast::LocalDecl::Eq { body, .. } | ast::LocalDecl::Bind { body, .. } | ast::LocalDecl::Lazy { body, .. } => visit(body), _ => {} }
                },
            }
        },
        ast::Term::Handler(handler) => {
            if let Some((_, ret_body)) = &mut handler.ret_clause {
                visit(ret_body);
            }
            for clause in &mut handler.clauses { visit(&mut clause.body); }
        }
        ast::Term::CapApply { head, supplies, .. } => { visit(head); for (_, value) in supplies { if let Some(t) = value.as_term_mut() { visit(t); } } }
        ast::Term::Forget { value, .. } => visit(value),
        ast::Term::Narrow { value, witness, .. } => { visit(value); visit(witness); }
        _ => {}
    }
}
