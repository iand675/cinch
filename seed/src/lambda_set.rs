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

use crate::core::{CPat, Class, Core, GlobalId, JoinId, LocalId, PrimOp, Program};

/// Maximum finite lambda set tracked before widening to `Unknown` (Top).
const MAX_LAM_SET: usize = 8;
/// Maximum finite constructor-site set tracked before widening to `Unknown`.
const MAX_CTOR_SET: usize = 32;
/// Maximum closed lambda-set cardinality to devirtualize into a dispatch cascade.
const MAX_DEVIRT: usize = 4;
/// Maximum known targets for guarded devirtualization when an open/external
/// source also flows to the call site (`exhaustive: false`).
const MAX_GUARDED_DEVIRT: usize = 2;
/// Maximum fixed-point iterations over the program.
const MAX_FIXPOINT_ITERS: usize = 24;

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

#[derive(Clone, Debug, PartialEq, Eq)]
struct AbsVal {
    lams: LamSet,
    ctors: CtorSet,
}

impl AbsVal {
    fn bottom() -> Self {
        AbsVal { lams: LamSet::bottom(), ctors: CtorSet::bottom() }
    }

    fn top() -> Self {
        AbsVal { lams: LamSet::open_empty(), ctors: CtorSet::Unknown }
    }

    fn lam(t: ClosureTarget) -> Self {
        AbsVal { lams: LamSet::singleton(t), ctors: CtorSet::bottom() }
    }

    fn ctor(id: CtorSiteId) -> Self {
        AbsVal { lams: LamSet::bottom(), ctors: CtorSet::singleton(id) }
    }

    fn join_from(&mut self, other: &AbsVal) -> bool {
        let a = self.lams.join_from(&other.lams);
        let b = self.ctors.join_from(&other.ctors);
        a || b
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

struct Analyzer {
    /// Function metadata for every locally defined unit in `program.fns`.
    fns: HashMap<String, FnInfo>,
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
        Analyzer {
            fns,
            ctors,
            site_by_ptr: HashMap::new(),
            sites: Vec::new(),
            locals: HashMap::new(),
            join_params: HashMap::new(),
            returns: HashMap::new(),
            changed: false,
            escaped_lams: HashSet::new(),
            escaped_sites: HashSet::new(),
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
        for name in top_units {
            if let Some(info) = self.fns.get(&name) {
                let arity = info.arity;
                for i in 0..arity {
                    self.join_local(&name, LocalId(i), &AbsVal::top());
                }
            }
        }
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
            Core::ClosureEnv { closure, .. }
            | Core::DictProj(closure, ..)
            | Core::Demand(closure, _)
            | Core::BoxGet(closure, _)
            | Core::BoxClear(closure, _) => {
                let _ = self.eval(unit, closure);
                AbsVal::top()
            }
            Core::InstDict(_, subs, _) => {
                for s in subs {
                    let sv = self.eval(unit, s);
                    self.mark_escape(&sv);
                }
                AbsVal::top()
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

/// Build the direct call `fn_id(ClosureEnv(clo, 0, c0), ..., arg_exprs...)`.
fn build_direct_call(
    clo_var: LocalId,
    target: &ClosureTarget,
    info: &FnInfo,
    arg_exprs: &[Core],
) -> Core {
    let mut all_args = Vec::with_capacity(target.env_len + arg_exprs.len());
    for j in 0..target.env_len {
        all_args.push(Core::ClosureEnv {
            closure: Box::new(Core::Var(clo_var)),
            index: j,
            class: info.params[j],
            borrowed: false,
        });
    }
    all_args.extend(arg_exprs.iter().cloned());
    Core::App(
        Box::new(Core::Global(GlobalId(target.fn_id.clone()), target.classes.clone())),
        all_args,
    )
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
}

fn plan_devirt(
    analyzer: &Analyzer,
    main_id: Option<&str>,
    hv: &AbsVal,
    argc: usize,
) -> Option<Plan> {
    let (set, exhaustive, cap) = match &hv.lams {
        LamSet::Finite(set) => (set, true, MAX_DEVIRT),
        LamSet::OpenWith(set) => (set, false, MAX_GUARDED_DEVIRT),
        LamSet::Unknown => return None,
    };
    if set.is_empty() || set.len() > cap {
        return None;
    }
    let mut targets: Vec<ClosureTarget> = Vec::with_capacity(set.len());
    let mut common_arg_classes: Option<Vec<Class>> = None;
    let mut common_ret: Option<Class> = None;
    for t in set {
        if main_id.is_some_and(|m| m == t.fn_id) {
            return None;
        }
        let info = analyzer.fns.get(&t.fn_id)?;
        if !info.definable || info.arity != t.env_len + argc {
            return None;
        }
        if !info.params.iter().all(|&c| is_single_word_concrete(c))
            || !info.result.is_none_or(is_single_word_concrete)
        {
            return None;
        }
        let this_args = info.params[t.env_len..].to_vec();
        match &common_arg_classes {
            None => {
                common_arg_classes = Some(this_args);
                if let Some(rc) = info.result {
                    common_ret = Some(rc);
                }
            }
            Some(prev_args) => {
                if prev_args != &this_args {
                    return None;
                }
                if let Some(rc) = info.result {
                    if let Some(prev_rc) = common_ret {
                        if prev_rc != rc {
                            return None;
                        }
                    } else {
                        common_ret = Some(rc);
                    }
                }
            }
        }
        targets.push(t.clone());
    }
    let check_env_len = !all_distinct_fn_ids(&targets);
    Some(Plan {
        targets,
        arg_classes: common_arg_classes?,
        exhaustive,
        check_env_len,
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
                if let Some(plan) = plan_devirt(analyzer, main_id, &hv, args.len()) {
                    out.insert(e as *const Core as usize, plan);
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

fn rewrite_plans(
    e: &mut Core,
    plans: &HashMap<usize, Plan>,
    fns: &HashMap<String, FnInfo>,
    next_local: &mut usize,
    rewritten: &mut usize,
) {
    let ptr = e as *const Core as usize;
    match e {
        Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
            for h in holes {
                rewrite_plans(h, plans, fns, next_local, rewritten);
            }
            return;
        }
        Core::App(head, args) => {
            rewrite_plans(head, plans, fns, next_local, rewritten);
            for a in args.iter_mut() {
                rewrite_plans(a, plans, fns, next_local, rewritten);
            }
            if let Some(plan) = plans.get(&ptr) {
                let Core::App(head, mut args) = std::mem::replace(e, Core::Unit) else {
                    unreachable!()
                };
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
                    let mut acc = build_direct_call(clo_var, last, info, &args);
                    for t in plan.targets[..plan.targets.len() - 1].iter().rev() {
                        let info = &fns[&t.fn_id];
                        let then_branch = build_direct_call(clo_var, t, info, &args);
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
                        let then_branch = build_direct_call(clo_var, t, info, &args);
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
                rewrite_plans(a, plans, fns, next_local, rewritten);
            }
        }
        Core::Let(_, _, v, b) => {
            rewrite_plans(v, plans, fns, next_local, rewritten);
            rewrite_plans(b, plans, fns, next_local, rewritten);
        }
        Core::Join { body, rest, .. } => {
            rewrite_plans(body, plans, fns, next_local, rewritten);
            rewrite_plans(rest, plans, fns, next_local, rewritten);
        }
        Core::Jump { args, .. } => {
            for a in args {
                rewrite_plans(a, plans, fns, next_local, rewritten);
            }
        }
        Core::If(c, t, f) => {
            rewrite_plans(c, plans, fns, next_local, rewritten);
            rewrite_plans(&mut t.body, plans, fns, next_local, rewritten);
            rewrite_plans(&mut f.body, plans, fns, next_local, rewritten);
        }
        Core::Case { scrut, alts } => {
            rewrite_plans(scrut, plans, fns, next_local, rewritten);
            for a in alts {
                rewrite_plans(&mut a.body, plans, fns, next_local, rewritten);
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
        | Core::Release { body: d, .. } => rewrite_plans(d, plans, fns, next_local, rewritten),
        _ => {}
    }
}

/// Run closed lambda-set flow analysis over `program` and devirtualize
/// saturated indirect calls whose receiver lambda set is provably closed and
/// small (`1 <= |S| <= 4`). Returns the number of call sites devirtualized.
pub fn devirtualize(program: &mut Program, next_local: &mut usize) -> usize {
    let mut analyzer = Analyzer::new(program);
    analyzer.run_fixpoint(program);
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
    if total_planned == 0 {
        return 0;
    }

    let mut rewritten = 0usize;
    for (f, plans) in program.fns.iter_mut().zip(per_fn_plans.iter()) {
        if plans.is_empty() {
            continue;
        }
        rewrite_plans(&mut f.body, plans, &analyzer.fns, next_local, &mut rewritten);
    }
    rewritten
}
