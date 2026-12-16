//! Opt-in edges emitted by the actual production transforms. This table owns
//! identities only: neither Core bodies, source types, nor representation proofs.
use crate::core::{Core, FnDef, GlobalId, LocalId, Program};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SourceLocal { unit: usize, local: LocalId }

#[derive(Clone, Debug)]
pub(crate) struct UnitProjection {
    original: Option<usize>,
    arity: usize,
    // An explicit None is a conflicting/unavailable edge, not a missing demand.
    locals: Rc<HashMap<LocalId, Option<SourceLocal>>>,
    dead_scalar_parameters: Option<Rc<HashSet<usize>>>,
}

impl UnitProjection {
    fn renamed_dead_scalars(&self, renames: &HashMap<LocalId, LocalId>, arity: usize)
        -> Option<Rc<HashSet<usize>>> {
        let source = self.dead_scalar_parameters.as_ref()?;
        let slots: HashSet<_> = source.iter().filter_map(|slot|
            renames.get(&LocalId(*slot)).map(|local| local.0).filter(|slot| *slot < arity)).collect();
        (!slots.is_empty()).then(|| Rc::new(slots))
    }
}

/// One registry, owned by CollectorOrigins and threaded only through observed
/// production. Class vectors remain exclusively in the collector's decisions.
#[derive(Debug)]
pub struct ProductionSourceProjection {
    inputs: Vec<GlobalId>,
    units: HashMap<GlobalId, UnitProjection>,
}

impl ProductionSourceProjection {
    pub(crate) fn from_input(program: &Program) -> Self {
        let mut projection = Self { inputs: Vec::with_capacity(program.fns.len()), units: HashMap::new() };
        for f in &program.fns {
            let unit = projection.inputs.len();
            projection.inputs.push(f.id.clone());
            let mut locals = HashMap::new();
            for i in 0..f.params.len() { locals.insert(LocalId(i), Some(SourceLocal { unit, local: LocalId(i) })); }
            crate::core::walk_locals(&f.body, &mut |local| { locals.insert(local, Some(SourceLocal { unit, local })); });
            projection.units.insert(f.id.clone(), UnitProjection { original: Some(unit), arity: f.params.len(), locals: Rc::new(locals), dead_scalar_parameters: None });
        }
        projection
    }

    pub fn original_unit(&self, residual: &GlobalId) -> Option<&GlobalId> {
        self.units.get(residual)?.original.map(|unit| &self.inputs[unit])
    }

    pub fn source_local(&self, residual: &GlobalId, actual_local: LocalId) -> Result<(&GlobalId, LocalId), String> {
        let source = self.edge(residual, actual_local).ok_or_else(||
            format!("no checked-source edge for local {} in {}", actual_local.0, residual))?;
        Ok((&self.inputs[source.unit], source.local))
    }

    pub fn source_parameter(&self, residual: &GlobalId, slot: usize) -> Result<(&GlobalId, LocalId), String> {
        if !self.units.get(residual).is_some_and(|unit| slot < unit.arity) {
            return Err(format!("no production formal slot {slot} in {residual}"));
        }
        self.source_local(residual, LocalId(slot))
    }

    /// Only the real scalar-shape producer can mint this role; it creates no Γ edge.
    pub(crate) fn mark_dead_scalar_parameter(&mut self, definition: &FnDef, slot: usize,
        replacement: LocalId) {
        if definition.repr.params.get(slot) != Some(&crate::repr::Class::Raw)
            || !matches!(&definition.body, Core::Let(local, crate::repr::Class::Raw, value, _)
                if *local == replacement && matches!(value.as_ref(), Core::Int(_) | Core::Bool(_))) {
            return;
        }
        let mut mentioned = false;
        crate::core::walk_locals(&definition.body, &mut |local| mentioned |= local == LocalId(slot));
        if mentioned { return; }
        let Some(unit) = self.units.get_mut(&definition.id).filter(|unit| slot < unit.arity) else { return };
        Rc::make_mut(unit.dead_scalar_parameters.get_or_insert_with(|| Rc::new(HashSet::new()))).insert(slot);
    }
    pub fn is_dead_scalar_parameter(&self, unit: &GlobalId, slot: usize) -> bool {
        self.units.get(unit).is_some_and(|unit| slot < unit.arity
            && unit.dead_scalar_parameters.as_ref().is_some_and(|slots| slots.contains(&slot)))
    }

    fn edge(&self, unit: &GlobalId, local: LocalId) -> Option<SourceLocal> {
        self.units.get(unit)?.locals.get(&local).copied().flatten()
    }

    pub(crate) fn checkpoint(&self, unit: &GlobalId) -> Option<UnitProjection> { self.units.get(unit).cloned() }
    pub(crate) fn restore(&mut self, unit: &GlobalId, saved: Option<UnitProjection>) {
        match saved { Some(saved) => { self.units.insert(unit.clone(), saved); }, None => { self.units.remove(unit); } }
    }
    #[crate::grows_stack]
    pub(crate) fn remove(&mut self, unit: &GlobalId) { self.units.remove(unit); }

    /// Called only at a real unchanged-parameter/body clone, never by name lookup.
    pub(crate) fn copy_unit(&mut self, source: &GlobalId, copy: &FnDef) {
        if let Some(mut unit) = self.units.get(source).cloned() {
            // A producer changing its ABI must supply its real projection instead.
            if unit.arity != copy.params.len() { self.unavailable(copy); return; }
            unit.arity = copy.params.len();
            self.units.insert(copy.id.clone(), unit);
            self.retain(copy);
        } else { self.unavailable(copy); }
    }

    /// A changed ABI supplies every retained formal and every copied binder.
    pub(crate) fn project_unit(&mut self, source: &GlobalId, target: &GlobalId, arity: usize, renames: &HashMap<LocalId, LocalId>) {
        let original = self.units.get(source).and_then(|unit| unit.original);
        let dead_scalar_parameters = self.units.get(source).and_then(|unit| unit.renamed_dead_scalars(renames, arity));
        let locals = Rc::new(renames.iter().map(|(old, new)| (*new, self.edge(source, *old))).collect());
        self.units.insert(target.clone(), UnitProjection { original, arity, locals, dead_scalar_parameters });
    }

    pub(crate) fn unavailable(&mut self, f: &FnDef) {
        self.units.insert(f.id.clone(), UnitProjection { original: None, arity: f.params.len(), locals: Rc::new(HashMap::new()), dead_scalar_parameters: None });
    }

    pub(crate) fn generated(&mut self, id: &GlobalId, arity: usize) {
        self.units.insert(id.clone(), UnitProjection { original: None, arity, locals: Rc::new(HashMap::new()), dead_scalar_parameters: None });
    }

    /// The map is the producer's actual old->new alpha-renaming decision.
    pub(crate) fn rename_unit(&mut self, unit: &GlobalId, renames: &HashMap<LocalId, LocalId>, arity: usize) {
        if let Some(projection) = self.units.get_mut(unit) {
            let locals = renames.iter().filter_map(|(old_id, new_id)| projection.locals.get(old_id).map(|edge| (*new_id, *edge))).collect();
            projection.dead_scalar_parameters = projection.renamed_dead_scalars(renames, arity);
            projection.locals = Rc::new(locals);
            projection.arity = arity;
        }
    }

    pub(crate) fn copy_locals(&mut self, source: &GlobalId, target: &GlobalId, renames: &HashMap<LocalId, LocalId>) {
        // Collect before writing: an actual same-unit alpha copy may overlap ids.
        let edges: Vec<_> = renames.iter().map(|(old, new)| (*new, self.edge(source, *old))).collect();
        if let Some(target) = self.units.get_mut(target) {
            if edges.iter().any(|(local, edge)| target.locals.get(local) != Some(edge)) {
                let locals = Rc::make_mut(&mut target.locals);
                for (local, edge) in edges { locals.insert(local, edge); }
            }
        }
    }

    pub(crate) fn copy_local(&mut self, source: &GlobalId, old: LocalId, target: &GlobalId, new: LocalId) {
        let edge = self.edge(source, old);
        if let Some(target) = self.units.get_mut(target) {
            if target.locals.get(&new) != Some(&edge) {
                Rc::make_mut(&mut target.locals).insert(new, edge);
            }
        }
    }

    /// All actual invocation sites must agree. Once unavailable/conflicting,
    /// the slot cannot acquire a trusted edge from a later invocation.
    pub(crate) fn meet_capture(&mut self, target: &GlobalId, slot: LocalId, caller: &GlobalId, expression: &Core) {
        let edge = match expression { Core::Var(local) => self.edge(caller, *local), _ => None };
        if let Some(target) = self.units.get_mut(target) {
            let merged = target.locals.get(&slot).copied().map_or(edge, |previous| if previous == edge { previous } else { None });
            if target.locals.get(&slot) != Some(&merged) {
                Rc::make_mut(&mut target.locals).insert(slot, merged);
            }
        }
    }

    /// Remove obsolete body locals. New producer-created locals stay unavailable
    /// unless their creating decision supplied an explicit edge.
    #[crate::grows_stack]
    pub(crate) fn retain(&mut self, f: &FnDef) {
        if let Some(unit) = self.units.get_mut(&f.id) {
            if unit.arity != f.params.len() {
                if !unit.locals.is_empty() { unit.locals = Rc::new(HashMap::new()); }
                unit.original = None;
            }
            unit.arity = f.params.len();
            if unit.locals.is_empty() { return; }
            let mut live: HashSet<_> = (0..unit.arity).map(LocalId).collect();
            crate::core::walk_locals(&f.body, &mut |local| { live.insert(local); });
            if unit.locals.keys().any(|local| !live.contains(local)) {
                Rc::make_mut(&mut unit.locals).retain(|local, _| live.contains(local));
            }
        }
    }

    /// Called by an affected producer only after it has established that the
    /// entry's formal identities/arity were preserved. Other body-local ids
    /// carry no provenance through an untraced rewrite, even if they survive.
    pub(crate) fn invalidate_body_locals(&mut self, unit: &GlobalId, preserved_arity: usize) {
        if let Some(projection) = self.units.get_mut(unit) {
            if projection.arity == preserved_arity {
                if projection.locals.keys().any(|local| local.0 >= preserved_arity) {
                    Rc::make_mut(&mut projection.locals).retain(|local, _| local.0 < preserved_arity);
                }
            } else {
                if !projection.locals.is_empty() { projection.locals = Rc::new(HashMap::new()); }
                projection.original = None;
                projection.arity = preserved_arity;
            }
        }
    }

    pub(crate) fn retain_program(&mut self, program: &Program) {
        let live: HashSet<_> = program.fns.iter().map(|f| &f.id).collect();
        self.units.retain(|id, _| live.contains(id));
        for f in &program.fns {
            if !self.units.contains_key(&f.id) { self.unavailable(f); }
            self.retain(f);
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{CAlt, CBranch, CPat, Class, FnHints, FnMeta, TargetProfile, UnitRepr};

    #[test]
    fn identity_checkpoints_and_unchanged_copies_share_edges_until_mutation() {
        let original = definition("Input.shared-edges", &[Class::Raw],
            Core::Let(LocalId(19), Class::Raw, Box::new(Core::Var(LocalId(0))), Box::new(Core::Var(LocalId(19)))));
        let mut projection = ProductionSourceProjection::from_input(&Program::from_functions(vec![original.clone()]));
        let saved = projection.checkpoint(&original.id).unwrap();
        let second = projection.checkpoint(&original.id).unwrap();
        assert!(Rc::ptr_eq(&saved.locals, &second.locals));
        let mut copy = original.clone();
        copy.id = GlobalId("actual-unchanged-copy".into());
        projection.copy_unit(&original.id, &copy);
        assert!(Rc::ptr_eq(&saved.locals, &projection.units[&copy.id].locals));
        projection.retain(&copy);
        projection.copy_local(&original.id, LocalId(0), &copy.id, LocalId(0));
        projection.meet_capture(&copy.id, LocalId(0), &original.id, &Core::Var(LocalId(0)));
        assert!(Rc::ptr_eq(&saved.locals, &projection.units[&copy.id].locals), "no-op decisions do not detach a shared map");
        projection.copy_local(&original.id, LocalId(0), &copy.id, LocalId(20));
        assert!(!Rc::ptr_eq(&saved.locals, &projection.units[&copy.id].locals));
        assert!(projection.source_local(&original.id, LocalId(20)).is_err());
        assert_eq!(projection.source_local(&copy.id, LocalId(20)).unwrap(), (&original.id, LocalId(0)));
        projection.restore(&copy.id, Some(saved));
        assert!(projection.source_local(&copy.id, LocalId(20)).is_err(), "rollback restores the exact old shared edge map");
    }

    fn definition(id: &str, classes: &[Class], body: Core) -> FnDef {
        FnDef {
            id: GlobalId(id.into()), params: classes.iter().map(|_| "input".into()).collect(),
            body, prim: None, ctor: None, hints: FnHints::default(), meta: FnMeta::default(),
            repr: UnitRepr { params: classes.to_vec(), ..Default::default() },
        }
    }

    fn call(id: &str, args: Vec<Core>) -> Core {
        Core::App(Box::new(Core::Global(GlobalId(id.into()), Vec::new())), args)
    }

    fn static_closure_program(two_sites: bool) -> Program {
        let callback = definition("Input.callback", &[Class::Raw, Class::Raw], Core::Var(LocalId(0)));
        let apply = definition("Input.apply", &[Class::Obj, Class::Raw],
            Core::App(Box::new(Core::Var(LocalId(0))), vec![Core::Var(LocalId(1))]));
        let caller = |id| definition(id, &[Class::Raw, Class::Raw], call("Input.apply", vec![
            Core::Lam { fn_id: callback.id.clone(), env: vec![Core::Var(LocalId(0))].into(), classes: Default::default() },
            Core::Var(LocalId(1)),
        ]));
        let mut fns = vec![apply, caller("Input.first")];
        if two_sites { fns.push(caller("Input.second")); }
        fns.push(callback);
        Program::from_functions(fns)
    }

    fn static_options() -> crate::simplify::SimplifyOptions {
        crate::simplify::SimplifyOptions {
            inline: false, specialise_arguments: true, max_iterations: 1,
            ..Default::default()
        }
    }

    #[test]
    fn actual_static_closure_copy_drops_dummy_and_projects_invocation_capture() {
        let mut program = static_closure_program(false);
        let mut projection = ProductionSourceProjection::from_input(&program);
        crate::simplify::simplify_with_foreign_and_projection(&mut program, &[], &static_options(),
            &mut Default::default(), Some(&mut projection));
        let copy = program.fns.iter().find(|f| f.params.len() == 3).expect("actual closure specialization");
        assert_eq!(projection.original_unit(&copy.id), Some(&GlobalId("Input.apply".into())));
        assert!(projection.source_parameter(&copy.id, 0).is_err(), "dummy Unit cannot inherit function type");
        assert_eq!(projection.source_parameter(&copy.id, 1).unwrap(), (&GlobalId("Input.apply".into()), LocalId(1)));
        assert_eq!(projection.source_parameter(&copy.id, 2).unwrap(), (&GlobalId("Input.first".into()), LocalId(0)));
        assert!(projection.source_parameter(&copy.id, 3).is_err());
    }

    #[test]
    fn actual_reused_static_copy_meets_all_invocation_origins() {
        let mut program = static_closure_program(true);
        let mut projection = ProductionSourceProjection::from_input(&program);
        crate::simplify::simplify_with_foreign_and_projection(&mut program, &[], &static_options(),
            &mut Default::default(), Some(&mut projection));
        let copies: Vec<_> = program.fns.iter().filter(|f| f.params.len() == 3).collect();
        assert_eq!(copies.len(), 1, "both actual sites must use the same memoized shape");
        assert!(projection.source_parameter(&copies[0].id, 2).is_err(), "neither caller may win by visitation order");
        assert!(projection.source_parameter(&copies[0].id, 0).is_err());
    }

    #[test]
    fn actual_static_bool_copy_removes_only_the_changed_formal() {
        let pick = definition("Input.pick", &[Class::Raw, Class::Raw], Core::If(
            Box::new(Core::Var(LocalId(0))), CBranch::new(Core::Var(LocalId(1))), CBranch::new(Core::Int(0))));
        let caller = definition("Input.caller", &[Class::Raw], call("Input.pick", vec![Core::Bool(true), Core::Var(LocalId(0))]));
        let mut program = Program::from_functions(vec![pick, caller]);
        let mut projection = ProductionSourceProjection::from_input(&program);
        crate::simplify::simplify_with_foreign_and_projection(&mut program, &[], &static_options(),
            &mut Default::default(), Some(&mut projection));
        let copy = program.fns.iter().find(|f| f.id != GlobalId("Input.pick".into()) &&
            projection.original_unit(&f.id) == Some(&GlobalId("Input.pick".into()))).expect("actual Bool specialization");
        assert!(projection.source_parameter(&copy.id, 0).is_err());
        assert!(projection.is_dead_scalar_parameter(&copy.id, 0));
        assert!(!projection.is_dead_scalar_parameter(&copy.id, 1));
        assert_eq!(projection.source_parameter(&copy.id, 1).unwrap(), (&GlobalId("Input.pick".into()), LocalId(1)));
        let mut duplicate = copy.clone();
        duplicate.id = GlobalId("actual-unchanged-scalar-copy".into());
        projection.copy_unit(&copy.id, &duplicate);
        assert!(projection.is_dead_scalar_parameter(&duplicate.id, 0));
        projection.rename_unit(&duplicate.id, &HashMap::from([(LocalId(0), LocalId(1)), (LocalId(1), LocalId(0))]), 2);
        assert!(!projection.is_dead_scalar_parameter(&duplicate.id, 0));
        assert!(projection.is_dead_scalar_parameter(&duplicate.id, 1));
        projection.project_unit(&duplicate.id, &GlobalId("projected-dead-slot".into()), 1,
            &HashMap::from([(LocalId(1), LocalId(0))]));
        assert!(projection.is_dead_scalar_parameter(&GlobalId("projected-dead-slot".into()), 0));
        projection.unavailable(&duplicate);
        assert!(!projection.is_dead_scalar_parameter(&duplicate.id, 1));
        let invalid = definition("live-formal-is-not-a-placeholder", &[Class::Raw],
            Core::Let(LocalId(9), Class::Raw, Box::new(Core::Int(0)), Box::new(Core::Var(LocalId(0)))));
        let mut invalid_projection = ProductionSourceProjection::from_input(&Program::from_functions(vec![invalid.clone()]));
        invalid_projection.mark_dead_scalar_parameter(&invalid, 0, LocalId(9));
        assert!(!invalid_projection.is_dead_scalar_parameter(&invalid.id, 0));
        assert!(!projection.is_dead_scalar_parameter(&GlobalId("unrelated-same-slot".into()), 0));
    }

    #[test]
    fn actual_checked_bool_u8_entries_survive_core_and_collector() {
        let input = crate::driver::check_sources(
            crate::cinch_corpus::source("src_production_provenance", "actual_checked_bool_u8_entries_survive_core_and_collector"), "projection.cinch").unwrap();
        let mut profile = TargetProfile::native();
        profile.fuel = 0;
        let options = crate::simplify::SimplifyOptions { max_iterations: 0, ..Default::default() };
        let (program, _, origins) = crate::specialize::optimize_with_foreign_and_origins(&input, &profile, &[], &options).unwrap();
        let id = GlobalId("Main.choose".into());
        assert!(program.fns.iter().any(|f| f.id == id));
        assert_eq!(origins.projection().source_parameter(&id, 0).unwrap(), (&id, LocalId(0)));
        assert_eq!(origins.projection().source_parameter(&id, 1).unwrap(), (&id, LocalId(1)));
        assert!(origins.projection().source_parameter(&id, 2).is_err());
    }

    #[test]
    fn actual_open_and_closed_rc_keep_real_entry_projection() {
        let f = definition("Input.read", &[Class::Obj], Core::Case {
            scrut: Box::new(Core::Var(LocalId(0))),
            alts: vec![CAlt { pat: CPat::Wild, weight: None, body: Box::new(Core::Bool(true)) }],
        });
        let input = Program::from_functions(vec![f]);
        let mut profile = TargetProfile::native();
        profile.reclaim = true;
        let mut projection = ProductionSourceProjection::from_input(&input);
        let imported = std::collections::BTreeMap::new();
        let open = crate::rc::insert_open_with_projection(input.clone(), &profile,
            &crate::rc::Boundary { modules: &[], imported: &imported, closed: false }, &mut projection).unwrap();
        let id = GlobalId("Input.read".into());
        assert!(open.borrowed[id.0.as_str()][0]);
        assert_eq!(open.lent_entries.get(id.0.as_str()), Some(&crate::core::LentEntry::Local));
        assert_eq!(projection.source_parameter(&id, 0).unwrap(), (&id, LocalId(0)));
        let mut projection = ProductionSourceProjection::from_input(&input);
        let closed = crate::rc::insert_closed_with_projection(input, &profile, &mut projection).unwrap();
        assert!(closed.borrowed[id.0.as_str()][0]);
        assert!(closed.lent_entries.is_empty());
        assert_eq!(projection.source_parameter(&id, 0).unwrap(), (&id, LocalId(0)));
    }


    #[test]
    fn actual_worker_wrapper_projects_fields_and_shifted_formals() {
        let mut constructor = definition("Input.Pair", &[Class::Raw, Class::Raw], Core::Unit);
        constructor.ctor = Some((0, 2));
        let unpack = definition("Input.unpack", &[Class::Raw, Class::Obj, Class::Raw], Core::Case {
            scrut: Box::new(Core::Var(LocalId(1))),
            alts: vec![CAlt { weight: None,
                pat: CPat::Con { tag: 0, fields: vec![LocalId(10), LocalId(11)].into(), classes: vec![Class::Raw; 2].into() },
                body: Box::new(Core::Let(LocalId(42), Class::Raw, Box::new(Core::Var(LocalId(10))), Box::new(Core::Var(LocalId(42))))),
            }],
        });
        let caller = definition("Input.construct", &[Class::Raw; 4], call("Input.unpack", vec![
            Core::Var(LocalId(0)),
            Core::App(Box::new(Core::Ctor(constructor.id.clone(), Vec::new())), vec![Core::Var(LocalId(1)), Core::Var(LocalId(2))]),
            Core::Var(LocalId(3)),
        ]));
        let mut program = Program::from_functions(vec![constructor, unpack, caller]);
        let mut projection = ProductionSourceProjection::from_input(&program);
        let options = crate::simplify::SimplifyOptions { inline: true, specialise_arguments: false, max_iterations: 1, ..Default::default() };
        crate::simplify::simplify_with_foreign_and_projection(&mut program, &[], &options,
            &mut Default::default(), Some(&mut projection));
        let original = GlobalId("Input.unpack".into());
        let worker = program.fns.iter().find(|f| f.id != original && f.params.len() == 4 &&
            projection.original_unit(&f.id) == Some(&original)).expect("actual product worker");
        for (slot, input_local) in [0, 10, 11, 2].into_iter().enumerate() {
            assert_eq!(projection.source_parameter(&worker.id, slot).unwrap(), (&original, LocalId(input_local)));
        }
        assert_eq!(projection.source_parameter(&original, 1).unwrap(), (&original, LocalId(1)));
        assert_eq!(projection.source_local(&original, LocalId(3)).unwrap(), (&original, LocalId(10)));
    }

    #[test]
    fn changed_arity_unknown_generated_units_and_body_rewrites_fail_closed() {
        let f = definition("Input.unit", &[Class::Raw], Core::Let(LocalId(19), Class::Raw,
            Box::new(Core::Var(LocalId(0))), Box::new(Core::Var(LocalId(19)))));
        let mut projection = ProductionSourceProjection::from_input(&Program::from_functions(vec![f.clone()]));
        let mut malformed = f.clone();
        malformed.id = GlobalId("unrelated-but-same-arity".into());
        assert!(projection.original_unit(&malformed.id).is_none());
        assert!(projection.source_parameter(&malformed.id, 0).is_err());
        malformed.params.push("new".into());
        projection.copy_unit(&f.id, &malformed);
        assert!(projection.source_parameter(&malformed.id, 0).is_err());
        projection.invalidate_body_locals(&f.id, f.params.len());
        assert!(projection.source_local(&f.id, LocalId(19)).is_err());
        assert_eq!(projection.source_parameter(&f.id, 0).unwrap(), (&f.id, LocalId(0)));
        projection.invalidate_body_locals(&f.id, 2);
        assert!(projection.original_unit(&f.id).is_none());
        assert!(projection.source_parameter(&f.id, 0).is_err());
    }
}
