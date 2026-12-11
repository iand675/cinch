//! The representation collector (option C, `design/layouts-and-specialization.md`
//! section 2): every polymorphic unit is copied once per class vector of
//! its type parameters that the program reaches, and every reference is
//! renamed to the copy it reaches.
//!
//! Roots are every unit that is not a generic body: monomorphic
//! definitions (which subsume `main`'s exit adapter, exports, tests and
//! task bodies), constructors, primitives and foreign boundary units.
//! The worklist only ever holds pairs of a unit and a concrete vector
//! over `Raw`/`Obj`/`TObj`, and a unit with `k` parameters has at most
//! `3^k` of them, so it terminates under polymorphic recursion: a type a
//! constructor is applied to is `Obj` whatever its arguments
//! (`crate::repr::repr_of`), so recursing at `Pair a a` reaches `[Obj]`.
//!
//! A constructor unit whose field classes mention its type's parameters
//! (`Cons` is `[Param(0), Obj]`) is copied per vector its uses reach as
//! well, with those fields resolved, so each copy's blocks carry the
//! pointer map of that vector (design/reclamation.md section 3, slice
//! S5). It has no body, so reaching it reaches nothing further. A
//! constructor whose fields do not depend on the vector stays one unit.
//!
//! Dictionaries are copied per vector of the instance's own parameters.
//! A method with type parameters of its own (beyond the class's) gets one
//! dictionary slot per own vector some projection of that class reaches;
//! every dictionary of the class shares the slot table, so a projection
//! through a passed dictionary finds its copy without knowing the
//! instance. The first such vector keeps the method's declared slot and
//! the others are appended after the declared methods.
use crate::core::{child_slots, child_slots_imm, subst_classes, Class, Core, FnDef, GlobalId, InstanceDef, OptReport, Program};
use crate::repr::spec_name;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

type Vector = Vec<Class>;

/// One actual collector decision. `original` is the input unit of this
/// collector, not a reconstruction of provenance through earlier driving.
/// This relationship establishes neither a source type nor a memory permission.
#[derive(Debug)]
pub struct CollectorOrigin {
    residual: GlobalId,
    original: GlobalId,
    classes: Vec<Class>,
}

impl CollectorOrigin {
    pub fn residual(&self) -> &GlobalId { &self.residual }
    pub fn original(&self) -> &GlobalId { &self.original }
    pub fn classes(&self) -> &[Class] { &self.classes }
}

/// Opt-in provenance from the existing materialization decisions. No body or
/// type table is copied. Later generated units need their own actual origin;
/// absence here must not be repaired by parsing a generated symbol.
#[derive(Debug)]
pub struct CollectorOrigins {
    entries: Vec<CollectorOrigin>,
    projection: crate::production_provenance::ProductionSourceProjection,
}

impl CollectorOrigins {
    #[crate::grows_stack]
    fn new(program: &Program) -> Self { Self { entries: Vec::new(), projection: crate::production_provenance::ProductionSourceProjection::from_input(program) } }
    pub fn projection(&self) -> &crate::production_provenance::ProductionSourceProjection { &self.projection }
    pub fn projection_mut(&mut self) -> &mut crate::production_provenance::ProductionSourceProjection { &mut self.projection }
    pub fn entries(&self) -> &[CollectorOrigin] { &self.entries }
    pub fn origin(&self, residual: &GlobalId) -> Option<&CollectorOrigin> {
        self.entries.binary_search_by(|entry| entry.residual.0.cmp(&residual.0))
            .ok().map(|index| &self.entries[index])
    }
}

/// Explicit representation demands from a separately compiled consumer.
/// Vectors contain concrete word classes, never inferred fallback classes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ObjectRoot {
    Unit { symbol: String, classes: Vec<Class> },
    Dictionary { symbol: String, classes: Vec<Class> },
    Method { class: String, slot: usize, own: Vec<Class> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodSlot {
    pub logical: usize,
    pub physical: usize,
    pub own: Vec<Class>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodFamily {
    pub class: String,
    pub declared_methods: usize,
    pub slots: Vec<MethodSlot>,
}

/// Read a bounded list of demanded variants, not a Cartesian expansion.
pub fn parse_object_roots(text: &str) -> crate::Result<Vec<ObjectRoot>> {
    use crate::interface::parse_json;
    let invalid = |e| crate::Error::plain(format!("object roots: {e}"));
    let doc = parse_json(text).map_err(invalid)?;
    let obj = doc.as_object().map_err(invalid)?;
    if obj.get("schema").and_then(|v| v.as_num().ok()) != Some(1)
        || obj.keys().any(|k| !matches!(k.as_str(), "schema" | "units" | "dictionaries" | "methods")) {
        return Err(crate::Error::plain("object roots require schema 1 and only units/dictionaries/methods arrays"));
    }
    let mut roots = Vec::new();
    for key in ["units", "dictionaries", "methods"] {
        let Some(rows) = obj.get(key) else { continue };
        for row in rows.as_array().map_err(invalid)? {
            let row = row.as_object().map_err(invalid)?;
            let get = |key: &str| row.get(key).ok_or_else(|| crate::Error::plain(format!("object root is missing {key}")));
            let text = |key: &str| -> crate::Result<String> { Ok(get(key)?.as_str().map_err(invalid)?.to_string()) };
            let vector = |key: &str| -> crate::Result<Vec<Class>> {
                crate::repr::parse_classes(&text(key)?, false)
                    .ok_or_else(|| crate::Error::plain("object root vectors contain only R/O/T/W/V<size>a<align>"))
            };
            let allowed: &[&str] = if key == "methods" { &["class", "slot", "own"] } else { &["symbol", "classes"] };
            if row.keys().any(|k| !allowed.contains(&k.as_str())) {
                return Err(crate::Error::plain("unknown object root field"));
            }
            roots.push(if key == "methods" {
                ObjectRoot::Method { class: text("class")?, slot: usize::try_from(get("slot")?.as_num().map_err(invalid)?)
                    .map_err(|_| crate::Error::plain("object root method slot overflows the host"))?, own: vector("own")? }
            } else if key == "units" {
                ObjectRoot::Unit { symbol: text("symbol")?, classes: vector("classes")? }
            } else {
                ObjectRoot::Dictionary { symbol: text("symbol")?, classes: vector("classes")? }
            });
        }
    }
    roots.sort(); roots.dedup();
    Ok(roots)
}

fn validate_object_roots(program: &Program, roots: &[ObjectRoot]) -> crate::Result<()> {
    if roots.is_empty() {
        return Ok(());
    }
    let mut units = HashMap::new();
    for function in &program.fns {
        units.entry(function.id.0.as_str()).or_insert(function.repr.tparams);
    }
    let mut dictionaries = HashMap::new();
    let mut families: HashMap<&str, (&InstanceDef, bool)> = HashMap::new();
    for instance in &program.instances {
        dictionaries.entry(instance.id.0.as_str()).or_insert(instance.tparams);
        let (first, consistent) = families.entry(&instance.class).or_insert((instance, true));
        *consistent &= instance.own.len() == instance.method_count
            && instance.method_count == first.method_count && instance.own == first.own;
    }
    for root in roots {
        let (symbol, vector, expected) = match root {
            ObjectRoot::Unit { symbol, classes } => {
                let width = units.get(symbol.as_str())
                    .ok_or_else(|| crate::Error::plain(format!("unknown object unit root {symbol}")))?;
                (symbol, classes, *width)
            }
            ObjectRoot::Dictionary { symbol, classes } => {
                let width = dictionaries.get(symbol.as_str())
                    .ok_or_else(|| crate::Error::plain(format!("unknown object dictionary root {symbol}")))?;
                (symbol, classes, *width)
            }
            ObjectRoot::Method { class, slot, own } => {
                let (first, consistent) = families.get(class.as_str())
                    .ok_or_else(|| crate::Error::plain(format!("unknown object method class {class}")))?;
                if !consistent {
                    return Err(crate::Error::plain(format!("inconsistent defining method family for {class}")));
                }
                let n = first.own.get(*slot).ok_or_else(|| crate::Error::plain(format!("unknown object method slot {class}:{slot}")))?;
                (class, own, *n)
            }
        };
        if vector.len() != expected || vector.iter().any(|c| c.is_param()) {
            return Err(crate::Error::plain(format!("object root {symbol} needs {expected} concrete representation classes")));
        }
    }
    Ok(())
}

/// A vector fitted to `n` parameters: concrete classes kept, a missing or
/// non-concrete entry `Raw`. The flag says whether anything was filled.
fn fit(v: &[Class], n: usize) -> (Vector, bool) {
    let mut filled = v.len() != n;
    let out = (0..n)
        .map(|i| match v.get(i) {
            Some(c) if !c.is_param() => *c,
            _ => {
                filled = true;
                Class::Raw
            }
        })
        .collect();
    (out, filled)
}

enum Item {
    Unit(String, Vector),
    Inst(String, Vector),
}

// Keys retain the published order by logical slot, then representation.
type MethodSlots = BTreeMap<(usize, Vector), usize>;

struct Cx<'a> {
    fns: HashMap<&'a str, &'a FnDef>,
    insts: HashMap<&'a str, &'a InstanceDef>,
    /// Generic units a foreign boundary names: kept under their own name.
    pinned: HashSet<&'a str>,
    /// Constructors belonging to polymorphic pointer-tagged niche sums.
    poly_niche_ctors: HashSet<&'a str>,
    units: BTreeMap<String, BTreeSet<Vector>>,
    inst_copies: BTreeMap<String, BTreeSet<Vector>>,
    /// Reached dictionaries per class.
    by_class: BTreeMap<String, BTreeSet<(String, Vector)>>,
    /// Own vectors reached per (class, method index) through projections.
    own: BTreeMap<String, BTreeMap<usize, BTreeSet<Vector>>>,
    /// Reached vectors per vector-dependent constructor unit.
    ctors: BTreeMap<String, BTreeSet<Vector>>,
    /// The constructor units of each data type, by type.
    siblings: HashMap<&'a str, Vec<&'a str>>,
    work: Vec<Item>,
    unrecorded: usize,
}

impl<'a> Cx<'a> {
    fn own_vectors(&self, class: &str, method: usize) -> Option<&BTreeSet<Vector>> {
        self.own.get(class)?.get(&method)
    }

    fn generic(&self, id: &str) -> Option<&'a FnDef> {
        let f = *self.fns.get(id)?;
        let body = (f.prim.is_none() || matches!(f.prim, Some(crate::core::PrimOp::Ad { .. } | crate::core::PrimOp::Array { .. } | crate::core::PrimOp::ArrayCompute { .. } | crate::core::PrimOp::Stm { .. } | crate::core::PrimOp::MVar { .. } | crate::core::PrimOp::RwLock { .. } | crate::core::PrimOp::Channel { .. } | crate::core::PrimOp::Slots { .. } | crate::core::PrimOp::Alloc { .. }))) && f.ctor.is_none() && !f.meta.prim_body;
        (body && f.repr.tparams > 0 && !self.pinned.contains(id)).then_some(f)
    }

    /// A constructor unit whose field classes depend on its class vector.
    fn ctor_generic(&self, id: &str) -> Option<&'a FnDef> {
        let f = *self.fns.get(id)?;
        let dependent = f.repr.fields.iter().any(|c| c.is_param())
            || self.poly_niche_ctors.contains(id);
        (f.ctor.is_some() && f.repr.tparams > 0 && dependent && !self.pinned.contains(id)).then_some(f)
    }

    fn reach_unit(&mut self, id: &str, v: Vector) {
        if self.units.entry(id.to_string()).or_default().insert(v.clone()) {
            self.work.push(Item::Unit(id.to_string(), v));
        }
    }

    /// Reach constructor unit `id` at the class vector of its use.
    ///
    /// A data type is laid out whole at a class vector, so reaching one of
    /// its constructors there reaches its siblings too: code generation
    /// builds some prelude types itself (a task outcome is a `Result`), and
    /// a constructor no source names at that vector would otherwise have no
    /// copy, and so no layout, for the block it builds.
    fn reach_ctor(&mut self, id: &str, v: &[Class]) {
        if let Some(f) = self.ctor_generic(id) {
            let (v, filled) = fit(v, f.repr.tparams);
            self.unrecorded += filled as usize;
            self.ctors.entry(id.to_string()).or_default().insert(v.clone());
            let siblings = f.repr.data.as_deref().and_then(|d| self.siblings.get(d)).cloned().unwrap_or_default();
            for sibling in siblings {
                if sibling != id && self.ctor_generic(sibling).is_some() {
                    self.ctors.entry(sibling.to_string()).or_default().insert(v.clone());
                }
            }
        }
    }

    fn reach_method(&mut self, method: &GlobalId, v: Vector) {
        if let Some(f) = self.generic(&method.0) {
            let (v, _) = fit(&v, f.repr.tparams);
            self.reach_unit(&method.0, v);
        }
    }

    /// The vectors of method `i` in a dictionary at `iv`: the instance's,
    /// followed by each own vector the class's projections reached.
    fn method_vectors(&self, inst: &InstanceDef, i: usize, iv: &[Class]) -> Vec<Vector> {
        let k = inst.own.get(i).copied().unwrap_or(0);
        if k == 0 {
            return vec![iv.to_vec()];
        }
        match self.own_vectors(&inst.class, i) {
            Some(set) if !set.is_empty() => set
                .iter()
                .map(|o| {
                    let mut v = iv.to_vec();
                    v.extend(o.iter().copied());
                    v
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    #[crate::grows_stack]
    fn scan(&mut self, e: &Core) {
        match e {
            Core::Global(g, v) => {
                if let Some(f) = self.generic(&g.0) {
                    let (v, filled) = fit(v, f.repr.tparams);
                    self.unrecorded += filled as usize;
                    self.reach_unit(&g.0, v);
                } else {
                    self.reach_ctor(&g.0, v);
                }
            }
            Core::Lam { fn_id: g, classes: v, .. } => {
                if let Some(f) = self.generic(&g.0) {
                    let (v, filled) = fit(v, f.repr.tparams);
                    self.unrecorded += filled as usize;
                    self.reach_unit(&g.0, v);
                } else {
                    self.reach_ctor(&g.0, v);
                }
            }
            Core::Ctor(g, v) => self.reach_ctor(&g.0, v),
            Core::InstDict(g, _, iv) => {
                let base = g.0.strip_suffix("#self").unwrap_or(g.0.as_str());
                if let Some(inst) = self.insts.get(base).copied() {
                    let (iv, filled) = fit(iv, inst.tparams);
                    self.unrecorded += filled as usize;
                    if self.inst_copies.entry(base.to_string()).or_default().insert(iv.clone()) {
                        self.work.push(Item::Inst(base.to_string(), iv));
                    }
                }
            }
            Core::DictProj(_, i, Some(site), _) if !site.own.is_empty() => {
                let (o, filled) = fit(&site.own, site.own.len());
                self.unrecorded += filled as usize;
                if self.own.entry(site.class.clone()).or_default().entry(*i).or_default().insert(o.clone()) {
                    let dicts: Vec<(String, Vector)> =
                        self.by_class.get(&site.class).cloned().unwrap_or_default().into_iter().collect();
                    for (id, iv) in dicts {
                        let inst = self.insts[id.as_str()];
                        if inst.own.get(*i).copied().unwrap_or(0) > 0 {
                            let mut v = iv.clone();
                            v.extend(o.iter().copied());
                            self.reach_method(&inst.methods[*i], v);
                        }
                    }
                }
            }
            Core::Quote { body: Some(b), .. } => self.scan(b),
            // `child_slots` leaves a spine's head out (the optimizer
            // treats it apart), and the head is where most calls are.
            Core::App(f, _) => self.scan(f),
            _ => {}
        }
        for k in child_slots_imm(e) {
            self.scan(k);
        }
    }

    fn drain(&mut self) {
        while let Some(item) = self.work.pop() {
            match item {
                Item::Unit(id, v) => {
                    let mut body = self.fns[id.as_str()].body.clone();
                    subst_classes(&mut body, &v);
                    self.scan(&body);
                }
                Item::Inst(id, iv) => {
                    let inst = self.insts[id.as_str()];
                    self.by_class.entry(inst.class.clone()).or_default().insert((id.clone(), iv.clone()));
                    for i in 0..inst.methods.len() {
                        for v in self.method_vectors(inst, i, &iv) {
                            self.reach_method(&inst.methods[i], v);
                        }
                    }
                }
            }
        }
    }

    /// A method no projection reached at any own vector still needs a
    /// unit in its declared slot: the all-`Obj` copy. Reaching it may
    /// reach more, so this runs to a fixpoint.
    fn fill_defaults(&mut self) {
        loop {
            let mut pending: Vec<(GlobalId, Vector)> = Vec::new();
            for (id, ivs) in &self.inst_copies {
                let inst = self.insts[id.as_str()];
                for (i, k) in inst.own.iter().enumerate() {
                    let reached = self.own_vectors(&inst.class, i).is_some_and(|s| !s.is_empty());
                    if *k == 0 || reached {
                        continue;
                    }
                    for iv in ivs {
                        let mut v = iv.clone();
                        v.extend(std::iter::repeat(Class::Obj).take(*k));
                        pending.push((inst.methods[i].clone(), v));
                    }
                }
            }
            let before = self.work.len();
            for (m, v) in pending {
                self.reach_method(&m, v);
            }
            if self.work.len() == before {
                return;
            }
            self.drain();
        }
    }

    /// The own vector a method slot holds when it is the declared slot.
    fn declared_own(&self, inst: &InstanceDef, i: usize) -> Vector {
        let k = inst.own.get(i).copied().unwrap_or(0);
        match self.own_vectors(&inst.class, i).and_then(|s| s.first()) {
            Some(o) if k > 0 => o.clone(),
            _ => vec![Class::Obj; k],
        }
    }

    /// The appended slots of a class, in order: (method, own vector).
    fn extras(&self, class: &str) -> impl Iterator<Item = (usize, &Vector)> {
        self.own.get(class).into_iter().flat_map(|methods| {
            methods.iter().flat_map(|(&method, vectors)| {
                vectors.iter().skip(1).map(move |own| (method, own))
            })
        })
    }

    fn method_name(&self, m: &GlobalId, v: &[Class]) -> GlobalId {
        match self.generic(&m.0) {
            Some(f) => GlobalId((spec_name(&m.0, &fit(v, f.repr.tparams).0)).into()),
            None => m.clone(),
        }
    }

    /// Rename every reference to the copy it reaches.
    #[crate::grows_stack]
    fn rename(&self, e: &mut Core, slots: &HashMap<&str, MethodSlots>) {
        match e {
            Core::Global(g, v) | Core::Ctor(g, v) => {
                if let Some(f) = self.generic(&g.0).or_else(|| self.ctor_generic(&g.0)) {
                    *v = fit(v, f.repr.tparams).0;
                    *g = GlobalId((spec_name(&g.0, v)).into());
                }
            }
            Core::Lam { fn_id: g, classes: v, .. } => {
                if let Some(f) = self.generic(&g.0).or_else(|| self.ctor_generic(&g.0)) {
                    *v = fit(v, f.repr.tparams).0.into();
                    *g = GlobalId((spec_name(&g.0, v)).into());
                }
            }
            Core::InstDict(g, _, iv) => {
                let base = g.0.strip_suffix("#self").unwrap_or(g.0.as_str());
                if let Some(inst) = self.insts.get(base) {
                    *iv = fit(iv, inst.tparams).0.into();
                    *g = GlobalId((inst_name(base, iv)).into());
                }
            }
            Core::DictProj(_, i, site, _) => {
                if let Some(s) = site.take().filter(|site| !site.own.is_empty()) {
                    let own = fit(&s.own, s.own.len()).0;
                    if let Some(physical) = slots.get(s.class.as_str()).and_then(|extra| extra.get(&(*i, own))) {
                        *i = *physical;
                    }
                }
            }
            Core::Quote { body: Some(b), .. } => self.rename(b, slots),
            Core::App(f, _) => self.rename(f, slots),
            _ => {}
        }
        for k in child_slots(e) {
            self.rename(k, slots);
        }
    }
}

/// Owned renaming metadata extracted from `Cx` so `specialize_with_roots_owned`
/// can drop `Cx` and consume `program.fns` by value without holding two full
/// copies of `Program` simultaneously.
struct RenameInfo {
    generic_tparams: HashMap<String, usize>,
    ctor_generic_tparams: HashMap<String, usize>,
    inst_tparams: HashMap<String, usize>,
    slots: HashMap<String, MethodSlots>,
}

impl RenameInfo {
    #[crate::grows_stack]
    fn rename(&self, e: &mut Core) {
        match e {
            Core::Global(g, v) | Core::Ctor(g, v) => {
                if let Some(&tparams) = self
                    .generic_tparams
                    .get(g.0.as_str())
                    .or_else(|| self.ctor_generic_tparams.get(g.0.as_str()))
                {
                    *v = fit(v, tparams).0;
                    *g = GlobalId((spec_name(&g.0, v)).into());
                }
            }
            Core::Lam { fn_id: g, classes: v, .. } => {
                if let Some(&tparams) = self
                    .generic_tparams
                    .get(g.0.as_str())
                    .or_else(|| self.ctor_generic_tparams.get(g.0.as_str()))
                {
                    *v = fit(v, tparams).0.into();
                    *g = GlobalId((spec_name(&g.0, v)).into());
                }
            }
            Core::InstDict(g, _, iv) => {
                let base = g.0.strip_suffix("#self").unwrap_or(g.0.as_str());
                if let Some(&tparams) = self.inst_tparams.get(base) {
                    *iv = fit(iv, tparams).0.into();
                    *g = GlobalId((inst_name(base, iv)).into());
                }
            }
            Core::DictProj(_, i, site, _) => {
                if let Some(s) = site.take().filter(|site| !site.own.is_empty()) {
                    let own = fit(&s.own, s.own.len()).0;
                    if let Some(physical) = self
                        .slots
                        .get(s.class.as_str())
                        .and_then(|extra| extra.get(&(*i, own)))
                    {
                        *i = *physical;
                    }
                }
            }
            Core::Quote { body: Some(b), .. } => self.rename(b),
            Core::App(f, _) => self.rename(f),
            _ => {}
        }
        for k in child_slots(e) {
            self.rename(k);
        }
    }
}

/// A dictionary copy's construction unit: the instance itself when it
/// has no parameters of its own.
fn inst_name(id: &str, iv: &[Class]) -> String {
    if iv.is_empty() {
        id.to_string()
    } else {
        spec_name(id, iv)
    }
}

#[crate::grows_stack]
fn max_local_id(e: &Core, acc: &mut usize) {
    match e {
        Core::Var(l) => *acc = (*acc).max(l.0),
        Core::Let(l, _, v, b) => {
            *acc = (*acc).max(l.0);
            max_local_id(v, acc);
            max_local_id(b, acc);
        }
        Core::LazyInit(l, v) | Core::BoxInit(l, v, _) | Core::RefSet(l, v, _) => {
            *acc = (*acc).max(l.0);
            max_local_id(v, acc);
        }
        Core::Case { scrut, alts } => {
            max_local_id(scrut, acc);
            for a in alts {
                match &a.pat {
                    crate::core::CPat::Var(l, _) => *acc = (*acc).max(l.0),
                    crate::core::CPat::Con { fields, .. } => {
                        for l in fields {
                            *acc = (*acc).max(l.0);
                        }
                    }
                    crate::core::CPat::Wild => {}
                }
                max_local_id(&a.body, acc);
            }
        }
        Core::App(f, args) => {
            max_local_id(f, acc);
            for a in args {
                max_local_id(a, acc);
            }
        }
        Core::Quote { body: Some(b), .. } => max_local_id(b, acc),
        _ => {
            for k in child_slots_imm(e) {
                max_local_id(k, acc);
            }
        }
    }
}

/// Lower active polymorphic pointer-tagged niche constructors and `Case` matches
/// inside `f` after its class vector has been substituted (Tier 1C).
fn lower_poly_niche_fn(f: &mut FnDef, program: &Program) {
    if program.poly_niche.is_empty() {
        return;
    }
    let mut next_local = f.params.len();
    max_local_id(&f.body, &mut next_local);
    next_local += 1;
    rewrite_poly_niche(&mut f.body, program, &mut next_local);
}

#[crate::grows_stack]
fn rewrite_poly_niche(
    e: &mut Core,
    program: &Program,
    next_local: &mut usize,
) {
    use crate::core::{CBranch, CPat, CmpOp, LocalId, PolyNicheCtor, PrimOp, WordOp};
    // Handle `Core::App` before recursing into `head` so a nullary `Ctor`
    // applied to `[]` is rewritten whole rather than leaving `App(Int(0), [])`.
    match e {
        Core::App(head, args) => {
            for a in args.iter_mut() {
                rewrite_poly_niche(a, program, next_local);
            }
            if let Core::Ctor(g, classes) = &**head {
                if let Some((dname, cplan)) = program.poly_niche_ctors.get(g.0.as_str()) {
                    if program.poly_niche.get(dname).is_some_and(|p| p.active(classes)) {
                        match (args.len(), cplan) {
                            (0, PolyNicheCtor::Nullary { sentinel }) => {
                                *e = Core::Int(*sentinel);
                                return;
                            }
                            (1, PolyNicheCtor::Ptr { ptr_tag, .. }) => {
                                let arg = std::mem::replace(&mut args[0], Core::Unit);
                                *e = if *ptr_tag == 0 {
                                    arg
                                } else {
                                    Core::App(
                                        Box::new(Core::Prim(PrimOp::WordOp { op: WordOp::TagOr })),
                                        vec![arg, Core::Int(*ptr_tag)],
                                    )
                                };
                                return;
                            }
                            _ => {}
                        }
                    }
                }
            }
            rewrite_poly_niche(head, program, next_local);
            return;
        }
        Core::Ctor(g, classes) => {
            if let Some((dname, PolyNicheCtor::Nullary { sentinel })) =
                program.poly_niche_ctors.get(g.0.as_str())
            {
                if program.poly_niche.get(dname).is_some_and(|p| p.active(classes)) {
                    *e = Core::Int(*sentinel);
                    return;
                }
            }
            return;
        }
        Core::Quote { body: Some(b), .. } => {
            rewrite_poly_niche(b, program, next_local);
            return;
        }
        _ => {
            for k in child_slots(e) {
                rewrite_poly_niche(k, program, next_local);
            }
        }
    }
    if let Core::Case { scrut, alts } = e {
        let marker = if let Core::App(head, args) = &**scrut {
            if args.len() == 1 {
                if let Core::Global(g, classes) = &**head {
                    g.0.strip_prefix("$poly_niche_scrut$")
                        .map(|dname| (dname.to_string(), classes.clone()))
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        let Some((dname, classes)) = marker else { return; };
        let inner = if let Core::App(_, args) = &mut **scrut {
            std::mem::replace(&mut args[0], Core::Unit)
        } else {
            unreachable!()
        };
        let active_plan = program
            .poly_niche
            .get(&dname)
            .filter(|p| p.active(&classes));
        let Some(plan) = active_plan else {
            *scrut = Box::new(inner);
            return;
        };
        let (scrut_var, wrap_let) = match &inner {
            Core::Var(l) => (*l, false),
            _ => {
                let l = LocalId(*next_local);
                *next_local += 1;
                (l, true)
            }
        };
        let mut nullary_arms: Vec<(i64, Core)> = Vec::new();
        let mut ptr_arms: Vec<(i64, bool, LocalId, Class, Core)> = Vec::new();
        let mut wild_arm: Option<Core> = None;
        for alt in std::mem::take(alts) {
            let body = *alt.body;
            match alt.pat {
                CPat::Wild => wild_arm = Some(body),
                CPat::Var(x, cls) => {
                    wild_arm = Some(Core::Let(
                        x,
                        cls,
                        Box::new(Core::Var(scrut_var)),
                        Box::new(body),
                    ));
                }
                CPat::Con { tag, fields, classes } => {
                    if let Some((_, _, cplan)) = plan.by_tag.iter().find(|(t, _, _)| *t == tag) {
                        match cplan {
                            PolyNicheCtor::Nullary { sentinel } => {
                                nullary_arms.push((*sentinel, body));
                            }
                            PolyNicheCtor::Ptr { ptr_tag, check_nonnull } => {
                                let slot = fields[0];
                                let cls = classes.first().copied().unwrap_or(Class::Obj);
                                ptr_arms.push((*ptr_tag, *check_nonnull, slot, cls, body));
                            }
                        }
                    }
                }
            }
        }
        let word_cmp = |op: CmpOp, lhs: Core, rhs: i64| -> Core {
            Core::App(
                Box::new(Core::Prim(PrimOp::WordCmp { op, unsigned: false })),
                vec![lhs, Core::Int(rhs)],
            )
        };
        let bind_ptr = |ptr_tag: i64, slot: LocalId, cls: Class, body: Core| -> Core {
            let rhs = if ptr_tag == 0 {
                Core::Var(scrut_var)
            } else {
                Core::App(
                    Box::new(Core::Prim(PrimOp::WordOp { op: WordOp::Untag })),
                    vec![Core::Var(scrut_var), Core::Int(!6i64)],
                )
            };
            Core::Let(slot, cls, Box::new(rhs), Box::new(body))
        };
        let mut acc = if let Some(w) = wild_arm {
            w
        } else if let Some((ptag, _, slot, cls, body)) = ptr_arms.pop() {
            bind_ptr(ptag, slot, cls, body)
        } else if let Some((_, body)) = nullary_arms.pop() {
            body
        } else {
            Core::Fault
        };
        while let Some((ptag, check_nonnull, slot, cls, body)) = ptr_arms.pop() {
            let bound = bind_ptr(ptag, slot, cls, body);
            let masked = Core::App(
                Box::new(Core::Prim(PrimOp::WordOp { op: WordOp::TestMask })),
                vec![Core::Var(scrut_var), Core::Int(7)],
            );
            let mut checks = vec![word_cmp(CmpOp::Eq, masked, ptag)];
            if check_nonnull {
                checks.push(word_cmp(CmpOp::Ne, Core::Var(scrut_var), 0));
            }
            let cond = checks
                .into_iter()
                .rev()
                .reduce(|rhs, lhs| {
                    Core::If(Box::new(lhs), CBranch::new(rhs), CBranch::new(Core::Bool(false)))
                })
                .expect("ptr_arms always has at least one check");
            acc = Core::If(Box::new(cond), CBranch::new(bound), CBranch::new(acc));
        }
        while let Some((sentinel, body)) = nullary_arms.pop() {
            acc = Core::If(
                Box::new(word_cmp(CmpOp::Eq, Core::Var(scrut_var), sentinel)),
                CBranch::new(body),
                CBranch::new(acc),
            );
        }
        *e = if wrap_let {
            Core::Let(scrut_var, Class::TObj, Box::new(inner), Box::new(acc))
        } else {
            acc
        };
    }
}

/// Collect and emit the reached copies; `report` records them.
pub fn specialize(program: &Program, report: &mut OptReport) -> Program {
    specialize_with_roots(program, report, &[], None, None)
}

fn specialize_with_roots(program: &Program, report: &mut OptReport, roots: &[ObjectRoot],
    families: Option<&mut Vec<MethodFamily>>, mut origins: Option<&mut CollectorOrigins>) -> Program {
    let mut cx = Cx {
        fns: program.fns.iter().map(|f| (f.id.0.as_str(), f)).collect(),
        insts: program.instances.iter().map(|i| (i.id.0.as_str(), i)).collect(),
        pinned: {
            let mut set: HashSet<&str> = program.foreigns.values().map(|p| p.unit.as_str()).collect();
            if let crate::core::GlobalAllocatorPlan::Custom { alloc_fn, free_fn, realloc_fn } =
                &program.global_allocator
            {
                set.insert(alloc_fn.as_str());
                set.insert(free_fn.as_str());
                if let Some(rf) = realloc_fn {
                    set.insert(rf.as_str());
                }
            }
            set
        },
        poly_niche_ctors: program.poly_niche_ctors.keys().map(|s| s.as_str()).collect(),
        units: BTreeMap::new(),
        inst_copies: BTreeMap::new(),
        by_class: BTreeMap::new(),
        own: BTreeMap::new(),
        ctors: BTreeMap::new(),
        siblings: {
            let mut by_type: HashMap<&str, Vec<&str>> = HashMap::new();
            for f in program.fns.iter().filter(|f| f.ctor.is_some()) {
                if let Some(d) = f.repr.data.as_deref() {
                    by_type.entry(d).or_default().push(f.id.0.as_str());
                }
            }
            by_type
        },
        work: Vec::new(),
        unrecorded: 0,
    };
    for root in roots {
        match root {
            ObjectRoot::Unit { symbol, classes } => {
                if cx.generic(symbol).is_some() { cx.reach_unit(symbol, classes.clone()); }
                else { cx.reach_ctor(symbol, classes); }
            }
            ObjectRoot::Dictionary { symbol, classes } => {
                if cx.inst_copies.entry(symbol.clone()).or_default().insert(classes.clone()) {
                    cx.work.push(Item::Inst(symbol.clone(), classes.clone()));
                }
            }
            ObjectRoot::Method { class, slot, own } => {
                cx.own.entry(class.clone()).or_default().entry(*slot).or_default().insert(own.clone());
            }
        }
    }
    for f in &program.fns {
        if cx.generic(&f.id.0).is_none() {
            cx.scan(&f.body);
        }
    }
    cx.drain();
    cx.fill_defaults();

    let mut slots: HashMap<&str, MethodSlots> = HashMap::new();
    for (class, dicts) in &cx.by_class {
        if let Some((id, _)) = dicts.iter().next() {
            let declared = cx.insts[id.as_str()].method_count;
            let extras = cx.extras(class).enumerate().map(|(offset, (logical, own))| {
                ((logical, own.clone()), declared + offset)
            }).collect();
            slots.insert(class, extras);
        }
    }

    // Both unit lists are rebuilt below from the collector's decisions, so
    // the skeleton avoids copying every body only to drop it.
    let mut out = program.skeleton();
    let mut unit_demands = std::mem::take(&mut cx.units);
    let mut constructor_demands = std::mem::take(&mut cx.ctors);
    for f in &program.fns {
        if cx.generic(&f.id.0).is_some() {
            for v in unit_demands.remove(f.id.0.as_str()).unwrap_or_default() {
                let mut copy = f.clone();
                copy.id = GlobalId((spec_name(&f.id.0, &v)).into());
                subst_classes(&mut copy.body, &v);
                lower_poly_niche_fn(&mut copy, program);
                cx.rename(&mut copy.body, &slots);
                copy.repr.params = crate::repr::subst_all(&copy.repr.params, &v);
                copy.repr.result = copy.repr.result.map(|c| c.subst(&v));
                copy.repr.tparams = 0;
                if let Some(crate::core::PrimOp::Ad { classes, .. } | crate::core::PrimOp::Array { classes, .. } | crate::core::PrimOp::ArrayCompute { classes, .. } | crate::core::PrimOp::Stm { classes, .. } | crate::core::PrimOp::MVar { classes, .. } | crate::core::PrimOp::RwLock { classes, .. } | crate::core::PrimOp::Channel { classes, .. } | crate::core::PrimOp::Slots { classes, .. } | crate::core::PrimOp::Alloc { classes, .. }) = &mut copy.prim {
                    *classes = [v.first().copied().unwrap_or(Class::Raw), v.get(1).copied().unwrap_or(Class::Raw)];
                }
                report.versions.push(copy.id.0.to_string());
                if let Some(origins) = origins.as_deref_mut() {
                    origins.projection.copy_unit(&f.id, &copy);
                    origins.entries.push(CollectorOrigin {
                        residual: copy.id.clone(), original: f.id.clone(), classes: v,
                    });
                }
                out.fns.push(copy);
            }
        } else if cx.ctor_generic(&f.id.0).is_some() {
            // A constructor unit has no body to rename: its copies differ
            // in their field classes alone (or become 1-word niche functions
            // when a polymorphic pointer-tagged niche plan activates).
            for v in constructor_demands.remove(f.id.0.as_str()).unwrap_or_default() {
                let mut copy = f.clone();
                copy.id = GlobalId((spec_name(&f.id.0, &v)).into());
                copy.repr.params = crate::repr::subst_all(&copy.repr.params, &v);
                copy.repr.result = copy.repr.result.map(|c| c.subst(&v));
                copy.repr.fields = crate::repr::subst_all(&copy.repr.fields, &v);
                copy.repr.tparams = 0;
                if let Some((dname, cplan)) = program.poly_niche_ctors.get(f.id.0.as_str()) {
                    if program.poly_niche.get(dname).is_some_and(|p| p.active(&v)) {
                        copy.ctor = None;
                        copy.repr.result = Some(Class::TObj);
                        copy.repr.fields.clear();
                        copy.body = match cplan {
                            crate::core::PolyNicheCtor::Nullary { sentinel } => Core::Int(*sentinel),
                            crate::core::PolyNicheCtor::Ptr { ptr_tag, .. } => {
                                if *ptr_tag == 0 {
                                    Core::Var(crate::core::LocalId(0))
                                } else {
                                    Core::App(
                                        Box::new(Core::Prim(crate::core::PrimOp::WordOp {
                                            op: crate::core::WordOp::TagOr,
                                        })),
                                        vec![Core::Var(crate::core::LocalId(0)), Core::Int(*ptr_tag)],
                                    )
                                }
                            }
                        };
                    }
                }
                report.versions.push(copy.id.0.to_string());
                if let Some(origins) = origins.as_deref_mut() {
                    origins.projection.copy_unit(&f.id, &copy);
                    origins.entries.push(CollectorOrigin {
                        residual: copy.id.clone(), original: f.id.clone(), classes: v,
                    });
                }
                out.fns.push(copy);
            }
        } else {
            let mut kept = f.clone();
            lower_poly_niche_fn(&mut kept, program);
            cx.rename(&mut kept.body, &slots);
            if let Some(origins) = origins.as_deref_mut() {
                origins.projection.copy_unit(&f.id, &kept);
                origins.entries.push(CollectorOrigin {
                    residual: kept.id.clone(), original: f.id.clone(), classes: Vec::new(),
                });
            }
            out.fns.push(kept);
        }
    }

    for inst in &program.instances {
        let Some(ivs) = cx.inst_copies.get(inst.id.0.as_str()) else {
            // An unreached dictionary whose methods are all monomorphic
            // roots stays emitted as it was; any other would name generic
            // bodies that are no longer emitted.
            if inst.tparams == 0 && inst.own.iter().all(|k| *k == 0) {
                out.instances.push(inst.clone());
            }
            continue;
        };
        for iv in ivs {
            let mut methods: Vec<GlobalId> = (0..inst.methods.len())
                .map(|i| {
                    let mut v = iv.clone();
                    v.extend(cx.declared_own(inst, i));
                    cx.method_name(&inst.methods[i], &v)
                })
                .collect();
            if let Some(extras) = slots.get(inst.class.as_str()) {
                for (i, o) in extras.keys() {
                    let mut v = iv.clone();
                    v.extend(o.iter().copied());
                    methods.push(cx.method_name(&inst.methods[*i], &v));
                }
            }
            let mut copy = inst.clone();
            copy.id = GlobalId((inst_name(&inst.id.0, iv)).into());
            copy.method_count = methods.len();
            copy.methods = methods;
            if !iv.is_empty() {
                report.versions.push(copy.id.0.to_string());
            }
            out.instances.push(copy);
        }
    }
    report.versions.sort();
    report.unrecorded = cx.unrecorded;
    if let Some(families) = families {
        let mut defining = HashMap::new();
        for instance in &program.instances {
            defining.entry(instance.class.as_str()).or_insert(instance);
        }
        let emitted: BTreeSet<_> = out.instances.iter().map(|i| &i.class).collect();
        for class in emitted {
            let inst = defining[class.as_str()];
            let mut entries: Vec<_> = (0..inst.method_count).map(|i|
                MethodSlot { logical: i, physical: i, own: cx.declared_own(inst, i) }).collect();
            entries.extend(cx.extras(class).enumerate().map(|(index, (logical, own))|
                MethodSlot { logical, physical: inst.method_count + index, own: own.clone() }));
            families.push(MethodFamily { class: class.clone(), declared_methods: inst.method_count, slots: entries });
        }
    }
    if let Some(origins) = origins.as_deref_mut() {
        origins.entries.sort_unstable_by(|left, right| left.residual.0.cmp(&right.residual.0));
    }
    bind_imported_copies(&mut out);
    out
}

/// Specialize a library for demands recorded by its consumer, returning the
/// exact logical-to-physical class method families used by the collector.
pub fn optimize_object(program: &Program, profile: &crate::core::TargetProfile, roots: &[ObjectRoot])
    -> crate::Result<(Program, OptReport, Vec<MethodFamily>)> {
    optimize_object_with(program, profile, roots, &crate::simplify::SimplifyOptions::default())
}

/// [`optimize_object`] with an explicit simplifier budget
/// (`--max-simplifier-iterations` and the direct-dictionary switch).
pub fn optimize_object_with(
    program: &Program,
    profile: &crate::core::TargetProfile,
    roots: &[ObjectRoot],
    simplifier: &crate::simplify::SimplifyOptions,
) -> crate::Result<(Program, OptReport, Vec<MethodFamily>)> {
    optimize_object_with_foreign(program, profile, roots, &[], simplifier)
}

/// [`optimize_object_with`] with a foreign body table: units this program
/// calls but does not define, whose unfoldings came from an interface
/// optimisation artifact (`crate::ifaceopt`). The inliner copies them at
/// their call sites and no unit is emitted for them.
pub fn optimize_object_with_foreign(
    program: &Program,
    profile: &crate::core::TargetProfile,
    roots: &[ObjectRoot],
    foreign: &[crate::core::FnDef],
    simplifier: &crate::simplify::SimplifyOptions,
) -> crate::Result<(Program, OptReport, Vec<MethodFamily>)> {
    optimize_object_with_foreign_impl(program, profile, roots, foreign, simplifier, None)
}

pub(crate) fn optimize_object_with_foreign_and_origins(
    program: &Program,
    profile: &crate::core::TargetProfile,
    roots: &[ObjectRoot],
    foreign: &[crate::core::FnDef],
    simplifier: &crate::simplify::SimplifyOptions,
) -> crate::Result<(Program, OptReport, Vec<MethodFamily>, CollectorOrigins)> {
    let mut origins = CollectorOrigins::new(program);
    let (program, report, families) = optimize_object_with_foreign_impl(
        program, profile, roots, foreign, simplifier, Some(&mut origins))?;
    Ok((program, report, families, origins))
}

fn optimize_object_with_foreign_impl(
    program: &Program,
    profile: &crate::core::TargetProfile,
    roots: &[ObjectRoot],
    foreign: &[crate::core::FnDef],
    simplifier: &crate::simplify::SimplifyOptions,
    mut origins: Option<&mut CollectorOrigins>,
) -> crate::Result<(Program, OptReport, Vec<MethodFamily>)> {
    validate_object_roots(program, roots)?;
    let (residual, mut report) = crate::core::optimize_with_projection(program, profile, origins.as_deref_mut().map(|o| &mut o.projection))?;
    validate_object_roots(&residual, roots)?;
    let mut families = Vec::new();
    let mut out = specialize_with_roots(&residual, &mut report, roots, Some(&mut families), origins.as_deref_mut());
    crate::multiversion::apply_with_projection(&mut out, profile, origins.as_deref_mut().map(|o| &mut o.projection));
    crate::simplify::simplify_with_foreign_and_projection(&mut out, foreign, simplifier, &mut report.simplify, origins.as_deref_mut().map(|o| &mut o.projection));
    if report.unrecorded != 0 {
        return Err(crate::Error::plain(format!("object specialization has {} unrecorded representation arguments", report.unrecorded)));
    }
    Ok((out, report, families))
}

/// The driver's optimization step: driving and rewriting
/// (`crate::core::optimize`), then the collector over the residual, then
/// the Core simplifier (`crate::simplify`) on the specialized program, so
/// reference counting in `crate::rc` balances the simplified bodies.
pub fn optimize(
    program: &Program,
    profile: &crate::core::TargetProfile,
) -> crate::Result<(Program, OptReport)> {
    optimize_with(program, profile, &crate::simplify::SimplifyOptions::default())
}

/// [`optimize`] with an explicit simplifier budget.
pub fn optimize_with(
    program: &Program,
    profile: &crate::core::TargetProfile,
    simplifier: &crate::simplify::SimplifyOptions,
) -> crate::Result<(Program, OptReport)> {
    optimize_with_foreign(program, profile, &[], simplifier)
}

/// [`optimize_with`] with a foreign body table (see
/// [`optimize_object_with_foreign`]).
pub fn optimize_with_foreign(
    program: &Program,
    profile: &crate::core::TargetProfile,
    foreign: &[crate::core::FnDef],
    simplifier: &crate::simplify::SimplifyOptions,
) -> crate::Result<(Program, OptReport)> {
    optimize_with_foreign_impl(program, profile, foreign, simplifier, None)
}

/// Owned variant of [`optimize_with_foreign`] that drops the input program as
/// soon as core optimization produces its residual, and drops the residual as
/// soon as specialization finishes, keeping at most one full `Program` live
/// during multiversioning and simplification.
fn specialize_with_roots_owned(mut program: Program, report: &mut OptReport) -> Program {
    let (rename_info, mut unit_demands, mut constructor_demands, new_instances, unrecorded) = {
        let mut cx = Cx {
            fns: program.fns.iter().map(|f| (f.id.0.as_str(), f)).collect(),
            insts: program.instances.iter().map(|i| (i.id.0.as_str(), i)).collect(),
            pinned: {
                let mut set: HashSet<&str> = program.foreigns.values().map(|p| p.unit.as_str()).collect();
                if let crate::core::GlobalAllocatorPlan::Custom { alloc_fn, free_fn, realloc_fn } =
                    &program.global_allocator
                {
                    set.insert(alloc_fn.as_str());
                    set.insert(free_fn.as_str());
                    if let Some(rf) = realloc_fn {
                        set.insert(rf.as_str());
                    }
                }
                set
            },
            poly_niche_ctors: program.poly_niche_ctors.keys().map(|s| s.as_str()).collect(),
            units: BTreeMap::new(),
            inst_copies: BTreeMap::new(),
            by_class: BTreeMap::new(),
            own: BTreeMap::new(),
            ctors: BTreeMap::new(),
            siblings: {
                let mut by_type: HashMap<&str, Vec<&str>> = HashMap::new();
                for f in program.fns.iter().filter(|f| f.ctor.is_some()) {
                    if let Some(d) = f.repr.data.as_deref() {
                        by_type.entry(d).or_default().push(f.id.0.as_str());
                    }
                }
                by_type
            },
            work: Vec::new(),
            unrecorded: 0,
        };
        for f in &program.fns {
            if cx.generic(&f.id.0).is_none() {
                cx.scan(&f.body);
            }
        }
        cx.drain();
        cx.fill_defaults();

        let mut slots: HashMap<&str, MethodSlots> = HashMap::new();
        for (class, dicts) in &cx.by_class {
            if let Some((id, _)) = dicts.iter().next() {
                let declared = cx.insts[id.as_str()].method_count;
                let extras = cx
                    .extras(class)
                    .enumerate()
                    .map(|(offset, (logical, own))| ((logical, own.clone()), declared + offset))
                    .collect();
                slots.insert(class, extras);
            }
        }

        let mut new_instances = Vec::new();
        for inst in &program.instances {
            let Some(ivs) = cx.inst_copies.get(inst.id.0.as_str()) else {
                if inst.tparams == 0 && inst.own.iter().all(|k| *k == 0) {
                    new_instances.push(inst.clone());
                }
                continue;
            };
            for iv in ivs {
                let mut methods: Vec<GlobalId> = (0..inst.methods.len())
                    .map(|i| {
                        let mut v = iv.clone();
                        v.extend(cx.declared_own(inst, i));
                        cx.method_name(&inst.methods[i], &v)
                    })
                    .collect();
                if let Some(extras) = slots.get(inst.class.as_str()) {
                    for (i, o) in extras.keys() {
                        let mut v = iv.clone();
                        v.extend(o.iter().copied());
                        methods.push(cx.method_name(&inst.methods[*i], &v));
                    }
                }
                let mut copy = inst.clone();
                copy.id = GlobalId((inst_name(&inst.id.0, iv)).into());
                copy.method_count = methods.len();
                copy.methods = methods;
                if !iv.is_empty() {
                    report.versions.push(copy.id.0.to_string());
                }
                new_instances.push(copy);
            }
        }

        let mut generic_tparams = HashMap::new();
        let mut ctor_generic_tparams = HashMap::new();
        for f in &program.fns {
            if let Some(gf) = cx.generic(&f.id.0) {
                generic_tparams.insert(f.id.0.to_string(), gf.repr.tparams);
            } else if let Some(cf) = cx.ctor_generic(&f.id.0) {
                ctor_generic_tparams.insert(f.id.0.to_string(), cf.repr.tparams);
            }
        }
        let inst_tparams: HashMap<String, usize> = program
            .instances
            .iter()
            .map(|i| (i.id.0.to_string(), i.tparams))
            .collect();
        let owned_slots: HashMap<String, MethodSlots> = slots
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        let unit_demands = std::mem::take(&mut cx.units);
        let constructor_demands = std::mem::take(&mut cx.ctors);
        let unrecorded = cx.unrecorded;
        (
            RenameInfo {
                generic_tparams,
                ctor_generic_tparams,
                inst_tparams,
                slots: owned_slots,
            },
            unit_demands,
            constructor_demands,
            new_instances,
            unrecorded,
        )
    };

    let old_fns = std::mem::take(&mut program.fns);
    program.instances = new_instances;
    let mut new_fns = Vec::with_capacity(old_fns.len());
    for mut f in old_fns {
        if rename_info.generic_tparams.contains_key(f.id.0.as_str()) {
            let demands = unit_demands.remove(f.id.0.as_str()).unwrap_or_default();
            let total = demands.len();
            let orig_id = f.id.0.to_string();
            for (idx, v) in demands.into_iter().enumerate() {
                let mut copy = if idx + 1 == total { f.clone() } else { f.clone() };
                copy.id = GlobalId((spec_name(&orig_id, &v)).into());
                subst_classes(&mut copy.body, &v);
                lower_poly_niche_fn(&mut copy, &program);
                rename_info.rename(&mut copy.body);
                copy.repr.params = crate::repr::subst_all(&copy.repr.params, &v);
                copy.repr.result = copy.repr.result.map(|c| c.subst(&v));
                copy.repr.tparams = 0;
                if let Some(
                    crate::core::PrimOp::Ad { classes, .. }
                    | crate::core::PrimOp::Array { classes, .. }
                    | crate::core::PrimOp::ArrayCompute { classes, .. }
                    | crate::core::PrimOp::Stm { classes, .. }
                    | crate::core::PrimOp::MVar { classes, .. }
                    | crate::core::PrimOp::RwLock { classes, .. }
                    | crate::core::PrimOp::Channel { classes, .. }
                    | crate::core::PrimOp::Slots { classes, .. }
                    | crate::core::PrimOp::Alloc { classes, .. },
                ) = &mut copy.prim
                {
                    *classes = [
                        v.first().copied().unwrap_or(Class::Raw),
                        v.get(1).copied().unwrap_or(Class::Raw),
                    ];
                }
                report.versions.push(copy.id.0.to_string());
                new_fns.push(copy);
            }
        } else if rename_info.ctor_generic_tparams.contains_key(f.id.0.as_str()) {
            let orig_id = f.id.0.to_string();
            for v in constructor_demands.remove(orig_id.as_str()).unwrap_or_default() {
                let mut copy = f.clone();
                copy.id = GlobalId((spec_name(&orig_id, &v)).into());
                copy.repr.params = crate::repr::subst_all(&copy.repr.params, &v);
                copy.repr.result = copy.repr.result.map(|c| c.subst(&v));
                copy.repr.fields = crate::repr::subst_all(&copy.repr.fields, &v);
                copy.repr.tparams = 0;
                if let Some((dname, cplan)) = program.poly_niche_ctors.get(orig_id.as_str()) {
                    if program.poly_niche.get(dname).is_some_and(|p| p.active(&v)) {
                        copy.ctor = None;
                        copy.repr.result = Some(Class::TObj);
                        copy.repr.fields.clear();
                        copy.body = match cplan {
                            crate::core::PolyNicheCtor::Nullary { sentinel } => Core::Int(*sentinel),
                            crate::core::PolyNicheCtor::Ptr { ptr_tag, .. } => {
                                if *ptr_tag == 0 {
                                    Core::Var(crate::core::LocalId(0))
                                } else {
                                    Core::App(
                                        Box::new(Core::Prim(crate::core::PrimOp::WordOp {
                                            op: crate::core::WordOp::TagOr,
                                        })),
                                        vec![
                                            Core::Var(crate::core::LocalId(0)),
                                            Core::Int(*ptr_tag),
                                        ],
                                    )
                                }
                            }
                        };
                    }
                }
                report.versions.push(copy.id.0.to_string());
                new_fns.push(copy);
            }
        } else {
            lower_poly_niche_fn(&mut f, &program);
            rename_info.rename(&mut f.body);
            new_fns.push(f);
        }
    }
    program.fns = new_fns;
    report.versions.sort();
    report.unrecorded = unrecorded;
    bind_imported_copies(&mut program);
    program
}

/// A polymorphic unit a linked package object defines, which this program
/// knows only by its interface, has no body here to copy (unless its
/// template came with the package and was copied above). Each remaining
/// reference at a concrete class vector names the copy the object defines
/// for its own use at that vector, as a copy made here would be named. A
/// vector the object has no copy for stays as written, and
/// [`unbound_imported_copies`] names it.
fn bind_imported_copies(program: &mut Program) {
    if program.imported_units.is_empty() {
        return;
    }
    let defined: HashSet<String> = program.fns.iter().map(|f| f.id.0.to_string()).collect();
    let imported = &program.imported_units;
    let copy = |unit: &GlobalId, classes: &[Class]| -> Option<GlobalId> {
        if classes.is_empty() || classes.iter().any(|c| c.is_param()) || defined.contains(&*unit.0) {
            return None;
        }
        let name = spec_name(&unit.0, classes);
        imported.contains_key(&name).then(|| GlobalId(name.into()))
    };
    #[crate::grows_stack]
    fn walk(e: &mut Core, copy: &dyn Fn(&GlobalId, &[Class]) -> Option<GlobalId>) {
        match e {
            Core::Global(g, v) => {
                if let Some(named) = copy(g, v) { *g = named; }
            }
            Core::Lam { fn_id, classes, .. } => {
                if let Some(named) = copy(fn_id, classes) { *fn_id = named; }
            }
            Core::Quote { body: Some(b), .. } => walk(b, copy),
            Core::App(f, _) => walk(f, copy),
            _ => {}
        }
        for k in child_slots(e) {
            walk(k, copy);
        }
    }
    let mut fns = std::mem::take(&mut program.fns);
    for f in &mut fns {
        walk(&mut f.body, &copy);
    }
    program.fns = fns;
}

/// The references to a polymorphic unit a linked package object owns at a
/// class vector neither its object defines nor this program could copy
/// (it has no template), each with that vector. Instantiating such a copy
/// from the package's template is slice 2b (design/interface-checking.md
/// section 4.9).
pub fn unbound_imported_copies(program: &Program) -> Vec<(String, Vec<Class>)> {
    if program.external_modules.is_empty() {
        return Vec::new();
    }
    let packages: HashSet<&str> = program.external_modules.iter().map(String::as_str).collect();
    let defined: HashSet<&str> = program.fns.iter().map(|f| &*f.id.0).collect();
    let mut out = BTreeSet::new();
    #[crate::grows_stack]
    fn walk(e: &Core, check: &mut dyn FnMut(&GlobalId, &[Class])) {
        match e {
            Core::Global(g, v) => check(g, v),
            Core::Lam { fn_id, classes, .. } => check(fn_id, classes),
            Core::Quote { body: Some(b), .. } => walk(b, check),
            Core::App(f, _) => walk(f, check),
            _ => {}
        }
        for k in child_slots_imm(e) {
            walk(k, check);
        }
    }
    let mut check = |unit: &GlobalId, classes: &[Class]| {
        if !classes.is_empty() && !defined.contains(&*unit.0) && !program.imported_units.contains_key(&*unit.0)
            && crate::core::symbol_in_modules(&unit.0, &packages)
        {
            out.insert((unit.0.to_string(), classes.to_vec()));
        }
    };
    for f in &program.fns {
        walk(&f.body, &mut check);
    }
    out.into_iter().collect()
}

pub fn optimize_with_foreign_owned(
    program: Program,
    profile: &crate::core::TargetProfile,
    foreign: &[crate::core::FnDef],
    simplifier: &crate::simplify::SimplifyOptions,
) -> crate::Result<(Program, OptReport)> {
    let (residual, mut report) = crate::core::optimize_with_projection_owned(program, profile, None)?;
    crate::driver::trim_allocator();
    let mut out = specialize_with_roots_owned(residual, &mut report);
    crate::driver::trim_allocator();
    crate::multiversion::apply_with_projection(&mut out, profile, None);
    crate::simplify::simplify_with_foreign_and_projection(
        &mut out,
        foreign,
        simplifier,
        &mut report.simplify,
        None,
    );
    Ok((out, report))
}

pub(crate) fn optimize_with_foreign_and_origins(
    program: &Program,
    profile: &crate::core::TargetProfile,
    foreign: &[crate::core::FnDef],
    simplifier: &crate::simplify::SimplifyOptions,
) -> crate::Result<(Program, OptReport, CollectorOrigins)> {
    let mut origins = CollectorOrigins::new(program);
    let (program, report) = optimize_with_foreign_impl(
        program, profile, foreign, simplifier, Some(&mut origins))?;
    Ok((program, report, origins))
}

fn optimize_with_foreign_impl(
    program: &Program,
    profile: &crate::core::TargetProfile,
    foreign: &[crate::core::FnDef],
    simplifier: &crate::simplify::SimplifyOptions,
    mut origins: Option<&mut CollectorOrigins>,
) -> crate::Result<(Program, OptReport)> {
    let (residual, mut report) = crate::core::optimize_with_projection(program, profile, origins.as_deref_mut().map(|o| &mut o.projection))?;
    let mut out = specialize_with_roots(&residual, &mut report, &[], None, origins.as_deref_mut());
    drop(residual);
    crate::multiversion::apply_with_projection(&mut out, profile, origins.as_deref_mut().map(|o| &mut o.projection));
    crate::simplify::simplify_with_foreign_and_projection(&mut out, foreign, simplifier, &mut report.simplify, origins.as_deref_mut().map(|o| &mut o.projection));
    Ok((out, report))
}
