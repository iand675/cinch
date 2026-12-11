//! Direct O(N) flat AST desugaring for `deriving (...)`, `#[derive(...)]`,
//! and `#[json(...)]` attributes on `data` and `record` declarations.
//!
//! Instead of generating `GHC.Generics`-style `M1`/`Sum`/`Prod`/`K1`/`Rep`
//! type-level trees and O(N) phantom metadata types (which cause quadratic+
//! compile-time dictionary resolution), each derived class expands directly
//! into a single flat `implicit instance` whose AST size, typechecking work,
//! and runtime cost are strictly O(N) in the number of constructors and fields.

use std::collections::HashSet;

use crate::ast::{
    Alt, AltArm, Attribute, ConPath, Constraint, CtorDecl, DataBody, DataDecl, Decl,
    DerivingItem, Equation, Import, InstDecl, ModPath, Name, Oblig, Pat, Term, Type, VarPath,
};
use crate::lexer::Span;
use crate::{Error, Result};

const GENERIC_ALIAS: &str = "__CinchGeneric";
const JSON_TYPES_ALIAS: &str = "__CinchJsonTypes";
const JSON_GENERIC_ALIAS: &str = "__CinchJsonGeneric";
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
        cond_attrs: crate::core::CompactVec::new(),
        then_attrs: crate::core::CompactVec::new(),
        else_attrs: crate::core::CompactVec::new(),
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
        path: ModPath {
            segments: module_parts.iter().map(|p| Name::new(*p, span)).collect(),
        },
        alias: Some(Name::new(alias, span)),
        args: Vec::new(),
        members: Vec::new(),
        hidden: Vec::new(),
        span,
    })
}

// ---------------------------------------------------------------------------
// `#[json(...)]` attribute options & label casing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Casing {
    Identity,
    SnakeCase,
    CamelCase,
    KebabCase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SumMode {
    TaggedObject,
    Untagged,
    ObjectWithSingleField,
    TwoElemArray,
}

#[derive(Debug, Clone)]
struct JsonDeriveOptions {
    field_label: Casing,
    drop_prefix: String,
    constructor_tag: Casing,
    sum_mode: SumMode,
    tag_field: String,
    contents_field: String,
    omit_nothing: bool,
    allow_omitted_fields: bool,
    reject_unknown: bool,
    unwrap_unary_records: bool,
    tag_single_constructors: bool,
    all_nullary_to_string_tag: bool,
}

impl Default for JsonDeriveOptions {
    fn default() -> Self {
        Self {
            field_label: Casing::Identity,
            drop_prefix: String::new(),
            constructor_tag: Casing::Identity,
            sum_mode: SumMode::TaggedObject,
            tag_field: "tag".to_string(),
            contents_field: "contents".to_string(),
            omit_nothing: false,
            allow_omitted_fields: true,
            reject_unknown: false,
            unwrap_unary_records: false,
            tag_single_constructors: false,
            all_nullary_to_string_tag: true,
        }
    }
}

fn split_attr_items(raw: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    let mut esc = false;
    for ch in raw.chars() {
        if in_str {
            cur.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
            cur.push(ch);
        } else if ch == ',' {
            let trimmed = cur.trim().to_string();
            if !trimmed.is_empty() {
                items.push(trimmed);
            }
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    let trimmed = cur.trim().to_string();
    if !trimmed.is_empty() {
        items.push(trimmed);
    }
    items
}

fn unquote_attr_string(raw: &str, span: Span, key: &str) -> Result<String> {
    let s = raw.trim();
    if s.len() < 2 || !s.starts_with('"') || !s.ends_with('"') {
        return Err(Error::at(
            span,
            format!("`#[json({key} = ...)]` expects a quoted string literal"),
        ));
    }
    let inner = &s[1..s.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => return Err(Error::at(span, "unterminated escape in `#[json(...)]` string")),
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn parse_attr_bool(raw: Option<&str>, span: Span, key: &str) -> Result<bool> {
    match raw {
        None => Ok(true),
        Some(v) => match v.trim() {
            "true" | "True" => Ok(true),
            "false" | "False" => Ok(false),
            other => Err(Error::at(
                span,
                format!("`#[json({key} = {other})]` expects `true` or `false`"),
            )),
        },
    }
}

fn parse_casing(raw: &str, span: Span, key: &str) -> Result<Casing> {
    let s = unquote_attr_string(raw, span, key)?;
    match s.as_str() {
        "identity" => Ok(Casing::Identity),
        "snake_case" => Ok(Casing::SnakeCase),
        "camel_case" => Ok(Casing::CamelCase),
        "kebab_case" => Ok(Casing::KebabCase),
        other => Err(Error::at(
            span,
            format!(
                "unknown `{key}` value `{other}` in `#[json(...)]` (expected `identity`, `snake_case`, `camel_case`, or `kebab_case`)"
            ),
        )),
    }
}

/// Check a `#[json(...)]` attribute where it is attached: on a type, its
/// options configure the built-in JSON derivers; on a record field, the
/// one field option is `flatten`.
pub fn check_json_attr(attr: &Attribute, on_field: bool) -> Result<()> {
    if !on_field {
        return parse_json_attr(attr, &mut JsonDeriveOptions::default());
    }
    let items = attr.args.as_deref().map(split_attr_items).unwrap_or_default();
    if items.is_empty() {
        return Err(Error::at(attr.span, "`#[json(...)]` on a field requires an option (`flatten`)"));
    }
    for item in items {
        if item.trim() != "flatten" {
            return Err(Error::at(
                attr.span,
                format!("unknown field option `{}` in `#[json(...)]` (a record field takes `flatten`)", item.trim()),
            ));
        }
    }
    Ok(())
}

fn parse_json_attr(attr: &Attribute, opts: &mut JsonDeriveOptions) -> Result<()> {
    let Some(raw) = &attr.args else {
        return Err(Error::at(
            attr.span,
            "`#[json(...)]` expects a parenthesized list of options",
        ));
    };
    let items = split_attr_items(raw);
    if items.is_empty() {
        return Err(Error::at(
            attr.span,
            "`#[json(...)]` requires at least one option",
        ));
    }
    for item in items {
        let (key, val) = match item.find('=') {
            Some(idx) => (item[..idx].trim(), Some(item[idx + 1..].trim())),
            None => (item.as_str(), None),
        };
        match key {
            "field_label" => {
                let v = val.ok_or_else(|| Error::at(attr.span, "`#[json(field_label = \"...\")]` requires a value"))?;
                opts.field_label = parse_casing(v, attr.span, "field_label")?;
            }
            "drop_prefix" => {
                let v = val.ok_or_else(|| Error::at(attr.span, "`#[json(drop_prefix = \"...\")]` requires a value"))?;
                opts.drop_prefix = unquote_attr_string(v, attr.span, "drop_prefix")?;
            }
            "constructor_tag" => {
                let v = val.ok_or_else(|| Error::at(attr.span, "`#[json(constructor_tag = \"...\")]` requires a value"))?;
                opts.constructor_tag = parse_casing(v, attr.span, "constructor_tag")?;
            }
            "sum" => {
                let v = val.ok_or_else(|| Error::at(attr.span, "`#[json(sum = \"...\")]` requires a value"))?;
                let s = unquote_attr_string(v, attr.span, "sum")?;
                opts.sum_mode = match s.as_str() {
                    "tagged_object" => SumMode::TaggedObject,
                    "untagged" => SumMode::Untagged,
                    "object_with_single_field" => SumMode::ObjectWithSingleField,
                    "two_elem_array" => SumMode::TwoElemArray,
                    other => {
                        return Err(Error::at(
                            attr.span,
                            format!("unknown `sum` mode `{other}` in `#[json(...)]` (expected `tagged_object`, `untagged`, `object_with_single_field`, or `two_elem_array`)"),
                        ));
                    }
                };
            }
            "tag_field" => {
                let v = val.ok_or_else(|| Error::at(attr.span, "`#[json(tag_field = \"...\")]` requires a value"))?;
                opts.tag_field = unquote_attr_string(v, attr.span, "tag_field")?;
            }
            "contents_field" => {
                let v = val.ok_or_else(|| Error::at(attr.span, "`#[json(contents_field = \"...\")]` requires a value"))?;
                opts.contents_field = unquote_attr_string(v, attr.span, "contents_field")?;
            }
            "omit_nothing" => {
                opts.omit_nothing = parse_attr_bool(val, attr.span, "omit_nothing")?;
            }
            "allow_omitted_fields" => {
                opts.allow_omitted_fields = parse_attr_bool(val, attr.span, "allow_omitted_fields")?;
            }
            "reject_unknown" => {
                opts.reject_unknown = parse_attr_bool(val, attr.span, "reject_unknown")?;
            }
            "unwrap_unary_records" => {
                opts.unwrap_unary_records = parse_attr_bool(val, attr.span, "unwrap_unary_records")?;
            }
            "tag_single_constructors" => {
                opts.tag_single_constructors = parse_attr_bool(val, attr.span, "tag_single_constructors")?;
            }
            "all_nullary_to_string_tag" => {
                opts.all_nullary_to_string_tag = parse_attr_bool(val, attr.span, "all_nullary_to_string_tag")?;
            }
            other => {
                return Err(Error::at(
                    attr.span,
                    format!("unknown option `{other}` in `#[json(...)]`"),
                ));
            }
        }
    }
    Ok(())
}

fn convert_separated_case(s: &str, sep: char) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 4);
    let mut prev_lower_or_digit = false;
    let mut prev_upper = false;
    for (i, &c) in chars.iter().enumerate() {
        if c == '-' || c == '_' {
            out.push(sep);
            prev_lower_or_digit = false;
            prev_upper = false;
        } else if c.is_ascii_uppercase() {
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
            if prev_lower_or_digit || (prev_upper && next_lower) {
                out.push(sep);
            }
            out.push(c.to_ascii_lowercase());
            prev_lower_or_digit = false;
            prev_upper = true;
        } else {
            out.push(c);
            prev_lower_or_digit = c.is_ascii_lowercase() || c.is_ascii_digit();
            prev_upper = false;
        }
    }
    out
}

fn convert_camel_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cap_next = false;
    let mut first = true;
    for c in s.chars() {
        if c == '-' || c == '_' {
            if !first {
                cap_next = true;
            }
        } else if first {
            out.push(c.to_ascii_lowercase());
            first = false;
            cap_next = false;
        } else if cap_next {
            out.push(c.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(c);
        }
    }
    out
}

fn apply_casing(casing: Casing, s: &str) -> String {
    match casing {
        Casing::Identity => s.to_string(),
        Casing::SnakeCase => convert_separated_case(s, '_'),
        Casing::KebabCase => convert_separated_case(s, '-'),
        Casing::CamelCase => convert_camel_case(s),
    }
}

fn transform_field_label(opts: &JsonDeriveOptions, raw: &str) -> String {
    let stripped = if !opts.drop_prefix.is_empty() && raw.starts_with(&opts.drop_prefix) {
        &raw[opts.drop_prefix.len()..]
    } else {
        raw
    };
    apply_casing(opts.field_label, stripped)
}

fn transform_ctor_tag(opts: &JsonDeriveOptions, raw: &str) -> String {
    apply_casing(opts.constructor_tag, raw)
}

// ---------------------------------------------------------------------------
// Derive attribute parsing & datatype shape extraction
// ---------------------------------------------------------------------------

pub(crate) fn parse_derive_attr_classes(attr: &Attribute) -> Result<Vec<ConPath>> {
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
            .split('/')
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

#[crate::grows_stack]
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
        Type::Fun { arg, res, .. } => {
            collect_free_type_vars(arg, bound, out);
            collect_free_type_vars(res, bound, out);
        }
        Type::Comp(_, res, _) => {
            collect_free_type_vars(res, bound, out);
        }
        Type::DepFun(n, dom, _, cod, _) => {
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
        Type::Constraint(obligs, body, _) => {
            for o in obligs {
                match o {
                    Oblig::Class(c) => {
                        for a in &c.args {
                            collect_free_type_vars(a, bound, out);
                        }
                    }
                    Oblig::Pred(t) => collect_free_type_vars(t, bound, out),
                    Oblig::Preserves { pred, .. } => collect_free_type_vars(pred, bound, out),
                    Oblig::Splice(..) => {}
                }
            }
            collect_free_type_vars(body, bound, out);
        }
        Type::Refine { binder, base, pred, .. } => {
            collect_free_type_vars(base, bound, out);
            let mut inner = bound.clone();
            inner.insert(binder.text.clone());
            collect_free_type_vars(pred, &inner, out);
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

#[crate::grows_stack]
pub(crate) fn format_type_text(ty: &Type) -> String {
    match ty {
        Type::Con(path, _) => path.parts().join("/"),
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

#[derive(Debug, crate::StackClone)]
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
            Type::DepFun(_, dom, mult, cod, span) => {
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
    match &d.body {
        DataBody::Ctors(ctors_decl) => {
            let mut ctors = Vec::with_capacity(ctors_decl.len());
            for c in ctors_decl {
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
        DataBody::Record { ctor, fields: field_decls } => {
            let mut fields = Vec::with_capacity(field_decls.len());
            for fd in field_decls {
                let Some(f) = fd.as_field() else {
                    return Err(Error::at(
                        fd.span(),
                        "cannot derive over an unspliced record field splice",
                    ));
                };
                if f.erased {
                    return Err(Error::at(
                        f.span,
                        format!(
                            "cannot derive for record `{}` with erased field `{}`",
                            d.name.text, f.name.text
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
            let ctor_name = ctor.as_ref().map(|c| c.text.clone()).unwrap_or_else(|| d.name.text.clone());
            let ctor = CtorShape {
                name: ctor_name,
                is_record: true,
                fields,
                span: d.span,
            };
            Ok(TypeShape {
                name: d.name.text.clone(),
                params,
                is_record: true,
                is_newtype: is_newtype && ctor.fields.len() == 1,
                ctors: vec![ctor],
                span: d.span,
            })
        }
    }
}

fn mk_param_constraints(shape: &TypeShape, class_path: &[&str], span: Span) -> Vec<Oblig> {
    shape
        .used_type_params()
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            Oblig::Class(Constraint {
                name: Some(Name::new(format!("__d{i}"), span)),
                class: con_path(class_path, span),
                args: vec![ty_var(&p, span)],
                span,
            })
        })
        .collect()
}

fn mk_alt(pat: Pat, body: Term, span: Span) -> Alt {
    Alt::Arm(AltArm {
        attrs: Vec::new(),
        pat,
        guard: None,
        guard_attrs: Vec::new(),
        body,
        span,
    })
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
        named: false,
        name: Some(Name::new(name, span)),
        params,
        forall_binders: Vec::new(),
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
// Direct O(N) `ToJSON` deriving (both `to-json` AND streaming `to-encoding`)
// ---------------------------------------------------------------------------

fn json_val_array(elems: Vec<Term>, sp: Span) -> Term {
    let arr = elems.into_iter().rev().fold(
        term_con(&[JSON_TYPES_ALIAS, "ArrNil"], sp),
        |acc, el| {
            term_app(
                term_con(&[JSON_TYPES_ALIAS, "ArrCons"], sp),
                vec![el, acc],
                sp,
            )
        },
    );
    term_app(term_con(&[JSON_TYPES_ALIAS, "VArray"], sp), vec![arr], sp)
}

fn json_enc_array(encs: Vec<Term>, sp: Span) -> Term {
    if encs.is_empty() {
        term_var(&[JSON_TYPES_ALIAS], "empty-array-encoding")
    } else {
        term_app(
            term_var(&[JSON_GENERIC_ALIAS], "json-array-encoding"),
            vec![term_list(encs, sp)],
            sp,
        )
    }
}

fn record_pairs_term(fields: &[FieldShape], opts: &JsonDeriveOptions, sp: Span) -> Term {
    fields
        .iter()
        .enumerate()
        .rev()
        .fold(term_con(&["Nil"], sp), |acc, (i, f)| {
            let label = transform_field_label(opts, f.name.as_deref().unwrap_or("_"));
            let var = term_var(&[], &format!("__g{i}"));
            if opts.omit_nothing && f.is_option {
                term_app(
                    term_var(&[JSON_GENERIC_ALIAS], "json-opt-pair-cons"),
                    vec![term_str(label, sp), var, acc],
                    sp,
                )
            } else {
                let pair = term_app(
                    term_con(&[JSON_TYPES_ALIAS, "Pair"], sp),
                    vec![
                        term_str(label, sp),
                        term_app(term_var(&[JSON_TYPES_ALIAS], "to-json"), vec![var], sp),
                    ],
                    sp,
                );
                term_app(term_con(&["Cons"], sp), vec![pair, acc], sp)
            }
        })
}

fn record_series_term(fields: &[FieldShape], opts: &JsonDeriveOptions, sp: Span) -> Term {
    fields.iter().enumerate().rev().fold(
        term_con(&[JSON_TYPES_ALIAS, "SeriesNil"], sp),
        |acc, (i, f)| {
            let label = transform_field_label(opts, f.name.as_deref().unwrap_or("_"));
            let var = term_var(&[], &format!("__g{i}"));
            if opts.omit_nothing && f.is_option {
                term_app(
                    term_var(&[JSON_GENERIC_ALIAS], "json-opt-series-cons"),
                    vec![term_str(label, sp), var, acc],
                    sp,
                )
            } else {
                term_app(
                    term_var(&[JSON_GENERIC_ALIAS], "json-series-cons"),
                    vec![term_str(label, sp), var, acc],
                    sp,
                )
            }
        },
    )
}

fn ctor_payload_to_json(c: &CtorShape, opts: &JsonDeriveOptions, sp: Span) -> Term {
    if c.is_record {
        term_app(
            term_var(&[JSON_TYPES_ALIAS], "object"),
            vec![record_pairs_term(&c.fields, opts, sp)],
            sp,
        )
    } else if c.fields.is_empty() {
        json_val_array(Vec::new(), sp)
    } else if c.fields.len() == 1 {
        term_app(
            term_var(&[JSON_TYPES_ALIAS], "to-json"),
            vec![term_var(&[], "__g0")],
            sp,
        )
    } else {
        let elems: Vec<Term> = (0..c.fields.len())
            .map(|i| {
                term_app(
                    term_var(&[JSON_TYPES_ALIAS], "to-json"),
                    vec![term_var(&[], &format!("__g{i}"))],
                    sp,
                )
            })
            .collect();
        json_val_array(elems, sp)
    }
}

fn ctor_payload_to_encoding(c: &CtorShape, opts: &JsonDeriveOptions, sp: Span) -> Term {
    if c.is_record {
        if c.fields.is_empty() {
            term_var(&[JSON_TYPES_ALIAS], "empty-object-encoding")
        } else {
            term_app(
                term_var(&[JSON_TYPES_ALIAS], "pairs"),
                vec![record_series_term(&c.fields, opts, sp)],
                sp,
            )
        }
    } else if c.fields.is_empty() {
        term_var(&[JSON_TYPES_ALIAS], "empty-array-encoding")
    } else if c.fields.len() == 1 {
        term_app(
            term_var(&[JSON_TYPES_ALIAS], "to-encoding"),
            vec![term_var(&[], "__g0")],
            sp,
        )
    } else {
        let encs: Vec<Term> = (0..c.fields.len())
            .map(|i| {
                term_app(
                    term_var(&[JSON_TYPES_ALIAS], "to-encoding"),
                    vec![term_var(&[], &format!("__g{i}"))],
                    sp,
                )
            })
            .collect();
        json_enc_array(encs, sp)
    }
}

fn ctor_sum_to_json(c: &CtorShape, opts: &JsonDeriveOptions, sp: Span) -> Term {
    let tag = transform_ctor_tag(opts, &c.name);
    match opts.sum_mode {
        SumMode::TaggedObject => {
            let tag_pair = term_app(
                term_con(&[JSON_TYPES_ALIAS, "Pair"], sp),
                vec![
                    term_str(&opts.tag_field, sp),
                    term_app(
                        term_con(&[JSON_TYPES_ALIAS, "VString"], sp),
                        vec![term_str(&tag, sp)],
                        sp,
                    ),
                ],
                sp,
            );
            let pairs = if c.is_record {
                term_app(
                    term_con(&["Cons"], sp),
                    vec![tag_pair, record_pairs_term(&c.fields, opts, sp)],
                    sp,
                )
            } else if c.fields.is_empty() {
                term_list(vec![tag_pair], sp)
            } else {
                let contents_pair = term_app(
                    term_con(&[JSON_TYPES_ALIAS, "Pair"], sp),
                    vec![
                        term_str(&opts.contents_field, sp),
                        ctor_payload_to_json(c, opts, sp),
                    ],
                    sp,
                );
                term_list(vec![tag_pair, contents_pair], sp)
            };
            term_app(term_var(&[JSON_TYPES_ALIAS], "object"), vec![pairs], sp)
        }
        SumMode::Untagged => ctor_payload_to_json(c, opts, sp),
        SumMode::ObjectWithSingleField => {
            let pair = term_app(
                term_con(&[JSON_TYPES_ALIAS, "Pair"], sp),
                vec![term_str(&tag, sp), ctor_payload_to_json(c, opts, sp)],
                sp,
            );
            term_app(
                term_var(&[JSON_TYPES_ALIAS], "object"),
                vec![term_list(vec![pair], sp)],
                sp,
            )
        }
        SumMode::TwoElemArray => json_val_array(
            vec![
                term_app(
                    term_con(&[JSON_TYPES_ALIAS, "VString"], sp),
                    vec![term_str(&tag, sp)],
                    sp,
                ),
                ctor_payload_to_json(c, opts, sp),
            ],
            sp,
        ),
    }
}

fn ctor_sum_to_encoding(c: &CtorShape, opts: &JsonDeriveOptions, sp: Span) -> Term {
    let tag = transform_ctor_tag(opts, &c.name);
    let tag_enc = term_app(
        term_var(&[JSON_TYPES_ALIAS], "string-encoding"),
        vec![term_str(&tag, sp)],
        sp,
    );
    match opts.sum_mode {
        SumMode::TaggedObject => {
            let series = if c.is_record {
                term_app(
                    term_con(&[JSON_TYPES_ALIAS, "SeriesCons"], sp),
                    vec![
                        term_str(&opts.tag_field, sp),
                        tag_enc,
                        record_series_term(&c.fields, opts, sp),
                    ],
                    sp,
                )
            } else if c.fields.is_empty() {
                term_app(
                    term_con(&[JSON_TYPES_ALIAS, "SeriesCons"], sp),
                    vec![
                        term_str(&opts.tag_field, sp),
                        tag_enc,
                        term_con(&[JSON_TYPES_ALIAS, "SeriesNil"], sp),
                    ],
                    sp,
                )
            } else {
                let tail = term_app(
                    term_con(&[JSON_TYPES_ALIAS, "SeriesCons"], sp),
                    vec![
                        term_str(&opts.contents_field, sp),
                        ctor_payload_to_encoding(c, opts, sp),
                        term_con(&[JSON_TYPES_ALIAS, "SeriesNil"], sp),
                    ],
                    sp,
                );
                term_app(
                    term_con(&[JSON_TYPES_ALIAS, "SeriesCons"], sp),
                    vec![term_str(&opts.tag_field, sp), tag_enc, tail],
                    sp,
                )
            };
            term_app(term_var(&[JSON_TYPES_ALIAS], "pairs"), vec![series], sp)
        }
        SumMode::Untagged => ctor_payload_to_encoding(c, opts, sp),
        SumMode::ObjectWithSingleField => {
            let series = term_app(
                term_con(&[JSON_TYPES_ALIAS, "SeriesCons"], sp),
                vec![
                    term_str(&tag, sp),
                    ctor_payload_to_encoding(c, opts, sp),
                    term_con(&[JSON_TYPES_ALIAS, "SeriesNil"], sp),
                ],
                sp,
            );
            term_app(term_var(&[JSON_TYPES_ALIAS], "pairs"), vec![series], sp)
        }
        SumMode::TwoElemArray => json_enc_array(
            vec![tag_enc, ctor_payload_to_encoding(c, opts, sp)],
            sp,
        ),
    }
}

fn is_unwrapped_single(shape: &TypeShape, opts: &JsonDeriveOptions) -> bool {
    shape.is_newtype
        || (shape.is_record
            && shape.ctors.len() == 1
            && shape.ctors[0].fields.len() == 1
            && opts.unwrap_unary_records)
}

fn use_sum_encoding(shape: &TypeShape, opts: &JsonDeriveOptions) -> bool {
    shape.ctors.len() > 1 || (shape.ctors.len() == 1 && opts.tag_single_constructors)
}

fn use_all_nullary_string_tag(shape: &TypeShape, opts: &JsonDeriveOptions) -> bool {
    !shape.is_record && shape.all_nullary() && opts.all_nullary_to_string_tag
}

fn derive_to_json(shape: &TypeShape, opts: &JsonDeriveOptions) -> Decl {
    let sp = shape.span;
    let unwrap = is_unwrapped_single(shape, opts);
    let as_string_tag = use_all_nullary_string_tag(shape, opts);
    let as_sum = !unwrap && use_sum_encoding(shape, opts);

    let mut json_alts = Vec::with_capacity(shape.ctors.len());
    let mut enc_alts = Vec::with_capacity(shape.ctors.len());
    for c in &shape.ctors {
        let pats: Vec<Pat> = (0..c.fields.len())
            .map(|i| pat_var(&format!("__g{i}"), sp))
            .collect();
        let (jbody, ebody) = if unwrap {
            (
                term_app(
                    term_var(&[JSON_TYPES_ALIAS], "to-json"),
                    vec![term_var(&[], "__g0")],
                    sp,
                ),
                term_app(
                    term_var(&[JSON_TYPES_ALIAS], "to-encoding"),
                    vec![term_var(&[], "__g0")],
                    sp,
                ),
            )
        } else if as_string_tag {
            let tag = transform_ctor_tag(opts, &c.name);
            (
                term_app(
                    term_con(&[JSON_TYPES_ALIAS, "VString"], sp),
                    vec![term_str(&tag, sp)],
                    sp,
                ),
                term_app(
                    term_var(&[JSON_TYPES_ALIAS], "string-encoding"),
                    vec![term_str(&tag, sp)],
                    sp,
                ),
            )
        } else if as_sum {
            (
                ctor_sum_to_json(c, opts, sp),
                ctor_sum_to_encoding(c, opts, sp),
            )
        } else {
            (
                ctor_payload_to_json(c, opts, sp),
                ctor_payload_to_encoding(c, opts, sp),
            )
        };
        json_alts.push(mk_alt(pat_con(&[&c.name], pats.clone(), sp), jbody, sp));
        enc_alts.push(mk_alt(pat_con(&[&c.name], pats, sp), ebody, sp));
    }

    let to_json_body = Term::Case(Box::new(term_var(&[], "__x")), json_alts, sp);
    let to_enc_body = Term::Case(Box::new(term_var(&[], "__x")), enc_alts, sp);

    mk_inst(
        format!("ToJSON_{}", sanitize_ident(&shape.name)),
        shape.param_names(sp),
        mk_param_constraints(shape, &[JSON_TYPES_ALIAS, "ToJSON"], sp),
        con_path(&[JSON_TYPES_ALIAS, "ToJSON"], sp),
        shape.applied_type(sp),
        vec![
            mk_equation("to-json", vec![pat_var("__x", sp)], to_json_body, sp),
            mk_equation("to-encoding", vec![pat_var("__x", sp)], to_enc_body, sp),
        ],
        sp,
    )
}

// ---------------------------------------------------------------------------
// Direct O(N) `FromJSON` deriving
// ---------------------------------------------------------------------------

fn parser_pure(t: Term, sp: Span) -> Term {
    term_app(term_var(&[JSON_TYPES_ALIAS], "parser-pure"), vec![t], sp)
}

fn parser_bind(p: Term, pat: Pat, k: Term, sp: Span) -> Term {
    term_app(
        term_var(&[JSON_TYPES_ALIAS], "parser-bind"),
        vec![p, term_lam(vec![pat], k, sp)],
        sp,
    )
}

fn parser_fail(msg: Term, sp: Span) -> Term {
    term_app(term_var(&[JSON_TYPES_ALIAS], "parser-fail"), vec![msg], sp)
}

fn parser_step_in_path(p: Term, pat: Pat, cont: Term, sp: Span) -> Term {
    let run = term_app(
        term_var(&[JSON_TYPES_ALIAS], "run-parser"),
        vec![p, term_var(&[], "__path")],
        sp,
    );
    Term::Case(
        Box::new(run),
        vec![
            mk_alt(
                pat_con(&["Err"], vec![pat_var("__e", sp)], sp),
                term_app(term_con(&["Err"], sp), vec![term_var(&[], "__e")], sp),
                sp,
            ),
            mk_alt(pat_con(&["Ok"], vec![pat], sp), cont, sp),
        ],
        sp,
    )
}

fn parse_record_fields_from_obj(
    c: &CtorShape,
    opts: &JsonDeriveOptions,
    extra_allowed_key: Option<&str>,
    obj_var: &str,
    sp: Span,
) -> Term {
    let ctor_args: Vec<Term> = (0..c.fields.len())
        .map(|i| term_var(&[], &format!("__g{i}")))
        .collect();
    let result = term_app(
        term_con(&["Ok"], sp),
        vec![term_app(term_con(&[&c.name], sp), ctor_args, sp)],
        sp,
    );

    let parsed = c.fields.iter().enumerate().rev().fold(result, |acc, (i, f)| {
        let label = transform_field_label(opts, f.name.as_deref().unwrap_or("_"));
        let helper = if (opts.omit_nothing || opts.allow_omitted_fields) && f.is_option {
            "explicit-parse-field-maybe"
        } else {
            "explicit-parse-field"
        };
        let field_parser = term_app(
            term_var(&[JSON_TYPES_ALIAS], helper),
            vec![
                term_var(&[JSON_TYPES_ALIAS], "parse-json"),
                term_var(&[], obj_var),
                term_str(label, sp),
            ],
            sp,
        );
        parser_step_in_path(field_parser, pat_var(&format!("__g{i}"), sp), acc, sp)
    });

    let body = if opts.reject_unknown {
        let mut allowed: Vec<Term> = Vec::with_capacity(c.fields.len() + 1);
        if let Some(tag_key) = extra_allowed_key {
            allowed.push(term_str(tag_key, sp));
        }
        for f in &c.fields {
            allowed.push(term_str(
                transform_field_label(opts, f.name.as_deref().unwrap_or("_")),
                sp,
            ));
        }
        let check = term_app(
            term_var(&[JSON_GENERIC_ALIAS], "json-check-unknown-keys"),
            vec![term_list(allowed, sp), term_var(&[], obj_var)],
            sp,
        );
        parser_step_in_path(check, Pat::Wild(sp), parsed, sp)
    } else {
        parsed
    };

    term_app(
        term_con(&[JSON_TYPES_ALIAS, "MkParser"], sp),
        vec![term_lam(vec![pat_var("__path", sp)], body, sp)],
        sp,
    )
}

fn parse_ctor_payload_from_val(
    c: &CtorShape,
    opts: &JsonDeriveOptions,
    val_term: Term,
    sp: Span,
) -> Term {
    if c.is_record {
        term_app(
            term_var(&[JSON_TYPES_ALIAS], "with-object"),
            vec![
                term_str(&c.name, sp),
                term_lam(
                    vec![pat_var("__obj", sp)],
                    parse_record_fields_from_obj(c, opts, None, "__obj", sp),
                    sp,
                ),
                val_term,
            ],
            sp,
        )
    } else if c.fields.is_empty() {
        term_app(
            term_var(&[JSON_TYPES_ALIAS], "with-array"),
            vec![
                term_str(&c.name, sp),
                term_lam(
                    vec![pat_var("__arr", sp)],
                    term_app(
                        term_var(&[JSON_GENERIC_ALIAS], "json-expect-empty-array"),
                        vec![term_con(&[&c.name], sp), term_var(&[], "__arr")],
                        sp,
                    ),
                    sp,
                ),
                val_term,
            ],
            sp,
        )
    } else if c.fields.len() == 1 {
        parser_bind(
            term_app(
                term_var(&[JSON_TYPES_ALIAS], "parse-json"),
                vec![val_term],
                sp,
            ),
            pat_var("__g0", sp),
            parser_pure(
                term_app(term_con(&[&c.name], sp), vec![term_var(&[], "__g0")], sp),
                sp,
            ),
            sp,
        )
    } else {
        let ctor_args: Vec<Term> = (0..c.fields.len())
            .map(|i| term_var(&[], &format!("__g{i}")))
            .collect();
        let bind_body = (0..c.fields.len()).rev().fold(
            term_app(
                term_con(&["Ok"], sp),
                vec![term_app(term_con(&[&c.name], sp), ctor_args, sp)],
                sp,
            ),
            |acc, i| {
                let p = term_app(
                    term_var(&[JSON_TYPES_ALIAS], "parse-json"),
                    vec![term_var(&[], &format!("__v{i}"))],
                    sp,
                );
                parser_step_in_path(p, pat_var(&format!("__g{i}"), sp), acc, sp)
            },
        );
        let arr_pat = (0..c.fields.len()).rev().fold(
            pat_con(&[JSON_TYPES_ALIAS, "ArrNil"], Vec::new(), sp),
            |acc, i| {
                pat_con(
                    &[JSON_TYPES_ALIAS, "ArrCons"],
                    vec![pat_var(&format!("__v{i}"), sp), acc],
                    sp,
                )
            },
        );
        let arr_case = Term::Case(
            Box::new(term_var(&[], "__arr")),
            vec![
                mk_alt(arr_pat, bind_body, sp),
                mk_alt(
                    Pat::Wild(sp),
                    term_app(
                        term_var(&[JSON_TYPES_ALIAS], "run-parser"),
                        vec![
                            parser_fail(
                                term_str(
                                    format!("expected JSON array of length {} for {}", c.fields.len(), c.name),
                                    sp,
                                ),
                                sp,
                            ),
                            term_var(&[], "__path"),
                        ],
                        sp,
                    ),
                    sp,
                ),
            ],
            sp,
        );
        let arr_parser = term_app(
            term_con(&[JSON_TYPES_ALIAS, "MkParser"], sp),
            vec![term_lam(vec![pat_var("__path", sp)], arr_case, sp)],
            sp,
        );
        term_app(
            term_var(&[JSON_TYPES_ALIAS], "with-array"),
            vec![
                term_str(&c.name, sp),
                term_lam(vec![pat_var("__arr", sp)], arr_parser, sp),
                val_term,
            ],
            sp,
        )
    }
}

fn tag_dispatch_chain(
    tag_var: &str,
    type_name: &str,
    branches: Vec<(String, Term)>,
    sp: Span,
) -> Term {
    let fallback = parser_fail(
        term_app(
            term_var(&[STRING_ALIAS], "string-concat"),
            vec![
                term_str(format!("unknown constructor tag for {type_name}: "), sp),
                term_var(&[], tag_var),
            ],
            sp,
        ),
        sp,
    );
    branches.into_iter().rev().fold(fallback, |els, (tag, then)| {
        let cond = term_app(
            term_var(&[JSON_GENERIC_ALIAS], "json-str-eq"),
            vec![term_var(&[], tag_var), term_str(tag, sp)],
            sp,
        );
        term_if(cond, then, els, sp)
    })
}

fn derive_from_json(shape: &TypeShape, opts: &JsonDeriveOptions) -> Decl {
    let sp = shape.span;
    let unwrap = is_unwrapped_single(shape, opts);
    let as_string_tag = use_all_nullary_string_tag(shape, opts);
    let as_sum = !unwrap && use_sum_encoding(shape, opts);

    let body = if shape.ctors.is_empty() {
        parser_fail(
            term_str(format!("cannot parse empty type {}", shape.name), sp),
            sp,
        )
    } else if unwrap {
        let c = &shape.ctors[0];
        parser_bind(
            term_app(
                term_var(&[JSON_TYPES_ALIAS], "parse-json"),
                vec![term_var(&[], "__v")],
                sp,
            ),
            pat_var("__g0", sp),
            parser_pure(
                term_app(term_con(&[&c.name], sp), vec![term_var(&[], "__g0")], sp),
                sp,
            ),
            sp,
        )
    } else if as_string_tag {
        let branches: Vec<(String, Term)> = shape
            .ctors
            .iter()
            .map(|c| {
                (
                    transform_ctor_tag(opts, &c.name),
                    parser_pure(term_con(&[&c.name], sp), sp),
                )
            })
            .collect();
        let dispatch = tag_dispatch_chain("__tag", &shape.name, branches, sp);
        term_app(
            term_var(&[JSON_TYPES_ALIAS], "with-text"),
            vec![
                term_str(&shape.name, sp),
                term_lam(vec![pat_var("__tag", sp)], dispatch, sp),
                term_var(&[], "__v"),
            ],
            sp,
        )
    } else if !as_sum {
        parse_ctor_payload_from_val(&shape.ctors[0], opts, term_var(&[], "__v"), sp)
    } else {
        match opts.sum_mode {
            SumMode::TaggedObject => {
                let branches: Vec<(String, Term)> = shape
                    .ctors
                    .iter()
                    .map(|c| {
                        let tag = transform_ctor_tag(opts, &c.name);
                        let arm = if c.is_record {
                            parse_record_fields_from_obj(
                                c,
                                opts,
                                Some(&opts.tag_field),
                                "__obj",
                                sp,
                            )
                        } else if c.fields.is_empty() {
                            let ok = parser_pure(term_con(&[&c.name], sp), sp);
                            if opts.reject_unknown {
                                let check = term_app(
                                    term_var(&[JSON_GENERIC_ALIAS], "json-check-unknown-keys"),
                                    vec![
                                        term_list(vec![term_str(&opts.tag_field, sp)], sp),
                                        term_var(&[], "__obj"),
                                    ],
                                    sp,
                                );
                                parser_bind(check, Pat::Wild(sp), ok, sp)
                            } else {
                                ok
                            }
                        } else {
                            let contents_parser = term_app(
                                term_var(&[JSON_TYPES_ALIAS], "explicit-parse-field"),
                                vec![
                                    term_var(&[JSON_TYPES_ALIAS], "parser-pure"),
                                    term_var(&[], "__obj"),
                                    term_str(&opts.contents_field, sp),
                                ],
                                sp,
                            );
                            let parsed = parser_bind(
                                contents_parser,
                                pat_var("__cv", sp),
                                parse_ctor_payload_from_val(c, opts, term_var(&[], "__cv"), sp),
                                sp,
                            );
                            if opts.reject_unknown {
                                let check = term_app(
                                    term_var(&[JSON_GENERIC_ALIAS], "json-check-unknown-keys"),
                                    vec![
                                        term_list(
                                            vec![
                                                term_str(&opts.tag_field, sp),
                                                term_str(&opts.contents_field, sp),
                                            ],
                                            sp,
                                        ),
                                        term_var(&[], "__obj"),
                                    ],
                                    sp,
                                );
                                parser_bind(check, Pat::Wild(sp), parsed, sp)
                            } else {
                                parsed
                            }
                        };
                        (tag, arm)
                    })
                    .collect();
                let dispatch = tag_dispatch_chain("__tag", &shape.name, branches, sp);
                let tag_parse = term_app(
                    term_var(&[JSON_TYPES_ALIAS], "explicit-parse-field"),
                    vec![
                        term_var(&[JSON_TYPES_ALIAS], "parse-json"),
                        term_var(&[], "__obj"),
                        term_str(&opts.tag_field, sp),
                    ],
                    sp,
                );
                let inner = parser_bind(tag_parse, pat_var("__tag", sp), dispatch, sp);
                term_app(
                    term_var(&[JSON_TYPES_ALIAS], "with-object"),
                    vec![
                        term_str(&shape.name, sp),
                        term_lam(vec![pat_var("__obj", sp)], inner, sp),
                        term_var(&[], "__v"),
                    ],
                    sp,
                )
            }
            SumMode::Untagged => {
                let mut parsers = shape
                    .ctors
                    .iter()
                    .map(|c| parse_ctor_payload_from_val(c, opts, term_var(&[], "__v"), sp))
                    .collect::<Vec<_>>();
                let last = parsers.pop().unwrap();
                parsers.into_iter().rev().fold(last, |acc, p| {
                    term_app(
                        term_var(&[JSON_TYPES_ALIAS], "parser-alt"),
                        vec![p, acc],
                        sp,
                    )
                })
            }
            SumMode::ObjectWithSingleField => {
                let branches: Vec<(String, Term)> = shape
                    .ctors
                    .iter()
                    .map(|c| {
                        (
                            transform_ctor_tag(opts, &c.name),
                            parse_ctor_payload_from_val(c, opts, term_var(&[], "__val"), sp),
                        )
                    })
                    .collect();
                let dispatch = tag_dispatch_chain("__tag", &shape.name, branches, sp);
                let inner = Term::Case(
                    Box::new(term_app(
                        term_var(&[JSON_GENERIC_ALIAS], "json-single-field"),
                        vec![term_var(&[], "__obj")],
                        sp,
                    )),
                    vec![
                        mk_alt(
                            pat_con(
                                &["Some"],
                                vec![Pat::Tuple(
                                    vec![pat_var("__tag", sp), pat_var("__val", sp)],
                                    sp,
                                )],
                                sp,
                            ),
                            dispatch,
                            sp,
                        ),
                        mk_alt(
                            Pat::Wild(sp),
                            parser_fail(
                                term_str(
                                    format!("expected single-field JSON object for {}", shape.name),
                                    sp,
                                ),
                                sp,
                            ),
                            sp,
                        ),
                    ],
                    sp,
                );
                term_app(
                    term_var(&[JSON_TYPES_ALIAS], "with-object"),
                    vec![
                        term_str(&shape.name, sp),
                        term_lam(vec![pat_var("__obj", sp)], inner, sp),
                        term_var(&[], "__v"),
                    ],
                    sp,
                )
            }
            SumMode::TwoElemArray => {
                let branches: Vec<(String, Term)> = shape
                    .ctors
                    .iter()
                    .map(|c| {
                        (
                            transform_ctor_tag(opts, &c.name),
                            parse_ctor_payload_from_val(c, opts, term_var(&[], "__val"), sp),
                        )
                    })
                    .collect();
                let dispatch = tag_dispatch_chain("__tag", &shape.name, branches, sp);
                let arr_pat = pat_con(
                    &[JSON_TYPES_ALIAS, "ArrCons"],
                    vec![
                        pat_con(
                            &[JSON_TYPES_ALIAS, "VString"],
                            vec![pat_var("__tag", sp)],
                            sp,
                        ),
                        pat_con(
                            &[JSON_TYPES_ALIAS, "ArrCons"],
                            vec![
                                pat_var("__val", sp),
                                pat_con(&[JSON_TYPES_ALIAS, "ArrNil"], Vec::new(), sp),
                            ],
                            sp,
                        ),
                    ],
                    sp,
                );
                let inner = Term::Case(
                    Box::new(term_var(&[], "__arr")),
                    vec![
                        mk_alt(arr_pat, dispatch, sp),
                        mk_alt(
                            Pat::Wild(sp),
                            parser_fail(
                                term_str(
                                    format!("expected 2-element [tag, contents] JSON array for {}", shape.name),
                                    sp,
                                ),
                                sp,
                            ),
                            sp,
                        ),
                    ],
                    sp,
                );
                term_app(
                    term_var(&[JSON_TYPES_ALIAS], "with-array"),
                    vec![
                        term_str(&shape.name, sp),
                        term_lam(vec![pat_var("__arr", sp)], inner, sp),
                        term_var(&[], "__v"),
                    ],
                    sp,
                )
            }
        }
    };

    mk_inst(
        format!("FromJSON_{}", sanitize_ident(&shape.name)),
        shape.param_names(sp),
        mk_param_constraints(shape, &[JSON_TYPES_ALIAS, "FromJSON"], sp),
        con_path(&[JSON_TYPES_ALIAS, "FromJSON"], sp),
        shape.applied_type(sp),
        vec![mk_equation("parse-json", vec![pat_var("__v", sp)], body, sp)],
        sp,
    )
}

fn derive_anyclass(shape: &TypeShape, class_path: &ConPath) -> Decl {
    let sp = shape.span;
    let class_leaf = class_path
        .segments
        .last()
        .map(|n| n.text.as_str())
        .unwrap_or("Class");
    mk_inst(
        format!(
            "{}_{}",
            sanitize_ident(class_leaf),
            sanitize_ident(&shape.name)
        ),
        shape.param_names(sp),
        Vec::new(),
        class_path.clone(),
        shape.applied_type(sp),
        Vec::new(),
        sp,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeriveKind {
    Generic,
    ToJSON,
    FromJSON,
    Eq,
    Show,
    AnyClass,
}

fn classify_derive_class(path: &ConPath) -> DeriveKind {
    path.segments.last().map_or(DeriveKind::AnyClass, |s| derive_kind_named(&s.text))
}

fn derive_kind_named(class: &str) -> DeriveKind {
    match class {
        "Generic" => DeriveKind::Generic,
        "ToJSON" => DeriveKind::ToJSON,
        "FromJSON" => DeriveKind::FromJSON,
        "Eq" => DeriveKind::Eq,
        "Show" => DeriveKind::Show,
        _ => DeriveKind::AnyClass,
    }
}

/// Returns true if `class_path` names one of the built-in legacy derive
/// classes (`Eq`, `Show`, `Generic`, `ToJSON`, `FromJSON`) eligible for
/// fallback expansion when no relational deriver is registered.
pub fn is_legacy_builtin_derive(class_path: &ConPath) -> bool {
    !matches!(classify_derive_class(class_path), DeriveKind::AnyClass)
}

/// Legacy single-declaration derive fallback for M1.3b when NO relational
/// deriver is registered for `class_path` (scheduled for retirement in M1.3d).
/// Returns `Ok(None)` for non-builtin classes (`DeriveKind::AnyClass`).
pub fn expand_single_data_derive_fallback(
    module_name: &str,
    data: &DataDecl,
    attrs: &[Attribute],
    class_path: &ConPath,
    span: Span,
) -> Result<Option<(Vec<Decl>, Vec<Decl>)>> {
    let kind = classify_derive_class(class_path);
    if matches!(kind, DeriveKind::AnyClass) {
        return Ok(None);
    }
    let is_newtype = has_repr_transparent(attrs);
    let mut json_opts = JsonDeriveOptions::default();
    for attr in attrs {
        if attr.name() == "json" {
            parse_json_attr(attr, &mut json_opts)?;
        }
    }
    let shape = shape_from_data(data, is_newtype)?;
    let mut decls = Vec::new();
    let imports = derive_kind_imports(kind)
        .iter()
        .filter(|(path, _)| path.join("/") != module_name)
        .map(|(path, alias)| mk_import(path, alias, span))
        .collect();
    match kind {
        DeriveKind::Generic => decls.push(derive_generic(module_name, &shape)),
        DeriveKind::ToJSON => decls.push(derive_to_json(&shape, &json_opts)),
        DeriveKind::FromJSON => decls.push(derive_from_json(&shape, &json_opts)),
        DeriveKind::Eq => decls.push(derive_eq(&shape)),
        DeriveKind::Show => decls.push(derive_show(&shape)),
        DeriveKind::AnyClass => unreachable!(),
    }
    Ok(Some((decls, imports)))
}

type DeriveImport = (&'static [&'static str], &'static str);

/// The modules a built-in deriver's declarations import, with the alias
/// each is read under.
fn derive_kind_imports(kind: DeriveKind) -> &'static [DeriveImport] {
    const GENERIC: &[DeriveImport] = &[(&["data", "generic"], GENERIC_ALIAS)];
    const TO_JSON: &[DeriveImport] = &[
        (&["text", "json", "types"], JSON_TYPES_ALIAS),
        (&["text", "json", "generic"], JSON_GENERIC_ALIAS),
    ];
    const FROM_JSON: &[DeriveImport] = &[
        (&["text", "json", "types"], JSON_TYPES_ALIAS),
        (&["text", "json", "generic"], JSON_GENERIC_ALIAS),
        (&["data", "string"], STRING_ALIAS),
    ];
    const SHOW: &[DeriveImport] = &[(&["text", "show"], SHOW_ALIAS), (&["data", "string"], STRING_ALIAS)];
    match kind {
        DeriveKind::Generic => GENERIC,
        DeriveKind::ToJSON => TO_JSON,
        DeriveKind::FromJSON => FROM_JSON,
        DeriveKind::Show => SHOW,
        DeriveKind::Eq | DeriveKind::AnyClass => &[],
    }
}

/// The modules the built-in deriver for the class named `class` (its
/// last path segment) imports into the deriving module, so a loader
/// resolves them like the module's own imports before the deriver runs.
pub fn builtin_derive_modules(class: &str) -> impl Iterator<Item = String> {
    derive_kind_imports(derive_kind_named(class)).iter().map(|(path, _)| path.join("/"))
}

/// Expand all `deriving (...)`, `#[derive(...)]`, and `#[json(...)]` clauses
/// on `data` and `record` declarations into direct O(N) flat `implicit instance`
/// declarations.
pub fn expand_deriving(module_name: &str, decls: Vec<Decl>) -> Result<Vec<Decl>> {
    let mut need_generic_import = false;
    let mut need_json_import = false;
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
        let mut json_opts = JsonDeriveOptions::default();
        let mut json_attr_span: Option<Span> = None;
        let mut kept_attrs: Vec<Attribute> = Vec::new();
        let mut is_newtype = false;

        if let Some(attrs) = attrs_opt {
            is_newtype = has_repr_transparent(&attrs);
            for attr in attrs {
                if attr.name() == "derive" {
                    derive_list.extend(parse_derive_attr_classes(&attr)?);
                } else if attr.name() == "json" {
                    json_attr_span = Some(attr.span);
                    parse_json_attr(&attr, &mut json_opts)?;
                } else {
                    kept_attrs.push(attr);
                }
            }
        }

        let (rebuilt_inner, shape_opt) = match inner {
            Decl::Data(mut d) => {
                derive_list.extend(std::mem::take(&mut d.deriving).into_iter().map(|di| di.class));
                let shape = if !derive_list.is_empty() {
                    Some(shape_from_data(&d, is_newtype)?)
                } else {
                    None
                };
                (Decl::Data(d), shape)
            }
            other => {
                if !derive_list.is_empty() {
                    return Err(Error::at(
                        derive_list[0].span(),
                        "`#[derive(...)]` is only supported on `data` declarations",
                    ));
                }
                if let Some(sp) = json_attr_span {
                    return Err(Error::at(
                        sp,
                        "`#[json(...)]` is only supported on `data` declarations",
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

        for path in derive_list {
            match classify_derive_class(&path) {
                DeriveKind::Generic => {
                    if module_name != "data/generic" {
                        need_generic_import = true;
                    }
                    out.push(derive_generic(module_name, &shape));
                }
                DeriveKind::ToJSON => {
                    need_json_import = true;
                    out.push(derive_to_json(&shape, &json_opts));
                }
                DeriveKind::FromJSON => {
                    need_json_import = true;
                    need_string_import = true;
                    out.push(derive_from_json(&shape, &json_opts));
                }
                DeriveKind::Eq => {
                    out.push(derive_eq(&shape));
                }
                DeriveKind::Show => {
                    need_show_import = true;
                    need_string_import = true;
                    out.push(derive_show(&shape));
                }
                DeriveKind::AnyClass => {
                    out.push(derive_anyclass(&shape, &path));
                }
            }
        }
    }

    if let Some(sp) = first_span {
        let mut injected = Vec::new();
        if need_generic_import {
            injected.push(mk_import(&["data", "generic"], GENERIC_ALIAS, sp));
        }
        if need_json_import {
            injected.push(mk_import(&["text", "json", "types"], JSON_TYPES_ALIAS, sp));
            injected.push(mk_import(&["text", "json", "generic"], JSON_GENERIC_ALIAS, sp));
        }
        if need_show_import {
            injected.push(mk_import(&["text", "show"], SHOW_ALIAS, sp));
        }
        if need_string_import {
            injected.push(mk_import(&["data", "string"], STRING_ALIAS, sp));
        }
        if !injected.is_empty() {
            injected.extend(out);
            return Ok(injected);
        }
    }

    Ok(out)
}
