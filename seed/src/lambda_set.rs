//! Lambda-set flow analysis and closed-set devirtualization (Brandon et al.,
//! PLDI 2023, *Better Defunctionalization through Lambda Set Specialization*,
//! adapted to Cinch's uniform ABI-10 closure layout).
//!
//! Direct higher-order calls and fixed-depth records of functions are eliminated
//! by `specialise-arguments` + `known-constructor` + `known-closure-call` in
//! `crate::simplify`. This pass handles the remaining common functional pattern:
//! closures stored inside recursive, multi-site, or homogeneous data structures
//! (`List (I64 -> I64)`, `Option (a -> b)`, `List Action`, trees, queues).
//!
//! Because every ABI-10 `KIND_CLOSURE` block already carries:
//! - word 0 (`+0`): `ptrtoint (ptr @"<fn_id>.app" to i64)` (exact target tag)
//! - word 1 (`+8`): `arity_words`
//! - word 2 (`+16`): `filled_words` (`env_len`)
//! - word `3 + j`: captured environment word `j`
//!
//! a whole-program 0-CFA flow analysis over the unified lattice
//! `AbsVal = { lams: LamSet, ctors: CtorSet }` can prove that an indirect call
//! `f a1 .. an` only ever receives closures from a small closed finite set
//! `S = { (fn_0, env_0), ..., (fn_{k-1}, env_{k-1}) }` (`1 <= k <= 4`), and
//! rewrite the call into direct `Core::ClosureIs` + `Core::ClosureEnv` + direct
//! `Core::Global(fn_i)` calls — without changing closure layouts, breaking
//! separate compilation, or adding any runtime overhead when `k == 1`. Subsequent
//! simplifier iterations then inline the devirtualized lambda bodies directly
//! into the consumer loop.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::core::{CAlt, CPat, Class, Core, FnDef, FnHints, FnMeta, GlobalId, JoinId, LocalId, PrimOp, Program, UnitRepr};

/// Maximum finite lambda set tracked before widening to `Unknown` (Top).
const MAX_LAM_SET: usize = 8;
/// Maximum finite constructor-site set tracked before widening to `Unknown`.
const MAX_CTOR_SET: usize = 32;
/// Maximum finite dictionary set tracked before widening to `Unknown`.
const MAX_DICT_SET: usize = 8;
/// Maximum closed lambda-set cardinality to devirtualize into a dispatch cascade.
const MAX_DEVIRT: usize = 4;
/// Maximum known targets for guarded devirtualization when an open/external
/// source also flows to the call site (`exhaustive: false`).
const MAX_GUARDED_DEVIRT: usize = 2;
/// Maximum fixed-point iterations over the program.
const MAX_FIXPOINT_ITERS: usize = 24;
/// Maximum polyvariant clones per source function.
const MAX_POLY_CLONES_PER_FN: usize = 4;
/// Maximum total polyvariant clones created in one pass.
const MAX_TOTAL_POLY_CLONES: usize = 32;
/// Maximum Core AST node count for a function eligible for polyvariant cloning.
const MAX_POLY_BODY_NODES: usize = 200;
/// Maximum constructor nesting depth in polyvariant call-site signatures.
const MAX_SIG_DEPTH: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct ClosureTarget {
    fn_id: String,
    env_len: usize,
    classes: Vec<Class>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum LamSet {
    Finite(BTreeSet<ClosureTarget>),
    /// External/unknown closures may flow here alongside up to `MAX_LAM_SET`
    /// explicitly observed local targets (enables guarded devirtualization).
    OpenWith(BTreeSet<ClosureTarget>),
    Unknown,
}

impl LamSet {
    fn bottom() -> Self {
        LamSet::Finite(BTreeSet::new())
    }

    fn open_empty() -> Self {
        LamSet::OpenWith(BTreeSet::new())
    }

    fn singleton(t: ClosureTarget) -> Self {
        let mut s = BTreeSet::new();
        s.insert(t);
        LamSet::Finite(s)
    }

    fn insert(&mut self, t: ClosureTarget) -> bool {
        match self {
            LamSet::Unknown => false,
            LamSet::Finite(s) | LamSet::OpenWith(s) => {
                if s.contains(&t) {
                    return false;
                }
                if s.len() + 1 > MAX_LAM_SET {
                    *self = LamSet::Unknown;
                    return true;
                }
                s.insert(t)
            }
        }
    }

    fn join_from(&mut self, other: &LamSet) -> bool {
        match (&mut *self, other) {
            (LamSet::Unknown, _) => false,
            (_, LamSet::Unknown) => {
                *self = LamSet::Unknown;
                true
            }
            (LamSet::Finite(a), LamSet::Finite(b)) => {
                let before = a.len();
                for t in b {
                    if !a.contains(t) {
                        if a.len() + 1 > MAX_LAM_SET {
                            *self = LamSet::Unknown;
                            return true;
                        }
                        a.insert(t.clone());
                    }
                }
                a.len() != before
            }
            (LamSet::OpenWith(a), LamSet::Finite(b))
            | (LamSet::OpenWith(a), LamSet::OpenWith(b)) => {
                let before = a.len();
                for t in b {
                    if !a.contains(t) {
                        if a.len() + 1 > MAX_LAM_SET {
                            *self = LamSet::Unknown;
                            return true;
                        }
                        a.insert(t.clone());
                    }
                }
                a.len() != before
            }
            (LamSet::Finite(a), LamSet::OpenWith(b)) => {
                let mut merged = std::mem::take(a);
                for t in b {
                    if !merged.contains(t) {
                        if merged.len() + 1 > MAX_LAM_SET {
                            *self = LamSet::Unknown;
                            return true;
                        }
                        merged.insert(t.clone());
                    }
                }
                *self = LamSet::OpenWith(merged);
                true
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct CtorSiteId(usize);

#[derive(Clone, Debug, PartialEq, Eq)]
enum CtorSet {
    Finite(BTreeSet<CtorSiteId>),
    Unknown,
}

impl CtorSet {
    fn bottom() -> Self {
        CtorSet::Finite(BTreeSet::new())
    }

    fn singleton(id: CtorSiteId) -> Self {
        let mut s = BTreeSet::new();
        s.insert(id);
        CtorSet::Finite(s)
    }

    fn join_from(&mut self, other: &CtorSet) -> bool {
        match (&mut *self, other) {
            (CtorSet::Unknown, _) => false,
            (_, CtorSet::Unknown) => {
                *self = CtorSet::Unknown;
                true
            }
            (CtorSet::Finite(a), CtorSet::Finite(b)) => {
                let before = a.len();
                for &id in b {
                    if !a.contains(&id) {
                        if a.len() + 1 > MAX_CTOR_SET {
                            *self = CtorSet::Unknown;
                            return true;
                        }
                        a.insert(id);
                    }
                }
                a.len() != before
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct DictTarget {
    inst_id: String,
    classes: Vec<Class>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DictSet {
    Finite(BTreeSet<DictTarget>),
    Unknown,
}

impl DictSet {
    fn bottom() -> Self {
        DictSet::Finite(BTreeSet::new())
    }

    fn singleton(t: DictTarget) -> Self {
        let mut s = BTreeSet::new();
        s.insert(t);
        DictSet::Finite(s)
    }

    fn join_from(&mut self, other: &DictSet) -> bool {
        match (&mut *self, other) {
            (DictSet::Unknown, _) => false,
            (_, DictSet::Unknown) => {
                *self = DictSet::Unknown;
                true
            }
            (DictSet::Finite(a), DictSet::Finite(b)) => {
                let before = a.len();
                for t in b {
                    if !a.contains(t) {
                        if a.len() + 1 > MAX_DICT_SET {
                            *self = DictSet::Unknown;
                            return true;
                        }
                        a.insert(t.clone());
                    }
                }
                a.len() != before
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AbsVal {
    lams: LamSet,
    ctors: CtorSet,
    dicts: DictSet,
}

impl AbsVal {
    fn bottom() -> Self {
        AbsVal { lams: LamSet::bottom(), ctors: CtorSet::bottom(), dicts: DictSet::bottom() }
    }

    fn top() -> Self {
        AbsVal { lams: LamSet::open_empty(), ctors: CtorSet::Unknown, dicts: DictSet::Unknown }
    }

    fn lam(t: ClosureTarget) -> Self {
        AbsVal { lams: LamSet::singleton(t), ctors: CtorSet::bottom(), dicts: DictSet::bottom() }
    }

    fn ctor(id: CtorSiteId) -> Self {
        AbsVal { lams: LamSet::bottom(), ctors: CtorSet::singleton(id), dicts: DictSet::bottom() }
    }

    fn dict(t: DictTarget) -> Self {
        AbsVal { lams: LamSet::bottom(), ctors: CtorSet::bottom(), dicts: DictSet::singleton(t) }
    }

    fn join_from(&mut self, other: &AbsVal) -> bool {
        let a = self.lams.join_from(&other.lams);
        let b = self.ctors.join_from(&other.ctors);
        let c = self.dicts.join_from(&other.dicts);
        a || b || c
    }
}

struct CtorSite {
    tag: usize,
    arity: usize,
    fields: Vec<AbsVal>,
}

/// Whether `op` is a pure scalar primitive whose return value is never a
/// closure or ADT block and whose arguments never escape as closures.
fn is_pure_scalar_prim(op: PrimOp) -> bool {
    matches!(
        op,
        PrimOp::Arith { .. }
            | PrimOp::Neg { .. }
            | PrimOp::Bit { .. }
            | PrimOp::BitNot { .. }
            | PrimOp::BitScan { .. }
            | PrimOp::Rotate { .. }
            | PrimOp::Shift { .. }
            | PrimOp::Cmp { .. }
            | PrimOp::NotBool
            | PrimOp::AndBool
            | PrimOp::OrBool
            | PrimOp::EqBool
            | PrimOp::NeBool
            | PrimOp::Nat(_)
            | PrimOp::Int(_)
            | PrimOp::CharToU32
            | PrimOp::Bound { .. }
            | PrimOp::Sym(_)
            | PrimOp::WordCmp { .. }
            | PrimOp::WordOp {
                op: crate::core::WordOp::TestMask
                    | crate::core::WordOp::And
                    | crate::core::WordOp::Or
                    | crate::core::WordOp::Shl
                    | crate::core::WordOp::Shr
                    | crate::core::WordOp::Ushr
                    | crate::core::WordOp::Add
                    | crate::core::WordOp::Sub
                    | crate::core::WordOp::NanCanon,
            }
    )
}

fn is_single_word_concrete(c: Class) -> bool {
    matches!(c, Class::Raw | Class::Obj | Class::TObj)
}

struct FnInfo {
    arity: usize,
    params: Vec<Class>,
    result: Option<Class>,
    definable: bool,
}

struct InstInfo {
    subdict_count: usize,
    methods: Vec<String>,
    tparams: usize,
    own: Vec<usize>,
}

struct Analyzer {
    /// Function metadata for every locally defined unit in `program.fns`.
    fns: HashMap<String, FnInfo>,
    /// Instance dictionary metadata: instance id -> methods & subdict count.
    instances: HashMap<String, InstInfo>,
    /// Constructor metadata: ctor unit name -> (tag, arity).
    ctors: HashMap<String, (usize, usize)>,
    /// Constructor allocation sites indexed by AST pointer address during the
    /// read-only analysis pass.
    site_by_ptr: HashMap<usize, CtorSiteId>,
    sites: Vec<CtorSite>,
    /// Per-unit local abstract values (indices `0..arity` are parameters).
    locals: HashMap<String, HashMap<LocalId, AbsVal>>,
    /// Per-unit join-point parameter abstract values.
    join_params: HashMap<String, HashMap<(JoinId, usize), AbsVal>>,
    /// Per-unit return abstract values.
    returns: HashMap<String, AbsVal>,
    /// Whether any lattice entry grew during the current fixed-point iteration.
    changed: bool,
    /// Closure targets already marked as escaped (their remaining params are `Top`).
    escaped_lams: HashSet<(String, usize)>,
    /// Constructor sites already marked as escaped (their fields have escaped).
    escaped_sites: HashSet<CtorSiteId>,
    /// Entry/export/method/foreign/quoted roots seeded at Top.
    top_units: HashSet<String>,
}

impl Analyzer {
    fn new(program: &Program) -> Self {
        let mut fns = HashMap::new();
        let mut ctors = HashMap::new();
        for f in &program.fns {
            if let Some((tag, arity)) = f.ctor {
                ctors.insert(f.id.0.clone(), (tag, arity));
            }
            let definable = f.prim.is_none() && f.ctor.is_none() && !f.meta.prim_body;
            fns.insert(
                f.id.0.clone(),
                FnInfo {
                    arity: f.params.len(),
                    params: f.repr.params.clone(),
                    result: f.repr.result,
                    definable,
                },
            );
        }
        let mut instances = HashMap::new();
        for inst in &program.instances {
            instances.insert(
                inst.id.0.clone(),
                InstInfo {
                    subdict_count: inst.subdict_count,
                    methods: inst.methods.iter().map(|m| m.0.clone()).collect(),
                    tparams: inst.tparams,
                    own: inst.own.clone(),
                },
            );
        }
        Analyzer {
            fns,
            instances,
            ctors,
            site_by_ptr: HashMap::new(),
            sites: Vec::new(),
            locals: HashMap::new(),
            join_params: HashMap::new(),
            returns: HashMap::new(),
            changed: false,
            escaped_lams: HashSet::new(),
            escaped_sites: HashSet::new(),
            top_units: HashSet::new(),
        }
    }

    fn register_sites(&mut self, e: &Core) {
        let ptr = e as *const Core as usize;
        match e {
            Core::Ctor(id, _) | Core::Global(id, _) => {
                if let Some(&(tag, 0)) = self.ctors.get(&id.0) {
                    let sid = CtorSiteId(self.sites.len());
                    self.sites.push(CtorSite { tag, arity: 0, fields: Vec::new() });
                    self.site_by_ptr.insert(ptr, sid);
                }
            }
            Core::App(head, args) => {
                if let Core::Ctor(id, _) | Core::Global(id, _) = &**head {
                    if let Some(&(tag, arity)) = self.ctors.get(&id.0) {
                        if args.len() == arity {
                            let sid = CtorSiteId(self.sites.len());
                            self.sites.push(CtorSite {
                                tag,
                                arity,
                                fields: vec![AbsVal::bottom(); arity],
                            });
                            self.site_by_ptr.insert(ptr, sid);
                        }
                    }
                }
                self.register_sites(head);
                for a in args {
                    self.register_sites(a);
                }
            }
            Core::Reuse { ctor, args, .. } => {
                if let Some(&(tag, arity)) = self.ctors.get(&ctor.0) {
                    if args.len() == arity {
                        let sid = CtorSiteId(self.sites.len());
                        self.sites.push(CtorSite {
                            tag,
                            arity,
                            fields: vec![AbsVal::bottom(); arity],
                        });
                        self.site_by_ptr.insert(ptr, sid);
                    }
                }
                for a in args {
                    self.register_sites(a);
                }
            }
            Core::Lam { env, .. } | Core::InstDict(_, env, _) => {
                for a in env {
                    self.register_sites(a);
                }
            }
            Core::Let(_, _, v, b) => {
                self.register_sites(v);
                self.register_sites(b);
            }
            Core::Join { body, rest, .. } => {
                self.register_sites(body);
                self.register_sites(rest);
            }
            Core::Jump { args, .. } => {
                for a in args {
                    self.register_sites(a);
                }
            }
            Core::If(c, t, f) => {
                self.register_sites(c);
                self.register_sites(&t.body);
                self.register_sites(&f.body);
            }
            Core::Case { scrut, alts } => {
                self.register_sites(scrut);
                for a in alts {
                    self.register_sites(&a.body);
                }
            }
            Core::DictProj(d, ..)
            | Core::Proj(d, _)
            | Core::ClosureIs { closure: d, .. }
            | Core::ClosureEnv { closure: d, .. }
            | Core::Demand(d, _)
            | Core::BoxGet(d, _)
            | Core::BoxClear(d, _)
            | Core::LazyInit(_, d)
            | Core::BoxInit(_, d, _)
            | Core::RefSet(_, d, _)
            | Core::Dup(_, _, d)
            | Core::Drop(_, _, d)
            | Core::Release { body: d, .. } => self.register_sites(d),
            Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
                for h in holes {
                    self.register_sites(h);
                }
            }
            _ => {}
        }
    }

    fn seed_boundaries(&mut self, program: &Program) {
        let open_program = program.main.is_none();
        let private_modules: HashSet<&str> =
            program.private_modules.iter().map(String::as_str).collect();
        let mut top_units: HashSet<String> = HashSet::new();
        if open_program {
            for f in &program.fns {
                if private_modules.is_empty()
                    || !crate::core::symbol_in_modules(&f.id.0, &private_modules)
                {
                    top_units.insert(f.id.0.clone());
                }
            }
        } else if let Some(m) = &program.main {
            top_units.insert(m.0.clone());
        }
        for inst in &program.instances {
            for m in &inst.methods {
                top_units.insert(m.0.clone());
            }
        }
        for name in program.foreigns.keys() {
            top_units.insert(name.clone());
        }
        // Any unit whose closure/name is referenced inside a quotation or
        // retained as a top-level export boundary starts at Top.
        for f in &program.fns {
            collect_quoted_units(&f.body, &mut top_units);
        }
        for name in &top_units {
            if let Some(info) = self.fns.get(name) {
                let arity = info.arity;
                for i in 0..arity {
                    self.join_local(name, LocalId(i), &AbsVal::top());
                }
            }
        }
        self.top_units = top_units;
    }

    fn join_local(&mut self, unit: &str, l: LocalId, val: &AbsVal) {
        let map = self.locals.entry(unit.to_string()).or_default();
        let entry = map.entry(l).or_insert_with(AbsVal::bottom);
        if entry.join_from(val) {
            self.changed = true;
        }
    }

    fn get_local(&self, unit: &str, l: LocalId) -> AbsVal {
        self.locals
            .get(unit)
            .and_then(|m| m.get(&l))
            .cloned()
            .unwrap_or_else(AbsVal::bottom)
    }

    fn join_return(&mut self, unit: &str, val: &AbsVal) {
        let entry = self
            .returns
            .entry(unit.to_string())
            .or_insert_with(AbsVal::bottom);
        if entry.join_from(val) {
            self.changed = true;
        }
    }

    fn get_return(&self, unit: &str) -> AbsVal {
        self.returns
            .get(unit)
            .cloned()
            .unwrap_or_else(AbsVal::bottom)
    }

    fn join_join_param(&mut self, unit: &str, jid: JoinId, idx: usize, val: &AbsVal) {
        let map = self.join_params.entry(unit.to_string()).or_default();
        let entry = map.entry((jid, idx)).or_insert_with(AbsVal::bottom);
        if entry.join_from(val) {
            self.changed = true;
        }
    }

    fn get_join_param(&self, unit: &str, jid: JoinId, idx: usize) -> AbsVal {
        self.join_params
            .get(unit)
            .and_then(|m| m.get(&(jid, idx)))
            .cloned()
            .unwrap_or_else(AbsVal::bottom)
    }

    fn join_site_field(&mut self, sid: CtorSiteId, idx: usize, val: &AbsVal) {
        let changed = self.sites[sid.0].fields[idx].join_from(val);
        if changed {
            self.changed = true;
            if self.escaped_sites.contains(&sid) {
                let v = self.sites[sid.0].fields[idx].clone();
                self.mark_escape(&v);
            }
        }
    }

    /// Soundly mark a value as escaping to an opaque sink (unknown call,
    /// primitive/foreign, mutable cell, dictionary, quotation). Any closure
    /// reachable from `val` may be invoked externally with unknown arguments.
    fn mark_escape(&mut self, val: &AbsVal) {
        if let LamSet::Finite(targets) | LamSet::OpenWith(targets) = &val.lams {
            let targets: Vec<ClosureTarget> = targets.iter().cloned().collect();
            for t in targets {
                if self.escaped_lams.insert((t.fn_id.clone(), t.env_len)) {
                    if let Some(info) = self.fns.get(&t.fn_id) {
                        let arity = info.arity;
                        for j in t.env_len..arity {
                            self.join_local(&t.fn_id, LocalId(j), &AbsVal::top());
                        }
                    }
                }
            }
        }
        if let CtorSet::Finite(sids) = &val.ctors {
            let sids: Vec<CtorSiteId> = sids.iter().copied().collect();
            for sid in sids {
                if self.escaped_sites.insert(sid) {
                    let fields = self.sites[sid.0].fields.clone();
                    for f in &fields {
                        self.mark_escape(f);
                    }
                }
            }
        }
        if let DictSet::Finite(dicts) = &val.dicts {
            let dts: Vec<String> = dicts.iter().map(|d| d.inst_id.clone()).collect();
            for inst_id in dts {
                if let Some(inst) = self.instances.get(&inst_id) {
                    let sub = inst.subdict_count;
                    let methods = inst.methods.clone();
                    for m in methods {
                        if self.escaped_lams.insert((m.clone(), sub)) {
                            if let Some(info) = self.fns.get(&m) {
                                let arity = info.arity;
                                for j in sub..arity {
                                    self.join_local(&m, LocalId(j), &AbsVal::top());
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn resolve_dict_proj(&self, dv: &AbsVal, idx: usize) -> AbsVal {
        let DictSet::Finite(set) = &dv.dicts else {
            return AbsVal::top();
        };
        if set.is_empty() {
            return AbsVal::bottom();
        }
        let mut lams = BTreeSet::new();
        for dt in set {
            let Some(inst) = self.instances.get(&dt.inst_id) else {
                return AbsVal::top();
            };
            if inst.tparams != 0
                || !dt.classes.is_empty()
                || inst.own.get(idx).copied().unwrap_or(0) != 0
            {
                return AbsVal::top();
            }
            let Some(method_id) = inst.methods.get(idx) else {
                return AbsVal::top();
            };
            let Some(info) = self.fns.get(method_id) else {
                return AbsVal::top();
            };
            if !info.definable || info.arity <= inst.subdict_count {
                return AbsVal::top();
            }
            if lams.len() + 1 > MAX_LAM_SET {
                return AbsVal::top();
            }
            lams.insert(ClosureTarget {
                fn_id: method_id.clone(),
                env_len: inst.subdict_count,
                classes: dt.classes.clone(),
            });
        }
        AbsVal {
            lams: LamSet::Finite(lams),
            ctors: CtorSet::bottom(),
            dicts: DictSet::bottom(),
        }
    }

    fn eval_indirect_app(&mut self, hv: &AbsVal, arg_vals: &[AbsVal], depth: usize) -> AbsVal {
        if depth > 4 {
            for a in arg_vals {
                self.mark_escape(a);
            }
            return AbsVal::top();
        }
        let targets = match &hv.lams {
            LamSet::Unknown => {
                for a in arg_vals {
                    self.mark_escape(a);
                }
                return AbsVal::top();
            }
            LamSet::OpenWith(set) => {
                for a in arg_vals {
                    self.mark_escape(a);
                }
                let mut res = AbsVal::top();
                for t in set {
                    if let Some(info) = self.fns.get(&t.fn_id) {
                        if info.definable && t.env_len <= info.arity {
                            let ar = info.arity;
                            let total = t.env_len + arg_vals.len();
                            if total <= ar {
                                for (k, a) in arg_vals.iter().enumerate() {
                                    self.join_local(&t.fn_id, LocalId(t.env_len + k), a);
                                }
                                if total == ar {
                                    let ret = self.get_return(&t.fn_id);
                                    res.join_from(&ret);
                                } else {
                                    res.lams.insert(ClosureTarget {
                                        fn_id: t.fn_id.clone(),
                                        env_len: total,
                                        classes: t.classes.clone(),
                                    });
                                }
                            } else {
                                let need = ar - t.env_len;
                                for (k, a) in arg_vals[..need].iter().enumerate() {
                                    self.join_local(&t.fn_id, LocalId(t.env_len + k), a);
                                }
                            }
                        }
                    }
                }
                return res;
            }
            LamSet::Finite(set) => set.iter().cloned().collect::<Vec<_>>(),
        };
        let mut res = AbsVal::bottom();
        for t in targets {
            let Some(info) = self.fns.get(&t.fn_id) else {
                for a in arg_vals {
                    self.mark_escape(a);
                }
                res.join_from(&AbsVal::top());
                continue;
            };
            if !info.definable || t.env_len > info.arity {
                for a in arg_vals {
                    self.mark_escape(a);
                }
                res.join_from(&AbsVal::top());
                continue;
            }
            let ar = info.arity;
            let total = t.env_len + arg_vals.len();
            if total == ar {
                for (k, a) in arg_vals.iter().enumerate() {
                    self.join_local(&t.fn_id, LocalId(t.env_len + k), a);
                }
                let ret = self.get_return(&t.fn_id);
                res.join_from(&ret);
            } else if total < ar {
                for (k, a) in arg_vals.iter().enumerate() {
                    self.join_local(&t.fn_id, LocalId(t.env_len + k), a);
                }
                res.lams.insert(ClosureTarget {
                    fn_id: t.fn_id.clone(),
                    env_len: total,
                    classes: t.classes.clone(),
                });
            } else {
                let need = ar - t.env_len;
                for (k, a) in arg_vals[..need].iter().enumerate() {
                    self.join_local(&t.fn_id, LocalId(t.env_len + k), a);
                }
                let ret = self.get_return(&t.fn_id);
                let tail_res = self.eval_indirect_app(&ret, &arg_vals[need..], depth + 1);
                res.join_from(&tail_res);
            }
        }
        res
    }

    fn eval(&mut self, unit: &str, e: &Core) -> AbsVal {
        let ptr = e as *const Core as usize;
        match e {
            Core::Int(_)
            | Core::Wide(_)
            | Core::ConstBig { .. }
            | Core::ConstBytes(_)
            | Core::ConstString { .. }
            | Core::ConstSym(_)
            | Core::Bool(_)
            | Core::Unit
            | Core::Fault
            | Core::EvAllocEntry
            | Core::Bubble
            | Core::Zero(_)
            | Core::SyntaxLit(..)
            | Core::StrLit(_)
            | Core::LazyAlloc
            | Core::BoxAlloc => AbsVal::bottom(),
            Core::SpliceVal(_) | Core::Prim(_) | Core::Foreign(_) => AbsVal::top(),
            Core::Var(l) => self.get_local(unit, *l),
            Core::Ctor(id, _) => {
                if let Some(&sid) = self.site_by_ptr.get(&ptr) {
                    AbsVal::ctor(sid)
                } else {
                    // Non-nullary constructor used as a first-class function value.
                    let _ = id;
                    AbsVal::top()
                }
            }
            Core::Global(id, classes) => {
                if let Some(info) = self.fns.get(&id.0) {
                    if !info.definable {
                        if let Some(&sid) = self.site_by_ptr.get(&ptr) {
                            AbsVal::ctor(sid)
                        } else {
                            AbsVal::top()
                        }
                    } else if info.arity == 0 {
                        self.get_return(&id.0)
                    } else {
                        AbsVal::lam(ClosureTarget {
                            fn_id: id.0.clone(),
                            env_len: 0,
                            classes: classes.clone(),
                        })
                    }
                } else if self.instances.contains_key(&id.0) {
                    AbsVal::dict(DictTarget {
                        inst_id: id.0.clone(),
                        classes: classes.clone(),
                    })
                } else {
                    AbsVal::top()
                }
            }
            Core::Lam { fn_id, env, classes } => {
                let env_vals: Vec<AbsVal> = env.iter().map(|a| self.eval(unit, a)).collect();
                if let Some(info) = self.fns.get(&fn_id.0) {
                    if info.definable && env.len() <= info.arity {
                        for (j, v) in env_vals.iter().enumerate() {
                            self.join_local(&fn_id.0, LocalId(j), v);
                        }
                        return AbsVal::lam(ClosureTarget {
                            fn_id: fn_id.0.clone(),
                            env_len: env.len(),
                            classes: classes.clone(),
                        });
                    }
                }
                for v in &env_vals {
                    self.mark_escape(v);
                }
                AbsVal::top()
            }
            Core::App(head, args) => {
                let arg_vals: Vec<AbsVal> = args.iter().map(|a| self.eval(unit, a)).collect();
                match &**head {
                    Core::Ctor(..) => {
                        if let Some(&sid) = self.site_by_ptr.get(&ptr) {
                            for (j, v) in arg_vals.iter().enumerate() {
                                self.join_site_field(sid, j, v);
                            }
                            return AbsVal::ctor(sid);
                        }
                        for v in &arg_vals {
                            self.mark_escape(v);
                        }
                        AbsVal::top()
                    }
                    Core::Prim(op) => {
                        if matches!(
                            op,
                            PrimOp::WordOp {
                                op: crate::core::WordOp::TagOr | crate::core::WordOp::Untag
                            }
                        ) {
                            arg_vals.first().cloned().unwrap_or_else(AbsVal::top)
                        } else if is_pure_scalar_prim(*op) {
                            AbsVal::bottom()
                        } else {
                            for v in &arg_vals {
                                self.mark_escape(v);
                            }
                            AbsVal::top()
                        }
                    }
                    Core::Foreign(_) => {
                        for v in &arg_vals {
                            self.mark_escape(v);
                        }
                        AbsVal::top()
                    }
                    Core::Global(id, classes) => {
                        if let Some(&sid) = self.site_by_ptr.get(&ptr) {
                            for (j, v) in arg_vals.iter().enumerate() {
                                self.join_site_field(sid, j, v);
                            }
                            return AbsVal::ctor(sid);
                        }
                        let Some(info) = self.fns.get(&id.0) else {
                            for v in &arg_vals {
                                self.mark_escape(v);
                            }
                            return AbsVal::top();
                        };
                        if !info.definable {
                            for v in &arg_vals {
                                self.mark_escape(v);
                            }
                            return AbsVal::top();
                        }
                        let ar = info.arity;
                        if args.len() == ar {
                            for (j, v) in arg_vals.iter().enumerate() {
                                self.join_local(&id.0, LocalId(j), v);
                            }
                            self.get_return(&id.0)
                        } else if args.len() < ar {
                            for (j, v) in arg_vals.iter().enumerate() {
                                self.join_local(&id.0, LocalId(j), v);
                            }
                            AbsVal::lam(ClosureTarget {
                                fn_id: id.0.clone(),
                                env_len: args.len(),
                                classes: classes.clone(),
                            })
                        } else {
                            for (j, v) in arg_vals[..ar].iter().enumerate() {
                                self.join_local(&id.0, LocalId(j), v);
                            }
                            let ret = self.get_return(&id.0);
                            self.eval_indirect_app(&ret, &arg_vals[ar..], 0)
                        }
                    }
                    _ => {
                        let hv = self.eval(unit, head);
                        self.eval_indirect_app(&hv, &arg_vals, 0)
                    }
                }
            }
            Core::Reuse { args, .. } => {
                let arg_vals: Vec<AbsVal> = args.iter().map(|a| self.eval(unit, a)).collect();
                if let Some(&sid) = self.site_by_ptr.get(&ptr) {
                    for (j, v) in arg_vals.iter().enumerate() {
                        self.join_site_field(sid, j, v);
                    }
                    return AbsVal::ctor(sid);
                }
                for v in &arg_vals {
                    self.mark_escape(v);
                }
                AbsVal::top()
            }
            Core::Let(l, _, v, body) => {
                let vv = self.eval(unit, v);
                self.join_local(unit, *l, &vv);
                self.eval(unit, body)
            }
            Core::Join { id, params, body, rest } => {
                for (j, (p, _)) in params.iter().enumerate() {
                    let jp = self.get_join_param(unit, *id, j);
                    self.join_local(unit, *p, &jp);
                }
                let mut res = self.eval(unit, rest);
                let bv = self.eval(unit, body);
                res.join_from(&bv);
                res
            }
            Core::Jump { id, args } => {
                for (j, a) in args.iter().enumerate() {
                    let av = self.eval(unit, a);
                    self.join_join_param(unit, *id, j, &av);
                }
                AbsVal::bottom()
            }
            Core::If(cond, then_b, else_b) => {
                let _ = self.eval(unit, cond);
                let mut res = self.eval(unit, &then_b.body);
                let ev = self.eval(unit, &else_b.body);
                res.join_from(&ev);
                res
            }
            Core::Case { scrut, alts } => {
                let sv = self.eval(unit, scrut);
                let mut res = AbsVal::bottom();
                for alt in alts {
                    match &alt.pat {
                        CPat::Wild => {}
                        CPat::Var(l, _) => {
                            self.join_local(unit, *l, &sv);
                        }
                        CPat::Con { tag, fields, .. } => match &sv.ctors {
                            CtorSet::Unknown => {
                                for &f in fields {
                                    self.join_local(unit, f, &AbsVal::top());
                                }
                            }
                            CtorSet::Finite(sids) => {
                                let sids: Vec<CtorSiteId> = sids.iter().copied().collect();
                                for sid in sids {
                                    if self.sites[sid.0].tag == *tag {
                                        if self.sites[sid.0].arity == fields.len() {
                                            for (j, &f) in fields.iter().enumerate() {
                                                let fv = self.sites[sid.0].fields[j].clone();
                                                self.join_local(unit, f, &fv);
                                            }
                                        } else {
                                            for &f in fields {
                                                self.join_local(unit, f, &AbsVal::top());
                                            }
                                        }
                                    }
                                }
                            }
                        },
                    }
                    let av = self.eval(unit, &alt.body);
                    res.join_from(&av);
                }
                res
            }
            Core::Proj(inner, field) => {
                let iv = self.eval(unit, inner);
                if field.mutable || field.access.is_some() {
                    return AbsVal::top();
                }
                match &iv.ctors {
                    CtorSet::Unknown => AbsVal::top(),
                    CtorSet::Finite(sids) => {
                        let mut res = AbsVal::bottom();
                        for &sid in sids {
                            if field.slot < self.sites[sid.0].arity {
                                res.join_from(&self.sites[sid.0].fields[field.slot]);
                            }
                        }
                        res
                    }
                }
            }
            Core::ClosureIs { closure, .. } => {
                let _ = self.eval(unit, closure);
                AbsVal::bottom()
            }
            Core::DictProj(dict, idx, ..) => {
                let dv = self.eval(unit, dict);
                self.resolve_dict_proj(&dv, *idx)
            }
            Core::ClosureEnv { closure, .. }
            | Core::Demand(closure, _)
            | Core::BoxGet(closure, _)
            | Core::BoxClear(closure, _) => {
                let _ = self.eval(unit, closure);
                AbsVal::top()
            }
            Core::InstDict(inst_id, subs, classes) => {
                for s in subs {
                    let sv = self.eval(unit, s);
                    self.mark_escape(&sv);
                }
                if self.instances.contains_key(&inst_id.0) {
                    AbsVal::dict(DictTarget {
                        inst_id: inst_id.0.clone(),
                        classes: classes.clone(),
                    })
                } else {
                    AbsVal::top()
                }
            }
            Core::LazyInit(_, v) | Core::BoxInit(_, v, _) | Core::RefSet(_, v, _) => {
                let vv = self.eval(unit, v);
                self.mark_escape(&vv);
                AbsVal::bottom()
            }
            Core::Dup(_, _, body) | Core::Drop(_, _, body) | Core::Release { body, .. } => {
                self.eval(unit, body)
            }
            Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
                for h in holes {
                    let hv = self.eval(unit, h);
                    self.mark_escape(&hv);
                }
                AbsVal::top()
            }
        }
    }

    /// Read-only evaluation of an expression against the converged fixed point.
    fn eval_readonly(&self, unit: &str, e: &Core) -> AbsVal {
        let ptr = e as *const Core as usize;
        match e {
            Core::Var(l) => self.get_local(unit, *l),
            Core::Global(id, classes) => match self.fns.get(&id.0) {
                Some(info) if info.definable && info.arity == 0 => self.get_return(&id.0),
                Some(info) if info.definable && info.arity > 0 => AbsVal::lam(ClosureTarget {
                    fn_id: id.0.clone(),
                    env_len: 0,
                    classes: classes.clone(),
                }),
                None if self.instances.contains_key(&id.0) => AbsVal::dict(DictTarget {
                    inst_id: id.0.clone(),
                    classes: classes.clone(),
                }),
                _ => AbsVal::top(),
            },
            Core::Lam { fn_id, env, classes } => match self.fns.get(&fn_id.0) {
                Some(info) if info.definable && env.len() <= info.arity => AbsVal::lam(ClosureTarget {
                    fn_id: fn_id.0.clone(),
                    env_len: env.len(),
                    classes: classes.clone(),
                }),
                _ => AbsVal::top(),
            },
            Core::Ctor(..) => match self.site_by_ptr.get(&ptr) {
                Some(&sid) => AbsVal::ctor(sid),
                None => AbsVal::top(),
            },
            Core::InstDict(inst_id, _, classes) => {
                if self.instances.contains_key(&inst_id.0) {
                    AbsVal::dict(DictTarget {
                        inst_id: inst_id.0.clone(),
                        classes: classes.clone(),
                    })
                } else {
                    AbsVal::top()
                }
            }
            Core::DictProj(dict, idx, ..) => {
                let dv = self.eval_readonly(unit, dict);
                self.resolve_dict_proj(&dv, *idx)
            }
            Core::Proj(inner, field) if !field.mutable && field.access.is_none() => {
                let iv = self.eval_readonly(unit, inner);
                match &iv.ctors {
                    CtorSet::Unknown => AbsVal::top(),
                    CtorSet::Finite(sids) => {
                        let mut res = AbsVal::bottom();
                        for &sid in sids {
                            if field.slot < self.sites[sid.0].arity {
                                res.join_from(&self.sites[sid.0].fields[field.slot]);
                            }
                        }
                        res
                    }
                }
            }
            Core::App(head, args) => match &**head {
                Core::Global(id, classes) => {
                    if let Some(&sid) = self.site_by_ptr.get(&ptr) {
                        return AbsVal::ctor(sid);
                    }
                    match self.fns.get(&id.0) {
                        Some(info) if info.definable && args.len() == info.arity => self.get_return(&id.0),
                        Some(info) if info.definable && args.len() < info.arity => AbsVal::lam(ClosureTarget {
                            fn_id: id.0.clone(),
                            env_len: args.len(),
                            classes: classes.clone(),
                        }),
                        _ => AbsVal::top(),
                    }
                }
                Core::Ctor(..) => match self.site_by_ptr.get(&ptr) {
                    Some(&sid) => AbsVal::ctor(sid),
                    None => AbsVal::top(),
                },
                Core::Prim(PrimOp::WordOp {
                    op: crate::core::WordOp::TagOr | crate::core::WordOp::Untag,
                }) => args
                    .first()
                    .map(|a| self.eval_readonly(unit, a))
                    .unwrap_or_else(AbsVal::top),
                _ => AbsVal::top(),
            },
            Core::Let(_, _, _, body)
            | Core::Dup(_, _, body)
            | Core::Drop(_, _, body)
            | Core::Release { body, .. } => self.eval_readonly(unit, body),
            Core::If(_, t, f) => {
                let mut res = self.eval_readonly(unit, &t.body);
                res.join_from(&self.eval_readonly(unit, &f.body));
                res
            }
            Core::Case { alts, .. } => {
                let mut res = AbsVal::bottom();
                for a in alts {
                    res.join_from(&self.eval_readonly(unit, &a.body));
                }
                res
            }
            _ => AbsVal::top(),
        }
    }

    fn run_fixpoint(&mut self, program: &Program) {
        for f in &program.fns {
            if f.prim.is_none() && f.ctor.is_none() && !f.meta.prim_body {
                self.register_sites(&f.body);
            }
        }
        self.seed_boundaries(program);
        for _ in 0..MAX_FIXPOINT_ITERS {
            self.changed = false;
            for f in &program.fns {
                if f.prim.is_some() || f.ctor.is_some() || f.meta.prim_body {
                    continue;
                }
                let rv = self.eval(&f.id.0, &f.body);
                self.join_return(&f.id.0, &rv);
            }
            if !self.changed {
                break;
            }
        }
    }
}

fn collect_quoted_units(e: &Core, out: &mut HashSet<String>) {
    fn walk_all(e: &Core, out: &mut HashSet<String>) {
        match e {
            Core::Global(id, _) => {
                out.insert(id.0.clone());
            }
            Core::Lam { fn_id, env, .. } => {
                out.insert(fn_id.0.clone());
                for a in env {
                    walk_all(a, out);
                }
            }
            Core::ClosureIs { closure, fn_id, .. } => {
                out.insert(fn_id.0.clone());
                walk_all(closure, out);
            }
            Core::App(h, args) => {
                walk_all(h, out);
                for a in args {
                    walk_all(a, out);
                }
            }
            Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } => {
                for a in env {
                    walk_all(a, out);
                }
            }
            Core::Let(_, _, v, b) => {
                walk_all(v, out);
                walk_all(b, out);
            }
            Core::Join { body, rest, .. } => {
                walk_all(body, out);
                walk_all(rest, out);
            }
            Core::Jump { args, .. } => {
                for a in args {
                    walk_all(a, out);
                }
            }
            Core::If(c, t, f) => {
                walk_all(c, out);
                walk_all(&t.body, out);
                walk_all(&f.body, out);
            }
            Core::Case { scrut, alts } => {
                walk_all(scrut, out);
                for a in alts {
                    walk_all(&a.body, out);
                }
            }
            Core::DictProj(d, ..)
            | Core::Proj(d, _)
            | Core::ClosureEnv { closure: d, .. }
            | Core::Demand(d, _)
            | Core::BoxGet(d, _)
            | Core::BoxClear(d, _)
            | Core::LazyInit(_, d)
            | Core::BoxInit(_, d, _)
            | Core::RefSet(_, d, _)
            | Core::Dup(_, _, d)
            | Core::Drop(_, _, d)
            | Core::Release { body: d, .. } => walk_all(d, out),
            Core::Quote { holes, body, .. } => {
                for h in holes {
                    walk_all(h, out);
                }
                if let Some(b) = body {
                    walk_all(b, out);
                }
            }
            Core::DeclsQuote { holes, .. } => {
                for h in holes {
                    walk_all(h, out);
                }
            }
            _ => {}
        }
    }
    match e {
        Core::Quote { holes, body, .. } => {
            for h in holes {
                collect_quoted_units(h, out);
            }
            if let Some(b) = body {
                walk_all(b, out);
            }
        }
        Core::DeclsQuote { holes, .. } => {
            for h in holes {
                collect_quoted_units(h, out);
            }
        }
        Core::App(h, args) => {
            collect_quoted_units(h, out);
            for a in args {
                collect_quoted_units(a, out);
            }
        }
        Core::Lam { env, .. } | Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } => {
            for a in env {
                collect_quoted_units(a, out);
            }
        }
        Core::Let(_, _, v, b) => {
            collect_quoted_units(v, out);
            collect_quoted_units(b, out);
        }
        Core::Join { body, rest, .. } => {
            collect_quoted_units(body, out);
            collect_quoted_units(rest, out);
        }
        Core::Jump { args, .. } => {
            for a in args {
                collect_quoted_units(a, out);
            }
        }
        Core::If(c, t, f) => {
            collect_quoted_units(c, out);
            collect_quoted_units(&t.body, out);
            collect_quoted_units(&f.body, out);
        }
        Core::Case { scrut, alts } => {
            collect_quoted_units(scrut, out);
            for a in alts {
                collect_quoted_units(&a.body, out);
            }
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::ClosureIs { closure: d, .. }
        | Core::ClosureEnv { closure: d, .. }
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => collect_quoted_units(d, out),
        _ => {}
    }
}

fn is_trivial_arg(e: &Core) -> bool {
    matches!(e, Core::Var(_) | Core::Int(_) | Core::Bool(_) | Core::Unit)
}

fn approx_word_class(e: &Core, fns: &HashMap<String, FnInfo>) -> Option<Class> {
    match e {
        Core::Int(_) | Core::Bool(_) | Core::Unit => Some(Class::Raw),
        Core::ConstString { .. }
        | Core::ConstBytes(_)
        | Core::ConstSym(_)
        | Core::Ctor(..)
        | Core::Lam { .. } => Some(Class::Obj),
        Core::App(h, _) => match &**h {
            Core::Ctor(..) => Some(Class::Obj),
            Core::Global(gid, _) => fns.get(&gid.0).and_then(|info| info.result),
            Core::Prim(op) => Some(if is_pure_scalar_prim(*op) { Class::Raw } else { Class::Obj }),
            _ => None,
        },
        Core::Global(gid, _) => fns.get(&gid.0).and_then(|info| info.result),
        Core::Let(_, _, _, b) | Core::Dup(_, _, b) | Core::Drop(_, _, b) | Core::Release { body: b, .. } => {
            approx_word_class(b, fns)
        }
        _ => None,
    }
}

/// Build the direct call `fn_id(ClosureEnv(clo, 0, c0), ..., arg_exprs...)`,
/// supporting exact saturated calls, under-applied partial closures, and
/// over-applied curried calls, as well as caller-provided env substitution.
fn build_direct_call(
    clo_var: LocalId,
    target: &ClosureTarget,
    info: &FnInfo,
    arg_exprs: &[Core],
    known_clo_env: Option<&(String, Vec<Core>)>,
) -> Core {
    let mut env_args = Vec::with_capacity(target.env_len);
    if let Some((fid, kenv)) = known_clo_env {
        if fid == &target.fn_id && kenv.len() == target.env_len {
            env_args.extend(kenv.iter().cloned());
        } else {
            for j in 0..target.env_len {
                env_args.push(Core::ClosureEnv {
                    closure: Box::new(Core::Var(clo_var)),
                    index: j,
                    class: info.params[j],
                    borrowed: false,
                });
            }
        }
    } else {
        for j in 0..target.env_len {
            env_args.push(Core::ClosureEnv {
                closure: Box::new(Core::Var(clo_var)),
                index: j,
                class: info.params[j],
                borrowed: false,
            });
        }
    }
    let rem = info.arity.saturating_sub(target.env_len);
    if arg_exprs.len() < rem {
        env_args.extend(arg_exprs.iter().cloned());
        Core::Lam {
            fn_id: GlobalId(target.fn_id.clone()),
            env: env_args,
            classes: target.classes.clone(),
        }
    } else if arg_exprs.len() == rem {
        env_args.extend(arg_exprs.iter().cloned());
        Core::App(
            Box::new(Core::Global(GlobalId(target.fn_id.clone()), target.classes.clone())),
            env_args,
        )
    } else {
        env_args.extend(arg_exprs[..rem].iter().cloned());
        let sat = Core::App(
            Box::new(Core::Global(GlobalId(target.fn_id.clone()), target.classes.clone())),
            env_args,
        );
        Core::App(Box::new(sat), arg_exprs[rem..].to_vec())
    }
}

fn all_distinct_fn_ids(targets: &[ClosureTarget]) -> bool {
    let mut seen: HashSet<&str> = HashSet::with_capacity(targets.len());
    targets.iter().all(|t| seen.insert(t.fn_id.as_str()))
}

struct Plan {
    targets: Vec<ClosureTarget>,
    arg_classes: Vec<Class>,
    /// True if all targets in the closed lambda set matched cleanly (no
    /// fallback to `@__apply` needed on the final arm).
    exhaustive: bool,
    /// False when all targets in `targets` have distinct `fn_id`s, allowing
    /// `ClosureIs` to compare only the word-0 `.app` pointer.
    check_env_len: bool,
    /// True when the head is `DictProj` of a closed singleton zero-subdict
    /// dictionary, allowing direct rewrite without projecting the dictionary.
    skip_dict_proj: bool,
}

fn plan_devirt(
    analyzer: &Analyzer,
    main_id: Option<&str>,
    hv: &AbsVal,
    args: &[Core],
) -> Option<Plan> {
    let argc = args.len();
    let (set, exhaustive, cap) = match &hv.lams {
        LamSet::Finite(set) => (set, true, MAX_DEVIRT),
        LamSet::OpenWith(set) => (set, false, MAX_GUARDED_DEVIRT),
        LamSet::Unknown => return None,
    };
    if set.is_empty() || set.len() > cap {
        return None;
    }
    let mut targets: Vec<ClosureTarget> = Vec::with_capacity(set.len());
    let mut common_ret: Option<Class> = None;
    let mut arg_classes: Vec<Option<Class>> = vec![None; argc];
    for t in set {
        if main_id.is_some_and(|m| m == t.fn_id) {
            return None;
        }
        let info = analyzer.fns.get(&t.fn_id)?;
        if !info.definable || t.env_len >= info.arity {
            return None;
        }
        let rem = info.arity - t.env_len;
        // Exact match is always valid; under- or over-applied currying requires a
        // closed finite lambda set (and under-applied requires a singleton target).
        if rem != argc {
            if !exhaustive {
                return None;
            }
            if argc < rem && set.len() != 1 {
                return None;
            }
            if argc > rem && !info.result.is_none_or(|c| matches!(c, Class::Obj | Class::TObj)) {
                return None;
            }
        }
        if !info.params.iter().all(|&c| is_single_word_concrete(c))
            || !info.result.is_none_or(is_single_word_concrete)
        {
            return None;
        }
        let take_n = rem.min(argc);
        for j in 0..take_n {
            let c = info.params[t.env_len + j];
            match arg_classes[j] {
                None => arg_classes[j] = Some(c),
                Some(prev) if prev != c => return None,
                Some(_) => {}
            }
        }
        if rem == argc {
            if let Some(rc) = info.result {
                match common_ret {
                    None => common_ret = Some(rc),
                    Some(prev_rc) if prev_rc != rc => return None,
                    Some(_) => {}
                }
            }
        }
        targets.push(t.clone());
    }
    let mut final_classes: Vec<Class> = Vec::with_capacity(argc);
    for (j, oc) in arg_classes.into_iter().enumerate() {
        if let Some(c) = oc {
            final_classes.push(c);
        } else if is_trivial_arg(&args[j]) {
            final_classes.push(Class::Raw);
        } else if let Some(ac) = approx_word_class(&args[j], &analyzer.fns) {
            final_classes.push(ac);
        } else {
            return None;
        }
    }
    let check_env_len = !all_distinct_fn_ids(&targets);
    Some(Plan {
        targets,
        arg_classes: final_classes,
        exhaustive,
        check_env_len,
        skip_dict_proj: false,
    })
}

fn collect_plans(
    unit: &str,
    e: &Core,
    analyzer: &Analyzer,
    main_id: Option<&str>,
    excluded: &mut HashMap<LocalId, Vec<(String, Option<usize>)>>,
    out: &mut HashMap<usize, Plan>,
) {
    match e {
        Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
            // Never emit `ClosureIs` inside a quotation's retained body.
            for h in holes {
                collect_plans(unit, h, analyzer, main_id, excluded, out);
            }
            return;
        }
        Core::App(head, args) => {
            let direct_head = matches!(
                &**head,
                Core::Global(..)
                    | Core::Ctor(..)
                    | Core::Prim(_)
                    | Core::Foreign(_)
                    | Core::Lam { .. }
            );
            if !direct_head && !args.is_empty() {
                let mut hv = analyzer.eval_readonly(unit, head);
                if let (Core::Var(v), LamSet::OpenWith(set)) = (&**head, &mut hv.lams) {
                    if let Some(ex) = excluded.get(v) {
                        set.retain(|t| {
                            !ex.iter().any(|(fid, elen)| {
                                *fid == t.fn_id && elen.is_none_or(|n| n == t.env_len)
                            })
                        });
                    }
                }
                if let Some(mut plan) = plan_devirt(analyzer, main_id, &hv, args) {
                    if matches!(&**head, Core::DictProj(..))
                        && plan.exhaustive
                        && plan.targets.len() == 1
                        && plan.targets[0].env_len == 0
                    {
                        plan.skip_dict_proj = true;
                    }
                    out.insert(e as *const Core as usize, plan);
                } else if matches!(&**head, Core::DictProj(..)) {
                    if let LamSet::Finite(set) = &hv.lams {
                        if set.len() == 1 {
                            let t = set.iter().next().unwrap();
                            if t.env_len == 0 && main_id.is_none_or(|m| m != t.fn_id) {
                                if let Some(info) = analyzer.fns.get(&t.fn_id) {
                                    if info.definable
                                        && args.len() <= info.arity
                                        && info.params.iter().all(|&c| is_single_word_concrete(c))
                                        && info.result.is_none_or(is_single_word_concrete)
                                    {
                                        out.insert(
                                            e as *const Core as usize,
                                            Plan {
                                                targets: vec![t.clone()],
                                                arg_classes: info.params[..args.len()].to_vec(),
                                                exhaustive: true,
                                                check_env_len: false,
                                                skip_dict_proj: true,
                                            },
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
            collect_plans(unit, head, analyzer, main_id, excluded, out);
            for a in args {
                collect_plans(unit, a, analyzer, main_id, excluded, out);
            }
            return;
        }
        Core::Lam { env, .. } | Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } => {
            for a in env {
                collect_plans(unit, a, analyzer, main_id, excluded, out);
            }
        }
        Core::Let(lhs, _, v, b) => {
            collect_plans(unit, v, analyzer, main_id, excluded, out);
            let aliased = match &**v {
                Core::Var(src) => excluded.get(src).cloned(),
                _ => None,
            };
            if let Some(prev) = aliased {
                let saved = excluded.insert(*lhs, prev);
                collect_plans(unit, b, analyzer, main_id, excluded, out);
                match saved {
                    Some(old) => { excluded.insert(*lhs, old); }
                    None => { excluded.remove(lhs); }
                }
            } else {
                collect_plans(unit, b, analyzer, main_id, excluded, out);
            }
        }
        Core::Join { body, rest, .. } => {
            collect_plans(unit, body, analyzer, main_id, excluded, out);
            collect_plans(unit, rest, analyzer, main_id, excluded, out);
        }
        Core::Jump { args, .. } => {
            for a in args {
                collect_plans(unit, a, analyzer, main_id, excluded, out);
            }
        }
        Core::If(c, t, f) => {
            collect_plans(unit, c, analyzer, main_id, excluded, out);
            collect_plans(unit, &t.body, analyzer, main_id, excluded, out);
            if let Core::ClosureIs { closure, fn_id, env_len, check_env_len } = &**c {
                if let Core::Var(v) = &**closure {
                    let entry = (fn_id.0.clone(), check_env_len.then_some(*env_len));
                    excluded.entry(*v).or_default().push(entry);
                    collect_plans(unit, &f.body, analyzer, main_id, excluded, out);
                    if let Some(list) = excluded.get_mut(v) {
                        list.pop();
                        if list.is_empty() {
                            excluded.remove(v);
                        }
                    }
                    return;
                }
            }
            collect_plans(unit, &f.body, analyzer, main_id, excluded, out);
        }
        Core::Case { scrut, alts } => {
            collect_plans(unit, scrut, analyzer, main_id, excluded, out);
            for a in alts {
                collect_plans(unit, &a.body, analyzer, main_id, excluded, out);
            }
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::ClosureIs { closure: d, .. }
        | Core::ClosureEnv { closure: d, .. }
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => collect_plans(unit, d, analyzer, main_id, excluded, out),
        _ => {}
    }
}

fn extract_trivial_closure_env(
    v: &Core,
    fns: &HashMap<String, FnInfo>,
) -> Option<(String, Vec<Core>)> {
    match v {
        Core::Lam { fn_id, env, .. } if env.iter().all(is_trivial_arg) => {
            Some((fn_id.0.clone(), env.clone()))
        }
        Core::App(h, args) => {
            if let Core::Global(gid, _) = &**h {
                if fns.get(&gid.0).is_some_and(|i| args.len() < i.arity)
                    && args.iter().all(is_trivial_arg)
                {
                    return Some((gid.0.clone(), args.clone()));
                }
            }
            None
        }
        _ => None,
    }
}

fn known_envs_without_shadow(
    known_envs: &HashMap<LocalId, (String, Vec<Core>)>,
    binders: &[LocalId],
) -> HashMap<LocalId, (String, Vec<Core>)> {
    if binders.is_empty() || known_envs.is_empty() {
        return known_envs.clone();
    }
    known_envs
        .iter()
        .filter(|(k, (_, env))| {
            !binders.contains(k)
                && !env.iter().any(|a| matches!(a, Core::Var(v) if binders.contains(v)))
        })
        .map(|(k, v)| (*k, v.clone()))
        .collect()
}

fn rewrite_plans(
    e: &mut Core,
    plans: &HashMap<usize, Plan>,
    fns: &HashMap<String, FnInfo>,
    known_envs: &HashMap<LocalId, (String, Vec<Core>)>,
    next_local: &mut usize,
    rewritten: &mut usize,
) {
    let ptr = e as *const Core as usize;
    match e {
        Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
            for h in holes {
                rewrite_plans(h, plans, fns, known_envs, next_local, rewritten);
            }
            return;
        }
        Core::App(head, args) => {
            rewrite_plans(head, plans, fns, known_envs, next_local, rewritten);
            for a in args.iter_mut() {
                rewrite_plans(a, plans, fns, known_envs, next_local, rewritten);
            }
            if let Some(plan) = plans.get(&ptr) {
                let Core::App(head, mut args) = std::mem::replace(e, Core::Unit) else {
                    unreachable!()
                };
                if plan.skip_dict_proj {
                    if let Core::DictProj(dict, _, _, _) = *head {
                        let t = &plan.targets[0];
                        let info = &fns[&t.fn_id];
                        let call = if args.len() < info.arity {
                            Core::Lam {
                                fn_id: GlobalId(t.fn_id.clone()),
                                env: args,
                                classes: t.classes.clone(),
                            }
                        } else if args.len() == info.arity {
                            Core::App(
                                Box::new(Core::Global(GlobalId(t.fn_id.clone()), t.classes.clone())),
                                args,
                            )
                        } else {
                            let rest = args.split_off(info.arity);
                            let sat = Core::App(
                                Box::new(Core::Global(GlobalId(t.fn_id.clone()), t.classes.clone())),
                                args,
                            );
                            Core::App(Box::new(sat), rest)
                        };
                        *e = if matches!(&*dict, Core::Var(_))
                            || matches!(&*dict, Core::InstDict(_, subs, _) if subs.is_empty())
                        {
                            call
                        } else {
                            let tmp = LocalId(*next_local);
                            *next_local += 1;
                            Core::Let(tmp, Class::Obj, dict, Box::new(call))
                        };
                        *rewritten += 1;
                        return;
                    }
                }
                let inline_env = extract_trivial_closure_env(&head, fns);
                let mut bindings: Vec<(LocalId, Class, Core)> = Vec::new();
                // Bind the closure expression first (strict left-to-right order)
                // whenever it is not already a local variable, because `ClosureIs`
                // and `ClosureEnv` require a `Core::Var` container.
                let clo_var = match *head {
                    Core::Var(v) => v,
                    other => {
                        let tmp = LocalId(*next_local);
                        *next_local += 1;
                        bindings.push((tmp, Class::Obj, other));
                        tmp
                    }
                };
                let known_clo_env = inline_env.as_ref().or_else(|| known_envs.get(&clo_var));
                // Bind any non-trivial argument expressions once in left-to-right
                // order so they evaluate once before the dispatch cascade.
                for (j, arg) in args.iter_mut().enumerate() {
                    if !is_trivial_arg(arg) {
                        let tmp = LocalId(*next_local);
                        *next_local += 1;
                        let orig = std::mem::replace(arg, Core::Var(tmp));
                        bindings.push((tmp, plan.arg_classes[j], orig));
                    }
                }
                let mut dispatch = if plan.exhaustive {
                    let last = plan.targets.last().expect("non-empty targets");
                    let info = &fns[&last.fn_id];
                    let mut acc = build_direct_call(clo_var, last, info, &args, known_clo_env);
                    for t in plan.targets[..plan.targets.len() - 1].iter().rev() {
                        let info = &fns[&t.fn_id];
                        let then_branch = build_direct_call(clo_var, t, info, &args, known_clo_env);
                        let cond = Core::ClosureIs {
                            closure: Box::new(Core::Var(clo_var)),
                            fn_id: GlobalId(t.fn_id.clone()),
                            env_len: t.env_len,
                            check_env_len: plan.check_env_len,
                        };
                        acc = Core::If(
                            Box::new(cond),
                            crate::core::CBranch::new(then_branch),
                            crate::core::CBranch::new(acc),
                        );
                    }
                    acc
                } else {
                    let mut acc = Core::App(Box::new(Core::Var(clo_var)), args.clone());
                    for t in plan.targets.iter().rev() {
                        let info = &fns[&t.fn_id];
                        let then_branch = build_direct_call(clo_var, t, info, &args, known_clo_env);
                        let cond = Core::ClosureIs {
                            closure: Box::new(Core::Var(clo_var)),
                            fn_id: GlobalId(t.fn_id.clone()),
                            env_len: t.env_len,
                            check_env_len: plan.check_env_len,
                        };
                        acc = Core::If(
                            Box::new(cond),
                            crate::core::CBranch::new(then_branch),
                            crate::core::CBranch::new(acc),
                        );
                    }
                    acc
                };
                for (tmp, cls, val) in bindings.into_iter().rev() {
                    dispatch = Core::Let(tmp, cls, Box::new(val), Box::new(dispatch));
                }
                *e = dispatch;
                *rewritten += 1;
            }
            return;
        }
        Core::Lam { env, .. } | Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } => {
            for a in env {
                rewrite_plans(a, plans, fns, known_envs, next_local, rewritten);
            }
        }
        Core::Let(lhs, _, v, b) => {
            rewrite_plans(v, plans, fns, known_envs, next_local, rewritten);
            let mut inner_envs = known_envs_without_shadow(known_envs, &[*lhs]);
            if let Some(env_entry) = extract_trivial_closure_env(v, fns) {
                inner_envs.insert(*lhs, env_entry);
            }
            rewrite_plans(b, plans, fns, &inner_envs, next_local, rewritten);
        }
        Core::Join { params, body, rest, .. } => {
            let p_ids: Vec<LocalId> = params.iter().map(|(id, _)| *id).collect();
            let body_envs = known_envs_without_shadow(known_envs, &p_ids);
            rewrite_plans(body, plans, fns, &body_envs, next_local, rewritten);
            rewrite_plans(rest, plans, fns, known_envs, next_local, rewritten);
        }
        Core::Jump { args, .. } => {
            for a in args {
                rewrite_plans(a, plans, fns, known_envs, next_local, rewritten);
            }
        }
        Core::If(c, t, f) => {
            rewrite_plans(c, plans, fns, known_envs, next_local, rewritten);
            rewrite_plans(&mut t.body, plans, fns, known_envs, next_local, rewritten);
            rewrite_plans(&mut f.body, plans, fns, known_envs, next_local, rewritten);
        }
        Core::Case { scrut, alts } => {
            rewrite_plans(scrut, plans, fns, known_envs, next_local, rewritten);
            for a in alts {
                let mut binders = Vec::new();
                match &a.pat {
                    CPat::Var(l, _) => binders.push(*l),
                    CPat::Con { fields, .. } => binders.extend(fields.iter().copied()),
                    CPat::Wild => {}
                }
                let alt_envs = known_envs_without_shadow(known_envs, &binders);
                rewrite_plans(&mut a.body, plans, fns, &alt_envs, next_local, rewritten);
            }
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::ClosureIs { closure: d, .. }
        | Core::ClosureEnv { closure: d, .. }
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => rewrite_plans(d, plans, fns, known_envs, next_local, rewritten),
        _ => {}
    }
}

fn normalize_partial_global_apps(
    e: &mut Core,
    fns: &HashMap<String, FnInfo>,
    main_id: Option<&str>,
    rewritten: &mut usize,
) {
    match e {
        Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
            for h in holes {
                normalize_partial_global_apps(h, fns, main_id, rewritten);
            }
        }
        Core::App(head, args) => {
            normalize_partial_global_apps(head, fns, main_id, rewritten);
            for a in args.iter_mut() {
                normalize_partial_global_apps(a, fns, main_id, rewritten);
            }
            if let Core::Global(gid, classes) = &**head {
                if classes.is_empty()
                    && !args.is_empty()
                    && args.iter().all(is_trivial_arg)
                    && main_id.is_none_or(|m| m != gid.0)
                {
                    if let Some(info) = fns.get(&gid.0) {
                        if info.definable
                            && args.len() < info.arity
                            && info.params.iter().all(|&c| is_single_word_concrete(c))
                            && info.result.is_none_or(is_single_word_concrete)
                        {
                            *e = Core::Lam {
                                fn_id: gid.clone(),
                                env: std::mem::take(args),
                                classes: Vec::new(),
                            };
                            *rewritten += 1;
                        }
                    }
                }
            }
        }
        Core::Lam { env, .. } | Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } | Core::Jump { args: env, .. } => {
            for a in env {
                normalize_partial_global_apps(a, fns, main_id, rewritten);
            }
        }
        Core::Let(_, _, v, b) => {
            normalize_partial_global_apps(v, fns, main_id, rewritten);
            normalize_partial_global_apps(b, fns, main_id, rewritten);
        }
        Core::Join { body, rest, .. } => {
            normalize_partial_global_apps(body, fns, main_id, rewritten);
            normalize_partial_global_apps(rest, fns, main_id, rewritten);
        }
        Core::If(c, t, f) => {
            normalize_partial_global_apps(c, fns, main_id, rewritten);
            normalize_partial_global_apps(&mut t.body, fns, main_id, rewritten);
            normalize_partial_global_apps(&mut f.body, fns, main_id, rewritten);
        }
        Core::Case { scrut, alts } => {
            normalize_partial_global_apps(scrut, fns, main_id, rewritten);
            for a in alts {
                normalize_partial_global_apps(&mut a.body, fns, main_id, rewritten);
            }
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::ClosureIs { closure: d, .. }
        | Core::ClosureEnv { closure: d, .. }
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => normalize_partial_global_apps(d, fns, main_id, rewritten),
        _ => {}
    }
}

/// Run closed lambda-set flow analysis over `program` and devirtualize
/// saturated indirect calls whose receiver lambda set is provably closed and
/// small (`1 <= |S| <= 4`). Returns the number of call sites devirtualized.
pub fn devirtualize(program: &mut Program, next_local: &mut usize) -> usize {
    let mut analyzer = Analyzer::new(program);
    analyzer.run_fixpoint(program);
    let mut cloned = false;
    if polyvariant_specialize(program, &analyzer) > 0 {
        cloned = true;
        analyzer = Analyzer::new(program);
        analyzer.run_fixpoint(program);
    }
    let main_id = program.main.as_ref().map(|m| m.0.as_str());

    // First collect all rewrite plans while AST addresses match `analyzer`.
    let mut per_fn_plans: Vec<HashMap<usize, Plan>> = Vec::with_capacity(program.fns.len());
    let mut total_planned = 0usize;
    for f in &program.fns {
        let mut plans = HashMap::new();
        if f.prim.is_none() && f.ctor.is_none() && !f.meta.prim_body {
            let mut excluded = HashMap::new();
            collect_plans(&f.id.0, &f.body, &analyzer, main_id, &mut excluded, &mut plans);
        }
        total_planned += plans.len();
        per_fn_plans.push(plans);
    }
    let mut rewritten = 0usize;
    if total_planned > 0 {
        for (f, plans) in program.fns.iter_mut().zip(per_fn_plans.iter()) {
            if plans.is_empty() {
                continue;
            }
            let empty_known = HashMap::new();
            rewrite_plans(&mut f.body, plans, &analyzer.fns, &empty_known, next_local, &mut rewritten);
        }
        cloned = cloned || rewritten > 0;
    }
    let mut norm_rw = 0usize;
    for f in &mut program.fns {
        if f.prim.is_some() || f.ctor.is_some() || f.meta.prim_body {
            continue;
        }
        normalize_partial_global_apps(&mut f.body, &analyzer.fns, main_id, &mut norm_rw);
    }
    let web_rw = specialize_webs(program, next_local);
    rewritten + norm_rw + web_rw + usize::from(cloned && rewritten == 0)
}

fn core_node_count(e: &Core, limit: usize) -> usize {
    fn go(e: &Core, acc: &mut usize, limit: usize) {
        if *acc > limit {
            return;
        }
        *acc += 1;
        match e {
            Core::App(h, args) => {
                go(h, acc, limit);
                for a in args {
                    go(a, acc, limit);
                }
            }
            Core::Lam { env, .. } | Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } => {
                for a in env {
                    go(a, acc, limit);
                }
            }
            Core::Let(_, _, v, b) => {
                go(v, acc, limit);
                go(b, acc, limit);
            }
            Core::Join { body, rest, .. } => {
                go(body, acc, limit);
                go(rest, acc, limit);
            }
            Core::Jump { args, .. } => {
                for a in args {
                    go(a, acc, limit);
                }
            }
            Core::If(c, t, f) => {
                go(c, acc, limit);
                go(&t.body, acc, limit);
                go(&f.body, acc, limit);
            }
            Core::Case { scrut, alts } => {
                go(scrut, acc, limit);
                for a in alts {
                    go(&a.body, acc, limit);
                }
            }
            Core::DictProj(d, ..)
            | Core::Proj(d, _)
            | Core::ClosureIs { closure: d, .. }
            | Core::ClosureEnv { closure: d, .. }
            | Core::Demand(d, _)
            | Core::BoxGet(d, _)
            | Core::BoxClear(d, _)
            | Core::LazyInit(_, d)
            | Core::BoxInit(_, d, _)
            | Core::RefSet(_, d, _)
            | Core::Dup(_, _, d)
            | Core::Drop(_, _, d)
            | Core::Release { body: d, .. } => go(d, acc, limit),
            Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
                for h in holes {
                    go(h, acc, limit);
                }
            }
            _ => {}
        }
    }
    let mut acc = 0usize;
    go(e, &mut acc, limit);
    acc
}

fn has_indirect_app(e: &Core) -> bool {
    match e {
        Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
            holes.iter().any(has_indirect_app)
        }
        Core::App(h, args) => {
            let direct = matches!(
                &**h,
                Core::Global(..)
                    | Core::Ctor(..)
                    | Core::Prim(_)
                    | Core::Foreign(_)
                    | Core::Lam { .. }
            );
            if !direct && !args.is_empty() {
                return true;
            }
            has_indirect_app(h) || args.iter().any(has_indirect_app)
        }
        Core::Lam { env, .. } | Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } => {
            env.iter().any(has_indirect_app)
        }
        Core::Let(_, _, v, b) => has_indirect_app(v) || has_indirect_app(b),
        Core::Join { body, rest, .. } => has_indirect_app(body) || has_indirect_app(rest),
        Core::Jump { args, .. } => args.iter().any(has_indirect_app),
        Core::If(c, t, f) => {
            has_indirect_app(c) || has_indirect_app(&t.body) || has_indirect_app(&f.body)
        }
        Core::Case { scrut, alts } => {
            has_indirect_app(scrut) || alts.iter().any(|a| has_indirect_app(&a.body))
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::ClosureIs { closure: d, .. }
        | Core::ClosureEnv { closure: d, .. }
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => has_indirect_app(d),
        _ => false,
    }
}

fn lam_set_sig(lams: &LamSet) -> String {
    let mut out = String::new();
    match lams {
        LamSet::Finite(set) => {
            if set.is_empty() {
                return String::new();
            }
            out.push_str("F[");
            for (i, t) in set.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&t.fn_id);
                out.push('#');
                out.push_str(&t.env_len.to_string());
            }
            out.push(']');
        }
        LamSet::OpenWith(set) => {
            out.push_str("O[");
            for (i, t) in set.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&t.fn_id);
                out.push('#');
                out.push_str(&t.env_len.to_string());
            }
            out.push(']');
        }
        LamSet::Unknown => out.push('T'),
    }
    out
}

fn dict_set_sig(dicts: &DictSet) -> String {
    match dicts {
        DictSet::Unknown => "DT".to_string(),
        DictSet::Finite(set) => {
            if set.is_empty() {
                return String::new();
            }
            let mut out = String::from("D[");
            for (i, d) in set.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&d.inst_id);
            }
            out.push(']');
            out
        }
    }
}

fn abs_sig(analyzer: &Analyzer, val: &AbsVal, depth: usize) -> String {
    let lam_s = lam_set_sig(&val.lams);
    let dict_s = dict_set_sig(&val.dicts);
    let mut ctor_parts: BTreeSet<String> = BTreeSet::new();
    if depth > 0 {
        if let CtorSet::Finite(sids) = &val.ctors {
            for sid in sids {
                let site = &analyzer.sites[sid.0];
                let fsigs: Vec<String> = site
                    .fields
                    .iter()
                    .map(|f| abs_sig(analyzer, f, depth - 1))
                    .collect();
                if fsigs.iter().any(|s| s != "_") {
                    ctor_parts.insert(format!("({}:[{}])", site.tag, fsigs.join(",")));
                }
            }
        }
    }
    let mut parts: Vec<String> = Vec::new();
    if !lam_s.is_empty() {
        parts.push(lam_s);
    }
    if !dict_s.is_empty() {
        parts.push(dict_s);
    }
    parts.extend(ctor_parts);
    if parts.is_empty() {
        "_".to_string()
    } else {
        parts.join("+")
    }
}

fn sig_is_useful(sig: &str) -> bool {
    sig != "_"
}

fn collect_poly_sites(
    caller: &str,
    e: &Core,
    analyzer: &Analyzer,
    eligible: &HashSet<String>,
    out: &mut Vec<(usize, String, Vec<String>)>,
) {
    match e {
        Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
            for h in holes {
                collect_poly_sites(caller, h, analyzer, eligible, out);
            }
        }
        Core::App(head, args) => {
            if let Core::Global(callee, classes) = &**head {
                if classes.is_empty() && callee.0 != caller && eligible.contains(&callee.0) {
                    if let Some(info) = analyzer.fns.get(&callee.0) {
                        if args.len() == info.arity {
                            let site_sigs: Vec<String> = args
                                .iter()
                                .map(|a| {
                                    let v = analyzer.eval_readonly(caller, a);
                                    abs_sig(analyzer, &v, MAX_SIG_DEPTH)
                                })
                                .collect();
                            let callee_sigs: Vec<String> = (0..info.arity)
                                .map(|i| {
                                    let v = analyzer.get_local(&callee.0, LocalId(i));
                                    abs_sig(analyzer, &v, MAX_SIG_DEPTH)
                                })
                                .collect();
                            let sharpens = site_sigs
                                .iter()
                                .zip(callee_sigs.iter())
                                .any(|(s, c)| sig_is_useful(s) && s != c);
                            if sharpens {
                                out.push((e as *const Core as usize, callee.0.clone(), site_sigs));
                            }
                        }
                    }
                }
            }
            collect_poly_sites(caller, head, analyzer, eligible, out);
            for a in args {
                collect_poly_sites(caller, a, analyzer, eligible, out);
            }
        }
        Core::Lam { env, .. } | Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } => {
            for a in env {
                collect_poly_sites(caller, a, analyzer, eligible, out);
            }
        }
        Core::Let(_, _, v, b) => {
            collect_poly_sites(caller, v, analyzer, eligible, out);
            collect_poly_sites(caller, b, analyzer, eligible, out);
        }
        Core::Join { body, rest, .. } => {
            collect_poly_sites(caller, body, analyzer, eligible, out);
            collect_poly_sites(caller, rest, analyzer, eligible, out);
        }
        Core::Jump { args, .. } => {
            for a in args {
                collect_poly_sites(caller, a, analyzer, eligible, out);
            }
        }
        Core::If(c, t, f) => {
            collect_poly_sites(caller, c, analyzer, eligible, out);
            collect_poly_sites(caller, &t.body, analyzer, eligible, out);
            collect_poly_sites(caller, &f.body, analyzer, eligible, out);
        }
        Core::Case { scrut, alts } => {
            collect_poly_sites(caller, scrut, analyzer, eligible, out);
            for a in alts {
                collect_poly_sites(caller, &a.body, analyzer, eligible, out);
            }
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::ClosureIs { closure: d, .. }
        | Core::ClosureEnv { closure: d, .. }
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => {
            collect_poly_sites(caller, d, analyzer, eligible, out);
        }
        _ => {}
    }
}

fn rewrite_self_calls(e: &mut Core, from: &str, to: &str, arity: usize) {
    match e {
        Core::Quote { .. } | Core::DeclsQuote { .. } => {}
        Core::App(head, args) => {
            if let Core::Global(id, classes) = &mut **head {
                if classes.is_empty() && id.0 == from && args.len() == arity {
                    id.0 = to.to_string();
                }
            }
            rewrite_self_calls(head, from, to, arity);
            for a in args {
                rewrite_self_calls(a, from, to, arity);
            }
        }
        Core::Lam { env, .. } | Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } => {
            for a in env {
                rewrite_self_calls(a, from, to, arity);
            }
        }
        Core::Let(_, _, v, b) => {
            rewrite_self_calls(v, from, to, arity);
            rewrite_self_calls(b, from, to, arity);
        }
        Core::Join { body, rest, .. } => {
            rewrite_self_calls(body, from, to, arity);
            rewrite_self_calls(rest, from, to, arity);
        }
        Core::Jump { args, .. } => {
            for a in args {
                rewrite_self_calls(a, from, to, arity);
            }
        }
        Core::If(c, t, f) => {
            rewrite_self_calls(c, from, to, arity);
            rewrite_self_calls(&mut t.body, from, to, arity);
            rewrite_self_calls(&mut f.body, from, to, arity);
        }
        Core::Case { scrut, alts } => {
            rewrite_self_calls(scrut, from, to, arity);
            for a in alts {
                rewrite_self_calls(&mut a.body, from, to, arity);
            }
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::ClosureIs { closure: d, .. }
        | Core::ClosureEnv { closure: d, .. }
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => rewrite_self_calls(d, from, to, arity),
        _ => {}
    }
}

fn rewrite_poly_redirects(e: &mut Core, redirects: &HashMap<usize, String>) {
    let ptr = e as *const Core as usize;
    match e {
        Core::Quote { .. } | Core::DeclsQuote { .. } => {}
        Core::App(head, args) => {
            if let Some(target) = redirects.get(&ptr) {
                if let Core::Global(id, _) = &mut **head {
                    id.0 = target.clone();
                }
            }
            rewrite_poly_redirects(head, redirects);
            for a in args {
                rewrite_poly_redirects(a, redirects);
            }
        }
        Core::Lam { env, .. } | Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } => {
            for a in env {
                rewrite_poly_redirects(a, redirects);
            }
        }
        Core::Let(_, _, v, b) => {
            rewrite_poly_redirects(v, redirects);
            rewrite_poly_redirects(b, redirects);
        }
        Core::Join { body, rest, .. } => {
            rewrite_poly_redirects(body, redirects);
            rewrite_poly_redirects(rest, redirects);
        }
        Core::Jump { args, .. } => {
            for a in args {
                rewrite_poly_redirects(a, redirects);
            }
        }
        Core::If(c, t, f) => {
            rewrite_poly_redirects(c, redirects);
            rewrite_poly_redirects(&mut t.body, redirects);
            rewrite_poly_redirects(&mut f.body, redirects);
        }
        Core::Case { scrut, alts } => {
            rewrite_poly_redirects(scrut, redirects);
            for a in alts {
                rewrite_poly_redirects(&mut a.body, redirects);
            }
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::ClosureIs { closure: d, .. }
        | Core::ClosureEnv { closure: d, .. }
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => rewrite_poly_redirects(d, redirects),
        _ => {}
    }
}

fn polyvariant_specialize(program: &mut Program, analyzer: &Analyzer) -> usize {
    let mut eligible: HashSet<String> = HashSet::new();
    let mut fn_idx: HashMap<String, usize> = HashMap::new();
    for (idx, f) in program.fns.iter().enumerate() {
        fn_idx.insert(f.id.0.clone(), idx);
        let Some(info) = analyzer.fns.get(&f.id.0) else { continue };
        if !info.definable
            || f.params.is_empty()
            || analyzer.top_units.contains(&f.id.0)
            || f.id.0.contains("$lss")
            || analyzer.escaped_lams.iter().any(|(fid, _)| fid == &f.id.0)
            || core_node_count(&f.body, MAX_POLY_BODY_NODES) > MAX_POLY_BODY_NODES
            || !has_indirect_app(&f.body)
        {
            continue;
        }
        eligible.insert(f.id.0.clone());
    }
    if eligible.is_empty() {
        return 0;
    }

    let mut raw_sites: Vec<(usize, String, Vec<String>)> = Vec::new();
    for f in &program.fns {
        if f.prim.is_some() || f.ctor.is_some() || f.meta.prim_body {
            continue;
        }
        collect_poly_sites(&f.id.0, &f.body, analyzer, &eligible, &mut raw_sites);
    }
    if raw_sites.is_empty() {
        return 0;
    }

    let mut per_fn_counts: HashMap<String, usize> = HashMap::new();
    let mut sig_to_clone: HashMap<(String, Vec<String>), String> = HashMap::new();
    let mut redirects: HashMap<usize, String> = HashMap::new();
    let mut clone_specs: Vec<(String, String)> = Vec::new();

    for (ptr, callee, sigs) in raw_sites {
        let key = (callee.clone(), sigs);
        let clone_name = if let Some(existing) = sig_to_clone.get(&key) {
            existing.clone()
        } else {
            if clone_specs.len() >= MAX_TOTAL_POLY_CLONES {
                continue;
            }
            let cnt = per_fn_counts.get(&callee).copied().unwrap_or(0);
            if cnt >= MAX_POLY_CLONES_PER_FN {
                continue;
            }
            let mut k = cnt;
            let name = loop {
                let cand = format!("{callee}$lss{k}");
                if !analyzer.fns.contains_key(&cand) && !sig_to_clone.values().any(|v| v == &cand) {
                    break cand;
                }
                k += 1;
            };
            per_fn_counts.insert(callee.clone(), k + 1);
            sig_to_clone.insert(key, name.clone());
            clone_specs.push((callee, name.clone()));
            name
        };
        redirects.insert(ptr, clone_name);
    }
    if clone_specs.is_empty() {
        return 0;
    }

    let mut new_fns: Vec<crate::core::FnDef> = Vec::with_capacity(clone_specs.len());
    for (callee, clone_name) in clone_specs {
        let mut cloned = program.fns[fn_idx[&callee]].clone();
        cloned.id = GlobalId(clone_name.clone());
        rewrite_self_calls(&mut cloned.body, &callee, &clone_name, cloned.params.len());
        new_fns.push(cloned);
    }

    for f in &mut program.fns {
        if f.prim.is_some() || f.ctor.is_some() || f.meta.prim_body {
            continue;
        }
        rewrite_poly_redirects(&mut f.body, &redirects);
    }
    let count = new_fns.len();
    program.fns.extend(new_fns);
    count
}

// =========================================================================
// Phase 4: Web-Local Closure Representation Specialization
// =========================================================================

type TargetKey = (String, usize);

#[derive(Clone, Debug)]
struct WebAdtVariant {
    ctor_name: String,
    tag: usize,
    field_classes: Vec<Class>,
    kept_indices: Vec<usize>,
    slot_replacements: Vec<Option<Core>>,
}

#[derive(Clone, Debug)]
enum WebLowering {
    /// Single-capture `Class::Obj` passthrough: closure represented directly
    /// as the captured `Obj` word (no header, no allocation).
    ObjPassthrough { target: TargetKey },
    /// Captureless multi-lambda enum or compact `#Defunc$W` ADT carrying only
    /// retained captured fields `(fn_id, env_len)` -> `WebAdtVariant`.
    Adt {
        adt_name: String,
        variants: HashMap<TargetKey, WebAdtVariant>,
        ordered: Vec<(TargetKey, WebAdtVariant)>,
    },
}

#[derive(Clone, Debug)]
enum EnvSlotStat {
    Const(Core),
    NonConst { discardable: bool },
}

fn same_scalar_const(a: &Core, b: &Core) -> bool {
    match (a, b) {
        (Core::Int(x), Core::Int(y)) => x == y,
        (Core::Bool(x), Core::Bool(y)) => x == y,
        (Core::Unit, Core::Unit) => true,
        _ => false,
    }
}

fn classify_env_arg(e: &Core) -> EnvSlotStat {
    match e {
        Core::Int(_) | Core::Bool(_) | Core::Unit => EnvSlotStat::Const(e.clone()),
        other => EnvSlotStat::NonConst {
            discardable: is_trivial_arg(other),
        },
    }
}

fn pat_binds_local(pat: &CPat, target: LocalId) -> bool {
    match pat {
        CPat::Wild => false,
        CPat::Var(l, _) => *l == target,
        CPat::Con { fields, .. } => fields.iter().any(|l| *l == target),
    }
}

fn local_id_used(target: LocalId, e: &Core) -> bool {
    match e {
        Core::Var(v) => *v == target,
        Core::Let(lhs, _, v, b) => {
            local_id_used(target, v) || (*lhs != target && local_id_used(target, b))
        }
        Core::Join {
            params, body, rest, ..
        } => {
            local_id_used(target, rest)
                || (!params.iter().any(|(id, _)| *id == target) && local_id_used(target, body))
        }
        Core::Case { scrut, alts } => {
            local_id_used(target, scrut)
                || alts
                    .iter()
                    .any(|a| !pat_binds_local(&a.pat, target) && local_id_used(target, &a.body))
        }
        Core::RefSet(v, d, _)
        | Core::BoxInit(v, d, _)
        | Core::LazyInit(v, d)
        | Core::Dup(v, _, d)
        | Core::Drop(v, _, d) => *v == target || local_id_used(target, d),
        Core::Release {
            block,
            moved,
            rest,
            body,
            ..
        } => {
            *block == target
                || (!moved.iter().chain(rest).any(|(id, _)| *id == target)
                    && local_id_used(target, body))
        }
        Core::Lam { env, .. }
        | Core::InstDict(_, env, _)
        | Core::Reuse { args: env, .. }
        | Core::Jump { args: env, .. } => env.iter().any(|a| local_id_used(target, a)),
        Core::App(h, args) => {
            local_id_used(target, h) || args.iter().any(|a| local_id_used(target, a))
        }
        Core::If(c, t, f) => {
            local_id_used(target, c)
                || local_id_used(target, &t.body)
                || local_id_used(target, &f.body)
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::ClosureIs { closure: d, .. }
        | Core::ClosureEnv { closure: d, .. }
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _) => local_id_used(target, d),
        Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
            holes.iter().any(|h| local_id_used(target, h))
        }
        _ => false,
    }
}

struct WebDisjointSet {
    parent: Vec<usize>,
    tainted: Vec<bool>,
    has_consume: Vec<bool>,
    has_create: Vec<bool>,
    keys: Vec<TargetKey>,
    index: HashMap<TargetKey, usize>,
    env_stats: HashMap<TargetKey, Vec<EnvSlotStat>>,
}

impl WebDisjointSet {
    fn new() -> Self {
        Self {
            parent: Vec::new(),
            tainted: Vec::new(),
            has_consume: Vec::new(),
            has_create: Vec::new(),
            keys: Vec::new(),
            index: HashMap::new(),
            env_stats: HashMap::new(),
        }
    }

    fn record_env(&mut self, key: &TargetKey, args: &[Core]) {
        let entry = self
            .env_stats
            .entry(key.clone())
            .or_insert_with(|| args.iter().map(classify_env_arg).collect());
        if entry.len() != args.len() {
            return;
        }
        for (slot, arg) in entry.iter_mut().zip(args.iter()) {
            let next = classify_env_arg(arg);
            *slot = match (&*slot, &next) {
                (EnvSlotStat::Const(a), EnvSlotStat::Const(b)) if same_scalar_const(a, b) => {
                    EnvSlotStat::Const(a.clone())
                }
                (EnvSlotStat::Const(_), EnvSlotStat::Const(_)) => {
                    EnvSlotStat::NonConst { discardable: true }
                }
                (EnvSlotStat::Const(_), EnvSlotStat::NonConst { discardable })
                | (EnvSlotStat::NonConst { discardable }, EnvSlotStat::Const(_)) => {
                    EnvSlotStat::NonConst {
                        discardable: *discardable,
                    }
                }
                (
                    EnvSlotStat::NonConst { discardable: d1 },
                    EnvSlotStat::NonConst { discardable: d2 },
                ) => EnvSlotStat::NonConst {
                    discardable: *d1 && *d2,
                },
            };
        }
    }

    fn intern(&mut self, key: TargetKey) -> usize {
        if let Some(&id) = self.index.get(&key) {
            return id;
        }
        let id = self.keys.len();
        self.parent.push(id);
        self.tainted.push(false);
        self.has_consume.push(false);
        self.has_create.push(false);
        self.keys.push(key.clone());
        self.index.insert(key, id);
        id
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return;
        }
        self.parent[rb] = ra;
        self.tainted[ra] |= self.tainted[rb];
        self.has_consume[ra] |= self.has_consume[rb];
        self.has_create[ra] |= self.has_create[rb];
    }

    fn union_lamset(&mut self, set: &BTreeSet<ClosureTarget>, taint: bool) {
        let mut first: Option<usize> = None;
        for t in set {
            let id = self.intern((t.fn_id.clone(), t.env_len));
            if !t.classes.is_empty() || taint {
                let r = self.find(id);
                self.tainted[r] = true;
            }
            if let Some(f) = first {
                self.union(f, id);
            } else {
                first = Some(id);
            }
        }
    }

    fn taint_lamset(&mut self, lams: &LamSet) {
        match lams {
            LamSet::Unknown => {}
            LamSet::Finite(set) => self.union_lamset(set, true),
            LamSet::OpenWith(set) => self.union_lamset(set, true),
        }
    }

    fn absorb_absval(&mut self, v: &AbsVal) {
        let has_other = !matches!(&v.ctors, CtorSet::Finite(s) if s.is_empty())
            || !matches!(&v.dicts, DictSet::Finite(s) if s.is_empty());
        match &v.lams {
            LamSet::Unknown => {}
            LamSet::Finite(set) if !set.is_empty() => self.union_lamset(set, has_other),
            LamSet::Finite(_) => {}
            LamSet::OpenWith(set) => self.union_lamset(set, true),
        }
    }
}

fn has_closure_ops(e: &Core) -> bool {
    match e {
        Core::ClosureIs { .. } | Core::ClosureEnv { .. } | Core::Lam { .. } => true,
        Core::App(h, args) => has_closure_ops(h) || args.iter().any(has_closure_ops),
        Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } => env.iter().any(has_closure_ops),
        Core::Let(_, _, v, b) => has_closure_ops(v) || has_closure_ops(b),
        Core::Join { body, rest, .. } => has_closure_ops(body) || has_closure_ops(rest),
        Core::Jump { args, .. } => args.iter().any(has_closure_ops),
        Core::If(c, t, f) => has_closure_ops(c) || has_closure_ops(&t.body) || has_closure_ops(&f.body),
        Core::Case { scrut, alts } => has_closure_ops(scrut) || alts.iter().any(|a| has_closure_ops(&a.body)),
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => has_closure_ops(d),
        Core::Global(..) => true,
        _ => false,
    }
}

fn match_exhaustive_cascade<'a>(
    mut e: &'a Core,
    unit: &str,
    analyzer: &Analyzer,
) -> Option<(LocalId, Vec<(TargetKey, &'a Core)>)> {
    let Core::If(cond, _, _) = e else {
        return None;
    };
    let Core::ClosureIs { closure, .. } = &**cond else {
        return None;
    };
    let Core::Var(clo_var) = &**closure else {
        return None;
    };
    let mut branches: Vec<(TargetKey, &'a Core)> = Vec::new();
    let mut seen: HashSet<TargetKey> = HashSet::new();
    let scrut_lams = analyzer.eval_readonly(unit, &Core::Var(*clo_var)).lams;
    let mut all_distinct_fns = true;
    loop {
        match e {
            Core::If(c, t, f) => {
                let Core::ClosureIs { closure: cl, fn_id, env_len, check_env_len } = &**c else {
                    break;
                };
                let Core::Var(v) = &**cl else {
                    return None;
                };
                if *v != *clo_var {
                    return None;
                }
                if !check_env_len {
                    all_distinct_fns = false;
                }
                let key = (fn_id.0.clone(), *env_len);
                seen.insert(key.clone());
                branches.push((key, &*t.body));
                e = &*f.body;
            }
            _ => break,
        }
    }
    if branches.is_empty() {
        return None;
    }
    // Check else leaf is direct (no un-devirtualized App(Var(clo_var), ..) fallback).
    if let Core::App(h, _) = e {
        if matches!(&**h, Core::Var(v) if *v == *clo_var) {
            return None;
        }
    }
    // Recover last target key from scrutinee's remaining lambda set or direct App head.
    let last_key = match &scrut_lams {
        LamSet::Finite(set) => {
            let rem: Vec<TargetKey> = set
                .iter()
                .map(|t| (t.fn_id.clone(), t.env_len))
                .filter(|k| !seen.contains(k))
                .collect();
            if rem.len() == 1 {
                rem.into_iter().next().unwrap()
            } else if let Core::App(h, args) = e {
                if let Core::Global(gid, _) = &**h {
                    let info = analyzer.fns.get(&gid.0)?;
                    let tail_n = args
                        .iter()
                        .skip_while(|a| matches!(a, Core::ClosureEnv { closure, .. } if matches!(&**closure, Core::Var(v) if *v == *clo_var)))
                        .count();
                    let elen = info.arity.checked_sub(tail_n)?;
                    (gid.0.clone(), elen)
                } else {
                    return None;
                }
            } else {
                return None;
            }
        }
        _ => return None,
    };
    let _ = all_distinct_fns;
    branches.push((last_key, e));
    Some((*clo_var, branches))
}

fn scan_webs_expr(
    unit: &str,
    e: &Core,
    is_app_head: bool,
    in_tail: bool,
    analyzer: &Analyzer,
    main_id: Option<&str>,
    uf: &mut WebDisjointSet,
    handled_ptrs: &mut HashSet<usize>,
) {
    let ptr = e as *const Core as usize;
    if handled_ptrs.contains(&ptr) {
        return;
    }
    let val = analyzer.eval_readonly(unit, e);
    uf.absorb_absval(&val);
    if in_tail {
        if let Some(ret) = analyzer.returns.get(unit) {
            if matches!(ret.lams, LamSet::Unknown | LamSet::OpenWith(_)) {
                uf.taint_lamset(&val.lams);
            }
        }
    }
    match e {
        Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
            for h in holes {
                scan_webs_hole_taint(unit, h, analyzer, uf);
            }
        }
        Core::Lam { fn_id, env, classes } => {
            let key = (fn_id.0.clone(), env.len());
            uf.record_env(&key, env);
            let id = uf.intern(key);
            let r = uf.find(id);
            uf.has_create[r] = true;
            if !classes.is_empty() {
                uf.tainted[r] = true;
            }
            for a in env {
                scan_webs_expr(unit, a, false, false, analyzer, main_id, uf, handled_ptrs);
            }
        }
        Core::Global(gid, classes) if !is_app_head => {
            if let Some(info) = analyzer.fns.get(&gid.0) {
                if info.definable && info.arity > 0 {
                    let id = uf.intern((gid.0.clone(), 0));
                    let r = uf.find(id);
                    uf.has_create[r] = true;
                    if !classes.is_empty() {
                        uf.tainted[r] = true;
                    }
                }
            }
        }
        Core::App(head, args) => {
            match &**head {
                Core::Global(gid, classes) => {
                    if let Some(info) = analyzer.fns.get(&gid.0) {
                        if info.definable {
                            if args.len() < info.arity {
                                let key = (gid.0.clone(), args.len());
                                uf.record_env(&key, args);
                                let id = uf.intern(key);
                                let r = uf.find(id);
                                uf.has_create[r] = true;
                                if !classes.is_empty() {
                                    uf.tainted[r] = true;
                                }
                            } else if args.len() == info.arity {
                                for (k, a) in args.iter().enumerate() {
                                    let pval = analyzer.get_local(&gid.0, LocalId(k));
                                    if matches!(pval.lams, LamSet::Unknown | LamSet::OpenWith(_)) {
                                        let av = analyzer.eval_readonly(unit, a);
                                        uf.taint_lamset(&av.lams);
                                    }
                                }
                            } else {
                                let rv = analyzer.get_return(&gid.0);
                                uf.taint_lamset(&rv.lams);
                                for a in args {
                                    let av = analyzer.eval_readonly(unit, a);
                                    uf.taint_lamset(&av.lams);
                                }
                            }
                        } else {
                            for a in args {
                                let av = analyzer.eval_readonly(unit, a);
                                uf.taint_lamset(&av.lams);
                            }
                        }
                    } else {
                        for a in args {
                            let av = analyzer.eval_readonly(unit, a);
                            uf.taint_lamset(&av.lams);
                        }
                    }
                }
                Core::Ctor(..) => {}
                Core::Prim(_) | Core::Foreign(_) => {
                    for a in args {
                        let av = analyzer.eval_readonly(unit, a);
                        uf.taint_lamset(&av.lams);
                    }
                }
                _ => {
                    // Remaining indirect App or un-rewritten DictProj/Lam: taint all head & arg targets.
                    let hv = analyzer.eval_readonly(unit, head);
                    uf.taint_lamset(&hv.lams);
                    for a in args {
                        let av = analyzer.eval_readonly(unit, a);
                        uf.taint_lamset(&av.lams);
                    }
                }
            }
            scan_webs_expr(unit, head, true, false, analyzer, main_id, uf, handled_ptrs);
            for a in args {
                scan_webs_expr(unit, a, false, false, analyzer, main_id, uf, handled_ptrs);
            }
        }
        Core::Let(lhs, _, v, b) => {
            let lv = analyzer.get_local(unit, *lhs);
            if matches!(lv.lams, LamSet::Unknown | LamSet::OpenWith(_)) {
                let vv = analyzer.eval_readonly(unit, v);
                uf.taint_lamset(&vv.lams);
            }
            scan_webs_expr(unit, v, false, false, analyzer, main_id, uf, handled_ptrs);
            scan_webs_expr(unit, b, false, in_tail, analyzer, main_id, uf, handled_ptrs);
        }
        Core::Join { body, rest, .. } => {
            scan_webs_expr(unit, body, false, in_tail, analyzer, main_id, uf, handled_ptrs);
            scan_webs_expr(unit, rest, false, in_tail, analyzer, main_id, uf, handled_ptrs);
        }
        Core::Jump { id, args } => {
            for (j, a) in args.iter().enumerate() {
                let jp = analyzer.get_join_param(unit, *id, j);
                if matches!(jp.lams, LamSet::Unknown | LamSet::OpenWith(_)) {
                    let av = analyzer.eval_readonly(unit, a);
                    uf.taint_lamset(&av.lams);
                }
                scan_webs_expr(unit, a, false, false, analyzer, main_id, uf, handled_ptrs);
            }
        }
        Core::If(c, t, f) => {
            if let Some((clo_var, branches)) = match_exhaustive_cascade(e, unit, analyzer) {
                let mut first_id: Option<usize> = None;
                let scrut_lams = analyzer.eval_readonly(unit, &Core::Var(clo_var)).lams;
                let mut valid = true;
                let mut expected_env_by_target: HashMap<usize, usize> = HashMap::new();
                for (key, body) in &branches {
                    let tid = uf.intern(key.clone());
                    let tr = uf.find(tid);
                    uf.has_consume[tr] = true;
                    expected_env_by_target.insert(tr, key.1);
                    if let Some(f0) = first_id {
                        uf.union(f0, tid);
                    } else {
                        first_id = Some(tid);
                    }
                    let mut cur_e: &Core = body;
                    if cur_e as *const Core as usize == ptr {
                        valid = false;
                    }
                    let _ = &mut cur_e;
                }
                if let LamSet::Finite(set) = &scrut_lams {
                    for st in set {
                        let tid = uf.intern((st.fn_id.clone(), st.env_len));
                        if let Some(f0) = first_id {
                            uf.union(f0, tid);
                        }
                    }
                } else {
                    valid = false;
                }
                // Mark nested If ClosureIs nodes in the cascade as handled and walk their bodies cleanly.
                let mut walk_if = e;
                for (bidx, (key, body)) in branches.iter().enumerate() {
                    if bidx < branches.len() - 1 {
                        handled_ptrs.insert(walk_if as *const Core as usize);
                        let Core::If(cc, _, ff) = walk_if else { unreachable!() };
                        handled_ptrs.insert(&**cc as *const Core as usize);
                        // Verify all ClosureEnv on clo_var in `body` have index < key.1.
                        if !verify_branch_closure_envs(body, clo_var, key.1) {
                            let tid = uf.intern(key.clone());
                            let r = uf.find(tid);
                            uf.tainted[r] = true;
                        }
                        scan_branch_without_tainting_own_env(unit, body, clo_var, in_tail, analyzer, main_id, uf, handled_ptrs);
                        walk_if = &*ff.body;
                    } else {
                        if !verify_branch_closure_envs(body, clo_var, key.1) {
                            let tid = uf.intern(key.clone());
                            let r = uf.find(tid);
                            uf.tainted[r] = true;
                        }
                        scan_branch_without_tainting_own_env(unit, body, clo_var, in_tail, analyzer, main_id, uf, handled_ptrs);
                    }
                }
                if !valid {
                    if let Some(f0) = first_id {
                        let r = uf.find(f0);
                        uf.tainted[r] = true;
                    }
                }
                return;
            }
            if matches!(val.lams, LamSet::Unknown | LamSet::OpenWith(_)) {
                let tv = analyzer.eval_readonly(unit, &t.body);
                let fv = analyzer.eval_readonly(unit, &f.body);
                uf.taint_lamset(&tv.lams);
                uf.taint_lamset(&fv.lams);
            }
            scan_webs_expr(unit, c, false, false, analyzer, main_id, uf, handled_ptrs);
            scan_webs_expr(unit, &t.body, false, in_tail, analyzer, main_id, uf, handled_ptrs);
            scan_webs_expr(unit, &f.body, false, in_tail, analyzer, main_id, uf, handled_ptrs);
        }
        Core::Case { scrut, alts } => {
            let sv = analyzer.eval_readonly(unit, scrut);
            for a in alts {
                match &a.pat {
                    CPat::Wild => {}
                    CPat::Var(l, _) => {
                        let lv = analyzer.get_local(unit, *l);
                        if matches!(lv.lams, LamSet::Unknown | LamSet::OpenWith(_)) {
                            uf.taint_lamset(&sv.lams);
                        }
                    }
                    CPat::Con { tag, fields, .. } => {
                        for (j, fvar) in fields.iter().enumerate() {
                            let fv = analyzer.get_local(unit, *fvar);
                            if matches!(fv.lams, LamSet::Unknown | LamSet::OpenWith(_)) {
                                if let CtorSet::Finite(sids) = &sv.ctors {
                                    for &sid in sids {
                                        let site = &analyzer.sites[sid.0];
                                        if site.tag == *tag && j < site.fields.len() {
                                            uf.taint_lamset(&site.fields[j].lams);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if matches!(val.lams, LamSet::Unknown | LamSet::OpenWith(_)) {
                    let av = analyzer.eval_readonly(unit, &a.body);
                    uf.taint_lamset(&av.lams);
                }
                scan_webs_expr(unit, &a.body, false, in_tail, analyzer, main_id, uf, handled_ptrs);
            }
            scan_webs_expr(unit, scrut, false, false, analyzer, main_id, uf, handled_ptrs);
        }
        Core::ClosureIs { closure, fn_id, env_len, .. } => {
            // Standalone ClosureIs outside a recognized exhaustive cascade taints target & scrutinee.
            let id = uf.intern((fn_id.0.clone(), *env_len));
            let r = uf.find(id);
            uf.tainted[r] = true;
            let cv = analyzer.eval_readonly(unit, closure);
            uf.taint_lamset(&cv.lams);
            scan_webs_expr(unit, closure, false, false, analyzer, main_id, uf, handled_ptrs);
        }
        Core::ClosureEnv { closure, index, .. } => {
            let cv = analyzer.eval_readonly(unit, closure);
            if let (Core::Var(_), LamSet::Finite(set)) = (&**closure, &cv.lams) {
                if set.len() == 1 {
                    let t = set.iter().next().unwrap();
                    let id = uf.intern((t.fn_id.clone(), t.env_len));
                    let r = uf.find(id);
                    uf.has_consume[r] = true;
                    if *index >= t.env_len {
                        uf.tainted[r] = true;
                    }
                } else {
                    uf.taint_lamset(&cv.lams);
                }
            } else {
                uf.taint_lamset(&cv.lams);
            }
            scan_webs_expr(unit, closure, false, false, analyzer, main_id, uf, handled_ptrs);
        }
        Core::DictProj(d, idx, ..) => {
            let dv = analyzer.eval_readonly(unit, d);
            let pv = analyzer.resolve_dict_proj(&dv, *idx);
            uf.taint_lamset(&pv.lams);
            scan_webs_expr(unit, d, false, false, analyzer, main_id, uf, handled_ptrs);
        }
        Core::Proj(d, _)
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => {
            scan_webs_expr(unit, d, false, false, analyzer, main_id, uf, handled_ptrs);
        }
        Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } => {
            for a in env {
                scan_webs_expr(unit, a, false, false, analyzer, main_id, uf, handled_ptrs);
            }
        }
        _ => {}
    }
}

fn scan_branch_without_tainting_own_env(
    unit: &str,
    e: &Core,
    clo_var: LocalId,
    in_tail: bool,
    analyzer: &Analyzer,
    main_id: Option<&str>,
    uf: &mut WebDisjointSet,
    handled_ptrs: &mut HashSet<usize>,
) {
    // Recurse, marking valid ClosureEnv { closure: Var(c) } when c == clo_var as handled
    // so scan_webs_expr does not reject multi-target branches where scrutinised Var has |set| > 1.
    mark_branch_closure_envs(e, clo_var, handled_ptrs);
    scan_webs_expr(unit, e, false, in_tail, analyzer, main_id, uf, handled_ptrs);
}

fn mark_branch_closure_envs(e: &Core, clo_var: LocalId, handled_ptrs: &mut HashSet<usize>) {
    match e {
        Core::ClosureEnv { closure, .. } if matches!(&**closure, Core::Var(v) if *v == clo_var) => {
            handled_ptrs.insert(e as *const Core as usize);
        }
        Core::App(h, args) => {
            mark_branch_closure_envs(h, clo_var, handled_ptrs);
            for a in args {
                mark_branch_closure_envs(a, clo_var, handled_ptrs);
            }
        }
        Core::Let(_, _, v, b) => {
            mark_branch_closure_envs(v, clo_var, handled_ptrs);
            mark_branch_closure_envs(b, clo_var, handled_ptrs);
        }
        Core::If(c, t, f) => {
            mark_branch_closure_envs(c, clo_var, handled_ptrs);
            mark_branch_closure_envs(&t.body, clo_var, handled_ptrs);
            mark_branch_closure_envs(&f.body, clo_var, handled_ptrs);
        }
        Core::Case { scrut, alts } => {
            mark_branch_closure_envs(scrut, clo_var, handled_ptrs);
            for a in alts {
                mark_branch_closure_envs(&a.body, clo_var, handled_ptrs);
            }
        }
        Core::Lam { env, .. } | Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } | Core::Jump { args: env, .. } => {
            for a in env {
                mark_branch_closure_envs(a, clo_var, handled_ptrs);
            }
        }
        Core::Join { body, rest, .. } => {
            mark_branch_closure_envs(body, clo_var, handled_ptrs);
            mark_branch_closure_envs(rest, clo_var, handled_ptrs);
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => mark_branch_closure_envs(d, clo_var, handled_ptrs),
        _ => {}
    }
}

fn verify_branch_closure_envs(e: &Core, clo_var: LocalId, env_len: usize) -> bool {
    match e {
        Core::ClosureEnv { closure, index, .. } if matches!(&**closure, Core::Var(v) if *v == clo_var) => {
            *index < env_len
        }
        Core::App(h, args) => {
            verify_branch_closure_envs(h, clo_var, env_len)
                && args.iter().all(|a| verify_branch_closure_envs(a, clo_var, env_len))
        }
        Core::Let(_, _, v, b) => {
            verify_branch_closure_envs(v, clo_var, env_len)
                && verify_branch_closure_envs(b, clo_var, env_len)
        }
        Core::If(c, t, f) => {
            verify_branch_closure_envs(c, clo_var, env_len)
                && verify_branch_closure_envs(&t.body, clo_var, env_len)
                && verify_branch_closure_envs(&f.body, clo_var, env_len)
        }
        Core::Case { scrut, alts } => {
            verify_branch_closure_envs(scrut, clo_var, env_len)
                && alts.iter().all(|a| verify_branch_closure_envs(&a.body, clo_var, env_len))
        }
        Core::Lam { env, .. } | Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } | Core::Jump { args: env, .. } => {
            env.iter().all(|a| verify_branch_closure_envs(a, clo_var, env_len))
        }
        Core::Join { body, rest, .. } => {
            verify_branch_closure_envs(body, clo_var, env_len)
                && verify_branch_closure_envs(rest, clo_var, env_len)
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => verify_branch_closure_envs(d, clo_var, env_len),
        _ => true,
    }
}

fn scan_webs_hole_taint(unit: &str, e: &Core, analyzer: &Analyzer, uf: &mut WebDisjointSet) {
    let v = analyzer.eval_readonly(unit, e);
    uf.taint_lamset(&v.lams);
    match e {
        Core::Lam { fn_id, env, .. } => {
            let id = uf.intern((fn_id.0.clone(), env.len()));
            let r = uf.find(id);
            uf.tainted[r] = true;
            for a in env {
                scan_webs_hole_taint(unit, a, analyzer, uf);
            }
        }
        Core::Global(gid, _) => {
            let id = uf.intern((gid.0.clone(), 0));
            let r = uf.find(id);
            uf.tainted[r] = true;
        }
        Core::ClosureIs { fn_id, env_len, .. } => {
            let id = uf.intern((fn_id.0.clone(), *env_len));
            let r = uf.find(id);
            uf.tainted[r] = true;
        }
        Core::App(h, args) => {
            scan_webs_hole_taint(unit, h, analyzer, uf);
            for a in args {
                scan_webs_hole_taint(unit, a, analyzer, uf);
            }
        }
        _ => {}
    }
}

fn subst_closure_envs_with_replacements(e: &mut Core, clo_var: LocalId, replacements: &[Core]) {
    match e {
        Core::ClosureEnv { closure, index, .. }
            if matches!(&**closure, Core::Var(v) if *v == clo_var) =>
        {
            *e = replacements[*index].clone();
        }
        Core::App(h, args) => {
            subst_closure_envs_with_replacements(h, clo_var, replacements);
            for a in args {
                subst_closure_envs_with_replacements(a, clo_var, replacements);
            }
        }
        Core::Lam { env, .. }
        | Core::InstDict(_, env, _)
        | Core::Reuse { args: env, .. }
        | Core::Jump { args: env, .. } => {
            for a in env {
                subst_closure_envs_with_replacements(a, clo_var, replacements);
            }
        }
        Core::Let(_, _, v, b) => {
            subst_closure_envs_with_replacements(v, clo_var, replacements);
            subst_closure_envs_with_replacements(b, clo_var, replacements);
        }
        Core::Join { body, rest, .. } => {
            subst_closure_envs_with_replacements(body, clo_var, replacements);
            subst_closure_envs_with_replacements(rest, clo_var, replacements);
        }
        Core::If(c, t, f) => {
            subst_closure_envs_with_replacements(c, clo_var, replacements);
            subst_closure_envs_with_replacements(&mut t.body, clo_var, replacements);
            subst_closure_envs_with_replacements(&mut f.body, clo_var, replacements);
        }
        Core::Case { scrut, alts } => {
            subst_closure_envs_with_replacements(scrut, clo_var, replacements);
            for a in alts {
                subst_closure_envs_with_replacements(&mut a.body, clo_var, replacements);
            }
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::ClosureIs { closure: d, .. }
        | Core::ClosureEnv { closure: d, .. }
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => {
            subst_closure_envs_with_replacements(d, clo_var, replacements)
        }
        _ => {}
    }
}

fn build_variant_replacements(
    env_len: usize,
    variant: &WebAdtVariant,
    next_local: &mut usize,
) -> (Vec<LocalId>, Vec<Core>) {
    let mut field_vars = Vec::with_capacity(variant.kept_indices.len());
    for _ in 0..variant.kept_indices.len() {
        let lv = LocalId(*next_local);
        *next_local += 1;
        field_vars.push(lv);
    }
    let mut replacements = Vec::with_capacity(env_len);
    let mut ki = 0usize;
    for j in 0..env_len {
        if let Some(rep) = &variant.slot_replacements[j] {
            replacements.push(rep.clone());
        } else {
            replacements.push(Core::Var(field_vars[ki]));
            ki += 1;
        }
    }
    (field_vars, replacements)
}

fn find_direct_app_using_closure_env<'a>(
    e: &'a Core,
    unit: &str,
    analyzer: &Analyzer,
    key_to_web: &HashMap<TargetKey, usize>,
    webs: &[WebLowering],
    known_web_envs: &HashMap<LocalId, Vec<Core>>,
) -> Option<(LocalId, usize)> {
    match e {
        Core::ClosureEnv { closure, index, .. } => {
            let Core::Var(clo_var) = &**closure else {
                return None;
            };
            if known_web_envs.contains_key(clo_var) {
                return None;
            }
            let cv = analyzer.eval_readonly(unit, closure);
            if let LamSet::Finite(set) = &cv.lams {
                if set.len() == 1 {
                    let t = set.iter().next().unwrap();
                    let k = (t.fn_id.clone(), t.env_len);
                    if let Some(&wi) = key_to_web.get(&k) {
                        if let WebLowering::Adt { variants, .. } = &webs[wi] {
                            if let Some(variant) = variants.get(&k) {
                                if variant.slot_replacements[*index].is_some() {
                                    return None;
                                }
                                return Some((*clo_var, wi));
                            }
                        }
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn extract_trivial_web_env(
    v: &Core,
    fns: &HashMap<String, FnInfo>,
    key_to_web: &HashMap<TargetKey, usize>,
) -> Option<Vec<Core>> {
    match v {
        Core::Lam {
            fn_id,
            env,
            classes,
        } if classes.is_empty() && env.iter().all(is_trivial_arg) => {
            let k = (fn_id.0.clone(), env.len());
            key_to_web.contains_key(&k).then(|| env.clone())
        }
        Core::App(h, args) => {
            if let Core::Global(gid, classes) = &**h {
                if classes.is_empty()
                    && args.iter().all(is_trivial_arg)
                    && fns
                        .get(&gid.0)
                        .is_some_and(|i| i.definable && args.len() < i.arity)
                {
                    let k = (gid.0.clone(), args.len());
                    return key_to_web.contains_key(&k).then(|| args.clone());
                }
            }
            None
        }
        _ => None,
    }
}

fn web_envs_without_shadow(
    known: &HashMap<LocalId, Vec<Core>>,
    binders: &[LocalId],
) -> HashMap<LocalId, Vec<Core>> {
    if binders.is_empty() || known.is_empty() {
        return known.clone();
    }
    known
        .iter()
        .filter(|(k, env)| {
            !binders.contains(k)
                && !env
                    .iter()
                    .any(|a| matches!(a, Core::Var(v) if binders.contains(v)))
        })
        .map(|(k, v)| (*k, v.clone()))
        .collect()
}

fn rewrite_webs_expr(
    e: &mut Core,
    unit: &str,
    analyzer: &Analyzer,
    key_to_web: &HashMap<TargetKey, usize>,
    webs: &[WebLowering],
    known_web_envs: &HashMap<LocalId, Vec<Core>>,
    next_local: &mut usize,
    rewritten: &mut usize,
) {
    match e {
        Core::Quote { .. } | Core::DeclsQuote { .. } => {}
        Core::If(..) => {
            if let Some((clo_var, raw_branches)) = match_exhaustive_cascade(e, unit, analyzer) {
                if let Some(&wi) = raw_branches.first().and_then(|(k, _)| key_to_web.get(k)) {
                    if let WebLowering::Adt {
                        variants, ordered, ..
                    } = &webs[wi]
                    {
                        let branch_info: Vec<(TargetKey, Core)> = raw_branches
                            .into_iter()
                            .map(|(k, b)| (k, b.clone()))
                            .collect();
                        let mut covered_keys: HashSet<TargetKey> = HashSet::new();
                        let mut alts: Vec<CAlt<Core>> = Vec::with_capacity(ordered.len());
                        for (k, mut body) in branch_info {
                            covered_keys.insert(k.clone());
                            rewrite_webs_expr(
                                &mut body,
                                unit,
                                analyzer,
                                key_to_web,
                                webs,
                                known_web_envs,
                                next_local,
                                rewritten,
                            );
                            let variant = &variants[&k];
                            let (field_vars, replacements) =
                                build_variant_replacements(k.1, variant, next_local);
                            subst_closure_envs_with_replacements(&mut body, clo_var, &replacements);
                            alts.push(CAlt::new(
                                CPat::Con {
                                    tag: variant.tag,
                                    fields: field_vars,
                                    classes: variant.field_classes.clone(),
                                },
                                body,
                            ));
                        }
                        if covered_keys.len() < ordered.len() {
                            // Unreachable missing variant arm in case subset arrived here:
                            // keep exhaustive Case by adding missing Con arms.
                            let missing_first =
                                alts.last().map(|a| (*a.body).clone()).unwrap_or(Core::Unit);
                            for (mk, mv) in ordered {
                                if !covered_keys.contains(mk) {
                                    let (field_vars, _) =
                                        build_variant_replacements(mk.1, mv, next_local);
                                    alts.push(CAlt::new(
                                        CPat::Con {
                                            tag: mv.tag,
                                            fields: field_vars,
                                            classes: mv.field_classes.clone(),
                                        },
                                        missing_first.clone(),
                                    ));
                                }
                            }
                        }
                        alts.sort_by_key(|a| match &a.pat {
                            CPat::Con { tag, .. } => *tag,
                            _ => usize::MAX,
                        });
                        *e = Core::Case {
                            scrut: Box::new(Core::Var(clo_var)),
                            alts,
                        };
                        *rewritten += 1;
                        return;
                    }
                }
            }
            let Core::If(c, t, f) = e else { unreachable!() };
            rewrite_webs_expr(
                c,
                unit,
                analyzer,
                key_to_web,
                webs,
                known_web_envs,
                next_local,
                rewritten,
            );
            rewrite_webs_expr(
                &mut t.body,
                unit,
                analyzer,
                key_to_web,
                webs,
                known_web_envs,
                next_local,
                rewritten,
            );
            rewrite_webs_expr(
                &mut f.body,
                unit,
                analyzer,
                key_to_web,
                webs,
                known_web_envs,
                next_local,
                rewritten,
            );
        }
        Core::App(head, args) => {
            // Check singleton Tier 4 ADT ClosureEnv unboxing inside a direct call's arguments.
            let mut single_adt_unbox: Option<(LocalId, TargetKey, WebAdtVariant, bool)> = None;
            for a in args.iter() {
                if let Some((clo_var, wi)) = find_direct_app_using_closure_env(
                    a,
                    unit,
                    analyzer,
                    key_to_web,
                    webs,
                    known_web_envs,
                ) {
                    if let WebLowering::Adt {
                        variants, ordered, ..
                    } = &webs[wi]
                    {
                        let cv = analyzer.eval_readonly(unit, &Core::Var(clo_var));
                        if let LamSet::Finite(set) = &cv.lams {
                            if set.len() == 1 {
                                let t = set.iter().next().unwrap();
                                let tk = (t.fn_id.clone(), t.env_len);
                                if let Some(variant) = variants.get(&tk) {
                                    single_adt_unbox =
                                        Some((clo_var, tk, variant.clone(), ordered.len() > 1));
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            if let Some((clo_var, tk, variant, needs_wild)) = single_adt_unbox {
                rewrite_webs_expr(
                    head,
                    unit,
                    analyzer,
                    key_to_web,
                    webs,
                    known_web_envs,
                    next_local,
                    rewritten,
                );
                for a in args.iter_mut() {
                    rewrite_webs_expr(
                        a,
                        unit,
                        analyzer,
                        key_to_web,
                        webs,
                        known_web_envs,
                        next_local,
                        rewritten,
                    );
                }
                let (field_vars, replacements) =
                    build_variant_replacements(tk.1, &variant, next_local);
                let mut inner = std::mem::replace(e, Core::Unit);
                subst_closure_envs_with_replacements(&mut inner, clo_var, &replacements);
                if field_vars.is_empty() && !needs_wild {
                    *e = inner;
                } else {
                    let mut alts = vec![CAlt::new(
                        CPat::Con {
                            tag: variant.tag,
                            fields: field_vars,
                            classes: variant.field_classes,
                        },
                        inner,
                    )];
                    if needs_wild {
                        alts.push(CAlt::new(CPat::Wild, Core::Fault));
                    }
                    *e = Core::Case {
                        scrut: Box::new(Core::Var(clo_var)),
                        alts,
                    };
                }
                *rewritten += 1;
                return;
            }
            if let Core::Global(gid, classes) = &**head {
                if classes.is_empty() {
                    if let Some(info) = analyzer.fns.get(&gid.0) {
                        if info.definable && args.len() < info.arity {
                            let k = (gid.0.clone(), args.len());
                            if let Some(&wi) = key_to_web.get(&k) {
                                for a in args.iter_mut() {
                                    rewrite_webs_expr(
                                        a,
                                        unit,
                                        analyzer,
                                        key_to_web,
                                        webs,
                                        known_web_envs,
                                        next_local,
                                        rewritten,
                                    );
                                }
                                let mut moved_args = std::mem::take(args);
                                match &webs[wi] {
                                    WebLowering::ObjPassthrough { .. } => {
                                        *e = moved_args.into_iter().next().unwrap();
                                        *rewritten += 1;
                                        return;
                                    }
                                    WebLowering::Adt { variants, .. } => {
                                        let variant = &variants[&k];
                                        let kept_args: Vec<Core> = variant
                                            .kept_indices
                                            .iter()
                                            .map(|&j| std::mem::replace(&mut moved_args[j], Core::Unit))
                                            .collect();
                                        *e = if kept_args.is_empty() {
                                            Core::Ctor(GlobalId(variant.ctor_name.clone()), Vec::new())
                                        } else {
                                            Core::App(
                                                Box::new(Core::Ctor(
                                                    GlobalId(variant.ctor_name.clone()),
                                                    Vec::new(),
                                                )),
                                                kept_args,
                                            )
                                        };
                                        *rewritten += 1;
                                        return;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if !matches!(&**head, Core::Global(..)) {
                rewrite_webs_expr(
                    head,
                    unit,
                    analyzer,
                    key_to_web,
                    webs,
                    known_web_envs,
                    next_local,
                    rewritten,
                );
            }
            for a in args.iter_mut() {
                rewrite_webs_expr(
                    a,
                    unit,
                    analyzer,
                    key_to_web,
                    webs,
                    known_web_envs,
                    next_local,
                    rewritten,
                );
            }
        }
        Core::Lam {
            fn_id,
            env,
            classes,
        } => {
            for a in env.iter_mut() {
                rewrite_webs_expr(
                    a,
                    unit,
                    analyzer,
                    key_to_web,
                    webs,
                    known_web_envs,
                    next_local,
                    rewritten,
                );
            }
            if classes.is_empty() {
                let k = (fn_id.0.clone(), env.len());
                if let Some(&wi) = key_to_web.get(&k) {
                    let mut moved_env = std::mem::take(env);
                    match &webs[wi] {
                        WebLowering::ObjPassthrough { .. } => {
                            *e = moved_env.into_iter().next().unwrap();
                            *rewritten += 1;
                            return;
                        }
                        WebLowering::Adt { variants, .. } => {
                            let variant = &variants[&k];
                            let kept_args: Vec<Core> = variant
                                .kept_indices
                                .iter()
                                .map(|&j| std::mem::replace(&mut moved_env[j], Core::Unit))
                                .collect();
                            *e = if kept_args.is_empty() {
                                Core::Ctor(GlobalId(variant.ctor_name.clone()), Vec::new())
                            } else {
                                Core::App(
                                    Box::new(Core::Ctor(
                                        GlobalId(variant.ctor_name.clone()),
                                        Vec::new(),
                                    )),
                                    kept_args,
                                )
                            };
                            *rewritten += 1;
                            return;
                        }
                    }
                }
            }
        }
        Core::Global(gid, classes) => {
            if classes.is_empty() {
                let k = (gid.0.clone(), 0);
                if let Some(&wi) = key_to_web.get(&k) {
                    if let WebLowering::Adt { variants, .. } = &webs[wi] {
                        let variant = &variants[&k];
                        *e = Core::Ctor(GlobalId(variant.ctor_name.clone()), Vec::new());
                        *rewritten += 1;
                        return;
                    }
                }
            }
        }
        Core::ClosureEnv { closure, index, .. } => {
            let clo_clone = closure.clone();
            let idx = *index;
            if let Core::Var(clo_var) = &*clo_clone {
                if let Some(known_env) = known_web_envs.get(clo_var) {
                    if idx < known_env.len() {
                        *e = known_env[idx].clone();
                        *rewritten += 1;
                        return;
                    }
                }
                let cv = analyzer.eval_readonly(unit, &clo_clone);
                if let LamSet::Finite(set) = &cv.lams {
                    if set.len() == 1 {
                        let t = set.iter().next().unwrap();
                        let k = (t.fn_id.clone(), t.env_len);
                        if let Some(&wi) = key_to_web.get(&k) {
                            match &webs[wi] {
                                WebLowering::ObjPassthrough { .. } if idx == 0 => {
                                    *e = *clo_clone;
                                    *rewritten += 1;
                                    return;
                                }
                                WebLowering::Adt {
                                    variants, ordered, ..
                                } => {
                                    if let Some(variant) = variants.get(&k) {
                                        if let Some(rep) = &variant.slot_replacements[idx] {
                                            *e = rep.clone();
                                            *rewritten += 1;
                                            return;
                                        }
                                        let (field_vars, replacements) =
                                            build_variant_replacements(k.1, variant, next_local);
                                        let chosen = replacements[idx].clone();
                                        let mut alts = vec![CAlt::new(
                                            CPat::Con {
                                                tag: variant.tag,
                                                fields: field_vars,
                                                classes: variant.field_classes.clone(),
                                            },
                                            chosen,
                                        )];
                                        if ordered.len() > 1 {
                                            alts.push(CAlt::new(CPat::Wild, Core::Fault));
                                        }
                                        *e = Core::Case {
                                            scrut: clo_clone,
                                            alts,
                                        };
                                        *rewritten += 1;
                                        return;
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            rewrite_webs_expr(
                closure,
                unit,
                analyzer,
                key_to_web,
                webs,
                known_web_envs,
                next_local,
                rewritten,
            );
        }
        Core::Let(lhs, _, v, b) => {
            let opt_env = extract_trivial_web_env(v, &analyzer.fns, key_to_web);
            rewrite_webs_expr(
                v,
                unit,
                analyzer,
                key_to_web,
                webs,
                known_web_envs,
                next_local,
                rewritten,
            );
            let mut inner_envs = web_envs_without_shadow(known_web_envs, &[*lhs]);
            if let Some(env) = opt_env {
                inner_envs.insert(*lhs, env);
            }
            rewrite_webs_expr(
                b,
                unit,
                analyzer,
                key_to_web,
                webs,
                &inner_envs,
                next_local,
                rewritten,
            );
        }
        Core::Join {
            params, body, rest, ..
        } => {
            let p_ids: Vec<LocalId> = params.iter().map(|(id, _)| *id).collect();
            let body_envs = web_envs_without_shadow(known_web_envs, &p_ids);
            rewrite_webs_expr(
                body,
                unit,
                analyzer,
                key_to_web,
                webs,
                &body_envs,
                next_local,
                rewritten,
            );
            rewrite_webs_expr(
                rest,
                unit,
                analyzer,
                key_to_web,
                webs,
                known_web_envs,
                next_local,
                rewritten,
            );
        }
        Core::Jump { args, .. } | Core::InstDict(_, args, _) | Core::Reuse { args, .. } => {
            for a in args {
                rewrite_webs_expr(
                    a,
                    unit,
                    analyzer,
                    key_to_web,
                    webs,
                    known_web_envs,
                    next_local,
                    rewritten,
                );
            }
        }
        Core::Case { scrut, alts } => {
            rewrite_webs_expr(
                scrut,
                unit,
                analyzer,
                key_to_web,
                webs,
                known_web_envs,
                next_local,
                rewritten,
            );
            for a in alts {
                let mut binders = Vec::new();
                match &a.pat {
                    CPat::Var(l, _) => binders.push(*l),
                    CPat::Con { fields, .. } => binders.extend(fields.iter().copied()),
                    CPat::Wild => {}
                }
                let alt_envs = web_envs_without_shadow(known_web_envs, &binders);
                rewrite_webs_expr(
                    &mut a.body,
                    unit,
                    analyzer,
                    key_to_web,
                    webs,
                    &alt_envs,
                    next_local,
                    rewritten,
                );
            }
        }
        Core::DictProj(d, ..)
        | Core::Proj(d, _)
        | Core::ClosureIs { closure: d, .. }
        | Core::Demand(d, _)
        | Core::BoxGet(d, _)
        | Core::BoxClear(d, _)
        | Core::LazyInit(_, d)
        | Core::BoxInit(_, d, _)
        | Core::RefSet(_, d, _)
        | Core::Dup(_, _, d)
        | Core::Drop(_, _, d)
        | Core::Release { body: d, .. } => {
            rewrite_webs_expr(
                d,
                unit,
                analyzer,
                key_to_web,
                webs,
                known_web_envs,
                next_local,
                rewritten,
            );
        }
        _ => {}
    }
}

fn specialize_webs(program: &mut Program, next_local: &mut usize) -> usize {
    let any_closure_work = program.fns.iter().any(|f| {
        f.prim.is_none() && f.ctor.is_none() && !f.meta.prim_body && has_closure_ops(&f.body)
    });
    if !any_closure_work {
        return 0;
    }
    let mut analyzer = Analyzer::new(program);
    analyzer.run_fixpoint(program);
    let main_id = program.main.as_ref().map(|m| m.0.as_str());

    let mut uf = WebDisjointSet::new();
    for rv in analyzer.returns.values() {
        uf.absorb_absval(rv);
    }
    for lmap in analyzer.locals.values() {
        for lv in lmap.values() {
            uf.absorb_absval(lv);
        }
    }
    for jmap in analyzer.join_params.values() {
        for jv in jmap.values() {
            uf.absorb_absval(jv);
        }
    }
    for site in &analyzer.sites {
        for fv in &site.fields {
            uf.absorb_absval(fv);
        }
    }
    for (fid, elen) in &analyzer.escaped_lams {
        let id = uf.intern((fid.clone(), *elen));
        let r = uf.find(id);
        uf.tainted[r] = true;
    }

    let mut handled_ptrs: HashSet<usize> = HashSet::new();
    for f in &program.fns {
        if f.prim.is_some() || f.ctor.is_some() || f.meta.prim_body {
            continue;
        }
        scan_webs_expr(&f.id.0, &f.body, false, true, &analyzer, main_id, &mut uf, &mut handled_ptrs);
    }

    // Eligibility check per interned target.
    for idx in 0..uf.keys.len() {
        let (fid, env_len) = &uf.keys[idx];
        let ok = main_id.is_none_or(|m| m != fid)
            && !analyzer.top_units.contains(fid)
            && analyzer.fns.get(fid).is_some_and(|info| {
                info.definable
                    && *env_len <= info.arity
                    && info.params.iter().all(|&c| is_single_word_concrete(c))
                    && info.result.is_none_or(is_single_word_concrete)
            });
        if !ok {
            let r = uf.find(idx);
            uf.tainted[r] = true;
        }
    }

    // Group non-tainted webs with both creation and consumption sites.
    let mut by_root: HashMap<usize, Vec<TargetKey>> = HashMap::new();
    for idx in 0..uf.keys.len() {
        let r = uf.find(idx);
        if uf.tainted[r] || !uf.has_create[r] || !uf.has_consume[r] {
            continue;
        }
        by_root.entry(r).or_default().push(uf.keys[idx].clone());
    }
    if by_root.is_empty() {
        return 0;
    }

    let mut existing_datas: HashSet<String> = HashSet::new();
    let mut existing_ctors: HashSet<String> = HashSet::new();
    for f in &program.fns {
        if f.ctor.is_some() {
            existing_ctors.insert(f.id.0.clone());
            if let Some(d) = &f.repr.data {
                existing_datas.insert(d.clone());
            }
        }
    }

    let mut roots: Vec<usize> = by_root.keys().copied().collect();
    roots.sort_by(|a, b| by_root[a].cmp(&by_root[b]));

    let mut webs: Vec<WebLowering> = Vec::new();
    let mut key_to_web: HashMap<TargetKey, usize> = HashMap::new();
    let mut new_ctor_fns: Vec<FnDef> = Vec::new();
    let mut next_web_idx = 0usize;

    for r in roots {
        let mut members = by_root.remove(&r).unwrap();
        members.sort();
        if members.is_empty() || members.len() > MAX_DEVIRT {
            continue;
        }
        // Tier 1: zero-capture singleton is already an immortal static closure.
        if members.len() == 1 && members[0].1 == 0 {
            continue;
        }
        // Tier 2: single-capture Class::Obj passthrough.
        if members.len() == 1 && members[0].1 == 1 {
            let info = &analyzer.fns[&members[0].0];
            if info.params[0] == Class::Obj {
                let wi = webs.len();
                key_to_web.insert(members[0].clone(), wi);
                webs.push(WebLowering::ObjPassthrough {
                    target: members[0].clone(),
                });
                continue;
            }
        }
        // Tier 3 (captureless multi-lambda enum) & Tier 4 (compact `#Defunc$W` ADT),
        // with Phase 5.1 dead & constant scalar capture pruning on `Class::Raw` slots.
        let adt_name = loop {
            let cand = format!("#Defunc${next_web_idx}");
            next_web_idx += 1;
            if !existing_datas.contains(&cand) {
                existing_datas.insert(cand.clone());
                break cand;
            }
        };
        let wi = webs.len();
        let mut variants: HashMap<TargetKey, WebAdtVariant> = HashMap::new();
        let mut ordered: Vec<(TargetKey, WebAdtVariant)> = Vec::with_capacity(members.len());
        for (tag, k) in members.into_iter().enumerate() {
            let info = &analyzer.fns[&k.0];
            let fn_body = program
                .fns
                .iter()
                .find(|f| f.id.0 == k.0)
                .map(|f| &f.body);
            let slot_stats = uf.env_stats.get(&k);
            let mut kept_indices = Vec::new();
            let mut slot_replacements = Vec::with_capacity(k.1);
            for j in 0..k.1 {
                let mut pruned: Option<Core> = None;
                if info.params[j] == Class::Raw {
                    if let Some(st) = slot_stats.and_then(|v| v.get(j)) {
                        match st {
                            EnvSlotStat::Const(lit) => {
                                pruned = Some(lit.clone());
                            }
                            EnvSlotStat::NonConst { discardable: true } => {
                                if fn_body.is_some_and(|b| !local_id_used(LocalId(j), b)) {
                                    pruned = Some(Core::Int(0));
                                }
                            }
                            EnvSlotStat::NonConst { discardable: false } => {}
                        }
                    }
                }
                if pruned.is_none() {
                    kept_indices.push(j);
                }
                slot_replacements.push(pruned);
            }
            let field_classes: Vec<Class> = kept_indices.iter().map(|&j| info.params[j]).collect();
            let ctor_name = format!("{adt_name}${tag}");
            existing_ctors.insert(ctor_name.clone());
            new_ctor_fns.push(FnDef {
                id: GlobalId(ctor_name.clone()),
                params: (0..kept_indices.len()).map(|i| format!("f{i}")).collect(),
                body: Core::Unit,
                prim: None,
                ctor: Some((tag, kept_indices.len())),
                hints: FnHints::default(),
                meta: FnMeta::default(),
                repr: UnitRepr {
                    tparams: 0,
                    params: field_classes.clone(),
                    fields: field_classes.clone(),
                    result: Some(Class::Obj),
                    data: Some(adt_name.clone()),
                    ..UnitRepr::default()
                },
            });
            let variant = WebAdtVariant {
                ctor_name,
                tag,
                field_classes,
                kept_indices,
                slot_replacements,
            };
            key_to_web.insert(k.clone(), wi);
            variants.insert(k.clone(), variant.clone());
            ordered.push((k, variant));
        }
        webs.push(WebLowering::Adt {
            adt_name,
            variants,
            ordered,
        });
    }

    if webs.is_empty() {
        return 0;
    }

    let empty_known_web_envs = HashMap::new();
    let mut rewritten = 0usize;
    for f in &mut program.fns {
        if f.prim.is_some() || f.ctor.is_some() || f.meta.prim_body {
            continue;
        }
        rewrite_webs_expr(
            &mut f.body,
            &f.id.0,
            &analyzer,
            &key_to_web,
            &webs,
            &empty_known_web_envs,
            next_local,
            &mut rewritten,
        );
    }
    if rewritten > 0 {
        program.fns.extend(new_ctor_fns);
    }
    rewritten
}
