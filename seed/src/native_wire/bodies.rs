//! Decode one ordinary `DFun` only when the compile-time evaluator calls
//! it. The declaration table is already admitted. This reader consumes
//! just the selected row's provenance, in the encoder's visitation order.
use super::{array, err, parts, unspine, Decoder, J, R};
use super::types::bound_name;
use crate::ast::{self, LocalDecl, Name, Pat, RefKind, Term};
use crate::interface::{interface_global, Iface};
use crate::lexer::Span;

pub(crate) fn equations(iface: &Iface, name: &str) -> R<Vec<ast::Equation>> {
    let id = format!("{}.{name}", iface.module);
    let symbol = interface_global(&id);
    let Some(J::Obj(table)) = iface.exports.extra.get("native_module") else {
        return Err(err("missing native declaration table"));
    };
    let (index, clauses) = array(&table["declarations"])?.iter().enumerate().find_map(|(i, row)| {
        match parts(row).ok()? {
            ("DFun", [J::Str(member), clauses]) if member == &symbol => Some((i, clauses)),
            _ => None,
        }
    }).ok_or_else(|| err(&format!("no portable compile-time body for `{id}`")))?;
    let origin = iface.provenance.as_ref().ok_or_else(|| err("missing body provenance"))?;
    let row = super::provenance_rows(origin)?.1.get(index).ok_or_else(|| err("missing body location"))?;
    let (_, spans) = super::provenance_row(row)?;
    let mut decoder = Decoder::new(&spans);
    let equations = decode_clauses(&mut decoder, name, clauses)?;
    decoder.finish()?;
    Ok(equations)
}

/// The instance header is already admitted. Decode only this dictionary's
/// method groups, consuming the parallel locations in `declarations_stream`
/// order: context and target, signatures, sorted methods, then parameters.
pub(crate) fn instance_methods(iface: &Iface, name: &str) -> R<Vec<ast::Equation>> {
    let id = format!("{}.{name}", iface.module);
    let symbol = interface_global(&id);
    let Some(J::Obj(table)) = iface.exports.extra.get("native_module") else {
        return Err(err("missing native declaration table"));
    };
    let origin = iface.provenance.as_ref().ok_or_else(|| err("missing instance provenance"))?;
    for (i, row) in array(&table["declarations"])?.iter().enumerate() {
        let ("DInstance", [_, J::Str(member), params, target, members]) = parts(row)? else { continue };
        if member != &symbol { continue; }
        let location = super::provenance_rows(origin)?.1.get(i).ok_or_else(|| err("missing instance location"))?;
        let (_, spans) = super::provenance_row(location)?;
        let mut decoder = Decoder::new(&spans);
        // `TUsing` is synthesized from the context, with no span of its own.
        if let ("TUsing", [context, ty]) = parts(target)? {
            decoder.bounds(context)?;
            decoder.ty(ty)?;
        } else {
            decoder.ty(target)?;
        }
        let mut methods = Vec::new();
        for method in array(members)? {
            match parts(method)? {
                ("DSig", [_, ty]) => { decoder.ty(ty)?; }
                ("DFun", [J::Str(label), clauses]) => {
                    methods.extend(decode_clauses(&mut decoder, label, clauses)?);
                }
                _ => return Err(err("malformed instance member")),
            }
        }
        decoder.params(params)?;
        decoder.finish()?;
        return Ok(methods);
    }
    Err(err(&format!("no portable compile-time methods for `{id}`")))
}

fn decode_clauses(decoder: &mut Decoder<'_>, name: &str, clauses: &J) -> R<Vec<ast::Equation>> {
    let mut equations = Vec::new();
    for clause in array(clauses)? {
        let [patterns, body] = array(clause)? else { return Err(err("invalid function clause")) };
        let span = decoder.span()?;
        let name = Name::new(name, decoder.span()?);
        let pats = decoder.body_patterns(patterns)?;
        let (locals, body) = match parts(body)? {
            ("ELocalGroup", [bindings, guarded]) if matches!(parts(guarded)?, ("EGuarded", _)) => {
                decoder.span()?;
                let locals = array(bindings)?.iter().map(|d| decoder.body_binding(d)).collect::<R<_>>()?;
                (locals, guarded)
            }
            _ => (Vec::new(), body),
        };
        let (body, guard) = decoder.guarded_body(body)?;
        equations.push(ast::Equation { name, span, pats, body, guard, attrs: Vec::new(), locals });
    }
    Ok(equations)
}

fn reference(value: &J, span: Span) -> R<Name> {
    let spelling = super::text(value)?;
    // Builtin decision nodes are kernel forms, not user-defined names.
    // Do not turn one into a bare identifier in the consumer's scope.
    if spelling.starts_with("b.") { return Err(err("unsupported kernel reference in compile-time body")); }
    bound_name(RefKind::Value, spelling, span)
}

impl Decoder<'_> {
    fn body_patterns(&mut self, value: &J) -> R<Vec<Pat>> {
        array(value)?.iter().map(|p| self.body_pattern(p)).collect()
    }

    #[crate::grows_stack]
    fn body_pattern(&mut self, value: &J) -> R<Pat> {
        let span = self.span()?;
        Ok(match parts(value)? {
            ("PVar", [n]) => Pat::Var(Name::new(super::text(n)?, span), span),
            ("PWild", []) => Pat::Wild(span),
            ("PLitInt", [s]) => Pat::Int(super::text(s)?.into(), span),
            ("PLitStr", [s]) => Pat::Str(super::text(s)?.into(), span),
            ("PLitSym", [s]) => Pat::Sym(super::text(s)?.into(), span),
            ("PCon", [n, args]) => {
                let segments = vec![reference(n, span)?];
                let args = unspine(args, "PArg", "PArgsEnd")?.into_iter()
                    .map(|p| self.body_pattern(p)).collect::<R<_>>()?;
                Pat::Con(ast::ConPath { segments }, args, span)
            }
            ("PAs", [n, pat]) => Pat::As(Name::new(super::text(n)?, span), Box::new(self.body_pattern(pat)?), span),
            ("PTuple", [items]) if array(items)?.is_empty() => Pat::Unit(span),
            ("PTuple", [items]) => Pat::Tuple(self.body_patterns(items)?, span),
            ("PList", [items]) => Pat::List(self.body_patterns(items)?, span),
            ("PCons", [h, t]) => Pat::Cons(Box::new(self.body_pattern(h)?), Box::new(self.body_pattern(t)?), span),
            _ => return Err(err("unsupported function pattern")),
        })
    }

    fn guarded_body(&mut self, value: &J) -> R<(Term, Option<Term>)> {
        match parts(value)? {
            ("EGuarded", [guard, body]) => Ok((self.body_term(body)?, Some(self.body_term(guard)?))),
            _ => Ok((self.body_term(value)?, None)),
        }
    }

    fn body_binding(&mut self, value: &J) -> R<LocalDecl> {
        let span = self.span()?;
        Ok(match parts(value)? {
            ("ELocalSignature", [name, ty]) => LocalDecl::Sig {
                name: Name::new(super::text(name)?, span), ty: self.ty(ty)?, span,
            },
            ("ELocalStrict", [pat, body]) => {
                let body = self.body_term(body)?;
                let pat = self.body_pattern(pat)?;
                match pat {
                    Pat::Var(name, _) => LocalDecl::Eq { name, pats: Vec::new(), body, span },
                    pat => LocalDecl::Bind { pat, body, span },
                }
            }
            ("ELocalMemo", [name, body]) => {
                let body = self.body_term(body)?;
                let pat = Pat::Var(Name::new(super::text(name)?, span), self.span()?);
                LocalDecl::Lazy { pat, body, span }
            }
            _ => return Err(err("unsupported function binding")),
        })
    }

    #[crate::grows_stack]
    fn body_term(&mut self, value: &J) -> R<Term> {
        let span = self.span()?;
        Ok(match parts(value)? {
            ("EVar", [n]) => Term::Var(ast::VarPath { quals: Vec::new(), name: reference(n, span)? }),
            ("ECon", [n, args]) if matches!(parts(args)?, ("EArgsEnd", [])) => {
                Term::Con(ast::ConPath { segments: vec![reference(n, span)?] })
            }
            ("EUnit", []) => Term::Unit(span),
            ("ELitInt", [s]) => Term::Int(super::text(s)?.into(), span),
            ("ELitFloat", [s]) => Term::Float(super::text(s)?.into(), span),
            ("ELitChar", [s]) => Term::Char(super::text(s)?.into(), span),
            ("ELitStr", [s]) => Term::Str(super::text(s)?.into(), span),
            ("ELitSym", [s]) => Term::Sym(super::text(s)?.into(), span),
            ("EApp", [f, x]) => {
                let f = self.body_term(f)?;
                let x = self.body_term(x)?;
                match f {
                    Term::App(head, mut args, _) => { args.push(x); Term::App(head, args, span) }
                    head => Term::App(Box::new(head), vec![x], span),
                }
            }
            ("EBin", [op, lhs, rhs]) => {
                let lhs = self.body_term(lhs)?;
                let op = reference(op, self.span()?)?;
                let rhs = self.body_term(rhs)?;
                Term::Infix(vec![lhs, rhs], vec![op], span)
            }
            ("ELam", [patterns, body]) => Term::Lam(self.body_patterns(patterns)?, Box::new(self.body_term(body)?), span),
            ("EIf", [c, t, e]) => Term::If {
                cond: Box::new(self.body_term(c)?), then: Box::new(self.body_term(t)?), els: Box::new(self.body_term(e)?),
                cond_attrs: Default::default(), then_attrs: Default::default(), else_attrs: Default::default(), span,
            },
            ("ECase", [subject, arms]) => {
                let mut alts = Vec::new();
                for arm in array(arms)? {
                    let ("EAlt", [pat, body]) = parts(arm)? else { return Err(err("invalid function alternative")) };
                    let span = self.span()?;
                    let pat = self.body_pattern(pat)?;
                    let (body, guard) = self.guarded_body(body)?;
                    alts.push(ast::Alt::Arm(ast::AltArm { attrs: Vec::new(), pat, guard, guard_attrs: Vec::new(), body, span }));
                }
                Term::Case(Box::new(self.body_term(subject)?), alts, span)
            }
            (tag @ ("ELetRec" | "ELocalGroup"), [bindings, body]) => {
                let decls = array(bindings)?.iter().map(|d| self.body_binding(d)).collect::<R<_>>()?;
                let body = Box::new(self.body_term(body)?);
                if tag == "ELetRec" { Term::Letrec(decls, body, span) } else { Term::Let(decls, body, span) }
            }
            ("EAnn", [v, ty]) => Term::Ann(Box::new(self.body_term(v)?), Box::new(self.ty(ty)?), span),
            ("ENeg", [v]) => Term::Neg(Box::new(self.body_term(v)?), span),
            (tag @ ("ETuple" | "EList"), [items]) => {
                let items = array(items)?.iter().map(|t| self.body_term(t)).collect::<R<_>>()?;
                if tag == "ETuple" { Term::Tuple(items, span) } else { Term::List(items, span) }
            }
            ("EProject", [v, label]) => Term::Proj(Box::new(self.body_term(v)?), self.name(label)?, span),
            ("ERecord", [ctor, fields]) => {
                let con = Some(ast::ConPath { segments: vec![reference(ctor, span)?] });
                let mut items = Vec::new();
                for field in array(fields)? {
                    let ("ERecordField", [label, v]) = parts(field)? else { return Err(err("invalid record initializer")) };
                    let name = self.name(label)?;
                    let span = name.span;
                    let value = Some(self.body_term(v)?);
                    items.push(ast::RecordFieldInit::Field { path: vec![ast::OpticSeg::Field(name)], value, span });
                }
                Term::Record { con, fields: items, spread: None, span }
            }
            _ => return Err(err("unsupported expression in compile-time body")),
        })
    }
}
