// Included in translate_val.rs. Reify a checked proposition at an actual
// strict-let checkpoint in the ONE Core evaluator and its current DmaMem.

#[derive(Clone, Debug)]
#[derive(crate::Snap)]
pub struct CoreProofSiteRequest {
    pub owner: crate::core::GlobalId,
    pub original_marker: LocalId,
    pub goal: crate::types::PTerm,
    pub locals: Vec<(LocalId, Ty)>,
    pub evidence: Vec<crate::types::PTerm>,
    pub erased_roots: Vec<LocalId>,
    pub logical: bool,
}

fn is_erased_proof_root(pod: PodContext<'_>, local: LocalId) -> Result<bool, String> {
    let Some(request) = pod.proof_site else { return Ok(false); };
    if pod.proof_owner != Some(&request.owner) { return Ok(false); }
    let source = pod.source.ok_or("erased source proof has no checked context")?;
    Ok(source.local_origins(&request.owner)?.get(&local)
        .is_some_and(|original| request.erased_roots.contains(original)))
}

/// The request names source identities; only the original checked lowering's
/// inverse map may locate them in the executable body.
pub fn build_core_proof_obligation_at_local_with_context(
    context: &CheckedCoreAssertionContext<'_>,
    request: &CoreProofSiteRequest,
) -> Result<Obligation, String> {
    let target = context.target().ok_or("source proof has no checked target profile")?;
    let bits = u16::try_from(target.word_size).map_err(|_| "source proof target width exceeds u16")?;
    build_core_assertion_obligation_impl(context.program(), &request.owner.0, bits,
        Some(context), None, false, &[], Some(request), None, CoreActivationContract::AllAmbientStates)
}

struct ProofSiteEvaluation<'a, 'b> {
    graph: &'a mut SemGraph,
    memory: &'a mut DmaMem,
    uf: &'a mut UfRegistry,
    values: HashMap<LocalId, CoreVal>,
    local_types: &'a [(LocalId, Ty)],
    reach: NodeId,
    prim_bodies: &'a HashMap<String, (Vec<SemParam>, SemTy, String)>,
    all_fns: &'a HashMap<String, &'b FnDef>,
    llvm_sigs: &'a HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &'a HashSet<String>,
    pod: PodContext<'b>,
    visiting: &'a mut HashSet<String>,
    word_bits: u16,
}

impl ProofSiteEvaluation<'_, '_> {
    #[crate::grows_stack]
    fn index_primitive(&self, name: &str) -> Result<Option<(PrimOp, &crate::types::Scheme)>, String> {
        proof_index_primitive(self.pod, name)
    }

    fn index_scheme(&self, identity: &crate::core::GlobalId) -> Result<&crate::types::Scheme, String> {
        let result = if let Some(view) = self.pod.production {
            view.source_header().scheme(identity)
        } else {
            self.pod.source.ok_or("checked proposition has no actual source metadata")?.scheme(identity)
        };
        result.map_err(|error| format!("{error} (source index identity={})", identity.0))
    }

    #[crate::grows_stack]
    fn boolean_literal(&self, head: &str) -> Result<Option<(bool, &crate::types::Scheme)>, String> {
        let Some((module, name)) = head.rsplit_once('.') else { return Ok(None); };
        let declaration = if let Some(view) = self.pod.production {
            view.source_header().declarations()
                .find(|value| value.module() == module && value.name() == name)
        } else {
            self.pod.source.ok_or("checked proposition has no actual source metadata")?
                .declarations().find(|value| value.module() == module && value.name() == name)
        };
        Ok(declaration.and_then(|value| value.boolean_literal().map(|truth| (truth, value.scheme()))))
    }

    fn named_value(&mut self, head: &str) -> Result<CoreVal, String> {
        if let Some(truth) = self.boolean_literal(head)?.map(|(truth, _)| truth) {
            // Same representation as Core::Bool in the one Core evaluator.
            Ok(CoreVal::Scalar(self.graph.bv_const(64, u128::from(truth))))
        } else if is_core_thunk(head, self.prim_bodies, self.all_fns, self.llvm_sigs) {
            lower_core_global_call(self.graph, head, &[], self.reach, self.memory,
                self.prim_bodies, self.all_fns, self.llvm_sigs, self.inlinable,
                self.pod, self.visiting, self.word_bits, self.uf, false)
        } else {
            Ok(CoreVal::Function(head.to_owned()))
        }
    }

    #[crate::grows_stack]
    fn carrier(&self, term: &crate::types::ITerm) -> Result<Option<Ty>, String> {
        use crate::types::{ITerm, IndexHead};
        let ty = match term {
            ITerm::LocalValue(local) => self.local_types.iter()
                .find(|(identity, _)| identity == local).map(|(_, ty)| ty.clone()),
            ITerm::Fn(head) if head.as_str() == crate::types::BYTE_LENGTH_INDEX =>
                Some(Ty::fun(Ty::Bytes, Ty::Nat)),
            ITerm::Fn(head) => Some(if let Some((_, scheme)) = self.boolean_literal(head)? {
                scheme.ty.clone()
            } else {
                match self.index_primitive(head)? {
                    Some((_, scheme)) => scheme.ty.clone(),
                    None => self.index_scheme(&crate::core::GlobalId(head.to_string().into()))?.ty.clone(),
                }
            }),
            ITerm::Inst(call) => match &call.head {
                IndexHead::Function(head) if call.types.is_empty() && call.arguments.is_empty()
                    && call.dictionaries.is_empty() =>
                    Some(if let Some((_, scheme)) = self.boolean_literal(head)? {
                        scheme.ty.clone()
                    } else {
                        self.index_scheme(&crate::core::GlobalId(head.clone().into()))?.ty.clone()
                    }),
                _ => return Err("source proof index instantiation requires its actual checked telescope".into()),
            },
            ITerm::App(head, arguments) => {
                let mut ty = self.carrier(head)?;
                for argument in arguments {
                    ty = match ty {
                        Some(Ty::Fun(_, _, _, codomain)) => Some(*codomain),
                        Some(Ty::Pi { var, cod, .. }) => Some(cod.subst_idx(&var, argument)),
                        _ => return Err("source proof application does not match its checked carrier".into()),
                    };
                }
                ty
            }
            ITerm::Num(_) => None,
            _ => return Err("source proof index has no supported checked carrier".into()),
        };
        ty.map(|ty| pod_resolved_type(self.pod, &ty).map(Cow::into_owned)).transpose()
    }

    fn literal(&mut self, digits: &str, expected: &Ty) -> Result<CoreVal, String> {
        match expected {
            Ty::Nat => natural_literal(self.graph, self.uf, digits),
            Ty::Int => {
                let value: i64 = digits.parse().map_err(|_| "mathematical integer proof literal exceeds the actual supported runtime representation")?;
                Ok(CoreVal::Mathematical { node: self.graph.bv_const(64, value as u64 as u128), natural: false })
            }
            Ty::Prim(scalar) if !scalar.is_float() => {
                let value: i128 = digits.parse().map_err(|_| "machine source proof literal is outside its checked carrier")?;
                let bits = scalar.width_for(u32::from(self.word_bits));
                let valid = if scalar.is_signed() {
                    bits == 128 || (value >= -(1i128 << (bits - 1)) && value < (1i128 << (bits - 1)))
                } else { value >= 0 && (bits == 128 || (value as u128) < (1u128 << bits)) };
                if !valid { return Err("source proof literal does not inhabit its actual machine carrier".into()); }
                Ok(CoreVal::Scalar(self.graph.bv_const(if bits > 64 { 128 } else { 64 }, value as u128)))
            }
            _ => Err("source proof literal needs an actual numeric carrier, not a guessed word or Bool".into()),
        }
    }

    #[crate::grows_stack]
    fn value(&mut self, term: &crate::types::ITerm, expected: Option<&Ty>) -> Result<CoreVal, String> {
        use crate::types::{ITerm, IndexHead};
        match term {
            ITerm::LocalValue(local) => self.values.get(local).cloned()
                .ok_or_else(|| "source proof refers to a value absent from its actual strict prefix".into()),
            ITerm::Num(digits) => self.literal(digits, expected.ok_or("untyped numeric source proof literal")?),
            ITerm::Fn(head) => self.named_value(head),
            ITerm::Inst(call) => match &call.head {
                IndexHead::Function(head) if call.types.is_empty() && call.arguments.is_empty() && call.dictionaries.is_empty() =>
                    self.named_value(head),
                _ => Err("source proof does not erase an unmodeled checked instantiation".into()),
            },
            ITerm::App(head, arguments) => {
                let mut carrier = self.carrier(head)?.ok_or("source proof callee has no checked carrier")?;
                let function = self.value(head, None)?;
                let CoreVal::Function(name) = function else { return Err("source proof call needs its actual checked global".into()); };
                let mut values = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    let (domain, result) = match carrier {
                        Ty::Fun(domain, _, _, result) => (*domain, *result),
                        Ty::Pi { var, dom, cod, .. } => (*dom, cod.subst_idx(&var, argument)),
                        _ => return Err("source proof call exceeds its checked telescope".into()),
                    };
                    if matches!(domain, Ty::Prp(_) | Ty::Sort(_)) {
                        return Err("source proof call cannot turn erased evidence into a runtime argument".into());
                    }
                    values.push(self.value(argument, Some(&domain))?);
                    carrier = result;
                }
                if name == crate::types::BYTE_LENGTH_INDEX {
                    return lower_byte_primitive(self.graph, crate::core::BytesOp::Len, &values,
                        self.reach, self.memory, self.pod, self.uf);
                }
                if let Some((operation, _)) = self.index_primitive(&name)? {
                    if let Some(names) = &mut self.uf.implementation_names { names.insert(name.clone()); }
                    return match operation {
                        PrimOp::Bytes(operation) => lower_byte_primitive(self.graph, operation, &values,
                            self.reach, self.memory, self.pod, self.uf),
                        PrimOp::Nat(operation) => lower_mathematical_primitive(self.graph, Some(operation), None,
                            &values, self.reach, self.uf),
                        PrimOp::Int(operation) => lower_mathematical_primitive(self.graph, None, Some(operation),
                            &values, self.reach, self.uf),
                        operation if operation.is_pure_arith() => {
                            let arguments = values.iter().map(CoreVal::as_scalar).collect::<Result<Vec<_>, _>>()?;
                            Ok(CoreVal::Scalar(lower_core_primop(self.graph, operation, &arguments, self.word_bits)?))
                        }
                        _ => Err("source proof intrinsic has no admitted checked observation semantics".into()),
                    };
                }
                lower_core_global_call(self.graph, &name, &values, self.reach, self.memory,
                    self.prim_bodies, self.all_fns, self.llvm_sigs, self.inlinable,
                    self.pod, self.visiting, self.word_bits, self.uf, false)
            }
            _ => Err("source proof has an unsupported index form; no scalar or identity coercion is assumed".into()),
        }
    }

    #[crate::grows_stack]
    fn proposition(&mut self, prop: &crate::types::PTerm) -> Result<NodeId, String> {
        use crate::types::{PTerm, IdxCmp};
        match prop {
            PTerm::Lit(value) => Ok(self.graph.bool_const(*value)),
            PTerm::Not(inner) => { let value = self.proposition(inner)?; Ok(self.graph.not(value)) }
            PTerm::And(left, right) | PTerm::Or(left, right) => {
                let a = self.proposition(left)?;
                let b = self.proposition(right)?;
                Ok(if matches!(prop, PTerm::And(..)) { self.graph.and(a, b) } else { self.graph.or(a, b) })
            }
            PTerm::Eq(left, right) | PTerm::Cmp(_, left, right) => {
                let left_ty = self.carrier(left)?;
                let right_ty = self.carrier(right)?;
                if let (Some(left), Some(right)) = (&left_ty, &right_ty) {
                    if left != right { return Err("source proof equality compares different actual carriers".into()); }
                }
                let ty = left_ty.or(right_ty).ok_or("source proof comparison has no checked carrier")?;
                let a = self.value(left, Some(&ty))?;
                let b = self.value(right, Some(&ty))?;
                let operation = match prop { PTerm::Eq(..) => IdxCmp::Eq, PTerm::Cmp(op, ..) => *op, _ => unreachable!() };
                if ty == Ty::Nat {
                    return natural_proposition(self.graph, self.uf, &a, &b, operation, self.reach);
                }
                let (a, b) = match (a, b) {
                    (CoreVal::Bytes(a), CoreVal::Bytes(b)) if matches!(operation, IdxCmp::Eq | IdxCmp::Ne) => (a, b),
                    (CoreVal::Scalar(a), CoreVal::Scalar(b)) if matches!(ty, Ty::Prim(_) | Ty::Bool) => (a, b),
                    (CoreVal::Mathematical { node: a, natural: x }, CoreVal::Mathematical { node: b, natural: y }) if x == y => (a, b),
                    _ => return Err("source proof comparison is not an authenticated scalar or Bytes identity comparison".into()),
                };
                if self.graph.ty(a) != self.graph.ty(b) { return Err("source proof comparison cannot coerce semantic widths".into()); }
                let signed = matches!(ty, Ty::Int) || matches!(ty, Ty::Prim(scalar) if scalar.is_signed());
                Ok(match operation {
                    IdxCmp::Eq => self.graph.bv_eq(a, b),
                    IdxCmp::Ne => { let equal = self.graph.bv_eq(a, b); self.graph.not(equal) }
                    IdxCmp::Lt if signed => self.graph.bv_slt(a, b),
                    IdxCmp::Le if signed => self.graph.bv_sle(a, b),
                    IdxCmp::Gt if signed => self.graph.bv_slt(b, a),
                    IdxCmp::Ge if signed => self.graph.bv_sle(b, a),
                    IdxCmp::Lt => self.graph.bv_ult(a, b),
                    IdxCmp::Le => self.graph.bv_ule(a, b),
                    IdxCmp::Gt => self.graph.bv_ult(b, a),
                    IdxCmp::Ge => self.graph.bv_ule(b, a),
                })
            }
            _ => Err("source proof proposition is outside the actual checked byte/scalar observation fragment".into()),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn check_core_proof_checkpoint<'a>(
    graph: &mut SemGraph, local: LocalId, env: &HashMap<LocalId, CoreVal>, reach: NodeId,
    memory: &mut DmaMem, prim_bodies: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    all_fns: &HashMap<String, &'a FnDef>, llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'a>, visiting: &mut HashSet<String>,
    word_bits: u16, uf: &mut UfRegistry,
) -> Result<(), String> {
    let Some(request) = pod.proof_site else { return Ok(()); };
    if pod.proof_owner != Some(&request.owner) { return Ok(()); }
    let source = pod.source.ok_or("source proof checkpoint has no checked context")?;
    let origins = source.local_origins(&request.owner)?;
    if origins.get(&local) != Some(&request.original_marker) { return Ok(()); }
    let mut values = HashMap::new();
    for (lowered, original) in origins {
        let Some(value) = env.get(lowered) else { continue };
        let Some((_, expected)) = request.locals.iter().find(|(identity, _)| identity == original) else { continue };
        if source.unifier().zonk(source.local_type(&request.owner, *lowered)?) != *expected {
            return Err("source proof scoped carrier differs from the original checked local".into());
        }
        if values.insert(*original, value.clone()).is_some() {
            return Err("source proof checkpoint has ambiguous simultaneous source-local origins".into());
        }
    }
    let previous_floor = uf.proof_allocation_floor;
    uf.proof_allocation_floor = previous_floor.or(Some(uf.allocation_serial));
    let result = (|| {
        let mut evaluator = ProofSiteEvaluation { graph, memory, uf: &mut *uf, values,
            local_types: &request.locals, reach,
            prim_bodies, all_fns, llvm_sigs, inlinable, pod, visiting, word_bits };
        let mut premise = evaluator.graph.bool_const(true);
        for hypothesis in &request.evidence {
            let fact = evaluator.proposition(hypothesis)?;
            premise = evaluator.graph.and(premise, fact);
        }
        let conclusion = evaluator.proposition(&request.goal)?;
        let mut defined = evaluator.graph.bool_const(true);
        for fault in &evaluator.uf.faults {
            let clean = evaluator.graph.not(*fault);
            defined = evaluator.graph.and(defined, clean);
        }
        let implication = evaluator.graph.implies(premise, conclusion);
        let clean_implication = evaluator.graph.and(defined, implication);
        let reached = evaluator.graph.implies(reach, clean_implication);
        evaluator.uf.proof_site_results.push(reached);
        Ok(())
    })();
    uf.proof_allocation_floor = previous_floor;
    result
}

#[crate::grows_stack]
fn proof_index_primitive<'a>(pod: PodContext<'a>, name: &str)
    -> Result<Option<(PrimOp, &'a crate::types::Scheme)>, String> {
    if let Some(view) = pod.production {
        view.source_header().index_primitive(name)
    } else {
        pod.source.ok_or("checked proposition has no actual source metadata")?.index_primitive(name)
    }
}

#[crate::grows_stack]
fn proof_entry_term_is_total(
    term: &crate::types::ITerm, pod: PodContext<'_>,
) -> Result<bool, String> {
    use crate::types::{ITerm, IndexHead};
    Ok(match term {
        ITerm::LocalValue(_) | ITerm::Num(_) => true,
        ITerm::App(head, arguments) => {
            let name = match &**head {
                ITerm::Fn(name) => Some(name.as_str()),
                ITerm::Inst(call) if call.types.is_empty() && call.arguments.is_empty()
                    && call.dictionaries.is_empty() => match &call.head {
                        IndexHead::Function(name) => Some(name.as_str()),
                        _ => None,
                    },
                _ => None,
            };
            match name.map(|name| proof_index_primitive(pod, name)).transpose()?.flatten() {
                Some((PrimOp::Bytes(crate::core::BytesOp::Len | crate::core::BytesOp::LenI64), _))
                    if arguments.len() == 1 => proof_entry_term_is_total(&arguments[0], pod)?,
                Some((PrimOp::Nat(crate::core::NatOp::Add), _)) if arguments.len() == 2 =>
                    proof_entry_term_is_total(&arguments[0], pod)?
                        && proof_entry_term_is_total(&arguments[1], pod)?,
                _ => false,
            }
        }
        _ => false,
    })
}

#[crate::grows_stack]
fn proof_entry_prop_is_total(
    proposition: &crate::types::PTerm, pod: PodContext<'_>,
) -> Result<bool, String> {
    use crate::types::PTerm;
    Ok(match proposition {
        PTerm::Lit(_) => true,
        PTerm::Eq(left, right) | PTerm::Cmp(_, left, right) =>
            proof_entry_term_is_total(left, pod)? && proof_entry_term_is_total(right, pod)?,
        PTerm::And(left, right) | PTerm::Or(left, right) =>
            proof_entry_prop_is_total(left, pod)? && proof_entry_prop_is_total(right, pod)?,
        PTerm::Not(inner) => proof_entry_prop_is_total(inner, pod)?,
        _ => false,
    })
}

/// Reify the declaration's own checked `using` predicates before its actual
/// body. Request metadata cannot manufacture an entry precondition, and no
/// proof-evaluation fault is assumed away.
#[allow(clippy::too_many_arguments)]
fn core_proof_entry_domain<'a>(
    graph: &mut SemGraph, env: &HashMap<LocalId, CoreVal>, reach: NodeId,
    memory: &mut DmaMem, prim_bodies: &HashMap<String, (Vec<SemParam>, SemTy, String)>,
    all_fns: &HashMap<String, &'a FnDef>, llvm_sigs: &HashMap<String, (Vec<SemTy>, SemTy)>,
    inlinable: &HashSet<String>, pod: PodContext<'a>, visiting: &mut HashSet<String>,
    word_bits: u16, uf: &mut UfRegistry,
) -> Result<NodeId, String> {
    use crate::types::{ITerm, PropOblig};
    let Some(request) = pod.proof_site else { return Ok(graph.bool_const(true)); };
    if pod.proof_owner != Some(&request.owner) { return Ok(graph.bool_const(true)); }
    let source = pod.source.ok_or("source proof entry has no checked declaration context")?;
    let scheme = source.scheme(&request.owner)?;
    if scheme.obligs.is_empty() { return Ok(graph.bool_const(true)); }
    let origins = source.local_origins(&request.owner)?;
    let mut values = HashMap::new();
    for (lowered, original) in origins {
        let Some(value) = env.get(lowered) else { continue };
        let Some((_, expected)) = request.locals.iter().find(|(identity, _)| identity == original) else { continue };
        if source.unifier().zonk(source.local_type(&request.owner, *lowered)?) != *expected {
            return Err("source proof entry carrier differs from its original checked parameter".into());
        }
        if values.insert(*original, value.clone()).is_some() {
            return Err("source proof entry has ambiguous original parameter origins".into());
        }
    }
    let mut evaluator = ProofSiteEvaluation { graph, memory, uf, values,
        local_types: &request.locals, reach,
        prim_bodies, all_fns, llvm_sigs, inlinable, pod, visiting, word_bits };
    let mut domain = evaluator.graph.bool_const(true);
    for obligation in &scheme.obligs {
        let PropOblig::Pred(predicate) = obligation else {
            return Err("source proof entry requires an unsupported checked state-preservation contract".into());
        };
        let mut predicate = predicate.clone();
        let mut variables = Vec::new();
        predicate.free_vars(&mut variables);
        for variable in variables {
            let index = variable.strip_prefix("$a").and_then(|digits| digits.parse::<usize>().ok())
                .ok_or("source proof entry predicate has a non-positional value binder")?;
            let (original, _) = source.source_parameter(&request.owner, index)?
                .ok_or("source proof entry predicate requires an erased or absent source parameter")?;
            predicate = predicate.subst(&variable, &ITerm::LocalValue(original));
        }
        if !proof_entry_prop_is_total(&predicate, pod)? {
            return Err("source proof entry predicate needs its actual supported total observation semantics".into());
        }
        let truth = evaluator.proposition(&predicate)?;
        domain = evaluator.graph.and(domain, truth);
    }
    Ok(domain)
}
