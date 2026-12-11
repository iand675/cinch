//! `TypeExpr`, a Cinch type as data (relational metaprogramming
//! specification sections 2.4 and 3.1).
//!
//! One value form serves every producer and consumer: `quote-type { T }`
//! and the staging builders make one, reflection tables (`meta/fields`,
//! `meta/ctors`, `meta/elab-info`, ...) hold one, sink columns
//! (`compiler/ProofObligation.prop`, `compiler/OpenVariant.arg_types`)
//! take one, and a `$(e)` splice in a type position accepts one.
//!
//! The value is canonical text: the spelling `Ty`'s `Display` gives a
//! checked type, which is what every reflection table already stores. A
//! nominal reference is written by its identity (`data/string.String`,
//! `Main.Point`), a built-in by its bare name (`Int`), a function type in
//! parentheses (`(Int -> Int)`). The text carries no spans and no
//! hygiene renaming, so `Eq` and `Ord` on it are deterministic and two
//! spellings of the same type compare equal wherever they came from.
//! Relational columns store it unchanged, so a quoted type written into a
//! table and read back is the value the rule built.
//!
//! [`render`] produces the text from a quotation's resolved syntax tree;
//! [`read`] turns it back into a syntax tree whose identity-spelled
//! references are already resolved, so a spliced type means what it
//! meant where it was made, whatever the receiving module imports. There
//! is no `String -> TypeExpr` builder in the language: text becomes a
//! `TypeExpr` only through a quotation or the compiler.
//!
//! Two identities have no source spelling, because they exist only while
//! one compilation builds code: the private member of a declaration group
//! a quotation made (`Name::declaration_binding`), and a reference captured
//! with its source scope (`Syntax.captureType`, `Name::scoped_reference`).
//! The text names each by a handle, `⟪member K Choice⟫` or
//! `⟪scope K Private⟫`, which no source can spell and which [`read`]
//! restores to that same binding or scope. A handle is the identity, not
//! the spelling: the same member or scope always gets the same handle, so
//! two quotations of it compare equal, and two members that happen to
//! share a name (two expansions of one template) stay apart, as their
//! declarations do.
//!
//! The handles belong to one compilation ([`Handles`], held by the meta
//! state beside the other syntax payloads), and a handle's key comes from
//! the identity, not from when it was first rendered: a captured scope is
//! keyed by a hash of its contents (origin, spelling, candidates), and a
//! group member by the module whose template made it and the source
//! position of that template declaration, so templates in different files
//! never share a key. Only identities that share a key (two expansions of
//! one template, two scopes differing only in dictionary bindings) add an
//! ordinal, in the order the compilation's rules made them. A handle means
//! nothing outside its compilation, so a table holding one cannot be
//! written into an interface or cache ([`refuse_handles`]).

use crate::ast::{self, ConPath, LocalBinding, Name, Oblig, RefKind, ScopedReference, Span, Type};
use crate::meta_tables::MetaValue;
use crate::parser::FixityTable;
use crate::{Error, Result};

/// The identities one compilation's `TypeExpr` texts refer to by handle.
#[derive(Clone, Debug, Default)]
#[derive(crate::Snap)]
pub struct Handles {
    members: Vec<(String, LocalBinding)>,
    /// The module whose template made each group member (`note_group`).
    homes: Vec<(LocalBinding, String)>,
    scopes: Vec<(String, ScopedReference)>,
}

/// The key of `identity` under `base`: `base` itself for the first
/// identity with that base, `base/k` for the k-th after it.
fn keyed<T>(table: &mut Vec<(String, T)>, base: String, identity: &T, same: impl Fn(&T, &T) -> bool) -> String
where
    T: Clone,
{
    if let Some((key, _)) = table.iter().find(|(_, t)| same(t, identity)) {
        return key.clone();
    }
    let prefix = format!("{base}/");
    let k = table.iter().filter(|(key, _)| *key == base || key.starts_with(&prefix)).count();
    let key = if k == 0 { base } else { format!("{base}/{k}") };
    table.push((key.clone(), identity.clone()));
    key
}

impl Handles {
    /// Record the module whose template made a declaration group, for the
    /// handles of its members.
    pub(crate) fn note_group(&mut self, decls: &[ast::Decl], module: &str) {
        for (_, name) in crate::syntax::declarations::group_members(decls) {
            if let Some(binding) = name.declaration_binding() {
                if !self.homes.iter().any(|(b, _)| b == binding) {
                    self.homes.push((binding.clone(), module.to_string()));
                }
            }
        }
    }

    fn member(&mut self, binding: &LocalBinding, text: &str, span: Span, render_home: &str) -> String {
        let home = self.homes.iter().find(|(b, _)| b == binding).map_or(render_home, |(_, m)| m.as_str()).to_string();
        let key = keyed(&mut self.members, format!("{home}@{}:{}", span.line(), span.col()), binding, |a, b| a == b);
        format!("⟪member {key} {}⟫", source_name(text))
    }

    fn scope(&mut self, scope: &ScopedReference, text: &str) -> String {
        let base = format!("{:016x}", crate::meta_tables::meta_hash_64(format!("{scope:?}").as_bytes()));
        let key = keyed(&mut self.scopes, base, scope, |a, b| a == b);
        format!("⟪scope {key} {}⟫", source_name(text))
    }
}

/// Refuse tables that would carry a handle out of its compilation: a
/// package interface, snapshot or cache could not read it back.
pub(crate) fn refuse_handles(tables: &std::collections::HashMap<String, Vec<Vec<MetaValue>>>) -> Result<()> {
    #[crate::grows_stack]
    fn handle_in(v: &MetaValue) -> Option<&str> {
        match v {
            MetaValue::TypeExpr(s) if s.contains('⟪') => Some(s.as_str()),
            MetaValue::Option(Some(x)) => handle_in(x),
            MetaValue::List(xs) | MetaValue::Set(xs) | MetaValue::Tuple(xs) => xs.iter().find_map(handle_in),
            MetaValue::Map(kvs) => kvs.iter().find_map(|(k, v)| handle_in(k).or_else(|| handle_in(v))),
            MetaValue::Record { fields } => fields.iter().find_map(|(_, v)| handle_in(v)),
            MetaValue::Adt { fields, .. } => fields.iter().find_map(handle_in),
            _ => None,
        }
    }
    let mut names: Vec<&String> = tables.keys().collect();
    names.sort();
    for name in names {
        if let Some(text) = tables[name].iter().flatten().find_map(handle_in) {
            return Err(Error::plain(format!(
                "table `{name}` holds the type `{text}`, which names a generated declaration-group member or captured scope; that identity exists only while this compilation builds code, so the row cannot be written into a package interface or cache"
            )));
        }
    }
    Ok(())
}

/// A handle's name restored: the identity it stands for, spelled as it was.
enum Restored {
    Member(LocalBinding, String),
    Scope(ScopedReference, String),
}

impl Restored {
    fn name(&self, span: Span) -> Name {
        match self {
            Restored::Member(binding, text) => Name::new(text.clone(), span).with_declaration_binding(binding.clone()),
            Restored::Scope(scope, text) => Name::with_scoped_reference(text.clone(), span, scope.clone()),
        }
    }
}

/// The text with each handle replaced by a placeholder name that occurs
/// nowhere else in it, and what each placeholder restores.
fn take_handles(text: &str, span: Span, handles: &Handles) -> Result<(String, Vec<(String, Restored)>)> {
    let mut out = String::with_capacity(text.len());
    let mut restored = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('⟪') {
        out.push_str(&rest[..start]);
        let after = &rest[start + '⟪'.len_utf8()..];
        let end = after.find('⟫').ok_or_else(|| Error::at(span, format!("type `{text}` has an unclosed handle")))?;
        let mut parts = after[..end].splitn(3, ' ');
        let (kind, key, spelled) = (parts.next(), parts.next(), parts.next());
        let item = match (kind, key, spelled) {
            (Some("member"), Some(key), Some(s)) => handles.members.iter().find(|(k, _)| k == key)
                .map(|(_, b)| Restored::Member(b.clone(), s.to_string())),
            (Some("scope"), Some(key), Some(s)) => handles.scopes.iter().find(|(k, _)| k == key)
                .map(|(_, r)| Restored::Scope(r.clone(), s.to_string())),
            _ => None,
        };
        let item = item.ok_or_else(|| Error::at(span, format!("type `{text}` names an identity this compilation did not make")))?;
        let spelled = spelled.unwrap_or_default();
        let mut salt = restored.len();
        let placeholder = loop {
            let p = if spelled.starts_with(|c: char| c.is_uppercase()) { format!("Handle{salt}q") } else { format!("handle{salt}q") };
            if !text.contains(&p) && restored.iter().all(|(q, _)| *q != p) {
                break p;
            }
            salt += 1;
        };
        out.push_str(&placeholder);
        restored.push((placeholder, item));
        rest = &after[end + '⟫'.len_utf8()..];
    }
    out.push_str(rest);
    Ok((out, restored))
}

/// The text being written, and the compilation's handles it may add to.
struct Writer<'a> {
    text: String,
    handles: &'a mut Handles,
    /// The module rendering, the home of a member no template recorded.
    home: &'a str,
}

impl Writer<'_> {
    fn push(&mut self, c: char) {
        self.text.push(c);
    }

    fn push_str(&mut self, s: &str) {
        self.text.push_str(s);
    }

    /// A reference as an identity when the quotation resolved it, by
    /// handle when the identity has no spelling, otherwise as written. The
    /// order is the one type lookup applies (`Checker::lookup_type_path`).
    fn reference(&mut self, path: &ConPath) {
        let Some(last) = path.segments.last() else { return };
        let text = if let Some(binding) = last.declaration_binding() {
            self.handles.member(binding, &last.text, last.span, self.home)
        } else if let Some(binding) = last.resolved_binding() {
            identity(binding.module(), binding.name())
        } else if let Some(scope) = last.scoped_reference() {
            self.handles.scope(scope, &last.text)
        } else if path.segments.len() == 1 {
            source_name(&last.text).to_string()
        } else {
            let module: Vec<&str> = path.segments[..path.segments.len() - 1].iter().map(|s| s.text.as_str()).collect();
            identity(&module.join("/"), &last.text)
        };
        self.text.push_str(&text);
    }

    fn variable(&mut self, name: &Name) {
        let text = if let Some(binding) = name.declaration_binding() {
            self.handles.member(binding, &name.text, name.span, self.home)
        } else {
            match name.resolved_binding() {
                Some(binding) if binding.module() != "<builtin>" => format!("{}/{}", binding.module(), binding.name()),
                Some(binding) => binding.name().to_string(),
                None => match name.scoped_reference() {
                    Some(scope) => self.handles.scope(scope, &name.text),
                    None => source_name(&name.text).to_string(),
                },
            }
        };
        self.text.push_str(&text);
    }
}

/// The canonical text of a resolved type tree.
pub(crate) fn render(ty: &Type, handles: &mut Handles, home: &str) -> Result<String> {
    let mut out = Writer { text: String::new(), handles, home };
    write_type(ty, &mut out)?;
    Ok(out.text)
}

/// The syntax tree of canonical text. Every node carries `span` (the
/// splice or sink row that asked for it), every identity-spelled
/// reference is bound to its declaration, and every handle to the
/// identity it names.
pub(crate) fn read(text: &str, fix: &FixityTable, span: Span, handles: &Handles) -> Result<Type> {
    let (source, restored) = take_handles(text, span, handles)?;
    let mut tokens = crate::lexer::lex(&slash_identities(&source))?;
    for token in &mut tokens {
        token.span = span;
    }
    let mut ty = crate::parser::parse_type_tokens(&tokens, fix)
        .map_err(|e| Error::at(span, format!("type `{text}` cannot be read back as a type: {}", e.message)))?;
    bind_identities(&mut ty, &restored);
    Ok(ty)
}

/// A `TypeExpr` value in the compile-time interpreter: the `data/reflect`
/// handle over its text, as reflection hands it to Cinch code.
pub(crate) fn value(text: String) -> crate::core::Value {
    crate::core::Value::Adt { ctor: crate::known::TYPE_EXPR.to_string(), tag: 0, fields: vec![crate::core::Value::Str(text)] }
}

/// The text of a `TypeExpr` value. Cinch string code may hold the text as
/// the `StrBuf` block over its UTF-8 bytes instead of interpreter text.
pub(crate) fn text_of(v: &crate::core::Value) -> Option<String> {
    use crate::core::Value;
    let Value::Adt { ctor, fields, .. } = v else { return None };
    if ctor != crate::known::TYPE_EXPR {
        return None;
    }
    match fields.first()? {
        Value::Str(s) => Some(s.clone()),
        Value::Bytes(bytes) => Some(String::from_utf8_lossy(&bytes.borrow()).into_owned()),
        Value::Adt { fields, .. } => match fields.first()? {
            Value::Bytes(bytes) => Some(String::from_utf8_lossy(&bytes.borrow()).into_owned()),
            _ => None,
        },
        _ => None,
    }
}

/// A hygiene-renamed binder (`a$3`) is written as its source name, so the
/// text does not depend on how many names a quotation's construction made.
fn source_name(text: &str) -> &str {
    match text.rsplit_once('$') {
        Some((base, suffix)) if !base.is_empty() && !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => text,
    }
}

fn identity(module: &str, member: &str) -> String {
    if module == "<builtin>" || module.is_empty() {
        member.to_string()
    } else {
        format!("{module}.{member}")
    }
}

fn is_operator(text: &str) -> bool {
    !text.is_empty() && !text.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '\'')
}

/// Whether a type written as an application argument needs parentheses:
/// an application does, and so does anything that does not delimit itself.
fn needs_parens(ty: &Type) -> bool {
    matches!(ty, Type::App(..) | Type::Comp(..) | Type::Proj(..))
}

#[crate::grows_stack]
fn write_argument(ty: &Type, out: &mut Writer<'_>) -> Result<()> {
    if needs_parens(ty) {
        out.push('(');
        write_type(ty, out)?;
        out.push(')');
        Ok(())
    } else {
        write_type(ty, out)
    }
}

fn write_mult(mult: &Option<Box<Name>>, out: &mut Writer<'_>) {
    if let Some(m) = mult {
        out.push(' ');
        out.push_str(&m.text);
    }
}

#[crate::grows_stack]
fn write_row(row: &ast::EffectRow, out: &mut Writer<'_>) -> Result<()> {
    out.push('[');
    for (i, (label, args)) in row.labels.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.reference(label);
        if let Some(Some(ty)) = row.label_tys.get(i) {
            out.push(' ');
            write_argument(ty, out)?;
        } else {
            for a in args {
                out.push(' ');
                out.push_str(source_name(&a.text));
            }
        }
    }
    if let Some(tail) = &row.tail {
        if !row.labels.is_empty() {
            out.push_str(", ");
        }
        out.push_str("..");
        out.push_str(source_name(&tail.text));
    }
    out.push(']');
    Ok(())
}

#[crate::grows_stack]
fn write_type(ty: &Type, out: &mut Writer<'_>) -> Result<()> {
    match ty {
        Type::Elaborated(scheme, _) => out.push_str(&scheme.ty.to_string()),
        Type::IndexOperand(value, _, _) => out.push_str(&value.to_string()),
        Type::IndexAnnotated(value, annotation, _) => {
            out.push('(');
            write_type(value, out)?;
            out.push_str(": ");
            write_type(annotation, out)?;
            out.push(')');
        }
        Type::Con(path, _) => out.reference(path),
        Type::Var(name, _) => out.variable(name),
        Type::App(..) => {
            let mut args = Vec::new();
            let mut head = ty;
            while let Type::App(f, a, _) = head {
                args.push(a.as_ref());
                head = f;
            }
            args.reverse();
            if let (Type::Var(op, _), [left, right]) = (head, args.as_slice()) {
                if is_operator(&op.text) {
                    out.push('(');
                    write_argument(left, out)?;
                    out.push(' ');
                    out.push_str(&op.text);
                    out.push(' ');
                    write_argument(right, out)?;
                    out.push(')');
                    return Ok(());
                }
            }
            match head {
                Type::Var(op, _) if is_operator(&op.text) => {
                    out.push('(');
                    out.push_str(&op.text);
                    out.push(')');
                }
                _ => write_argument(head, out)?,
            }
            for a in args {
                out.push(' ');
                write_argument(a, out)?;
            }
        }
        Type::Comp(row, body, _) => {
            write_row(row, out)?;
            out.push(' ');
            write_argument(body, out)?;
        }
        Type::Fun { arg, mult, res, .. } => {
            out.push('(');
            write_argument(arg, out)?;
            write_mult(mult, out);
            out.push_str(" -> ");
            write_type(res, out)?;
            out.push(')');
        }
        Type::Forall(binders, body, _) => {
            out.push_str("(forall");
            for b in binders {
                out.push(' ');
                let name = source_name(&b.name.text);
                match (&b.ann, b.is_inferred()) {
                    (Some(ann), true) => {
                        out.push('{');
                        out.push_str(name);
                        out.push_str(": ");
                        write_type(ann, out)?;
                        out.push('}');
                    }
                    (Some(ann), false) => {
                        out.push('(');
                        out.push_str(name);
                        out.push_str(": ");
                        write_type(ann, out)?;
                        out.push(')');
                    }
                    (None, true) => {
                        out.push('{');
                        out.push_str(name);
                        out.push('}');
                    }
                    (None, false) => out.push_str(name),
                }
            }
            out.push_str(". ");
            write_type(body, out)?;
            out.push(')');
        }
        Type::Constraint(obligations, body, _) => {
            out.push_str("((");
            for (i, o) in obligations.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                match o {
                    Oblig::Class(c) => {
                        if let Some(n) = &c.name {
                            out.push_str(source_name(&n.text));
                            out.push_str(": ");
                        }
                        out.reference(&c.class);
                        for a in &c.args {
                            out.push(' ');
                            write_argument(a, out)?;
                        }
                    }
                    Oblig::Pred(t) => write_type(t, out)?,
                    Oblig::Preserves { method, pred, .. } => {
                        out.push_str("Preserves (");
                        out.push_str(&method.text);
                        out.push_str(") ");
                        write_argument(pred, out)?;
                    }
                    Oblig::Splice(_, span) => return Err(unsubstituted(*span)),
                }
            }
            out.push_str(") => ");
            write_type(body, out)?;
            out.push(')');
        }
        Type::SpliceConstraint(_, _, span) | Type::Splice(_, span) => return Err(unsubstituted(*span)),
        Type::DepFun(name, dom, mult, cod, _) => {
            out.push_str("((");
            out.push_str(source_name(&name.text));
            out.push_str(": ");
            write_type(dom, out)?;
            out.push(')');
            write_mult(mult, out);
            out.push_str(" -> ");
            write_type(cod, out)?;
            out.push(')');
        }
        Type::Refine { binder, base, pred, .. } => {
            out.push_str("{ ");
            out.push_str(source_name(&binder.text));
            out.push_str(": ");
            write_type(base, out)?;
            out.push_str(" | ");
            write_type(pred, out)?;
            out.push_str(" }");
        }
        Type::Sigma(name, dom, cod, _) | Type::Exists(name, dom, cod, _) => {
            out.push_str(if matches!(ty, Type::Sigma(..)) { "(Sigma (" } else { "(exists (" });
            out.push_str(source_name(&name.text));
            out.push_str(": ");
            write_type(dom, out)?;
            out.push_str("). ");
            write_type(cod, out)?;
            out.push(')');
        }
        Type::Lam(name, body, _) => {
            out.push_str("(\\");
            out.push_str(source_name(&name.text));
            out.push_str(" -> ");
            write_type(body, out)?;
            out.push(')');
        }
        Type::Unit(_) => out.push_str("Unit"),
        Type::Tuple(items, _) | Type::List(items, _) => {
            let (open, close) = if matches!(ty, Type::Tuple(..)) { ('(', ')') } else { ('[', ']') };
            out.push(open);
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_type(item, out)?;
            }
            out.push(close);
        }
        Type::Infix(items, ops, _) => {
            out.push('(');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                    out.push_str(&ops[i - 1].text);
                    out.push(' ');
                }
                write_argument(item, out)?;
            }
            out.push(')');
        }
        Type::Num(n, _) => out.push_str(n),
        Type::StrLit(s, _) => out.push_str(&format!("{s:?}")),
        Type::Via(inner, inst, _) => {
            out.push('(');
            write_argument(inner, out)?;
            out.push_str(" via ");
            out.push_str(&inst.parts().join("/"));
            out.push(')');
        }
        Type::Proj(inner, field, _) => {
            write_argument(inner, out)?;
            out.push('.');
            out.push_str(&field.text);
        }
    }
    Ok(())
}

fn unsubstituted(span: Span) -> Error {
    Error::at(span, "a type with an unfilled `$(...)` splice is not a `TypeExpr`")
}

/// Identity spellings (`data/core.List`) as surface paths
/// (`data/core/List`): a `.` between a name character and an upper-case
/// letter separates a module from the type it declares. A binder dot
/// (`forall a. T`) is followed by a space and a projection by a lower-case
/// field, so neither changes.
fn slash_identities(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    for (i, c) in text.char_indices() {
        let joins = c == '.'
            && i > 0
            && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_')
            && bytes.get(i + 1).is_some_and(u8::is_ascii_uppercase);
        out.push(if joins { '/' } else { c });
    }
    out
}

/// A reference in canonical text names its declaration. A handle's
/// placeholder becomes the identity it names; a qualified path becomes
/// the member's name bound to that module, as a quotation's
/// definition-site resolution leaves it.
fn bind_path(path: &mut ConPath, kind: RefKind, restored: &[(String, Restored)]) {
    if let [only] = path.segments.as_slice() {
        if let Some((_, r)) = restored.iter().find(|(p, _)| *p == only.text) {
            path.segments = vec![r.name(only.span)];
        }
        return;
    }
    let member = path.segments.pop().expect("a qualified path has a member");
    let module: Vec<&str> = path.segments.iter().map(|s| s.text.as_str()).collect();
    let name = Name::new(member.text.clone(), member.span);
    name.record_binding(kind, &module.join("/"), &member.text);
    path.segments = vec![name];
}

#[crate::grows_stack]
fn bind_identities(ty: &mut Type, restored: &[(String, Restored)]) {
    match ty {
        Type::Con(path, _) => bind_path(path, RefKind::Type, restored),
        Type::Var(name, _) => {
            if let Some((_, r)) = restored.iter().find(|(p, _)| *p == name.text) {
                *name = r.name(name.span);
            }
        }
        Type::App(a, b, _) | Type::IndexAnnotated(a, b, _) => {
            bind_identities(a, restored);
            bind_identities(b, restored);
        }
        Type::Comp(row, body, _) => {
            for (label, _) in &mut row.labels {
                bind_path(label, RefKind::Effect, restored);
            }
            for t in row.label_tys.iter_mut().flatten() {
                bind_identities(t, restored);
            }
            bind_identities(body, restored);
        }
        Type::Fun { arg, res, .. } => {
            bind_identities(arg, restored);
            bind_identities(res, restored);
        }
        Type::Forall(binders, body, _) => {
            for b in binders {
                if let Some(ann) = &mut b.ann {
                    bind_identities(ann, restored);
                }
            }
            bind_identities(body, restored);
        }
        Type::Constraint(obligations, body, _) => {
            for o in obligations {
                match o {
                    Oblig::Class(c) => {
                        bind_path(&mut c.class, RefKind::Type, restored);
                        for a in &mut c.args {
                            bind_identities(a, restored);
                        }
                    }
                    Oblig::Pred(t) | Oblig::Preserves { pred: t, .. } => bind_identities(t, restored),
                    Oblig::Splice(..) => {}
                }
            }
            bind_identities(body, restored);
        }
        Type::DepFun(_, a, _, b, _) | Type::Sigma(_, a, b, _) | Type::Exists(_, a, b, _) => {
            bind_identities(a, restored);
            bind_identities(b, restored);
        }
        Type::Refine { base, pred, .. } => {
            bind_identities(base, restored);
            bind_identities(pred, restored);
        }
        Type::Lam(_, body, _) | Type::Via(body, _, _) | Type::Proj(body, _, _) => bind_identities(body, restored),
        Type::Tuple(items, _) | Type::List(items, _) | Type::Infix(items, _, _) => {
            for item in items {
                bind_identities(item, restored);
            }
        }
        Type::SpliceConstraint(_, body, _) => bind_identities(body, restored),
        Type::Elaborated(..)
        | Type::IndexOperand(..)
        | Type::Splice(..)
        | Type::Unit(_)
        | Type::Num(..)
        | Type::StrLit(..) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A generated group's member that shares its name with a declaration
    /// of the receiving module: the text keeps the group member's identity,
    /// so the type read back names the member, and the receiving module's
    /// `Choice`, written beside it, stays an ordinary reference.
    #[test]
    fn a_group_member_keeps_its_identity_beside_a_same_named_declaration() {
        let span = Span::new(1, 1);
        let member = LocalBinding::fresh();
        let owned = Name::new("Choice", span).with_declaration_binding(member.clone());
        let ty = Type::App(
            Box::new(Type::Con(ConPath { segments: vec![owned] }, span)),
            Box::new(Type::Con(ConPath { segments: vec![Name::new("Choice", span)] }, span)),
            span,
        );
        let mut handles = Handles::default();
        let text = render(&ty, &mut handles, "Main").unwrap();
        assert_eq!(text, render(&ty, &mut handles, "Main").unwrap(), "one member renders one way");
        let Type::App(head, arg, _) = read(&text, &FixityTable::new(), span, &handles).unwrap() else {
            panic!("an application reads back as one: {text}");
        };
        let (Type::Con(head, _), Type::Con(arg, _)) = (*head, *arg) else { panic!("{text}") };
        assert_eq!(head.segments[0].declaration_binding(), Some(&member), "{text}");
        assert_eq!(head.segments[0].text, "Choice");
        assert!(arg.segments[0].declaration_binding().is_none() && arg.segments[0].text == "Choice", "{text}");

        let other = Name::new("Choice", span).with_declaration_binding(LocalBinding::fresh());
        let other_text = render(&Type::Con(ConPath { segments: vec![other] }, span), &mut handles, "Main").unwrap();
        assert_ne!(
            other_text,
            render(&Type::Con(ConPath { segments: vec![Name::new("Choice", span).with_declaration_binding(member)] }, span), &mut handles, "Main").unwrap(),
            "two groups' same-named members are different declarations"
        );

        // The handle belongs to this compilation: another cannot read it,
        // and no table holding it can be written into an interface.
        assert!(read(&text, &FixityTable::new(), span, &Handles::default()).is_err(), "{text}");
        let tables = std::collections::HashMap::from([("user/Main/T".to_string(), vec![vec![MetaValue::TypeExpr(text.clone())]])]);
        assert!(refuse_handles(&tables).is_err(), "{text}");
        let plain = std::collections::HashMap::from([("user/Main/T".to_string(), vec![vec![MetaValue::TypeExpr("Main.Choice".into())]])]);
        assert!(refuse_handles(&plain).is_ok());
    }
}
