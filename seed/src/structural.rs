//! Structural certificates read from the retained, checked native program.
//!
//! The document uses Cinch.StructuralDocument's structural-function-v1 algebra
//! and Cinch.Type's carrier trees. It is not a source transport or an executable
//! authority: checking always reconstructs the body and its entire dependency
//! closure from the same borrowed checked context. There is deliberately no
//! second structural evaluator here.
use crate::core::{CAlt, CPat, Core, FnDef, GlobalId, JoinId, LocalId};
use crate::source_carriers::CheckedCoreAssertionContext;
use crate::types::{Scheme, Ty};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

type Result<T, E = String> = std::result::Result<T, E>;

/// The private constructor binds evidence to the exact source, ABI and target.
/// A detached document cannot be converted into this handle without re-reading
/// that context. Neither source bodies nor declaration tables are copied.
pub struct CheckedStructuralCertificate<'a> {
    context: &'a CheckedCoreAssertionContext<'a>,
    definition: &'a FnDef,
    scheme: &'a Scheme,
    document: Value,
    recursive_calls: usize,
}
impl<'a> CheckedStructuralCertificate<'a> {
    pub fn context(&self) -> &'a CheckedCoreAssertionContext<'a> { self.context }
    pub fn definition(&self) -> &'a FnDef { self.definition }
    pub fn scheme(&self) -> &'a Scheme { self.scheme }
    pub fn document(&self) -> &Value { &self.document }
    /// Number of independently checked strict-descent calls in the closure.
    pub fn recursive_calls(&self) -> usize { self.recursive_calls }
}

/// Derive a certificate for an actual checked structural definition. Recursive
/// calls must decrease a list tail, retaining every original argument/product
/// path; calls to other functions recursively certify their actual bodies.
pub fn derive_checked_structural<'a>(
    context: &'a CheckedCoreAssertionContext<'a>, identity: &GlobalId,
) -> Result<CheckedStructuralCertificate<'a>> {
    let mut visiting = Vec::new();
    let (document, recursive_calls) = derive(context, identity, &mut visiting)?;
    Ok(CheckedStructuralCertificate { context, definition: context.definition(identity)?,
        scheme: context.scheme(identity)?, document, recursive_calls })
}

/// Decode/check a portable claim only against the independently reconstructed
/// actual body and closure. Exact comparison checks all tags, arities, carriers,
/// binder and defining identities, numeric values and dependency documents;
/// malformed JSON trees and well-typed but tampered claims both fail closed.
pub fn check_checked_structural<'a>(
    context: &'a CheckedCoreAssertionContext<'a>, identity: &GlobalId, document: &Value,
) -> Result<CheckedStructuralCertificate<'a>> {
    let checked = derive_checked_structural(context, identity)?;
    if checked.document != *document {
        return Err("structural certificate differs from the actual checked body or dependency closure".into());
    }
    Ok(checked)
}

// A product retains a path for EACH component, not a single guessed size.
// List heads have no descent provenance: only the tail is a proper sublist.
#[derive(crate::StackClone, Debug)]
enum Origin {
    Argument { column: usize, path: Vec<usize>, tails: usize },
    Product(Vec<Origin>),
    Unknown,
}
impl Origin {
    fn project(&self, slot: usize) -> Self {
        match self {
            Self::Argument { column, path, tails } => {
                let mut path = path.clone(); path.push(slot);
                Self::Argument { column: *column, path, tails: *tails }
            }
            Self::Product(fields) => fields.get(slot).cloned().unwrap_or(Self::Unknown),
            Self::Unknown => Self::Unknown,
        }
    }
    fn tail(&self) -> Self {
        match self {
            Self::Argument { column, path, tails } => Self::Argument {
                column: *column, path: path.clone(), tails: tails + 1 },
            _ => Self::Unknown,
        }
    }
    // Returns whether at least one leaf is strictly smaller, requiring ALL
    // leaves to have their corresponding original column and tuple path.
    #[crate::grows_stack]
    fn descent(&self, column: usize, path: &mut Vec<usize>) -> Option<bool> {
        match self {
            Self::Argument { column: actual, path: actual_path, tails }
                if *actual == column && actual_path == path => Some(*tails > 0),
            Self::Product(fields) if !fields.is_empty() => {
                let mut strict = false;
                for (slot, field) in fields.iter().enumerate() {
                    path.push(slot);
                    let descent = field.descent(column, path);
                    path.pop();
                    strict |= descent?;
                }
                Some(strict)
            }
            _ => None,
        }
    }
}
struct Reading { document: Value, ty: Ty, origin: Origin }
struct Local { id: LocalId, ty: Ty, origin: Origin }
struct Join<'a> { id: JoinId, params: &'a [(LocalId, crate::repr::Class)], body: &'a Core }
struct Signature { parameters: Vec<Ty>, result: Ty }
struct Reader<'a, 'b> {
    context: &'a CheckedCoreAssertionContext<'a>,
    identity: &'b GlobalId,
    type_parameters: &'b [String],
    dependencies: Vec<GlobalId>,
    recursive_calls: usize,
}

fn signature(context: &CheckedCoreAssertionContext<'_>, identity: &GlobalId) -> Result<Signature> {
    let definition = context.definition(identity)?;
    let scheme = context.scheme(identity)?;
    if definition.prim.is_some() || definition.ctor.is_some() || definition.meta.prim_body
        || !scheme.ctx.is_empty() || !scheme.obligs.is_empty() || !scheme.idx_params.is_empty()
        || !scheme.con_params.is_empty() || !scheme.val_params.is_empty()
        || !scheme.prop_params.is_empty() || !scheme.row_params.is_empty()
        || !scheme.region_params.is_empty() || !scheme.evidence_params.is_empty() {
        return Err("structural definition needs an ordinary checked pure value scheme".into());
    }
    let openings = context.type_parameters(identity)?;
    if openings.len() != scheme.params.len() || openings.len() != definition.repr.tparams {
        return Err("structural definition has a different actual type-parameter telescope".into());
    }
    let substitution = scheme.params.iter().zip(openings).map(|(declared, opened)|
        (declared.clone(), Ty::Param(opened.as_str().into()))).collect::<BTreeMap<_, _>>();
    let mut ty = &scheme.ty;
    let mut parameters = Vec::with_capacity(definition.arity());
    for slot in 0..definition.arity() {
        let Ty::Fun(domain, _, effect, result) = ty else {
            return Err("structural scheme does not match its exact runtime telescope".into());
        };
        if !effect.is_pure() { return Err("structural scheme has an effectful arrow".into()); }
        let actual = context.unifier().zonk(context.parameter_type(identity, slot)?);
        if actual != substitute(&context.unifier().zonk(domain), &substitution) {
            return Err("structural parameter differs from its original checked scheme opening".into());
        }
        carrier(&actual, openings)?;
        parameters.push(actual); ty = result;
    }
    let result = substitute(&context.unifier().zonk(context.return_type(identity)?), &substitution);
    if result != substitute(&context.unifier().zonk(ty), &substitution) {
        return Err("structural result stage differs from its original checked scheme opening".into());
    }
    // Returned functions/erased later stages cannot be silently flattened.
    carrier(&result, openings)?;
    Ok(Signature { parameters, result })
}
#[crate::grows_stack]
fn derive<'a>(context: &'a CheckedCoreAssertionContext<'a>, identity: &GlobalId,
    visiting: &mut Vec<GlobalId>) -> Result<(Value, usize)> {
    if visiting.contains(identity) { return Err("structural mutual recursion has no joint descent certificate".into()); }
    let definition = context.definition(identity)?;
    let signature = signature(context, identity)?;
    visiting.push(identity.clone());
    let type_parameters = context.type_parameters(identity)?;
    let mut reader = Reader { context, identity, type_parameters,
        dependencies: Vec::new(), recursive_calls: 0 };
    // Native lowering numbers function parameters densely, in runtime ABI order.
    let mut locals = signature.parameters.iter().enumerate().map(|(slot, ty)| Local {
        id: LocalId(slot), ty: ty.clone(), origin: Origin::Argument { column: slot, path: Vec::new(), tails: 0 },
    }).collect::<Vec<_>>();
    let body = reader.read(&definition.body, Some(&signature.result), &mut locals, &mut Vec::new())?;
    let patterns = signature.parameters.iter().enumerate().map(|(slot, ty)|
        Ok(json!(["bind", slot, carrier(ty, type_parameters)?])))
        .collect::<Result<Vec<_>>>()?;
    let mut dependencies = Vec::with_capacity(reader.dependencies.len());
    let mut recursive_calls = reader.recursive_calls;
    for dependency in &reader.dependencies {
        let (document, calls) = derive(context, dependency, visiting)?;
        dependencies.push(document); recursive_calls += calls;
    }
    visiting.pop();
    Ok((json!(["structural-function-v1", identity.0,
        (0..type_parameters.len()).collect::<Vec<_>>(),
        signature.parameters.iter().map(|ty| carrier(ty, type_parameters)).collect::<Result<Vec<_>>>()?,
        carrier(&signature.result, type_parameters)?, [[patterns, body.document]], dependencies]), recursive_calls))
}

// Only the existing Cinch.Type carrier-tree grammar is emitted, including the
// full tuple carrier and its ordered arg/end spine. No nominal Obj inference.
fn spine(fields: impl DoubleEndedIterator<Item = Value>) -> Value {
    fields.rfold(json!("end"), |tail, field| json!(["arg", field, tail]))
}
#[crate::grows_stack]
fn carrier(ty: &Ty, parameters: &[String]) -> Result<Value> {
    match ty {
        Ty::Nat => Ok(json!(["con", "Nat", "Type"])),
        Ty::Int => Ok(json!(["con", "Int", "Type"])),
        Ty::Bool => Ok(json!(["con", "Bool", "Type"])),
        Ty::Unit => Ok(json!(["con", "Unit", "Type"])),
        Ty::Bytes => Ok(json!(["con", "Bytes", "Type"])),
        Ty::Prim(scalar) => Ok(json!(["con", scalar.name(), "Type"])),
        Ty::Param(name) => {
            let slot = parameters.iter().position(|parameter| parameter.as_str() == &**name)
                .ok_or("structural carrier contains a foreign type binder")?;
            Ok(json!(["rigid", slot, &**name, 0, "Type"]))
        }
        Ty::Tuple(fields) if fields.len() >= 2 => {
            let fields = fields.iter().map(|ty| carrier(ty, parameters)).collect::<Result<Vec<_>>>()?;
            Ok(json!(["tuple", spine(fields.into_iter())]))
        }
        Ty::Adt(name, arguments) => {
            let mut kind = json!("Type");
            for _ in arguments { kind = json!(["kind-fun", "Type", kind]); }
            let mut value = json!(["con", &**name, kind]);
            for argument in arguments { value = json!(["app", value, carrier(argument, parameters)?]); }
            Ok(value)
        }
        _ => Err("structural carrier is not a closed first-order checked value type".into()),
    }
}
#[crate::grows_stack]
fn substitute(ty: &Ty, substitution: &BTreeMap<String, Ty>) -> Ty {
    match ty {
        Ty::Param(name) => substitution.get(&name.to_string()).cloned().unwrap_or_else(|| ty.clone()),
        Ty::Tuple(fields) => Ty::Tuple(fields.iter().map(|ty| substitute(ty, substitution)).collect()),
        Ty::Adt(name, arguments) => Ty::Adt(name.clone(), arguments.iter().map(|ty| substitute(ty, substitution)).collect()),
        _ => ty.clone(),
    }
}
#[crate::grows_stack]
fn match_type(template: &Ty, actual: &Ty, parameters: &[String], substitution: &mut BTreeMap<String, Ty>) -> Result<()> {
    match (template, actual) {
        (Ty::Param(name), _) if parameters.iter().any(|parameter| parameter.as_str() == &**name) => {
            if let Some(previous) = substitution.get(&name.to_string()) {
                if previous != actual { return Err("structural call has inconsistent checked type actuals".into()); }
            } else { substitution.insert(name.to_string(), actual.clone()); }
        }
        (Ty::Tuple(first), Ty::Tuple(second)) if first.len() == second.len() => {
            for (template, actual) in first.iter().zip(second) { match_type(template, actual, parameters, substitution)?; }
        }
        (Ty::Adt(first, arguments), Ty::Adt(second, actuals)) if first == second && arguments.len() == actuals.len() => {
            for (template, actual) in arguments.iter().zip(actuals) { match_type(template, actual, parameters, substitution)?; }
        }
        _ if template == actual => {}
        _ => return Err("structural expression carrier differs from its checked telescope".into()),
    }
    Ok(())
}
#[crate::grows_stack]
fn fully_specialized(ty: &Ty, parameters: &[String], substitution: &BTreeMap<String, Ty>) -> bool {
    match ty {
        Ty::Param(name) => !parameters.iter().any(|parameter| parameter.as_str() == &**name)
            || substitution.contains_key(&name.to_string()),
        Ty::Tuple(fields) | Ty::Adt(_, fields) => fields.iter().all(|ty| fully_specialized(ty, parameters, substitution)),
        _ => true,
    }
}
fn list_element(ty: &Ty) -> Option<&Ty> {
    match ty { Ty::Adt(name, fields) if &**name == crate::known::LIST && fields.len() == 1 => Some(&fields[0]), _ => None }
}

impl<'a> Reader<'a, '_> {
    fn finish(&self, document: Value, ty: Ty, origin: Origin, expected: Option<&Ty>) -> Result<Reading> {
        if expected.is_some_and(|expected| *expected != ty) {
            return Err("structural body does not return its actual checked carrier".into());
        }
        carrier(&ty, self.type_parameters)?;
        Ok(Reading { document, ty, origin })
    }
    fn tuple_abi(&self, arity: usize) -> Result<()> {
        let identity = GlobalId(format!("Tuple.{arity}").into());
        let mut definitions = self.context.program().fns.iter().filter(|definition| definition.id == identity);
        let definition = definitions.next().ok_or("structural tuple has no actual generated constructor")?;
        if definitions.next().is_some() || arity < 2 || definition.ctor != Some((0, arity))
            || definition.arity() != arity || definition.prim.is_some()
            || definition.repr.tparams != arity || definition.repr.params != crate::repr::identity(arity)
            || definition.repr.fields != crate::repr::identity(arity) {
            return Err("structural tuple constructor differs from its full checked ABI".into());
        }
        Ok(())
    }
    fn list_constructors(&self, ty: &Ty) -> Result<[(GlobalId, usize); 2]> {
        let element = list_element(ty).ok_or("structural list has a different actual carrier")?;
        let datatype = self.context.datatype(crate::known::LIST)?;
        if datatype.constructors().len() != 2 || datatype.record_fields().is_some() {
            return Err("structural List declaration is not the actual two-constructor family".into());
        }
        let mut nil = None; let mut cons = None;
        for (name, tag) in datatype.constructors() {
            let identity = GlobalId(format!("data/core.{name}").into());
            let constructor = self.context.constructor(&identity)?;
            let definition = constructor.definition();
            let scheme = constructor.scheme();
            if constructor.field_erasure().iter().any(|erased| *erased) || scheme.params.len() != 1 {
                return Err("structural list constructor has erased or nonuniform fields".into());
            }
            let mut result = &scheme.ty;
            let mut domains = Vec::new();
            while let Ty::Fun(domain, _, effect, codomain) = result {
                if !effect.is_pure() { return Err("structural constructor has effects".into()); }
                domains.push(&**domain); result = codomain;
            }
            let mut substitution = BTreeMap::new();
            match_type(result, ty, &scheme.params, &mut substitution)?;
            if definition.ctor == Some((*tag, 0)) && domains.is_empty() {
                if nil.replace((identity, *tag)).is_some() { return Err("duplicate structural nil constructor".into()); }
            } else if definition.ctor == Some((*tag, 2)) && domains.len() == 2
                && substitute(constructor.runtime_field_type(0).map_err(|error| error.to_string())?, &substitution) == *element
                && substitute(constructor.runtime_field_type(1).map_err(|error| error.to_string())?, &substitution) == *ty {
                if cons.replace((identity, *tag)).is_some() { return Err("duplicate structural cons constructor".into()); }
            } else { return Err("actual List constructor does not have the nil/cons checked fields".into()); }
        }
        Ok([nil.ok_or("actual List has no empty constructor")?, cons.ok_or("actual List has no cons constructor")?])
    }
    #[crate::grows_stack]
    fn read<'c>(&mut self, term: &'c Core, expected: Option<&Ty>, locals: &mut Vec<Local>, joins: &mut Vec<Join<'c>>) -> Result<Reading> {
        match term {
            Core::Var(id) => {
                let local = locals.iter().rev().find(|local| local.id == *id).ok_or("structural body references an unbound actual local")?;
                self.finish(json!(["local", id.0]), local.ty.clone(), local.origin.clone(), expected)
            }
            Core::ConstBig { nat, digits } => {
                if *nat && digits.starts_with('-') { return Err("negative checked Nat literal".into()); }
                let number = digits.parse::<serde_json::Number>()
                    .map_err(|_| "checked mathematical literal is not a canonical structural JSON integer")?;
                let ty = if *nat { Ty::Nat } else { Ty::Int };
                self.finish(json!(["number", carrier(&ty, self.type_parameters)?, number]), ty, Origin::Unknown, expected)
            }
            Core::Int(value) => {
                let ty = expected.ok_or("raw native word lacks an exact structural source carrier")?;
                let word_size = self.context.target().ok_or("structural scalar literal lacks its checked target profile")?.word_size;
                let number = match ty {
                    Ty::Prim(scalar) if scalar.is_int_like() && !scalar.is_signed() && scalar.width_for(word_size) == 64 => json!(*value as u64),
                    Ty::Prim(scalar) if scalar.is_int_like() && scalar.width_for(word_size) <= 64 => {
                        let width = scalar.width_for(word_size);
                        let valid = if scalar.is_signed() { let bound = 1i128 << (width - 1); (-bound..bound).contains(&(*value as i128)) }
                            else { *value >= 0 && (*value as u128) < (1u128 << width) };
                        if !valid { return Err("raw structural number is outside its actual carrier".into()); }
                        json!(value)
                    }
                    _ => return Err("raw native number cannot stand for this structural carrier".into()),
                };
                self.finish(json!(["number", carrier(ty, self.type_parameters)?, number]), ty.clone(), Origin::Unknown, expected)
            }
            Core::Wide(value) => {
                let ty = expected.ok_or("wide native word lacks its exact structural source carrier")?;
                let digits = match ty {
                    Ty::Prim(crate::types::Scalar::U128) => value.to_string(),
                    Ty::Prim(crate::types::Scalar::I128) => (**value as i128).to_string(),
                    _ => return Err("wide native number cannot stand for this structural carrier".into()),
                };
                let number = digits.parse::<serde_json::Number>()
                    .map_err(|_| "wide checked literal is not an exact structural JSON integer")?;
                self.finish(json!(["number", carrier(ty, self.type_parameters)?, number]), ty.clone(), Origin::Unknown, expected)
            }
            Core::Global(identity, _) => self.call(identity, &[], expected, locals, joins),
            Core::Ctor(identity, _) => self.construct(identity, &[], expected, locals, joins),
            Core::App(head, arguments) => match &**head {
                Core::Global(identity, _) => self.call(identity, arguments, expected, locals, joins),
                Core::Ctor(identity, _) => self.construct(identity, arguments, expected, locals, joins),
                _ => Err("structural application is not an actual direct checked function or constructor".into()),
            },
            Core::Let(id, _, rhs, body) => {
                let source_ty = self.context.unifier().zonk(self.context.local_type(self.identity, *id)?);
                let rhs = self.read(rhs, Some(&source_ty), locals, joins)?;
                if locals.iter().any(|local| local.id == *id) { return Err("structural let rebinds an actual local".into()); }
                locals.push(Local { id: *id, ty: rhs.ty, origin: rhs.origin });
                let body = self.read(body, expected, locals, joins)?;
                locals.pop();
                self.finish(json!(["let", id.0, rhs.document, body.document]), body.ty, body.origin, expected)
            }
            Core::Proj(value, field) if field.access.is_none() && !field.mutable => {
                let value = self.read(value, None, locals, joins)?;
                let Ty::Tuple(fields) = &value.ty else { return Err("structural projection is not a full checked tuple".into()); };
                let ty = fields.get(field.slot).ok_or("structural tuple projection is out of bounds")?.clone();
                let origin = value.origin.project(field.slot);
                self.finish(json!(["project", field.slot, value.document]), ty, origin, expected)
            }
            Core::Case { scrut, alts } => self.case(scrut, alts, expected, locals, joins),
            Core::Join { id, params, body, rest } => {
                if joins.iter().any(|join| join.id == *id) { return Err("structural join identity is not unique".into()); }
                joins.push(Join { id: *id, params, body });
                let result = self.read(rest, expected, locals, joins);
                joins.pop(); result
            }
            Core::Jump { id, args } => {
                let position = joins.iter().rposition(|join| join.id == *id).ok_or("structural jump has no enclosing actual join")?;
                let Join { params, body, .. } = joins[position];
                if params.len() != args.len() { return Err("structural jump differs from its actual join arity".into()); }
                // Evaluate every RHS in the caller's scope, once, BEFORE any
                // join formal is bound. This is strict substitution, not an
                // evaluator which duplicates opaque function results.
                let values = args.iter().zip(params).map(|(arg, (id, _))| {
                    let ty = self.context.unifier().zonk(self.context.local_type(self.identity, *id)?);
                    self.read(arg, Some(&ty), locals, joins)
                }).collect::<Result<Vec<_>>>()?;
                let before = locals.len();
                for ((id, _), value) in params.iter().zip(&values) {
                    if locals.iter().any(|local| local.id == *id) { return Err("structural join formal aliases an actual local".into()); }
                    locals.push(Local { id: *id, ty: value.ty.clone(), origin: value.origin.clone() });
                }
                // The target is not in scope in its own body; no cyclic join
                // can evade the source function's strict descent obligation.
                let mut scope = joins.drain(position..).collect::<Vec<_>>();
                let mut result = self.read(body, expected, locals, joins)?;
                joins.append(&mut scope); locals.truncate(before);
                for ((id, _), value) in params.iter().zip(values).rev() {
                    result.document = json!(["let", id.0, value.document, result.document]);
                }
                Ok(result)
            }
            _ => Err("actual checked body contains an operation outside the structural algebra".into()),
        }
    }
    #[crate::grows_stack]
    fn call<'c>(&mut self, identity: &GlobalId, arguments: &'c [Core], expected: Option<&Ty>, locals: &mut Vec<Local>, joins: &mut Vec<Join<'c>>) -> Result<Reading> {
        let signature = signature(self.context, identity)?;
        if arguments.len() != signature.parameters.len() { return Err("structural call differs from the actual runtime arity".into()); }
        let parameters = self.context.type_parameters(identity)?;
        let mut substitution = BTreeMap::new();
        if let Some(expected) = expected { match_type(&signature.result, expected, parameters, &mut substitution)?; }
        let mut values = Vec::with_capacity(arguments.len());
        for (argument, domain) in arguments.iter().zip(&signature.parameters) {
            let hint = fully_specialized(domain, parameters, &substitution).then(|| substitute(domain, &substitution));
            let value = self.read(argument, hint.as_ref(), locals, joins)?;
            match_type(domain, &value.ty, parameters, &mut substitution)?;
            values.push(value);
        }
        let actuals = parameters.iter().map(|parameter| {
            let ty = substitution.get(parameter).ok_or("structural call has an undetermined erased type actual")?;
            carrier(ty, self.type_parameters)
        }).collect::<Result<Vec<_>>>()?;
        if identity == self.identity {
            let mut strict = false;
            for (column, value) in values.iter().enumerate() {
                strict |= value.origin.descent(column, &mut Vec::new())
                    .ok_or("recursive structural call changes an original argument or tuple-field path")?;
            }
            if !strict { return Err("recursive structural call has no strict inductive list-tail descent".into()); }
            self.recursive_calls += 1;
        } else if !self.dependencies.contains(identity) { self.dependencies.push(identity.clone()); }
        self.finish(json!(["call", identity.0, actuals,
            values.into_iter().map(|value| value.document).collect::<Vec<_>>()]),
            substitute(&signature.result, &substitution), Origin::Unknown, expected)
    }
    #[crate::grows_stack]
    fn construct<'c>(&mut self, identity: &GlobalId, arguments: &'c [Core], expected: Option<&Ty>, locals: &mut Vec<Local>, joins: &mut Vec<Join<'c>>) -> Result<Reading> {
        if identity.0.starts_with("Tuple.") {
            let arity = identity.0.strip_prefix("Tuple.").and_then(|value| value.parse::<usize>().ok())
                .ok_or("malformed actual tuple constructor identity")?;
            self.tuple_abi(arity)?;
            if arguments.len() != arity { return Err("structural tuple has the wrong full arity".into()); }
            let hints = match expected { Some(Ty::Tuple(fields)) if fields.len() == arity => Some(fields.as_slice()), None => None,
                _ => return Err("structural tuple has a different full carrier".into()) };
            let values = arguments.iter().enumerate().map(|(slot, arg)| self.read(arg, hints.map(|fields| &fields[slot]), locals, joins))
                .collect::<Result<Vec<_>>>()?;
            let ty = Ty::Tuple(values.iter().map(|value| value.ty.clone()).collect());
            let origin = Origin::Product(values.iter().map(|value| value.origin.clone()).collect());
            self.finish(json!(["tuple", carrier(&ty, self.type_parameters)?,
                values.into_iter().map(|value| value.document).collect::<Vec<_>>()]), ty, origin, expected)
        } else {
            // Read a cons head only once, including its proof obligations.
            // Nil needs the exact retained source result/let carrier.
            let mut first = None;
            let inferred;
            let ty = if let Some(expected) = expected { expected } else {
                let head = arguments.first().ok_or("nil constructor has no checked expected element carrier")?;
                let head = self.read(head, None, locals, joins)?;
                inferred = Ty::Adt(crate::known::LIST.into(), vec![head.ty.clone()]);
                first = Some(head); &inferred
            };
            let [nil, cons] = self.list_constructors(ty)?;
            let element = list_element(ty).ok_or("constructor result is not the actual checked List")?;
            if identity == &nil.0 && arguments.is_empty() {
                self.finish(json!(["nil", carrier(element, self.type_parameters)?]), ty.clone(), Origin::Unknown, expected)
            } else if identity == &cons.0 && arguments.len() == 2 {
                let head = match first { Some(head) => head, None => self.read(&arguments[0], Some(element), locals, joins)? };
                let tail = self.read(&arguments[1], Some(ty), locals, joins)?;
                self.finish(json!(["cons", carrier(element, self.type_parameters)?, head.document, tail.document]), ty.clone(), Origin::Unknown, expected)
            } else { Err("constructor identity or fields differ from the actual checked nil/cons declaration".into()) }
        }
    }
    #[crate::grows_stack]
    fn case<'c>(&mut self, scrut: &'c Core, alts: &'c [CAlt<Core>], expected: Option<&Ty>, locals: &mut Vec<Local>, joins: &mut Vec<Join<'c>>) -> Result<Reading> {
        let scrut = self.read(scrut, None, locals, joins)?;
        let constructors = if list_element(&scrut.ty).is_some() { Some(self.list_constructors(&scrut.ty)?) } else { None };
        let mut clauses = Vec::with_capacity(alts.len());
        let mut result = expected.cloned();
        let mut seen = HashSet::new(); let mut fallback = false;
        let mut list_nil = None; let mut list_cons = None;
        for alt in alts {
            if fallback { return Err("structural case has alternatives after a catch-all".into()); }
            let before = locals.len();
            let pattern = match &alt.pat {
                CPat::Wild => { fallback = true; json!(["wild", carrier(&scrut.ty, self.type_parameters)?]) }
                CPat::Var(id, _) => {
                    fallback = true;
                    self.bind(*id, scrut.ty.clone(), scrut.origin.clone(), locals)?
                }
                CPat::Con { tag, fields, .. } => {
                    if !seen.insert(*tag) { return Err("structural case has a duplicate constructor alternative".into()); }
                    if let Ty::Tuple(types) = &scrut.ty {
                        if *tag != 0 || fields.len() != types.len() { return Err("structural tuple pattern changes its full arity".into()); }
                        let patterns = fields.iter().zip(types).enumerate().map(|(slot, (id, ty))|
                            self.bind(*id, ty.clone(), scrut.origin.project(slot), locals)).collect::<Result<Vec<_>>>()?;
                        json!(["tuple", carrier(&scrut.ty, self.type_parameters)?, patterns])
                    } else if let Some([nil, cons]) = &constructors {
                        let element = list_element(&scrut.ty).unwrap();
                        if *tag == nil.1 && fields.is_empty() { json!(["nil", carrier(element, self.type_parameters)?]) }
                        else if *tag == cons.1 && fields.len() == 2 {
                            let head = self.bind(fields[0], element.clone(), Origin::Unknown, locals)?;
                            let tail = self.bind(fields[1], scrut.ty.clone(), scrut.origin.tail(), locals)?;
                            json!(["cons", carrier(element, self.type_parameters)?, head, tail])
                        } else { return Err("list pattern differs from its actual checked constructor fields".into()); }
                    } else { return Err("structural case is not a checked tuple or List family".into()); }
                }
            };
            let body = self.read(&alt.body, result.as_ref(), locals, joins)?;
            if result.is_none() { result = Some(body.ty.clone()); }
            if let (Some([nil, cons]), CPat::Con { tag, fields, .. }) = (&constructors, &alt.pat) {
                if *tag == nil.1 { list_nil = Some(body.document.clone()); }
                if *tag == cons.1 { list_cons = Some((fields[0], fields[1], body.document.clone())); }
            }
            clauses.push(json!([[pattern], body.document])); locals.truncate(before);
        }
        let covered = fallback || match &scrut.ty {
            Ty::Tuple(_) => seen.len() == 1 && seen.contains(&0),
            _ => constructors.as_ref().is_some_and(|[nil, cons]| seen.len() == 2 && seen.contains(&nil.1) && seen.contains(&cons.1)),
        };
        if !covered { return Err("structural case is not exhaustive over its actual checked carrier".into()); }
        let result = result.ok_or("structural case has no result clause")?;
        let document = match (alts.len(), list_nil, list_cons) {
            (2, Some(nil), Some((head, tail, cons))) => json!(["case-list", scrut.document, nil, head.0, tail.0, cons]),
            _ => json!(["case", scrut.document, clauses]),
        };
        self.finish(document, result, Origin::Unknown, expected)
    }
    fn bind(&self, id: LocalId, ty: Ty, origin: Origin, locals: &mut Vec<Local>) -> Result<Value> {
        if locals.iter().any(|local| local.id == id) { return Err("structural pattern aliases an existing actual binder".into()); }
        let actual = self.context.unifier().zonk(self.context.local_type(self.identity, id)?);
        if actual != ty { return Err("structural pattern field differs from its retained checked local carrier".into()); }
        let pattern = json!(["bind", id.0, carrier(&ty, self.type_parameters)?]);
        locals.push(Local { id, ty, origin }); Ok(pattern)
    }
}
