// Canonical default clauses carry lexical binders and the defining identities
// selected by the checker. The importing compiler rechecks the body at the
// method contract.
use crate::interface::{interface_global, JsonValue as DefaultJson, MethodDefault};

fn default_node(tag: &str, items: impl IntoIterator<Item = DefaultJson>) -> DefaultJson {
    DefaultJson::Arr(std::iter::once(tag.into()).chain(items).collect())
}

impl Checker {
    fn portable_default_body(&self, equations: &[ast::Equation]) -> Option<MethodDefault> {
        let clauses = equations
            .iter()
            .map(|equation| {
                if !equation.attrs.is_empty() || !equation.locals.is_empty() || equation.guard.is_some() {
                    return None;
                }
                let mut locals = Vec::new();
                let patterns = equation
                    .pats
                    .iter()
                    .map(|pat| self.default_pattern(pat, &mut locals))
                    .collect::<Option<Vec<_>>>()?;
                let body = self.default_term(&equation.body, &locals)?;
                Some(DefaultJson::Arr(vec![DefaultJson::Arr(patterns), body]))
            })
            .collect::<Option<Vec<_>>>()?;
        MethodDefault::from_value(DefaultJson::Arr(clauses)).ok()
    }

    #[crate::grows_stack]
    fn portable_law_syntax(&self, source: &ast::Type, checked: &Ty, binders: &[&str]) -> Option<DefaultJson> {
        match (source, checked) {
            (ast::Type::Forall(parameters, body, _), _) => {
                let mut scope = binders.to_vec();
                scope.extend(parameters.iter().map(|parameter| parameter.name.text.as_str()));
                let parameters = parameters.iter().map(|parameter| {
                    let kind = match &parameter.ann {
                        Some(annotation) => self.default_type(annotation)?,
                        None => DefaultJson::Null,
                    };
                    Some(DefaultJson::Arr(vec![
                        parameter.name.text.as_str().into(), DefaultJson::Bool(parameter.is_inferred()), kind,
                    ]))
                }).collect::<Option<Vec<_>>>()?;
                Some(default_node("LawForall", [DefaultJson::Arr(parameters), self.portable_law_syntax(body, checked, &scope)?]))
            }
            (ast::Type::Constraint(requirements, body, _), _) => {
                let mut scope = binders.to_vec();
                let bounds = requirements.iter().map(|requirement| {
                    let ast::Oblig::Class(constraint) = requirement else { return None };
                    let class = self.lookup_sig(&constraint.class).ok()?;
                    let mut target = default_node("TName", [
                        interface_global(&self.signature_key(&class.module, &class.name)).into(),
                    ]);
                    for argument in &constraint.args {
                        target = default_node("TApp", [
                            target,
                            default_node("TArg", [self.default_type(argument)?, default_node("TArgsEnd", [])]),
                        ]);
                    }
                    let cname = constraint.name.as_ref().map(|n| n.text.as_str()).unwrap_or("");
                    if !cname.is_empty() { scope.push(cname); }
                    Some(DefaultJson::Arr(vec![cname.into(), target]))
                }).collect::<Option<Vec<_>>>()?;
                Some(default_node("LawUsing", [
                    DefaultJson::Arr(bounds), self.portable_law_syntax(body, checked, &scope)?,
                ]))
            }
            (ast::Type::DepFun(name, carrier, None, body, _), Ty::Pi { var, cod, .. }) if var == &name.text && !matches!(body.as_ref(), ast::Type::Comp(..)) => {
                let mut scope = binders.to_vec();
                scope.push(var);
                Some(default_node("LawArrow", [
                    var.as_str().into(), self.default_type(carrier)?, self.portable_law_syntax(body, cod, &scope)?,
                ]))
            }
            (ast::Type::Fun { arg, mult: None, res, .. }, Ty::Fun(_, _, _, cod)) if !matches!(res.as_ref(), ast::Type::Comp(..)) => {
                Some(default_node("LawArrow", [
                    DefaultJson::Null, self.default_type(arg)?, self.portable_law_syntax(res, cod, binders)?,
                ]))
            }
            (_, Ty::Prp(proposition)) => match proposition.as_ref() {
                PTerm::Eq(left, right) => Some(default_node("LawEquation", [
                    self.portable_law_operand(left, binders)?, self.portable_law_operand(right, binders)?,
                ])),
                _ => None,
            },
            _ => None,
        }
    }

    #[crate::grows_stack]
    fn portable_law_operand(&self, operand: &ITerm, binders: &[&str]) -> Option<DefaultJson> {
        match operand {
            ITerm::Var(name) if binders.contains(&name.as_str()) =>
                Some(default_node("EVar", [name.as_str().into()])),
            ITerm::Num(value) => Some(default_node("ELitInt", [value.as_str().into()])),
            ITerm::Fn(name) => self.portable_law_global(name),
            ITerm::Inst(call) if call.arguments.is_empty() => match &call.head {
                IndexHead::Function(name) => self.portable_law_global(name),
                _ => None,
            },
            ITerm::App(function, arguments) => {
                let mut body = self.portable_law_operand(function, binders)?;
                for argument in arguments {
                    body = default_node("EApp", [body, self.portable_law_operand(argument, binders)?]);
                }
                Some(body)
            }
            ITerm::Lam(name, body) if !name.contains('.') => {
                let mut scope = binders.to_vec();
                scope.push(name);
                let patterns = DefaultJson::Arr(vec![default_node("PVar", [name.as_str().into()])]);
                Some(default_node("ELam", [patterns, self.portable_law_operand(body, &scope)?]))
            }
            _ => None,
        }
    }

    fn portable_law_global(&self, identity: &str) -> Option<DefaultJson> {
        let (owner, name) = identity.rsplit_once('.')?;
        let value = self.qualified.get(&(owner.to_string(), name.to_string()))?;
        let constructor = matches!(value.kind, ValueKind::Ctor { .. } | ValueKind::BoolLit(_));
        let name = self.default_value(value)?;
        if constructor {
            Some(default_node("ECon", [name.into(), default_node("EArgsEnd", [])]))
        } else {
            Some(default_node("EVar", [name.into()]))
        }
    }

    fn default_value(&self, value: &ValueInfo) -> Option<String> {
        match value.kind {
            ValueKind::BoolLit(truth) => Some(if truth { "True" } else { "False" }.into()),
            ValueKind::Method { idx } if value.module != "<builtin>" => {
                let (_, class) = value.scheme.ctx.first()?;
                let signature = self.qualified_sigs.values().find(|signature| {
                    signature.module == value.module
                        && self.signature_key(&signature.module, &signature.name) == class.class
                        && signature
                            .methods
                            .get(idx)
                            .is_some_and(|(name, _)| name == &value.name)
                })?;
                Some(interface_global(&format!(
                    "{}.{}.{}",
                    signature.module, signature.name, value.name
                )))
            }
            ValueKind::TopFn
            | ValueKind::StageFn
            | ValueKind::Ctor { .. }
            | ValueKind::Foreign { .. }
            | ValueKind::Prim(_)
            | ValueKind::PrimDecl { .. }
                if value.module != "<builtin>" =>
            {
                Some(interface_global(&format!("{}.{}", value.module, value.name)))
            }
            _ => None,
        }
    }

    #[crate::grows_stack]
    fn default_pattern<'a>(
        &self,
        pattern: &'a ast::Pat,
        locals: &mut Vec<&'a str>,
    ) -> Option<DefaultJson> {
        match pattern {
            ast::Pat::Var(name, _) => {
                if name.local_binding().is_some() || name.text.contains('.') {
                    return None;
                }
                locals.push(&name.text);
                Some(default_node("PVar", [name.text.as_str().into()]))
            }
            ast::Pat::Wild(_) => Some(default_node("PWild", [])),
            ast::Pat::Int(text, _) => Some(default_node("PLitInt", [text.into()])),
            ast::Pat::Str(text, _) => Some(default_node("PLitStr", [text.into()])),
            ast::Pat::Cons(head, tail, _) => {
                let h = self.default_pattern(head, locals)?;
                let t = self.default_pattern(tail, locals)?;
                let spine = default_node(
                    "PArg",
                    [h, default_node("PArg", [t, default_node("PArgsEnd", [])])],
                );
                Some(default_node("PCon", ["data/core.Cons".into(), spine]))
            }
            ast::Pat::As(name, inner, _)
                if name.local_binding().is_none() && !name.text.contains('.') =>
            {
                locals.push(&name.text);
                Some(default_node(
                    "PAs",
                    [(&name.text).into(), self.default_pattern(inner, locals)?],
                ))
            }
            ast::Pat::Con(path, fields, span) => {
                let name = self.default_value(&self.resolve_con(path, *span).ok()?)?;
                let mut tail = default_node("PArgsEnd", []);
                for field in fields.iter().rev() {
                    tail = default_node("PArg", [self.default_pattern(field, locals)?, tail]);
                }
                Some(default_node("PCon", [name.into(), tail]))
            }
            _ => None,
        }
    }

    #[crate::grows_stack]
    fn default_term(&self, term: &ast::Term, locals: &[&str]) -> Option<DefaultJson> {
        match term {
            ast::Term::Var(path) => {
                if path.name.local_binding().is_some() {
                    return None;
                }
                let unqualified_local = path.quals.is_empty()
                    && path.name.resolved_binding().is_none()
                    && path.name.declaration_binding().is_none()
                    && path.name.scoped_reference().is_none()
                    && locals.contains(&path.name.text.as_str());
                let name = if unqualified_local {
                    path.name.text.clone()
                } else {
                    self.default_value(&self.resolve_var(path, path.span()).ok()?)?
                };
                Some(default_node("EVar", [name.into()]))
            }
            ast::Term::Con(path) => {
                let name = self.default_value(&self.resolve_con(path, path.span()).ok()?)?;
                Some(default_node(
                    "ECon",
                    [name.into(), default_node("EArgsEnd", [])],
                ))
            }
            ast::Term::Unit(_) => Some(default_node("EUnit", [])),
            ast::Term::Int(text, _) => Some(default_node("ELitInt", [text.into()])),
            ast::Term::Neg(value, _) => {
                Some(default_node("ENeg", [self.default_term(value, locals)?]))
            }
            ast::Term::Ann(value, annotation, _) => Some(default_node(
                "EAnn",
                [
                    self.default_term(value, locals)?,
                    self.default_type(annotation)?,
                ],
            )),
            ast::Term::Lam(patterns, body, _) => {
                let mut scope = locals.to_vec();
                let patterns = patterns
                    .iter()
                    .map(|pattern| self.default_pattern(pattern, &mut scope))
                    .collect::<Option<Vec<_>>>()?;
                Some(default_node(
                    "ELam",
                    [DefaultJson::Arr(patterns), self.default_term(body, &scope)?],
                ))
            }
            ast::Term::App(function, arguments, _) => {
                let mut result = self.default_term(function, locals)?;
                for argument in arguments {
                    result = default_node("EApp", [result, self.default_term(argument, locals)?]);
                }
                Some(result)
            }
            ast::Term::Case(subject, alternatives, _) => {
                let mut rows = Vec::with_capacity(alternatives.len());
                for alternative in alternatives {
                    let ast::Alt::Arm(alternative) = alternative else {
                        return None;
                    };
                    if !alternative.attrs.is_empty() || alternative.guard.is_some() {
                        return None;
                    }
                    let mut scope = locals.to_vec();
                    let pattern = self.default_pattern(&alternative.pat, &mut scope)?;
                    let body = self.default_term(&alternative.body, &scope)?;
                    rows.push(default_node("EAlt", [pattern, body]));
                }
                Some(default_node(
                    "ECase",
                    [self.default_term(subject, locals)?, DefaultJson::Arr(rows)],
                ))
            }
            ast::Term::If {
                cond,
                then,
                els,
                cond_attrs,
                then_attrs,
                else_attrs,
                ..
            } if cond_attrs.is_empty() && then_attrs.is_empty() && else_attrs.is_empty() => {
                Some(default_node(
                    "EIf",
                    [
                        self.default_term(cond, locals)?,
                        self.default_term(then, locals)?,
                        self.default_term(els, locals)?,
                    ],
                ))
            }
            _ => None,
        }
    }

    #[crate::grows_stack]
    fn default_type(&self, annotation: &ast::Type) -> Option<DefaultJson> {
        match annotation {
            ast::Type::Var(name, _) => Some(default_node("TName", [(&name.text).into()])),
            ast::Type::Con(path, _) => {
                let kind = self.lookup_type_path(path).ok()?;
                let identity = if kind.module == "<builtin>" {
                    kind.name
                } else {
                    interface_global(&kind.identity)
                };
                Some(default_node("TName", [identity.into()]))
            }
            ast::Type::Unit(_) => Some(default_node("TName", ["Unit".into()])),
            ast::Type::App(function, argument, _) => Some(default_node(
                "TApp",
                [
                    self.default_type(function)?,
                    default_node(
                        "TArg",
                        [self.default_type(argument)?, default_node("TArgsEnd", [])],
                    ),
                ],
            )),
            ast::Type::Fun {
                arg,
                res,
                mult: None,
                ..
            } if !matches!(res.as_ref(), ast::Type::Comp(..)) => Some(default_node(
                "TFun",
                [self.default_type(arg)?, self.default_type(res)?],
            )),
            _ => None,
        }
    }
}
