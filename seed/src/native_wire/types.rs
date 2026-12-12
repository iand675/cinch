//! Type syntax in a native declaration table (schema 2): one tag per
//! `ast::Type` form, every field kept, so a decoded type is the type that was
//! written. Global references are interface identities; type variables and
//! names the checker resolves in the module's own scope keep their spelling.
//! Spans do not appear here: the encoder records them in visiting order
//! into the provenance table, outside the contract hash, and the decoder
//! consumes them in the same order.
//!
//! ```text
//! TVar name | TCon kind ref | TUnit | TAp f a | TComp row t
//! TArrow usage? a r | TDepArrow name usage? a r | TForall [binder] t
//! TUsing [oblig] t | TRefine binder base pred | TSigma name a b
//! TExists name a b | TLam name t | TTuple [t] | TList [t]
//! TInfixChain [t] [op] | TNum digits | TStr text | TVia t ref | TProj t field
//! binder = [name, inferred, kind?]
//! oblig  = OClass name? ref [t] | OPred t
//! row    = Row [[ref, [name], t?]] tail?
//! ```
//!
//! `kind` on `TCon` is `T` (a type, alias or class) or `V` (a value used at
//! the type level). A `ref` is an `i.` identity or a builtin spelling.
use super::{array, boolean, builtin, err, local, node, parts, raw, text, Encoder, R, J};
use crate::ast::{self, Name, RefKind, Type};
use crate::lexer::Span;

fn usage(value: &Option<Box<Name>>, encoder: &Encoder<'_>) -> J {
    match value {
        Some(name) => {
            encoder.at(name.span);
            name.text.as_str().into()
        }
        None => J::Null,
    }
}

impl Encoder<'_> {
    /// Record one span of the node being encoded.
    pub(super) fn at(&self, span: Span) {
        self.spans.borrow_mut().push(span);
    }

    pub(super) fn reference(&self, kind: RefKind, path: &ast::ConPath) -> R<J> {
        self.at(path.span());
        Ok(self.global(kind, path)?.into())
    }

    #[crate::grows_stack]
    pub(super) fn ty(&self, ty: &Type) -> R<J> {
        if let Type::Var(n, _) = ty {
            if n.local_binding().is_some() || n.declaration_binding().is_some() {
                return Err(err("nonportable lexical type handle"));
            }
        }
        self.at(ty.span());
        Ok(match ty {
            Type::Var(n, _) => {
                self.at(n.span);
                node("TVar", [local(&n.text)?.into()])
            }
            Type::Con(path, _) => {
                let (kind, tag) = match self.global(RefKind::Type, path) {
                    Ok(_) => (RefKind::Type, "T"),
                    Err(_) => (RefKind::Value, "V"),
                };
                node("TCon", [tag.into(), self.reference(kind, path)?])
            }
            Type::Unit(_) => node("TUnit", []),
            Type::App(f, a, _) => node("TAp", [self.ty(f)?, self.ty(a)?]),
            Type::Comp(row, inner, _) => node("TComp", [self.row(row)?, self.ty(inner)?]),
            Type::Fun { arg, mult, res, .. } => {
                let usage = usage(mult, self);
                node("TArrow", [usage, self.ty(arg)?, self.ty(res)?])
            }
            Type::DepFun(n, arg, mult, res, _) => {
                self.at(n.span);
                let usage = usage(mult, self);
                node("TDepArrow", [local(&n.text)?.into(), usage, self.ty(arg)?, self.ty(res)?])
            }
            Type::Forall(binders, body, _) => node("TForall", [self.params(binders)?, self.ty(body)?]),
            Type::Constraint(bounds, body, _) => node("TUsing", [self.bounds(bounds)?, self.ty(body)?]),
            Type::Refine { binder, base, pred, .. } => {
                self.at(binder.span);
                node("TRefine", [local(&binder.text)?.into(), self.ty(base)?, self.ty(pred)?])
            }
            Type::Sigma(n, a, b, _) | Type::Exists(n, a, b, _) => {
                self.at(n.span);
                let tag = if matches!(ty, Type::Sigma(..)) { "TSigma" } else { "TExists" };
                node(tag, [local(&n.text)?.into(), self.ty(a)?, self.ty(b)?])
            }
            Type::Lam(n, body, _) => {
                self.at(n.span);
                node("TLam", [local(&n.text)?.into(), self.ty(body)?])
            }
            Type::Tuple(items, _) | Type::List(items, _) => {
                let tag = if matches!(ty, Type::Tuple(..)) { "TTuple" } else { "TList" };
                node(tag, [J::Arr(items.iter().map(|t| self.ty(t)).collect::<R<_>>()?)])
            }
            Type::Infix(items, ops, _) => {
                let items = J::Arr(items.iter().map(|t| self.ty(t)).collect::<R<_>>()?);
                let ops = ops.iter().map(|op| {
                    self.at(op.span);
                    J::from(op.text.as_str())
                }).collect();
                node("TInfixChain", [items, J::Arr(ops)])
            }
            Type::Num(digits, _) => node("TNum", [digits.as_str().into()]),
            Type::StrLit(value, _) => node("TStr", [value.as_str().into()]),
            Type::Via(inner, path, _) => node("TVia", [self.ty(inner)?, self.reference(RefKind::Type, path)?]),
            Type::Proj(inner, field, _) => {
                let inner = self.ty(inner)?;
                self.at(field.span);
                node("TProj", [inner, local(&field.text)?.into()])
            }
            Type::Splice(term, _) => node("TSplice", [self.splice_expression(term)?]),
            Type::Elaborated(..) | Type::IndexOperand(..) | Type::IndexAnnotated(..)
            | Type::SpliceConstraint(..) => {
                return Err(err("unsupported native source type"))
            }
        })
    }

    #[crate::grows_stack]
    pub(super) fn row(&self, row: &ast::EffectRow) -> R<J> {
        self.at(row.span);
        let mut labels = Vec::with_capacity(row.labels.len());
        for (index, (label, names)) in row.labels.iter().enumerate() {
            let reference = self.reference(RefKind::Effect, label)?;
            let names = names.iter().map(|n| {
                self.at(n.span);
                Ok(J::from(local(&n.text)?))
            }).collect::<R<Vec<_>>>()?;
            let argument = match row.label_tys.get(index).and_then(Option::as_ref) {
                Some(ty) => self.ty(ty)?,
                None => J::Null,
            };
            labels.push(J::Arr(vec![reference, J::Arr(names), argument]));
        }
        let tail = match &row.tail {
            Some(n) => {
                self.at(n.span);
                J::from(local(&n.text)?)
            }
            None => J::Null,
        };
        let typed = row.label_tys.len() == row.labels.len();
        if !typed && !row.label_tys.is_empty() {
            return Err(err("effect row with partial label types"));
        }
        Ok(node("Row", [J::Arr(labels), tail, typed.into()]))
    }

    #[crate::grows_stack]
    pub(super) fn bounds(&self, bounds: &[ast::Oblig]) -> R<J> {
        let mut rows = Vec::with_capacity(bounds.len());
        for bound in bounds {
            rows.push(match bound {
                ast::Oblig::Class(c) => {
                    self.at(c.span);
                    let name = match &c.name {
                        Some(n) => {
                            self.at(n.span);
                            J::from(local(&n.text)?)
                        }
                        None => J::Null,
                    };
                    let class = self.reference(RefKind::Type, &c.class)?;
                    let args = c.args.iter().map(|t| self.ty(t)).collect::<R<Vec<_>>>()?;
                    node("OClass", [name, class, J::Arr(args)])
                }
                ast::Oblig::Pred(ty) => node("OPred", [self.ty(ty)?]),
                _ => return Err(err("unsupported obligation")),
            });
        }
        Ok(J::Arr(rows))
    }

    pub(super) fn params(&self, params: &[ast::TypeBinder]) -> R<J> {
        Ok(J::Arr(params.iter().map(|p| {
            self.at(p.name.span);
            Ok(J::Arr(vec![
                local(&p.name.text)?.into(),
                p.is_inferred().into(),
                match &p.ann { Some(ty) => self.ty(ty)?, None => J::Null },
            ]))
        }).collect::<R<Vec<_>>>()?))
    }
}

/// A reference string's syntax: an `i.` identity or a builtin spelling.
pub(super) fn reference_syntax(value: &J) -> R<()> {
    let name = text(value)?;
    if name.starts_with("i.") { raw(name)?; } else if !builtin(name) && local(name).is_err() {
        return Err(err("invalid reference"));
    }
    Ok(())
}

#[crate::grows_stack]
pub(super) fn type_syntax(value: &J) -> R<()> {
    match parts(value)? {
        ("TVar", [name]) => { local(text(name)?)?; }
        ("TCon", [kind, reference]) => {
            if !matches!(text(kind)?, "T" | "V") { return Err(err("invalid reference kind")); }
            reference_syntax(reference)?;
        }
        ("TUnit", []) => {}
        ("TSplice", [term]) => super::terms::term_syntax(term)?,
        ("TAp", [f, a]) => { type_syntax(f)?; type_syntax(a)?; }
        ("TComp", [row, t]) => { row_syntax(row)?; type_syntax(t)?; }
        ("TArrow", [usage, a, r]) => { usage_syntax(usage)?; type_syntax(a)?; type_syntax(r)?; }
        ("TDepArrow", [name, usage, a, r]) => { local(text(name)?)?; usage_syntax(usage)?; type_syntax(a)?; type_syntax(r)?; }
        ("TForall", [binders, body]) => { params_syntax(binders)?; type_syntax(body)?; }
        ("TUsing", [bounds, body]) => { bounds_syntax(bounds)?; type_syntax(body)?; }
        ("TRefine", [name, base, pred]) => { local(text(name)?)?; type_syntax(base)?; type_syntax(pred)?; }
        ("TSigma" | "TExists", [name, a, b]) => { local(text(name)?)?; type_syntax(a)?; type_syntax(b)?; }
        ("TLam", [name, body]) => { local(text(name)?)?; type_syntax(body)?; }
        ("TTuple" | "TList", [items]) => { for item in array(items)? { type_syntax(item)?; } }
        ("TInfixChain", [items, ops]) => {
            let items = array(items)?;
            let ops = array(ops)?;
            if items.len() != ops.len() + 1 { return Err(err("malformed infix chain")); }
            for item in items { type_syntax(item)?; }
            for op in ops { text(op)?; }
        }
        ("TNum", [digits]) => {
            let digits = text(digits)?;
            // The lexer's integer spelling: decimal, hex or binary, with
            // separators and an optional sign.
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
                return Err(err("invalid type numeral"));
            }
        }
        ("TStr", [value]) => { text(value)?; }
        ("TVia", [t, reference]) => { type_syntax(t)?; reference_syntax(reference)?; }
        ("TProj", [t, field]) => { type_syntax(t)?; local(text(field)?)?; }
        _ => return Err(err("unsupported or malformed type node")),
    }
    Ok(())
}

fn usage_syntax(value: &J) -> R<()> {
    if !matches!(value, J::Null) && crate::types::Mult::parse(text(value)?).is_none() {
        return Err(err("invalid arrow usage"));
    }
    Ok(())
}

#[crate::grows_stack]
pub(super) fn row_syntax(value: &J) -> R<()> {
    let ("Row", [labels, tail, typed]) = parts(value)? else { return Err(err("expected effect row")) };
    let typed = boolean(typed)?;
    for label in array(labels)? {
        let [reference, names, argument] = array(label)? else { return Err(err("invalid effect label")) };
        reference_syntax(reference)?;
        for name in array(names)? { local(text(name)?)?; }
        if !matches!(argument, J::Null) {
            if !typed { return Err(err("label argument in an untyped row")); }
            type_syntax(argument)?;
        }
    }
    if !matches!(tail, J::Null) { local(text(tail)?)?; }
    Ok(())
}

#[crate::grows_stack]
pub(super) fn bounds_syntax(value: &J) -> R<()> {
    for bound in array(value)? {
        match parts(bound)? {
            ("OClass", [name, class, args]) => {
                if !matches!(name, J::Null) { local(text(name)?)?; }
                reference_syntax(class)?;
                for arg in array(args)? { type_syntax(arg)?; }
            }
            ("OPred", [ty]) => type_syntax(ty)?,
            _ => return Err(err("invalid obligation")),
        }
    }
    Ok(())
}

pub(super) fn params_syntax(value: &J) -> R<()> {
    let mut seen = std::collections::BTreeSet::new();
    for row in array(value)? {
        let [label, flag, kind] = array(row)? else { return Err(err("invalid parameter arity")) };
        if !seen.insert(local(text(label)?)?) { return Err(err("duplicate type parameter")); }
        boolean(flag)?;
        if !matches!(kind, J::Null) { type_syntax(kind)?; }
    }
    Ok(())
}

/// Rebuilds syntax from a table, taking each recorded span in the order the
/// encoder recorded it.
pub(crate) struct Decoder<'a> {
    spans: std::slice::Iter<'a, Span>,
}

impl<'a> Decoder<'a> {
    pub(crate) fn new(spans: &'a [Span]) -> Self {
        Decoder { spans: spans.iter() }
    }

    pub(crate) fn span(&mut self) -> R<Span> {
        self.spans.next().copied().ok_or_else(|| err("provenance has fewer spans than the syntax"))
    }

    /// Every recorded span was consumed.
    pub(crate) fn finish(mut self) -> R<()> {
        match self.spans.next() {
            None => Ok(()),
            Some(_) => Err(err("provenance has more spans than the syntax")),
        }
    }

    pub(crate) fn name(&mut self, value: &J) -> R<Name> {
        let span = self.span()?;
        Ok(Name::new(text(value)?, span))
    }

    /// A reference: an identity becomes its member name bound to its
    /// defining module, a builtin spelling stays a plain name.
    pub(crate) fn reference(&mut self, kind: RefKind, value: &J) -> R<ast::ConPath> {
        let span = self.span()?;
        Ok(ast::ConPath { segments: vec![bound_name(kind, text(value)?, span)?] })
    }

    #[crate::grows_stack]
    pub(crate) fn ty(&mut self, value: &J) -> R<Type> {
        let span = self.span()?;
        Ok(match parts(value)? {
            ("TVar", [name]) => Type::Var(self.name(name)?, span),
            ("TCon", [kind, reference]) => {
                let kind = if text(kind)? == "T" { RefKind::Type } else { RefKind::Value };
                Type::Con(self.reference(kind, reference)?, span)
            }
            ("TUnit", []) => Type::Unit(span),
            ("TSplice", [term]) => Type::Splice(Box::new(self.term(term)?), span),
            ("TAp", [f, a]) => Type::App(Box::new(self.ty(f)?), Box::new(self.ty(a)?), span),
            ("TComp", [row, t]) => Type::Comp(self.row(row)?, Box::new(self.ty(t)?), span),
            ("TArrow", [usage, a, r]) => {
                let mult = self.usage(usage)?;
                Type::Fun { arg: Box::new(self.ty(a)?), mult, res: Box::new(self.ty(r)?), span }
            }
            ("TDepArrow", [name, usage, a, r]) => {
                let name = self.name(name)?;
                let mult = self.usage(usage)?;
                Type::DepFun(name, Box::new(self.ty(a)?), mult, Box::new(self.ty(r)?), span)
            }
            ("TForall", [binders, body]) => Type::Forall(self.params(binders)?, Box::new(self.ty(body)?), span),
            ("TUsing", [bounds, body]) => Type::Constraint(self.bounds(bounds)?, Box::new(self.ty(body)?), span),
            ("TRefine", [binder, base, pred]) => {
                let binder = self.name(binder)?;
                Type::Refine { binder, base: Box::new(self.ty(base)?), pred: Box::new(self.ty(pred)?), span }
            }
            ("TSigma", [name, a, b]) => {
                let name = self.name(name)?;
                Type::Sigma(name, Box::new(self.ty(a)?), Box::new(self.ty(b)?), span)
            }
            ("TExists", [name, a, b]) => {
                let name = self.name(name)?;
                Type::Exists(name, Box::new(self.ty(a)?), Box::new(self.ty(b)?), span)
            }
            ("TLam", [name, body]) => {
                let name = self.name(name)?;
                Type::Lam(name, Box::new(self.ty(body)?), span)
            }
            ("TTuple", [items]) => Type::Tuple(self.types(items)?, span),
            ("TList", [items]) => Type::List(self.types(items)?, span),
            ("TInfixChain", [items, ops]) => {
                let items = self.types(items)?;
                let ops = array(ops)?.iter().map(|op| self.name(op)).collect::<R<Vec<_>>>()?;
                Type::Infix(items, ops, span)
            }
            ("TNum", [digits]) => Type::Num(text(digits)?.to_string(), span),
            ("TStr", [value]) => Type::StrLit(text(value)?.to_string(), span),
            ("TVia", [t, reference]) => {
                let inner = self.ty(t)?;
                Type::Via(Box::new(inner), self.reference(RefKind::Type, reference)?, span)
            }
            ("TProj", [t, field]) => {
                let inner = self.ty(t)?;
                Type::Proj(Box::new(inner), self.name(field)?, span)
            }
            _ => return Err(err("unsupported or malformed type node")),
        })
    }

    pub(super) fn types(&mut self, items: &J) -> R<Vec<Type>> {
        array(items)?.iter().map(|t| self.ty(t)).collect()
    }

    fn usage(&mut self, value: &J) -> R<Option<Box<Name>>> {
        match value {
            J::Null => Ok(None),
            other => Ok(Some(Box::new(self.name(other)?))),
        }
    }

    #[crate::grows_stack]
    pub(crate) fn row(&mut self, value: &J) -> R<ast::EffectRow> {
        let span = self.span()?;
        let ("Row", [labels, tail, typed]) = parts(value)? else { return Err(err("expected effect row")) };
        let typed = boolean(typed)?;
        let mut out_labels = Vec::new();
        let mut label_tys = Vec::new();
        for label in array(labels)? {
            let [reference, names, argument] = array(label)? else { return Err(err("invalid effect label")) };
            let path = self.reference(RefKind::Effect, reference)?;
            let names = array(names)?.iter().map(|n| self.name(n)).collect::<R<Vec<_>>>()?;
            let argument = match argument { J::Null => None, ty => Some(self.ty(ty)?) };
            out_labels.push((path, names));
            label_tys.push(argument);
        }
        let tail = match tail { J::Null => None, name => Some(self.name(name)?) };
        if !typed { label_tys.clear(); }
        Ok(ast::EffectRow { labels: out_labels, label_tys, tail, span })
    }

    #[crate::grows_stack]
    pub(crate) fn bounds(&mut self, value: &J) -> R<Vec<ast::Oblig>> {
        array(value)?.iter().map(|bound| Ok(match parts(bound)? {
            ("OClass", [name, class, args]) => {
                let span = self.span()?;
                let name = match name { J::Null => None, n => Some(self.name(n)?) };
                let class = self.reference(RefKind::Type, class)?;
                let args = self.types(args)?;
                ast::Oblig::Class(ast::Constraint { name, class, args, span })
            }
            ("OPred", [ty]) => ast::Oblig::Pred(self.ty(ty)?),
            _ => return Err(err("invalid obligation")),
        })).collect()
    }

    pub(crate) fn params(&mut self, value: &J) -> R<Vec<ast::TypeBinder>> {
        array(value)?.iter().map(|row| {
            let [label, flag, kind] = array(row)? else { return Err(err("invalid parameter arity")) };
            let name = self.name(label)?;
            let specificity = if boolean(flag)? { ast::Specificity::Inferred } else { ast::Specificity::Specified };
            let ann = match kind { J::Null => None, ty => Some(self.ty(ty)?) };
            Ok(ast::TypeBinder { name, ann, specificity })
        }).collect()
    }
}

/// A name for a reference: an identity's member bound to its defining
/// module, so the checker resolves it without the module's scope; a
/// builtin spelling stays a plain name.
pub(crate) fn bound_name(kind: RefKind, reference: &str, span: Span) -> R<Name> {
    if !reference.starts_with("i.") {
        return Ok(Name::new(reference, span));
    }
    let identity = raw(reference)?;
    let (module, member) = identity.split_once('.').ok_or_else(|| err("identity has no member"))?;
    // A class method's identity is `module.Class.method`; the value it
    // names is the method, declared in its class's module.
    let member = match kind {
        RefKind::Value => member.rsplit('.').next().unwrap_or(member),
        _ => member,
    };
    let name = Name::new(member, span);
    name.record_binding(kind, module, member);
    Ok(name)
}
