//! Closed-type specializations need more than the class vector in an
//! optimization template. Retain the checked field types, dictionary choices
//! and effect arguments, before lowering erases them. Never export inference
//! variables, checker-local IDs, source spans or unresolved dictionaries.
use super::*;
use crate::interface::{iface_json_to_serde_json, serde_json_to_iface_json, JsonValue as J};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type WireResult<T> = std::result::Result<T, String>;

#[derive(Serialize, Deserialize)]
enum Type {
    Int, Nat, Bool, Unit, Bytes, Sym, Prim(Scalar), Param(String), Region(String),
    Adt(String, Vec<Type>), Tuple(Vec<Type>), App(Box<Type>, Vec<Type>),
    Fun(Box<Type>, Mult, Row, Box<Type>), Thunk(Row, Box<Type>), Row(Row),
    Ref(String, Box<Type>), Mut(String, Box<Type>),
}

#[derive(Serialize, Deserialize)]
struct Row(Vec<Label>, Option<String>);

#[derive(Serialize, Deserialize)]
struct Label(String, Option<String>, Option<Box<Type>>);

impl Label {
    fn encode(l: &EffLabel) -> WireResult<Self> {
        Ok(Self(l.head.to_string(), l.arg.as_ref().map(ToString::to_string),
            l.ty_arg.as_deref().map(Type::boxed).transpose()?))
    }
    fn decode(self) -> EffLabel {
        EffLabel { head: self.0.into(), arg: self.1.map(Into::into), ty_arg: self.2.map(Type::unbox) }
    }
}

impl Row {
    fn encode(row: &EffRow) -> WireResult<Self> {
        let tail = match &row.tail {
            RowTail::Closed => None,
            RowTail::Rigid(name) => Some(name.to_string()),
            RowTail::Meta(_) => return Err("unresolved effect row".into()),
        };
        Ok(Self(row.labels.iter().map(Label::encode).collect::<WireResult<_>>()?, tail))
    }
    fn decode(self) -> EffRow {
        EffRow { labels: self.0.into_iter().map(Label::decode).collect(),
            tail: self.1.map_or(RowTail::Closed, |s| RowTail::Rigid(s.into())) }
    }
}

impl Type {
    fn boxed(t: &Ty) -> WireResult<Box<Self>> { Self::encode(t).map(Box::new) }
    fn unbox(t: Box<Self>) -> Box<Ty> { Box::new(t.decode()) }
    fn many(ts: &[Ty]) -> WireResult<Vec<Self>> { ts.iter().map(Self::encode).collect() }
    fn types(ts: Vec<Self>) -> Vec<Ty> { ts.into_iter().map(Self::decode).collect() }

    #[crate::grows_stack]
    fn encode(ty: &Ty) -> WireResult<Self> {
        Ok(match ty {
            Ty::Int => Self::Int, Ty::Nat => Self::Nat, Ty::Bool => Self::Bool,
            Ty::Unit => Self::Unit, Ty::Bytes => Self::Bytes, Ty::Sym => Self::Sym,
            Ty::Prim(s) => Self::Prim(*s), Ty::Param(p) => Self::Param(p.to_string()),
            Ty::Region(r) => Self::Region(r.to_string()),
            Ty::Adt(n, ts) => Self::Adt(n.to_string(), Self::many(ts)?),
            Ty::Tuple(ts) => Self::Tuple(Self::many(ts)?),
            Ty::App(f, ts) => Self::App(Self::boxed(f)?, Self::many(ts)?),
            Ty::Fun(a, m, e, r) => Self::Fun(Self::boxed(a)?, *m, Row::encode(e)?, Self::boxed(r)?),
            Ty::Thunk { eff, inner } => Self::Thunk(Row::encode(eff)?, Self::boxed(inner)?),
            Ty::Row(e) => Self::Row(Row::encode(e)?),
            Ty::Ref(r, t) => Self::Ref(r.to_string(), Self::boxed(t)?),
            Ty::Mut(r, t) => Self::Mut(r.to_string(), Self::boxed(t)?),
            _ => return Err(format!("unsupported specialization type {ty}")),
        })
    }

    #[crate::grows_stack]
    fn decode(self) -> Ty {
        match self {
            Self::Int => Ty::Int, Self::Nat => Ty::Nat, Self::Bool => Ty::Bool,
            Self::Unit => Ty::Unit, Self::Bytes => Ty::Bytes, Self::Sym => Ty::Sym,
            Self::Prim(s) => Ty::Prim(s), Self::Param(p) => Ty::Param(p.into()),
            Self::Region(r) => Ty::Region(r.into()),
            Self::Adt(n, ts) => Ty::Adt(n.into(), Self::types(ts)),
            Self::Tuple(ts) => Ty::Tuple(Self::types(ts)),
            Self::App(f, ts) => Ty::App(Self::unbox(f), Self::types(ts)),
            Self::Fun(a, m, e, r) => Ty::Fun(Self::unbox(a), m, e.decode(), Self::unbox(r)),
            Self::Thunk(e, t) => Ty::Thunk { eff: e.decode(), inner: Self::unbox(t) },
            Self::Row(e) => Ty::Row(e.decode()),
            Self::Ref(r, t) => Ty::Ref(r.into(), Self::unbox(t)),
            Self::Mut(r, t) => Ty::Mut(r.into(), Self::unbox(t)),
        }
    }
}

#[derive(Serialize, Deserialize)]
enum Pattern { Wild, Var(usize, Class), Con(usize, Vec<usize>, Vec<Class>) }

#[derive(Serialize, Deserialize)]
enum Expr {
    Int(i64), Big(bool, String), Bool(bool), Unit, Bytes(Vec<u8>), String(String, Vec<u8>), Sym(String),
    Var(usize), Global(String, Vec<Type>), Ctor(String, Vec<Type>),
    App(Box<Expr>, Vec<Expr>), Let(usize, Box<Expr>, Box<Expr>),
    If(Box<Expr>, Branch, Branch), Case(Box<Expr>, Vec<(Pattern, Branch)>),
    Proj(Box<Expr>, usize, Class, bool, Vec<Class>, Type, Vec<Type>),
    DictProj(Box<Expr>, usize, Option<(String, Vec<Type>)>, Type),
    InstDict(String, Vec<Expr>, Vec<Type>, bool), Closure(String, Vec<Expr>),
    EffCheck(Box<Expr>, Type), Perform(Label, usize, Vec<Expr>, Vec<Type>, Option<String>, Type),
    Handle(Label, u64, u64, Vec<(usize, Vec<Type>, Option<String>)>, Box<Expr>, Box<Expr>, Type, Type),
    Fault,
}

type Branch = (Option<u32>, Box<Expr>);

#[derive(Serialize, Deserialize)]
struct Lifted {
    id: String,
    params: Vec<usize>,
    captures: usize,
    original: Option<usize>,
    body: Expr,
    extra: Vec<String>,
    poly: Option<(usize, usize)>,
    result: Option<Type>,
}

#[derive(Serialize, Deserialize)]
struct Template {
    params: Vec<usize>,
    tparams: Vec<String>,
    locals: Vec<(Option<Type>, Option<Class>)>,
    body: Expr,
    lifted: Vec<Lifted>,
    hints: crate::core::FnHints,
    meta: crate::core::FnMeta,
}

// A template numbers binders densely, independently of every other unit.
#[derive(Default)]
struct Slots(HashMap<LocalId, usize>);

impl Slots {
    fn slot(&mut self, id: LocalId) -> usize {
        let next = self.0.len();
        *self.0.entry(id).or_insert(next)
    }
    fn params(&mut self, ids: &[LocalId]) -> Vec<usize> { ids.iter().map(|id| self.slot(*id)).collect() }
    fn args(&mut self, args: &[ECore]) -> WireResult<Vec<Expr>> { args.iter().map(|e| self.expr(e)).collect() }
    fn child(&mut self, e: &ECore) -> WireResult<Box<Expr>> { self.expr(e).map(Box::new) }
    fn branch(&mut self, b: &CBranch<ECore>) -> WireResult<Branch> { Ok((b.weight, self.child(&b.body)?)) }
    fn pat(&mut self, pat: &CPat) -> Pattern {
        match pat {
            CPat::Wild => Pattern::Wild,
            CPat::Var(id, cls) => Pattern::Var(self.slot(*id), *cls),
            CPat::Con { tag, fields, classes } => Pattern::Con(*tag, self.params(fields), classes.to_vec()),
        }
    }

    #[crate::grows_stack]
    fn expr(&mut self, e: &ECore) -> WireResult<Expr> {
        use ECore as E;
        let global = |g: &GlobalId| g.0.to_string();
        Ok(match e {
            E::At(_, e) => return self.expr(e),
            E::Int(v) => Expr::Int(*v), E::Bool(v) => Expr::Bool(*v), E::Unit => Expr::Unit,
            E::ConstBig { nat, digits } => Expr::Big(*nat, digits.clone()),
            E::ConstString { ctor, bytes } => Expr::String(global(ctor), bytes.clone()),
            E::ConstBytes(bytes) => Expr::Bytes(bytes.clone()), E::ConstSym(s) => Expr::Sym(s.clone()),
            E::Var(id) => Expr::Var(self.slot(*id)),
            E::Global(g, ts) => Expr::Global(global(g), Type::many(ts)?),
            E::Ctor(g, ts) => Expr::Ctor(global(g), Type::many(ts)?),
            E::App(f, args) => Expr::App(self.child(f)?, self.args(args)?),
            E::Let(id, v, b) => Expr::Let(self.slot(*id), self.child(v)?, self.child(b)?),
            E::If(c, y, n) => Expr::If(self.child(c)?, self.branch(y)?, self.branch(n)?),
            E::Case { scrut, alts } => Expr::Case(self.child(scrut)?, alts.iter().map(|alt| {
                Ok((self.pat(&alt.pat), (alt.weight, self.child(&alt.body)?)))
            }).collect::<WireResult<_>>()?),
            E::Proj(v, p, t, before) if p.access.is_none() => Expr::Proj(self.child(v)?, p.slot, p.class,
                p.mutable, p.before.to_vec(), Type::encode(t)?, Type::many(before)?),
            E::DictProj(v, slot, site, t) => Expr::DictProj(self.child(v)?, *slot,
                match site { Some((class, ts)) => Some((class.clone(), Type::many(ts)?)), None => None }, Type::encode(t)?),
            E::InstDict(g, args, ts, flag) => Expr::InstDict(global(g), self.args(args)?, Type::many(ts)?, *flag),
            E::MkClos { fn_id, env } => Expr::Closure(global(fn_id), self.args(env)?),
            E::EffCheck(v, t) => Expr::EffCheck(self.child(v)?, Type::encode(t)?),
            E::Perform { label, slot, args, arg_tys, tuple_ctor, ret_ty } => Expr::Perform(Label::encode(label)?,
                *slot, self.args(args)?, Type::many(arg_tys)?, tuple_ctor.as_ref().map(global), Type::encode(ret_ty)?),
            E::HandleEvidence { label, abort_mask, capture_mask, dispatch_slots, handler, body, body_ty, out_ty } =>
                Expr::Handle(Label::encode(label)?, *abort_mask, *capture_mask, dispatch_slots.iter().map(|(s, ts, ctor)|
                    Ok((*s, Type::many(ts)?, ctor.as_ref().map(global)))).collect::<WireResult<_>>()?,
                    self.child(handler)?, self.child(body)?, Type::encode(body_ty)?, Type::encode(out_ty)?),
            E::Fault => Expr::Fault,
            _ => return Err("unsupported checked specialization expression".into()),
        })
    }
}

struct Locals(Vec<LocalId>);
impl Locals {
    fn local(&self, slot: usize) -> WireResult<LocalId> {
        self.0.get(slot).copied().ok_or_else(|| format!("unknown template local {slot}"))
    }
    fn params(&self, slots: Vec<usize>) -> WireResult<Vec<LocalId>> { slots.into_iter().map(|n| self.local(n)).collect() }
    fn args(&self, args: Vec<Expr>) -> WireResult<Vec<ECore>> { args.into_iter().map(|e| self.expr(e)).collect() }
    fn child(&self, e: Box<Expr>) -> WireResult<Box<ECore>> { self.expr(*e).map(Box::new) }
    fn branch(&self, (weight, expr): Branch) -> WireResult<CBranch<ECore>> {
        let mut branch = CBranch::new(self.expr(*expr)?);
        branch.weight = weight;
        Ok(branch)
    }
    fn pat(&self, p: Pattern) -> WireResult<CPat> {
        Ok(match p {
            Pattern::Wild => CPat::Wild,
            Pattern::Var(n, cls) => CPat::Var(self.local(n)?, cls),
            Pattern::Con(tag, fields, classes) => CPat::Con { tag, fields: self.params(fields)?.into(), classes: classes.into() },
        })
    }
    #[crate::grows_stack]
    fn expr(&self, e: Expr) -> WireResult<ECore> {
        use ECore as E;
        Ok(match e {
            Expr::Int(v) => E::Int(v), Expr::Bool(v) => E::Bool(v), Expr::Unit => E::Unit,
            Expr::Big(nat, digits) => E::ConstBig { nat, digits },
            Expr::String(ctor, bytes) => E::ConstString { ctor: ctor.into(), bytes },
            Expr::Bytes(bytes) => E::ConstBytes(bytes), Expr::Sym(s) => E::ConstSym(s),
            Expr::Var(n) => E::Var(self.local(n)?),
            Expr::Global(g, ts) => E::Global(g.into(), Type::types(ts)),
            Expr::Ctor(g, ts) => E::Ctor(g.into(), Type::types(ts)),
            Expr::App(f, args) => E::App(self.child(f)?, self.args(args)?),
            Expr::Let(n, v, b) => E::Let(self.local(n)?, self.child(v)?, self.child(b)?),
            Expr::If(c, y, n) => E::If(self.child(c)?, self.branch(y)?, self.branch(n)?),
            Expr::Case(scrut, alts) => E::Case { scrut: self.child(scrut)?, alts: alts.into_iter().map(|(p, (weight, b))|
                Ok(CAlt { pat: self.pat(p)?, weight, body: self.child(b)? })).collect::<WireResult<_>>()? },
            Expr::Proj(v, slot, class, mutable, before, t, tys) => E::Proj(self.child(v)?, ProjField {
                slot, class, mutable, access: None, before: before.into(),
            }, t.decode(), Type::types(tys)),
            Expr::DictProj(v, slot, site, t) => E::DictProj(self.child(v)?, slot,
                site.map(|(class, ts)| (class, Type::types(ts))), t.decode()),
            Expr::InstDict(g, args, ts, flag) => E::InstDict(g.into(), self.args(args)?, Type::types(ts), flag),
            Expr::Closure(g, env) => E::MkClos { fn_id: g.into(), env: self.args(env)? },
            Expr::EffCheck(v, t) => E::EffCheck(self.child(v)?, t.decode()),
            Expr::Perform(label, slot, args, ts, ctor, ret) => E::Perform { label: label.decode(), slot,
                args: self.args(args)?, arg_tys: Type::types(ts), tuple_ctor: ctor.map(Into::into), ret_ty: ret.decode() },
            Expr::Handle(label, abort_mask, capture_mask, slots, h, b, input, output) => E::HandleEvidence {
                label: label.decode(), abort_mask, capture_mask, dispatch_slots: slots.into_iter().map(|(s, ts, ctor)|
                    (s, Type::types(ts), ctor.map(Into::into))).collect(), handler: self.child(h)?, body: self.child(b)?,
                body_ty: input.decode(), out_ty: output.decode(),
            },
            Expr::Fault => E::Fault,
        })
    }
}

impl Template {
    fn encode(def: &EvPolyDef, uni: &CheckerUnifier) -> WireResult<Self> {
        let mut slots = Slots::default();
        let params = slots.params(&def.param_ids);
        let body = slots.expr(&def.body)?;
        let lifted = def.hoisted.iter().map(|h| Ok(Lifted {
            id: h.id.0.to_string(), params: slots.params(&h.params), captures: h.capture_prefix,
            original: h.closure_original.map(|n| slots.slot(n)), body: slots.expr(&h.body)?,
            extra: h.extra.clone(), poly: h.poly, result: h.result.as_ref().map(|t| Type::encode(&uni.zonk(t))).transpose()?,
        })).collect::<WireResult<_>>()?;
        let mut locals: Vec<_> = std::iter::repeat_with(|| (None, None)).take(slots.0.len()).collect();
        for (local, slot) in slots.0 {
            locals[slot] = (def.local_tys.get(&local).map(Type::encode).transpose()?, def.local_cls.get(&local).copied());
        }
        Ok(Self { params, tparams: def.tparams.clone(), locals, body, lifted, hints: def.hints, meta: def.meta.clone() })
    }

    fn decode(self, checker: &mut Checker) -> WireResult<EvPolyDef> {
        let mut local_tys = HashMap::new();
        let mut local_cls = HashMap::new();
        let ids = Locals(self.locals.into_iter().map(|(ty, cls)| {
            let id = checker.fresh_local();
            if let Some(t) = ty { local_tys.insert(id, t.decode()); }
            if let Some(c) = cls { local_cls.insert(id, c); }
            id
        }).collect());
        let hoisted = self.lifted.into_iter().map(|h| Ok(HoistedFn {
            id: h.id.into(), params: ids.params(h.params)?, capture_prefix: h.captures,
            closure_original: h.original.map(|n| ids.local(n)).transpose()?, body: ids.expr(h.body)?,
            extra: h.extra, poly: h.poly, result: h.result.map(Type::decode),
        })).collect::<WireResult<_>>()?;
        Ok(EvPolyDef { tparams: self.tparams, param_ids: ids.params(self.params)?, body: ids.expr(self.body)?,
            hoisted, hints: self.hints, meta: self.meta, local_tys, local_cls })
    }
}

#[derive(Default, Clone, crate::Snap)]
pub(super) struct Tables {
    dependent: BTreeSet<String>,
    bodies: BTreeMap<String, J>,
}

impl Tables {
    pub(super) fn collect(c: &Checker, cached: &BTreeMap<String, BaseNativeTable>) -> Result<HashMap<String, Self>> {
        let mut modules = HashMap::<String, Self>::new();
        // A method which reaches its own dictionary can become dependent
        // after a later method is checked. Only family_method_defs retains
        // the body in that case.
        let late_methods = c.family_method_defs.iter().filter(|(id, _)| {
            c.family_layout_defs.contains_key(*id) && !c.ev_poly_defs.contains_key(*id)
        });
        for (id, def) in c.ev_poly_defs.iter().chain(late_methods) {
            if c.source_captures.get(id).is_some_and(|s| s.is_proof_only()) { continue; }
            let owner = c.unit_owner(&id.0).ok_or_else(|| Error::plain(format!("specialized unit {} has no defining module", id.0)))?;
            if c.imported_modules.contains(owner) || cached.contains_key(owner) { continue; }
            let table = modules.entry(owner.to_string()).or_default();
            if c.family_layout_defs.contains_key(id) { table.dependent.insert(id.0.to_string()); }
            let encoded = match Template::encode(def, &c.uni) {
                Ok(template) => serde_json_to_iface_json(&serde_json::to_value(template).map_err(|e| Error::plain(e.to_string()))?),
                Err(reason) => J::Str(reason),
            };
            table.bodies.insert(id.0.to_string(), encoded);
        }
        Ok(modules)
    }

    pub(super) fn publish(self, iface: &mut crate::interface::Iface) {
        let units = self.bodies.keys().cloned().map(J::Str).collect();
        let dependent = self.dependent.into_iter().map(J::Str).collect();
        iface.exports.extra.insert("family_layout".into(), J::obj([
            ("schema", J::Num(2)), ("dependent", J::Arr(dependent)), ("units", J::Arr(units)),
        ]));
        if !self.bodies.is_empty() {
            iface.exports.extra.insert("typed_templates".into(), J::Obj(self.bodies));
        }
    }
}

impl Checker {
    pub(super) fn import_templates(&mut self, iface: &crate::interface::Iface) -> Result<()> {
        let module = &iface.module;
        let invalid = || Error::plain(format!("{module}: inconsistent family-layout contract; rebuild the package"));
        let Some(J::Obj(layout)) = iface.exports.extra.get("family_layout") else { return Err(invalid()) };
        if layout.get("schema") != Some(&J::Num(2)) { return Err(invalid()); }
        let names = |field: &str| -> Result<BTreeSet<&str>> {
            let Some(J::Arr(ids)) = layout.get(field) else { return Err(invalid()) };
            let mut set = BTreeSet::new();
            for id in ids {
                let J::Str(id) = id else { return Err(invalid()) };
                if self.unit_owner(id) != Some(module.as_str()) || !set.insert(id.as_str()) { return Err(invalid()); }
            }
            Ok(set)
        };
        let units = names("units")?;
        let dependent = names("dependent")?;
        if !dependent.is_subset(&units) { return Err(invalid()); }
        let bodies = match iface.exports.extra.get("typed_templates") {
            None if units.is_empty() => return Ok(()),
            None => None,
            Some(J::Obj(bodies)) if bodies.keys().all(|id| units.contains(id.as_str())) => Some(bodies),
            _ => return Err(invalid()),
        };
        for id in units {
            let refuse = |reason: String| Error::plain(format!("E-FAMILY-LAYOUT: cannot specialize `{id}`: {reason}"));
            let row = bodies.and_then(|b| b.get(id)).ok_or_else(|| refuse("missing checked template".into()))?;
            if let J::Str(reason) = row { return Err(refuse(reason.clone())); }
            let template: Template = serde_json::from_value(iface_json_to_serde_json(row)).map_err(|e| refuse(e.to_string()))?;
            let def = Arc::new(template.decode(self).map_err(refuse)?);
            if def.tparams.is_empty() || def.hoisted.iter().any(|h| self.unit_owner(&h.id.0) != Some(module)) {
                return Err(invalid());
            }
            let gid = GlobalId::new(id);
            if dependent.contains(id) {
                for unit in std::iter::once(gid).chain(def.hoisted.iter().map(|h| h.id)) {
                    self.family_layout_defs.insert(unit, "requires a closed family layout".into());
                }
                self.family_method_defs.insert(gid, Arc::clone(&def));
            }
            if self.ev_poly_defs.insert(gid, def).is_some() { return Err(invalid()); }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_family_template_is_not_a_generic_call() {
        let mut checker = Checker::new();
        checker.module_names.insert("rows".into());
        let mut iface = crate::interface::Iface::new("rows", "source");
        let units = J::Arr(vec![J::from("rows.project")]);
        iface.exports.extra.insert("family_layout".into(), J::obj([
            ("schema", J::Num(2)), ("dependent", units.clone()), ("units", units),
        ]));
        let error = checker.import_templates(&iface).unwrap_err().to_string();
        assert!(error.contains("E-FAMILY-LAYOUT") && error.contains("rows.project"), "{error}");
    }
}
