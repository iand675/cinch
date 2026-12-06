//! Direct O(N) flat AST desugaring for built-in `deriving (...)` / `#[derive(...)]`
//! classes (`Generic`, `Eq`, `Show`) on `data` and `record` declarations.
//!
//! Non-built-in classes (such as `ToJSON`, `FromJSON`, or user/library classes)
//! emit `Decl::PendingDerive` so the staging pass can dispatch to any library-
//! registered `#[deriver(Class)]` stage function (with `DeriveAnyClass` fallback).
//! Library-owned attributes (such as `#[json(...)]` or `#[codec(...)]`) are NOT
//! parsed here — they stay attached to the AST and are validated/reified generically.

use std::collections::HashSet;

use crate::ast::{
    Alt, Attribute, ConPath, Constraint, CtorDecl, DataDecl, Decl, Equation, Import, InstDecl,
    Name, Oblig, Pat, RecordDecl, Term, Type, VarPath,
};
use crate::lexer::Span;
use crate::{Error, Result};

const GENERIC_ALIAS: &str = "__CinchGeneric";
const SHOW_ALIAS: &str = "__CinchShow";
const STRING_ALIAS: &str = "__CinchString";

fn con_path(parts: &[&str], span: Span) -> ConPath {
    ConPath {
        segments: parts.iter().map(|p| Name::new(*p, span)).collect(),
    }
}

fn var_path(quals: &[&str], name: &str, span: Span) -> VarPath {
    VarPath {
        quals: quals.iter().map(|q| Name::new(*q, span)).collect(),
        name: Name::new(name, span),
    }
}

fn ty_con(parts: &[&str], span: Span) -> Type {
    Type::Con(con_path(parts, span), span)
}

fn ty_var(name: &str, span: Span) -> Type {
    Type::Var(Name::new(name, span), span)
}

fn ty_app(f: Type, args: Vec<Type>, span: Span) -> Type {
    args.into_iter()
        .fold(f, |acc, arg| Type::App(Box::new(acc), Box::new(arg), span))
}

fn term_con(parts: &[&str], span: Span) -> Term {
    Term::Con(con_path(parts, span))
}

fn term_var(quals: &[&str], name: &str) -> Term {
    Term::Var(var_path(quals, name, Span::new(0, 0)))
}

fn term_app(f: Term, args: Vec<Term>, span: Span) -> Term {
    if args.is_empty() {
        f
    } else {
        Term::App(Box::new(f), args, span)
    }
}

fn term_lam(params: Vec<Pat>, body: Term, span: Span) -> Term {
    Term::Lam(params, Box::new(body), span)
}

fn term_if(cond: Term, then: Term, els: Term, span: Span) -> Term {
    Term::If {
        cond: Box::new(cond),
        then: Box::new(then),
        els: Box::new(els),
        cond_attrs: Vec::new(),
        then_attrs: Vec::new(),
        else_attrs: Vec::new(),
        span,
    }
}

fn term_str(s: impl Into<String>, span: Span) -> Term {
    Term::Str(s.into(), span)
}

fn term_bool(b: bool, span: Span) -> Term {
    term_con(&[if b { "True" } else { "False" }], span)
}

fn term_nat(n: usize, span: Span) -> Term {
    Term::Int(n.to_string(), span)
}

fn term_list(items: Vec<Term>, span: Span) -> Term {
    items.into_iter().rev().fold(
        term_con(&["Nil"], span),
        |acc, item| term_app(term_con(&["Cons"], span), vec![item, acc], span),
    )
}

fn pat_con(parts: &[&str], args: Vec<Pat>, span: Span) -> Pat {
    Pat::Con(con_path(parts, span), args, span)
}

fn pat_var(name: &str, span: Span) -> Pat {
    Pat::Var(Name::new(name, span), span)
}

fn sanitize_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '_' => out.push(ch),
            '-' => out.push_str("_d_"),
            '\'' => out.push_str("_p_"),
            '!' => out.push_str("_b_"),
            '?' => out.push_str("_q_"),
            _ => out.push('_'),
        }
    }
    out
}

fn mk_import(module_parts: &[&str], alias: &str, span: Span) -> Decl {
    Decl::Import(Import {
        path: con_path(module_parts, span),
        alias: Some(Name::new(alias, span)),
        stage: false,
        args: Vec::new(),
        members: Vec::new(),
        hidden: Vec::new(),
        when: Vec::new(),
        span,
    })
}


// ---------------------------------------------------------------------------
// Derive attribute parsing & datatype shape extraction
// ---------------------------------------------------------------------------

fn parse_derive_attr_classes(attr: &Attribute) -> Result<Vec<ConPath>> {
    let Some(raw) = &attr.args else {
        return Err(Error::at(
            attr.span,
            "`#[derive(...)]` expects a parenthesized list of class names",
        ));
    };
    let mut out = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let segs: Vec<Name> = trimmed
            .split('.')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| Name::new(s, attr.span))
            .collect();
        if segs.is_empty() {
            return Err(Error::at(
                attr.span,
                format!("invalid class name `{trimmed}` in `#[derive(...)]`"),
            ));
        }
        out.push(ConPath { segments: segs });
    }
    if out.is_empty() {
        return Err(Error::at(
            attr.span,
            "`#[derive(...)]` requires at least one class name",
        ));
    }
    Ok(out)
}

fn has_repr_transparent(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.name() == "repr"
            && a.args
                .as_deref()
                .map(|s| s.split(',').any(|p| p.trim() == "transparent"))
                .unwrap_or(false)
    })
}

fn collect_free_type_vars(ty: &Type, bound: &HashSet<String>, out: &mut HashSet<String>) {
    match ty {
        Type::Var(n, _) => {
            if !bound.contains(&n.text) {
                out.insert(n.text.clone());
            }
        }
        Type::App(a, b, _) => {
            collect_free_type_vars(a, bound, out);
            collect_free_type_vars(b, bound, out);
        }
        Type::AppRow(a, _, _) => collect_free_type_vars(a, bound, out),
        Type::Fun { arg, res, .. } => {
            collect_free_type_vars(arg, bound, out);
            collect_free_type_vars(res, bound, out);
        }
        Type::DepFun(n, dom, _, _, cod, _) => {
            collect_free_type_vars(dom, bound, out);
            let mut inner = bound.clone();
            inner.insert(n.text.clone());
            collect_free_type_vars(cod, &inner, out);
        }
        Type::Sigma(n, dom, cod, _) => {
            collect_free_type_vars(dom, bound, out);
            let mut inner = bound.clone();
            inner.insert(n.text.clone());
            collect_free_type_vars(cod, &inner, out);
        }
        Type::Forall(binders, body, _) => {
            let mut inner = bound.clone();
            for b in binders {
                inner.insert(b.name.text.clone());
            }
            collect_free_type_vars(body, &inner, out);
        }
        Type::Using(obligs, body, _) => {
            for o in obligs {
                match o {
                    Oblig::Class(c) => {
                        for a in &c.args {
                            collect_free_type_vars(a, bound, out);
                        }
                    }
                    Oblig::Pred(t) => collect_free_type_vars(t, bound, out),
                    Oblig::Preserves { pred, .. } => collect_free_type_vars(pred, bound, out),
                }
            }
            collect_free_type_vars(body, bound, out);
        }
        Type::Tuple(ts, _) | Type::List(ts, _) | Type::Infix(ts, _, _) => {
            for t in ts {
                collect_free_type_vars(t, bound, out);
            }
        }
        Type::Via(t, _, _) | Type::Proj(t, _, _) => collect_free_type_vars(t, bound, out),
        Type::Lam(n, body, _) => {
            let mut inner = bound.clone();
            inner.insert(n.text.clone());
            collect_free_type_vars(body, &inner, out);
        }
        _ => {}
    }
}

fn is_option_type(ty: &Type) -> bool {
    match ty {
        Type::App(head, _, _) => match head.as_ref() {
            Type::Con(path, _) => path.segments.last().is_some_and(|s| s.text == "Option"),
            _ => false,
        },
        _ => false,
    }
}

pub(crate) fn format_type_text(ty: &Type) -> String {
    match ty {
        Type::Con(path, _) => path.parts().join("."),
        Type::Var(n, _) => n.text.clone(),
        Type::Unit(_) => "()".to_string(),
        Type::App(f, a, _) => {
            let a_str = format_type_text(a);
            let a_wrapped = matches!(a.as_ref(), Type::App(..) | Type::Fun { .. } | Type::Forall(..));
            if a_wrapped {
                format!("{} ({})", format_type_text(f), a_str)
            } else {
                format!("{} {}", format_type_text(f), a_str)
            }
        }
        Type::Fun { arg, res, .. } => {
            let arg_str = format_type_text(arg);
            let wrapped = matches!(arg.as_ref(), Type::Fun { .. });
            if wrapped {
                format!("({}) -> {}", arg_str, format_type_text(res))
            } else {
                format!("{} -> {}", arg_str, format_type_text(res))
            }
        }
        Type::Tuple(ts, _) => {
            let parts: Vec<String> = ts.iter().map(format_type_text).collect();
            format!("({})", parts.join(", "))
        }
        Type::List(ts, _) => {
            let parts: Vec<String> = ts.iter().map(format_type_text).collect();
            format!("[{}]", parts.join(", "))
        }
        _ => "_".to_string(),
    }
}

#[derive(Debug, Clone)]
struct FieldShape {
    name: Option<String>,
    ty: Type,
    ty_text: String,
    is_option: bool,
}

#[derive(Debug, Clone)]
struct CtorShape {
    name: String,
    is_record: bool,
    fields: Vec<FieldShape>,
    span: Span,
}

#[derive(Debug, Clone)]
struct TypeShape {
    name: String,
    params: Vec<String>,
    is_record: bool,
    is_newtype: bool,
    ctors: Vec<CtorShape>,
    span: Span,
}

impl TypeShape {
    fn applied_type(&self, span: Span) -> Type {
        let head = ty_con(&[&self.name], span);
        let args: Vec<Type> = self.params.iter().map(|p| ty_var(p, span)).collect();
        ty_app(head, args, span)
    }

    fn param_names(&self, span: Span) -> Vec<Name> {
        self.params
            .iter()
            .map(|p| Name::new(p.as_str(), span))
            .collect()
    }

    fn used_type_params(&self) -> Vec<String> {
        let mut used = HashSet::new();
        let empty = HashSet::new();
        for c in &self.ctors {
            for f in &c.fields {
                collect_free_type_vars(&f.ty, &empty, &mut used);
            }
        }
        self.params
            .iter()
            .filter(|p| used.contains(p.as_str()))
            .cloned()
            .collect()
    }

    fn all_nullary(&self) -> bool {
        !self.ctors.is_empty() && self.ctors.iter().all(|c| c.fields.is_empty())
    }
}

fn peel_ctor_fields(
    ctor: &CtorDecl,
    type_name: &str,
    params: &[String],
) -> Result<Vec<FieldShape>> {
    let mut fields = Vec::new();
    let mut cur = &ctor.ty;
    loop {
        match cur {
            Type::Fun {
                arg, mult, res, span, ..
            } => {
                if let Some(m) = mult {
                    if m.text == "0" {
                        return Err(Error::at(
                            *span,
                            format!(
                                "cannot derive for constructor `{}` with erased (`0`) field",
                                ctor.name.text
                            ),
                        ));
                    }
                }
                fields.push(FieldShape {
                    name: None,
                    ty: (**arg).clone(),
                    ty_text: format_type_text(arg),
                    is_option: is_option_type(arg),
                });
                cur = res;
            }
            Type::DepFun(_, dom, mult, _, cod, span) => {
                if let Some(m) = mult {
                    if m.text == "0" {
                        return Err(Error::at(
                            *span,
                            format!(
                                "cannot derive for constructor `{}` with erased (`0`) field",
                                ctor.name.text
                            ),
                        ));
                    }
                }
                fields.push(FieldShape {
                    name: None,
                    ty: (**dom).clone(),
                    ty_text: format_type_text(dom),
                    is_option: is_option_type(dom),
                });
                cur = cod;
            }
            Type::Forall(_, _, span) => {
                return Err(Error::at(
                    *span,
                    format!(
                        "cannot derive for constructor `{}` with existential or higher-rank quantifier",
                        ctor.name.text
                    ),
                ));
            }
            _ => break,
        }
    }

    let mut head = cur;
    let mut actual_args = Vec::new();
    while let Type::App(f, a, _) = head {
        actual_args.push(a.as_ref());
        head = f;
    }
    actual_args.reverse();

    let head_ok = matches!(head, Type::Con(p, _) if p.segments.last().is_some_and(|s| s.text == type_name));
    if !head_ok || actual_args.len() != params.len() {
        return Err(Error::at(
            ctor.span,
            format!(
                "cannot derive for GADT constructor `{}` whose return type differs from `{}`",
                ctor.name.text, type_name
            ),
        ));
    }
    for (actual, expected) in actual_args.iter().zip(params.iter()) {
        if !matches!(actual, Type::Var(n, _) if n.text == *expected) {
            return Err(Error::at(
                ctor.span,
                format!(
                    "cannot derive for GADT constructor `{}` with refined type index",
                    ctor.name.text
                ),
            ));
        }
    }

    Ok(fields)
}

fn shape_from_data(d: &DataDecl, is_newtype: bool) -> Result<TypeShape> {
    let params: Vec<String> = d.params.iter().map(|p| p.name.text.clone()).collect();
    let mut ctors = Vec::with_capacity(d.ctors.len());
    for c in &d.ctors {
        let fields = peel_ctor_fields(c, &d.name.text, &params)?;
        ctors.push(CtorShape {
            name: c.name.text.clone(),
            is_record: false,
            fields,
            span: c.span,
        });
    }
    Ok(TypeShape {
        name: d.name.text.clone(),
        params,
        is_record: false,
        is_newtype: is_newtype && ctors.len() == 1 && ctors[0].fields.len() == 1,
        ctors,
        span: d.span,
    })
}

fn shape_from_record(r: &RecordDecl, is_newtype: bool) -> Result<TypeShape> {
    let params: Vec<String> = r.params.iter().map(|p| p.name.text.clone()).collect();
    let mut fields = Vec::with_capacity(r.fields.len());
    for f in &r.fields {
        if f.erased {
            return Err(Error::at(
                f.span,
                format!(
                    "cannot derive for record `{}` with erased field `{}`",
                    r.name.text, f.name.text
                ),
            ));
        }
        fields.push(FieldShape {
            name: Some(f.name.text.clone()),
            ty: f.ty.clone(),
            ty_text: format_type_text(&f.ty),
            is_option: is_option_type(&f.ty),
        });
    }
    let ctor = CtorShape {
        name: r.name.text.clone(),
        is_record: true,
        fields,
        span: r.span,
    };
    Ok(TypeShape {
        name: r.name.text.clone(),
        params,
        is_record: true,
        is_newtype: is_newtype && ctor.fields.len() == 1,
        ctors: vec![ctor],
        span: r.span,
    })
}

fn mk_param_constraints(shape: &TypeShape, class_path: &[&str], span: Span) -> Vec<Oblig> {
    shape
        .used_type_params()
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            Oblig::Class(Constraint {
                name: Name::new(format!("__d{i}"), span),
                class: con_path(class_path, span),
                args: vec![ty_var(&p, span)],
                span,
            })
        })
        .collect()
}

fn mk_alt(pat: Pat, body: Term, span: Span) -> Alt {
    Alt {
        attrs: Vec::new(),
        pat,
        guard: None,
        guard_attrs: Vec::new(),
        body,
        span,
    }
}

fn mk_equation(name: &str, pats: Vec<Pat>, body: Term, span: Span) -> Equation {
    Equation {
        attrs: Vec::new(),
        name: Name::new(name, span),
        pats,
        guard: None,
        body,
        locals: Vec::new(),
        span,
    }
}

fn mk_inst(
    name: String,
    params: Vec<Name>,
    ctx: Vec<Oblig>,
    class: ConPath,
    arg: Type,
    methods: Vec<Equation>,
    span: Span,
) -> Decl {
    Decl::Instance(InstDecl {
        implicit: true,
        name: Name::new(name, span),
        params,
        ctx,
        target: ty_app(Type::Con(class, span), vec![arg], span),
        methods,
        method_sigs: Vec::new(),
        repr_builders: Vec::new(),
        repr_justifies: Vec::new(),
        repr_specializes: Vec::new(),
        span,
    })
}

// ---------------------------------------------------------------------------
// Direct O(N) `Generic` deriving (flat `DatatypeInfo` — 0 tag types, 0 `Rep`)
// ---------------------------------------------------------------------------

fn derive_generic(module_name: &str, shape: &TypeShape) -> Decl {
    let sp = shape.span;
    let params_term = term_list(
        shape.params.iter().map(|p| term_str(p, sp)).collect(),
        sp,
    );
    let ctors_term = term_list(
        shape
            .ctors
            .iter()
            .enumerate()
            .map(|(cidx, c)| {
                let fields_term = term_list(
                    c.fields
                        .iter()
                        .enumerate()
                        .map(|(fidx, f)| {
                            let fname = match &f.name {
                                Some(n) => term_app(
                                    term_con(&["Some"], sp),
                                    vec![term_str(n, sp)],
                                    sp,
                                ),
                                None => term_con(&["None"], sp),
                            };
                            term_app(
                                term_con(&[GENERIC_ALIAS, "FieldInfo"], sp),
                                vec![fname, term_str(&f.ty_text, sp), term_nat(fidx, sp)],
                                sp,
                            )
                        })
                        .collect(),
                    sp,
                );
                term_app(
                    term_con(&[GENERIC_ALIAS, "CtorInfo"], sp),
                    vec![
                        term_str(&c.name, sp),
                        term_nat(cidx, sp),
                        term_bool(c.is_record, sp),
                        fields_term,
                    ],
                    sp,
                )
            })
            .collect(),
        sp,
    );
    let info_term = term_app(
        term_con(&[GENERIC_ALIAS, "DatatypeInfo"], sp),
        vec![
            term_str(&shape.name, sp),
            term_str(module_name, sp),
            term_bool(shape.is_record, sp),
            term_bool(shape.is_newtype, sp),
            params_term,
            ctors_term,
        ],
        sp,
    );

    mk_inst(
        format!("Generic_{}", sanitize_ident(&shape.name)),
        shape.param_names(sp),
        Vec::new(),
        con_path(&[GENERIC_ALIAS, "Generic"], sp),
        shape.applied_type(sp),
        vec![mk_equation("datatype-info", vec![Pat::Wild(sp)], info_term, sp)],
        sp,
    )
}

// ---------------------------------------------------------------------------
// Direct O(N) `Eq` deriving
// ---------------------------------------------------------------------------

fn derive_eq(shape: &TypeShape) -> Decl {
    let sp = shape.span;
    let body = if shape.ctors.is_empty() {
        term_bool(true, sp)
    } else {
        let mut alts = Vec::with_capacity(shape.ctors.len() + 1);
        for c in &shape.ctors {
            let mut lpats = Vec::with_capacity(c.fields.len());
            let mut rpats = Vec::with_capacity(c.fields.len());
            let mut checks = Vec::with_capacity(c.fields.len());
            for i in 0..c.fields.len() {
                let ln = format!("__a{i}");
                let rn = format!("__b{i}");
                lpats.push(pat_var(&ln, sp));
                rpats.push(pat_var(&rn, sp));
                checks.push(term_app(
                    term_var(&[], "=="),
                    vec![term_var(&[], &ln), term_var(&[], &rn)],
                    sp,
                ));
            }
            let rhs = checks.into_iter().rev().fold(term_bool(true, sp), |acc, eq| {
                term_if(eq, acc, term_bool(false, sp), sp)
            });
            alts.push(mk_alt(
                Pat::Tuple(
                    vec![pat_con(&[&c.name], lpats, sp), pat_con(&[&c.name], rpats, sp)],
                    sp,
                ),
                rhs,
                sp,
            ));
        }
        if shape.ctors.len() > 1 {
            alts.push(mk_alt(Pat::Wild(sp), term_bool(false, sp), sp));
        }
        Term::Case(
            Box::new(Term::Tuple(
                vec![term_var(&[], "__x"), term_var(&[], "__y")],
                sp,
            )),
            alts,
            sp,
        )
    };

    let neq_body = term_if(
        term_app(
            term_var(&[], "=="),
            vec![term_var(&[], "__x"), term_var(&[], "__y")],
            sp,
        ),
        term_bool(false, sp),
        term_bool(true, sp),
        sp,
    );

    mk_inst(
        format!("Eq_{}", sanitize_ident(&shape.name)),
        shape.param_names(sp),
        mk_param_constraints(shape, &["Eq"], sp),
        con_path(&["Eq"], sp),
        shape.applied_type(sp),
        vec![
            mk_equation("==", vec![pat_var("__x", sp), pat_var("__y", sp)], body, sp),
            mk_equation("/=", vec![pat_var("__x", sp), pat_var("__y", sp)], neq_body, sp),
        ],
        sp,
    )
}

// ---------------------------------------------------------------------------
// Direct O(N) `Show` deriving
// ---------------------------------------------------------------------------

fn derive_show(shape: &TypeShape) -> Decl {
    let sp = shape.span;
    let alts: Vec<Alt> = shape
        .ctors
        .iter()
        .map(|c| {
            let mut pats = Vec::with_capacity(c.fields.len());
            for i in 0..c.fields.len() {
                pats.push(pat_var(&format!("__g{i}"), sp));
            }
            let rhs = if c.fields.is_empty() {
                if c.is_record {
                    term_str(format!("{} {{}}", c.name), sp)
                } else {
                    term_str(&c.name, sp)
                }
            } else if c.is_record {
                let mut parts = Vec::with_capacity(c.fields.len() * 2 + 2);
                parts.push(term_str(format!("{} {{ ", c.name), sp));
                for (i, f) in c.fields.iter().enumerate() {
                    let fname = f.name.as_deref().unwrap_or("_");
                    if i > 0 {
                        parts.push(term_str(format!(", {fname} = "), sp));
                    } else {
                        parts.push(term_str(format!("{fname} = "), sp));
                    }
                    parts.push(term_app(
                        term_var(&[SHOW_ALIAS], "show"),
                        vec![term_var(&[], &format!("__g{i}"))],
                        sp,
                    ));
                }
                parts.push(term_str(" }", sp));
                term_app(
                    term_var(&[STRING_ALIAS], "string-concat-all"),
                    vec![term_list(parts, sp)],
                    sp,
                )
            } else {
                let mut parts = Vec::with_capacity(c.fields.len() * 2 + 2);
                parts.push(term_str(format!("({}", c.name), sp));
                for i in 0..c.fields.len() {
                    parts.push(term_str(" ", sp));
                    parts.push(term_app(
                        term_var(&[SHOW_ALIAS], "show"),
                        vec![term_var(&[], &format!("__g{i}"))],
                        sp,
                    ));
                }
                parts.push(term_str(")", sp));
                term_app(
                    term_var(&[STRING_ALIAS], "string-concat-all"),
                    vec![term_list(parts, sp)],
                    sp,
                )
            };
            mk_alt(pat_con(&[&c.name], pats, sp), rhs, sp)
        })
        .collect();

    mk_inst(
        format!("Show_{}", sanitize_ident(&shape.name)),
        shape.param_names(sp),
        mk_param_constraints(shape, &[SHOW_ALIAS, "Show"], sp),
        con_path(&[SHOW_ALIAS, "Show"], sp),
        shape.applied_type(sp),
        vec![mk_equation(
            "show",
            vec![pat_var("__x", sp)],
            Term::Case(Box::new(term_var(&[], "__x")), alts, sp),
            sp,
        )],
        sp,
    )
}

// ---------------------------------------------------------------------------
// `DeriveAnyClass` fallback & top-level derive expansion
// ---------------------------------------------------------------------------

pub(crate) fn derive_anyclass_for_type(
    target: &Name,
    params: &[Name],
    class_path: &ConPath,
    span: Span,
) -> Decl {
    let class_leaf = class_path
        .segments
        .last()
        .map(|n| n.text.as_str())
        .unwrap_or("Class");
    let head = ty_con(&[&target.text], span);
    let applied = ty_app(
        head,
        params.iter().map(|p| ty_var(&p.text, span)).collect(),
        span,
    );
    mk_inst(
        format!(
            "{}_{}",
            sanitize_ident(class_leaf),
            sanitize_ident(&target.text)
        ),
        params.to_vec(),
        Vec::new(),
        class_path.clone(),
        applied,
        Vec::new(),
        span,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeriveKind {
    Generic,
    Eq,
    Show,
    LibraryOrAnyClass,
}

fn classify_derive_class(path: &ConPath) -> DeriveKind {
    match path.segments.last().map(|s| s.text.as_str()) {
        Some("Generic") => DeriveKind::Generic,
        Some("Eq") => DeriveKind::Eq,
        Some("Show") => DeriveKind::Show,
        _ => DeriveKind::LibraryOrAnyClass,
    }
}

/// Expand built-in `deriving (...)` / `#[derive(...)]` clauses (`Generic`, `Eq`,
/// `Show`) directly at parse time. Non-built-in derived classes (such as
/// `ToJSON`, `FromJSON`, or any user/library class) emit `Decl::PendingDerive`
/// so staging can dispatch to a library-registered `#[deriver(Class)]` stage
/// function (falling back to `DeriveAnyClass` if none is in scope).
///
/// All non-`derive` attributes (including `#[repr(...)]` and library-owned
/// attributes such as `#[json(...)]`) remain untouched on `Decl::Attributed`.
pub fn expand_deriving(module_name: &str, decls: Vec<Decl>) -> Result<Vec<Decl>> {
    let mut need_generic_import = false;
    let mut need_show_import = false;
    let mut need_string_import = false;
    let mut out = Vec::with_capacity(decls.len());
    let mut first_span: Option<Span> = None;

    for decl in decls {
        let (attrs_opt, inner) = match decl {
            Decl::Attributed { attrs, inner } => (Some(attrs), *inner),
            other => (None, other),
        };

        let mut derive_list: Vec<ConPath> = Vec::new();
        let mut kept_attrs: Vec<Attribute> = Vec::new();
        let mut is_newtype = false;

        if let Some(attrs) = attrs_opt {
            is_newtype = has_repr_transparent(&attrs);
            for attr in attrs {
                if attr.name() == "derive" {
                    derive_list.extend(parse_derive_attr_classes(&attr)?);
                } else {
                    kept_attrs.push(attr);
                }
            }
        }

        let has_builtin = derive_list
            .iter()
            .any(|p| classify_derive_class(p) != DeriveKind::LibraryOrAnyClass);

        let (rebuilt_inner, shape_opt, target_info_opt) = match inner {
            Decl::Data(mut d) => {
                derive_list.extend(std::mem::take(&mut d.deriving));
                let has_any_builtin = derive_list
                    .iter()
                    .any(|p| classify_derive_class(p) != DeriveKind::LibraryOrAnyClass);
                let shape = if has_any_builtin {
                    Some(shape_from_data(&d, is_newtype)?)
                } else {
                    None
                };
                let target_info = if !derive_list.is_empty() {
                    let params: Vec<Name> = d.params.iter().map(|p| p.name.clone()).collect();
                    Some((d.name.clone(), params, d.span))
                } else {
                    None
                };
                (Decl::Data(d), shape, target_info)
            }
            Decl::Record(mut r) => {
                derive_list.extend(std::mem::take(&mut r.deriving));
                let has_any_builtin = derive_list
                    .iter()
                    .any(|p| classify_derive_class(p) != DeriveKind::LibraryOrAnyClass);
                let shape = if has_any_builtin {
                    Some(shape_from_record(&r, is_newtype)?)
                } else {
                    None
                };
                let target_info = if !derive_list.is_empty() {
                    let params: Vec<Name> = r.params.iter().map(|p| p.name.clone()).collect();
                    Some((r.name.clone(), params, r.span))
                } else {
                    None
                };
                (Decl::Record(r), shape, target_info)
            }
            other => {
                let _ = has_builtin;
                if !derive_list.is_empty() {
                    return Err(Error::at(
                        derive_list[0].span(),
                        "`#[derive(...)]` is only supported on `data` and `record` declarations",
                    ));
                }
                (other, None, None)
            }
        };

        let final_decl = if !kept_attrs.is_empty() {
            Decl::Attributed {
                attrs: kept_attrs,
                inner: Box::new(rebuilt_inner),
            }
        } else {
            rebuilt_inner
        };
        out.push(final_decl);

        let Some((target_name, target_params, target_span)) = target_info_opt else {
            continue;
        };
        if first_span.is_none() {
            first_span = Some(target_span);
        }

        for path in derive_list {
            match classify_derive_class(&path) {
                DeriveKind::Generic => {
                    let shape = shape_opt.as_ref().expect("builtin shape computed");
                    if module_name != "Data.Generic" {
                        need_generic_import = true;
                    }
                    out.push(derive_generic(module_name, shape));
                }
                DeriveKind::Eq => {
                    let shape = shape_opt.as_ref().expect("builtin shape computed");
                    out.push(derive_eq(shape));
                }
                DeriveKind::Show => {
                    let shape = shape_opt.as_ref().expect("builtin shape computed");
                    need_show_import = true;
                    need_string_import = true;
                    out.push(derive_show(shape));
                }
                DeriveKind::LibraryOrAnyClass => {
                    out.push(Decl::PendingDerive {
                        class: path,
                        target: target_name.clone(),
                        params: target_params.clone(),
                        span: target_span,
                    });
                }
            }
        }
    }

    if let Some(sp) = first_span {
        let mut injected = Vec::new();
        if need_generic_import {
            injected.push(mk_import(&["Data", "Generic"], GENERIC_ALIAS, sp));
        }
        if need_show_import {
            injected.push(mk_import(&["Text", "Show"], SHOW_ALIAS, sp));
        }
        if need_string_import {
            injected.push(mk_import(&["Data", "String"], STRING_ALIAS, sp));
        }
        if !injected.is_empty() {
            injected.extend(out);
            return Ok(injected);
        }
    }

    Ok(out)
}
