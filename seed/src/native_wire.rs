//! Definition-site source syntax for native compile-time execution.
//! This interchange format is neither typed Core nor private import authority.
//! The consuming compiler reconstructs admitted syntax and checks it normally.
use crate::ast::{self, Decl, Pat, RefKind, Term, Type};
use crate::interface::{self, JsonValue as J, ResolvedScheme};
use std::collections::{BTreeMap, BTreeSet};

type R<T> = Result<T, String>;
type Resolver<'a> = &'a dyn Fn(RefKind, &[&str]) -> Option<String>;

#[derive(Clone, Debug)]
pub(crate) struct NativeBinding {
    pub identity: String,
    pub resolved: ResolvedScheme,
    pub mutator: bool,
}

fn err(message: &str) -> String { format!("native module: {message}") }
fn node(tag: &str, fields: impl IntoIterator<Item = J>) -> J {
    J::Arr(std::iter::once(J::from(tag)).chain(fields).collect())
}
fn parts(value: &J) -> R<(&str, &[J])> {
    match value {
        J::Arr(items) => match items.split_first() {
            Some((J::Str(tag), fields)) => Ok((tag, fields)),
            _ => Err(err("expected tagged syntax node")),
        },
        _ => Err(err("expected syntax array")),
    }
}
fn array(value: &J) -> R<&[J]> { match value { J::Arr(v) => Ok(v), _ => Err(err("expected array")) } }
fn text(value: &J) -> R<&str> { match value { J::Str(v) => Ok(v), _ => Err(err("expected string")) } }
fn boolean(value: &J) -> R<bool> { match value { J::Bool(v) => Ok(*v), _ => Err(err("expected boolean")) } }
fn object<'a>(value: &'a J, keys: &[&str]) -> R<&'a BTreeMap<String, J>> {
    let J::Obj(fields) = value else { return Err(err("expected object")) };
    if fields.len() != keys.len() || keys.iter().any(|key| !fields.contains_key(*key)) {
        return Err(err("unexpected or missing object field"));
    }
    Ok(fields)
}
fn local(value: &str) -> R<&str> {
    if value.is_empty() || value.contains('.') || value.chars().any(char::is_control) {
        Err(err("invalid lexical name"))
    } else { Ok(value) }
}
fn owned<'a>(home: &str, identity: &'a str) -> R<&'a str> {
    identity.strip_prefix(home).and_then(|v| v.strip_prefix('.'))
        .filter(|v| !v.is_empty()).ok_or_else(|| err("declaration outside defining module namespace"))
}
fn raw(identity: &str) -> R<String> {
    let encoded = identity.strip_prefix("i.").ok_or_else(|| err("global identity must use i. namespace"))?;
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut rest = encoded.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        if byte == b'$' {
            if tail.len() < 2 { return Err(err("truncated identity escape")) }
            let digit = |v: u8| match v { b'0'..=b'9' => Some(v - b'0'), b'a'..=b'f' => Some(v - b'a' + 10), _ => None };
            let a = digit(tail[0]).ok_or_else(|| err("noncanonical identity escape"))?;
            let b = digit(tail[1]).ok_or_else(|| err("noncanonical identity escape"))?;
            bytes.push(a * 16 + b);
            rest = &tail[2..];
        } else if byte.is_ascii_alphanumeric() || byte == b'_' {
            bytes.push(byte); rest = tail;
        } else { return Err(err("noncanonical identity character")) }
    }
    let decoded = String::from_utf8(bytes).map_err(|_| err("invalid UTF-8 identity"))?;
    if interface::interface_global(&decoded) != identity || !decoded.contains('.') {
        return Err(err("invalid canonical defining identity"));
    }
    Ok(decoded)
}
fn builtin(name: &str) -> bool {
    crate::types::Scalar::parse(name).is_some()
        || matches!(name, "True" | "False" | "Unit" | "Nat" | "Int" | "Bool" | "Bytes" | "String" | "Type" | "Effect" | "Prop" | "b.decide" | "b.Yes" | "b.No" | "b.Io" | "b.Dec" | "b.Fin" | "b.Vec" | "b.Box" | "b.Scope" | "b.Task" | "b.Represent" | "b.represent-to" | "b.represent-from")
}
const MAX_WIRE_DEPTH: usize = 1024;

fn bounded(value: &J, start_depth: usize) -> R<()> {
    let mut stack = vec![(value, start_depth)];
    while let Some((cur, depth)) = stack.pop() {
        if depth > MAX_WIRE_DEPTH {
            return Err(err(&format!("syntax nesting exceeds {MAX_WIRE_DEPTH}")));
        }
        match cur {
            J::Arr(v) => {
                for child in v {
                    stack.push((child, depth + 1));
                }
            }
            J::Obj(v) => {
                for child in v.values() {
                    stack.push((child, depth + 1));
                }
            }
            J::Null | J::Num(_) | J::Str(_) | J::Bool(_) => {}
            _ => return Err(err("non-JSON native syntax")),
        }
    }
    Ok(())
}
fn spine(tag: &str, end: &str, values: impl IntoIterator<Item = J>) -> J {
    let values: Vec<_> = values.into_iter().collect();
    values.into_iter().rev().fold(node(end, []), |rest, value| node(tag, [value, rest]))
}
fn unspine<'a>(value: &'a J, tag: &str, end: &str) -> R<Vec<&'a J>> {
    let mut cursor = value;
    let mut result = Vec::new();
    loop {
        match parts(cursor)? {
            (t, []) if t == end => return Ok(result),
            (t, [head, tail]) if t == tag => { result.push(head); cursor = tail; },
            _ => return Err(err("invalid argument spine")),
        }
    }
}
/// Decode either a canonical flat JSON array `[item, ...]` (O(1) depth) or a
/// legacy right-nested cons-spine `[tag, head, tail]` / `[end]`.
fn unspine_or_flat<'a>(value: &'a J, tag: &str, end: &str) -> R<Vec<&'a J>> {
    let items = array(value)?;
    if matches!(items.first(), Some(J::Str(s)) if s == tag || s == end) {
        return unspine(value, tag, end);
    }
    Ok(items.iter().collect())
}
const NONZERO_REFINEMENT: &str = "i.algebra$2farithmetic$2eNonZero";

// These are language-owned decision syntax/constructors, not portable user
// functions. A captured ordinary or lexical binding must never become one.
fn kernel_value_reference(kind: RefKind, path: &ast::ConPath) -> Option<&'static str> {
    if kind != RefKind::Value || path.segments.len() != 1 { return None; }
    let name = &path.segments[0];
    if name.local_binding().is_some() || name.declaration_binding().is_some() { return None; }
    let identity = match name.text.as_str() {
        "decide" => "b.decide", "Yes" => "b.Yes", "No" => "b.No", _ => return None,
    };
    let matches = |binding: &ast::ResolvedName| binding.kind() == RefKind::Value
        && binding.module() == "<builtin>" && binding.name() == name.text;
    if name.resolved_binding().is_some_and(|binding| !matches(binding)) { return None; }
    if name.scoped_reference().is_some_and(|scope| !scope.candidates(kind).iter().all(matches)) { return None; }
    Some(identity)
}

// Inside decide, NonZero is predicate syntax. Outside it the same spelling
// remains the actual defining transparent refinement constructor.
fn decision_argument_document(mut value: J) -> J {
    if let J::Arr(application) = &mut value {
        if let [J::Str(tag), J::Arr(head), _] = application.as_mut_slice() {
            if tag == "EApp" {
                if let [J::Str(constructor), J::Str(identity), J::Arr(arguments)] = head.as_mut_slice() {
                    if constructor == "ECon" && identity == NONZERO_REFINEMENT
                        && matches!(arguments.as_slice(), [J::Str(end)] if end == "EArgsEnd") {
                        identity.clear();
                        identity.push_str("NonZero");
                    }
                }
            }
        }
    }
    value
}

struct Encoder<'a> { home: &'a str, resolve: Resolver<'a> }
impl Encoder<'_> {
    fn global(&self, kind: RefKind, p: &ast::ConPath) -> R<String> {
        let parts = p.parts();
        let last = p.segments.last().ok_or_else(|| err("empty source path"))?;
        if last.local_binding().is_some() || last.declaration_binding().is_some() { return Err(err("nonportable lexical global handle")); }
        let ordinary = (self.resolve)(kind, &parts);
        let kernel = kernel_value_reference(kind, p);
        let refinement_constructor = kind == RefKind::Value
            && (ordinary.is_none() || ordinary.as_deref() == Some(NONZERO_REFINEMENT))
            && (self.resolve)(RefKind::Type, &parts).as_deref() == Some(NONZERO_REFINEMENT);
        let result = ordinary.or_else(|| kernel.map(String::from))
            .or_else(|| refinement_constructor.then(|| NONZERO_REFINEMENT.into()))
            .ok_or_else(|| err(&format!("unresolved source reference {}", parts.join("/"))))?;
        let matches_binding = |binding: &ast::ResolvedName| -> bool {
            if binding.kind() != kind && !(refinement_constructor && binding.kind() == RefKind::Type) { return false; }
            if binding.module() == "<builtin>" { return result == binding.name() || kernel == Some(result.as_str()); }
            raw(&result).is_ok_and(|id| id == format!("{}.{}", binding.module(), binding.name())
                || (kind == RefKind::Value && id.starts_with(&format!("{}.", binding.module())) && id.ends_with(&format!(".{}", binding.name()))))
        };
        if last.resolved_binding().is_some_and(|binding| !matches_binding(binding)) {
            return Err(err("captured reference differs from ordinary resolution"));
        }
        if last.scoped_reference().is_some_and(|scope| !scope.candidates(kind).iter().any(matches_binding)
            && !(refinement_constructor && scope.candidates(RefKind::Type).iter().any(matches_binding))
            && !(kernel.is_some() && scope.candidates(kind).is_empty())) {
            return Err(err("captured reference has no portable defining authority"));
        }
        if !builtin(&result) { raw(&result)?; }
        Ok(result)
    }
    fn definition(&self, member: &str) -> J { interface::interface_global(&format!("{}.{}", self.home, member)).into() }
    fn ty(&self, ty: &Type) -> R<J> {
        if let Type::Var(n, _) = ty {
            if n.local_binding().is_some() || n.declaration_binding().is_some() { return Err(err("nonportable lexical type handle")); }
        }
        if let Type::App(function, carrier, _) = ty {
            if let Type::App(head, predicate, _) = &**function {
                let refined = match &**head {
                    Type::Var(n, _) => n.text == "refined" && n.resolved_binding().is_none() && n.scoped_reference().is_none(),
                    Type::Con(path, _) => path.parts().as_slice() == ["refined"],
                    _ => false,
                };
                if refined { return Ok(node("TRefined", [self.predicate_type(predicate)?, self.ty(carrier)?])); }
            }
        }
        Ok(match ty {
            Type::Var(n, _) => node("TName", [local(&n.text)?.into()]),
            Type::Con(p, _) => node("TName", [self.global(RefKind::Type, p)?.into()]),
            Type::Unit(_) => node("TName", ["Unit".into()]),
            Type::App(..) => {
                let mut arguments = Vec::new();
                let mut head = ty;
                loop {
                    match head {
                        Type::App(f, a, _) => { arguments.push(self.ty(a)?); head = f; },
                        _ => break,
                    }
                }
                arguments.reverse();
                node("TApp", [self.ty(head)?, spine("TArg", "TArgsEnd", arguments)])
            },
            Type::Fun { arg, mult, res, .. } => {
                let arrow = match res.as_ref() {
                    Type::Comp(row, inner, _) => node("TFunEff", [self.ty(arg)?, self.row(row)?, self.ty(inner)?]),
                    _ => node("TFun", [self.ty(arg)?, self.ty(res)?]),
                };
                match mult { Some(usage) => node("TUsageArrow", [usage.text.as_str().into(), arrow]), None => arrow }
            },
            Type::DepFun(n, arg, mult, res, _) => {
                let domain = node("TBound", [local(&n.text)?.into(), self.ty(arg)?, node("TBoundsEnd", [])]);
                let arrow = match res.as_ref() {
                    Type::Comp(row, inner, _) => node("TFunEff", [domain, self.row(row)?, self.ty(inner)?]),
                    _ => node("TFun", [domain, self.ty(res)?]),
                };
                match mult { Some(usage) => node("TUsageArrow", [usage.text.as_str().into(), arrow]), None => arrow }
            },
            Type::Forall(params, body, _) => {
                let mut rest = node("TQuantifiersEnd", []);
                for p in params.iter().rev() {
                    rest = node("TQuantifier", [local(&p.name.text)?.into(), p.is_inferred().into(), match &p.ann { Some(t) => self.ty(t)?, None => node("TNoKind", []) }, rest]);
                }
                node("TForall", [rest, self.ty(body)?])
            },
            Type::Constraint(bounds, body, _) => node("TUsing", [self.bounds(bounds)?, self.ty(body)?]),
            Type::Tuple(values, _) => node("TTuple", [spine("TArg", "TArgsEnd", values.iter().map(|v| self.ty(v)).collect::<R<Vec<_>>>()?)]),
            Type::List(values, _) => node("TList", [spine("TArg", "TArgsEnd", values.iter().map(|v| self.ty(v)).collect::<R<Vec<_>>>()?)]),
            Type::Num(value, _) => node("TIndex", [value.into()]),
            Type::StrLit(value, _) => node("TStrLit", [value.into()]),
            Type::Lam(n, body, _) => node("TIndexLambda", [local(&n.text)?.into(), self.ty(body)?]),
            Type::Sigma(n, domain, body, _) => node("TSigma", [local(&n.text)?.into(), self.ty(domain)?, self.ty(body)?]),
            Type::Exists(n, domain, body, _) => node("TExists", [local(&n.text)?.into(), self.ty(domain)?, self.ty(body)?]),
            Type::Refine { base, pred, .. } => node("TRefined", [self.predicate_type(pred)?, self.ty(base)?]),
            Type::Infix(values, ops, _) if values.len() == ops.len() + 1 => {
                let mut values = values.iter();
                let mut result = self.ty(values.next().ok_or_else(|| err("empty infix type"))?)?;
                for (op, rhs) in ops.iter().zip(values) { result = node("TInfix", [self.global(RefKind::Value, &ast::ConPath { segments: vec![op.clone()] })?.into(), result, self.ty(rhs)?]); }
                result
            },
            _ => return Err(err("unsupported native source type")),
        })
    }
    fn predicate_type(&self, ty: &Type) -> R<J> {
        if let Type::Infix(values, operators, _) = ty {
            if values.len() != operators.len() + 1 || values.is_empty() { return Err(err("invalid predicate infix chain")); }
            let mut values = values.iter();
            let mut result = self.predicate_type(values.next().unwrap())?;
            for (operator, right) in operators.iter().zip(values) {
                if !predicate_operator(&operator.text) { return Err(err("unsupported kernel predicate operator")); }
                result = node("TInfix", [operator.text.as_str().into(), result, self.predicate_type(right)?]);
            }
            return Ok(result);
        }
        if matches!(ty, Type::App(..)) {
            let mut arguments = Vec::new();
            let mut head = ty;
            while let Type::App(function, argument, _) = head { arguments.push(&**argument); head = function; }
            arguments.reverse();
            let operator = match head {
                Type::Var(n, _) if predicate_operator(&n.text) => Some(n.text.as_str()),
                Type::Con(path, _) if path.segments.len() == 1 && predicate_operator(&path.segments[0].text) => Some(path.segments[0].text.as_str()),
                _ => None,
            };
            if let Some(operator) = operator {
                if operator == "-" && arguments.len() == 1 {
                    return Ok(node("TNegate", [self.predicate_type(arguments[0])?]));
                }
                let [left, right] = arguments.as_slice() else { return Err(err("kernel predicate operator arity mismatch")); };
                return Ok(node("TInfix", [operator.into(), self.predicate_type(left)?, self.predicate_type(right)?]));
            }
            let head_doc = match head {
                Type::Var(n, _) => {
                    let path = ast::ConPath { segments: vec![n.clone()] };
                    match self.global(RefKind::Value, &path) {
                        Ok(identity) => node("TName", [identity.into()]),
                        Err(_) => self.ty(head)?,
                    }
                }
                Type::Con(p, _) => {
                    match self.global(RefKind::Type, p).or_else(|_| self.global(RefKind::Value, p)) {
                        Ok(identity) => node("TName", [identity.into()]),
                        Err(e) => return Err(e),
                    }
                }
                _ => self.ty(head)?,
            };
            return Ok(node("TApp", [head_doc, spine("TArg", "TArgsEnd",
                arguments.into_iter().map(|argument| self.predicate_type(argument)).collect::<R<Vec<_>>>()?)]));
        }
        self.ty(ty)
    }
    fn row(&self, row: &ast::EffectRow) -> R<J> {
        let mut labels = Vec::new();
        for (index, (label, args)) in row.labels.iter().enumerate() {
            let mut ty = node("TName", [self.global(RefKind::Type, label)?.into()]);
            let argument = row.label_tys.get(index).and_then(Option::as_ref);
            if let Some(argument) = argument { ty = node("TApp", [ty, spine("TArg", "TArgsEnd", [self.ty(argument)?])]); }
            else if !args.is_empty() { ty = node("TApp", [ty, spine("TArg", "TArgsEnd", args.iter().map(|n| node("TName", [n.text.as_str().into()])))]); }
            labels.push(ty);
        }
        Ok(node("TRow", [spine("TArg", "TArgsEnd", labels), row.tail.as_ref().map(|n| J::from(&n.text)).unwrap_or(J::Null)]))
    }
    fn bounds(&self, bounds: &[ast::Oblig]) -> R<J> {
        let mut rest = node("TBoundsEnd", []);
        for bound in bounds.iter().rev() {
            let (label, ty) = match bound {
                ast::Oblig::Class(c) => {
                    let head = node("TName", [self.global(RefKind::Type, &c.class)?.into()]);
                    (c.name.as_ref().map(|n| n.text.as_str()).unwrap_or(""), if c.args.is_empty() { head } else { node("TApp", [head, spine("TArg", "TArgsEnd", c.args.iter().map(|t| self.ty(t)).collect::<R<Vec<_>>>()?)]) })
                },
                ast::Oblig::Pred(ty) => ("", self.predicate_type(ty)?),
                _ => return Err(err("unsupported obligation")),
            };
            rest = node("TBound", [label.into(), ty, rest]);
        }
        Ok(rest)
    }
    fn pat(&self, pattern: &Pat, locals: &mut Vec<String>) -> R<J> {
        if let Pat::Var(n, _) | Pat::As(n, _, _) = pattern {
            if n.local_binding().is_some() || n.declaration_binding().is_some() { return Err(err("nonportable lexical pattern handle")); }
        }
        Ok(match pattern {
            Pat::Var(n, _) => { local(&n.text)?; if locals.contains(&n.text) { return Err(err("duplicate pattern binder")); } locals.push(n.text.clone()); node("PVar", [(&n.text).into()]) },
            Pat::Wild(_) => node("PWild", []),
            Pat::Unit(_) => node("PTuple", [J::Arr(Vec::new())]),
            Pat::Int(v, _) => node("PLitInt", [v.into()]),
            Pat::Str(v, _) => node("PLitStr", [v.into()]),
            Pat::Sym(v, _) => node("PLitSym", [v.into()]),
            Pat::Con(p, args, _) => node("PCon", [self.global(RefKind::Value, p)?.into(), spine("PArg", "PArgsEnd", args.iter().map(|p| self.pat(p, locals)).collect::<R<Vec<_>>>()?)]),
            Pat::As(n, p, _) => { local(&n.text)?; if locals.contains(&n.text) { return Err(err("duplicate pattern binder")); } locals.push(n.text.clone()); node("PAs", [(&n.text).into(), self.pat(p, locals)?]) },
            Pat::Tuple(args, _) => node("PTuple", [J::Arr(args.iter().map(|p| self.pat(p, locals)).collect::<R<Vec<_>>>()?)]),
            Pat::List(args, _) => node("PList", [J::Arr(args.iter().map(|p| self.pat(p, locals)).collect::<R<Vec<_>>>()?)]),
            Pat::Cons(a, b, _) => node("PCons", [self.pat(a, locals)?, self.pat(b, locals)?]),
            Pat::Record { .. } => return Err(err("unsupported record pattern")),
        })
    }
    fn term(&self, term: &Term, locals: &[String]) -> R<J> {
        if let Term::Var(v) = term {
            if v.name.local_binding().is_some() || v.name.declaration_binding().is_some() { return Err(err("nonportable lexical expression handle")); }
        }
        Ok(match term {
            Term::Var(v) if v.quals.is_empty() && locals.contains(&v.name.text) => node("EVar", [v.name.text.as_str().into()]),
            Term::Var(v) => node("EVar", [self.global(RefKind::Value, &ast::ConPath { segments: v.quals.iter().cloned().chain(std::iter::once(v.name.clone())).collect() })?.into()]),
            Term::Con(p) => node("ECon", [self.global(RefKind::Value, p)?.into(), node("EArgsEnd", [])]),
            Term::Unit(_) => node("EUnit", []),
            Term::Int(v, _) => node("ELitInt", [v.into()]),
            Term::Float(v, _) => node("ELitFloat", [v.into()]),
            Term::Str(v, _) => node("ELitStr", [v.into()]),
            Term::Char(v, _) => node("ELitChar", [v.into()]),
            Term::Sym(v, _) => node("ELitSym", [v.into()]),
            Term::App(f, args, _) => {
                let mut result = self.term(f, locals)?;
                if args.len() == 1 && matches!(parts(&result), Ok(("EVar", [J::Str(identity)])) if identity == "b.decide") {
                    node("EApp", [result, decision_argument_document(self.term(&args[0], locals)?)])
                } else {
                    for arg in args { result = node("EApp", [result, self.term(arg, locals)?]); }
                    result
                }
            },
            Term::Lam(patterns, body, _) => self.lambda(patterns, body, locals)?,
            Term::Let(decls, body, _) | Term::Letrec(decls, body, _) => {
                let recursive = matches!(term, Term::Letrec(..));
                let (bindings, bound) = self.locals(decls, locals, recursive)?;
                node(if recursive { "ELetRec" } else { "ELocalGroup" }, [bindings, self.term(body, &bound)?])
            },
            Term::If { cond, then, els, cond_attrs, then_attrs, else_attrs, .. } if cond_attrs.is_empty() && then_attrs.is_empty() && else_attrs.is_empty() => node("EIf", [self.term(cond, locals)?, self.term(then, locals)?, self.term(els, locals)?]),
            Term::Case(subject, alts, _) => {
                let mut rows = Vec::with_capacity(alts.len());
                for alt in alts {
                    let ast::Alt::Arm(alt) = alt else { return Err(err("unsupported splice alternative")); };
                    if !alt.attrs.is_empty() || !alt.guard_attrs.is_empty() { return Err(err("unsupported alternative attributes")); }
                    let mut bound = Vec::new();
                    let pattern = self.pat(&alt.pat, &mut bound)?;
                    bound.extend_from_slice(locals);
                    let body = self.term(&alt.body, &bound)?;
                    let body = match &alt.guard { Some(g) => node("EGuarded", [self.term(g, &bound)?, body]), None => body };
                    rows.push(node("EAlt", [pattern, body]));
                }
                node("ECase", [self.term(subject, locals)?, J::Arr(rows)])
            },
            Term::Ann(value, ty, _) => node("EAnn", [self.term(value, locals)?, self.ty(ty)?]),
            Term::Neg(value, _) => node("ENeg", [self.term(value, locals)?]),
            Term::Tuple(values, _) | Term::List(values, _) => node(if matches!(term, Term::Tuple(..)) { "ETuple" } else { "EList" }, [J::Arr(values.iter().map(|v| self.term(v, locals)).collect::<R<Vec<_>>>()?)]),
            Term::Infix(values, ops, _) if values.len() == ops.len() + 1 => {
                let mut values = values.iter();
                let mut result = self.term(values.next().ok_or_else(|| err("empty infix term"))?, locals)?;
                for (op, rhs) in ops.iter().zip(values) { result = node("EBin", [self.global(RefKind::Value, &ast::ConPath { segments: vec![op.clone()] })?.into(), result, self.term(rhs, locals)?]); }
                result
            },
            Term::Proj(value, field, _) => node("EProject", [self.term(value, locals)?, field.text.as_str().into()]),
            Term::ProjSplice { .. } => return Err(err("unsupported projection splice")),
            Term::Record { con: Some(p), spread: None, fields, .. } => {
                let mut rows = Vec::with_capacity(fields.len());
                for f in fields {
                    let ast::RecordFieldInit::Field { path, value, .. } = f else {
                        return Err(err("unsupported record field splice"));
                    };
                    if path.len() != 1 { return Err(err("unsupported deep record field initializer")); }
                    let ast::OpticSeg::Field(label) = &path[0] else { return Err(err("unsupported record path")); };
                    let pun_term;
                    let value = match value {
                        Some(v) => v,
                        None => {
                            pun_term = Term::Var(ast::VarPath { quals: Vec::new(), name: label.clone() });
                            &pun_term
                        }
                    };
                    rows.push(node("ERecordField", [local(&label.text)?.into(), self.term(value, locals)?]));
                }
                node("ERecord", [self.global(RefKind::Value, p)?.into(), J::Arr(rows)])
            },
            _ => return Err(err("unsupported native source expression")),
        })
    }
    fn lambda(&self, patterns: &[Pat], body: &Term, outer: &[String]) -> R<J> {
        let mut bound = Vec::new();
        let patterns = patterns.iter().map(|p| self.pat(p, &mut bound)).collect::<R<Vec<_>>>()?;
        bound.extend_from_slice(outer);
        Ok(node("ELam", [J::Arr(patterns), self.term(body, &bound)?]))
    }
    fn locals(&self, decls: &[ast::LocalDecl], outer: &[String], recursive: bool) -> R<(J, Vec<String>)> {
        let mut bound = outer.to_vec();
        if recursive {
            let mut declared = BTreeSet::new();
            for decl in decls {
                let member = match decl {
                    ast::LocalDecl::Eq { name, .. } => Some(&name.text),
                    ast::LocalDecl::Sig { .. } => None,
                    ast::LocalDecl::Lazy { pat: Pat::Var(name, _), .. } => Some(&name.text),
                    _ => return Err(err("unsupported recursive local pattern")),
                };
                if let Some(member) = member {
                    if !declared.insert(local(member)?) { return Err(err("multiple recursive local clauses are not portable")); }
                    bound.push(member.clone());
                }
            }
        }
        let mut rows = Vec::new();
        for decl in decls {
            match decl {
                ast::LocalDecl::Sig { name, ty, .. } => rows.push(node("ELocalSignature", [local(&name.text)?.into(), self.ty(ty)?])),
                ast::LocalDecl::Eq { name, pats, body, .. } => {
                    let value = if pats.is_empty() { self.term(body, &bound)? } else { self.lambda(pats, body, &bound)? };
                    rows.push(node("ELocalStrict", [node("PVar", [local(&name.text)?.into()]), value]));
                    if !recursive { bound.push(name.text.clone()); }
                },
                ast::LocalDecl::Bind { pat, body, .. } | ast::LocalDecl::Lazy { pat, body, .. } => {
                    let value = self.term(body, &bound)?;
                    let mut bindings = Vec::new();
                    let pattern = self.pat(pat, &mut bindings)?;
                    if matches!(decl, ast::LocalDecl::Lazy { .. }) {
                        let Pat::Var(n, _) = pat else { return Err(err("memo pattern is not a variable")) };
                        rows.push(node("ELocalMemo", [local(&n.text)?.into(), value]));
                    } else { rows.push(node("ELocalStrict", [pattern, value])); }
                    bound.extend(bindings);
                },
            }
        }
        Ok((J::Arr(rows), bound))
    }
    fn clauses(&self, equations: &[&ast::Equation]) -> R<J> {
        let mut clauses = Vec::new();
        for eq in equations {
            if !eq.attrs.is_empty() { return Err(err("unsupported clause attributes")); }
            let mut locals = Vec::new();
            let patterns = eq.pats.iter().map(|p| self.pat(p, &mut locals)).collect::<R<Vec<_>>>()?;
            let body = if eq.locals.is_empty() { self.term(&eq.body, &locals)? } else {
                let (bindings, bound) = self.locals(&eq.locals, &locals, true)?;
                node("ELetRec", [bindings, self.term(&eq.body, &bound)?])
            };
            let body = match &eq.guard { Some(g) => node("EGuarded", [self.term(g, &locals)?, body]), None => body };
            clauses.push(J::Arr(vec![J::Arr(patterns), body]));
        }
        if clauses.is_empty() { return Err(err("empty function clauses")); }
        Ok(J::Arr(clauses))
    }
    fn params(&self, params: &[ast::TypeBinder]) -> R<J> {
        Ok(J::Arr(params.iter().map(|p| Ok(J::Arr(vec![local(&p.name.text)?.into(), p.is_inferred().into(), match &p.ann { Some(ty) => self.ty(ty)?, None => J::Null }]))).collect::<R<Vec<_>>>()?))
    }
}

impl Encoder<'_> {
    fn law(&self, ty: &Type, locals: &[String]) -> R<J> {
        Ok(match ty {
            Type::Forall(params, body, _) => node("LawForall", [self.params(params)?, self.law(body, locals)?]),
            Type::Constraint(bounds, body, _) => {
                let mut rows = Vec::new();
                let bounds_doc = self.bounds(bounds)?;
                let mut cursor = &bounds_doc;
                loop {
                    match parts(cursor)? {
                        ("TBoundsEnd", []) => break,
                        ("TBound", [label, annotation, rest]) => { rows.push(J::Arr(vec![label.clone(), annotation.clone()])); cursor = rest; },
                        _ => return Err(err("invalid law bounds")),
                    }
                }
                node("LawUsing", [J::Arr(rows), self.law(body, locals)?])
            },
            Type::DepFun(n, domain, None, body, _) if !matches!(body.as_ref(), Type::Comp(..)) => {
                let mut bound = locals.to_vec(); bound.push(local(&n.text)?.into());
                node("LawArrow", [n.text.as_str().into(), self.ty(domain)?, self.law(body, &bound)?])
            },
            Type::Fun { arg, mult: None, res, .. } if !matches!(res.as_ref(), Type::Comp(..)) => node("LawArrow", [J::Null, self.ty(arg)?, self.law(res, locals)?]),
            _ => {
                let mut arguments = Vec::new();
                let mut head = ty;
                while let Type::App(f, argument, _) = head { arguments.push(&**argument); head = f; }
                arguments.reverse();
                if !matches!(head, Type::Con(p, _) if p.parts().last() == Some(&"Eq")) || arguments.len() != 2 {
                    return Err(err("unsupported class law proposition"));
                }
                node("LawEquation", [self.operand(arguments[0], locals)?, self.operand(arguments[1], locals)?])
            },
        })
    }
    fn operand(&self, ty: &Type, locals: &[String]) -> R<J> {
        Ok(match ty {
            Type::Var(n, _) if locals.contains(&n.text) => node("EVar", [n.text.as_str().into()]),
            Type::Con(p, _) => node("EVar", [self.global(RefKind::Value, p)?.into()]),
            Type::Var(n, _) => node("EVar", [self.global(RefKind::Value, &ast::ConPath { segments: vec![n.clone()] })?.into()]),
            Type::App(f, a, _) => node("EApp", [self.operand(f, locals)?, self.operand(a, locals)?]),
            Type::Num(n, _) => node("ELitInt", [n.into()]),
            Type::Infix(values, ops, _) if values.len() == ops.len() + 1 => {
                let mut values = values.iter();
                let mut result = self.operand(values.next().ok_or_else(|| err("empty law operand"))?, locals)?;
                for (op, rhs) in ops.iter().zip(values) {
                    result = node("EBin", [self.global(RefKind::Value, &ast::ConPath { segments: vec![op.clone()] })?.into(), result, self.operand(rhs, locals)?]);
                }
                result
            },
            _ => return Err(err("unsupported class law operand")),
        })
    }
    fn proof_expression(&self, term: &Term) -> R<J> {
        match term {
            Term::Var(path) if path.quals.is_empty()
                && matches!(path.name.text.as_str(), "verify" | "verify-lrat" | "verify-compiled-lrat")
                && path.name.resolved_binding().is_none() && path.name.local_binding().is_none()
                && path.name.scoped_reference().is_none() && path.name.declaration_binding().is_none() =>
                Ok(node("EVar", [path.name.text.as_str().into()])),
            Term::App(head, args, _) => {
                let mut result = self.proof_expression(head)?;
                for argument in args { result = node("EApp", [result, self.term(argument, &[])?]); }
                Ok(result)
            },
            _ => self.term(term, &[]),
        }
    }
    fn justification(&self, term: &Term) -> R<J> {
        if let Ok(proof) = self.proof_expression(term) { return Ok(node("RewriteTerm", [proof])); }
        let (head, arguments) = match term {
            Term::App(head, args, _) => (&**head, args.as_slice()),
            other => (other, &[][..]),
        };
        let Term::Var(path) = head else { return Err(err("unsupported primitive justification")); };
        if path.quals.is_empty() { return Err(err("unresolved primitive justification")); }
        let owner_path = path.quals.iter().map(|part| part.text.as_str()).collect::<Vec<_>>();
        let owner = (self.resolve)(RefKind::Type, &owner_path).ok_or_else(|| err("unresolved primitive law owner"))?;
        raw(&owner)?;
        Ok(node("RewriteLaw", [owner.into(), local(&path.name.text)?.into(),
            J::Arr(arguments.iter().map(|argument| self.term(argument, &[])).collect::<R<Vec<_>>>()?)]))
    }
    fn primitive_body(&self, body: &ast::PrimBody) -> R<J> {
        let uses = body.uses.iter().map(|use_site| {
            let path = ast::ConPath { segments: vec![use_site.name.clone()] };
            let identity = self.global(RefKind::Value, &path)?;
            raw(&identity)?;
            Ok(J::Arr(vec![identity.into(), self.ty(&use_site.ty)?]))
        }).collect::<R<Vec<_>>>()?;
        Ok(node("PrimBody", [
            local(&body.family.text)?.into(), body.fragment.as_str().into(), body.unverified.into(),
            J::Arr(body.when.iter().map(condition_document).collect::<R<Vec<_>>>()?),
            match &body.justify { Some(proof) => self.justification(proof)?, None => J::Null },
            J::Arr(uses), J::Arr(body.immarg.iter().map(|(index, _)| J::Num(*index)).collect()),
        ]))
    }

    fn declarations(&self, declarations: &[Decl], unsupported: &mut BTreeSet<String>) -> R<Vec<J>> {
        let mut result = Vec::new();
        self.declarations_stream(declarations, unsupported, |row| {
            result.push(row);
            Ok(())
        })?;
        Ok(result)
    }

    fn declarations_stream(
        &self,
        declarations: &[Decl],
        unsupported: &mut BTreeSet<String>,
        mut emit: impl FnMut(J) -> R<()>,
    ) -> R<()> {
        let mut functions: BTreeMap<&str, Vec<&ast::Equation>> = BTreeMap::new();
        let mut mutators = BTreeSet::new();
        for decl in declarations {
            let mut inner = decl;
            while let Decl::Attributed { attrs, inner: next } = inner {
                for attr in attrs {
                    if attr.path.len() == 1 && attr.path[0].text == "mutator" && attr.args.is_none() {
                        match &**next {
                            Decl::ValueSig { name, .. } => { mutators.insert(name.text.clone()); },
                            Decl::Equation { eq, .. } => { mutators.insert(eq.name.text.clone()); },
                            _ => return Err(err("mutator attribute does not name a function")),
                        }
                    }
                }
                inner = next;
            }
            if let Decl::Equation { eq, modifier: None } = inner { functions.entry(&eq.name.text).or_default().push(eq); }
        }
        let declaration_name = |member: &str| self.definition(member);
        for decl in declarations {
            let mut inner = decl;
            let mut attributes_supported = true;
            while let Decl::Attributed { attrs, inner: next } = inner {
                attributes_supported &= attrs.iter().all(|a| a.path.len() == 1 && a.path[0].text == "mutator" && a.args.is_none());
                inner = next;
            }
            let emitted: R<Option<J>> = (|| Ok(match inner {
                Decl::ValueSig { name, ty, modifier: None, .. } if attributes_supported =>
                    Some(node("DSig", [declaration_name(&name.text), self.ty(ty)?])),
                Decl::Equation { eq, modifier: None } if attributes_supported => {
                    if let Some(clauses) = functions.remove(eq.name.text.as_str()) {
                        Some(node("DFun", [declaration_name(&eq.name.text), self.clauses(&clauses)?]))
                    } else { None }
                },
                Decl::Data(data) if attributes_supported => match &data.body {
                    ast::DataBody::Ctors(ctors) => {
                        let mut constructors = Vec::new();
                        for ctor in ctors {
                            if !ctor.attrs.is_empty() { return Err(err("unsupported constructor attributes")); }
                            constructors.push(J::Arr(vec![self.definition(&ctor.name.text), self.ty(&ctor.ty)?]));
                        }
                        Some(node("DData", [self.definition(&data.name.text), self.params(&data.params)?, J::Arr(constructors)]))
                    }
                    ast::DataBody::Record { fields: raw_fields, .. } => {
                        let mut fields = Vec::new();
                        for field in raw_fields {
                            let ast::FieldDecl::Field(field) = field else { return Err(err("unsupported spliced field")); };
                            if !field.attrs.is_empty() { return Err(err("unsupported field attributes")); }
                            let ty = self.ty(&field.ty)?;
                            let ty = if field.erased { node("TEvidenceField", [field.name.text.as_str().into(), ty]) } else { ty };
                            fields.push(J::Arr(vec![local(&field.name.text)?.into(), ty]));
                        }
                        Some(node("DRecord", [self.definition(&data.name.text), self.params(&data.params)?, J::Arr(fields)]))
                    }
                },
                Decl::Codata(record) if attributes_supported => {
                    let mut fields = Vec::new();
                    for field in &record.fields {
                        let ast::FieldDecl::Field(field) = field else { return Err(err("unsupported spliced field")); };
                        if !field.attrs.is_empty() { return Err(err("unsupported field attributes")); }
                        let ty = self.ty(&field.ty)?;
                        let ty = if field.erased { node("TEvidenceField", [field.name.text.as_str().into(), ty]) } else { ty };
                        fields.push(J::Arr(vec![local(&field.name.text)?.into(), ty]));
                    }
                    Some(node("DCodata", [self.definition(&record.name.text), self.params(&record.params)?, J::Arr(fields)]))
                },
                Decl::Signature(class) if attributes_supported => {
                    if !class.member_decls.is_empty() || !class.type_members.is_empty() { return Err(err("unsupported associated class declarations")); }
                    let mut members = Vec::new();
                    for (method, ty) in &class.methods {
                        members.push(node("DMethod", [local(&method.text)?.into(), self.definition(&format!("{}.{}", class.name.text, method.text)), self.ty(ty)?]));
                    }
                    let mut defaults: BTreeMap<&str, Vec<&ast::Equation>> = BTreeMap::new();
                    for eq in &class.defaults { defaults.entry(&eq.name.text).or_default().push(eq); }
                    for (label, clauses) in defaults { members.push(node("DFun", [label.into(), self.clauses(&clauses)?])); }
                    for (law, ty) in &class.laws { members.push(node("DLaw", [local(&law.text)?.into(), self.law(ty, &[])?])); }
                    Some(node("DClass", [self.definition(&class.name.text), self.params(&class.params)?, J::Arr(members)]))
                },
                Decl::Instance(instance) if attributes_supported => {
                    let params = instance.params.iter().map(|n| ast::TypeBinder { name: n.clone(), ann: None, specificity: ast::Specificity::Specified }).collect::<Vec<_>>();
                    let target = if instance.ctx.is_empty() { self.ty(&instance.target)? } else { node("TUsing", [self.bounds(&instance.ctx)?, self.ty(&instance.target)?]) };
                    let mut members = Vec::new();
                    for (label, ty) in &instance.method_sigs { members.push(node("DSig", [local(&label.text)?.into(), self.ty(ty)?])); }
                    let mut methods: BTreeMap<&str, Vec<&ast::Equation>> = BTreeMap::new();
                    for eq in &instance.methods { methods.entry(&eq.name.text).or_default().push(eq); }
                    for (label, clauses) in methods { members.push(node("DFun", [local(label)?.into(), self.clauses(&clauses)?])); }
                    let inst_name = instance.name.as_ref().map(|n| n.text.clone()).unwrap_or_else(|| format!("_inst_{}_{}", instance.span.line(), instance.span.col()));
                    Some(node("DInstance", [(!instance.named).into(), self.definition(&inst_name), self.params(&params)?, target, J::Arr(members)]))
                },
                Decl::Prim(primitive) if attributes_supported => {
                    let spec = match &primitive.spec { Some(spec) => self.term(spec, &[])?, None => J::Null };
                    let bodies = primitive.bodies.iter().map(|body| self.primitive_body(body)).collect::<R<Vec<_>>>()?;
                    Some(node("DPrim", [self.definition(&primitive.name.text), self.ty(&primitive.ty)?, spec, J::Arr(bodies)]))
                },
                Decl::Import(_) | Decl::Export(_) | Decl::Fixity(_) | Decl::Foreign(_) => None,
                _ => return Err(err("unsupported native declaration")),
            }))();
            match emitted {
                Ok(Some(row)) => emit(row)?,
                Ok(None) => {},
                Err(_) => {
                    if let Some(member) = declaration_member(inner) { unsupported.insert(format!("{}.{}", self.home, member)); }
                },
            }
        }
        for member in mutators {
            if !unsupported.contains(&format!("{}.{}", self.home, member)) {
                emit(node("DMutator", [declaration_name(&member)]))?;
            }
        }
        Ok(())
    }
}
fn predicate_operator(operator: &str) -> bool {
    matches!(operator, "==" | "/=" | "<" | "<=" | ">" | ">=" | "&&" | "||" | "+" | "-" | "*" | "/" | "%" | "^")
}
fn predicate_type_syntax(value: &J) -> R<()> {
    match parts(value)? {
        ("TInfix", [operator, left, right]) => {
            if !predicate_operator(text(operator)?) { return Err(err("unsupported kernel predicate operator")); }
            predicate_type_syntax(left)?;
            predicate_type_syntax(right)?;
        },
        ("TNegate", [body]) => {
            predicate_type_syntax(body)?;
        },
        ("TApp", [head, args]) => {
            type_syntax(head)?;
            let args = unspine(args, "TArg", "TArgsEnd")?;
            if args.is_empty() { return Err(err("empty predicate application")); }
            for argument in args { predicate_type_syntax(argument)?; }
        },
        _ => type_syntax(value)?,
    }
    Ok(())
}
fn condition_document(term: &Term) -> R<J> {
    crate::core::WhenAtom::lower(term).map_err(|error| err(&error.message))?;
    fn syntax(term: &Term) -> R<J> {
        Ok(match term {
            Term::Var(path) if path.quals.is_empty() => node("EVar", [local(&path.name.text)?.into()]),
            Term::Con(path) => node("ECon", [path.parts().join("/").into(), node("EArgsEnd", [])]),
            Term::Int(value, _) => node("ELitInt", [value.into()]),
            Term::App(head, args, _) => {
                let mut result = syntax(head)?;
                for argument in args { result = node("EApp", [result, syntax(argument)?]); }
                result
            },
            _ => return Err(err("unsupported primitive target predicate")),
        })
    }
    syntax(term)
}
fn condition(value: &J) -> R<()> {
    fn syntax(value: &J) -> R<Term> {
        let span = ast::Span::new(1, 1);
        Ok(match parts(value)? {
            ("EVar", [label]) => Term::Var(ast::VarPath { quals: Vec::new(), name: ast::Name::new(local(text(label)?)?, span) }),
            ("ECon", [label, tail]) if matches!(parts(tail)?, ("EArgsEnd", [])) => {
                let label = text(label)?;
                let segments = label.split('/').map(|part| local(part).map(|part| ast::Name::new(part, span))).collect::<R<Vec<_>>>()?;
                Term::Con(ast::ConPath { segments })
            },
            ("ELitInt", [literal]) if integer(text(literal)?) => Term::Int(text(literal)?.into(), span),
            ("EApp", [head, argument]) => {
                let head = syntax(head)?;
                let argument = syntax(argument)?;
                match head {
                    Term::App(head, mut arguments, _) => { arguments.push(argument); Term::App(head, arguments, span) },
                    head => Term::App(Box::new(head), vec![argument], span),
                }
            },
            _ => return Err(err("malformed primitive target predicate")),
        })
    }
    crate::core::WhenAtom::lower(&syntax(value)?).map_err(|error| err(&error.message))?;
    Ok(())
}
fn proof_expression(value: &J) -> R<()> {
    match parts(value)? {
        ("EVar", [label]) if matches!(text(label)?, "verify" | "verify-lrat" | "verify-compiled-lrat") => Ok(()),
        ("EApp", [head, argument]) => { proof_expression(head)?; expression(argument, &BTreeSet::new()) },
        _ => expression(value, &BTreeSet::new()),
    }
}
fn justification(value: &J) -> R<()> {
    match parts(value)? {
        ("RewriteTerm", [proof]) => proof_expression(proof),
        ("RewriteLaw", [owner, member, arguments]) => {
            raw(text(owner)?)?;
            local(text(member)?)?;
            for argument in array(arguments)? { expression(argument, &BTreeSet::new())?; }
            Ok(())
        },
        _ => Err(err("malformed primitive justification")),
    }
}
fn primitive_body(value: &J) -> R<()> {
    let ("PrimBody", [family, fragment, unsafe_body, conditions, proof, uses, immediate]) = parts(value)? else {
        return Err(err("malformed primitive body"));
    };
    local(text(family)?)?;
    text(fragment)?;
    boolean(unsafe_body)?;
    for predicate in array(conditions)? { condition(predicate)?; }
    if !matches!(proof, J::Null) { justification(proof)?; }
    let mut names = BTreeSet::new();
    for use_site in array(uses)? {
        let [identity, annotation] = array(use_site)? else { return Err(err("malformed primitive uses entry")) };
        let identity = raw(text(identity)?)?;
        if !names.insert(identity) { return Err(err("duplicate primitive uses binding")); }
        type_syntax(annotation)?;
    }
    let mut indices = BTreeSet::new();
    for index in array(immediate)? {
        let J::Num(index) = index else { return Err(err("primitive immarg is not a natural number")) };
        if !indices.insert(index) { return Err(err("duplicate primitive immarg index")); }
    }
    Ok(())
}

fn declaration_member(decl: &Decl) -> Option<&str> {
    Some(match decl {
        Decl::ValueSig { name, .. } => &name.text,
        Decl::Equation { eq, .. } => &eq.name.text,
        Decl::Data(d) => &d.name.text,
        Decl::Codata(d) => &d.name.text,
        Decl::OpenData(d) => &d.name.text,
        Decl::TypeAlias(d) => &d.name.text,
        Decl::Signature(d) => &d.name.text,
        Decl::Instance(d) => d.name.as_ref().map(|n| n.text.as_str())?,
        Decl::Prim(d) => &d.name.text,
        Decl::OpaqueType(d) => &d.name.text,
        Decl::TypeFamily(d) => &d.name.text,
        Decl::Attributed { inner, .. } => return declaration_member(inner),
        _ => return None,
    })
}

/// `resolve` is the ordinary checker's definition-site lookup. It returns
/// canonical interface-global identities (or an actual builtin spelling).
pub(crate) fn encode(module: &ast::Module, identity: &str, source_hash: &str, bindings: &[NativeBinding], resolve: Resolver<'_>) -> R<J> {
    let (declarations, unsupported) = encode_decls(module, identity, resolve)?;
    finish_encode(identity, source_hash, declarations, unsupported, bindings)
}

/// Phase 1 of [`encode`]: lower `module.decls` into canonical native wire
/// declaration rows using only header-level name resolution, so the caller may
/// release `module.decls` before typechecking bodies.
pub(crate) fn encode_decls(module: &ast::Module, identity: &str, resolve: Resolver<'_>) -> R<(Vec<J>, BTreeSet<String>)> {
    if module.name.text != identity { return Err(err("module identity mismatch")); }
    let encoder = Encoder { home: identity, resolve };
    let mut unsupported = BTreeSet::new();
    let declarations = if module.params.is_empty() {
        encoder.declarations(&module.decls, &mut unsupported)?
    } else {
        for decl in &module.decls {
            if let Some(member) = declaration_member(decl) { unsupported.insert(format!("{identity}.{member}")); }
        }
        Vec::new()
    };
    Ok((declarations, unsupported))
}

/// Streaming variant of [`encode_decls`] that writes the canonical JSON array
/// of declaration rows directly to `writer`, encoding and dropping one
/// declaration at a time so large modules never materialize a whole-module
/// `Vec<JsonValue>` in RAM.
pub(crate) fn encode_decls_to_writer(
    module: &ast::Module,
    identity: &str,
    resolve: Resolver<'_>,
    writer: &mut impl std::io::Write,
    scratch: &mut String,
) -> R<(usize, BTreeSet<String>)> {
    if module.name.text != identity { return Err(err("module identity mismatch")); }
    let encoder = Encoder { home: identity, resolve };
    let mut unsupported = BTreeSet::new();
    let mut written: usize = 0;
    writer.write_all(b"[").map_err(|e| err(&format!("spill write failed: {e}")))?;
    written += 1;
    let mut first = true;
    if module.params.is_empty() {
        encoder.declarations_stream(&module.decls, &mut unsupported, |row| {
            scratch.clear();
            if !first {
                scratch.push(',');
            }
            first = false;
            row.write_canonical(scratch);
            let bytes = scratch.as_bytes();
            writer.write_all(bytes).map_err(|e| err(&format!("spill write failed: {e}")))?;
            written += bytes.len();
            Ok(())
        })?;
    } else {
        for decl in &module.decls {
            if let Some(member) = declaration_member(decl) { unsupported.insert(format!("{identity}.{member}")); }
        }
    }
    writer.write_all(b"]").map_err(|e| err(&format!("spill write failed: {e}")))?;
    written += 1;
    if scratch.capacity() > 1024 * 1024 {
        scratch.clear();
        scratch.shrink_to_fit();
    }
    Ok((written, unsupported))
}

/// Phase 2 of [`encode`]: filter pre-encoded declaration rows against the
/// finalized interface bindings and assemble the validated native module table.
pub(crate) fn finish_encode(
    identity: &str,
    source_hash: &str,
    mut declarations: Vec<J>,
    mut unsupported: BTreeSet<String>,
    bindings: &[NativeBinding],
) -> R<J> {
    let portable: BTreeSet<_> = bindings.iter().map(|b| b.identity.as_str()).collect();
    for declaration in &declarations {
        if let ("DFun", [member, _]) = parts(declaration)? {
            let id = raw(text(member)?)?;
            if !portable.contains(id.as_str()) { unsupported.insert(id); }
        }
    }
    declarations.retain(|row| {
        let Ok((tag, fields)) = parts(row) else { return false };
        if matches!(tag, "DFun" | "DSig" | "DMutator") {
            if let Some(J::Str(member)) = fields.first() {
                return raw(member).is_ok_and(|id| !unsupported.contains(&id));
            }
        }
        true
    });
    declarations.sort();
    let functions: BTreeSet<_> = declarations.iter().filter_map(|row| match parts(row).ok()? {
        ("DFun", [J::Str(member), _]) => raw(member).ok(),
        _ => None,
    }).collect();
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    for binding in bindings {
        owned(identity, &binding.identity)?;
        if !seen.insert(&binding.identity) { return Err(err("duplicate native binding")); }
        if unsupported.contains(&binding.identity) || !functions.contains(&binding.identity) { continue; }
        rows.push(J::obj([
            ("identity", binding.identity.as_str().into()),
            ("resolved", interface::native_resolved_json(&binding.resolved)),
            ("mutator", binding.mutator.into()),
        ]));
    }
    rows.sort();
    let table = J::obj([
        ("schema", J::Num(1)), ("module", identity.into()), ("source_hash", source_hash.into()),
        ("declarations", J::Arr(declarations)), ("bindings", J::Arr(rows)),
        ("unsupported", J::Arr(unsupported.into_iter().map(J::from).collect())),
    ]);
    validate_native_module(&table, identity, source_hash)?;
    Ok(table)
}


/// References in the surviving validated syntax, not literals, declaration
/// labels or discarded unsupported bodies. Returned identities borrow the table.
pub(crate) fn referenced_globals(table: &J) -> R<BTreeSet<&str>> {
    fn visit<'a>(value: &'a J, references: &mut BTreeSet<&'a str>) {
        if let J::Arr(items) = value {
            if let [J::Str(tag), J::Str(identity), ..] = items.as_slice() {
                if matches!(tag.as_str(), "TName" | "TInfix" | "PCon" | "EVar" | "EBin" | "ECon" | "ERecord")
                    && identity.starts_with("i.")
                {
                    references.insert(identity);
                }
            }
            for child in items { visit(child, references); }
        }
    }
    let fields = object(table, &["schema", "module", "source_hash", "declarations", "bindings", "unsupported"])?;
    let mut references = BTreeSet::new();
    for declaration in array(&fields["declarations"])? { visit(declaration, &mut references); }
    Ok(references)
}

fn global_name(value: &J) -> R<()> {
    let name = text(value)?;
    if !builtin(name) { raw(name)?; }
    Ok(())
}
fn type_syntax(value: &J) -> R<()> {
    match parts(value)? {
        ("TName", [value]) => { let n = text(value)?; if !builtin(n) && !n.starts_with("i.") { local(n)?; } else { global_name(value)?; } },
        ("TIndex", [value]) => { if !integer(text(value)?) { return Err(err("invalid integer index")); } },
        ("TStrLit", [value]) => { text(value)?; },
        ("TNegate", [body]) => type_syntax(body)?,
        ("TTuple" | "TList", [body]) => { for ty in unspine(body, "TArg", "TArgsEnd")? { type_syntax(ty)?; } },
        ("TApp", [head, args]) => {
            type_syntax(head)?;
            let args = unspine(args, "TArg", "TArgsEnd")?;
            if args.is_empty() { return Err(err("empty type application")); }
            for arg in args { type_syntax(arg)?; }
        },
        ("TFun", [a, b]) => { arrow_domain(a)?; type_syntax(b)?; },
        ("TFunEff", [a, row, b]) => { arrow_domain(a)?; if parts(row)?.0 != "TRow" { return Err(err("expected effect row")); } type_syntax(row)?; type_syntax(b)?; },
        ("TForall", [params, body]) => { quantifiers(params)?; type_syntax(body)?; },
        ("TUsing", [bounds, body]) => { type_bounds(bounds)?; type_syntax(body)?; },
        ("TRefined", [predicate, carrier]) => { predicate_type_syntax(predicate)?; type_syntax(carrier)?; },
        ("TSigma", [label, ty, rest]) => { local(text(label)?)?; type_syntax(ty)?; type_syntax(rest)?; },
        ("TInfix", [op, a, b]) => { if !predicate_operator(text(op)?) { global_name(op)?; } type_syntax(a)?; type_syntax(b)?; },
        ("TUsageArrow", [usage, arrow]) => {
            if crate::types::Mult::parse(text(usage)?).is_none() { return Err(err("invalid arrow usage")); }
            type_syntax(arrow)?;
        },
        ("TEvidenceField" | "TIndexLambda", [label, body]) => { local(text(label)?)?; type_syntax(body)?; },
        ("TUnpackField", [flag, body]) => { boolean(flag)?; type_syntax(body)?; },
        ("TRow", [labels, tail]) => {
            for label in unspine(labels, "TArg", "TArgsEnd")? { type_syntax(label)?; }
            if !matches!(tail, J::Null) { local(text(tail)?)?; }
        },
        _ => return Err(err("unsupported or malformed type node")),
    }
    Ok(())
}
fn arrow_domain(value: &J) -> R<()> {
    if let ("TBound", [label, ty, rest]) = parts(value)? {
        local(text(label)?)?;
        if !matches!(parts(rest)?, ("TBoundsEnd", [])) { return Err(err("dependent arrow has multiple binders")); }
        type_syntax(ty)
    } else { type_syntax(value) }
}
fn type_bounds(value: &J) -> R<()> {
    let mut cursor = value;
    let mut seen = BTreeSet::new();
    loop {
        match parts(cursor)? {
            ("TBoundsEnd", []) => return Ok(()),
            ("TBound", [label, ty, rest]) => {
                let label = text(label)?;
                if !label.is_empty() && !seen.insert(local(label)?) { return Err(err("duplicate context binder")); }
                if label.is_empty() { predicate_type_syntax(ty)?; } else { type_syntax(ty)?; }
                cursor = rest;
            },
            _ => return Err(err("invalid context spine")),
        }
    }
}
fn quantifiers(value: &J) -> R<()> {
    let mut cursor = value;
    let mut seen = BTreeSet::new();
    loop {
        match parts(cursor)? {
            ("TQuantifiersEnd", []) if !seen.is_empty() => return Ok(()),
            ("TQuantifier", [label, flag, kind, rest]) => {
                if !seen.insert(local(text(label)?)?) { return Err(err("duplicate quantifier")); }
                boolean(flag)?;
                if !matches!(parts(kind)?, ("TNoKind", [])) { type_syntax(kind)?; }
                cursor = rest;
            },
            _ => return Err(err("invalid quantifier spine")),
        }
    }
}
fn integer(value: &str) -> bool {
    let digits = value.strip_prefix('-').unwrap_or(value);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}
fn pattern(value: &J, bound: &mut BTreeSet<String>) -> R<()> {
    match parts(value)? {
        ("PWild" | "PArgsEnd", []) => {},
        ("PVar", [label]) => {
            let label = local(text(label)?)?;
            if !bound.insert(label.into()) { return Err(err("duplicate pattern binder")); }
        },
        ("PLitInt", [literal]) => { if !integer(text(literal)?) { return Err(err("invalid pattern integer")); } },
        ("PLitStr" | "PLitSym", [literal]) => { text(literal)?; },
        ("PLitChar", [literal]) => { if text(literal)?.chars().count() != 1 { return Err(err("invalid character pattern")); } },
        ("PTuple" | "PList", [args]) => {
            for arg in unspine_or_flat(args, "PArg", "PArgsEnd")? { pattern(arg, bound)?; }
        },
        ("PCon", [ctor, args]) => { global_name(ctor)?; for arg in unspine(args, "PArg", "PArgsEnd")? { pattern(arg, bound)?; } },
        ("PAs", [label, body]) => {
            let label = local(text(label)?)?;
            if !bound.insert(label.into()) { return Err(err("duplicate as-pattern binder")); }
            pattern(body, bound)?;
        },
        ("PCons" | "PArg", [head, tail]) => { pattern(head, bound)?; pattern(tail, bound)?; },
        ("PAnn", [body, annotation]) => { pattern(body, bound)?; type_syntax(annotation)?; },
        ("PFamilyCon", [fallback, candidate, args]) => {
            vector_pair(fallback, candidate)?;
            for arg in unspine(args, "PArg", "PArgsEnd")? { pattern(arg, bound)?; }
        },
        _ => return Err(err("unsupported or malformed pattern node")),
    }
    Ok(())
}
fn vector_pair(fallback: &J, candidate: &J) -> R<()> {
    let fallback = raw(text(fallback)?)?;
    if !matches!((fallback.as_str(), text(candidate)?), ("data/core.Nil", "b.Vec.Nil") | ("data/core.Cons", "b.Vec.Cons")) {
        return Err(err("invalid compiler constructor alternative"));
    }
    Ok(())
}
fn patterns(values: &J, outer: &BTreeSet<String>) -> R<BTreeSet<String>> {
    let mut bound = BTreeSet::new();
    for value in array(values)? { pattern(value, &mut bound)?; }
    bound.extend(outer.iter().cloned());
    Ok(bound)
}
fn decision_argument(value: &J, bound: &BTreeSet<String>) -> R<()> {
    match parts(value)? {
        ("EApp", [head, input]) if matches!(parts(head), Ok(("ECon", [J::Str(identity), end])) if identity == "NonZero" && matches!(parts(end), Ok(("EArgsEnd", [])))) =>
            expression(input, bound),
        _ => expression(value, bound),
    }
}

fn expression(value: &J, bound: &BTreeSet<String>) -> R<()> {
    match parts(value)? {
        ("EUnit", []) => {},
        ("EVar", [value]) => { if !bound.contains(text(value)?) { global_name(value)?; } },
        ("ELitInt", [literal]) => { if !integer(text(literal)?) { return Err(err("invalid integer literal")); } },
        ("ELitFloat", [literal]) => { let n = text(literal)?.parse::<f64>().map_err(|_| err("invalid float literal"))?; if !n.is_finite() { return Err(err("nonfinite float literal")); } },
        ("ELitStr" | "ELitSym", [literal]) => { text(literal)?; },
        ("ELitChar", [literal]) => { if text(literal)?.chars().count() != 1 { return Err(err("invalid character literal")); } },
        ("ENeg", [value]) => expression(value, bound)?,
        ("EApp", [head, input]) if matches!(parts(head), Ok(("EVar", [J::Str(identity)])) if identity == "b.decide") => {
            expression(head, bound)?;
            decision_argument(input, bound)?;
        },
        ("EApp" | "EGuarded", [a, b]) => { expression(a, bound)?; expression(b, bound)?; },
        ("EAnn", [value, annotation]) => { expression(value, bound)?; type_syntax(annotation)?; },
        ("ELam", [pats, value]) => expression(value, &patterns(pats, bound)?)?,
        ("EIf", [condition, yes, no]) => { expression(condition, bound)?; expression(yes, bound)?; expression(no, bound)?; },
        ("EBin", [operator, a, b]) => { global_name(operator)?; expression(a, bound)?; expression(b, bound)?; },
        ("ECon", [ctor, args]) => { global_name(ctor)?; for arg in unspine(args, "EArg", "EArgsEnd")? { expression(arg, bound)?; } },
        ("ETuple" | "EList" | "ERange" | "EMap", [args]) => {
            let arguments = unspine_or_flat(args, "EArg", "EArgsEnd")?;
            let tag = parts(value)?.0;
            if tag == "ERange" && !matches!(arguments.len(), 2 | 3) { return Err(err("invalid range arity")); }
            if tag == "EMap" && arguments.len() % 2 != 0 { return Err(err("invalid map arity")); }
            for arg in arguments { expression(arg, bound)?; }
        },
        ("ECase", [subject, alternatives]) => {
            expression(subject, bound)?;
            let items = array(alternatives)?;
            if matches!(items.first(), Some(J::Str(s)) if s == "EAlt" || s == "EAltsEnd") {
                let mut cursor = alternatives;
                loop {
                    match parts(cursor)? {
                        ("EAltsEnd", []) => break,
                        ("EAlt", [pat, body, rest]) => {
                            let mut locals = BTreeSet::new(); pattern(pat, &mut locals)?;
                            locals.extend(bound.iter().cloned()); expression(body, &locals)?; cursor = rest;
                        },
                        _ => return Err(err("invalid case alternatives")),
                    }
                }
            } else {
                for alt in items {
                    match parts(alt)? {
                        ("EAlt", [pat, body]) => {
                            let mut locals = BTreeSet::new(); pattern(pat, &mut locals)?;
                            locals.extend(bound.iter().cloned()); expression(body, &locals)?;
                        },
                        _ => return Err(err("invalid case alternatives")),
                    }
                }
            }
        },
        ("ELet", [bindings, body]) => {
            let mut scope = bound.clone();
            let items = array(bindings)?;
            if matches!(items.first(), Some(J::Str(s)) if s == "EBinding" || s == "EBindingsEnd") {
                let mut cursor = bindings;
                loop {
                    match parts(cursor)? {
                        ("EBindingsEnd", []) => break,
                        ("EBinding", [label, value, rest]) => { expression(value, &scope)?; scope.insert(local(text(label)?)?.into()); cursor = rest; },
                        _ => return Err(err("invalid let binding")),
                    }
                }
            } else {
                for row in items {
                    match parts(row)? {
                        ("EBinding", [label, value]) => { expression(value, &scope)?; scope.insert(local(text(label)?)?.into()); },
                        _ => return Err(err("invalid let binding")),
                    }
                }
            }
            expression(body, &scope)?;
        },
        ("ELocalGroup" | "ELetRec", [bindings, body]) => {
            let scope = local_group(bindings, bound, parts(value)?.0 == "ELetRec")?;
            expression(body, &scope)?;
        },
        ("EProject", [value, label]) => { expression(value, bound)?; local(text(label)?)?; },
        ("ERecord", [ctor, fields]) => {
            global_name(ctor)?;
            let items = array(fields)?;
            let mut seen = BTreeSet::new();
            if matches!(items.first(), Some(J::Str(s)) if s == "ERecordField" || s == "EArgsEnd") {
                let mut cursor = fields;
                loop {
                    match parts(cursor)? {
                        ("EArgsEnd", []) => break,
                        ("ERecordField", [label, value, rest]) => {
                            let label = local(text(label)?)?;
                            if !seen.insert(label) { return Err(err("duplicate record field")); }
                            expression(value, bound)?; cursor = rest;
                        },
                        _ => return Err(err("invalid record field")),
                    }
                }
            } else {
                for row in items {
                    match parts(row)? {
                        ("ERecordField", [label, value]) => {
                            let label = local(text(label)?)?;
                            if !seen.insert(label) { return Err(err("duplicate record field")); }
                            expression(value, bound)?;
                        },
                        _ => return Err(err("invalid record field")),
                    }
                }
            }
        },
        ("EFamilyCon", [fallback, candidate, args]) => {
            vector_pair(fallback, candidate)?;
            for arg in unspine(args, "EArg", "EArgsEnd")? { expression(arg, bound)?; }
        },
        _ => return Err(err("unsupported or malformed expression node")),
    }
    Ok(())
}
fn local_group(value: &J, outer: &BTreeSet<String>, recursive: bool) -> R<BTreeSet<String>> {
    let mut scope = outer.clone();
    let items = array(value)?;
    let legacy = matches!(
        items.first(),
        Some(J::Str(s)) if matches!(s.as_str(), "ELocalEnd" | "ELocalStrict" | "ELocalMemo" | "ELocalSignature")
    );
    if legacy {
        if recursive {
            let mut cursor = value;
            let mut declared = BTreeSet::new();
            loop {
                match parts(cursor)? {
                    ("ELocalEnd", []) => break,
                    ("ELocalStrict", [pat, _, rest]) => { let mut names = BTreeSet::new(); pattern(pat, &mut names)?; for n in names { if !declared.insert(n.clone()) { return Err(err("duplicate recursive binding")); } scope.insert(n); } cursor = rest; },
                    ("ELocalMemo", [label, _, rest]) => { let n = local(text(label)?)?; if !declared.insert(n.into()) { return Err(err("duplicate recursive memo binding")); } scope.insert(n.into()); cursor = rest; },
                    ("ELocalSignature", [_, _, rest]) => cursor = rest,
                    _ => return Err(err("invalid recursive local group")),
                }
            }
        }
        let mut cursor = value;
        let mut signatures = BTreeSet::new();
        loop {
            match parts(cursor)? {
                ("ELocalEnd", []) => break,
                ("ELocalStrict", [pat, value, rest]) => { expression(value, &scope)?; let mut names = BTreeSet::new(); pattern(pat, &mut names)?; scope.extend(names); cursor = rest; },
                ("ELocalMemo", [label, value, rest]) => { expression(value, &scope)?; scope.insert(local(text(label)?)?.into()); cursor = rest; },
                ("ELocalSignature", [label, ty, rest]) => { if !signatures.insert(local(text(label)?)?) { return Err(err("duplicate local signature")); } type_syntax(ty)?; cursor = rest; },
                _ => return Err(err("invalid local group")),
            }
        }
        if signatures.iter().any(|n| !scope.contains(*n)) { return Err(err("orphan local signature")); }
        return Ok(scope);
    }
    if recursive {
        let mut declared = BTreeSet::new();
        for row in items {
            match parts(row)? {
                ("ELocalStrict", [pat, _]) => { let mut names = BTreeSet::new(); pattern(pat, &mut names)?; for n in names { if !declared.insert(n.clone()) { return Err(err("duplicate recursive binding")); } scope.insert(n); } },
                ("ELocalMemo", [label, _]) => { let n = local(text(label)?)?; if !declared.insert(n.into()) { return Err(err("duplicate recursive memo binding")); } scope.insert(n.into()); },
                ("ELocalSignature", [_, _]) => {},
                _ => return Err(err("invalid recursive local group")),
            }
        }
    }
    let mut signatures = BTreeSet::new();
    for row in items {
        match parts(row)? {
            ("ELocalStrict", [pat, value]) => { expression(value, &scope)?; let mut names = BTreeSet::new(); pattern(pat, &mut names)?; scope.extend(names); },
            ("ELocalMemo", [label, value]) => { expression(value, &scope)?; scope.insert(local(text(label)?)?.into()); },
            ("ELocalSignature", [label, ty]) => { if !signatures.insert(local(text(label)?)?) { return Err(err("duplicate local signature")); } type_syntax(ty)?; },
            _ => return Err(err("invalid local group")),
        }
    }
    if signatures.iter().any(|n| !scope.contains(*n)) { return Err(err("orphan local signature")); }
    Ok(scope)
}
fn clauses(value: &J) -> R<()> {
    let rows = array(value)?;
    if rows.is_empty() { return Err(err("function has no clauses")); }
    for clause in rows {
        let [pats, body] = array(clause)? else { return Err(err("invalid clause arity")) };
        expression(body, &patterns(pats, &BTreeSet::new())?)?;
    }
    Ok(())
}
fn parameters(value: &J) -> R<()> {
    let mut seen = BTreeSet::new();
    for row in array(value)? {
        let [label, flag, kind] = array(row)? else { return Err(err("invalid parameter arity")) };
        if !seen.insert(local(text(label)?)?) { return Err(err("duplicate type parameter")); }
        boolean(flag)?;
        if !matches!(kind, J::Null) { type_syntax(kind)?; }
    }
    Ok(())
}
fn law(value: &J, outer: &BTreeSet<String>) -> R<()> {
    match parts(value)? {
        ("LawForall", [params, body]) => {
            parameters(params)?;
            if array(params)?.is_empty() { return Err(err("empty law quantifier")); }
            law(body, outer)?;
        },
        ("LawUsing", [bounds, body]) => {
            let mut scope = outer.clone();
            for bound in array(bounds)? {
                let [label, ty] = array(bound)? else { return Err(err("invalid law bound arity")) };
                let label = text(label)?;
                if !label.is_empty() { if !scope.insert(local(label)?.into()) { return Err(err("duplicate law context binder")); } }
                type_syntax(ty)?;
            }
            law(body, &scope)?;
        },
        ("LawArrow", [label, domain, body]) => {
            type_syntax(domain)?;
            let mut scope = outer.clone();
            if !matches!(label, J::Null) { scope.insert(local(text(label)?)?.into()); }
            law(body, &scope)?;
        },
        ("LawEquation", [a, b]) => { expression(a, outer)?; expression(b, outer)?; },
        _ => return Err(err("unsupported or malformed law")),
    }
    Ok(())
}

#[derive(Default)]
struct Declarations {
    names: BTreeSet<(String, String)>,
    functions: BTreeSet<String>,
    markers: BTreeSet<String>,
}
fn declarations(value: &J, home: &str, scope: Option<&str>, state: &mut Declarations) -> R<()> {
    let nested = scope.is_some();
    for row in array(value)? {
        let (tag, fields) = parts(row)?;
        let member = match (tag, fields) {
            ("DMutator", [member]) => member,
            ("DSig" | "DFun" | "DLaw", [member, _]) => member,
            ("DMethod" | "DData" | "DRecord" | "DCodata" | "DClass", [member, _, _]) => member,
            ("DPrim", [member, _, _, _]) => member,
            ("DInstance", [_, member, _, _, _]) => member,
            _ => return Err(err("unsupported or malformed declaration")),
        };
        let member = text(member)?;
        let identity = if nested && !member.starts_with("i.") { local(member)?.to_string() } else { let id = raw(member)?; owned(home, &id)?; id };
        if !state.names.insert((tag.into(), identity.clone())) { return Err(err("duplicate declaration")); }
        let namespace = match tag {
            "DData" | "DRecord" | "DCodata" | "DClass" => Some("type-definition"),
            "DFun" | "DInstance" | "DPrim" => Some("value-definition"),
            _ => None,
        };
        if let Some(namespace) = namespace {
            if !state.names.insert((namespace.into(), identity.clone())) { return Err(err("duplicate defining identity")); }
        }
        match (tag, fields) {
            ("DSig", [_, annotation]) => type_syntax(annotation)?,
            ("DFun", [_, body]) => { clauses(body)?; if !nested { state.functions.insert(identity); } },
            ("DLaw", [_, proposition]) if nested => law(proposition, &BTreeSet::new())?,
            ("DMutator", [_]) if !nested => { state.markers.insert(identity); },
            ("DMethod", [label, symbol, annotation]) if nested => {
                let label = local(text(label)?)?;
                let id = raw(text(symbol)?)?;
                if id != format!("{}.{}", scope.unwrap(), label) { return Err(err("method identity differs from its defining class slot")); }
                type_syntax(annotation)?;
            },
            ("DPrim", [_, annotation, spec, bodies]) if !nested => {
                type_syntax(annotation)?;
                if !matches!(spec, J::Null) { expression(spec, &BTreeSet::new())?; }
                let bodies = array(bodies)?;
                if bodies.is_empty() { return Err(err("primitive has no target body")); }
                for body in bodies { primitive_body(body)?; }
            },
            ("DData" | "DRecord" | "DCodata", [_, params, fields]) => {
                parameters(params)?;
                let mut seen = BTreeSet::new();
                for row in array(fields)? {
                    let [member, annotation] = array(row)? else { return Err(err("invalid field arity")) };
                    let member = text(member)?;
                    if !seen.insert(member) { return Err(err("duplicate constructor or field")); }
                    if tag == "DData" {
                        let id = raw(member)?; owned(home, &id)?;
                        if !state.names.insert(("ctor".into(), id)) { return Err(err("duplicate defining constructor")); }
                    } else { local(member)?; }
                    type_syntax(annotation)?;
                }
            },
            ("DClass", [_, params, members]) => { parameters(params)?; declarations(members, home, Some(&identity), &mut Declarations::default())?; },
            ("DInstance", [flag, _, params, target, members]) => { boolean(flag)?; parameters(params)?; type_syntax(target)?; declarations(members, home, Some(&identity), &mut Declarations::default())?; },
            _ => return Err(err("declaration not valid in this scope")),
        }
    }
    Ok(())
}

/// Called by the real `.cinchif` parser, before any interface is admitted.
/// Structural validity is deliberately not a claim that a body typechecks:
/// the consuming compiler must re-elaborate and compare its actual schemes.
pub(crate) fn validate_native_module(table: &J, module: &str, source_hash: &str) -> R<()> {
    let fields = object(table, &["schema", "module", "source_hash", "declarations", "bindings", "unsupported"])?;
    if fields["schema"] != J::Num(1) || text(&fields["module"])? != module || text(&fields["source_hash"])? != source_hash {
        return Err(err("schema, defining module, or source hash mismatch"));
    }
    bounded(&fields["declarations"], 0)?;
    let mut state = Declarations::default();
    declarations(&fields["declarations"], module, None, &mut state)?;
    let mut unsupported = BTreeSet::new();
    for identity in array(&fields["unsupported"])? {
        let identity = text(identity)?;
        owned(module, identity)?;
        if !unsupported.insert(identity) { return Err(err("duplicate unsupported identity")); }
    }
    let mut bindings = BTreeSet::new();
    let mut marked = BTreeSet::new();
    for row in array(&fields["bindings"])? {
        let fields = object(row, &["identity", "resolved", "mutator"])?;
        let identity = text(&fields["identity"])?;
        owned(module, identity)?;
        if !bindings.insert(identity.to_string()) || unsupported.contains(identity) || !state.functions.contains(identity) {
            return Err(err("duplicate, unsupported, or bodyless native binding"));
        }
        interface::native_resolved_from_json(&fields["resolved"]).map_err(|error| err(&error.to_string()))?;
        if boolean(&fields["mutator"])? { marked.insert(identity.to_string()); }
    }
    if marked != state.markers { return Err(err("mutator marker differs from binding contract")); }
    if state.functions != bindings { return Err(err("native function lacks its actual checked scheme")); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::LazyLock;

    static INTERFACES: LazyLock<Vec<crate::interface::Iface>> = LazyLock::new(|| {
        crate::driver::check_sources_ifaces(
            "module main\n\
             \x20 import effect/test/mutate\n\
             \x20 export main, plugin\n\
             \x20 data Hidden\n\
             \x20   Hidden : Bool -> Hidden\n\
             \x20 helper : Hidden -> Bool\n\
             \x20 helper value = case value of Hidden answer -> answer\n\
             \x20 #[mutator]\n\
             \x20 plugin : MutateCtx -> CoreExpr -> List Mutant\n\
             \x20 plugin _ expression = if helper (Hidden True) then [mutant \"preserve\" expression] else []\n\
             \x20 main : Int\n\
             \x20 main = 0\n",
            "<native-wire-contract-test>",
        ).expect("real checked native declarations").1
    });
    fn iface(module: &str) -> &'static crate::interface::Iface {
        INTERFACES.iter().find(|i| i.module == module).expect("real defining interface")
    }
    fn table(module: &str) -> J {
        iface(module).exports.extra.get("native_module").expect("production exporter table").clone()
    }
    fn rows(table: &J, key: &str) -> Vec<J> {
        let J::Obj(table) = table else { panic!("module table") };
        array(&table[key]).unwrap().to_vec()
    }

    #[test]
    fn native_wire_actual_nonzero_decision_bodies_roundtrip() {
        let original = iface("data/non-zero");
        let decoded = crate::interface::Iface::from_json(&original.to_json()).expect("independent decision artifact parser");
        assert_eq!(decoded.exports.extra["native_module"], original.exports.extra["native_module"]);
        let native = table("data/non-zero");
        let declarations = rows(&native, "declarations");
        let bindings = rows(&native, "bindings");
        for expected in ["data/non-zero.non-zero", "data/non-zero.non-zero-nat"] {
            assert!(declarations.iter().any(|row| matches!(parts(row), Ok(("DFun", [J::Str(identity), _])) if raw(identity).as_deref() == Ok(expected))),
                "missing actual checked decision body {expected}: {native:?}");
            assert!(bindings.iter().any(|row| matches!(row, J::Obj(fields) if fields.get("identity") == Some(&J::from(expected)))),
                "missing complete actual decision binding {expected}");
        }
        fn references(value: &J, identity: &str) -> bool {
            match value {
                J::Arr(fields) => matches!(fields.as_slice(), [J::Str(tag), J::Str(name), _] if matches!(tag.as_str(), "PCon" | "ECon") && name == identity)
                    || fields.iter().any(|field| references(field, identity)),
                J::Obj(fields) => fields.values().any(|field| references(field, identity)),
                _ => false,
            }
        }
        assert!(references(&native, "b.Yes"));
        assert!(references(&native, "b.No"));
        assert!(!references(&native, "b.Dec.Yes"));
        assert!(!references(&native, "b.Dec.No"));
        validate_native_module(&native, "data/non-zero", &original.source_hash).unwrap();
        assert!(global_name(&J::from("b.Dec.Forged")).is_err());
        assert!(expression(&node("ECon", ["NonZero".into(), node("EArgsEnd", [])]), &BTreeSet::new()).is_err());
    }

    #[test]
    fn native_wire_actual_property_and_mutate_tables_roundtrip() {
        for module in ["effect/test/property", "effect/test/mutate", "main"] {
            let original = iface(module);
            let decoded = crate::interface::Iface::from_json(&original.to_json()).expect("independent artifact parser");
            assert_eq!(decoded.exports.extra["native_module"], original.exports.extra["native_module"]);
            assert_eq!(decoded.iface_hash(), original.iface_hash());
            validate_native_module(&table(module), module, &original.source_hash).unwrap();
        }
        let property = table("effect/test/property");
        let declarations = rows(&property, "declarations");
        assert!(declarations.iter().any(|d| matches!(parts(d), Ok(("DClass", [J::Str(id), _, _])) if raw(id).as_deref() == Ok("effect/test/property.MutateValue"))));
        assert!(declarations.iter().any(|d| matches!(parts(d), Ok(("DInstance", _)))));
        assert!(rows(&property, "bindings").iter().any(|b| matches!(b, J::Obj(fields) if fields["identity"] == J::from("effect/test/property.perturb-finite"))));
        let mutate = table("effect/test/mutate");
        let bindings = rows(&mutate, "bindings");
        for plugin in ["default-mutators", "swap-non-comm", "rebracket-non-assoc", "duplicate-non-idempotent", "flip-comparison", "flip-boolean-branch"] {
            assert!(bindings.iter().any(|b| matches!(b, J::Obj(fields) if fields["identity"] == J::from(format!("effect/test/mutate.{plugin}")) && fields["mutator"] == J::Bool(true))), "{plugin} must carry its actual checked body and scheme");
        }
        assert!(bindings.iter().any(|b| matches!(b, J::Obj(fields) if fields["identity"] == J::from("effect/test/mutate.mutate-values"))));
        let local = iface("main");
        assert!(!local.exports.values.iter().any(|v| v.name == "helper"));
        assert!(!local.exports.types.iter().any(|t| t.name == "Hidden"));
        let private_declarations = rows(&table("main"), "declarations");
        assert!(private_declarations.iter().any(|d| matches!(parts(d), Ok(("DData", [J::Str(id), _, _])) if raw(id).as_deref() == Ok("main.Hidden"))));
        assert!(private_declarations.iter().any(|d| matches!(parts(d), Ok(("DFun", [J::Str(id), _])) if raw(id).as_deref() == Ok("main.helper"))));
    }

    #[test]
    fn native_wire_rejects_untrusted_malformed_and_inconsistent_metadata() {
        let original = iface("main");
        let valid = table("main");
        assert!(validate_native_module(&valid, "other", &original.source_hash).is_err());
        assert!(validate_native_module(&valid, "main", "different-admitted-source").is_err());
        let J::Obj(mut missing_body) = valid.clone() else { unreachable!() };
        let J::Arr(declarations) = missing_body.get_mut("declarations").unwrap() else { unreachable!() };
        declarations.retain(|d| !matches!(parts(d), Ok(("DFun", [J::Str(id), _])) if raw(id).as_deref() == Ok("main.plugin")));
        assert!(validate_native_module(&J::Obj(missing_body), "main", &original.source_hash).is_err());
        let J::Obj(mut missing_marker) = valid.clone() else { unreachable!() };
        let J::Arr(declarations) = missing_marker.get_mut("declarations").unwrap() else { unreachable!() };
        declarations.retain(|d| !matches!(parts(d), Ok(("DMutator", _))));
        assert!(validate_native_module(&J::Obj(missing_marker), "main", &original.source_hash).is_err());
        let J::Obj(mut duplicate) = valid.clone() else { unreachable!() };
        let J::Arr(declarations) = duplicate.get_mut("declarations").unwrap() else { unreachable!() };
        declarations.push(declarations[0].clone());
        assert!(validate_native_module(&J::Obj(duplicate), "main", &original.source_hash).is_err());
        for malformed in [
            node("DFun", [interface::interface_global("main.untrusted").into(), J::Arr(vec![J::Arr(vec![J::Arr(vec![]), node("EVar", ["not-in-scope".into()])])])]),
            node("DData", [interface::interface_global("other.Hidden").into(), J::Arr(vec![]), J::Arr(vec![])]),
            node("DSig", [interface::interface_global("main.bad").into(), node("TFun", [node("TArgsEnd", []), node("TName", ["Int".into()])])]),
            node("DFun", [interface::interface_global("main.bad").into()]),
        ] {
            let J::Obj(mut bad) = valid.clone() else { unreachable!() };
            let J::Arr(declarations) = bad.get_mut("declarations").unwrap() else { unreachable!() };
            declarations.push(malformed);
            assert!(validate_native_module(&J::Obj(bad), "main", &original.source_hash).is_err());
        }
        let mut untrusted = original.clone();
        let J::Obj(metadata) = untrusted.exports.extra.get_mut("native_module").unwrap() else { unreachable!() };
        metadata.insert("source_hash".into(), "forged".into());
        assert!(crate::interface::Iface::from_json(&untrusted.to_json()).is_err());
    }

    #[test]
    fn native_wire_real_char_primitives_retain_source_and_proof_syntax() {
        let original = iface("data/char");
        let table = table("data/char");
        let declarations = rows(&table, "declarations");
        let unsupported = rows(&table, "unsupported");
        for member in ["char-to-u32", "raw-u32-to-char"] {
            let identity = format!("data/char.{member}");
            assert!(!unsupported.contains(&J::from(&identity)), "actual primitive is transportable: {identity}");
            let declaration = declarations.iter().find(|row| matches!(parts(row),
                Ok(("DPrim", [J::Str(symbol), _, _, _])) if raw(symbol).as_deref() == Ok(identity.as_str())))
                .expect("actual public and private primitive declarations");
            let ("DPrim", [_, annotation, spec, bodies]) = parts(declaration).unwrap() else { unreachable!() };
            type_syntax(annotation).unwrap();
            assert_eq!(spec, &J::Null, "the actual Char primitives have no separate spec expression");
            let bodies = array(bodies).unwrap();
            assert_eq!(bodies.len(), 1);
            let ("PrimBody", [family, fragment, unsafe_body, when, proof, uses, immarg]) = parts(&bodies[0]).unwrap() else { unreachable!() };
            assert_eq!(family, &J::from("llvm"));
            assert!(!text(fragment).unwrap().trim().is_empty());
            assert_eq!(unsafe_body, &J::Bool(false));
            assert!(array(when).unwrap().is_empty());
            assert!(array(uses).unwrap().is_empty());
            assert!(array(immarg).unwrap().is_empty());
            assert_eq!(proof, &node("RewriteTerm", [node("EVar", ["verify".into()])]));
            primitive_body(&bodies[0]).unwrap();
            if member == "char-to-u32" {
                let ("TFun", [_, result]) = parts(annotation).unwrap() else { panic!("dependent source arrow") };
                let ("TRefined", [predicate, _]) = parts(result).unwrap() else { panic!("actual source refinement") };
                assert!(matches!(parts(predicate), Ok(("TInfix", [J::Str(operator), _, _])) if operator == "&&"));
            }
        }
        assert!(!original.exports.values.iter().any(|value| value.name == "raw-u32-to-char"));
        let decoded = crate::interface::Iface::from_json(&original.to_json()).expect("DPrim accepted by real interface admission");
        assert_eq!(decoded.exports.extra["native_module"], table);
        assert_eq!(decoded.iface_hash(), original.iface_hash());
    }

    #[test]
    fn native_wire_primitive_validation_does_not_grant_proof_word_authority() {
        let table = table("data/char");
        let declarations = rows(&table, "declarations");
        let declaration = declarations.iter().find(|row| matches!(parts(row), Ok(("DPrim", _)))).unwrap();
        let ("DPrim", [_, _, _, bodies]) = parts(declaration).unwrap() else { unreachable!() };
        let source = &array(bodies).unwrap()[0];
        for malformed in [
            node("PrimBody", ["llvm".into()]),
            {
                let J::Arr(mut fields) = source.clone() else { unreachable!() };
                fields[3] = J::Num(1);
                J::Arr(fields)
            },
            {
                let J::Arr(mut fields) = source.clone() else { unreachable!() };
                fields[5] = J::Bool(true);
                J::Arr(fields)
            },
            {
                let J::Arr(mut fields) = source.clone() else { unreachable!() };
                fields[6] = J::Arr(vec![J::Arr(vec!["data/char.forged".into(), node("TName", ["I64".into()])])]);
                J::Arr(fields)
            },
            {
                let J::Arr(mut fields) = source.clone() else { unreachable!() };
                fields[7] = J::Arr(vec![J::Num(0), J::Num(0)]);
                J::Arr(fields)
            },
        ] { assert!(primitive_body(&malformed).is_err()); }
        let proof_word = node("EVar", ["verify".into()]);
        assert!(proof_expression(&proof_word).is_ok(), "only syntax, not checked proof evidence");
        assert!(expression(&proof_word, &BTreeSet::new()).is_err(), "proof word is not an ordinary executable global");
        assert!(condition(&node("EApp", [node("EVar", ["verify".into()]), node("EVar", ["darwin".into()])])).is_err());
    }

    fn json_depth(value: &J) -> usize {
        let mut max_depth = 0;
        let mut stack = vec![(value, 0usize)];
        while let Some((cur, depth)) = stack.pop() {
            if depth > max_depth { max_depth = depth; }
            match cur {
                J::Arr(items) => { for child in items { stack.push((child, depth + 1)); } }
                J::Obj(fields) => { for child in fields.values() { stack.push((child, depth + 1)); } }
                _ => {}
            }
        }
        max_depth
    }

    #[test]
    fn native_wire_flattens_large_sequences_to_constant_json_depth() {
        let mut src = String::from("module Main where\n  big-list :: List Int\n  big-list = [");
        for i in 0..500 {
            if i > 0 { src.push_str(", "); }
            src.push_str(&i.to_string());
        }
        src.push_str("]\n\n  big-case :: Int -> Int\n  big-case x = case x of\n");
        for i in 0..300 {
            src.push_str(&format!("    {i} -> {}\n", i + 1));
        }
        src.push_str("    _ -> 0\n\n  big-let :: Int -> Int\n  big-let x = let\n");
        for i in 0..300 {
            if i == 0 {
                src.push_str("    v0 = x\n");
            } else {
                src.push_str(&format!("    v{i} = v{}\n", i - 1));
            }
        }
        src.push_str("  in v299\n");

        let ifaces = crate::driver::check_sources_ifaces(&src, "<flat-sequence-test>")
            .expect("large sequences must typecheck").1;
        let main_iface = ifaces.iter().find(|i| i.module == "Main").expect("Main interface");
        let native = main_iface.exports.extra.get("native_module").expect("native_module table");
        validate_native_module(native, "Main", &main_iface.source_hash).expect("large sequences must validate");
        let depth = json_depth(native);
        assert!(depth < 32, "expected O(1) JSON depth for 500-element list / 300-arm case / 300-binding let, got {depth}");

        // Legacy right-nested cons-spine encodings remain accepted for backwards compatibility.
        let legacy_list = node("EList", [
            node("EArg", [node("ELitInt", ["1".into()]), node("EArg", [node("ELitInt", ["2".into()]), node("EArgsEnd", [])])]),
        ]);
        let legacy_case = node("ECase", [
            node("ELitInt", ["1".into()]),
            node("EAlt", [node("PLitInt", ["1".into()]), node("ELitInt", ["2".into()]), node("EAltsEnd", [])]),
        ]);
        let legacy_local = node("ELocalGroup", [
            node("ELocalStrict", [node("PVar", ["a".into()]), node("ELitInt", ["1".into()]), node("ELocalEnd", [])]),
            node("EVar", ["a".into()]),
        ]);
        let empty = BTreeSet::new();
        assert!(expression(&legacy_list, &empty).is_ok());
        assert!(expression(&legacy_case, &empty).is_ok());
        assert!(expression(&legacy_local, &empty).is_ok());
    }
}