// Native structural equality for generated law predicates. Constructor matching
// goes through ordinary elaboration so niche, transparent and erased layouts
// follow the same rules as source programs.

struct NativeLawEquality {
    source: ast::Term,
    core: ECore,
}

impl Checker {
    fn native_law_equality(&mut self, cx: &mut StageCx, carrier: &Ty, span: ast::Span) -> Result<Option<ECore>> {
        let module = self.current_module.clone();
        let before = self.fns.len();
        let mut definitions = Vec::new();
        let mut identities = Vec::new();
        let result = (|| {
            let Some(equality) = self.native_law_equality_source(carrier, span, &mut definitions, &mut identities)? else { return Ok(None) };
            for (id, scheme, equations) in &definitions {
                self.set_scope(&module);
                let name = id.0.rsplit_once('.').unwrap().1;
                self.check_equations(name, id, scheme, &equations.iter().collect::<Vec<_>>(), Vec::new())?;
            }
            for function in &self.fns[before..] { cx.fns.insert(function.id.0.to_string(), function.clone()); }
            Ok(Some(equality.core))
        })();
        self.fns.truncate(before);
        for (_, id) in identities {
            let (owner, name) = id.0.rsplit_once('.').unwrap();
            self.remove_qualified(&(owner.into(), name.into()));
            if let Some(values) = self.values.get_mut(name) { values.retain(|value| value.module != owner); }
        }
        self.set_scope(&module);
        result
    }

    #[crate::grows_stack]
    fn native_law_equality_source(
        &mut self, carrier: &Ty, span: ast::Span,
        definitions: &mut Vec<(GlobalId, Scheme, Vec<ast::Equation>)>,
        identities: &mut Vec<(Ty, GlobalId)>,
    ) -> Result<Option<NativeLawEquality>> {
        let carrier = self.uni.zonk(carrier);
        if let Some((_, id)) = identities.iter().find(|(known, _)| *known == carrier) {
            return Ok(Some(NativeLawEquality { source: native_law_reference(id, span), core: ECore::Global(id.clone(), Vec::new()) }));
        }
        if identities.len() >= 64 { return Ok(None); }
        if let Ty::Tuple(fields) = &carrier {
            let name = format!("$law-equality-{}", self.next_name_index(&format!("{}.$law-equality-", self.current_module)));
            let id = fn_id(&self.current_module, &name);
            let scheme = Scheme::mono(Ty::fun(carrier.clone(), Ty::fun(carrier.clone(), Ty::Bool)));
            self.add_value(ValueInfo { module: self.current_module.clone(), name: name.clone(), scheme: Arc::new(scheme.clone()), kind: ValueKind::TopFn }, span)?;
            identities.push((carrier.clone(), id.clone()));
            let mut body = native_law_boolean(true, span);
            for (index, field) in fields.iter().enumerate().rev() {
                let Some(equality) = self.native_law_equality_source(field, span, definitions, identities)? else { return Ok(None) };
                let local = |side: &str| ast::Term::Var(ast::VarPath { quals: Vec::new(), name: ast::Name::new(format!("{side}-{index}"), span) });
                let comparison = ast::Term::App(Box::new(equality.source), vec![local("left"), local("right")], span);
                body = ast::Term::If { cond: Box::new(comparison), then: Box::new(body), els: Box::new(native_law_boolean(false, span)), cond_attrs: crate::core::CompactVec::new(), then_attrs: crate::core::CompactVec::new(), else_attrs: crate::core::CompactVec::new(), span };
            }
            let pattern = |side: &str| ast::Pat::Tuple((0..fields.len()).map(|index| ast::Pat::Var(ast::Name::new(format!("{side}-{index}"), span), span)).collect(), span);
            let equation = ast::Equation { attrs: Vec::new(), name: ast::Name::new(&name, span), pats: vec![pattern("left"), pattern("right")], guard: None, body, locals: Vec::new(), span };
            definitions.push((id.clone(), scheme, vec![equation]));
            return Ok(Some(NativeLawEquality { source: native_law_reference(&id, span), core: ECore::Global(id, Vec::new()) }));
        }
        let nominal = match &carrier {
            Ty::Adt(identity, args) => self.known_type(identity).cloned().map(|kind| (kind, args.clone())),
            _ => None,
        };
        if let Some((kind, args)) = nominal {
            if !kind.opaque && kind.data_family && kind.refine.is_none()
                && !self.open_data_families.contains(&kind.identity) {
                if kind.ctors.len().checked_mul(kind.ctors.len()).is_none_or(|count| count > 256) { return Ok(None); }
                let mut constructors = Vec::new();
                for (name, _) in &kind.ctors {
                    let Some(value) = self.qualified.get(&(kind.module.clone(), name.clone())) else { return Ok(None) };
                    let ValueKind::Ctor { field_tys, field_erased, ty_params, local_idx, .. } = &value.kind else { return Ok(None) };
                    if !local_idx.is_empty() || ty_params.len() != args.len() { return Ok(None); }
                    let map: HashMap<_, _> = ty_params.iter().cloned().zip(args.iter().cloned()).collect();
                    constructors.push((fn_id(&kind.module, name), field_tys.iter().map(|ty| Self::subst_ty(ty, &map)).collect::<Vec<_>>(), field_erased.clone()));
                }
                let name = format!("$law-equality-{}", self.next_name_index(&format!("{}.$law-equality-", self.current_module)));
                let id = fn_id(&self.current_module, &name);
                let ty = Ty::fun(carrier.clone(), Ty::fun(carrier.clone(), Ty::Bool));
                let scheme = Scheme::mono(ty);
                self.add_value(ValueInfo { module: self.current_module.clone(), name: name.clone(), scheme: Arc::new(scheme.clone()), kind: ValueKind::TopFn }, span)?;
                identities.push((carrier, id.clone()));
                let mut equations = Vec::new();
                for (left_index, (left, fields, erased)) in constructors.iter().enumerate() {
                    let mut comparisons = Vec::new();
                    for (index, field) in fields.iter().enumerate() {
                        if !erased[index] {
                            let Some(equality) = self.native_law_equality_source(field, span, definitions, identities)? else { return Ok(None) };
                            comparisons.push((index, equality.source));
                        }
                    }
                    for (right_index, (right, right_fields, right_erased)) in constructors.iter().enumerate() {
                        let left_pattern = native_law_constructor_pattern(left, fields.len(), erased, "left", span);
                        let right_pattern = native_law_constructor_pattern(right, right_fields.len(), right_erased, "right", span);
                        let mut body = native_law_boolean(left_index == right_index, span);
                        if left_index == right_index {
                            for (index, equality) in comparisons.iter().rev() {
                                let local = |side: &str| ast::Term::Var(ast::VarPath { quals: Vec::new(), name: ast::Name::new(format!("{side}-{index}"), span) });
                                let comparison = ast::Term::App(Box::new(equality.clone()), vec![local("left"), local("right")], span);
                                body = ast::Term::If { cond: Box::new(comparison), then: Box::new(body), els: Box::new(native_law_boolean(false, span)), cond_attrs: crate::core::CompactVec::new(), then_attrs: crate::core::CompactVec::new(), else_attrs: crate::core::CompactVec::new(), span };
                            }
                        }
                        equations.push(ast::Equation { attrs: Vec::new(), name: ast::Name::new(&name, span), pats: vec![left_pattern, right_pattern], guard: None, body, locals: Vec::new(), span });
                    }
                }
                if equations.is_empty() { return Ok(None); }
                definitions.push((id.clone(), scheme, equations));
                return Ok(Some(NativeLawEquality { source: native_law_reference(&id, span), core: ECore::Global(id, Vec::new()) }));
            }
        }
        // Kernel and opaque carriers use their actual checked equality
        // dictionary. No fabricated Rust predicate or guessed result value.
        let wanted = ClassApp { class: crate::known::EQ.into(), args: vec![carrier.clone()] };
        let selected = match self.solve(&wanted, &[], 0, span) { Ok(Solved(dictionary)) => dictionary, _ => return Ok(None) };
        let source = ast::Term::Var(ast::VarPath { quals: Vec::new(), name: {
            let name = ast::Name::new("==", span);
            name.record_binding(ast::RefKind::Value, "relation/eq", "=="); name
        } });
        let ty = Ty::fun(carrier.clone(), Ty::fun(carrier, Ty::Bool));
        Ok(Some(NativeLawEquality { source, core: ECore::DictProj(Box::new(dict_expr_ecore(&selected)), 0, None, ty) }))
    }
}

fn native_law_reference(identity: &GlobalId, span: ast::Span) -> ast::Term {
    let (module, symbol) = identity.0.rsplit_once('.').unwrap();
    let name = ast::Name::new(symbol, span);
    name.record_binding(ast::RefKind::Value, module, symbol);
    ast::Term::Var(ast::VarPath { quals: Vec::new(), name })
}
fn native_law_boolean(value: bool, span: ast::Span) -> ast::Term {
    ast::Term::Con(ast::ConPath { segments: vec![ast::Name::new(if value { "True" } else { "False" }, span)] })
}
fn native_law_constructor_pattern(identity: &GlobalId, arity: usize, erased: &[bool], prefix: &str, span: ast::Span) -> ast::Pat {
    let (module, constructor) = identity.0.rsplit_once('.').unwrap();
    let name = ast::Name::new(constructor, span);
    name.record_binding(ast::RefKind::Value, module, constructor);
    ast::Pat::Con(ast::ConPath { segments: vec![name] }, (0..arity).map(|index| {
        if erased[index] { ast::Pat::Wild(span) } else { ast::Pat::Var(ast::Name::new(format!("{prefix}-{index}"), span), span) }
    }).collect(), span)
}
