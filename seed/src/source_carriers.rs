//! Actual source ABI and successful call instantiations retained before erasure.
//!
//! This index carries no nominal type claim and is not proof authority by
//! itself. A consumer must borrow the same checked scheme/local type tables
//! and program. In particular, an Obj class or diagnostic name is not Bytes.
//! Ordinary calls borrow their own instantiated callee/argument/result Γ.
//! Operand identities are materialized only after checking, so retaining
//! provenance does not change branch or index fact extraction.

use crate::core::{FnDef, LocalId};
use std::collections::HashMap;
use crate::core::{GlobalId, Program, TargetProfile};
use crate::types::{Scheme, Ty, Unifier};
use std::cell::RefCell;
use std::sync::Arc;

include!("source_proof_seal.rs");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(crate::Snap)]
pub(crate) struct RuntimeParameter {
    original: LocalId,
    slot: usize,
}

impl RuntimeParameter {
    pub(crate) fn original(self) -> LocalId { self.original }
    #[cfg(test)]
    pub(crate) fn slot(self) -> usize { self.slot }
    #[cfg(test)]
    pub(crate) fn lowered(self) -> LocalId { LocalId(self.slot) }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ProjectionError {
    SourceShape,
    SourceOrder,
    RuntimeArity,
    Renumbering,
    SourceOrigin,
}

/// None includes proof/type columns and later closure stages. It does not
/// assert that an arbitrary source arrow is an erased argument of this ABI.
#[derive(Debug)]
#[derive(crate::Snap)]
pub(crate) struct SourceAbiMap {
    runtime_arity: usize,
    parameters: Vec<Option<RuntimeParameter>>,
    locals: HashMap<LocalId, LocalId>,
    type_parameters: Vec<String>,
}

impl SourceAbiMap {
    /// Capture only from check_equations_inner's actual value_positions and
    /// finalize_fn's actual renumber_fn map, after checking the declaration.
    /// Source value locals are allocated in source order by that checker.
    pub(crate) fn from_lowering(
        definition: &FnDef,
        source_values: &[LocalId],
        value_positions: &[Option<usize>],
        runtime_parameters: &[LocalId],
        renumbered: &HashMap<LocalId, LocalId>,
    ) -> Result<Self, ProjectionError> {
        if source_values.len() != value_positions.len() {
            return Err(ProjectionError::SourceShape);
        }
        if source_values.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err(ProjectionError::SourceOrder);
        }
        let arity = runtime_parameters.len();
        if definition.arity() != arity || definition.repr.params.len() != arity {
            return Err(ProjectionError::RuntimeArity);
        }
        // This also rejects duplicate runtime locals without another set.
        for (slot, original) in runtime_parameters.iter().enumerate() {
            if renumbered.get(original) != Some(&LocalId(slot)) {
                return Err(ProjectionError::Renumbering);
            }
        }
        let mut parameters = Vec::with_capacity(source_values.len());
        for (original, position) in source_values.iter().zip(value_positions) {
            let projected = match position {
                None => None,
                Some(slot) => {
                    if runtime_parameters.get(*slot) != Some(original) {
                        return Err(ProjectionError::SourceOrigin);
                    }
                    Some(RuntimeParameter { original: *original, slot: *slot })
                }
            };
            parameters.push(projected);
        }
        Ok(Self { runtime_arity: arity, parameters, locals: HashMap::new(), type_parameters: Vec::new() })
    }

    /// A lifted ABI is fixed by the actual hoist, not by a declaration's
    /// telescope. Captures precede parameters even when local IDs interleave.
    fn from_lifted_lowering(definition: &FnDef, parameters: &[LocalId],
        renumbered: &HashMap<LocalId, LocalId>) -> Result<Self, ProjectionError> {
        let mut map = Self::from_lowering(definition, &[], &[], parameters, renumbered)?;
        map.parameters = parameters.iter().enumerate().map(|(slot, original)|
            Some(RuntimeParameter { original: *original, slot })).collect();
        Ok(map)
    }

    pub(crate) fn runtime_arity(&self) -> usize { self.runtime_arity }
    pub(crate) fn source(&self, index: usize) -> Option<RuntimeParameter> {
        self.parameters.get(index).copied().flatten()
    }
    pub(crate) fn runtime(&self, slot: usize) -> Option<(usize, RuntimeParameter)> {
        self.parameters.iter().enumerate().find_map(|(source, parameter)| {
            parameter.filter(|parameter| parameter.slot == slot).map(|parameter| (source, parameter))
        })
    }
}

#[derive(crate::Snap)]
pub(crate) struct SourceCapture {
    key: (String, String),
    result_arrows: usize,
    projection: RefCell<Projection>,
    proof_only: bool,
    /// A lifted unit borrows its declaration's original obligation records.
    pub(crate) owner: Option<GlobalId>,
    capture_prefix: Option<usize>,
    scoped_locals: RefCell<SourceLocalTypes>,
    closure_original: Option<LocalId>,
    pub(crate) primitive_calls: RefCell<Option<HashMap<LocalId, SourcePrimitiveCall>>>,
    dictionaries: RefCell<HashMap<LocalId, GlobalId>>,
    type_aliases: RefCell<HashMap<LocalId, LocalId>>,
    bindings: RefCell<Option<HashMap<LocalId, crate::check::Obligation>>>,
}

#[derive(crate::Snap)]
enum SourceLocalTypes {
    Original,
    InstantiationPending,
    Instantiated(Arc<HashMap<LocalId, Ty>>),
}

/// Identities emitted by the successful original builtin application checker.
/// Types remain exclusively in that checker's canonical local environment.
#[derive(crate::Snap)]
pub(crate) struct SourcePrimitiveCall {
    primitive: Option<SourceBuiltinCall>,
    pub(crate) parameters: Vec<LocalId>,
    pub(crate) ordinary: Option<SourceOrdinaryCall>,
}

#[derive(crate::Snap)]
struct SourceBuiltinCall {
    declaration: (String, String),
    registered_operation: crate::core::PrimOp,
    operation: crate::core::PrimOp,
    deferred: bool,
}

impl SourcePrimitiveCall {
    pub(crate) fn new(declaration: (String, String), registered_operation: crate::core::PrimOp,
        operation: crate::core::PrimOp, parameters: Vec<LocalId>) -> Self {
        Self { primitive: Some(SourceBuiltinCall { declaration, registered_operation, operation, deferred: false }),
            parameters, ordinary: None }
    }

    pub(crate) fn deferred_builtin(declaration: (String, String), operation: crate::core::PrimOp,
        parameters: Vec<LocalId>) -> Self {
        Self { primitive: Some(SourceBuiltinCall { declaration, registered_operation: operation,
            operation, deferred: true }), parameters, ordinary: None }
    }

    pub(crate) fn deferred_builtin_operation(&self) -> Option<crate::core::PrimOp> {
        self.primitive.as_ref().filter(|call| call.deferred).map(|call| call.operation)
    }

    pub(crate) fn renamed(&self, locals: &HashMap<LocalId, LocalId>) -> Option<Self> {
        // Every parameter is a fresh strict-let binder owned by the original
        // checked call expression, never an implicitly unchanged free local.
        let parameters = self.parameters.iter().map(|local| locals.get(local).copied())
            .collect::<Option<Vec<_>>>()?;
        let ordinary = match &self.ordinary {
            Some(call) => Some(SourceOrdinaryCall {
                callee: *locals.get(&call.callee)?,
                implicit: call.implicit,
                target: match &call.target {
                    OrdinaryCallTarget::Global(unit) => OrdinaryCallTarget::Global(unit.clone()),
                    OrdinaryCallTarget::SelectedMethod { dictionary, slot } =>
                        OrdinaryCallTarget::SelectedMethod { dictionary: *locals.get(dictionary)?, slot: *slot },
                    OrdinaryCallTarget::Indirect => OrdinaryCallTarget::Indirect,
                },
            }),
            None => None,
        };
        let primitive = self.primitive.as_ref().map(|call| SourceBuiltinCall {
            declaration: call.declaration.clone(), registered_operation: call.registered_operation,
            operation: call.operation, deferred: call.deferred });
        Some(Self { primitive, parameters, ordinary })
    }

    pub(crate) fn ordinary(callee: LocalId, target: OrdinaryCallTarget,
        implicit: usize, parameters: Vec<LocalId>) -> Self {
        Self { primitive: None, parameters,
            ordinary: Some(SourceOrdinaryCall { callee, target, implicit }) }
    }

    pub(crate) fn rename_units(&mut self, units: &HashMap<GlobalId, GlobalId>) {
        if let Some(SourceOrdinaryCall { target: OrdinaryCallTarget::Global(unit), .. }) = &mut self.ordinary {
            if let Some(actual) = units.get(unit) { *unit = actual.clone(); }
        }
    }

    pub(crate) fn append_owned_binders(&self, binders: &mut Vec<LocalId>) {
        if let Some(call) = &self.ordinary {
            binders.extend(&self.parameters);
            binders.push(call.callee);
            if let OrdinaryCallTarget::SelectedMethod { dictionary, .. } = call.target {
                binders.push(dictionary);
            }
        } else if self.deferred_builtin_operation().is_some() {
            binders.extend(&self.parameters);
        }
    }

}

/// Selected by the actual successful expression, never by a scheme spelling.
#[derive(crate::Snap)]
pub enum OrdinaryCallTarget {
    Global(GlobalId),
    SelectedMethod { dictionary: LocalId, slot: usize },
    Indirect,
}

#[derive(crate::Snap)]
pub(crate) struct SourceOrdinaryCall {
    pub(crate) callee: LocalId,
    pub(crate) target: OrdinaryCallTarget,
    pub(crate) implicit: usize,
}

/// Borrows the successful call's own instantiated Γ, not its callee's formals.
/// A production consumer must additionally compose its exact callsite origins.
pub struct CheckedOrdinaryCall<'a> {
    source: &'a SourceFunction,
    originals: &'a HashMap<LocalId, Ty>,
    result: LocalId,
    occurrence: &'a SourcePrimitiveCall,
    call: &'a SourceOrdinaryCall,
}

impl<'a> CheckedOrdinaryCall<'a> {
    pub fn target(&self) -> &'a OrdinaryCallTarget { &self.call.target }
    pub fn selected_dictionary(&self) -> Option<&'a GlobalId> {
        let OrdinaryCallTarget::SelectedMethod { dictionary, .. } = &self.call.target else { return None };
        self.source.dictionaries.get(dictionary)
    }
    pub fn selected_method(&self) -> Option<&'a GlobalId> {
        let OrdinaryCallTarget::SelectedMethod { dictionary, slot } = &self.call.target else { return None };
        self.source.selected_methods.get(&(*dictionary, *slot))
    }
    pub fn require_callee(&self, original: &GlobalId) -> Result<(), String> {
        let selected = match &self.call.target {
            OrdinaryCallTarget::Global(unit) => Some(unit),
            OrdinaryCallTarget::SelectedMethod { .. } => self.selected_method(),
            OrdinaryCallTarget::Indirect => None,
        };
        if selected == Some(original) { Ok(()) }
        else { Err("ordinary call does not select this actual original callee".into()) }
    }
    pub fn original_result(&self) -> LocalId { self.result }
    pub fn original_callee(&self) -> LocalId { self.call.callee }
    pub fn original_arguments(&self) -> &'a [LocalId] { &self.occurrence.parameters }
    /// Lexical value identity from actual Var assignments only. A production
    /// caller still needs its same activation and both genuine Γ judgements.
    pub fn canonical_argument_origin(&self, slot: usize) -> Result<LocalId, String> {
        let original = self.occurrence.parameters.get(slot).ok_or("ordinary call runtime slot is absent")?;
        canonical_original_value_origin(self.source, *original)
    }
    pub fn implicit_prefix(&self) -> usize { self.call.implicit }
    pub fn runtime_arity(&self) -> usize { self.occurrence.parameters.len() }
    pub fn callee_type(&self) -> Result<&'a Ty, String> {
        borrow_selected_original_type(self.source, self.originals, self.call.callee)
    }
    pub fn parameter_type(&self, slot: usize) -> Result<&'a Ty, String> {
        let original = self.occurrence.parameters.get(slot).ok_or("ordinary call runtime slot is absent")?;
        borrow_call_argument_type(self.source, self.originals, *original)
    }
    pub fn return_type(&self) -> Result<&'a Ty, String> {
        borrow_selected_original_type(self.source, self.originals, self.result)
    }
}

fn checked_ordinary_call<'a>(functions: &'a HashMap<GlobalId, SourceFunction>,
    locals: &'a HashMap<LocalId, Ty>, unit: &GlobalId, lowered_result: LocalId)
    -> Result<CheckedOrdinaryCall<'a>, String> {
    let source = functions.get(unit).ok_or("ordinary call has no checked input unit")?;
    let Projection::Equation(map) = &source.projection else {
        return Err("ordinary call has no original lowering map".into());
    };
    let original = *map.locals.get(&lowered_result).ok_or("ordinary result has no original checked binder")?;
    let owner = match &source.owner {
        Some(owner) => functions.get(owner).ok_or("ordinary original owner is absent")?,
        None => source,
    };
    let occurrence = owner.primitive_calls.as_ref().and_then(|calls| calls.get(&original))
        .ok_or("result is not an actual successful checked call")?;
    let call = occurrence.ordinary.as_ref().ok_or("result is not an ordinary checked call")?;
    // Every owned binder must occur in this same lowering context. In
    // particular, a shared representation specialization cannot borrow Γ
    // from a different semantic callsite.
    if std::iter::once(&call.callee).chain(occurrence.parameters.iter())
        .any(|id| !map.locals.values().any(|original| original == id)) {
        return Err("ordinary call has an incomplete actual binder projection".into());
    }
    if occurrence.parameters.iter().filter_map(|id| source.type_aliases.get(id))
        .any(|id| !map.locals.values().any(|original| original == id)) {
        return Err("implicit argument has no actual solved-operand type origin".into());
    }
    if let OrdinaryCallTarget::SelectedMethod { dictionary, .. } = &call.target {
        if !map.locals.values().any(|original| original == dictionary) {
            return Err("selected method has no actual dictionary origin".into());
        }
    }
    Ok(CheckedOrdinaryCall { source, originals: locals, result: original, occurrence, call })
}

#[derive(crate::Snap)]
enum Projection {
    Pending { values: Vec<LocalId>, positions: Vec<Option<usize>> },
    LiftedPending { parameters: Vec<LocalId> },
    Equation(SourceAbiMap),
    Primitive(Vec<LocalId>),
}

impl SourceCapture {
    pub(crate) fn equation(key: (String, String), values: Vec<LocalId>,
                           positions: Vec<Option<usize>>, result_arrows: usize) -> Self {
        Self { key, result_arrows, projection: RefCell::new(Projection::Pending { values, positions }),
            proof_only: false, owner: None, capture_prefix: None,
            closure_original: None, primitive_calls: RefCell::new(None),
            dictionaries: RefCell::new(HashMap::new()),
            type_aliases: RefCell::new(HashMap::new()),
            scoped_locals: RefCell::new(SourceLocalTypes::Original), bindings: RefCell::new(None) }
    }

    pub(crate) fn lifted(&self, owner: &GlobalId, parameters: &[LocalId],
        capture_prefix: usize) -> Self {
        let mut capture = self.instantiated(owner, parameters, Some(capture_prefix));
        capture.scoped_locals = RefCell::new(SourceLocalTypes::Original);
        capture
    }

    /// Actual parameter identities of a type-specialized original unit.
    /// Its canonical instantiated type map is moved in after finalization.
    pub(crate) fn instantiated(&self, owner: &GlobalId, parameters: &[LocalId],
        capture_prefix: Option<usize>) -> Self {
        Self { key: self.key.clone(), result_arrows: 0,
            projection: RefCell::new(Projection::LiftedPending { parameters: parameters.to_vec() }),
            proof_only: self.proof_only, owner: Some(owner.clone()), capture_prefix,
            closure_original: None, primitive_calls: RefCell::new(None),
            dictionaries: RefCell::new(HashMap::new()),
            type_aliases: RefCell::new(HashMap::new()),
            scoped_locals: RefCell::new(SourceLocalTypes::InstantiationPending), bindings: RefCell::new(None) }
    }

    pub(crate) fn bind_instantiated_locals(&self, locals: Arc<HashMap<LocalId, Ty>>)
        -> Result<(), String> {
        let mut slot = self.scoped_locals.borrow_mut();
        if !matches!(&*slot, SourceLocalTypes::InstantiationPending) {
            return Err("instantiated source locals have no unique transformation owner".into());
        }
        *slot = SourceLocalTypes::Instantiated(locals);
        Ok(())
    }

    pub(crate) fn is_proof_only(&self) -> bool { self.proof_only }

    pub(crate) fn logical_equation(key: (String, String), values: Vec<LocalId>,
        positions: Vec<Option<usize>>, result_arrows: usize) -> Self {
        let mut capture = Self::equation(key, values, positions, result_arrows);
        capture.proof_only = true;
        capture
    }

    pub(crate) fn with_closure_type(mut self, original: Option<LocalId>) -> Self {
        self.closure_original = original;
        self
    }

    pub(crate) fn bind_primitive_calls(&self, calls: HashMap<LocalId, SourcePrimitiveCall>)
        -> Result<(), String> {
        let mut slot = self.primitive_calls.borrow_mut();
        if slot.is_some() { return Err("original primitive-call identities were retained twice".into()); }
        *slot = Some(calls);
        Ok(())
    }

    pub(crate) fn primitive(key: (String, String), parameters: Vec<LocalId>) -> Self {
        Self { key, result_arrows: parameters.len(), projection: RefCell::new(Projection::Primitive(parameters)),
            proof_only: false, owner: None, capture_prefix: None,
            closure_original: None, primitive_calls: RefCell::new(None),
            dictionaries: RefCell::new(HashMap::new()),
            type_aliases: RefCell::new(HashMap::new()),
            scoped_locals: RefCell::new(SourceLocalTypes::Original), bindings: RefCell::new(None) }
    }

    pub(crate) fn record_dictionary(&self, original: LocalId, actual: &GlobalId) {
        self.dictionaries.borrow_mut().insert(original, actual.clone());
    }

    pub(crate) fn record_type_alias(&self, original: LocalId, actual: LocalId) {
        if original != actual { self.type_aliases.borrow_mut().insert(original, actual); }
    }

    /// Distinguish naming introduced by call materialization from
    /// user-written sequential lets whose operands can depend on each other.
    pub(crate) fn names_call(&self, owner: &Self, result: LocalId, callee: LocalId) -> bool {
        let projection = self.projection.borrow();
        let Projection::Equation(map) = &*projection else { return false };
        let Some(result) = map.locals.get(&result) else { return false };
        owner.primitive_calls.borrow().as_ref()
            .and_then(|calls| calls.get(result)?.ordinary.as_ref())
            .is_some_and(|call| call.implicit == 0 && map.locals.get(&callee) == Some(&call.callee))
    }

    pub(crate) fn lower(&self, definition: &FnDef, parameters: &[LocalId],
                       renumbered: &HashMap<LocalId, LocalId>,
                       locals: HashMap<LocalId, LocalId>, type_parameters: &[String]) -> Result<(), String> {
        let mut projection = self.projection.borrow_mut();
        let mut mapped = match &*projection {
            Projection::Pending { values, positions } =>
                SourceAbiMap::from_lowering(definition, values, positions, parameters, renumbered),
            Projection::LiftedPending { parameters: actual } => {
                if actual != parameters || self.capture_prefix.is_some_and(|count| count > actual.len()) {
                    return Err("lifted source ABI differs from its actual hoist".into());
                }
                SourceAbiMap::from_lifted_lowering(definition, actual, renumbered)
            }
            _ => return Err("source parameter mapping was finalized twice".into()),
        }.map_err(|error| format!("source parameter mapping: {error:?}"))?;
        mapped.locals = locals;
        mapped.type_parameters = type_parameters.to_vec();
        *projection = Projection::Equation(mapped);
        Ok(())
    }

    /// Move the original per-definition records only after every usage check
    /// and lowering has finished, before reset_usage would discard them.
    pub(crate) fn bind_source_locals(&self,
        bindings: HashMap<LocalId, crate::check::Obligation>) -> Result<(), String> {
        let mut slot = self.bindings.borrow_mut();
        if slot.is_some() { return Err("original source binding records were retained twice".into()); }
        *slot = Some(bindings);
        Ok(())
    }

    /// Compose the existing dictionary lowering's actual prefix/local rename
    /// with the original checked projection. Hidden value slots have no source
    /// value parameter and never acquire a guessed nominal type.
    pub(crate) fn prepend_dictionary_values(&self, definition: &FnDef, count: usize,
        renamed: &HashMap<LocalId, LocalId>) -> Result<(), String> {
        let mut projection = self.projection.borrow_mut();
        let Projection::Equation(map) = &mut *projection else {
            return Err("dictionary environment changed a non-equation source ABI".into());
        };
        let old_arity = map.runtime_arity;
        if definition.arity() != old_arity.checked_add(count).ok_or("dictionary ABI arity overflow")?
            || definition.repr.params.len() != definition.arity() {
            return Err("actual dictionary prefix differs from the checked source ABI".into());
        }
        for parameter in map.parameters.iter_mut().flatten() {
            let old = LocalId(parameter.slot);
            let actual = renamed.get(&old).copied().unwrap_or(LocalId(parameter.slot + count));
            if actual.0 != parameter.slot + count || actual.0 >= definition.arity() {
                return Err("actual dictionary source parameter rename is inconsistent".into());
            }
            parameter.slot = actual.0;
        }
        let originals = std::mem::take(&mut map.locals);
        let mut composed = HashMap::with_capacity(originals.len());
        for (lowered, original) in originals {
            let actual = renamed.get(&lowered).copied().or_else(||
                (lowered.0 < old_arity).then_some(LocalId(lowered.0 + count)))
                .ok_or("source local is absent from the actual dictionary closure rename")?;
            if composed.insert(actual, original).is_some() {
                return Err("actual dictionary closure merged checked source locals".into());
            }
        }
        map.locals = composed;
        map.runtime_arity = definition.arity();
        Ok(())
    }
}


struct SourceFunction {
    key: (String, String),
    definition: usize,
    result_arrows: usize,
    projection: Projection,
    proof_only: bool,
    owner: Option<GlobalId>,
    capture_prefix: Option<usize>,
    scoped_locals: SourceLocalTypes,
    closure_original: Option<LocalId>,
    primitive_calls: Option<HashMap<LocalId, SourcePrimitiveCall>>,
    dictionaries: HashMap<LocalId, GlobalId>,
    type_aliases: HashMap<LocalId, LocalId>,
    selected_methods: HashMap<(LocalId, usize), GlobalId>,
    bindings: HashMap<LocalId, crate::check::Obligation>,
}

/// Select the canonical actual type-transform result when one was retained.
/// Missing specialized keys must not silently recover a generic source type.
fn borrow_selected_original_type<'a>(declaration: &'a SourceFunction,
    originals: &'a HashMap<LocalId, Ty>, original: LocalId) -> Result<&'a Ty, String> {
    let locals = match &declaration.scoped_locals {
        SourceLocalTypes::Original => originals,
        SourceLocalTypes::Instantiated(locals) => locals.as_ref(),
        SourceLocalTypes::InstantiationPending =>
            return Err("actual source type instantiation was not retained".into()),
    };
    locals.get(&original).ok_or("selected original checked local type is absent".into())
}

fn borrow_call_argument_type<'a>(source: &'a SourceFunction,
    originals: &'a HashMap<LocalId, Ty>, original: LocalId) -> Result<&'a Ty, String> {
    // A real typed binder must use its selected judgement even if its value
    // is an alias. In particular, a missing specialized key never recovers a
    // generic type by following an assignment.
    if originals.contains_key(&original)
        || matches!(&source.scoped_locals, SourceLocalTypes::Instantiated(locals) if locals.contains_key(&original)) {
        return borrow_selected_original_type(source, originals, original);
    }
    let actual = source.type_aliases.get(&original)
        .ok_or("argument has neither its own checked type nor a solved implicit operand")?;
    borrow_selected_original_type(source, originals, *actual)
}

fn canonical_original_value_origin(source: &SourceFunction, mut original: LocalId)
    -> Result<LocalId, String> {
    for _ in 0..=source.type_aliases.len() {
        let present = match &source.projection {
            Projection::Equation(map) => map.locals.values().any(|id| *id == original),
            Projection::Primitive(parameters) => parameters.contains(&original),
            _ => false,
        };
        if !present { return Err("value alias has no actual original lowering edge".into()); }
        match source.type_aliases.get(&original) {
            Some(actual) => original = *actual,
            None => return Ok(original),
        }
    }
    Err("actual source value assignments contain a cycle".into())
}

fn checked_closure_type<'a>(functions: &'a HashMap<GlobalId, SourceFunction>,
    locals: &'a HashMap<LocalId, Ty>, unit: &GlobalId) -> Result<&'a Ty, String> {
    let source = functions.get(unit).ok_or("closure has no original checked hoist")?;
    let original = source.closure_original.ok_or("hoist has no successful checked closure binder")?;
    borrow_selected_original_type(source, locals, original)
}

/// A checked builtin occurrence, not a reconstruction of its generic scheme.
pub struct CheckedPrimitiveCall<'a> {
    source: &'a SourceFunction,
    originals: &'a HashMap<LocalId, Ty>,
    result: LocalId,
    call: &'a SourcePrimitiveCall,
    declaration: crate::check::CheckedValueDeclaration<'a>,
    operation: crate::core::PrimOp,
}

impl<'a> CheckedPrimitiveCall<'a> {
    pub fn operation(&self) -> crate::core::PrimOp { self.operation }
    pub fn declaration(&self) -> &crate::check::CheckedValueDeclaration<'a> { &self.declaration }
    pub fn runtime_arity(&self) -> usize { self.call.parameters.len() }
    pub fn parameter_type(&self, slot: usize) -> Result<&'a Ty, String> {
        let original = self.call.parameters.get(slot).ok_or("checked builtin runtime slot is absent")?;
        borrow_call_argument_type(self.source, self.originals, *original)
    }
    pub fn return_type(&self) -> Result<&'a Ty, String> {
        borrow_selected_original_type(self.source, self.originals, self.result)
    }
}

fn checked_primitive_call<'a>(functions: &'a HashMap<GlobalId, SourceFunction>,
    locals: &'a HashMap<LocalId, Ty>, declarations: &'a crate::check::SourceDeclarations,
    unit: &GlobalId, lowered_result: LocalId) -> Result<CheckedPrimitiveCall<'a>, String> {
    let source = functions.get(unit).ok_or("builtin call has no checked input unit")?;
    let Projection::Equation(map) = &source.projection else {
        return Err("builtin call has no actual original lowering map".into());
    };
    let original = *map.locals.get(&lowered_result).ok_or("builtin result has no original checked binder")?;
    let owner = match &source.owner {
        Some(owner) => functions.get(owner).ok_or("builtin original owner is absent")?,
        None => source,
    };
    let call = owner.primitive_calls.as_ref().and_then(|calls| calls.get(&original))
        .ok_or("result is not an actual checked builtin occurrence")?;
    let builtin = call.primitive.as_ref()
        .ok_or("ordinary call cannot authenticate a builtin occurrence")?;
    if call.parameters.iter().chain(call.parameters.iter().filter_map(|id| source.type_aliases.get(id)))
        .any(|id| !map.locals.values().any(|original| original == id)) {
        return Err("builtin call has an incomplete actual argument projection".into());
    }
    let declaration = declarations.declarations().find(|declaration|
        declaration.module() == builtin.declaration.0 && declaration.name() == builtin.declaration.1
            && declaration.primitive() == Some(builtin.registered_operation))
        .ok_or("builtin occurrence has no identical original registered declaration")?;
    Ok(CheckedPrimitiveCall { source, originals: locals, result: original, call, declaration,
        operation: builtin.operation })
}

/// Private assembly phase. No assertion context exists until the checker has
/// attached final compiler contracts and sealed these original owned tables.
pub(crate) struct SourceProgramParts {
    program: Program,
    schemes: HashMap<(String, String), Scheme>,
    locals: HashMap<LocalId, Ty>,
    unifier: Unifier,
    captures: HashMap<GlobalId, SourceCapture>,
    target: Option<TargetProfile>,
    declarations: crate::check::SourceDeclarations,
    native_proofs: Option<crate::check::NativeSourceProofs>,
}

impl SourceProgramParts {
    pub(crate) fn new(program: Program, schemes: HashMap<(String, String), Scheme>,
        locals: HashMap<LocalId, Ty>, unifier: Unifier,
        captures: HashMap<GlobalId, SourceCapture>, target: Option<TargetProfile>,
        declarations: crate::check::SourceDeclarations) -> Self {
        Self { program, schemes, locals, unifier, captures, target, declarations, native_proofs: None }
    }
    pub(crate) fn with_native_proofs(mut self, proofs: crate::check::NativeSourceProofs) -> Self {
        self.native_proofs = Some(proofs);
        self
    }
    pub(crate) fn program(&self) -> &Program { &self.program }
    pub(crate) fn program_mut(&mut self) -> &mut Program { &mut self.program }
    #[crate::grows_stack]
    pub(crate) fn into_program(self) -> Result<Program, String> { Ok(self.seal()?.into_program()) }
    pub(crate) fn seal(self) -> Result<CheckedSourceProgram, String> {
        let mut checked = CheckedSourceProgram::from_checker(self.program, self.schemes, self.locals,
            self.unifier, self.captures, self.target, self.declarations)?;
        if let Some(proofs) = self.native_proofs {
            verify_native_source_proofs(&checked, &proofs)?;
            checked.proof_erasures = proofs.erased_roots;
            checked.proof_sites = proofs.requests.into_iter().map(|proof| proof.request).collect();
        }
        Ok(checked)
    }
}

/// Original checked declarations moved out of a consumed source program.
/// This view deliberately exposes no old Core body or residual local/ABI map.
/// A production query must obtain those from its actual lowering projection.
pub struct CheckedSourceHeader {
    schemes: HashMap<(String, String), Scheme>,
    locals: HashMap<LocalId, Ty>,
    unifier: Unifier,
    functions: HashMap<GlobalId, SourceFunction>,
    target: Option<TargetProfile>,
    declarations: crate::check::SourceDeclarations,
    runtime_artifact: Option<crate::runtime_abi::SelectedRuntimeArtifact>,
}

impl CheckedSourceHeader {
    #[crate::grows_stack]
    pub fn declarations(&self) -> impl Iterator<Item = crate::check::CheckedValueDeclaration<'_>> {
        self.declarations.declarations()
    }
    /// Resolve only an original checked-lowering local. The production view
    /// composes actual transform edges before calling this method.
    pub(crate) fn checked_local_type(&self, unit: &GlobalId, lowered: LocalId)
        -> Result<&Ty, String> {
        let declaration = self.functions.get(unit)
            .ok_or("input unit has no actual checked lowering projection")?;
        match &declaration.projection {
            Projection::Equation(map) => {
                let original = map.locals.get(&lowered)
                    .ok_or("input local has no original checked binding")?;
                borrow_selected_original_type(declaration, &self.locals, *original)
            }
            Projection::Primitive(parameters) => {
                let original = parameters.get(lowered.0).ok_or("actual primitive input slot is absent")?;
                borrow_selected_original_type(declaration, &self.locals, *original)
            }
            _ => Err("input local has no original checked scalar domain".into()),
        }
    }
    /// The original positional binder from the SAME checked lowering map.
    /// Erased source positions remain absent; runtime slots are not local IDs.
    pub fn source_parameter(&self, unit: &GlobalId, index: usize)
        -> Result<Option<(LocalId, usize)>, String> {
        let source = self.functions.get(unit)
            .ok_or("input unit has no actual checked lowering projection")?;
        let Projection::Equation(map) = &source.projection else {
            return Err("input unit has no ordinary checked source parameter projection".into());
        };
        Ok(map.source(index).map(|parameter| (parameter.original(), parameter.slot)))
    }
    pub(crate) fn checked_local_origin(&self, unit: &GlobalId, lowered: LocalId)
        -> Result<LocalId, String> {
        let source = self.functions.get(unit)
            .ok_or("input local has no actual checked declaration")?;
        match &source.projection {
            Projection::Equation(map) => map.locals.get(&lowered).copied()
                .ok_or("input local has no original checked binding".into()),
            Projection::Primitive(parameters) => parameters.get(lowered.0).copied()
                .ok_or("actual primitive input slot is absent".into()),
            _ => Err("input local has no original checked binding".into()),
        }
    }
    #[crate::grows_stack]
    pub(crate) fn checked_ordinary_call(&self, unit: &GlobalId, lowered_result: LocalId)
        -> Result<CheckedOrdinaryCall<'_>, String> {
        checked_ordinary_call(&self.functions, &self.locals, unit, lowered_result)
    }
    pub(crate) fn checked_runtime_parameter_slot(&self, unit: &GlobalId, lowered: LocalId)
        -> Result<usize, String> {
        let source = self.functions.get(unit).ok_or("runtime parameter has no checked input unit")?;
        let Projection::Equation(map) = &source.projection else {
            return Err("runtime parameter has no ordinary checked lowering map".into());
        };
        let (_, parameter) = map.runtime(lowered.0)
            .ok_or("input local is not an actual retained runtime parameter")?;
        if parameter.slot != lowered.0 || map.locals.get(&lowered) != Some(&parameter.original()) {
            return Err("input local does not match the actual lowering parameter identity".into());
        }
        Ok(parameter.slot)
    }
    pub(crate) fn checked_local_value_origin(&self, unit: &GlobalId, lowered: LocalId)
        -> Result<LocalId, String> {
        let source = self.functions.get(unit)
            .ok_or("value has no actual checked lowering unit")?;
        let original = match &source.projection {
            Projection::Equation(map) => *map.locals.get(&lowered)
                .ok_or("value has no actual checked binding")?,
            Projection::Primitive(parameters) => *parameters.get(lowered.0)
                .ok_or("primitive value slot has no original binding")?,
            _ => return Err("value has no original lowering projection".into()),
        };
        canonical_original_value_origin(source, original)
    }
    pub(crate) fn checked_closure_value_origin(&self, original_lifted: &GlobalId)
        -> Result<LocalId, String> {
        let source = self.functions.get(original_lifted)
            .ok_or("closure creator has no original checked hoist")?;
        let original = source.closure_original
            .ok_or("closure creator has no successful checked value binder")?;
        // Validate its selected original judgement; a worker name or generic
        // declaration alone cannot manufacture a closure value identity.
        borrow_selected_original_type(source, &self.locals, original)?;
        Ok(original)
    }
    #[crate::grows_stack]
    pub fn checked_closure_type(&self, original_lifted: &GlobalId) -> Result<&Ty, String> {
        checked_closure_type(&self.functions, &self.locals, original_lifted)
    }
    pub fn primitive_parameter_type(&self, unit: &GlobalId, slot: usize) -> Result<&Ty, String> {
        if !matches!(self.functions.get(unit).map(|source| &source.projection), Some(Projection::Primitive(_))) {
            return Err("input unit is not an actual checked primitive declaration".into());
        }
        self.checked_local_type(unit, LocalId(slot))
    }
    #[crate::grows_stack]
    pub fn checked_primitive_call(&self, unit: &GlobalId, lowered_result: LocalId)
        -> Result<CheckedPrimitiveCall<'_>, String> {
        checked_primitive_call(&self.functions, &self.locals, &self.declarations, unit, lowered_result)
    }
    pub fn checked_primitive_call_parameter(&self, unit: &GlobalId, lowered_result: LocalId, slot: usize)
        -> Result<&Ty, String> {
        self.checked_primitive_call(unit, lowered_result)?.parameter_type(slot)
    }
    pub fn checked_primitive_call_result(&self, unit: &GlobalId, lowered_result: LocalId)
        -> Result<&Ty, String> {
        self.checked_primitive_call(unit, lowered_result)?.return_type()
    }
    pub(crate) fn constructor_for_definition<'a>(&'a self, original: &GlobalId,
        residual: &'a FnDef) -> Result<crate::check::CheckedConstructor<'a>, String> {
        self.declarations.constructor_definition(original, residual).map_err(|error| error.to_string())
    }
    pub fn target(&self) -> Option<&TargetProfile> { self.target.as_ref() }
    pub fn unifier(&self) -> &Unifier { &self.unifier }
    pub fn runtime_artifact(&self) -> Option<&crate::runtime_abi::SelectedRuntimeArtifact> {
        self.runtime_artifact.as_ref()
    }
    pub fn scheme(&self, original: &GlobalId) -> Result<&Scheme, String> {
        let declaration = self.functions.get(original)
            .ok_or("collector input has no original checked declaration")?;
        if declaration.owner.is_some() {
            return Err("lifted source unit has no independently checked declaration scheme".into());
        }
        self.schemes.get(&declaration.key).ok_or("original checked scheme is absent".into())
    }
    pub fn declared_return_type(&self, original: &GlobalId) -> Result<&Ty, String> {
        let declaration = self.functions.get(original)
            .ok_or("collector input has no original checked declaration")?;
        let mut ty = &self.scheme(original)?.ty;
        for _ in 0..declaration.result_arrows {
            ty = match ty {
                Ty::Fun(_, _, _, codomain) | Ty::Pi { cod: codomain, .. } => codomain,
                _ => return Err("original result stage differs from its checked scheme".into()),
            };
        }
        Ok(ty)
    }
    /// An original checker identity, not a post-driving local or runtime slot.
    pub fn original_local_type(&self, owner: &GlobalId, original: LocalId) -> Result<&Ty, String> {
        let declaration = self.functions.get(owner)
            .ok_or("original local has no checked declaration owner")?;
        let binding_owner = match &declaration.owner {
            Some(owner) => {
                let Projection::Equation(map) = &declaration.projection else {
                    return Err("lifted source unit has no actual local-origin projection".into());
                };
                if !map.locals.values().any(|candidate| *candidate == original) {
                    return Err("original local is not an actual lifted binding origin".into());
                }
                self.functions.get(owner).ok_or("lifted original declaration owner is absent")?
            }
            None => declaration,
        };
        if !binding_owner.bindings.contains_key(&original) {
            return Err("original local is outside its actual checked owner".into());
        }
        borrow_selected_original_type(declaration, &self.locals, original)
    }
    #[crate::grows_stack]
    pub fn datatype(&self, identity: &str) -> Result<crate::check::CheckedDatatype<'_>, String> {
        self.declarations.datatype(identity).map_err(|error| error.to_string())
    }
    #[crate::grows_stack]
    pub fn value_record(&self, identity: &str) -> Result<(u32, Vec<&Ty>), String> {
        self.declarations.value_record(identity).map_err(|error| error.to_string())
    }
    #[crate::grows_stack]
    pub fn is_exported(&self, identity: &GlobalId) -> Result<bool, String> {
        self.declarations.is_exported(identity).map_err(|error| error.to_string())
    }
    #[crate::grows_stack]
    pub fn index_primitive(&self, head: &str)
        -> Result<Option<(crate::core::PrimOp, &Scheme)>, String> {
        self.declarations.index_primitive(head).map_err(|error| error.to_string())
    }
}

/// Owns the original checked program and moves its existing type tables once.
/// No mutable Program reference is exposed while carrier authority exists.
/// Consuming this wrapper drops that authority before returning a mutable Program.
pub struct CheckedSourceProgram {
    program: Program,
    schemes: HashMap<(String, String), Scheme>,
    locals: HashMap<LocalId, Ty>,
    unifier: Unifier,
    functions: HashMap<GlobalId, SourceFunction>,
    target: Option<TargetProfile>,
    declarations: crate::check::SourceDeclarations,
    proof_erasures: std::collections::HashSet<LocalId>,
    proof_sites: Vec<crate::prim_verify::translate_val::CoreProofSiteRequest>,
    runtime_artifact: Option<crate::runtime_abi::SelectedRuntimeArtifact>,
}

impl CheckedSourceProgram {
    pub(crate) fn from_checker(
        program: Program,
        schemes: HashMap<(String, String), Scheme>,
        locals: HashMap<LocalId, Ty>,
        unifier: Unifier,
        mut captures: HashMap<GlobalId, SourceCapture>,
        target: Option<TargetProfile>,
        declarations: crate::check::SourceDeclarations,
    ) -> Result<Self, String> {
        let mut functions = HashMap::with_capacity(captures.len());
        for (index, definition) in program.fns.iter().enumerate() {
            if functions.contains_key(&definition.id) {
                return Err("captured source definition has duplicate native bodies".into());
            }
            let Some((identity, capture)) = captures.remove_entry(&definition.id) else { continue };
            if matches!(&*capture.scoped_locals.borrow(), SourceLocalTypes::InstantiationPending) {
                return Err("actual source type instantiation was not retained".into());
            }
            if !schemes.contains_key(&capture.key) {
                return Err("captured source scheme is absent from its checked table".into());
            }
            let projection = capture.projection.into_inner();
            match &projection {
                Projection::Pending { .. } | Projection::LiftedPending { .. } =>
                    return Err("source parameter mapping was not lowered".into()),
                Projection::Equation(map) if map.runtime_arity() != definition.arity() =>
                    return Err("source parameter mapping no longer matches the native ABI".into()),
                Projection::Primitive(parameters) => {
                    let plan = program.prims.iter().find(|plan| plan.unit == identity.0)
                        .ok_or("captured primitive has no selected payload")?;
                    if !definition.meta.prim_body || parameters.len() != definition.arity()
                        || plan.arity != parameters.len() || plan.args.len() != parameters.len() {
                        return Err("captured primitive no longer matches its checked ABI".into());
                    }
                }
                _ => {}
            }
            let dictionaries = capture.dictionaries.into_inner();
            let selected_methods = dictionaries.iter().flat_map(|(local, unit)|
                program.instances.iter().filter(move |instance| instance.id == *unit)
                    .flat_map(move |instance| instance.methods.iter().enumerate()
                        .map(move |(slot, method)| ((*local, slot), method.clone())))).collect();
            functions.insert(identity, SourceFunction { key: capture.key, definition: index,
                result_arrows: capture.result_arrows, projection, proof_only: capture.proof_only,
                owner: capture.owner, capture_prefix: capture.capture_prefix,
                closure_original: capture.closure_original, primitive_calls: capture.primitive_calls.into_inner(),
                scoped_locals: capture.scoped_locals.into_inner(),
                dictionaries, selected_methods,
                type_aliases: capture.type_aliases.into_inner(),
                bindings: capture.bindings.into_inner().unwrap_or_default() });
        }
        if !captures.is_empty() { return Err("captured source definition is absent from the checked program".into()); }
        for source in functions.values() {
            if let Some(owner) = &source.owner {
                let declaration = functions.get(owner)
                    .ok_or("lifted source unit has no actual checked declaration owner")?;
                if declaration.owner.is_some() || !source.bindings.is_empty() || source.key != declaration.key {
                    return Err("lifted source ownership differs from its original declaration".into());
                }
            }
        }
        Ok(Self { program, schemes, locals, unifier, functions, target, declarations,
            proof_erasures: std::collections::HashSet::new(), proof_sites: Vec::new(), runtime_artifact: None })
    }

    pub fn program(&self) -> &Program { &self.program }
    pub fn proof_sites(&self) -> &[crate::prim_verify::translate_val::CoreProofSiteRequest] {
        &self.proof_sites
    }
    /// Consume an opaque artifact produced by the real native runtime builder.
    /// Parsed metadata and caller-supplied archive digests cannot enter here.
    pub fn with_runtime_artifact(mut self, artifact: crate::runtime_abi::SelectedRuntimeArtifact)
        -> Result<Self, String> {
        {
            let context = self.context();
            let abi = crate::runtime_abi::RuntimeAbi::from_checked_source(&context)?;
            artifact.verify_for(&abi)?;
        }
        self.runtime_artifact = Some(artifact);
        Ok(self)
    }

    fn erase_checked_proofs(&mut self) {
        let origins = &self.functions;
        let erased = &self.proof_erasures;
        self.program.fns.retain_mut(|definition| {
            let Some(source) = origins.get(&definition.id) else { return true };
            if source.proof_only { return false; }
            if let Projection::Equation(map) = &source.projection {
                let roots = map.locals.iter().filter_map(|(lowered, original)|
                    erased.contains(original).then_some(*lowered)).collect();
                erase_native_proof_roots(&mut definition.body, &roots);
            }
            true
        });
        self.proof_erasures.clear();
        self.proof_sites.clear();
    }
    pub fn into_program(mut self) -> Program {
        self.erase_checked_proofs();
        self.program
    }
    pub(crate) fn into_production_parts(mut self) -> (Program, CheckedSourceHeader) {
        self.erase_checked_proofs();
        let Self { program, schemes, locals, unifier, functions, target, declarations,
            runtime_artifact, .. } = self;
        (program, CheckedSourceHeader { schemes, locals, unifier, functions, target,
            declarations, runtime_artifact })
    }
    pub fn context(&self) -> CheckedCoreAssertionContext<'_> {
        CheckedCoreAssertionContext { source: self }
    }
}

/// Borrowed authority for this exact immutable checked program. This is not a
/// caller-supplied collection of nominal hints or a transport JSON document.
pub struct CheckedCoreAssertionContext<'a> {
    source: &'a CheckedSourceProgram,
}

impl<'a> CheckedCoreAssertionContext<'a> {
    pub fn program(&self) -> &'a Program { &self.source.program }
    #[crate::grows_stack]
    pub fn declarations(&self) -> impl Iterator<Item = crate::check::CheckedValueDeclaration<'a>> {
        self.source.declarations.declarations()
    }
    pub fn target(&self) -> Option<&'a TargetProfile> { self.source.target.as_ref() }
    pub fn unifier(&self) -> &'a Unifier { &self.source.unifier }
    pub fn runtime_artifact(&self) -> Option<&'a crate::runtime_abi::SelectedRuntimeArtifact> {
        self.source.runtime_artifact.as_ref()
    }

    #[crate::grows_stack]
    pub fn index_primitive(&self, head: &str)
        -> Result<Option<(crate::core::PrimOp, &'a Scheme)>, String> {
        self.source.declarations.index_primitive(head).map_err(|error| error.to_string())
    }

    #[crate::grows_stack]
    pub fn datatype(&self, identity: &str) -> Result<crate::check::CheckedDatatype<'a>, String> {
        self.source.declarations.datatype(identity).map_err(|error| error.to_string())
    }

    #[crate::grows_stack]
    pub fn value_record(&self, identity: &str) -> Result<(u32, Vec<&'a Ty>), String> {
        self.source.declarations.value_record(identity).map_err(|error| error.to_string())
    }

    #[crate::grows_stack]
    pub fn constructor(&self, identity: &GlobalId) -> Result<crate::check::CheckedConstructor<'a>, String> {
        self.source.declarations.constructor(&self.source.program, identity).map_err(|error| error.to_string())
    }

    /// Visibility from the original checked module surface, not a declaration
    /// spelling, interface document or reconstructed export list.
    #[crate::grows_stack]
    pub fn is_exported(&self, identity: &GlobalId) -> Result<bool, String> {
        self.source.declarations.is_exported(identity).map_err(|error| error.to_string())
    }

    pub fn constructor_is_exported(&self, identity: &GlobalId) -> Result<bool, String> {
        self.constructor(identity)?;
        self.is_exported(identity)
    }

    fn missing_source_definition(&self, identity: &GlobalId) -> String {
        let declaration = identity.0.rsplit_once('.').and_then(|(module, name)|
            self.source.declarations.declarations()
                .find(|value| value.module() == module && value.name() == name));
        let category = declaration.map(|value| {
            if value.boolean_literal().is_some() { "BoolLit" }
            else if value.inline_primitive().is_some() { "PrimDecl" }
            else if value.primitive().is_some() { "Prim" }
            else if value.is_constructor() { "Ctor" }
            else { "other actual checked value" }
        }).unwrap_or("no actual checked value declaration");
        format!("definition has no captured checked source (definition identity={}; declaration={category})", identity.0)
    }

    /// The original type of this exact lowered local. Lowering's own inverse
    /// renumber map is moved once into the opt-in context, not reconstructed
    /// from a diagnostic binder spelling or cloned into another type table.
    pub fn local_type(&self, identity: &GlobalId, local: LocalId) -> Result<&'a Ty, String> {
        let source = self.source.functions.get(identity).ok_or_else(|| self.missing_source_definition(identity))?;
        match &source.projection {
            Projection::Equation(map) => {
                let original = map.locals.get(&local).ok_or("lowered local has no actual source origin")?;
                borrow_selected_original_type(source, &self.source.locals, *original)
            }
            Projection::Primitive(parameters) if local.0 < parameters.len() => self.parameter_type(identity, local.0),
            _ => Err("local has no checked source type at this ABI stage".into()),
        }
    }

    /// Borrow every actual lowered-to-original identity, including distinct
    /// lowered bindings originating from the same checked source binding.
    pub fn local_origins(&self, identity: &GlobalId)
        -> Result<&'a HashMap<LocalId, LocalId>, String> {
        let source = self.source.functions.get(identity)
            .ok_or_else(|| self.missing_source_definition(identity))?;
        match &source.projection {
            Projection::Equation(map) => Ok(&map.locals),
            _ => Err("definition has no ordinary checked local-origin projection".into()),
        }
    }

    /// The original positional binder, projected by the same lowering invocation.
    /// Lifted units expose actual env ++ lambda parameters; erased positions in
    /// declarations remain absent. Dictionary prefixes do not change this order.
    pub fn source_parameter(&self, identity: &GlobalId, index: usize)
        -> Result<Option<(LocalId, usize)>, String> {
        let source = self.source.functions.get(identity)
            .ok_or_else(|| self.missing_source_definition(identity))?;
        let Projection::Equation(map) = &source.projection else {
            return Err("definition has no ordinary checked source parameter projection".into());
        };
        Ok(map.source(index).map(|parameter| (parameter.original(), parameter.slot)))
    }

    /// Iterate actual lowering origins and borrow their original binder records.
    /// Multiple lowered occurrences retain their common original identity.
    pub fn original_bindings(&self, identity: &GlobalId)
        -> Result<impl Iterator<Item = crate::check::CheckedLocalBinding<'a>> + 'a, String> {
        let source = self.source.functions.get(identity)
            .ok_or_else(|| self.missing_source_definition(identity))?;
        let Projection::Equation(map) = &source.projection else {
            return Err("definition has no ordinary checked source bindings".into());
        };
        let owner = match &source.owner {
            Some(owner) => self.source.functions.get(owner)
                .ok_or("lifted source declaration owner is absent")?,
            None => source,
        };
        Ok(map.locals.values().filter_map(move |original|
            owner.bindings.get(original).map(|binding|
                crate::check::CheckedLocalBinding::new(*original, binding))))
    }

    pub fn original_binding(&self, identity: &GlobalId, original: LocalId)
        -> Result<crate::check::CheckedLocalBinding<'a>, String> {
        let source = self.source.functions.get(identity)
            .ok_or_else(|| self.missing_source_definition(identity))?;
        let Projection::Equation(map) = &source.projection else {
            return Err("definition has no ordinary checked source bindings".into());
        };
        if !map.locals.values().any(|candidate| *candidate == original) {
            return Err("binding is not an actual origin of the selected definition".into());
        }
        let owner = match &source.owner {
            Some(owner) => self.source.functions.get(owner)
                .ok_or("lifted source declaration owner is absent")?,
            None => source,
        };
        let binding = owner.bindings.get(&original)
            .ok_or("source binding has no original checked name/span record")?;
        Ok(crate::check::CheckedLocalBinding::new(original, binding))
    }

    /// Declaration ownership is not an assertion that a lambda has its scheme.
    pub fn declaration_owner(&self, identity: &GlobalId) -> Result<&'a GlobalId, String> {
        let (identity, source) = self.source.functions.get_key_value(identity)
            .ok_or_else(|| self.missing_source_definition(identity))?;
        Ok(source.owner.as_ref().unwrap_or(identity))
    }

    /// Number of original capture slots at the actual hoist, before any later
    /// dictionary prefix. None denotes a declaration or its specialized root.
    pub fn closure_capture_prefix(&self, identity: &GlobalId) -> Result<Option<usize>, String> {
        let source = self.source.functions.get(identity)
            .ok_or_else(|| self.missing_source_definition(identity))?;
        Ok(source.capture_prefix)
    }

    #[crate::grows_stack]
    pub fn checked_closure_type(&self, original_lifted: &GlobalId) -> Result<&'a Ty, String> {
        checked_closure_type(&self.source.functions, &self.source.locals, original_lifted)
    }
    #[crate::grows_stack]
    pub fn checked_primitive_call(&self, unit: &GlobalId, lowered_result: LocalId)
        -> Result<CheckedPrimitiveCall<'a>, String> {
        checked_primitive_call(&self.source.functions, &self.source.locals,
            &self.source.declarations, unit, lowered_result)
    }
    #[crate::grows_stack]
    pub fn checked_ordinary_call(&self, unit: &GlobalId, lowered_result: LocalId)
        -> Result<CheckedOrdinaryCall<'a>, String> {
        checked_ordinary_call(&self.source.functions, &self.source.locals, unit, lowered_result)
    }

    /// Ordered rigid binders used by this exact lowering invocation.
    pub fn type_parameters(&self, identity: &GlobalId) -> Result<&'a [String], String> {
        let source = self.source.functions.get(identity).ok_or_else(|| self.missing_source_definition(identity))?;
        match &source.projection {
            Projection::Equation(map) => Ok(&map.type_parameters),
            Projection::Primitive(_) => Ok(&[]),
            _ => Err("definition's source type parameters were not lowered".into()),
        }
    }

    pub fn definition(&self, identity: &GlobalId) -> Result<&'a FnDef, String> {
        let source = self.source.functions.get(identity).ok_or_else(|| self.missing_source_definition(identity))?;
        Ok(&self.source.program.fns[source.definition])
    }

    pub fn scheme(&self, identity: &GlobalId) -> Result<&'a Scheme, String> {
        let source = self.source.functions.get(identity).ok_or_else(|| self.missing_source_definition(identity))?;
        if source.owner.is_some() {
            return Err("lifted source unit has no independently checked declaration scheme".into());
        }
        self.source.schemes.get(&source.key).ok_or_else(|| "captured source scheme is absent".into())
    }

    /// The declaration's exact result stage, including a returned closure after
    /// a computational erased argument. Runtime arity alone cannot recover it.
    /// Dependent indices retain their declaration-owned scheme binders.
    pub fn return_type(&self, identity: &GlobalId) -> Result<&'a Ty, String> {
        let source = self.source.functions.get(identity).ok_or_else(|| self.missing_source_definition(identity))?;
        let mut ty = &self.scheme(identity)?.ty;
        for _ in 0..source.result_arrows {
            ty = match ty {
                Ty::Fun(_, _, _, codomain) | Ty::Pi { cod: codomain, .. } => codomain,
                _ => return Err("source result stage no longer matches the checked scheme".into()),
            };
        }
        Ok(ty)
    }

    /// The original checked type, not the lowered representation class.
    /// Consumers may resolve a metavariable through the same borrowed unifier.
    /// Unmapped dictionary prefixes and later closure stages fail closed.
    pub fn parameter_type(&self, identity: &GlobalId, slot: usize) -> Result<&'a Ty, String> {
        let source = self.source.functions.get(identity).ok_or_else(|| format!("definition `{}` has no captured checked source", identity.0))?;
        match &source.projection {
            Projection::Equation(map) => {
                let (_, parameter) = map.runtime(slot).ok_or("ABI slot has no source value parameter")?;
                borrow_selected_original_type(source, &self.source.locals, parameter.original())
            }
            Projection::Primitive(parameters) => {
                let original = parameters.get(slot).ok_or("primitive runtime parameter is absent")?;
                borrow_selected_original_type(source, &self.source.locals, *original)
            }
            _ => Err("ABI slot has no source value parameter".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Core, FnHints, FnMeta, GlobalId, UnitRepr};
    use crate::repr::Class;

    fn definition(arity: usize) -> FnDef {
        FnDef {
            id: GlobalId("Main.f".into()), params: vec!["Bytes".into(); arity],
            body: Core::Int(0), prim: None, ctor: None,
            hints: FnHints::default(), meta: FnMeta::default(),
            repr: UnitRepr { params: vec![Class::Obj; arity], ..Default::default() },
        }
    }
    fn renumbered() -> HashMap<LocalId, LocalId> {
        [(LocalId(2),LocalId(0)),(LocalId(10),LocalId(1))].into_iter().collect()
    }

    #[test]
    fn dictionaries_erased_proofs_and_later_closures_keep_exact_slots() {
        let map = SourceAbiMap::from_lowering(&definition(2),
            &[LocalId(10),LocalId(11),LocalId(12)], &[Some(1),None,None],
            &[LocalId(2),LocalId(10)], &renumbered()).unwrap();
        assert_eq!(map.runtime_arity(),2);
        assert_eq!(map.source(0).unwrap().original(),LocalId(10));
        assert_eq!(map.source(0).unwrap().lowered(),LocalId(1));
        assert_eq!(map.source(0).unwrap().slot(),1);
        assert_eq!(map.runtime(1).unwrap().0,0);
        assert!(map.runtime(0).is_none());
        assert!(map.source(1).is_none());
        assert!(map.source(2).is_none());
    }

    #[test]
    fn diagnostic_names_do_not_select_source_parameters() {
        let mut function = definition(2);
        function.params = vec!["arbitrary-type".into(),"not-Bytes".into()];
        let map = SourceAbiMap::from_lowering(&function,&[LocalId(10)],&[Some(1)],
            &[LocalId(2),LocalId(10)],&renumbered()).unwrap();
        assert_eq!(map.source(0).unwrap().original(),LocalId(10));
    }

    #[test]
    fn wrong_source_origin_and_dense_local_are_rejected() {
        let function = definition(2);
        assert_eq!(SourceAbiMap::from_lowering(&function,&[LocalId(10)],&[Some(0)],
            &[LocalId(2),LocalId(10)],&renumbered()).unwrap_err(),ProjectionError::SourceOrigin);
        let mut wrong = renumbered(); wrong.insert(LocalId(10),LocalId(0));
        assert_eq!(SourceAbiMap::from_lowering(&function,&[LocalId(10)],&[Some(1)],
            &[LocalId(2),LocalId(10)],&wrong).unwrap_err(),ProjectionError::Renumbering);
    }

    #[test]
    fn repeated_source_or_runtime_locals_cannot_alias_parameter_identities() {
        let function = definition(2);
        assert_eq!(SourceAbiMap::from_lowering(&function,&[LocalId(10),LocalId(10)],
            &[Some(1),None],&[LocalId(2),LocalId(10)],&renumbered()).unwrap_err(),ProjectionError::SourceOrder);
        assert_eq!(SourceAbiMap::from_lowering(&function,&[LocalId(10)],&[Some(1)],
            &[LocalId(10),LocalId(10)],&renumbered()).unwrap_err(),ProjectionError::Renumbering);
    }

    #[test]
    fn representation_and_source_telescope_mismatches_are_rejected() {
        assert_eq!(SourceAbiMap::from_lowering(&definition(1),&[LocalId(10)],&[Some(1)],
            &[LocalId(2),LocalId(10)],&renumbered()).unwrap_err(),ProjectionError::RuntimeArity);
        assert_eq!(SourceAbiMap::from_lowering(&definition(2),&[LocalId(10)],&[],
            &[LocalId(2),LocalId(10)],&renumbered()).unwrap_err(),ProjectionError::SourceShape);
    }

    fn checked_source(source: &str) -> CheckedSourceProgram {
        let prelude = crate::driver::parse_prelude(&[]).unwrap();
        let parsed = crate::driver::parse_source(source,"Main.cinch",
            &prelude.base,&prelude.exported_fixities).unwrap();
        crate::check::check_program_multi_full_with_source(&prelude.modules,&parsed.modules,
            &HashMap::new(), &crate::check::StagingCx::default(), &[],
            &TargetProfile::native()).unwrap().0
    }

    #[test]
    fn actual_checked_source_retains_exact_carriers_without_rechecking() {
        let checked = checked_source("module Main where\n  pick :: I64 -> U32 -> Bytes -> Bytes\n  pick address remaining buffer = buffer\n");
        let context = checked.context();
        let identity = GlobalId("Main.pick".into());
        assert_eq!(context.unifier().zonk(context.parameter_type(&identity,0).unwrap()),
            Ty::Prim(crate::types::Scalar::I64));
        assert_eq!(context.unifier().zonk(context.parameter_type(&identity,1).unwrap()),
            Ty::Prim(crate::types::Scalar::U32));
        assert_eq!(context.unifier().zonk(context.parameter_type(&identity,2).unwrap()),Ty::Bytes);
        assert_eq!(context.unifier().zonk(context.return_type(&identity).unwrap()),Ty::Bytes);
        assert!(context.parameter_type(&identity,3).is_err());
        let original = checked.program().fns.iter().find(|f| f.id == identity).unwrap();
        assert!(std::ptr::eq(original,context.definition(&identity).unwrap()));
        assert!(context.scheme(&identity).is_ok());
        let mut detached = checked.program().clone();
        detached.fns.iter_mut().find(|f| f.id == identity).unwrap().params.clear();
        assert_eq!(context.definition(&identity).unwrap().arity(),3);
    }

    #[test]
    fn actual_boxed_nominal_input_is_not_authenticated_as_bytes() {
        let checked = checked_source("module Main where\n  data Impostor where\n    IZero :: Impostor\n    ISucc :: Impostor -> Impostor\n  keep :: Impostor -> Impostor\n  keep buffer = buffer\n");
        let context = checked.context();
        let identity = GlobalId("Main.keep".into());
        assert_ne!(context.unifier().zonk(context.parameter_type(&identity,0).unwrap()),Ty::Bytes);
        assert_eq!(context.definition(&identity).unwrap().repr.params[0],Class::Obj);
        assert_ne!(context.unifier().zonk(context.return_type(&identity).unwrap()),Ty::Bytes);
    }

    #[test]
    fn actual_erased_stage_returns_the_source_closure_not_last_result() {
        let checked = checked_source("module Main where\n  mixed :: I64 -> I64 %0 -> U32 -> U32\n  mixed first _ last = last\n");
        let context = checked.context();
        let identity = GlobalId("Main.mixed".into());
        assert!(matches!(context.return_type(&identity).unwrap(),Ty::Fun(..) | Ty::Pi { .. }));
        assert_eq!(context.definition(&identity).unwrap().arity(),1);
        assert_eq!(context.definition(&identity).unwrap().repr.result,Some(Class::Obj));
        assert!(context.parameter_type(&identity,1).is_err());
    }

    #[test]
    fn actual_constructor_fields_are_borrowed_from_checked_declarations() {
        let checked = checked_source("module Main where\n  import Data.Machine\n  #[repr(C, value)]\n  record ActualPair where\n    first :: U32\n    second :: U8\n  keep :: ActualPair -> ActualPair\n  keep p = p\n");
        let context = checked.context();
        let datatype = context.datatype("Main.ActualPair").unwrap();
        assert_eq!(datatype.identity(), "Main.ActualPair");
        assert_eq!(datatype.record_fields().unwrap(), &["first", "second"]);
        let constructor = context.constructor(&GlobalId("Main.ActualPair".into())).unwrap();
        assert_eq!(constructor.runtime_field_type(0).unwrap(), &Ty::Prim(crate::types::Scalar::U32));
        assert_eq!(constructor.runtime_field_type(1).unwrap(), &Ty::Prim(crate::types::Scalar::U8));
        assert!(constructor.runtime_field_type(2).is_err());
        assert!(context.constructor(&GlobalId("Main.keep".into())).is_err());
        assert!(context.datatype("Main.keep").is_err());
        let actual = checked.program().fns.iter().find(|f| f.id == GlobalId("Main.ActualPair".into())).unwrap();
        assert!(std::ptr::eq(actual, constructor.definition()));
    }

    #[test]
    fn lifted_abi_keeps_actual_capture_order_not_sorted_original_ids() {
        let parameters = [LocalId(10), LocalId(2)];
        let renumbered = [(parameters[0], LocalId(0)), (parameters[1], LocalId(1))]
            .into_iter().collect();
        let owner = SourceCapture::equation(("Main".into(), "f".into()), Vec::new(), Vec::new(), 0);
        let capture = owner.lifted(&GlobalId("Main.f".into()), &parameters, 1);
        capture.lower(&definition(2), &parameters, &renumbered,
            [(LocalId(0), parameters[0]), (LocalId(1), parameters[1])].into_iter().collect(),
            &["a".into()]).unwrap();
        let projection = capture.projection.borrow();
        let Projection::Equation(map) = &*projection else { panic!("lifted ABI was not finalized") };
        assert_eq!(map.source(0).unwrap().original(), parameters[0]);
        assert_eq!(map.source(1).unwrap().original(), parameters[1]);
        assert_eq!(map.type_parameters, ["a"]);
        assert_eq!(capture.capture_prefix, Some(1));
        drop(projection);
        capture.prepend_dictionary_values(&definition(3), 1,
            &[(LocalId(0), LocalId(1)), (LocalId(1), LocalId(2))].into_iter().collect()).unwrap();
        let projection = capture.projection.borrow();
        let Projection::Equation(map) = &*projection else { panic!("dictionary ABI lost its source map") };
        assert_eq!(map.source(0).unwrap().slot(), 1);
        assert_eq!(map.source(1).unwrap().slot(), 2);
        assert_eq!(map.locals[&LocalId(1)], parameters[0]);
        assert_eq!(map.locals[&LocalId(2)], parameters[1]);
        assert_eq!(capture.capture_prefix, Some(1));
    }

    #[test]
    fn actual_lifted_callback_borrows_bool_u8_captures_and_shadowed_binders() {
        let checked = checked_source(
            "module Main where\n  import Data.Machine\n  pick :: Bool -> U8 -> (Bool -> U8 -> U8)\n  pick flag value = let saved = flag in \\flag input -> if saved then (if flag then value else input) else input\n");
        let owner = GlobalId("Main.pick".into());
        let (lifted, originals, expected) = {
            let context = checked.context();
            let unit = context.program().fns.iter().find(|unit|
                context.declaration_owner(&unit.id).ok() == Some(&owner)
                    && context.closure_capture_prefix(&unit.id).ok() == Some(Some(2)))
                .expect("actual callback has its two original checked captures");
            assert_eq!(unit.arity(), 4);
            assert!(context.scheme(&unit.id).is_err());
            assert!(context.return_type(&unit.id).is_err());
            let originals: Vec<_> = (0..unit.arity()).map(|slot| {
                let (original, actual_slot) = context.source_parameter(&unit.id, slot).unwrap().unwrap();
                assert_eq!(actual_slot, slot);
                assert_eq!(context.local_origins(&unit.id).unwrap().get(&LocalId(slot)), Some(&original));
                let binding = context.original_binding(&unit.id, original).unwrap();
                let original_record = crate::check::CheckedLocalBinding::new(original,
                    checked.functions[&owner].bindings.get(&original).unwrap());
                assert!(std::ptr::eq(binding.ty(), original_record.ty()));
                assert!(std::ptr::eq(context.parameter_type(&unit.id, slot).unwrap(),
                    context.local_type(&unit.id, LocalId(slot)).unwrap()));
                original
            }).collect();
            let expected: Vec<_> = (0..unit.arity()).map(|slot|
                context.unifier().zonk(context.parameter_type(&unit.id, slot).unwrap())).collect();
            // Capture order is the actual checker identity order, not the
            // source spelling of the shadowed callback argument.
            assert!(expected[..2].contains(&Ty::Bool));
            assert!(expected[..2].contains(&Ty::Prim(crate::types::Scalar::U8)));
            assert_eq!(expected[2..], [Ty::Bool, Ty::Prim(crate::types::Scalar::U8)]);
            let root_flag = context.source_parameter(&owner, 0).unwrap().unwrap().0;
            assert_ne!(root_flag, originals[2]);
            assert_eq!(context.original_binding(&unit.id, originals[2]).unwrap().name(), "flag");
            assert_eq!(crate::check::CheckedLocalBinding::new(root_flag,
                &checked.functions[&owner].bindings[&root_flag]).name(), "flag");
            (unit.id.clone(), originals, expected)
        };
        let (actual, header) = checked.into_production_parts();
        assert_eq!(actual.fns.iter().find(|unit| unit.id == lifted).unwrap().arity(), 4);
        for (slot, (original, ty)) in originals.iter().zip(&expected).enumerate() {
            let borrowed = header.checked_local_type(&lifted, LocalId(slot)).unwrap();
            assert_eq!(header.unifier().zonk(borrowed), *ty);
            assert!(std::ptr::eq(borrowed, &header.locals[original]));
        }
        assert!(header.checked_local_type(&lifted, LocalId(4)).is_err());
    }

    #[test]
    fn actual_effect_specialization_moves_one_scoped_type_map_per_instantiation() {
        let checked = checked_source(
            "module Main where\n  import Data.Machine\n  import Effect.Throw\n  generic :: forall e. e ->{Throw e} Unit\n  generic err = (\\value -> throw value) err\n  as-byte :: U8 ->{Throw U8} Unit\n  as-byte value = generic value\n  as-bool :: Bool ->{Throw Bool} Unit\n  as-bool flag = generic flag\n");
        let owner = GlobalId("Main.generic".into());
        let context = checked.context();
        let later_original = context.source_parameter(&GlobalId("Main.as-byte".into()), 0)
            .unwrap().unwrap().0;
        assert!(checked.locals.contains_key(&later_original));
        let mut roots = Vec::new();
        let mut callbacks = Vec::new();
        let mut typed_units = Vec::new();
        for (identity, source) in &checked.functions {
            if source.owner.as_ref() != Some(&owner) { continue; }
            let SourceLocalTypes::Instantiated(locals) = &source.scoped_locals else { continue };
            assert!(context.scheme(identity).is_err());
            assert!(context.return_type(identity).is_err());
            // This binding exists in the later global original environment,
            // but not in this actual earlier instantiation. No fallback.
            assert!(borrow_selected_original_type(source, &checked.locals, later_original).is_err());
            let (original, slot) = context.source_parameter(identity, 0).unwrap().unwrap();
            let borrowed = context.parameter_type(identity, slot).unwrap();
            assert!(std::ptr::eq(borrowed, &locals[&original]));
            let ty = context.unifier().zonk(borrowed);
            assert!(ty == Ty::Bool || ty == Ty::Prim(crate::types::Scalar::U8));
            let binding = context.original_binding(identity, original).unwrap();
            let original_record = crate::check::CheckedLocalBinding::new(original,
                &checked.functions[&owner].bindings[&original]);
            assert!(std::ptr::eq(binding.ty(), original_record.ty()));
            typed_units.push((identity.clone(), slot, ty.clone()));
            if source.capture_prefix.is_none() {
                roots.push((ty, locals));
            } else {
                assert_eq!(source.capture_prefix, Some(0));
                callbacks.push((ty, locals));
            }
        }
        assert_eq!(roots.len(), 2, "actual Main source captures: {:?}",
            checked.functions.iter().filter(|(identity, _)| identity.0.starts_with("Main."))
                .map(|(identity, source)| (&identity.0, &source.owner, source.capture_prefix,
                    matches!(source.scoped_locals, SourceLocalTypes::Instantiated(_))))
                .collect::<Vec<_>>());
        assert_eq!(callbacks.len(), 2);
        assert!(roots.iter().any(|(ty, _)| *ty == Ty::Bool));
        assert!(roots.iter().any(|(ty, _)| *ty == Ty::Prim(crate::types::Scalar::U8)));
        for (ty, locals) in callbacks {
            let (_, root_locals) = roots.iter().find(|(root_ty, _)| *root_ty == ty).unwrap();
            assert!(Arc::ptr_eq(locals, root_locals));
        }
        drop(roots);
        let (_actual, header) = checked.into_production_parts();
        for (identity, slot, ty) in typed_units {
            assert!(header.scheme(&identity).is_err());
            assert_eq!(header.unifier().zonk(header.checked_local_type(&identity, LocalId(slot)).unwrap()), ty);
        }
    }

    #[test]
    fn actual_checked_closure_and_using_capability_producer() {
        let checked = checked_source(
            "module Main where\n  import Data.Machine\n  work :: forall r. using (io :: Io r) => Bool -> U8 ->{Async r, Cancel r, Diverge} Result LoadError (Bool, U8)\n  work flag byte = withScope (\\scope -> let first = spawn scope (\\() -> Ok flag) in let second = spawn scope (\\() -> Ok byte) in joinAllOrCancel scope first second)\n");
        let mut calls = Vec::new();
        let mut closures = Vec::new();
        {
            let context = checked.context();
            let mut scope_count = 0;
            let mut spawn_count = 0;
            let mut join_count = 0;
            for definition in context.program().fns.iter().filter(|definition|
                context.declaration_owner(&definition.id).ok() == Some(&GlobalId("Main.work".into()))) {
                if let Ok(ty) = context.checked_closure_type(&definition.id) {
                    let original = checked.functions[&definition.id].closure_original.unwrap();
                    assert!(std::ptr::eq(ty, &checked.locals[&original]));
                    assert!(matches!(context.unifier().zonk(ty), Ty::Fun(..)));
                    assert!(context.scheme(&definition.id).is_err());
                    closures.push((definition.id.clone(), context.unifier().zonk(ty)));
                }
                for lowered in context.local_origins(&definition.id).unwrap().keys() {
                    let Ok(call) = context.checked_primitive_call(&definition.id, *lowered) else { continue };
                    assert_eq!(call.declaration().module(), "<builtin>");
                    let types: Vec<_> = (0..call.runtime_arity()).map(|slot| {
                        let ty = call.parameter_type(slot).unwrap();
                        assert!(std::ptr::eq(ty, &checked.locals[&call.call.parameters[slot]]));
                        context.unifier().zonk(ty)
                    }).collect();
                    match call.operation() {
                        crate::core::PrimOp::Conc(crate::core::ConcOp::WithScope) => {
                            scope_count += 1;
                            assert_eq!(call.runtime_arity(), 2);
                            assert!(matches!(&types[0], Ty::Adt(head, _) if head == "Io"));
                            assert!(matches!(&types[1], Ty::Fun(..)));
                            // The capability is real runtime slot zero even
                            // though the explicit source scheme has one arrow.
                            assert!(matches!(&call.declaration().scheme().ty, Ty::Fun(_, _, _, cod)
                                if !matches!(&**cod, Ty::Fun(..) | Ty::Pi { .. })));
                        }
                        crate::core::PrimOp::Conc(crate::core::ConcOp::Spawn) => {
                            spawn_count += 1;
                            assert_eq!(call.runtime_arity(), 2);
                            assert!(matches!(&types[1], Ty::Fun(..)));
                        }
                        crate::core::PrimOp::Conc(crate::core::ConcOp::JoinN(2)) => {
                            join_count += 1;
                            assert_eq!(call.runtime_arity(), 3);
                            let result = context.unifier().zonk(call.return_type().unwrap());
                            let Ty::Adt(_, arguments) = result else { panic!("actual join did not retain Result") };
                            assert_eq!(arguments.last(), Some(&Ty::Tuple(vec![Ty::Bool,
                                Ty::Prim(crate::types::Scalar::U8)])));
                        }
                        other => panic!("unexpected checked concurrency occurrence: {other:?}"),
                    }
                    assert!(call.parameter_type(call.runtime_arity()).is_err());
                    calls.push((definition.id.clone(), *lowered, types,
                        context.unifier().zonk(call.return_type().unwrap())));
                }
            }
            assert_eq!((scope_count, spawn_count, join_count), (1, 2, 1));
            assert_eq!(closures.len(), 3);
            assert!(context.checked_closure_type(&GlobalId("Main.work".into())).is_err());
        }
        let (_actual, header) = checked.into_production_parts();
        for (unit, result, parameters, return_ty) in calls {
            for (slot, parameter) in parameters.iter().enumerate() {
                assert_eq!(&header.unifier().zonk(
                    header.checked_primitive_call_parameter(&unit, result, slot).unwrap()), parameter);
            }
            assert_eq!(header.unifier().zonk(header.checked_primitive_call_result(&unit, result).unwrap()), return_ty);
        }
        for (unit, ty) in closures {
            assert_eq!(header.unifier().zonk(header.checked_closure_type(&unit).unwrap()), ty);
        }
    }

    #[test]
    fn actual_generic_copy_requires_complete_builtin_parameter_edges() {
        use crate::core::{ConcOp, PrimOp};
        let operation = PrimOp::Conc(ConcOp::Spawn);
        let original = SourcePrimitiveCall::new(("<builtin>".into(), "spawn".into()),
            operation, operation, vec![LocalId(10), LocalId(11)]);
        let mut renamed = HashMap::from([(LocalId(10), LocalId(20))]);
        assert!(original.renamed(&renamed).is_none());
        renamed.insert(LocalId(11), LocalId(21));
        assert_eq!(original.renamed(&renamed).unwrap().parameters, [LocalId(20), LocalId(21)]);

        let checked = checked_source(
            "module Main where\n  import Data.Machine\n  work :: forall r. using (io :: Io r) => Bool -> U8 ->{Async r, Cancel r, Diverge} (Result LoadError Bool, Result LoadError U8)\n  work flag byte =\n    let run value = withScope (\\scope ->\n          let h = spawn scope (\\() -> Ok flag) in\n          case joinAllOrCancel scope h of\n            Ok _ -> Ok value\n            Err error -> Err error)\n    in (run flag, run byte)\n");
        let context = checked.context();
        let owner = GlobalId("Main.work".into());
        let original_flag = context.source_parameter(&owner, 0).unwrap().unwrap().0;
        let mut unchanged_free_captures = 0;
        let mut argument_origins = std::collections::HashSet::new();
        let mut results = Vec::new();
        let mut closure_count = 0;
        let mut counts = [0; 3];
        for definition in context.program().fns.iter().filter(|definition|
            context.declaration_owner(&definition.id).ok() == Some(&owner)) {
            if let Ok(ty) = context.checked_closure_type(&definition.id) {
                assert!(matches!(context.unifier().zonk(ty), Ty::Fun(..)));
                closure_count += 1;
                if context.closure_capture_prefix(&definition.id).unwrap() == Some(1) {
                    // A genuine free Bool capture remains the same original;
                    // the call's owned synthetic formals must still be fresh.
                    assert_eq!(context.source_parameter(&definition.id, 0).unwrap().unwrap().0, original_flag);
                    unchanged_free_captures += 1;
                }
            }
            for lowered in context.local_origins(&definition.id).unwrap().keys() {
                let Ok(call) = context.checked_primitive_call(&definition.id, *lowered) else { continue };
                let index = match call.operation() {
                    PrimOp::Conc(ConcOp::WithScope) => 0,
                    PrimOp::Conc(ConcOp::Spawn) => 1,
                    PrimOp::Conc(ConcOp::JoinN(1)) => 2,
                    other => panic!("unexpected copied builtin: {other:?}"),
                };
                counts[index] += 1;
                for (slot, original) in call.call.parameters.iter().enumerate() {
                    assert!(argument_origins.insert(*original), "copied calls cannot reuse parameter identities");
                    assert!(std::ptr::eq(call.parameter_type(slot).unwrap(), &checked.locals[original]));
                }
                if index == 0 { results.push(context.unifier().zonk(call.return_type().unwrap())); }
            }
        }
        assert_eq!(counts, [2, 2, 2]);
        assert_eq!(closure_count, 6);
        assert_eq!(unchanged_free_captures, 2);
        let payloads: Vec<_> = results.iter().map(|result| match result {
            Ty::Adt(_, arguments) => arguments.last().unwrap(),
            _ => panic!("copied checked scope result did not retain Result"),
        }).collect();
        assert!(payloads.contains(&&Ty::Bool));
        assert!(payloads.contains(&&Ty::Prim(crate::types::Scalar::U8)));
    }

    #[test]
    fn actual_ordinary_calls_keep_distinct_same_representation_instantiations() {
        let mut checked = checked_source(
            "module Main where\n  keep :: forall a. a -> a\n  keep value = value\n  other :: forall a. a -> a\n  other value = value\n  run :: Nat -> Int -> (Nat, Int)\n  run n i = (keep n, keep i)\n");
        let context = checked.context();
        let unit = GlobalId("Main.run".into());
        let mut results = Vec::new();
        let mut site = None;
        for lowered in context.local_origins(&unit).unwrap().keys() {
            let Ok(call) = context.checked_ordinary_call(&unit, *lowered) else { continue };
            assert!(matches!(call.target(), OrdinaryCallTarget::Global(id) if id.0 == "Main.keep"));
            call.require_callee(&GlobalId("Main.keep".into())).unwrap();
            assert!(call.require_callee(&GlobalId("Main.other".into())).is_err());
            site = Some((*lowered, call.original_callee()));
            assert_eq!(call.runtime_arity(), 1);
            assert_eq!(call.implicit_prefix(), 0);
            let ty = context.unifier().zonk(call.parameter_type(0).unwrap());
            assert_eq!(context.unifier().zonk(call.return_type().unwrap()), ty);
            let Ty::Fun(domain, _, _, codomain) = context.unifier().zonk(call.callee_type().unwrap()) else {
                panic!("actual instantiated callee is not an arrow");
            };
            assert_eq!(*domain, ty);
            assert_eq!(*codomain, ty);
            assert!(std::ptr::eq(call.parameter_type(0).unwrap(),
                &checked.locals[&call.original_arguments()[0]]));
            assert!(call.parameter_type(1).is_err());
            results.push(ty);
        }
        assert_eq!(results.len(), 2);
        assert!(results.contains(&Ty::Nat));
        assert!(results.contains(&Ty::Int));
        assert_eq!(context.definition(&unit).unwrap().repr.params, [Class::TObj, Class::TObj]);
        assert!(context.checked_ordinary_call(&GlobalId("Main.other".into()), LocalId(0)).is_err());
        assert!(context.checked_ordinary_call(&unit, LocalId(usize::MAX)).is_err());
        let original = SourcePrimitiveCall::ordinary(LocalId(10),
            OrdinaryCallTarget::SelectedMethod { dictionary: LocalId(11), slot: 1 },
            0, vec![LocalId(12)]);
        let mut rename = HashMap::from([(LocalId(10), LocalId(20)), (LocalId(12), LocalId(22))]);
        assert!(original.renamed(&rename).is_none());
        rename.insert(LocalId(11), LocalId(21));
        assert!(original.renamed(&rename).is_some());
        rename.remove(&LocalId(10));
        assert!(original.renamed(&rename).is_none());
        let (result, callee) = site.unwrap();
        drop(context);
        let Projection::Equation(map) = &mut checked.functions.get_mut(&unit).unwrap().projection else {
            unreachable!();
        };
        map.locals.retain(|_, original| *original != callee);
        assert!(checked.context().checked_ordinary_call(&unit, result).is_err(),
            "an incomplete real call lowering map must fail closed");
    }

    #[test]
    fn actual_ordinary_selected_methods_retain_dictionary_and_slot() {
        let checked = checked_source(
            "module Main where\n  signature Echo a where\n    echo :: a -> a\n  implicit instance EchoNat :: Echo Nat where\n    echo n = n\n  run :: Nat -> Nat\n  run n = echo n\n");
        let context = checked.context();
        let unit = GlobalId("Main.run".into());
        let calls: Vec<_> = context.local_origins(&unit).unwrap().keys().filter_map(|lowered|
            context.checked_ordinary_call(&unit, *lowered).ok()).collect();
        assert_eq!(calls.len(), 1);
        let call = &calls[0];
        assert!(matches!(call.target(), OrdinaryCallTarget::SelectedMethod { slot: 0, .. }));
        let selected = call.selected_method().expect("real selected dictionary method");
        assert!(call.selected_dictionary().is_some());
        call.require_callee(selected).unwrap();
        assert!(call.require_callee(&GlobalId("Main.run".into())).is_err());
        assert_eq!(context.unifier().zonk(call.parameter_type(0).unwrap()), Ty::Nat);
        assert_eq!(context.unifier().zonk(call.return_type().unwrap()), Ty::Nat);
        assert!(context.checked_primitive_call(&unit,
            *context.local_origins(&unit).unwrap().iter().find(|(_, original)|
                **original == call.original_result()).unwrap().0).is_err());
    }

    #[test]
    fn actual_ordinary_generic_copies_retain_their_own_instantiated_gamma() {
        let checked = checked_source(
            "module Main where\n  keep :: forall a. a -> a\n  keep value = value\n  run :: Nat -> Int -> (Nat, Int)\n  run n i = let local value = keep value in (local n, local i)\n");
        let context = checked.context();
        let owner = GlobalId("Main.run".into());
        let mut actuals = Vec::new();
        for definition in context.program().fns.iter().filter(|definition|
            context.declaration_owner(&definition.id).ok() == Some(&owner)) {
            for result in context.local_origins(&definition.id).unwrap().keys() {
                let Ok(call) = context.checked_ordinary_call(&definition.id, *result) else { continue };
                if call.require_callee(&GlobalId("Main.keep".into())).is_err() { continue; }
                let parameter = context.unifier().zonk(call.parameter_type(0).unwrap());
                assert_eq!(parameter, context.unifier().zonk(call.return_type().unwrap()));
                actuals.push((call.original_callee(), parameter));
            }
        }
        assert_eq!(actuals.len(), 2);
        assert_ne!(actuals[0].0, actuals[1].0);
        assert!(actuals.iter().any(|(_, ty)| *ty == Ty::Nat));
        assert!(actuals.iter().any(|(_, ty)| *ty == Ty::Int));
    }

    #[test]
    fn actual_ordinary_do_bind_transports_the_successfully_checked_task_type() {
        let checked = checked_source(
            "module Main where\n  import Data.Machine\n  work :: forall r. using (io :: Io r, seq :: DirectSequencing) => Unit ->{Async r, Cancel r, Diverge} Result LoadError U32\n  work _ = withScope $ \\scope -> do\n    task <- spawn scope (\\() -> Ok 7)\n    joinAllOrCancel scope task\n");
        let context = checked.context();
        let owner = GlobalId("Main.work".into());
        let mut transports = 0;
        let mut header_sites = Vec::new();
        for definition in context.program().fns.iter().filter(|definition|
            context.declaration_owner(&definition.id).ok() == Some(&owner)) {
            for result in context.local_origins(&definition.id).unwrap().keys() {
                let Ok(call) = context.checked_ordinary_call(&definition.id, *result) else { continue };
                let Ok(parameter) = call.parameter_type(0) else { continue };
                let parameter = context.unifier().zonk(parameter);
                if !matches!(&parameter, Ty::Adt(name, _) if name == "Task") { continue; }
                assert!(
                    matches!(call.target(), OrdinaryCallTarget::SelectedMethod { slot: 1, .. }),
                    "real selected sequencing method"
                );
                assert!(
                    call.selected_method().is_none(),
                    "abstract using provider has no fixed instance"
                );
                let Ty::Fun(domain, _, _, _) = context.unifier().zonk(call.callee_type().unwrap()) else {
                    panic!("actual sequencing callee is not callable");
                };
                assert_eq!(*domain, parameter);
                assert_eq!(call.runtime_arity(), 2);
                assert_eq!(call.implicit_prefix(), 0);
                let creator = call.canonical_argument_origin(1).unwrap();
                let continuations: Vec<_> = context.program().fns.iter().filter(|worker|
                    checked.functions.get(&worker.id).and_then(|source| source.closure_original) == Some(creator)).collect();
                assert_eq!(continuations.len(), 1, "actual retained argument must identify its real named lambda");
                let continuation = continuations[0].id.clone();
                assert!(context.unifier().conv_eq(call.parameter_type(1).unwrap(),
                    context.checked_closure_type(&continuation).unwrap()));
                transports += 1;
                header_sites.push((definition.id.clone(), *result, parameter, continuation, creator));
            }
        }
        assert_eq!(transports, 1, "actual do producer must retain the Task instantiation");
        let (_program, header) = checked.into_production_parts();
        for (unit, result, parameter, continuation, creator) in header_sites {
            let call = checked_ordinary_call(&header.functions, &header.locals, &unit, result).unwrap();
            assert!(matches!(call.target(), OrdinaryCallTarget::SelectedMethod { slot: 1, .. }));
            assert_eq!(header.unifier().zonk(call.parameter_type(0).unwrap()), parameter);
            assert_eq!(call.canonical_argument_origin(1).unwrap(), creator);
            assert_eq!(header.functions[&continuation].closure_original, Some(creator));
            assert!(header.unifier().conv_eq(call.parameter_type(1).unwrap(),
                header.checked_closure_type(&continuation).unwrap()));
            assert!(call.require_callee(&GlobalId("Main.work".into())).is_err());
        }
    }

    #[test]
    fn actual_ordinary_using_arguments_keep_the_real_runtime_prefix_and_gamma() {
        let checked = checked_source(
            "module Main where\n  keep :: forall r a. using (io :: Io r) => a ->{IO r} a\n  keep value = value\n  run :: forall r. using (io :: Io r) => Nat ->{IO r} Nat\n  run n = keep n\n");
        let context = checked.context();
        let unit = GlobalId("Main.run".into());
        let calls: Vec<_> = context.local_origins(&unit).unwrap().keys().filter_map(|result|
            context.checked_ordinary_call(&unit, *result).ok()).collect();
        assert_eq!(calls.len(), 1);
        let call = &calls[0];
        call.require_callee(&GlobalId("Main.keep".into())).unwrap();
        assert_eq!(call.runtime_arity(), 2);
        assert_eq!(call.implicit_prefix(), 1);
        assert!(matches!(&context.unifier().zonk(call.parameter_type(0).unwrap()),
            Ty::Adt(name, _) if name == "Io"));
        assert_eq!(context.unifier().zonk(call.parameter_type(1).unwrap()), Ty::Nat);
        assert_eq!(context.unifier().zonk(call.return_type().unwrap()), Ty::Nat);
    }

    #[test]
    fn actual_ordinary_io_and_cancel_calls_retain_registered_builtin_occurrences() {
        use crate::core::{ConcOp, PrimOp};
        let checked = checked_source(
            "module Main where\n  import Data.Machine\n  work :: forall r. using (io :: Io r) => Unit ->{Async r, Cancel r, Diverge, IO r} Result LoadError (U32, U32)\n  work _ = withScope (\\scope -> joinAllOrCancel scope (spawn scope (\\() -> Err (LoadError 2))) (spawn scope (\\() -> case ioSleep 0 of\n    _ -> if pollCancel () then Ok (0 :: U32) else Ok (1 :: U32))))\n");
        let context = checked.context();
        let owner = GlobalId("Main.work".into());
        let mut counts = [0; 2];
        let mut sites = Vec::new();
        for definition in context.program().fns.iter().filter(|definition|
            context.declaration_owner(&definition.id).ok() == Some(&owner)) {
            for result in context.local_origins(&definition.id).unwrap().keys() {
                let Ok(call) = context.checked_primitive_call(&definition.id, *result) else { continue };
                let index = match call.operation() {
                    PrimOp::Conc(ConcOp::IoSleep) => 0,
                    PrimOp::Conc(ConcOp::PollCancel) => 1,
                    _ => continue,
                };
                assert_eq!(call.declaration().primitive(), Some(call.operation()));
                let parameters = (0..call.runtime_arity()).map(|slot|
                    context.unifier().zonk(call.parameter_type(slot).unwrap())).collect::<Vec<_>>();
                assert!(!parameters.is_empty());
                assert_eq!(context.unifier().zonk(call.return_type().unwrap()),
                    if index == 0 { Ty::Unit } else { Ty::Bool });
                sites.push((definition.id.clone(), *result, call.operation(), parameters));
                counts[index] += 1;
            }
        }
        assert_eq!(counts, [1, 1]);
        let (_program, header) = checked.into_production_parts();
        for (unit, result, operation, parameters) in sites {
            let call = header.checked_primitive_call(&unit, result).unwrap();
            assert_eq!(call.operation(), operation);
            for (slot, parameter) in parameters.into_iter().enumerate() {
                assert_eq!(header.unifier().zonk(call.parameter_type(slot).unwrap()), parameter);
            }
        }
        let deferred = SourcePrimitiveCall::deferred_builtin(("<builtin>".into(), "untrusted-spelling".into()),
            PrimOp::Conc(ConcOp::IoSleep), vec![LocalId(10), LocalId(11)]);
        assert!(deferred.renamed(&HashMap::from([(LocalId(10), LocalId(20))])).is_none());
    }

    #[test]
    fn actual_ordinary_partial_arguments_preserve_real_var_aliases_and_typed_gamma() {
        let checked = checked_source(
            "module Main where\n  import Data.Machine\n  choose :: Bool -> Unit -> U32\n  choose first _ = if first then 7 else 9\n  claim :: Bool -> Bool -> U32\n  claim first other = let alias = first in let next = choose alias in next ()\n");
        let context = checked.context();
        let unit = GlobalId("Main.claim".into());
        let first = context.source_parameter(&unit, 0).unwrap().unwrap().0;
        let other = context.source_parameter(&unit, 1).unwrap().unwrap().0;
        let (result, argument) = context.local_origins(&unit).unwrap().keys().find_map(|result| {
            let call = context.checked_ordinary_call(&unit, *result).ok()?;
            call.require_callee(&GlobalId("Main.choose".into())).ok()?;
            assert_ne!(call.original_arguments()[0], first);
            assert_eq!(call.canonical_argument_origin(0).unwrap(), first);
            assert_ne!(call.canonical_argument_origin(0).unwrap(), other);
            assert!(std::ptr::eq(call.parameter_type(0).unwrap(),
                &checked.locals[&call.original_arguments()[0]]));
            Some((*result, call.original_arguments()[0]))
        }).expect("actual partial choose call");
        let actual_alias = *context.local_origins(&unit).unwrap().iter().find(|(_, original)|
            **original == argument).unwrap().0;
        let first_lowered = *context.local_origins(&unit).unwrap().iter().find(|(_, original)|
            **original == first).unwrap().0;
        let (_program, mut header) = checked.into_production_parts();
        assert_eq!(header.checked_local_value_origin(&unit, actual_alias).unwrap(), first);
        assert_eq!(header.checked_local_value_origin(&unit, first_lowered).unwrap(), first);
        let call = checked_ordinary_call(&header.functions, &header.locals, &unit, result).unwrap();
        assert_eq!(call.canonical_argument_origin(0).unwrap(), first);
        assert!(header.unifier().conv_eq(header.checked_local_type(&unit, first_lowered).unwrap(),
            call.parameter_type(0).unwrap()));
        header.functions.get_mut(&unit).unwrap().type_aliases.insert(first, argument);
        let call = checked_ordinary_call(&header.functions, &header.locals, &unit, result).unwrap();
        assert!(call.canonical_argument_origin(0).is_err(), "cycles cannot establish value identity");
        assert!(header.checked_local_value_origin(&unit, actual_alias).is_err());
    }
}
