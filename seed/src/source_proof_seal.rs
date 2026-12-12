// Included in source_carriers.rs: provisional proof nodes cannot escape either
// ordinary checking or the opt-in borrowed source context before this gate.

fn verify_native_source_proofs(
    checked: &CheckedSourceProgram,
    proofs: &crate::check::NativeSourceProofs,
) -> Result<(), String> {
    use crate::prim_verify::{Policy, TrustTier, VerificationStatus, VerifierEngine};
    #[crate::grows_stack]
    fn visit(
        index: usize, checked: &CheckedSourceProgram,
        proofs: &crate::check::NativeSourceProofs, states: &mut [u8],
        engine: &mut VerifierEngine,
    ) -> Result<(), String> {
        let state = states.get_mut(index).ok_or("pending source proof has an absent dependency")?;
        match *state {
            2 => return Ok(()),
            1 => return Err("cyclic pending source proof dependencies cannot establish evidence".into()),
            _ => *state = 1,
        }
        let proof = &proofs.requests[index];
        for dependency in &proof.dependencies { visit(*dependency, checked, proofs, states, engine)?; }
        let context = checked.context();
        let obligation = crate::prim_verify::translate_val::build_core_proof_obligation_at_local_with_context(
            &context, &proof.request).map_err(|error| format!("{}: source byte proof could not be attached: {error} (owner={})", proof.span, proof.request.owner.0))?;
        match engine.verify(&obligation).status {
            VerificationStatus::Verified { receipt, .. } if receipt.tier != TrustTier::Assumed => {}
            status => {
                let unconfirmed = matches!(&status,
                    VerificationStatus::Disproved { counterexample, .. } if !counterexample.validated);
                let note = if unconfirmed {
                    " (the independent evaluators do not confirm its countermodel: a kernel defect or limitation, not a counterexample)"
                } else { "" };
                return Err(format!("{}: source byte proof did not pass its independent checked-body kernel{note}: {status:?}", proof.span));
            }
        }
        states[index] = 2;
        Ok(())
    }
    let mut states = vec![0; proofs.requests.len()];
    let mut engine = VerifierEngine::default_engine(Policy::jpl_strict());
    for index in 0..proofs.requests.len() { visit(index, checked, proofs, &mut states, &mut engine)?; }
    Ok(())
}

/// Move-only erasure of precisely the source roots whose proof obligations
/// already passed the gate. This is not a simplifier or a body reconstruction.
#[crate::grows_stack]
fn erase_native_proof_roots(core: &mut crate::core::Core, roots: &std::collections::HashSet<LocalId>) {
    use crate::core::Core;
    if matches!(core, Core::Let(local, ..) if roots.contains(local)) {
        let old = std::mem::replace(core, Core::Unit);
        let Core::Let(_, _, _, body) = old else { unreachable!() };
        *core = *body;
        erase_native_proof_roots(core, roots);
        return;
    }
    match core {
        Core::Let(_, _, value, body) | Core::Join { body: value, rest: body, .. } => {
            erase_native_proof_roots(value, roots); erase_native_proof_roots(body, roots);
        }
        Core::App(head, arguments) => {
            erase_native_proof_roots(head, roots);
            for argument in arguments { erase_native_proof_roots(argument, roots); }
        }
        Core::InstDict(_, arguments, _) | Core::Lam { env: arguments, .. }
            | Core::Reuse { args: arguments, .. }
            | Core::DeclsQuote { holes: arguments, .. } => {
            for argument in arguments { erase_native_proof_roots(argument, roots); }
        }
        Core::Jump { args: arguments, .. } => {
            for argument in arguments { erase_native_proof_roots(argument, roots); }
        }
        Core::If(condition, yes, no) => {
            erase_native_proof_roots(condition, roots);
            erase_native_proof_roots(&mut yes.body, roots);
            erase_native_proof_roots(&mut no.body, roots);
        }
        Core::Case { scrut, alts } => {
            erase_native_proof_roots(scrut, roots);
            for alternative in alts { erase_native_proof_roots(&mut alternative.body, roots); }
        }
        Core::DictProj(body, ..) | Core::Proj(body, _)
            | Core::ClosureIs { closure: body, .. } | Core::ClosureEnv { closure: body, .. }
            | Core::Demand(body, _)
            | Core::LazyInit(_, body) | Core::BoxInit(_, body, _) | Core::BoxGet(body, _)
            | Core::BoxClear(body, _) | Core::RefSet(_, body, _) | Core::Dup(_, _, body)
            | Core::Drop(_, _, body) => erase_native_proof_roots(body, roots),
            Core::Release(rel) => { let body = &mut rel.body; erase_native_proof_roots(body, roots) },
        Core::Quote { holes, body, .. } => {
            for hole in holes { erase_native_proof_roots(hole, roots); }
            if let Some(body) = body { erase_native_proof_roots(body, roots); }
        }
        Core::Int(_) | Core::Wide(_) | Core::ConstBig { .. } | Core::ConstBytes(_)
            | Core::ConstString { .. } | Core::ConstSym(_) | Core::Bool(_) | Core::Unit
            | Core::Var(_) | Core::SpliceVal(_) | Core::Global(..) | Core::Ctor(..)
            | Core::Prim(_) | Core::Foreign(_) | Core::LazyAlloc | Core::BoxAlloc
            | Core::Fault | Core::EvAllocEntry | Core::Bubble | Core::Zero(_)
            | Core::SyntaxLit(..) | Core::StrLit(_) => {}
    }
}
