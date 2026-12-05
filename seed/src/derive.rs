//! AST desugaring for `deriving (...)` and `#[derive(...)]` on `data` and
//! `record` declarations.
//!
//! Expanding deriving clauses directly into ordinary Cinch declarations
//! (`data` metadata tags, `type instance Rep ...`, and `implicit instance ...`)
//! keeps Core IR, `.cinchif` interfaces, ownership, and codegen completely
//! uniform between hand-written and derived instances.

use std::collections::HashSet;

use crate::ast::{
    Alt, Attribute, ConPath, Constraint, CtorDecl, DataDecl, Decl, Equation, ExportDecl,
    ExportItem, Import, InstDecl, Name, Oblig, Pat, RecordDecl, Term, Type, TypeBinder,
    TypeInstanceDecl, VarPath,
};
use crate::lexer::Span;
use crate::{Error, Result};

const GENERIC_ALIAS: &str = "__CinchGeneric";
const JSON_TYPES_ALIAS: &str = "__CinchJsonTypes";
const JSON_GENERIC_ALIAS: &str = "__CinchJsonGeneric";
const SHOW_ALIAS: &str = "__CinchShow";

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

fn term_var(quals: &[&str], name: &str, span: Span) -> Term {
    Term::Var(var_path(quals, name, span))
}

fn term_app(f: Term, args: Vec<Term>, span: Span) -> Term {
    if args.is_empty() {
        f
    } else {
        Term::App(Box::new(f), args, span)
    }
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

fn build_prod_type(items: &[Type], span: Span) -> Type {
    match items {
        [] => ty_con(&[GENERIC_ALIAS, "U1"], span),
        [one] => one.clone(),
        many => {
            let mid = many.len() / 2;
            ty_app(
                ty_con(&[GENERIC_ALIAS, "Prod"], span),
                vec![
                    build_prod_type(&many[..mid], span),
                    build_prod_type(&many[mid..], span),
                ],
                span,
            )
        }
    }
}

fn build_prod_term(items: &[Term], span: Span) -> Term {
    match items {
        [] => term_con(&[GENERIC_ALIAS, "U1"], span),
        [one] => one.clone(),
        many => {
            let mid = many.len() / 2;
            term_app(
                term_con(&[GENERIC_ALIAS, "Prod"], span),
                vec![
                    build_prod_term(&many[..mid], span),
                    build_prod_term(&many[mid..], span),
                ],
                span,
            )
        }
    }
}

fn build_prod_pat(items: &[Pat], span: Span) -> Pat {
    match items {
        [] => pat_con(&[GENERIC_ALIAS, "U1"], Vec::new(), span),
        [one] => one.clone(),
        many => {
            let mid = many.len() / 2;
            pat_con(
                &[GENERIC_ALIAS, "Prod"],
                vec![
                    build_prod_pat(&many[..mid], span),
                    build_prod_pat(&many[mid..], span),
                ],
                span,
            )
        }
    }
}

fn build_sum_type(items: &[Type], span: Span) -> Type {
    match items {
        [] => ty_con(&[GENERIC_ALIAS, "V1"], span),
        [one] => one.clone(),
        many => {
            let mid = many.len() / 2;
            ty_app(
                ty_con(&[GENERIC_ALIAS, "Sum"], span),
                vec![
                    build_sum_type(&many[..mid], span),
                    build_sum_type(&many[mid..], span),
                ],
                span,
            )
        }
    }
}

fn wrap_sum_term(idx: usize, total: usize, inner: Term, span: Span) -> Term {
    if total <= 1 {
        return inner;
    }
    let mid = total / 2;
    if idx < mid {
        term_app(
            term_con(&[GENERIC_ALIAS, "L1"], span),
            vec![wrap_sum_term(idx, mid, inner, span)],
            span,
        )
    } else {
        term_app(
            term_con(&[GENERIC_ALIAS, "R1"], span),
            vec![wrap_sum_term(idx - mid, total - mid, inner, span)],
            span,
        )
    }
}

fn wrap_sum_pat(idx: usize, total: usize, inner: Pat, span: Span) -> Pat {
    if total <= 1 {
        return inner;
    }
    let mid = total / 2;
    if idx < mid {
        pat_con(
            &[GENERIC_ALIAS, "L1"],
            vec![wrap_sum_pat(idx, mid, inner, span)],
            span,
        )
    } else {
        pat_con(
            &[GENERIC_ALIAS, "R1"],
            vec![wrap_sum_pat(idx - mid, total - mid, inner, span)],
            span,
        )
    }
}

fn mk_unit_tag_data(tag_name: &str, span: Span) -> Decl {
    Decl::Data(DataDecl {
        name: Name::new(tag_name, span),
        params: Vec::new(),
        ctors: vec![CtorDecl {
            attrs: Vec::new(),
            name: Name::new(tag_name, span),
            ty: ty_con(&[tag_name], span),
            span,
        }],
        deriving: Vec::new(),
        span,
    })
}

fn mk_eq(name: &str, pats: Vec<Pat>, body: Term, span: Span) -> Equation {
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

fn mk_simple_inst(
    inst_name: &str,
    params: Vec<Name>,
    ctx: Vec<Oblig>,
    target: Type,
    methods: Vec<Equation>,
    span: Span,
) -> Decl {
    Decl::Instance(InstDecl {
        implicit: true,
        name: Name::new(inst_name, span),
        params,
        ctx,
        target,
        methods,
        method_sigs: Vec::new(),
        repr_builders: Vec::new(),
        repr_justifies: Vec::new(),
        repr_specializes: Vec::new(),
        span,
    })
}

/// Canonical shape of a derivable datatype (`data` or `record`).
struct DerivableShape {
    name: String,
    params: Vec<Name>,
    is_record: bool,
    is_newtype: bool,
    ctors: Vec<DerivableCtor>,
    span: Span,
}

struct DerivableCtor {
    name: String,
    /// `(Some(field_name), ty)` for record fields, `(None, ty)` for positional args.
    fields: Vec<(Option<String>, Type)>,
}

fn validate_type_params(type_name: &str, params: &[TypeBinder]) -> Result<Vec<Name>> {
    let mut out = Vec::with_capacity(params.len());
    for p in params {
        if let Some(ann) = &p.ann {
            match ann {
                Type::Con(cp, _) if cp.parts().as_slice() == ["Type"] => {}
                _ => {
                    return Err(Error::at(
                        p.name.span,
                        format!(
                            "`deriving` on `{type_name}` only supports `Type`-kinded parameters (parameter `{}` has a non-`Type` kind)",
                            p.name.text
                        ),
                    ));
                }
            }
        }
        out.push(p.name.clone());
    }
    Ok(out)
}

fn decompose_ctor_type(
    type_name: &str,
    params: &[Name],
    ctor: &CtorDecl,
) -> Result<Vec<(Option<String>, Type)>> {
    let mut fields = Vec::new();
    let mut cur = &ctor.ty;
    loop {
        match cur {
            Type::Fun { arg, res, .. } => {
                fields.push((None, (**arg).clone()));
                cur = res;
            }
            Type::Forall(_, _, sp) => {
                return Err(Error::at(
                    *sp,
                    format!(
                        "`deriving (Generic)` does not support existential/quantified constructor `{}` on `{type_name}`",
                        ctor.name.text
                    ),
                ));
            }
            Type::Using(_, _, sp) => {
                return Err(Error::at(
                    *sp,
                    format!(
                        "`deriving (Generic)` does not support constrained constructor `{}` on `{type_name}`",
                        ctor.name.text
                    ),
                ));
            }
            Type::DepFun(_, _, _, _, _, sp) => {
                return Err(Error::at(
                    *sp,
                    format!(
                        "`deriving (Generic)` does not support dependent constructor `{}` on `{type_name}`",
                        ctor.name.text
                    ),
                ));
            }
            result => {
                // Verify the constructor's return type is `TypeName p1 ... pn` (non-GADT).
                let mut spine = Vec::new();
                let mut head = result;
                while let Type::App(f, a, _) = head {
                    spine.push(a.as_ref());
                    head = f;
                }
                spine.reverse();
                let ok_head = matches!(head, Type::Con(cp, _) if cp.segments.last().map(|s| s.text.as_str()) == Some(type_name));
                let ok_args = spine.len() == params.len()
                    && spine.iter().zip(params.iter()).all(|(arg, param)| {
                        matches!(arg, Type::Var(v, _) if v.text == param.text)
                    });
                if !ok_head || !ok_args {
                    return Err(Error::at(
                        ctor.span,
                        format!(
                            "`deriving (Generic)` requires ordinary ADT constructors returning `{type_name}` applied to its parameters (GADT constructor `{}` is unsupported)",
                            ctor.name.text
                        ),
                    ));
                }
                break;
            }
        }
    }
    Ok(fields)
}

fn shape_from_data(d: &DataDecl, is_newtype: bool) -> Result<DerivableShape> {
    let params = validate_type_params(&d.name.text, &d.params)?;
    let mut ctors = Vec::with_capacity(d.ctors.len());
    for c in &d.ctors {
        let fields = decompose_ctor_type(&d.name.text, &params, c)?;
        ctors.push(DerivableCtor {
            name: c.name.text.clone(),
            fields,
        });
    }
    Ok(DerivableShape {
        name: d.name.text.clone(),
        params,
        is_record: false,
        is_newtype,
        ctors,
        span: d.span,
    })
}

fn shape_from_record(r: &RecordDecl, is_newtype: bool) -> Result<DerivableShape> {
    let params = validate_type_params(&r.name.text, &r.params)?;
    let mut fields = Vec::with_capacity(r.fields.len());
    for f in &r.fields {
        if f.erased {
            return Err(Error::at(
                f.span,
                format!(
                    "`deriving (Generic)` does not support `erased` record field `{}` on `{}`",
                    f.name.text, r.name.text
                ),
            ));
        }
        fields.push((Some(f.name.text.clone()), f.ty.clone()));
    }
    Ok(DerivableShape {
        name: r.name.text.clone(),
        params,
        is_record: true,
        is_newtype,
        ctors: vec![DerivableCtor {
            name: r.name.text.clone(),
            fields,
        }],
        span: r.span,
    })
}

fn applied_target_type(shape: &DerivableShape) -> Type {
    let sp = shape.span;
    let base = ty_con(&[&shape.name], sp);
    let args = shape.params.iter().map(|p| ty_var(&p.text, sp)).collect();
    ty_app(base, args, sp)
}

fn used_type_params(shape: &DerivableShape) -> Vec<Name> {
    let empty = HashSet::new();
    let mut free = HashSet::new();
    for c in &shape.ctors {
        for (_, ty) in &c.fields {
            collect_free_type_vars(ty, &empty, &mut free);
        }
    }
    shape
        .params
        .iter()
        .filter(|p| free.contains(&p.text))
        .cloned()
        .collect()
}

fn derive_generic(
    module_name: &str,
    shape: &DerivableShape,
    extra_exports: &mut Vec<String>,
) -> Vec<Decl> {
    let sp = shape.span;
    let mut decls = Vec::new();

    // 1. Datatype metadata tag + Datatype instance.
    let d_tag = format!("{}__D", shape.name);
    extra_exports.push(d_tag.clone());
    decls.push(mk_unit_tag_data(&d_tag, sp));
    decls.push(mk_simple_inst(
        &format!("Datatype_{d_tag}"),
        Vec::new(),
        Vec::new(),
        ty_app(
            ty_con(&[GENERIC_ALIAS, "Datatype"], sp),
            vec![ty_con(&[&d_tag], sp)],
            sp,
        ),
        vec![
            mk_eq(
                "datatype-name",
                vec![Pat::Wild(sp)],
                Term::Str(shape.name.clone(), sp),
                sp,
            ),
            mk_eq(
                "module-name",
                vec![Pat::Wild(sp)],
                Term::Str(module_name.to_string(), sp),
                sp,
            ),
            mk_eq(
                "is-newtype",
                vec![Pat::Wild(sp)],
                term_con(&[if shape.is_newtype { "True" } else { "False" }], sp),
                sp,
            ),
        ],
        sp,
    ));

    // 2. Constructor + Selector metadata tags and instances, plus Rep body.
    let mut ctor_rep_tys = Vec::with_capacity(shape.ctors.len());
    for ctor in &shape.ctors {
        let c_san = sanitize_ident(&ctor.name);
        let c_tag = format!("{}__C_{c_san}", shape.name);
        extra_exports.push(c_tag.clone());
        decls.push(mk_unit_tag_data(&c_tag, sp));
        decls.push(mk_simple_inst(
            &format!("Constructor_{c_tag}"),
            Vec::new(),
            Vec::new(),
            ty_app(
                ty_con(&[GENERIC_ALIAS, "Constructor"], sp),
                vec![ty_con(&[&c_tag], sp)],
                sp,
            ),
            vec![
                mk_eq(
                    "con-name",
                    vec![Pat::Wild(sp)],
                    Term::Str(ctor.name.clone(), sp),
                    sp,
                ),
                mk_eq(
                    "con-is-record",
                    vec![Pat::Wild(sp)],
                    term_con(&[if shape.is_record { "True" } else { "False" }], sp),
                    sp,
                ),
            ],
            sp,
        ));

        let mut field_rep_tys = Vec::with_capacity(ctor.fields.len());
        for (fname_opt, fty) in &ctor.fields {
            let s_ty = match fname_opt {
                Some(fname) => {
                    let f_san = sanitize_ident(fname);
                    let s_tag = format!("{}__S_{c_san}_{f_san}", shape.name);
                    extra_exports.push(s_tag.clone());
                    decls.push(mk_unit_tag_data(&s_tag, sp));
                    decls.push(mk_simple_inst(
                        &format!("Selector_{s_tag}"),
                        Vec::new(),
                        Vec::new(),
                        ty_app(
                            ty_con(&[GENERIC_ALIAS, "Selector"], sp),
                            vec![ty_con(&[&s_tag], sp)],
                            sp,
                        ),
                        vec![mk_eq(
                            "sel-name",
                            vec![Pat::Wild(sp)],
                            term_app(
                                term_con(&["Some"], sp),
                                vec![Term::Str(fname.clone(), sp)],
                                sp,
                            ),
                            sp,
                        )],
                        sp,
                    ));
                    ty_con(&[&s_tag], sp)
                }
                None => ty_con(&[GENERIC_ALIAS, "NoSelector"], sp),
            };
            let k1_ty = ty_app(ty_con(&[GENERIC_ALIAS, "K1"], sp), vec![fty.clone()], sp);
            let s1_ty = ty_app(
                ty_con(&[GENERIC_ALIAS, "M1"], sp),
                vec![ty_con(&[GENERIC_ALIAS, "S"], sp), s_ty, k1_ty],
                sp,
            );
            field_rep_tys.push(s1_ty);
        }

        let fields_prod = build_prod_type(&field_rep_tys, sp);
        let c1_ty = ty_app(
            ty_con(&[GENERIC_ALIAS, "M1"], sp),
            vec![
                ty_con(&[GENERIC_ALIAS, "C"], sp),
                ty_con(&[&c_tag], sp),
                fields_prod,
            ],
            sp,
        );
        ctor_rep_tys.push(c1_ty);
    }

    let sum_ty = build_sum_type(&ctor_rep_tys, sp);
    let rep_rhs = ty_app(
        ty_con(&[GENERIC_ALIAS, "M1"], sp),
        vec![
            ty_con(&[GENERIC_ALIAS, "D"], sp),
            ty_con(&[&d_tag], sp),
            sum_ty,
        ],
        sp,
    );

    let target_ty = applied_target_type(shape);

    // 3. `type instance __CinchGeneric.Rep (T a1 ... an) = ...`
    decls.push(Decl::TypeInstance(TypeInstanceDecl {
        family: con_path(&[GENERIC_ALIAS, "Rep"], sp),
        lhs_args: vec![target_ty.clone()],
        rhs: rep_rhs,
        span: sp,
    }));

    // 4. `implicit instance Generic_T a1 ... an :: __CinchGeneric.Generic (T a1 ... an)`
    let from_body = if shape.ctors.is_empty() {
        Term::Case(Box::new(term_var(&[], "__x", sp)), Vec::new(), sp)
    } else {
        let total = shape.ctors.len();
        let mut alts = Vec::with_capacity(total);
        for (ci, ctor) in shape.ctors.iter().enumerate() {
            let mut field_terms = Vec::with_capacity(ctor.fields.len());
            let lhs_pat = if shape.is_record && !ctor.fields.is_empty() {
                let mut rec_pats = Vec::with_capacity(ctor.fields.len());
                for (fi, (fname_opt, _)) in ctor.fields.iter().enumerate() {
                    let v = format!("__g{fi}");
                    rec_pats.push((
                        Name::new(fname_opt.as_deref().unwrap_or(""), sp),
                        pat_var(&v, sp),
                    ));
                    field_terms.push(term_app(
                        term_con(&[GENERIC_ALIAS, "M1"], sp),
                        vec![term_app(
                            term_con(&[GENERIC_ALIAS, "K1"], sp),
                            vec![term_var(&[], &v, sp)],
                            sp,
                        )],
                        sp,
                    ));
                }
                Pat::Record(con_path(&[&ctor.name], sp), rec_pats, sp)
            } else {
                let mut ctor_pats = Vec::with_capacity(ctor.fields.len());
                for fi in 0..ctor.fields.len() {
                    let v = format!("__g{fi}");
                    ctor_pats.push(pat_var(&v, sp));
                    field_terms.push(term_app(
                        term_con(&[GENERIC_ALIAS, "M1"], sp),
                        vec![term_app(
                            term_con(&[GENERIC_ALIAS, "K1"], sp),
                            vec![term_var(&[], &v, sp)],
                            sp,
                        )],
                        sp,
                    ));
                }
                pat_con(&[&ctor.name], ctor_pats, sp)
            };

            let prod_term = build_prod_term(&field_terms, sp);
            let c1_term = term_app(term_con(&[GENERIC_ALIAS, "M1"], sp), vec![prod_term], sp);
            let sum_term = wrap_sum_term(ci, total, c1_term, sp);
            let d1_term = term_app(term_con(&[GENERIC_ALIAS, "M1"], sp), vec![sum_term], sp);

            alts.push(Alt {
                attrs: Vec::new(),
                pat: lhs_pat,
                guard: None,
                guard_attrs: Vec::new(),
                body: d1_term,
                span: sp,
            });
        }
        Term::Case(Box::new(term_var(&[], "__x", sp)), alts, sp)
    };

    let to_body = if shape.ctors.is_empty() {
        Term::Case(
            Box::new(term_var(&[], "__r", sp)),
            vec![Alt {
                attrs: Vec::new(),
                pat: pat_con(&[GENERIC_ALIAS, "M1"], vec![pat_var("__v", sp)], sp),
                guard: None,
                guard_attrs: Vec::new(),
                body: term_app(
                    term_var(&[GENERIC_ALIAS], "absurd-v1", sp),
                    vec![term_var(&[], "__v", sp)],
                    sp,
                ),
                span: sp,
            }],
            sp,
        )
    } else {
        let total = shape.ctors.len();
        let mut alts = Vec::with_capacity(total);
        for (ci, ctor) in shape.ctors.iter().enumerate() {
            let mut field_pats = Vec::with_capacity(ctor.fields.len());
            for fi in 0..ctor.fields.len() {
                let v = format!("__g{fi}");
                field_pats.push(pat_con(
                    &[GENERIC_ALIAS, "M1"],
                    vec![pat_con(&[GENERIC_ALIAS, "K1"], vec![pat_var(&v, sp)], sp)],
                    sp,
                ));
            }
            let prod_pat = build_prod_pat(&field_pats, sp);
            let c1_pat = pat_con(&[GENERIC_ALIAS, "M1"], vec![prod_pat], sp);
            let sum_pat = wrap_sum_pat(ci, total, c1_pat, sp);
            let d1_pat = pat_con(&[GENERIC_ALIAS, "M1"], vec![sum_pat], sp);

            let rhs_term = if shape.is_record && !ctor.fields.is_empty() {
                let rec_fields = ctor
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(fi, (fname_opt, _))| {
                        (
                            Name::new(fname_opt.as_deref().unwrap_or(""), sp),
                            term_var(&[], &format!("__g{fi}"), sp),
                        )
                    })
                    .collect();
                Term::Record(con_path(&[&ctor.name], sp), rec_fields, sp)
            } else {
                let args = (0..ctor.fields.len())
                    .map(|fi| term_var(&[], &format!("__g{fi}"), sp))
                    .collect();
                term_app(term_con(&[&ctor.name], sp), args, sp)
            };

            alts.push(Alt {
                attrs: Vec::new(),
                pat: d1_pat,
                guard: None,
                guard_attrs: Vec::new(),
                body: rhs_term,
                span: sp,
            });
        }
        Term::Case(Box::new(term_var(&[], "__r", sp)), alts, sp)
    };

    decls.push(mk_simple_inst(
        &format!("Generic_{}", shape.name),
        shape.params.clone(),
        Vec::new(),
        ty_app(
            ty_con(&[GENERIC_ALIAS, "Generic"], sp),
            vec![target_ty],
            sp,
        ),
        vec![
            mk_eq("generic-from", vec![pat_var("__x", sp)], from_body, sp),
            mk_eq("generic-to", vec![pat_var("__r", sp)], to_body, sp),
        ],
        sp,
    ));

    decls
}

fn param_constraints(shape: &DerivableShape, class_path: &ConPath) -> Vec<Oblig> {
    let sp = shape.span;
    used_type_params(shape)
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            Oblig::Class(Constraint {
                name: Name::new(format!("__d{i}"), sp),
                class: class_path.clone(),
                args: vec![ty_var(&p.text, sp)],
                span: sp,
            })
        })
        .collect()
}

fn derive_to_json(shape: &DerivableShape) -> Decl {
    let sp = shape.span;
    let cls_path = con_path(&[JSON_TYPES_ALIAS, "ToJSON"], sp);
    let target = ty_app(
        Type::Con(cls_path.clone(), sp),
        vec![applied_target_type(shape)],
        sp,
    );
    let to_json_body = term_app(
        term_var(&[JSON_GENERIC_ALIAS], "generic-to-json", sp),
        vec![
            term_var(&[JSON_GENERIC_ALIAS], "default-options", sp),
            term_var(&[], "__x", sp),
        ],
        sp,
    );
    let to_enc_body = term_app(
        term_var(&[JSON_GENERIC_ALIAS], "generic-to-encoding", sp),
        vec![
            term_var(&[JSON_GENERIC_ALIAS], "default-options", sp),
            term_var(&[], "__x", sp),
        ],
        sp,
    );
    mk_simple_inst(
        &format!("ToJSON_{}", shape.name),
        shape.params.clone(),
        param_constraints(shape, &cls_path),
        target,
        vec![
            mk_eq("to-json", vec![pat_var("__x", sp)], to_json_body, sp),
            mk_eq("to-encoding", vec![pat_var("__x", sp)], to_enc_body, sp),
        ],
        sp,
    )
}

fn derive_from_json(shape: &DerivableShape) -> Decl {
    let sp = shape.span;
    let cls_path = con_path(&[JSON_TYPES_ALIAS, "FromJSON"], sp);
    let target = ty_app(
        Type::Con(cls_path.clone(), sp),
        vec![applied_target_type(shape)],
        sp,
    );
    let parse_body = term_app(
        term_var(&[JSON_GENERIC_ALIAS], "generic-parse-json", sp),
        vec![
            term_var(&[JSON_GENERIC_ALIAS], "default-options", sp),
            term_var(&[], "__v", sp),
        ],
        sp,
    );
    mk_simple_inst(
        &format!("FromJSON_{}", shape.name),
        shape.params.clone(),
        param_constraints(shape, &cls_path),
        target,
        vec![mk_eq("parse-json", vec![pat_var("__v", sp)], parse_body, sp)],
        sp,
    )
}

fn derive_eq(shape: &DerivableShape) -> Decl {
    let sp = shape.span;
    let cls_path = con_path(&["Eq"], sp);
    let target = ty_app(
        Type::Con(cls_path.clone(), sp),
        vec![applied_target_type(shape)],
        sp,
    );
    let eq_call = term_app(
        term_var(&[GENERIC_ALIAS], "generic-eq", sp),
        vec![term_var(&[], "__x", sp), term_var(&[], "__y", sp)],
        sp,
    );
    let ne_call = term_app(term_var(&[], "not", sp), vec![eq_call.clone()], sp);
    mk_simple_inst(
        &format!("Eq_{}", shape.name),
        shape.params.clone(),
        param_constraints(shape, &cls_path),
        target,
        vec![
            mk_eq(
                "==",
                vec![pat_var("__x", sp), pat_var("__y", sp)],
                eq_call,
                sp,
            ),
            mk_eq(
                "/=",
                vec![pat_var("__x", sp), pat_var("__y", sp)],
                ne_call,
                sp,
            ),
        ],
        sp,
    )
}

fn derive_show(shape: &DerivableShape) -> Decl {
    let sp = shape.span;
    let cls_path = con_path(&[SHOW_ALIAS, "Show"], sp);
    let target = ty_app(
        Type::Con(cls_path.clone(), sp),
        vec![applied_target_type(shape)],
        sp,
    );
    let show_call = term_app(
        term_var(&[GENERIC_ALIAS], "generic-show", sp),
        vec![term_var(&[], "__x", sp)],
        sp,
    );
    mk_simple_inst(
        &format!("Show_{}", shape.name),
        shape.params.clone(),
        param_constraints(shape, &cls_path),
        target,
        vec![mk_eq("show", vec![pat_var("__x", sp)], show_call, sp)],
        sp,
    )
}

fn derive_anyclass(shape: &DerivableShape, class_path: &ConPath) -> Decl {
    let sp = shape.span;
    let short = class_path
        .segments
        .last()
        .map(|s| s.text.as_str())
        .unwrap_or("Class");
    let target = ty_app(
        Type::Con(class_path.clone(), sp),
        vec![applied_target_type(shape)],
        sp,
    );
    mk_simple_inst(
        &format!("{short}_{}", shape.name),
        shape.params.clone(),
        param_constraints(shape, class_path),
        target,
        Vec::new(),
        sp,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeriveKind {
    Generic,
    ToJSON,
    FromJSON,
    Eq,
    Show,
    AnyClass,
}

fn classify_derive_class(path: &ConPath) -> DeriveKind {
    let parts = path.parts();
    match parts.as_slice() {
        ["Generic"] | ["Data", "Generic", "Generic"] => DeriveKind::Generic,
        ["ToJSON"]
        | ["Text", "Json", "ToJSON"]
        | ["Text", "Json", "Types", "ToJSON"]
        | ["Text", "Json", "Aeson", "ToJSON"] => DeriveKind::ToJSON,
        ["FromJSON"]
        | ["Text", "Json", "FromJSON"]
        | ["Text", "Json", "Types", "FromJSON"]
        | ["Text", "Json", "Aeson", "FromJSON"] => DeriveKind::FromJSON,
        ["Eq"] | ["Relation", "Eq", "Eq"] => DeriveKind::Eq,
        ["Show"] | ["Text", "Show", "Show"] => DeriveKind::Show,
        _ => DeriveKind::AnyClass,
    }
}

/// Expand all `deriving (...)` and `#[derive(...)]` declarations in `decls`.
pub fn expand_deriving(module_name: &str, decls: Vec<Decl>) -> Result<Vec<Decl>> {
    // Check if the module has an explicit export list and which names it exports.
    let mut has_explicit_exports = false;
    let mut exported_names: HashSet<String> = HashSet::new();
    for d in &decls {
        if let Decl::Export(e) = d {
            has_explicit_exports = true;
            for item in &e.items {
                if let ExportItem::Name(n) = item {
                    exported_names.insert(n.text.clone());
                }
            }
        }
    }

    let mut need_generic_import = false;
    let mut need_json_import = false;
    let mut need_show_import = false;
    let mut extra_export_items: Vec<ExportItem> = Vec::new();
    let mut out = Vec::with_capacity(decls.len());
    let mut first_span: Option<Span> = None;

    for decl in decls {
        // Unwrap `Attributed` to check for `#[derive(...)]` and `#[repr(transparent)]`.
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

        let (rebuilt_inner, shape_opt) = match inner {
            Decl::Data(mut d) => {
                derive_list.extend(std::mem::take(&mut d.deriving));
                let shape = if !derive_list.is_empty() {
                    Some(shape_from_data(&d, is_newtype)?)
                } else {
                    None
                };
                (Decl::Data(d), shape)
            }
            Decl::Record(mut r) => {
                derive_list.extend(std::mem::take(&mut r.deriving));
                let shape = if !derive_list.is_empty() {
                    Some(shape_from_record(&r, is_newtype)?)
                } else {
                    None
                };
                (Decl::Record(r), shape)
            }
            other => {
                if !derive_list.is_empty() {
                    return Err(Error::at(
                        derive_list[0].span(),
                        "`#[derive(...)]` is only supported on `data` and `record` declarations",
                    ));
                }
                (other, None)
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

        let Some(shape) = shape_opt else {
            continue;
        };
        if first_span.is_none() {
            first_span = Some(shape.span);
        }

        // Order `Generic` first so `Rep` is always declared before dependent derived instances.
        let mut ordered: Vec<(DeriveKind, ConPath)> = derive_list
            .into_iter()
            .map(|p| (classify_derive_class(&p), p))
            .collect();
        ordered.sort_by_key(|(k, _)| if *k == DeriveKind::Generic { 0 } else { 1 });

        let mut gen_tag_exports = Vec::new();
        for (kind, path) in ordered {
            match kind {
                DeriveKind::Generic => {
                    if module_name != "Data.Generic" {
                        need_generic_import = true;
                    }
                    out.extend(derive_generic(module_name, &shape, &mut gen_tag_exports));
                }
                DeriveKind::ToJSON => {
                    need_json_import = true;
                    out.push(derive_to_json(&shape));
                }
                DeriveKind::FromJSON => {
                    need_json_import = true;
                    out.push(derive_from_json(&shape));
                }
                DeriveKind::Eq => {
                    if module_name != "Data.Generic" {
                        need_generic_import = true;
                    }
                    out.push(derive_eq(&shape));
                }
                DeriveKind::Show => {
                    if module_name != "Data.Generic" {
                        need_generic_import = true;
                    }
                    need_show_import = true;
                    out.push(derive_show(&shape));
                }
                DeriveKind::AnyClass => {
                    out.push(derive_anyclass(&shape, &path));
                }
            }
        }

        if has_explicit_exports && exported_names.contains(&shape.name) {
            for tag in gen_tag_exports {
                if exported_names.insert(tag.clone()) {
                    extra_export_items.push(ExportItem::Name(Name::new(tag, shape.span)));
                }
            }
        }
    }

    if let Some(sp) = first_span {
        let mut injected = Vec::new();
        if need_generic_import {
            injected.push(mk_import(&["Data", "Generic"], GENERIC_ALIAS, sp));
        }
        if need_json_import {
            injected.push(mk_import(&["Text", "Json", "Types"], JSON_TYPES_ALIAS, sp));
            injected.push(mk_import(&["Text", "Json", "Generic"], JSON_GENERIC_ALIAS, sp));
        }
        if need_show_import {
            injected.push(mk_import(&["Text", "Show"], SHOW_ALIAS, sp));
        }
        if !extra_export_items.is_empty() {
            out.push(Decl::Export(ExportDecl {
                items: extra_export_items,
                span: sp,
            }));
        }
        if !injected.is_empty() {
            injected.extend(out);
            return Ok(injected);
        }
    }

    Ok(out)
}
