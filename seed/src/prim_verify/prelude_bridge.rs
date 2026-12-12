//! Bridge from real Cinch `.cinch` source modules (`Decl::Prim`) into
//! backend-agnostic verification `Obligation`s.
//!
//! Uses Cinch's own lexer, layout pass, and parser so real prelude files
//! (`seed/prelude/prim/machine.cinch`, `seed/prelude/prim/wide.cinch`, etc.)
//! and compiler-checked `prim ... spec <fn> where ... justify verify` declarations
//! are verified directly against the shared `SemGraph`.

use super::sem::{FpFmt, FpPred, NodeId, Obligation, ObligationKind, SemGraph, SemOp, SemParam, SemProgram, SemTy};
use super::{IrSemantics, SemError};
use crate::ast::{Assoc, Decl, Equation, LocalDecl, Pat, PrimBody, PrimDecl, Term, Type};
use crate::core::LocalId;
use crate::parser::FixityTable;
use crate::types::{ITerm, IdxCmp, IdxOp, PTerm, PredFn};
use std::collections::HashMap;
use std::path::Path;

/// One extracted `prim` body ready for verification (or flagged as skipped/unsafe).
#[derive(Clone, Debug)]
pub struct ExtractedPrimBody {
    pub module: String,
    pub prim_name: String,
    pub body_index: usize,
    pub family: String,
    pub is_unsafe: bool,
    pub when_desc: String,
    pub obligations: Vec<Obligation>,
    pub skip_reason: Option<String>,
}

#[derive(Clone, Copy, Debug)]
struct ScalarInfo {
    /// LLVM ABI type width for `Bool` (which crosses Cinch `prim` ABI as `i8`).
    llvm_param_ty: SemTy,
    signed: bool,
    is_bool: bool,
    is_char: bool,
}

pub(crate) fn default_fixities() -> FixityTable {
    let mut f = FixityTable::new();
    let _ = f.insert("||", Assoc::Right, 2);
    let _ = f.insert("&&", Assoc::Right, 3);
    for op in ["==", "/=", "<", "<=", ">", ">="] {
        let _ = f.insert(op, Assoc::None, 4);
    }
    let _ = f.insert("+", Assoc::Left, 6);
    let _ = f.insert("-", Assoc::Left, 6);
    let _ = f.insert("*", Assoc::Left, 7);
    let _ = f.insert("<>", Assoc::Right, 5);
    let _ = f.insert(":", Assoc::Right, 5);
    let _ = f.insert("|>", Assoc::Left, 1);
    let _ = f.insert("$", Assoc::Right, 0);
    f
}

/// Parse a `.cinch` file and extract verification obligations for every `prim` body.
pub fn extract_file_obligations(
    path: &Path,
    semantics: &[&dyn IrSemantics],
) -> Result<Vec<ExtractedPrimBody>, String> {
    extract_file_obligations_for_word_bits(path, semantics, 64)
}

/// Parse a `.cinch` file and extract verification obligations using `default_word_bits` (32 or 64)
/// for unguarded `Usize`/`Isize` bodies.
pub fn extract_file_obligations_for_word_bits(
    path: &Path,
    semantics: &[&dyn IrSemantics],
    default_word_bits: u16,
) -> Result<Vec<ExtractedPrimBody>, String> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
    extract_source_obligations_for_word_bits(&src, semantics, default_word_bits)
}

/// Parse Cinch source text and extract verification obligations for every `prim` body.
pub fn extract_source_obligations(
    src: &str,
    semantics: &[&dyn IrSemantics],
) -> Result<Vec<ExtractedPrimBody>, String> {
    extract_source_obligations_for_word_bits(src, semantics, 64)
}

/// Parse Cinch source text and extract verification obligations using `default_word_bits` (32 or 64).
pub fn extract_source_obligations_for_word_bits(
    src: &str,
    semantics: &[&dyn IrSemantics],
    default_word_bits: u16,
) -> Result<Vec<ExtractedPrimBody>, String> {
    let tokens = crate::lexer::lex(src).map_err(|e| format!("lex error: {e}"))?;
    let tokens = crate::layout::layout(tokens).map_err(|e| format!("layout error: {e}"))?;
    let base = default_fixities();
    let parsed = crate::parser::parse_modules(&tokens, &base, &HashMap::new())
        .map_err(|e| format!("parse error: {e}"))?;

    let mut eqs: HashMap<(String, String), Equation> = HashMap::new();
    for m in &parsed.modules {
        collect_equations(&m.name.text, &m.decls, &mut eqs);
    }

    let mut out = Vec::new();
    for m in &parsed.modules {
        let mname = m.name.text.clone();
        collect_decls(&mname, &m.decls, &eqs, semantics, default_word_bits, &mut out);
    }
    Ok(out)
}

#[crate::grows_stack]
fn collect_equations(
    module: &str,
    decls: &[Decl],
    out: &mut HashMap<(String, String), Equation>,
) {
    for decl in decls {
        match decl {
            Decl::Equation { eq, .. } => {
                out.insert((module.to_string(), eq.name.text.clone()), (**eq).clone());
            }
            Decl::Attributed { inner, .. } => {
                collect_equations(module, std::slice::from_ref(inner.as_ref()), out);
            }
            _ => {}
        }
    }
}

#[crate::grows_stack]
fn collect_decls(
    module: &str,
    decls: &[Decl],
    eqs: &HashMap<(String, String), Equation>,
    semantics: &[&dyn IrSemantics],
    default_word_bits: u16,
    out: &mut Vec<ExtractedPrimBody>,
) {
    for decl in decls {
        match decl {
            Decl::Prim(p) => extract_prim(module, p, eqs, semantics, default_word_bits, out),
            Decl::Attributed { inner, .. } => {
                collect_decls(module, std::slice::from_ref(inner.as_ref()), eqs, semantics, default_word_bits, out);
            }
            _ => {}
        }
    }
}

/// Build all verification obligations for a single `PrimBody` (used by both the
/// standalone `cinch verify-prims` CLI and the compiler's `check_prims_for` pass).
pub fn build_prim_body_obligations(
    module: &str,
    p: &PrimDecl,
    body_idx: usize,
    body: &PrimBody,
    eqs: &HashMap<(String, String), Equation>,
    semantics: &[&dyn IrSemantics],
) -> Result<Vec<Obligation>, String> {
    build_prim_body_obligations_for_word_bits(module, p, body_idx, body, eqs, semantics, 64)
}

/// If a `prim` has an explicit `when word-size 32` body alongside an unguarded
/// fallback body, the fallback only executes on 64-bit targets (and vice versa).
fn effective_fallback_word_bits(bodies: &[PrimBody], default_word_bits: u16) -> u16 {
    let mut has32 = false;
    let mut has64 = false;
    for b in bodies {
        if b.family.text != "llvm" {
            continue;
        }
        let w32 = body_word_bits_for(b, 64) == 32;
        let w64 = body_word_bits_for(b, 32) == 64;
        if w32 {
            has32 = true;
        }
        if w64 {
            has64 = true;
        }
    }
    if has32 && !has64 {
        64
    } else if has64 && !has32 {
        32
    } else {
        default_word_bits
    }
}

/// Build all verification obligations for a single `PrimBody`, using `default_word_bits`
/// (32 or 64) whenever `body.when` does not explicitly guard `word-size`.
pub fn build_prim_body_obligations_for_word_bits<V: std::borrow::Borrow<Equation>>(
    module: &str,
    p: &PrimDecl,
    body_idx: usize,
    body: &PrimBody,
    eqs: &HashMap<(String, String), V>,
    semantics: &[&dyn IrSemantics],
    default_word_bits: u16,
) -> Result<Vec<Obligation>, String> {
    let family = body.family.text.as_str();
    let fb_bits = effective_fallback_word_bits(&p.bodies, default_word_bits);
    let word_bits = body_word_bits_for(body, fb_bits);

    let sem_plugin = semantics
        .iter()
        .find(|s| s.family() == family)
        .ok_or_else(|| format!("no IrSemantics plugin registered for `{family}`"))?;

    let (param_specs, ret_info, ret_refinement) = parse_prim_sig(&p.ty, word_bits)?;

    let sem_params: Vec<SemParam> = param_specs
        .iter()
        .enumerate()
        .map(|(i, (name, info, _))| SemParam {
            index: i,
            name: name.clone(),
            ty: info.llvm_param_ty,
            signed: info.signed,
        })
        .collect();

    let lowered = match sem_plugin.lower(&body.fragment, &sem_params, ret_info.llvm_param_ty) {
        Ok(prog) => prog,
        Err(SemError::Unsupported(reason)) => {
            return Err(format!("unsupported in {}: {reason}", sem_plugin.id()));
        }
        Err(SemError::Parse(err)) => {
            return Err(format!("IR parse error: {err}"));
        }
    };

    let full_name = if p.bodies.len() > 1 {
        format!("{module}.{}#body{body_idx}", p.name.text)
    } else {
        format!("{module}.{}", p.name.text)
    };

    let mut obligations = Vec::new();

    // 1. Well-definedness obligation (`precond => !ub && !poison`).
    {
        let mut g = lowered.graph.clone();
        let precond = build_param_precond(&mut g, &param_specs, &lowered.params);
        let not_ub = g.not(lowered.ub_cond);
        let any_p = lowered.result.any_poison(&mut g);
        let not_p = g.not(any_p);
        let wd = g.and(not_ub, not_p);
        let goal = g.implies(precond, wd);
        obligations.push(Obligation::new(
            format!("{full_name}::well-defined"),
            lowered.semantics_id.clone(),
            ObligationKind::WellDefined,
            sem_params.clone(),
            g,
            goal,
        ));
    }

    // 2. Return refinement obligation (`precond => !ub && !poison && postcond`).
    if let Some(ref_pred) = ret_refinement {
        if let Some(ob) = build_refinement_obligation(
            &full_name,
            &lowered,
            &param_specs,
            ret_info,
            &ref_pred,
        ) {
            obligations.push(ob);
        }
    }

    // 3. Source-level `spec <expr>` functional equivalence obligation, if declared.
    if let Some(spec_term) = &p.spec {
        let ob = build_source_spec_obligation(
            module,
            &full_name,
            spec_term,
            &lowered,
            &param_specs,
            ret_info,
            eqs,
            word_bits,
        )?;
        obligations.push(ob);
    } else if let Some(ob) = build_builtin_spec_obligation(
        &full_name,
        &p.name.text,
        &lowered,
        &sem_params,
        word_bits,
        body_is_big_endian(body),
    ) {
        // Fallback curated functional specs for existing prelude prims that do not
        // yet carry an inline `spec` clause.
        obligations.push(ob);
    }

    Ok(obligations)
}

fn body_is_big_endian(body: &PrimBody) -> bool {
    for clause in &body.when {
        if let Term::App(head, args, _) = clause {
            if let Term::Var(vp) = head.as_ref() {
                if vp.name.text == "endian" {
                    if let Some(Term::Var(arg)) = args.first() {
                        if arg.name.text == "big" {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

fn body_is_arch_or_baseline(body: &PrimBody) -> bool {
    body.when.iter().all(|clause| match clause {
        Term::App(head, _, _) => matches!(
            head.as_ref(),
            Term::Var(vp) if matches!(vp.name.text.as_str(), "arch" | "feature" | "word-size")
        ),
        _ => false,
    })
}

/// Build `ObligationKind::CrossTargetEquiv` obligations across pairs of safe `llvm`
/// bodies on a multi-body `prim` that target the same `word_bits` and endianness
/// (e.g. `when arch x86_64` vs `when arch aarch64` vs portable baseline).
pub fn build_cross_target_obligations(
    module: &str,
    p: &PrimDecl,
    semantics: &[&dyn IrSemantics],
) -> Result<Vec<Obligation>, String> {
    build_cross_target_obligations_for_word_bits(module, p, semantics, 64)
}

/// Build `ObligationKind::CrossTargetEquiv` obligations across pairs of safe `llvm`
/// bodies on a multi-body `prim` that target the same effective `word_bits` and endianness.
pub fn build_cross_target_obligations_for_word_bits(
    module: &str,
    p: &PrimDecl,
    semantics: &[&dyn IrSemantics],
    default_word_bits: u16,
) -> Result<Vec<Obligation>, String> {
    let Some(sem_plugin) = semantics.iter().find(|s| s.family() == "llvm") else {
        return Ok(Vec::new());
    };
    let fb_bits = effective_fallback_word_bits(&p.bodies, default_word_bits);
    let candidates: Vec<(usize, &PrimBody, u16, bool)> = p
        .bodies
        .iter()
        .enumerate()
        .filter(|(_, b)| {
            !b.unverified && b.family.text == "llvm" && body_is_arch_or_baseline(b)
        })
        .map(|(idx, b)| (idx, b, body_word_bits_for(b, fb_bits), body_is_big_endian(b)))
        .collect();
    if candidates.len() < 2 {
        return Ok(Vec::new());
    }

    let mut out = Vec::new();
    for i in 0..candidates.len() {
        for j in (i + 1)..candidates.len() {
            let (idx_a, body_a, wb_a, be_a) = candidates[i];
            let (idx_b, body_b, wb_b, be_b) = candidates[j];
            if wb_a != wb_b || be_a != be_b {
                continue;
            }
            let Ok((param_specs, ret_info, _)) = parse_prim_sig(&p.ty, wb_a) else {
                continue;
            };
            let sem_params: Vec<SemParam> = param_specs
                .iter()
                .enumerate()
                .map(|(k, (name, info, _))| SemParam {
                    index: k,
                    name: name.clone(),
                    ty: info.llvm_param_ty,
                    signed: info.signed,
                })
                .collect();
            let prog_a = match sem_plugin.lower(&body_a.fragment, &sem_params, ret_info.llvm_param_ty) {
                Ok(pr) => pr,
                Err(_) => continue,
            };
            let prog_b = match sem_plugin.lower(&body_b.fragment, &sem_params, ret_info.llvm_param_ty) {
                Ok(pr) => pr,
                Err(_) => continue,
            };
            let (Some((va, pa)), Some((vb, pb))) =
                (prog_a.result.as_scalar(), prog_b.result.as_scalar())
            else {
                continue;
            };

            let mut g = prog_a.graph.clone();
            let param_nodes: Vec<NodeId> = prog_a.params.iter().map(|(_, n)| *n).collect();
            let map_b = g.import_graph(&prog_b.graph, &param_nodes);
            let ub_a = prog_a.ub_cond;
            let ub_b = map_b[prog_b.ub_cond.0 as usize];
            let vb_m = map_b[vb.0 as usize];
            let pb_m = map_b[pb.0 as usize];

            let precond = build_param_precond(&mut g, &param_specs, &prog_a.params);
            let same_ub = g.iff(ub_a, ub_b);
            let same_poison = g.iff(pa, pb_m);
            let not_ub = g.not(ub_a);
            let not_p = g.not(pa);
            let defined = g.and(not_ub, not_p);
            let same_val = match g.ty(va) {
                SemTy::Bool => g.iff(va, vb_m),
                SemTy::Bv(_) => g.bv_eq(va, vb_m),
                SemTy::Fp(_) => {
                    let ba = g.fp_to_bv_bits(va);
                    let bb = g.fp_to_bv_bits(vb_m);
                    g.bv_eq(ba, bb)
                }
            };
            let val_when_def = g.implies(defined, same_val);
            let same_err = g.and(same_ub, same_poison);
            let equiv = g.and(same_err, val_when_def);
            let goal = g.implies(precond, equiv);

            let desc_a = format!("body{idx_a}({})", render_when(&body_a.when));
            let desc_b = format!("body{idx_b}({})", render_when(&body_b.when));
            out.push(Obligation::new(
                format!("{module}.{}::cross-target({desc_a}=={desc_b})", p.name.text),
                prog_a.semantics_id.clone(),
                ObligationKind::CrossTargetEquiv {
                    body_a: desc_a,
                    body_b: desc_b,
                },
                sem_params,
                g,
                goal,
            ));
        }
    }
    Ok(out)
}

fn extract_prim(
    module: &str,
    p: &PrimDecl,
    eqs: &HashMap<(String, String), Equation>,
    semantics: &[&dyn IrSemantics],
    default_word_bits: u16,
    out: &mut Vec<ExtractedPrimBody>,
) {
    for (body_idx, body) in p.bodies.iter().enumerate() {
        let family = body.family.text.clone();
        let when_desc = render_when(&body.when);

        if body.unverified {
            out.push(ExtractedPrimBody {
                module: module.to_string(),
                prim_name: p.name.text.clone(),
                body_index: body_idx,
                family,
                is_unsafe: true,
                when_desc,
                obligations: vec![],
                skip_reason: Some("marked `unsafe` (trusted boundary)".to_string()),
            });
            continue;
        }

        match build_prim_body_obligations_for_word_bits(module, p, body_idx, body, eqs, semantics, default_word_bits) {
            Ok(obligations) => out.push(ExtractedPrimBody {
                module: module.to_string(),
                prim_name: p.name.text.clone(),
                body_index: body_idx,
                family,
                is_unsafe: false,
                when_desc,
                obligations,
                skip_reason: None,
            }),
            Err(reason) => out.push(ExtractedPrimBody {
                module: module.to_string(),
                prim_name: p.name.text.clone(),
                body_index: body_idx,
                family,
                is_unsafe: false,
                when_desc,
                obligations: vec![],
                skip_reason: Some(reason),
            }),
        }
    }
    if let Ok(cross_obs) = build_cross_target_obligations_for_word_bits(module, p, semantics, default_word_bits) {
        if !cross_obs.is_empty() {
            out.push(ExtractedPrimBody {
                module: module.to_string(),
                prim_name: p.name.text.clone(),
                body_index: p.bodies.len(),
                family: "llvm".to_string(),
                is_unsafe: false,
                when_desc: "cross-target".to_string(),
                obligations: cross_obs,
                skip_reason: None,
            });
        }
    }
}

pub(crate) fn body_word_bits_for(body: &PrimBody, default_word_bits: u16) -> u16 {
    for clause in &body.when {
        if let Term::App(head, args, _) = clause {
            if let Term::Var(vp) = head.as_ref() {
                if vp.name.text == "word-size" {
                    if let Some(Term::Int(n, _)) = args.first() {
                        if n == "32" {
                            return 32;
                        }
                        if n == "64" {
                            return 64;
                        }
                    }
                }
            }
        }
    }
    default_word_bits
}

fn render_when(when: &[Term]) -> String {
    if when.is_empty() {
        return "baseline".to_string();
    }
    when.iter()
        .map(|t| match t {
            Term::App(head, args, _) => {
                let h = match head.as_ref() {
                    Term::Var(v) => v.name.text.clone(),
                    Term::Con(c) => c.parts().join("/"),
                    _ => "?".to_string(),
                };
                let a: Vec<String> = args
                    .iter()
                    .map(|x| match x {
                        Term::Var(v) => v.name.text.clone(),
                        Term::Con(c) => c.parts().join("/"),
                        Term::Int(n, _) => n.clone(),
                        _ => "?".to_string(),
                    })
                    .collect();
                format!("when {h} {}", a.join(" "))
            }
            _ => "when <cond>".to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

type ParamSpec = (String, ScalarInfo, Option<Type>);

fn parse_prim_sig(
    ty: &Type,
    word_bits: u16,
) -> Result<(Vec<ParamSpec>, ScalarInfo, Option<Type>), String> {
    let mut params = Vec::new();
    let mut cur = ty;
    let mut idx = 0usize;
    loop {
        match cur {
            Type::Fun { arg, res, .. } => {
                let (base, pred) = unwrap_refined(arg);
                let info = parse_scalar_type(base, word_bits)?;
                params.push((format!("%{idx}"), info, pred));
                idx += 1;
                cur = res;
            }
            Type::DepFun(name, arg, _, res, _) => {
                let (base, pred) = unwrap_refined(arg);
                let info = parse_scalar_type(base, word_bits)?;
                params.push((name.text.clone(), info, pred));
                idx += 1;
                cur = res;
            }
            _ => break,
        }
    }
    let (base_ty, refinement) = unwrap_refined(cur);
    let ret = parse_scalar_type(base_ty, word_bits)?;
    Ok((params, ret, refinement))
}

fn unwrap_refined(ty: &Type) -> (&Type, Option<Type>) {
    // `{ x: T | P }` is the Draft 0.3 refinement form (surface syntax v2
    // section 5.4): the refined value is its container at runtime, so the
    // ABI class is the container's and the predicate is the refinement's.
    if let Type::Refine { binder, base, pred, .. } = ty {
        // Rebind the predicate's binder to the formal the verifier uses
        // for a parameter's value.
        let mut pred = (**pred).clone();
        if binder.text != "r" {
            let from = binder.text.clone();
            pred.visit_mut(&mut |t| {
                if let Type::Var(n, _) = t {
                    if n.text == from {
                        n.text = "r".to_string();
                    }
                }
            });
        }
        return (base.as_ref(), Some(pred));
    }
    // `refined (pred) Base` parses as `App(App(Var("refined"), pred), Base)`.
    if let Type::App(f, base, _) = ty {
        if let Type::App(head, pred, _) = f.as_ref() {
            if matches!(head.as_ref(), Type::Var(n, _) if n.text == "refined") {
                return (base.as_ref(), Some((**pred).clone()));
            }
        }
        // `InRange lo hi Base` parses as `App(App(App(Con("InRange"), lo), hi), Base)`.
        if let Type::App(f2, hi, sp) = f.as_ref() {
            if let Type::App(head, lo, _) = f2.as_ref() {
                if matches!(head.as_ref(), Type::Con(c, _) if c.segments.last().is_some_and(|s| s.text == "InRange")) {
                    let r_var = Type::Var(crate::ast::Name::new("r", *sp), *sp);
                    let pred = Type::App(
                        Box::new(Type::App(
                            Box::new(Type::App(head.clone(), lo.clone(), *sp)),
                            hi.clone(),
                            *sp,
                        )),
                        Box::new(r_var),
                        *sp,
                    );
                    return (base.as_ref(), Some(pred));
                }
            }
        }
    }
    (ty, None)
}

fn parse_scalar_type(ty: &Type, word_bits: u16) -> Result<ScalarInfo, String> {
    let (base, _) = unwrap_refined(ty);
    match base {
        Type::Con(path, _) => {
            let name = path.segments.last().map(|s| s.text.as_str()).unwrap_or("");
            match name {
                "Bool" => Ok(ScalarInfo {
                    llvm_param_ty: SemTy::Bv(8),
                    signed: false,
                    is_bool: true,
                    is_char: false,
                }),
                "I8" => Ok(ScalarInfo { llvm_param_ty: SemTy::Bv(8), signed: true, is_bool: false, is_char: false }),
                "I16" => Ok(ScalarInfo { llvm_param_ty: SemTy::Bv(16), signed: true, is_bool: false, is_char: false }),
                "I32" => Ok(ScalarInfo { llvm_param_ty: SemTy::Bv(32), signed: true, is_bool: false, is_char: false }),
                "I64" => Ok(ScalarInfo { llvm_param_ty: SemTy::Bv(64), signed: true, is_bool: false, is_char: false }),
                "I128" => Ok(ScalarInfo { llvm_param_ty: SemTy::Bv(128), signed: true, is_bool: false, is_char: false }),
                "U8" => Ok(ScalarInfo { llvm_param_ty: SemTy::Bv(8), signed: false, is_bool: false, is_char: false }),
                "U16" => Ok(ScalarInfo { llvm_param_ty: SemTy::Bv(16), signed: false, is_bool: false, is_char: false }),
                "U32" => Ok(ScalarInfo { llvm_param_ty: SemTy::Bv(32), signed: false, is_bool: false, is_char: false }),
                "U64" => Ok(ScalarInfo { llvm_param_ty: SemTy::Bv(64), signed: false, is_bool: false, is_char: false }),
                "U128" => Ok(ScalarInfo { llvm_param_ty: SemTy::Bv(128), signed: false, is_bool: false, is_char: false }),
                "Usize" => Ok(ScalarInfo {
                    llvm_param_ty: SemTy::Bv(word_bits),
                    signed: false,
                    is_bool: false,
                    is_char: false,
                }),
                "Isize" => Ok(ScalarInfo {
                    llvm_param_ty: SemTy::Bv(word_bits),
                    signed: true,
                    is_bool: false,
                    is_char: false,
                }),
                "F32" => Ok(ScalarInfo {
                    llvm_param_ty: SemTy::Fp(FpFmt::F32),
                    signed: true,
                    is_bool: false,
                    is_char: false,
                }),
                "F64" => Ok(ScalarInfo {
                    llvm_param_ty: SemTy::Fp(FpFmt::F64),
                    signed: true,
                    is_bool: false,
                    is_char: false,
                }),
                "Char" => Ok(ScalarInfo { llvm_param_ty: SemTy::Bv(32), signed: false, is_bool: false, is_char: true }),
                other => Err(format!("non-scalar prim ABI type `{other}`")),
            }
        }
        _ => Err("complex prim ABI type".to_string()),
    }
}

/// Build the conjunction of all parameter refinement preconditions (`refined (P) T`).
fn build_param_precond(
    g: &mut SemGraph,
    param_specs: &[ParamSpec],
    lowered_params: &[(SemParam, NodeId)],
) -> NodeId {
    let mut exact_w: u16 = 66;
    for (_, info, _) in param_specs {
        if let SemTy::Bv(w) = info.llvm_param_ty {
            exact_w = exact_w.max((w + 2).min(128));
        }
    }
    let mut vars: HashMap<String, NodeId> = HashMap::new();
    let mut fp_vars: HashMap<String, (NodeId, FpFmt)> = HashMap::new();
    for ((name, info, _), (_, pnode)) in param_specs.iter().zip(lowered_params.iter()) {
        match info.llvm_param_ty {
            SemTy::Bv(w) => {
                let widened = widen_to(g, *pnode, w, info.signed, exact_w);
                vars.insert(name.clone(), widened);
            }
            SemTy::Fp(fmt) => {
                fp_vars.insert(name.clone(), (*pnode, fmt));
            }
            SemTy::Bool => {}
        }
    }
    let mut acc = g.bool_const(true);
    for (name, info, pred_opt) in param_specs {
        if info.is_char {
            if let Some(&v) = vars.get(name) {
                let hi = g.bv_const(exact_w, 0x10_FFFF);
                let bound = g.bv_ule(v, hi);
                acc = g.and(acc, bound);
            }
        }
        if let Some(pred) = pred_opt {
            // In Cinch parameter refinements, `r` (or the parameter's own name) refers to the parameter.
            let mut local_vars = vars.clone();
            let mut local_fp = fp_vars.clone();
            if let Some(&v) = vars.get(name) {
                local_vars.insert("r".to_string(), v);
            }
            if let Some(&fv) = fp_vars.get(name) {
                local_fp.insert("r".to_string(), fv);
            }
            if let Some(p_bool) = lower_refinement_pred(g, pred, &local_vars, &local_fp, exact_w) {
                acc = g.and(acc, p_bool);
            }
        }
    }
    acc
}

fn widen_to(g: &mut SemGraph, node: NodeId, from_w: u16, signed: bool, to_w: u16) -> NodeId {
    if from_w == to_w {
        node
    } else if signed {
        g.bv_sext(node, to_w)
    } else {
        g.bv_zext(node, to_w)
    }
}

/// Lower a Cinch return refinement predicate (`refined (P) T`) under parameter preconditions.
fn build_refinement_obligation(
    full_name: &str,
    lowered: &SemProgram,
    param_specs: &[ParamSpec],
    ret_info: ScalarInfo,
    pred: &Type,
) -> Option<Obligation> {
    let (res_node, res_poison) = lowered.result.as_scalar()?;
    let mut g = lowered.graph.clone();

    let mut max_w: u16 = match ret_info.llvm_param_ty {
        SemTy::Bv(w) => w,
        SemTy::Fp(_) => 64,
        _ => return None,
    };
    for (_, info, _) in param_specs {
        if let SemTy::Bv(w) = info.llvm_param_ty {
            max_w = max_w.max(w);
        }
    }
    let exact_w = (max_w + 2).min(128);

    let mut vars: HashMap<String, NodeId> = HashMap::new();
    let mut fp_vars: HashMap<String, (NodeId, FpFmt)> = HashMap::new();
    for ((name, info, _), (_, pnode)) in param_specs.iter().zip(lowered.params.iter()) {
        match info.llvm_param_ty {
            SemTy::Bv(w) => {
                let widened = widen_to(&mut g, *pnode, w, info.signed, exact_w);
                vars.insert(name.clone(), widened);
            }
            SemTy::Fp(fmt) => {
                fp_vars.insert(name.clone(), (*pnode, fmt));
            }
            SemTy::Bool => {}
        }
    }
    match ret_info.llvm_param_ty {
        SemTy::Bv(_) => {
            let ret_w = g.bv_width(res_node);
            let r_widened = widen_to(&mut g, res_node, ret_w, ret_info.signed, exact_w);
            vars.insert("r".to_string(), r_widened);
        }
        SemTy::Fp(fmt) => {
            fp_vars.insert("r".to_string(), (res_node, fmt));
        }
        SemTy::Bool => return None,
    }

    let precond = build_param_precond(&mut g, param_specs, &lowered.params);
    let pred_bool = lower_refinement_pred(&mut g, pred, &vars, &fp_vars, exact_w)?;
    let not_ub = g.not(lowered.ub_cond);
    let not_p = g.not(res_poison);
    let wd = g.and(not_ub, not_p);
    let body_ok = g.and(wd, pred_bool);
    let goal = g.implies(precond, body_ok);

    let desc = render_type_pred(pred);
    let params: Vec<SemParam> = lowered.params.iter().map(|(p, _)| p.clone()).collect();
    Some(Obligation::new(
        format!("{full_name}::refinement"),
        lowered.semantics_id.clone(),
        ObligationKind::Refinement { description: desc },
        params,
        g,
        goal,
    ))
}

#[crate::grows_stack]
fn lower_refinement_fp(
    g: &mut SemGraph,
    expr: &Type,
    fp_vars: &HashMap<String, (NodeId, FpFmt)>,
    hint_fmt: Option<FpFmt>,
) -> Option<(NodeId, FpFmt)> {
    match expr {
        Type::Var(n, _) => fp_vars.get(&n.text).copied(),
        Type::Num(s, _) => {
            let fmt = hint_fmt?;
            let v: i128 = s.parse().ok()?;
            let bits = match fmt {
                FpFmt::F32 => (v as f32).to_bits() as u64,
                FpFmt::F64 => (v as f64).to_bits(),
            };
            Some((g.fp_const(fmt, bits), fmt))
        }
        Type::App(op, arg, _) => {
            if matches!(op.as_ref(), Type::Var(n, _) if n.text == "-") {
                let (inner, fmt) = lower_refinement_fp(g, arg, fp_vars, hint_fmt)?;
                return Some((g.fp_neg(inner), fmt));
            }
            None
        }
        _ => None,
    }
}

#[crate::grows_stack]
fn lower_refinement_pred(
    g: &mut SemGraph,
    pred: &Type,
    vars: &HashMap<String, NodeId>,
    fp_vars: &HashMap<String, (NodeId, FpFmt)>,
    exact_w: u16,
) -> Option<NodeId> {
    if let Type::App(f, rhs, _) = pred {
        if let Type::App(op, lhs, _) = f.as_ref() {
            if let Type::Var(op_name, _) = op.as_ref() {
                match op_name.text.as_str() {
                    "&&" => {
                        let a = lower_refinement_pred(g, lhs, vars, fp_vars, exact_w)?;
                        let b = lower_refinement_pred(g, rhs, vars, fp_vars, exact_w)?;
                        return Some(g.and(a, b));
                    }
                    "||" => {
                        let a = lower_refinement_pred(g, lhs, vars, fp_vars, exact_w)?;
                        let b = lower_refinement_pred(g, rhs, vars, fp_vars, exact_w)?;
                        return Some(g.or(a, b));
                    }
                    "==" | "/=" | "<=" | "<" | ">=" | ">" => {
                        if let (Some(a), Some(b)) = (
                            lower_refinement_int(g, lhs, vars, exact_w),
                            lower_refinement_int(g, rhs, vars, exact_w),
                        ) {
                            return Some(match op_name.text.as_str() {
                                "==" => g.bv_eq(a, b),
                                "/=" => {
                                    let eq = g.bv_eq(a, b);
                                    g.not(eq)
                                }
                                "<=" => g.bv_sle(a, b),
                                "<" => g.bv_slt(a, b),
                                ">=" => g.bv_sle(b, a),
                                ">" => g.bv_slt(b, a),
                                _ => unreachable!(),
                            });
                        }
                        // Floating-point comparison (`0 <= r`, `r <= 10`, etc.).
                        let fmt_hint = lower_refinement_fp(g, lhs, fp_vars, None)
                            .or_else(|| lower_refinement_fp(g, rhs, fp_vars, None))
                            .map(|(_, fmt)| fmt);
                        if let Some(fmt) = fmt_hint {
                            if let (Some((fa, _)), Some((fb, _))) = (
                                lower_refinement_fp(g, lhs, fp_vars, Some(fmt)),
                                lower_refinement_fp(g, rhs, fp_vars, Some(fmt)),
                            ) {
                                let fp_pred = match op_name.text.as_str() {
                                    "==" => FpPred::Oeq,
                                    "/=" => FpPred::Une,
                                    "<=" => FpPred::Ole,
                                    "<" => FpPred::Olt,
                                    ">=" => FpPred::Oge,
                                    ">" => FpPred::Ogt,
                                    _ => unreachable!(),
                                };
                                return Some(g.fp_cmp(fp_pred, fa, fb));
                            }
                        }
                        return None;
                    }
                    _ => {}
                }
            }
        }
        // `Not p`
        if matches!(f.as_ref(), Type::Con(c, _) if c.segments.last().is_some_and(|s| s.text == "Not"))
            || matches!(f.as_ref(), Type::Var(n, _) if n.text == "not")
        {
            let inner = lower_refinement_pred(g, rhs, vars, fp_vars, exact_w)?;
            return Some(g.not(inner));
        }
        // `NotNaN x`
        if matches!(f.as_ref(), Type::Con(c, _) if c.segments.last().is_some_and(|s| s.text == "NotNaN")) {
            let (fx, _) = lower_refinement_fp(g, rhs, fp_vars, None)?;
            let is_nan = g.fp_is_nan(fx);
            return Some(g.not(is_nan));
        }
        // `Finite x`
        if matches!(f.as_ref(), Type::Con(c, _) if c.segments.last().is_some_and(|s| s.text == "Finite")) {
            let (fx, _) = lower_refinement_fp(g, rhs, fp_vars, None)?;
            return Some(g.fp_is_finite(fx));
        }
        // `Positive x` (`x > 0.0`)
        if matches!(f.as_ref(), Type::Con(c, _) if c.segments.last().is_some_and(|s| s.text == "Positive")) {
            if let Some((fx, fmt)) = lower_refinement_fp(g, rhs, fp_vars, None) {
                let zero = g.fp_const(fmt, 0);
                return Some(g.fp_cmp(FpPred::Ogt, fx, zero));
            }
        }
        // `NonNegative x` (`x >= 0.0`)
        if matches!(f.as_ref(), Type::Con(c, _) if c.segments.last().is_some_and(|s| s.text == "NonNegative")) {
            if let Some((fx, fmt)) = lower_refinement_fp(g, rhs, fp_vars, None) {
                let zero = g.fp_const(fmt, 0);
                return Some(g.fp_cmp(FpPred::Oge, fx, zero));
            }
        }
        // `NonZero x` on float (`x != 0.0 && NotNaN x`, i.e., IEEE `one`)
        if matches!(f.as_ref(), Type::Con(c, _) if c.segments.last().is_some_and(|s| s.text == "NonZero")) {
            if let Some((fx, fmt)) = lower_refinement_fp(g, rhs, fp_vars, None) {
                let zero = g.fp_const(fmt, 0);
                return Some(g.fp_cmp(FpPred::One, fx, zero));
            }
        }
        // `InRange lo hi x`: `App(App(App(Con("InRange"), lo), hi), x)`
        if let Type::App(f2, hi, _) = f.as_ref() {
            if let Type::App(head, lo, _) = f2.as_ref() {
                if matches!(head.as_ref(), Type::Con(c, _) if c.segments.last().is_some_and(|s| s.text == "InRange")) {
                    if let (Some(vlo), Some(vhi), Some(vx)) = (
                        lower_refinement_int(g, lo, vars, exact_w),
                        lower_refinement_int(g, hi, vars, exact_w),
                        lower_refinement_int(g, rhs, vars, exact_w),
                    ) {
                        let c1 = g.bv_sle(vlo, vx);
                        let c2 = g.bv_sle(vx, vhi);
                        return Some(g.and(c1, c2));
                    }
                    if let Some((fx, fmt)) = lower_refinement_fp(g, rhs, fp_vars, None) {
                        let (flo, _) = lower_refinement_fp(g, lo, fp_vars, Some(fmt))?;
                        let (fhi, _) = lower_refinement_fp(g, hi, fp_vars, Some(fmt))?;
                        let c1 = g.fp_cmp(FpPred::Ole, flo, fx);
                        let c2 = g.fp_cmp(FpPred::Ole, fx, fhi);
                        return Some(g.and(c1, c2));
                    }
                }
            }
        }
    }
    None
}

#[crate::grows_stack]
fn lower_refinement_int(
    g: &mut SemGraph,
    expr: &Type,
    vars: &HashMap<String, NodeId>,
    exact_w: u16,
) -> Option<NodeId> {
    match expr {
        Type::Var(n, _) => vars.get(&n.text).copied(),
        Type::Num(s, _) => {
            let v: u128 = if let Some(rest) = s.strip_prefix('-') {
                rest.parse::<u128>().ok()?.wrapping_neg()
            } else {
                s.parse::<u128>().ok()?
            };
            Some(g.bv_const(exact_w, v))
        }
        Type::App(op, arg, _) => {
            if matches!(op.as_ref(), Type::Var(n, _) if n.text == "-") {
                let inner = lower_refinement_int(g, arg, vars, exact_w)?;
                return Some(g.bv_neg(inner));
            }
            None
        }
        _ => None,
    }
}

#[crate::grows_stack]
fn render_type_pred(ty: &Type) -> String {
    match ty {
        Type::Var(n, _) => n.text.clone(),
        Type::Con(c, _) => c.segments.last().map(|s| s.text.clone()).unwrap_or_default(),
        Type::Num(s, _) => s.clone(),
        Type::App(f, a, _) => {
            if let Type::App(op, l, _) = f.as_ref() {
                if let Type::Var(n, _) = op.as_ref() {
                    if matches!(n.text.as_str(), "&&" | "||" | "==" | "/=" | "<" | "<=" | ">" | ">=") {
                        return format!("({} {} {})", render_type_pred(l), n.text, render_type_pred(a));
                    }
                }
            }
            format!("({} {})", render_type_pred(f), render_type_pred(a))
        }
        _ => "<pred>".to_string(),
    }
}

// =========================================================================
// Source-Level `spec <expr>` Lowering into `SemGraph`
// =========================================================================

/// Shape of a bit-vector/Bool/POD-record value modeled by `bv_decide` and `rewrite ... justify verify`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpecTypeShape {
    Scalar(SemTy, bool),
    Record(String),
    Unit,
}

/// Field layout of a POD `record` type whose fields can be symbolically modeled.
#[derive(Clone, Debug)]
pub struct SpecRecordDef {
    pub ctor: String,
    pub fields: Vec<(String, SpecTypeShape)>,
}

#[derive(crate::StackClone, Debug)]
enum SpecVal {
    Scalar { node: NodeId, signed: bool },
    Record { ctor: String, fields: Vec<(String, SpecVal)> },
    Unit,
}

impl SpecVal {
    fn scalar(node: NodeId, signed: bool) -> Self {
        Self::Scalar { node, signed }
    }

    fn as_scalar(&self) -> Result<(NodeId, bool), String> {
        match self {
            SpecVal::Scalar { node, signed } => Ok((*node, *signed)),
            SpecVal::Record { ctor, .. } => Err(format!("expected scalar value, got record `{ctor}`")),
            SpecVal::Unit => Err("expected scalar value, got `()`".to_string()),
        }
    }
}

/// Symbolic byte-addressed memory for constant-offset DMA `raw-load-*` / `raw-store-*`
/// store-to-load forwarding inside bit-vector verification.
#[derive(Clone, Debug, Default)]
struct SpecMem {
    bytes: HashMap<(NodeId, i64), NodeId>,
    next_param: usize,
    extra_params: Vec<SemParam>,
}

impl SpecMem {
    #[crate::grows_stack]
    fn new(next_param: usize) -> Self {
        Self {
            bytes: HashMap::new(),
            next_param,
            extra_params: Vec::new(),
        }
    }

    #[crate::grows_stack]
    fn split_base_offset(g: &SemGraph, id: NodeId) -> (NodeId, i64) {
        match g.op(id) {
            SemOp::BvAdd(a, b) => {
                if let SemOp::BvConst { bits, .. } = g.op(*b) {
                    let (base, off) = Self::split_base_offset(g, *a);
                    return (base, off.wrapping_add(*bits as i64));
                }
                if let SemOp::BvConst { bits, .. } = g.op(*a) {
                    let (base, off) = Self::split_base_offset(g, *b);
                    return (base, off.wrapping_add(*bits as i64));
                }
                (id, 0)
            }
            SemOp::BvSub(a, b) => {
                if let SemOp::BvConst { bits, .. } = g.op(*b) {
                    let (base, off) = Self::split_base_offset(g, *a);
                    return (base, off.wrapping_sub(*bits as i64));
                }
                (id, 0)
            }
            _ => (id, 0),
        }
    }

    fn load_byte(&mut self, g: &mut SemGraph, base: NodeId, off: i64) -> NodeId {
        if let Some(&b) = self.bytes.get(&(base, off)) {
            return b;
        }
        let idx = self.next_param;
        self.next_param += 1;
        let name = format!("mem_b{}_{}", base.0, off);
        let node = g.param(idx, name.clone(), SemTy::Bv(8));
        self.extra_params.push(SemParam {
            index: idx,
            name,
            ty: SemTy::Bv(8),
            signed: false,
        });
        self.bytes.insert((base, off), node);
        node
    }

    fn store_le(&mut self, g: &mut SemGraph, addr: NodeId, val: NodeId, nbytes: usize) {
        let (base, off) = Self::split_base_offset(g, addr);
        for i in 0..nbytes {
            let lo = (i * 8) as u16;
            let hi = lo + 7;
            let byte = if nbytes == 1 { val } else { g.bv_extract(val, hi, lo) };
            self.bytes.insert((base, off.wrapping_add(i as i64)), byte);
        }
    }

    fn load_le(&mut self, g: &mut SemGraph, addr: NodeId, nbytes: usize) -> NodeId {
        let (base, off) = Self::split_base_offset(g, addr);
        let mut acc = self.load_byte(g, base, off);
        for i in 1..nbytes {
            let b = self.load_byte(g, base, off.wrapping_add(i as i64));
            acc = g.bv_concat(b, acc);
        }
        acc
    }

    fn merge_branches(&mut self, g: &mut SemGraph, cond: NodeId, mut then_mem: SpecMem, mut else_mem: SpecMem) {
        let mut keys: Vec<(NodeId, i64)> = Vec::new();
        for &k in then_mem.bytes.keys() {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
        for &k in else_mem.bytes.keys() {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
        self.next_param = then_mem.next_param.max(else_mem.next_param);
        for p in then_mem.extra_params.drain(..) {
            if !self.extra_params.iter().any(|x| x.index == p.index) {
                self.extra_params.push(p);
            }
        }
        for p in else_mem.extra_params.drain(..) {
            if !self.extra_params.iter().any(|x| x.index == p.index) {
                self.extra_params.push(p);
            }
        }
        let mut merged = HashMap::with_capacity(keys.len());
        for (base, off) in keys {
            let bt = then_mem.bytes.get(&(base, off)).copied().unwrap_or_else(|| self.load_byte(g, base, off));
            let be = else_mem.bytes.get(&(base, off)).copied().unwrap_or_else(|| self.load_byte(g, base, off));
            merged.insert((base, off), g.ite(cond, bt, be));
        }
        self.bytes = merged;
    }
}

struct SpecCtx<'a> {
    word_bits: u16,
    fn_defs: &'a HashMap<String, SpecFnDef<'a>>,
    record_defs: &'a HashMap<String, SpecRecordDef>,
    field_to_record: HashMap<String, String>,
    mem: SpecMem,
}

impl<'a> SpecCtx<'a> {
    #[crate::grows_stack]
    fn new(
        word_bits: u16,
        fn_defs: &'a HashMap<String, SpecFnDef<'a>>,
        record_defs: &'a HashMap<String, SpecRecordDef>,
        next_param: usize,
    ) -> Self {
        let mut field_to_record = HashMap::new();
        for (rname, rdef) in record_defs {
            for (fname, _) in &rdef.fields {
                field_to_record.insert(fname.clone(), rname.clone());
            }
        }
        Self {
            word_bits,
            fn_defs,
            record_defs,
            field_to_record,
            mem: SpecMem::new(next_param),
        }
    }

    fn lookup_record(&self, name: &str) -> Option<&'a SpecRecordDef> {
        let short = name.rsplit('.').next().unwrap_or(name);
        self.record_defs.get(name).or_else(|| self.record_defs.get(short))
    }

    fn lookup_fn(&self, name: &str) -> Option<&'a SpecFnDef<'a>> {
        let short = name.rsplit('.').next().unwrap_or(name);
        self.fn_defs.get(name).or_else(|| self.fn_defs.get(short))
    }
}

#[crate::grows_stack]
fn alloc_shape_param(
    g: &mut SemGraph,
    prefix: &str,
    shape: &SpecTypeShape,
    record_defs: &HashMap<String, SpecRecordDef>,
    sem_params: &mut Vec<SemParam>,
    depth: u32,
) -> Result<SpecVal, String> {
    match shape {
        SpecTypeShape::Scalar(ty, signed) => {
            let idx = sem_params.len();
            let node = g.param(idx, prefix.to_string(), *ty);
            sem_params.push(SemParam {
                index: idx,
                name: prefix.to_string(),
                ty: *ty,
                signed: *signed,
            });
            Ok(SpecVal::Scalar { node, signed: *signed })
        }
        SpecTypeShape::Unit => Ok(SpecVal::Unit),
        SpecTypeShape::Record(rname) => {
            if depth == 0 {
                return Err(format!("recursive record `{rname}` cannot be bit-blasted"));
            }
            let short = rname.rsplit('.').next().unwrap_or(rname);
            let rdef = record_defs
                .get(rname)
                .or_else(|| record_defs.get(short))
                .ok_or_else(|| format!("unknown record `{rname}` in bit-vector parameter allocation"))?;
            let mut fields = Vec::with_capacity(rdef.fields.len());
            for (fname, fshape) in &rdef.fields {
                let fval = alloc_shape_param(
                    g,
                    &format!("{prefix}.{fname}"),
                    fshape,
                    record_defs,
                    sem_params,
                    depth - 1,
                )?;
                fields.push((fname.clone(), fval));
            }
            Ok(SpecVal::Record {
                ctor: rdef.ctor.clone(),
                fields,
            })
        }
    }
}

#[crate::grows_stack]
fn spec_val_eq(g: &mut SemGraph, a: &SpecVal, b: &SpecVal) -> Result<NodeId, String> {
    match (a, b) {
        (SpecVal::Unit, SpecVal::Unit) => Ok(g.bool_const(true)),
        (SpecVal::Scalar { node: na, .. }, SpecVal::Scalar { node: nb, .. }) => {
            match (g.ty(*na), g.ty(*nb)) {
                (SemTy::Bool, SemTy::Bool) => Ok(g.iff(*na, *nb)),
                (SemTy::Bv(w1), SemTy::Bv(w2)) if w1 == w2 => Ok(g.bv_eq(*na, *nb)),
                (t1, t2) => Err(format!("mismatched semantic types in equality: {t1} vs {t2}")),
            }
        }
        (
            SpecVal::Record { ctor: ca, fields: fa },
            SpecVal::Record { ctor: cb, fields: fb },
        ) => {
            if ca != cb || fa.len() != fb.len() {
                return Err(format!("mismatched record types in equality: `{ca}` vs `{cb}`"));
            }
            let mut acc = g.bool_const(true);
            for ((na, va), (nb, vb)) in fa.iter().zip(fb.iter()) {
                if na != nb {
                    return Err(format!("mismatched record field `{na}` vs `{nb}`"));
                }
                let eq = spec_val_eq(g, va, vb)?;
                acc = g.and(acc, eq);
            }
            Ok(acc)
        }
        _ => Err("cannot compare scalar and record values for equality".to_string()),
    }
}

#[crate::grows_stack]
fn spec_val_ite(g: &mut SemGraph, cond: NodeId, th: &SpecVal, el: &SpecVal) -> Result<SpecVal, String> {
    match (th, el) {
        (SpecVal::Unit, SpecVal::Unit) => Ok(SpecVal::Unit),
        (SpecVal::Scalar { node: nt, signed: st }, SpecVal::Scalar { node: ne, .. }) => {
            if g.ty(*nt) != g.ty(*ne) {
                return Err(format!(
                    "mismatched branch semantic types in `if`: {} vs {}",
                    g.ty(*nt),
                    g.ty(*ne)
                ));
            }
            Ok(SpecVal::Scalar {
                node: g.ite(cond, *nt, *ne),
                signed: *st,
            })
        }
        (
            SpecVal::Record { ctor: ct, fields: ft },
            SpecVal::Record { ctor: ce, fields: fe },
        ) => {
            if ct != ce || ft.len() != fe.len() {
                return Err(format!("mismatched record branch types in `if`: `{ct}` vs `{ce}`"));
            }
            let mut out = Vec::with_capacity(ft.len());
            for ((nt, vt), (_, ve)) in ft.iter().zip(fe.iter()) {
                out.push((nt.clone(), spec_val_ite(g, cond, vt, ve)?));
            }
            Ok(SpecVal::Record {
                ctor: ct.clone(),
                fields: out,
            })
        }
        _ => Err("mismatched scalar/record branch shapes in `if`".to_string()),
    }
}

fn spec_val_shape_hint(g: &SemGraph, v: &SpecVal) -> Option<SpecTypeShape> {
    match v {
        SpecVal::Scalar { node, signed } => Some(SpecTypeShape::Scalar(g.ty(*node), *signed)),
        SpecVal::Record { ctor, .. } => Some(SpecTypeShape::Record(ctor.clone())),
        SpecVal::Unit => Some(SpecTypeShape::Unit),
    }
}

/// Build a `RewriteEquiv` obligation proving `lhs == rhs` for a `rewrite ... justify verify` rule.
pub fn build_rewrite_obligation(
    module: &str,
    rule_name: &str,
    binders: &[(String, SemTy, bool)],
    ret_ty: (SemTy, bool),
    match_tm: &Term,
    replace_tm: &Term,
) -> Result<Obligation, String> {
    build_rewrite_obligation_for_word_bits(module, rule_name, binders, ret_ty, match_tm, replace_tm, 64)
}

/// Optional pure module function definitions `(params, param_hints, body)` that
/// `lower_spec_term_ctx` can unfold with bounded fuel when verifying
/// `rewrite ... justify verify` and `by bv_decide` proofs directly against real module implementations.
pub struct SpecFnDef<'a> {
    pub params: Vec<String>,
    pub param_hints: Vec<Option<SpecTypeShape>>,
    pub ret_hint: Option<SpecTypeShape>,
    pub body: &'a Term,
}

/// Build a `RewriteEquiv` obligation using `word_bits` (32 or 64) for `Usize`/`Isize` ops,
/// optionally unfolding pure module functions from `fn_defs` directly into the `SemGraph`.
pub fn build_rewrite_obligation_for_word_bits(
    module: &str,
    rule_name: &str,
    binders: &[(String, SemTy, bool)],
    ret_ty: (SemTy, bool),
    match_tm: &Term,
    replace_tm: &Term,
    word_bits: u16,
) -> Result<Obligation, String> {
    let empty: HashMap<String, SpecFnDef<'_>> = HashMap::new();
    build_rewrite_obligation_with_defs(
        module,
        rule_name,
        binders,
        ret_ty,
        match_tm,
        replace_tm,
        &empty,
        word_bits,
    )
}

/// Build a `RewriteEquiv` obligation that can unfold pure scalar module functions
/// from `fn_defs` directly into the bit-vector `SemGraph` (proved via LRAT `KernelCert`).
pub fn build_rewrite_obligation_with_defs(
    module: &str,
    rule_name: &str,
    binders: &[(String, SemTy, bool)],
    ret_ty: (SemTy, bool),
    match_tm: &Term,
    replace_tm: &Term,
    fn_defs: &HashMap<String, SpecFnDef<'_>>,
    word_bits: u16,
) -> Result<Obligation, String> {
    let empty_recs: HashMap<String, SpecRecordDef> = HashMap::new();
    let shape_binders: Vec<(String, SpecTypeShape)> = binders
        .iter()
        .map(|(n, ty, s)| (n.clone(), SpecTypeShape::Scalar(*ty, *s)))
        .collect();
    build_rewrite_obligation_with_defs_and_records(
        module,
        rule_name,
        &shape_binders,
        &SpecTypeShape::Scalar(ret_ty.0, ret_ty.1),
        match_tm,
        replace_tm,
        fn_defs,
        &empty_recs,
        word_bits,
    )
}

/// Build a `RewriteEquiv` obligation supporting scalar, POD record, bounded-loop,
/// SIMD lane, and symbolic byte-level DMA unfolding.
#[allow(clippy::too_many_arguments)]
pub fn build_rewrite_obligation_with_defs_and_records(
    module: &str,
    rule_name: &str,
    binders: &[(String, SpecTypeShape)],
    ret_shape: &SpecTypeShape,
    match_tm: &Term,
    replace_tm: &Term,
    fn_defs: &HashMap<String, SpecFnDef<'_>>,
    record_defs: &HashMap<String, SpecRecordDef>,
    word_bits: u16,
) -> Result<Obligation, String> {
    let mut g = SemGraph::new();
    let mut env: HashMap<String, SpecVal> = HashMap::new();
    let mut sem_params = Vec::new();
    for (name, shape) in binders {
        let v = alloc_shape_param(&mut g, name, shape, record_defs, &mut sem_params, 8)?;
        env.insert(name.clone(), v);
    }
    let mut ctx = SpecCtx::new(word_bits, fn_defs, record_defs, sem_params.len());
    let lhs = lower_spec_term_ctx(&mut g, match_tm, &env, Some(ret_shape), &mut ctx, 64)?;
    // Reset memory to fresh symbolic initial state for RHS if LHS wrote memory?
    // Wait: both LHS and RHS are pure terms or share initial memory; reset only writes while preserving
    // any initial unread symbolic bytes allocated on reads so LHS and RHS observe the same initial memory.
    let rhs = lower_spec_term_ctx(&mut g, replace_tm, &env, Some(ret_shape), &mut ctx, 64)?;
    let goal = spec_val_eq(&mut g, &lhs, &rhs).map_err(|e| {
        format!("rewrite `{module}.{rule_name}`: {e}")
    })?;
    sem_params.extend(ctx.mem.extra_params);
    Ok(Obligation::new(
        format!("{module}.rewrite.{rule_name}::equiv"),
        "cinch-rewrite-sem@1",
        ObligationKind::RewriteEquiv {
            rule_name: format!("{module}.{rule_name}"),
        },
        sem_params,
        g,
        goal,
    ))
}

/// Build a bit-vector LRAT `Obligation` for `by bv_decide` directly from a checked
/// Cinch `PTerm` goal and in-scope hypotheses, unfolding real pure/POD/loop/SIMD functions.
/// Returns `(obligation, used_hypothesis_indices)`.
#[allow(clippy::too_many_arguments)]
pub fn build_prop_bv_obligation(
    module: &str,
    locals: &[(LocalId, Option<String>, SpecTypeShape)],
    hypotheses: &[(usize, &PTerm)],
    goal_prop: &PTerm,
    fn_defs: &HashMap<String, SpecFnDef<'_>>,
    record_defs: &HashMap<String, SpecRecordDef>,
    word_bits: u16,
) -> Result<(Obligation, Vec<usize>), String> {
    let mut g = SemGraph::new();
    let mut local_env: HashMap<LocalId, SpecVal> = HashMap::new();
    let mut name_env: HashMap<String, SpecVal> = HashMap::new();
    let mut sem_params = Vec::new();
    for (lid, name, shape) in locals {
        let diagnostic = format!("@value[{}]", lid.0);
        if let Ok(v) = alloc_shape_param(&mut g, name.as_deref().unwrap_or(&diagnostic), shape, record_defs, &mut sem_params, 8) {
            local_env.insert(*lid, v.clone());
            // Only lexical bindings may populate the spelling environment.
            // Declaration-wide local IDs have no name in this proof's scope.
            if let Some(name) = name {
                name_env.insert(name.clone(), v);
            }
        }
    }
    let mut ctx = SpecCtx::new(word_bits, fn_defs, record_defs, sem_params.len());
    let mut precond = g.bool_const(true);
    let mut used = Vec::new();
    for &(ev_idx, hyp) in hypotheses {
        if let Ok(hnode) = lower_pterm_bv(&mut g, hyp, &local_env, &name_env, &mut ctx, 64) {
            precond = g.and(precond, hnode);
            used.push(ev_idx);
        }
    }
    let goal_node = lower_pterm_bv(&mut g, goal_prop, &local_env, &name_env, &mut ctx, 64)?;
    let full_goal = g.implies(precond, goal_node);
    sem_params.extend(ctx.mem.extra_params);
    let ob = Obligation::new(
        format!("{module}.bv_decide::goal"),
        "cinch-bv-decide@1",
        ObligationKind::RewriteEquiv {
            rule_name: format!("{module}.bv_decide"),
        },
        sem_params,
        g,
        full_goal,
    );
    Ok((ob, used))
}

#[crate::grows_stack]
fn lower_pterm_bv(
    g: &mut SemGraph,
    p: &PTerm,
    local_env: &HashMap<LocalId, SpecVal>,
    name_env: &HashMap<String, SpecVal>,
    ctx: &mut SpecCtx<'_>,
    fuel: u32,
) -> Result<NodeId, String> {
    match p {
        PTerm::Lit(b) => Ok(g.bool_const(*b)),
        PTerm::Not(inner) => {
            let v = lower_pterm_bv(g, inner, local_env, name_env, ctx, fuel)?;
            Ok(g.not(v))
        }
        PTerm::And(a, b) => {
            let va = lower_pterm_bv(g, a, local_env, name_env, ctx, fuel)?;
            let vb = lower_pterm_bv(g, b, local_env, name_env, ctx, fuel)?;
            Ok(g.and(va, vb))
        }
        PTerm::Or(a, b) => {
            let va = lower_pterm_bv(g, a, local_env, name_env, ctx, fuel)?;
            let vb = lower_pterm_bv(g, b, local_env, name_env, ctx, fuel)?;
            Ok(g.or(va, vb))
        }
        PTerm::Eq(a, b) => {
            let (va, vb) = lower_iterm_pair_bv(g, a, b, local_env, name_env, ctx, fuel)?;
            spec_val_eq(g, &va, &vb)
        }
        PTerm::Cmp(op, a, b) => {
            let (va, vb) = lower_iterm_pair_bv(g, a, b, local_env, name_env, ctx, fuel)?;
            match op {
                IdxCmp::Eq => spec_val_eq(g, &va, &vb),
                IdxCmp::Ne => {
                    let eq = spec_val_eq(g, &va, &vb)?;
                    Ok(g.not(eq))
                }
                IdxCmp::Lt | IdxCmp::Le | IdxCmp::Gt | IdxCmp::Ge => {
                    let (na, sa) = va.as_scalar()?;
                    let (nb, _) = vb.as_scalar()?;
                    Ok(match op {
                        IdxCmp::Lt => if sa { g.bv_slt(na, nb) } else { g.bv_ult(na, nb) },
                        IdxCmp::Le => if sa { g.bv_sle(na, nb) } else { g.bv_ule(na, nb) },
                        IdxCmp::Gt => if sa { g.bv_slt(nb, na) } else { g.bv_ult(nb, na) },
                        IdxCmp::Ge => if sa { g.bv_sle(nb, na) } else { g.bv_ule(nb, na) },
                        _ => unreachable!(),
                    })
                }
            }
        }
        PTerm::Pred(PredFn::NonZero, a) => {
            let va = lower_iterm_bv(g, a, local_env, name_env, None, ctx, fuel)?;
            let (na, _) = va.as_scalar()?;
            let w = g.bv_width(na);
            let z = g.bv_const(w, 0);
            let eqz = g.bv_eq(na, z);
            Ok(g.not(eqz))
        }
        other => Err(format!("unsupported proposition form in `bv_decide`: {other:?}")),
    }
}

fn lower_iterm_pair_bv(
    g: &mut SemGraph,
    a: &ITerm,
    b: &ITerm,
    local_env: &HashMap<LocalId, SpecVal>,
    name_env: &HashMap<String, SpecVal>,
    ctx: &mut SpecCtx<'_>,
    fuel: u32,
) -> Result<(SpecVal, SpecVal), String> {
    // If LHS is a bare number literal and RHS carries a concrete bit-width, lower RHS first
    // so the literal inherits RHS's width/signedness hint (e.g. `Eq 0 (bit-and-u32 x 31)`).
    if matches!(a, ITerm::Num(_)) && !matches!(b, ITerm::Num(_)) {
        let vb = lower_iterm_bv(g, b, local_env, name_env, None, ctx, fuel)?;
        let hint = spec_val_shape_hint(g, &vb);
        let va = lower_iterm_bv(g, a, local_env, name_env, hint.as_ref(), ctx, fuel)?;
        Ok((va, vb))
    } else {
        let va = lower_iterm_bv(g, a, local_env, name_env, None, ctx, fuel)?;
        let hint = spec_val_shape_hint(g, &va);
        let vb = lower_iterm_bv(g, b, local_env, name_env, hint.as_ref(), ctx, fuel)?;
        Ok((va, vb))
    }
}

#[crate::grows_stack]
fn lower_iterm_bv(
    g: &mut SemGraph,
    it: &ITerm,
    local_env: &HashMap<LocalId, SpecVal>,
    name_env: &HashMap<String, SpecVal>,
    hint: Option<&SpecTypeShape>,
    ctx: &mut SpecCtx<'_>,
    fuel: u32,
) -> Result<SpecVal, String> {
    match it {
        ITerm::LocalValue(lid) => local_env
            .get(lid)
            .cloned()
            .ok_or_else(|| format!("local value {lid:?} is not a bit-vector/POD value for `bv_decide`")),
        ITerm::Var(name) => {
            if let Some(v) = name_env.get(name.as_str()) {
                return Ok(v.clone());
            }
            lower_nullary_name_bv(g, name.as_str(), hint, ctx, fuel)
        }
        ITerm::Num(digits) => {
            let v: i128 = digits
                .as_str()
                .parse()
                .map_err(|_| format!("invalid integer literal `{}` in `bv_decide`", digits.as_str()))?;
            let (w, signed) = match hint {
                Some(SpecTypeShape::Scalar(SemTy::Bv(w), sgn)) => (*w, *sgn),
                _ => (64, v < 0),
            };
            Ok(SpecVal::scalar(g.bv_const(w, v as u128), signed))
        }
        ITerm::Fn(head) => lower_nullary_name_bv(g, head.as_str(), hint, ctx, fuel),
        ITerm::Inst(call) => match &call.head {
            crate::types::IndexHead::Function(head) => {
                lower_nullary_name_bv(g, head.as_str(), hint, ctx, fuel)
            }
            _ => Err("unsupported instantiated index head in `bv_decide`".to_string()),
        },
        ITerm::Bin(op, a, b) => {
            let va = lower_iterm_bv(g, a, local_env, name_env, hint, ctx, fuel)?;
            let (na, sa) = va.as_scalar()?;
            let vb_hint = SpecTypeShape::Scalar(g.ty(na), sa);
            let vb = lower_iterm_bv(g, b, local_env, name_env, Some(&vb_hint), ctx, fuel)?;
            let (nb, _) = vb.as_scalar()?;
            let node = match op {
                IdxOp::Add => g.bv_add(na, nb),
                IdxOp::Sub => g.bv_sub(na, nb),
                IdxOp::Mul => g.bv_mul(na, nb),
            };
            Ok(SpecVal::scalar(node, sa))
        }
        ITerm::App(head, args) => {
            // Flatten nested ITerm::App
            let mut flat: Vec<&ITerm> = Vec::new();
            let mut cur = head.as_ref();
            let mut stack: Vec<&[ITerm]> = vec![args.as_slice()];
            while let ITerm::App(h2, a2) = cur {
                stack.push(a2.as_slice());
                cur = h2.as_ref();
            }
            for s in stack.into_iter().rev() {
                flat.extend(s.iter());
            }
            let raw_name = match cur {
                ITerm::Fn(h) => h.as_str(),
                ITerm::Var(v) => v.as_str(),
                ITerm::Inst(call) => match &call.head {
                    crate::types::IndexHead::Function(h) => h.as_str(),
                    _ => return Err("unsupported instantiated application head in `bv_decide`".to_string()),
                },
                other => return Err(format!("unsupported application head `{other:?}` in `bv_decide`")),
            };
            let short = raw_name.rsplit('.').next().unwrap_or(raw_name);
            // Record constructor application
            if let Some(rdef) = ctx.lookup_record(raw_name) {
                if rdef.fields.len() == flat.len() {
                    let mut fields = Vec::with_capacity(flat.len());
                    for ((fname, fshape), arg_it) in rdef.fields.iter().zip(flat.iter()) {
                        let fv = lower_iterm_bv(g, arg_it, local_env, name_env, Some(fshape), ctx, fuel)?;
                        fields.push((fname.clone(), fv));
                    }
                    return Ok(SpecVal::Record {
                        ctor: rdef.ctor.clone(),
                        fields,
                    });
                }
            }
            // Record field projection function `field-name rec`
            if flat.len() == 1 && ctx.field_to_record.contains_key(short) {
                let recv = lower_iterm_bv(g, flat[0], local_env, name_env, None, ctx, fuel)?;
                if let SpecVal::Record { fields, .. } = recv {
                    if let Some((_, fv)) = fields.into_iter().find(|(k, _)| k == short) {
                        return Ok(fv);
                    }
                }
            }
            // Lower arguments with parameter hints if known
            let param_hints: Vec<Option<SpecTypeShape>> = ctx
                .lookup_fn(raw_name)
                .map(|d| d.param_hints.clone())
                .unwrap_or_default();
            let mut arg_vals = Vec::with_capacity(flat.len());
            for (i, arg_it) in flat.iter().enumerate() {
                let phint = param_hints.get(i).and_then(|o| o.as_ref());
                arg_vals.push(lower_iterm_bv(g, arg_it, local_env, name_env, phint, ctx, fuel)?);
            }
            eval_spec_op_vals(g, raw_name, short, &arg_vals, hint, ctx, fuel)
        }
        other => Err(format!("unsupported index term `{other:?}` in `bv_decide`")),
    }
}

fn lower_nullary_name_bv(
    g: &mut SemGraph,
    raw_name: &str,
    hint: Option<&SpecTypeShape>,
    ctx: &mut SpecCtx<'_>,
    fuel: u32,
) -> Result<SpecVal, String> {
    let short = raw_name.rsplit('.').next().unwrap_or(raw_name);
    match short {
        "True" | "true" | "na-true" | "b-true" => return Ok(SpecVal::scalar(g.bool_const(true), false)),
        "False" | "false" | "na-false" | "b-false" => return Ok(SpecVal::scalar(g.bool_const(false), false)),
        "Unit" | "()" => return Ok(SpecVal::Unit),
        _ => {}
    }
    if fuel > 0 {
        if let Some(def) = ctx.lookup_fn(raw_name) {
            if def.params.is_empty() {
                let empty_env = HashMap::new();
                return lower_spec_term_ctx(
                    g,
                    def.body,
                    &empty_env,
                    def.ret_hint.as_ref().or(hint),
                    ctx,
                    fuel - 1,
                );
            }
        }
    }
    Err(format!("unknown symbol `{raw_name}` in `bv_decide`"))
}

fn build_source_spec_obligation<V: std::borrow::Borrow<Equation>>(
    module: &str,
    full_name: &str,
    spec_term: &Term,
    lowered: &SemProgram,
    param_specs: &[ParamSpec],
    ret_info: ScalarInfo,
    eqs: &HashMap<(String, String), V>,
    word_bits: u16,
) -> Result<Obligation, String> {
    let (res_node, res_poison) = lowered
        .result
        .as_scalar()
        .ok_or_else(|| "source spec lowering requires a scalar prim return".to_string())?;
    let mut g = lowered.graph.clone();

    let (spec_name, spec_pat_names, spec_body): (String, Vec<String>, &Term) = match spec_term {
        Term::Var(vp) => {
            let key = if let Some(binding) = vp.name.resolved_binding() {
                (binding.module().to_owned(), binding.name().to_owned())
            } else {
                // Standalone extraction also reads unresolved source.
                let home = if vp.quals.is_empty() {
                    module.to_owned()
                } else {
                    vp.quals.iter().map(|q| q.text.as_str()).collect::<Vec<_>>().join("/")
                };
                (home, vp.name.text.clone())
            };
            let eq: &Equation = eqs.get(&key).ok_or_else(|| {
                format!("spec `{}.{}` has no lowerable source equation in scope", key.0, key.1)
            })?.borrow();
            let mut pnames = Vec::with_capacity(eq.pats.len());
            for pat in &eq.pats {
                match pat {
                    Pat::Var(n, _) => pnames.push(n.text.clone()),
                    Pat::Wild(_) => pnames.push("_".to_string()),
                    _ => {
                        return Err(format!(
                            "spec `{}` uses a non-variable parameter pattern",
                            vp.name.text
                        ))
                    }
                }
            }
            (format!("{}.{}", key.0, key.1), pnames, &eq.body)
        }
        Term::Lam(pats, body, _) => {
            let mut pnames = Vec::with_capacity(pats.len());
            for pat in pats {
                match pat {
                    Pat::Var(n, _) => pnames.push(n.text.clone()),
                    Pat::Wild(_) => pnames.push("_".to_string()),
                    _ => return Err("inline spec lambda uses non-variable pattern".to_string()),
                }
            }
            ("inline-spec".to_string(), pnames, body.as_ref())
        }
        _ => {
            return Err(
                "prim `spec` must name a spec function or an inline lambda `\\x ... -> ...`"
                    .to_string(),
            )
        }
    };

    if spec_pat_names.len() != lowered.params.len() {
        return Err(format!(
            "spec `{spec_name}` expects {} parameter(s), but prim takes {}",
            spec_pat_names.len(),
            lowered.params.len()
        ));
    }

    let mut env: HashMap<String, SpecVal> = HashMap::new();
    for ((pname, (_, info, _)), (_, pnode)) in
        spec_pat_names.iter().zip(param_specs.iter()).zip(lowered.params.iter())
    {
        let node = if info.is_bool {
            let zero = g.bv_const(8, 0);
            let eq0 = g.bv_eq(*pnode, zero);
            g.not(eq0)
        } else {
            *pnode
        };
        env.insert(pname.clone(), SpecVal::scalar(node, info.signed));
    }

    let expected_ty = if ret_info.is_bool {
        SemTy::Bool
    } else {
        ret_info.llvm_param_ty
    };
    let spec_val = lower_spec_term(&mut g, spec_body, &env, Some((expected_ty, ret_info.signed)), word_bits)?;
    let (spec_node, _) = spec_val.as_scalar()?;

    let eq_node = if ret_info.is_bool {
        let one = g.bv_const(8, 1);
        let zero = g.bv_const(8, 0);
        let expected_i8 = match g.ty(spec_node) {
            SemTy::Bool => g.ite(spec_node, one, zero),
            SemTy::Bv(8) => spec_node,
            other => {
                return Err(format!(
                    "spec `{spec_name}` returned {other}, expected Bool"
                ))
            }
        };
        g.bv_eq(res_node, expected_i8)
    } else {
        if g.ty(spec_node) != g.ty(res_node) {
            return Err(format!(
                "spec `{spec_name}` type mismatch: spec produced {}, prim returns {}",
                g.ty(spec_node),
                g.ty(res_node)
            ));
        }
        g.bv_eq(res_node, spec_node)
    };

    let precond = build_param_precond(&mut g, param_specs, &lowered.params);
    let not_ub = g.not(lowered.ub_cond);
    let not_p = g.not(res_poison);
    let wd = g.and(not_ub, not_p);
    let body_ok = g.and(wd, eq_node);
    let goal = g.implies(precond, body_ok);

    let params: Vec<SemParam> = lowered.params.iter().map(|(p, _)| p.clone()).collect();
    Ok(Obligation::new(
        format!("{full_name}::spec({spec_name})"),
        lowered.semantics_id.clone(),
        ObligationKind::FunctionalEquiv { spec_name },
        params,
        g,
        goal,
    ))
}

fn lower_spec_term(
    g: &mut SemGraph,
    term: &Term,
    env: &HashMap<String, SpecVal>,
    hint: Option<(SemTy, bool)>,
    word_bits: u16,
) -> Result<SpecVal, String> {
    let empty_fns: HashMap<String, SpecFnDef<'_>> = HashMap::new();
    let empty_recs: HashMap<String, SpecRecordDef> = HashMap::new();
    let mut ctx = SpecCtx::new(word_bits, &empty_fns, &empty_recs, env.len());
    let shape_hint = hint.map(|(ty, s)| SpecTypeShape::Scalar(ty, s));
    lower_spec_term_ctx(g, term, env, shape_hint.as_ref(), &mut ctx, 0)
}

#[crate::grows_stack]
fn bind_spec_pat(pat: &Pat, val: &SpecVal, env: &mut HashMap<String, SpecVal>) -> Result<(), String> {
    match pat {
        Pat::Wild(_) | Pat::Unit(_) => Ok(()),
        Pat::Var(name, _) => {
            if name.text != "_" {
                env.insert(name.text.clone(), val.clone());
            }
            Ok(())
        }
        Pat::Con(cp, subpats, _) => {
            let ctor = cp.segments.last().map(|s| s.text.as_str()).unwrap_or("");
            match val {
                SpecVal::Record { ctor: rctor, fields } if rctor == ctor && fields.len() == subpats.len() => {
                    for (sp, (_, fv)) in subpats.iter().zip(fields.iter()) {
                        bind_spec_pat(sp, fv, env)?;
                    }
                    Ok(())
                }
                _ => Err(format!("pattern `{ctor}` does not match value in bit-vector lowering")),
            }
        }
        other => Err(format!("unsupported pattern `{other:?}` in bit-vector lowering")),
    }
}

#[crate::grows_stack]
fn lower_spec_term_ctx(
    g: &mut SemGraph,
    term: &Term,
    env: &HashMap<String, SpecVal>,
    hint: Option<&SpecTypeShape>,
    ctx: &mut SpecCtx<'_>,
    fuel: u32,
) -> Result<SpecVal, String> {
    match term {
        Term::Unit(_) => Ok(SpecVal::Unit),
        Term::Var(vp) => {
            if let Some(v) = env.get(&vp.name.text) {
                return Ok(v.clone());
            }
            let full = if vp.quals.is_empty() {
                vp.name.text.clone()
            } else {
                let mut s = vp.quals.iter().map(|q| q.text.as_str()).collect::<Vec<_>>().join("/");
                s.push('.');
                s.push_str(&vp.name.text);
                s
            };
            match vp.name.text.as_str() {
                "true" | "na-true" | "b-true" => return Ok(SpecVal::scalar(g.bool_const(true), false)),
                "false" | "na-false" | "b-false" => return Ok(SpecVal::scalar(g.bool_const(false), false)),
                _ => {}
            }
            if fuel > 0 {
                if let Some(def) = ctx.lookup_fn(&full) {
                    if def.params.is_empty() {
                        let empty_env = HashMap::new();
                        return lower_spec_term_ctx(
                            g,
                            def.body,
                            &empty_env,
                            def.ret_hint.as_ref().or(hint),
                            ctx,
                            fuel - 1,
                        );
                    }
                }
            }
            Err(format!("unbound variable `{full}` in prim spec"))
        }
        Term::Con(cp) => {
            let cname = cp.segments.last().map(|s| s.text.as_str()).unwrap_or("");
            match cname {
                "True" => Ok(SpecVal::scalar(g.bool_const(true), false)),
                "False" => Ok(SpecVal::scalar(g.bool_const(false), false)),
                "Unit" => Ok(SpecVal::Unit),
                other => {
                    if let Some(rdef) = ctx.lookup_record(other) {
                        if rdef.fields.is_empty() {
                            return Ok(SpecVal::Record {
                                ctor: rdef.ctor.clone(),
                                fields: Vec::new(),
                            });
                        }
                    }
                    Err(format!("unsupported constructor `{other}` in prim spec"))
                }
            }
        }
        Term::Int(s, _) => {
            let v: i128 = s.parse().map_err(|_| format!("invalid integer `{s}` in spec"))?;
            let (w, signed) = match hint {
                Some(SpecTypeShape::Scalar(SemTy::Bv(w), sgn)) => (*w, *sgn),
                _ => (64, v < 0),
            };
            Ok(SpecVal::scalar(g.bv_const(w, v as u128), signed))
        }
        Term::Neg(inner, _) => {
            let v = lower_spec_term_ctx(g, inner, env, hint, ctx, fuel)?;
            let (n, s) = v.as_scalar()?;
            Ok(SpecVal::scalar(g.bv_neg(n), s))
        }
        Term::Proj(recv, field, _) => {
            let rv = lower_spec_term_ctx(g, recv, env, None, ctx, fuel)?;
            match rv {
                SpecVal::Record { ctor, fields } => fields
                    .into_iter()
                    .find(|(k, _)| k == &field.text)
                    .map(|(_, v)| v)
                    .ok_or_else(|| format!("record `{ctor}` has no field `{}`", field.text)),
                other => Err(format!(
                    "field projection `.{}` on non-record value `{other:?}`",
                    field.text
                )),
            }
        }
        Term::Record { con: Some(cp), spread: None, fields: named_fields, .. } => {
            let cname = cp.segments.last().map(|s| s.text.as_str()).unwrap_or("");
            let rdef = ctx
                .lookup_record(cname)
                .ok_or_else(|| format!("unknown record `{cname}` in bit-vector lowering"))?;
            let mut out = Vec::with_capacity(rdef.fields.len());
            for (fname, fshape) in &rdef.fields {
                let init = named_fields
                    .iter()
                    .find_map(|f| match f {
                        crate::ast::RecordFieldInit::Field { path, value, .. }
                            if path.len() == 1 && matches!(&path[0], crate::ast::OpticSeg::Field(n) if &n.text == fname) =>
                        {
                            Some(value)
                        }
                        _ => None,
                    })
                    .ok_or_else(|| format!("record literal `{cname}` missing field `{fname}`"))?;
                let fv = match init {
                    Some(fterm) => lower_spec_term_ctx(g, fterm, env, Some(fshape), ctx, fuel)?,
                    None => env
                        .get(fname)
                        .cloned()
                        .ok_or_else(|| format!("record pun `{fname}` unbound in bit-vector lowering"))?,
                };
                out.push((fname.clone(), fv));
            }
            Ok(SpecVal::Record {
                ctor: rdef.ctor.clone(),
                fields: out,
            })
        }
        Term::If { cond, then, els, .. } => {
            let vc = lower_spec_term_ctx(
                g,
                cond,
                env,
                Some(&SpecTypeShape::Scalar(SemTy::Bool, false)),
                ctx,
                fuel,
            )?;
            let (cnode, _) = vc.as_scalar()?;
            // Constant-condition short-circuiting enables bounded recursive loops to unroll cleanly!
            match g.op(cnode) {
                SemOp::BoolConst(true) => return lower_spec_term_ctx(g, then, env, hint, ctx, fuel),
                SemOp::BoolConst(false) => return lower_spec_term_ctx(g, els, env, hint, ctx, fuel),
                _ => {}
            }
            let saved_mem = ctx.mem.clone();
            let vt = lower_spec_term_ctx(g, then, env, hint, ctx, fuel)?;
            let then_mem = std::mem::replace(&mut ctx.mem, saved_mem);
            ctx.mem.next_param = ctx.mem.next_param.max(then_mem.next_param);
            let el_hint = spec_val_shape_hint(g, &vt);
            let ve = lower_spec_term_ctx(g, els, env, el_hint.as_ref().or(hint), ctx, fuel)?;
            let else_mem = std::mem::take(&mut ctx.mem);
            ctx.mem.merge_branches(g, cnode, then_mem, else_mem);
            spec_val_ite(g, cnode, &vt, &ve)
        }
        Term::Case(scrut, alts, _) => {
            let sv = lower_spec_term_ctx(g, scrut, env, None, ctx, fuel)?;
            // Single-constructor record destructuring / wildcard / variable pattern
            if alts.len() == 1 {
                let crate::ast::Alt::Arm(arm) = &alts[0] else {
                    return Err("spliced case alternative unsupported in bit-vector lowering".to_string());
                };
                if arm.guard.is_none() {
                    let mut alt_env = env.clone();
                    bind_spec_pat(&arm.pat, &sv, &mut alt_env)?;
                    return lower_spec_term_ctx(g, &arm.body, &alt_env, hint, ctx, fuel);
                }
            }
            // Bool / scalar integer case ladder
            let (snode, _) = sv.as_scalar()?;
            let mut acc: Option<SpecVal> = None;
            let saved_base_mem = ctx.mem.clone();
            for alt in alts.iter().rev() {
                let crate::ast::Alt::Arm(alt) = alt else {
                    return Err("spliced case alternative unsupported in bit-vector lowering".to_string());
                };
                if alt.guard.is_some() {
                    return Err("guarded `case` alternative unsupported in bit-vector lowering".to_string());
                }
                match &alt.pat {
                    Pat::Wild(_) => {
                        ctx.mem = saved_base_mem.clone();
                        let v = lower_spec_term_ctx(g, &alt.body, env, hint, ctx, fuel)?;
                        acc = Some(v);
                    }
                    Pat::Var(name, _) => {
                        ctx.mem = saved_base_mem.clone();
                        let mut alt_env = env.clone();
                        alt_env.insert(name.text.clone(), sv.clone());
                        let v = lower_spec_term_ctx(g, &alt.body, &alt_env, hint, ctx, fuel)?;
                        acc = Some(v);
                    }
                    Pat::Con(cp, sub, _) if sub.is_empty() => {
                        let cname = cp.segments.last().map(|s| s.text.as_str()).unwrap_or("");
                        let cond = match cname {
                            "True" => snode,
                            "False" => g.not(snode),
                            _ => return Err(format!("unsupported case constructor `{cname}` in bit-vector lowering")),
                        };
                        let mut branch_ctx_mem = saved_base_mem.clone();
                        std::mem::swap(&mut ctx.mem, &mut branch_ctx_mem);
                        let v = lower_spec_term_ctx(g, &alt.body, env, hint, ctx, fuel)?;
                        let then_mem = std::mem::replace(&mut ctx.mem, branch_ctx_mem);
                        acc = Some(match acc {
                            None => {
                                ctx.mem = then_mem;
                                v
                            }
                            Some(prev) => {
                                let else_mem = std::mem::take(&mut ctx.mem);
                                ctx.mem.merge_branches(g, cond, then_mem, else_mem);
                                spec_val_ite(g, cond, &v, &prev)?
                            }
                        });
                    }
                    Pat::Int(digits, _) => {
                        let w = g.bv_width(snode);
                        let n: i128 = digits.parse().map_err(|_| format!("invalid int pattern `{digits}`"))?;
                        let c = g.bv_const(w, n as u128);
                        let cond = g.bv_eq(snode, c);
                        let mut branch_ctx_mem = saved_base_mem.clone();
                        std::mem::swap(&mut ctx.mem, &mut branch_ctx_mem);
                        let v = lower_spec_term_ctx(g, &alt.body, env, hint, ctx, fuel)?;
                        let then_mem = std::mem::replace(&mut ctx.mem, branch_ctx_mem);
                        acc = Some(match acc {
                            None => {
                                ctx.mem = then_mem;
                                v
                            }
                            Some(prev) => {
                                let else_mem = std::mem::take(&mut ctx.mem);
                                ctx.mem.merge_branches(g, cond, then_mem, else_mem);
                                spec_val_ite(g, cond, &v, &prev)?
                            }
                        });
                    }
                    other => return Err(format!("unsupported `case` pattern `{other:?}` in bit-vector lowering")),
                }
            }
            acc.ok_or_else(|| "empty `case` in bit-vector lowering".to_string())
        }
        Term::Let(locals, body, _) => {
            let mut local_env = env.clone();
            for l in locals {
                match l {
                    LocalDecl::Bind { pat, body: rhs, .. } => {
                        let v = lower_spec_term_ctx(g, rhs, &local_env, None, ctx, fuel)?;
                        bind_spec_pat(pat, &v, &mut local_env)?;
                    }
                    LocalDecl::Eq { name, body: rhs, .. } => {
                        let v = lower_spec_term_ctx(g, rhs, &local_env, None, ctx, fuel)?;
                        local_env.insert(name.text.clone(), v);
                    }
                    _ => return Err("unsupported `let` binding in prim spec".to_string()),
                }
            }
            lower_spec_term_ctx(g, body, &local_env, hint, ctx, fuel)
        }
        Term::Ann(inner, _, _) => lower_spec_term_ctx(g, inner, env, hint, ctx, fuel),
        Term::App(head, args, _) => {
            // Flatten curried applications `((f a) b)` into `(f, [a, b])`.
            let mut flat_args: Vec<&Term> = Vec::new();
            let mut cur_head = head.as_ref();
            let mut stack: Vec<&[Term]> = vec![args.as_slice()];
            while let Term::App(h2, a2, _) = cur_head {
                stack.push(a2.as_slice());
                cur_head = h2.as_ref();
            }
            for slice in stack.into_iter().rev() {
                flat_args.extend(slice.iter());
            }
            match cur_head {
                Term::Con(cp) => {
                    let cname = cp.segments.last().map(|s| s.text.as_str()).unwrap_or("");
                    let rdef = ctx
                        .lookup_record(cname)
                        .ok_or_else(|| format!("unknown constructor `{cname}` in bit-vector lowering"))?;
                    if rdef.fields.len() != flat_args.len() {
                        return Err(format!(
                            "constructor `{cname}` expects {} field(s), got {}",
                            rdef.fields.len(),
                            flat_args.len()
                        ));
                    }
                    let mut fields = Vec::with_capacity(flat_args.len());
                    for ((fname, fshape), arg_tm) in rdef.fields.iter().zip(flat_args.iter()) {
                        let fv = lower_spec_term_ctx(g, arg_tm, env, Some(fshape), ctx, fuel)?;
                        fields.push((fname.clone(), fv));
                    }
                    Ok(SpecVal::Record {
                        ctor: rdef.ctor.clone(),
                        fields,
                    })
                }
                Term::Var(vp) => {
                    let full = if vp.quals.is_empty() {
                        vp.name.text.clone()
                    } else {
                        let mut s = vp.quals.iter().map(|q| q.text.as_str()).collect::<Vec<_>>().join("/");
                        s.push('.');
                        s.push_str(&vp.name.text);
                        s
                    };
                    lower_spec_app_ctx(g, &full, &vp.name.text, &flat_args, env, hint, ctx, fuel)
                }
                other => Err(format!("unsupported application head {other:?} in prim spec")),
            }
        }
        other => Err(format!("unsupported term in prim spec: {other:?}")),
    }
}

#[allow(clippy::too_many_arguments)]
#[crate::grows_stack]
fn lower_spec_app_ctx(
    g: &mut SemGraph,
    raw_op: &str,
    op: &str,
    args: &[&Term],
    env: &HashMap<String, SpecVal>,
    hint: Option<&SpecTypeShape>,
    ctx: &mut SpecCtx<'_>,
    fuel: u32,
) -> Result<SpecVal, String> {
    let word_bits = ctx.word_bits;

    // Record field getter application `field-name rec`
    if args.len() == 1 && ctx.field_to_record.contains_key(op) {
        let rv = lower_spec_term_ctx(g, args[0], env, None, ctx, fuel)?;
        if let SpecVal::Record { fields, .. } = rv {
            if let Some((_, fv)) = fields.into_iter().find(|(k, _)| k == op) {
                return Ok(fv);
            }
        }
    }

    // Argument-width-aware lowering for built-in scalar/SIMD/DMA ops
    let scalar_hint = |ty: SemTy, signed: bool| SpecTypeShape::Scalar(ty, signed);
    let bool_hint = scalar_hint(SemTy::Bool, false);

    // Unary helpers
    if args.len() == 1 {
        if op == "not" || op == "na-not" {
            let a = lower_spec_term_ctx(g, args[0], env, Some(&bool_hint), ctx, fuel)?;
            let (na, _) = a.as_scalar()?;
            return Ok(SpecVal::scalar(g.not(na), false));
        }
        if op == "u128-lo-u64" {
            let a = lower_spec_term_ctx(g, args[0], env, Some(&scalar_hint(SemTy::Bv(128), false)), ctx, fuel)?;
            let (na, _) = a.as_scalar()?;
            return Ok(SpecVal::scalar(g.bv_extract(na, 63, 0), false));
        }
        if op == "u128-hi-u64" {
            let a = lower_spec_term_ctx(g, args[0], env, Some(&scalar_hint(SemTy::Bv(128), false)), ctx, fuel)?;
            let (na, _) = a.as_scalar()?;
            return Ok(SpecVal::scalar(g.bv_extract(na, 127, 64), false));
        }
        if let Some((w, signed)) = suffix_width(op, "raw-load-", word_bits) {
            let addr = lower_spec_term_ctx(g, args[0], env, Some(&scalar_hint(SemTy::Bv(64), true)), ctx, fuel)?;
            let (anode, _) = addr.as_scalar()?;
            let val = ctx.mem.load_le(g, anode, (w / 8) as usize);
            return Ok(SpecVal::scalar(val, signed));
        }
        if matches!(op, "simd-u8x16-splat" | "simd-u16x8-splat" | "simd-u32x4-splat" | "simd-u64x2-splat") {
            let (lanes, ew): (usize, u16) = match op {
                "simd-u8x16-splat" => (16, 8),
                "simd-u16x8-splat" => (8, 16),
                "simd-u32x4-splat" => (4, 32),
                _ => (2, 64),
            };
            let a = lower_spec_term_ctx(g, args[0], env, Some(&scalar_hint(SemTy::Bv(ew), false)), ctx, fuel)?;
            let (lane, _) = a.as_scalar()?;
            let mut acc = lane;
            for _ in 1..lanes {
                acc = g.bv_concat(acc, lane);
            }
            return Ok(SpecVal::scalar(acc, false));
        }
        if let Some((w, signed)) = suffix_width(op, "bit-not-", word_bits) {
            let a = lower_spec_term_ctx(g, args[0], env, Some(&scalar_hint(SemTy::Bv(w), signed)), ctx, fuel)?;
            let (na, _) = a.as_scalar()?;
            return Ok(SpecVal::scalar(g.bv_not(na), signed));
        }
        if let Some((w, signed)) = suffix_width(op, "wrapping-neg-", word_bits) {
            let a = lower_spec_term_ctx(g, args[0], env, Some(&scalar_hint(SemTy::Bv(w), signed)), ctx, fuel)?;
            let (na, _) = a.as_scalar()?;
            return Ok(SpecVal::scalar(g.bv_neg(na), signed));
        }
        if let Some((w, signed)) = suffix_width(op, "reverse-bits-", word_bits) {
            let a = lower_spec_term_ctx(g, args[0], env, Some(&scalar_hint(SemTy::Bv(w), signed)), ctx, fuel)?;
            let (na, _) = a.as_scalar()?;
            return Ok(SpecVal::scalar(g.bv_bitreverse(na), signed));
        }
        if let Some((w, signed)) = suffix_width(op, "swap-bytes-", word_bits) {
            let a = lower_spec_term_ctx(g, args[0], env, Some(&scalar_hint(SemTy::Bv(w), signed)), ctx, fuel)?;
            let (na, _) = a.as_scalar()?;
            return Ok(SpecVal::scalar(g.bv_bswap(na), signed));
        }
        if let Some((from_w, from_s, to_w, to_s)) = parse_conv_name(op, word_bits) {
            let a = lower_spec_term_ctx(g, args[0], env, Some(&scalar_hint(SemTy::Bv(from_w), from_s)), ctx, fuel)?;
            let (na, _) = a.as_scalar()?;
            let node = if to_w == from_w {
                na
            } else if to_w < from_w {
                g.bv_trunc(na, to_w)
            } else if from_s {
                g.bv_sext(na, to_w)
            } else {
                g.bv_zext(na, to_w)
            };
            return Ok(SpecVal::scalar(node, to_s));
        }
    }

    // Binary helpers & operators
    if args.len() == 2 {
        if let Some((w, signed)) = suffix_width(op, "raw-store-", word_bits) {
            let addr = lower_spec_term_ctx(g, args[0], env, Some(&scalar_hint(SemTy::Bv(64), true)), ctx, fuel)?;
            let val = lower_spec_term_ctx(g, args[1], env, Some(&scalar_hint(SemTy::Bv(w), signed)), ctx, fuel)?;
            let (anode, _) = addr.as_scalar()?;
            let (vnode, _) = val.as_scalar()?;
            ctx.mem.store_le(g, anode, vnode, (w / 8) as usize);
            return Ok(SpecVal::Unit);
        }
        match op {
            "&&" | "both" | "na-and" => {
                let a = lower_spec_term_ctx(g, args[0], env, Some(&bool_hint), ctx, fuel)?;
                let b = lower_spec_term_ctx(g, args[1], env, Some(&bool_hint), ctx, fuel)?;
                let (na, _) = a.as_scalar()?;
                let (nb, _) = b.as_scalar()?;
                return Ok(SpecVal::scalar(g.and(na, nb), false));
            }
            "||" | "na-or" => {
                let a = lower_spec_term_ctx(g, args[0], env, Some(&bool_hint), ctx, fuel)?;
                let b = lower_spec_term_ctx(g, args[1], env, Some(&bool_hint), ctx, fuel)?;
                let (na, _) = a.as_scalar()?;
                let (nb, _) = b.as_scalar()?;
                return Ok(SpecVal::scalar(g.or(na, nb), false));
            }
            "clmul-u64" => {
                let h64 = scalar_hint(SemTy::Bv(64), false);
                let a = lower_spec_term_ctx(g, args[0], env, Some(&h64), ctx, fuel)?;
                let b = lower_spec_term_ctx(g, args[1], env, Some(&h64), ctx, fuel)?;
                let (na, _) = a.as_scalar()?;
                let (nb, _) = b.as_scalar()?;
                return Ok(SpecVal::scalar(g.bv_clmul(na, nb), false));
            }
            "simd-u64x2-pack" => {
                let h64 = scalar_hint(SemTy::Bv(64), false);
                let lo = lower_spec_term_ctx(g, args[0], env, Some(&h64), ctx, fuel)?;
                let hi = lower_spec_term_ctx(g, args[1], env, Some(&h64), ctx, fuel)?;
                let (nlo, _) = lo.as_scalar()?;
                let (nhi, _) = hi.as_scalar()?;
                return Ok(SpecVal::scalar(g.bv_concat(nhi, nlo), false));
            }
            "simd-u8x16-add" | "simd-u8x16-sub" | "simd-u8x16-cmpeq" | "simd-u8x16-cmplt" | "simd-u8x16-cmpgt"
            | "simd-u32x4-add" | "simd-u32x4-sub" => {
                let h128 = scalar_hint(SemTy::Bv(128), false);
                let a = lower_spec_term_ctx(g, args[0], env, Some(&h128), ctx, fuel)?;
                let b = lower_spec_term_ctx(g, args[1], env, Some(&h128), ctx, fuel)?;
                let (va, _) = a.as_scalar()?;
                let (vb, _) = b.as_scalar()?;
                let (lanes, ew): (u16, u16) = if op.contains("x16-") { (16, 8) } else { (4, 32) };
                let all_ones = g.bv_const(ew, SemGraph::mask(ew));
                let zeros = g.bv_const(ew, 0);
                let mut lvals = Vec::with_capacity(lanes as usize);
                for lane in 0..lanes {
                    let lo = lane * ew;
                    let hi = lo + ew - 1;
                    let la = g.bv_extract(va, hi, lo);
                    let lb = g.bv_extract(vb, hi, lo);
                    let out = if op.ends_with("-add") {
                        g.bv_add(la, lb)
                    } else if op.ends_with("-sub") {
                        g.bv_sub(la, lb)
                    } else if op.ends_with("-cmpeq") {
                        let c = g.bv_eq(la, lb);
                        g.ite(c, all_ones, zeros)
                    } else if op.ends_with("-cmplt") {
                        let c = g.bv_ult(la, lb);
                        g.ite(c, all_ones, zeros)
                    } else {
                        let c = g.bv_ult(lb, la);
                        g.ite(c, all_ones, zeros)
                    };
                    lvals.push(out);
                }
                let mut acc = *lvals.last().unwrap();
                for &lv in lvals.iter().rev().skip(1) {
                    acc = g.bv_concat(acc, lv);
                }
                return Ok(SpecVal::scalar(acc, false));
            }
            "simd-u32x4-rotl" | "simd-u32x4-rotr" | "simd-u64x2-rotl" | "simd-u64x2-rotr" => {
                let h128 = scalar_hint(SemTy::Bv(128), false);
                let h32 = scalar_hint(SemTy::Bv(32), false);
                let a = lower_spec_term_ctx(g, args[0], env, Some(&h128), ctx, fuel)?;
                let b = lower_spec_term_ctx(g, args[1], env, Some(&h32), ctx, fuel)?;
                let (va, _) = a.as_scalar()?;
                let (s32, _) = b.as_scalar()?;
                let (lanes, ew): (u16, u16) = if op.contains("x4-") { (4, 32) } else { (2, 64) };
                let mask = g.bv_const(32, (ew - 1) as u128);
                let sm = g.bv_and(s32, mask);
                let sh = if ew > 32 { g.bv_zext(sm, ew) } else { sm };
                let mut lvals = Vec::with_capacity(lanes as usize);
                for lane in 0..lanes {
                    let lo = lane * ew;
                    let hi = lo + ew - 1;
                    let la = g.bv_extract(va, hi, lo);
                    let out = if op.ends_with("-rotl") {
                        g.bv_fshl(la, la, sh)
                    } else {
                        g.bv_fshr(la, la, sh)
                    };
                    lvals.push(out);
                }
                let mut acc = *lvals.last().unwrap();
                for &lv in lvals.iter().rev().skip(1) {
                    acc = g.bv_concat(acc, lv);
                }
                return Ok(SpecVal::scalar(acc, false));
            }
            "+" | "-" | "*" => {
                let a = lower_spec_term_ctx(g, args[0], env, hint, ctx, fuel)?;
                let (na, sa) = a.as_scalar()?;
                let bh = scalar_hint(g.ty(na), sa);
                let b = lower_spec_term_ctx(g, args[1], env, Some(&bh), ctx, fuel)?;
                let (nb, _) = b.as_scalar()?;
                let node = match op {
                    "+" => g.bv_add(na, nb),
                    "-" => g.bv_sub(na, nb),
                    "*" => g.bv_mul(na, nb),
                    _ => unreachable!(),
                };
                return Ok(SpecVal::scalar(node, sa));
            }
            "==" | "/=" | "<" | "<=" | ">" | ">=" => {
                let a = lower_spec_term_ctx(g, args[0], env, None, ctx, fuel)?;
                let bh = spec_val_shape_hint(g, &a);
                let b = lower_spec_term_ctx(g, args[1], env, bh.as_ref(), ctx, fuel)?;
                let node = match op {
                    "==" => spec_val_eq(g, &a, &b)?,
                    "/=" => {
                        let e = spec_val_eq(g, &a, &b)?;
                        g.not(e)
                    }
                    "<" | "<=" | ">" | ">=" => {
                        let (na, sa) = a.as_scalar()?;
                        let (nb, _) = b.as_scalar()?;
                        match op {
                            "<" => if sa { g.bv_slt(na, nb) } else { g.bv_ult(na, nb) },
                            "<=" => if sa { g.bv_sle(na, nb) } else { g.bv_ule(na, nb) },
                            ">" => if sa { g.bv_slt(nb, na) } else { g.bv_ult(nb, na) },
                            ">=" => if sa { g.bv_sle(nb, na) } else { g.bv_ule(nb, na) },
                            _ => unreachable!(),
                        }
                    }
                    _ => unreachable!(),
                };
                return Ok(SpecVal::scalar(node, false));
            }
            _ => {}
        }

        if let Some((w, false)) = suffix_width(op, "saturating-sub-", word_bits) {
            let h = scalar_hint(SemTy::Bv(w), false);
            let a = lower_spec_term_ctx(g, args[0], env, Some(&h), ctx, fuel)?;
            let b = lower_spec_term_ctx(g, args[1], env, Some(&h), ctx, fuel)?;
            let (na, _) = a.as_scalar()?;
            let (nb, _) = b.as_scalar()?;
            let under = g.bv_ult(na, nb);
            let zero = g.bv_const(w, 0);
            let diff = g.bv_sub(na, nb);
            return Ok(SpecVal::scalar(g.ite(under, zero, diff), false));
        }

        for (prefix, kind) in [
            ("wrapping-add-", "add"),
            ("wrapping-sub-", "sub"),
            ("wrapping-mul-", "mul"),
            ("bit-and-", "and"),
            ("bit-or-", "or"),
            ("bit-xor-", "xor"),
            ("eq-", "eq"),
            ("ne-", "ne"),
            ("lt-", "lt"),
            ("le-", "le"),
            ("gt-", "gt"),
            ("ge-", "ge"),
        ] {
            if let Some((w, signed)) = suffix_width(op, prefix, word_bits) {
                let h = scalar_hint(SemTy::Bv(w), signed);
                let a = lower_spec_term_ctx(g, args[0], env, Some(&h), ctx, fuel)?;
                let b = lower_spec_term_ctx(g, args[1], env, Some(&h), ctx, fuel)?;
                let (na, _) = a.as_scalar()?;
                let (nb, _) = b.as_scalar()?;
                let (node, out_signed) = match kind {
                    "add" => (g.bv_add(na, nb), signed),
                    "sub" => (g.bv_sub(na, nb), signed),
                    "mul" => (g.bv_mul(na, nb), signed),
                    "and" => (g.bv_and(na, nb), signed),
                    "or" => (g.bv_or(na, nb), signed),
                    "xor" => (g.bv_xor(na, nb), signed),
                    "eq" => (g.bv_eq(na, nb), false),
                    "ne" => {
                        let e = g.bv_eq(na, nb);
                        (g.not(e), false)
                    }
                    "lt" => (if signed { g.bv_slt(na, nb) } else { g.bv_ult(na, nb) }, false),
                    "le" => (if signed { g.bv_sle(na, nb) } else { g.bv_ule(na, nb) }, false),
                    "gt" => (if signed { g.bv_slt(nb, na) } else { g.bv_ult(nb, na) }, false),
                    "ge" => (if signed { g.bv_sle(nb, na) } else { g.bv_ule(nb, na) }, false),
                    _ => unreachable!(),
                };
                return Ok(SpecVal::scalar(node, out_signed));
            }
        }

        for (prefix, kind) in [
            ("wrapping-shl-", "shl"),
            ("wrapping-shr-", "shr"),
            ("rotate-left-", "rotl"),
            ("rotate-right-", "rotr"),
        ] {
            if let Some((w, signed)) = suffix_width(op, prefix, word_bits) {
                let a = lower_spec_term_ctx(g, args[0], env, Some(&scalar_hint(SemTy::Bv(w), signed)), ctx, fuel)?;
                let b = lower_spec_term_ctx(g, args[1], env, Some(&scalar_hint(SemTy::Bv(32), false)), ctx, fuel)?;
                let (na, _) = a.as_scalar()?;
                let (nb, _) = b.as_scalar()?;
                let bw = g.bv_width(nb);
                let mask = g.bv_const(bw, (w - 1) as u128);
                let masked = g.bv_and(nb, mask);
                let sh = if bw > w {
                    g.bv_trunc(masked, w)
                } else if bw < w {
                    g.bv_zext(masked, w)
                } else {
                    masked
                };
                let node = match kind {
                    "shl" => g.bv_shl(na, sh),
                    "shr" => if signed { g.bv_ashr(na, sh) } else { g.bv_lshr(na, sh) },
                    "rotl" => g.bv_fshl(na, na, sh),
                    "rotr" => g.bv_fshr(na, na, sh),
                    _ => unreachable!(),
                };
                return Ok(SpecVal::scalar(node, signed));
            }
        }
    }

    // 3-arg / 4-arg SIMD helpers
    if args.len() == 3 && op == "simd-bitselect" {
        let h128 = scalar_hint(SemTy::Bv(128), false);
        let m = lower_spec_term_ctx(g, args[0], env, Some(&h128), ctx, fuel)?.as_scalar()?.0;
        let a = lower_spec_term_ctx(g, args[1], env, Some(&h128), ctx, fuel)?.as_scalar()?.0;
        let b = lower_spec_term_ctx(g, args[2], env, Some(&h128), ctx, fuel)?.as_scalar()?.0;
        let x = g.bv_xor(a, b);
        let y = g.bv_and(x, m);
        return Ok(SpecVal::scalar(g.bv_xor(y, b), false));
    }
    if args.len() == 4 && op == "simd-u32x4-pack" {
        let h32 = scalar_hint(SemTy::Bv(32), false);
        let a = lower_spec_term_ctx(g, args[0], env, Some(&h32), ctx, fuel)?.as_scalar()?.0;
        let b = lower_spec_term_ctx(g, args[1], env, Some(&h32), ctx, fuel)?.as_scalar()?.0;
        let c = lower_spec_term_ctx(g, args[2], env, Some(&h32), ctx, fuel)?.as_scalar()?.0;
        let d = lower_spec_term_ctx(g, args[3], env, Some(&h32), ctx, fuel)?.as_scalar()?.0;
        let hi = g.bv_concat(d, c);
        let lo = g.bv_concat(b, a);
        return Ok(SpecVal::scalar(g.bv_concat(hi, lo), false));
    }

    // Unfold module/imported function definitions directly into the bit-vector graph.
    if fuel > 0 {
        if let Some(def) = ctx.lookup_fn(raw_op) {
            if def.params.len() == args.len() {
                let mut callee_env = HashMap::with_capacity(args.len());
                for (i, (pname, arg_tm)) in def.params.iter().zip(args.iter()).enumerate() {
                    let phint = def.param_hints.get(i).and_then(|o| o.as_ref());
                    let val = lower_spec_term_ctx(g, arg_tm, env, phint, ctx, fuel)?;
                    if pname != "_" {
                        callee_env.insert(pname.clone(), val);
                    }
                }
                return lower_spec_term_ctx(
                    g,
                    def.body,
                    &callee_env,
                    def.ret_hint.as_ref().or(hint),
                    ctx,
                    fuel - 1,
                );
            }
        }
    }

    Err(format!(
        "unsupported operation `{raw_op}` ({} arg(s)) in prim spec lowering",
        args.len()
    ))
}

/// Evaluate an already-lowered `ITerm::App` operation over `SpecVal` arguments
/// (used by `by bv_decide` on index-level function applications).
fn eval_spec_op_vals(
    g: &mut SemGraph,
    raw_op: &str,
    op: &str,
    vals: &[SpecVal],
    hint: Option<&SpecTypeShape>,
    ctx: &mut SpecCtx<'_>,
    fuel: u32,
) -> Result<SpecVal, String> {
    let word_bits = ctx.word_bits;

    // 1-arg ops
    if vals.len() == 1 {
        if op == "not" || op == "na-not" {
            let (na, _) = vals[0].as_scalar()?;
            return Ok(SpecVal::scalar(g.not(na), false));
        }
        if op == "u128-lo-u64" {
            let (na, _) = vals[0].as_scalar()?;
            return Ok(SpecVal::scalar(g.bv_extract(na, 63, 0), false));
        }
        if op == "u128-hi-u64" {
            let (na, _) = vals[0].as_scalar()?;
            return Ok(SpecVal::scalar(g.bv_extract(na, 127, 64), false));
        }
        if let Some((_, signed)) = suffix_width(op, "bit-not-", word_bits) {
            let (na, _) = vals[0].as_scalar()?;
            return Ok(SpecVal::scalar(g.bv_not(na), signed));
        }
        if let Some((_, signed)) = suffix_width(op, "wrapping-neg-", word_bits) {
            let (na, _) = vals[0].as_scalar()?;
            return Ok(SpecVal::scalar(g.bv_neg(na), signed));
        }
        if let Some((_, signed)) = suffix_width(op, "reverse-bits-", word_bits) {
            let (na, _) = vals[0].as_scalar()?;
            return Ok(SpecVal::scalar(g.bv_bitreverse(na), signed));
        }
        if let Some((_, signed)) = suffix_width(op, "swap-bytes-", word_bits) {
            let (na, _) = vals[0].as_scalar()?;
            return Ok(SpecVal::scalar(g.bv_bswap(na), signed));
        }
        if let Some((from_w, from_s, to_w, to_s)) = parse_conv_name(op, word_bits) {
            let (na, _) = vals[0].as_scalar()?;
            let actual_w = g.bv_width(na);
            let src = if actual_w == from_w {
                na
            } else if actual_w > from_w {
                g.bv_trunc(na, from_w)
            } else {
                g.bv_zext(na, from_w)
            };
            let node = if to_w == from_w {
                src
            } else if to_w < from_w {
                g.bv_trunc(src, to_w)
            } else if from_s {
                g.bv_sext(src, to_w)
            } else {
                g.bv_zext(src, to_w)
            };
            return Ok(SpecVal::scalar(node, to_s));
        }
        if matches!(op, "simd-u8x16-splat" | "simd-u16x8-splat" | "simd-u32x4-splat" | "simd-u64x2-splat") {
            let (lanes, ew): (usize, u16) = match op {
                "simd-u8x16-splat" => (16, 8),
                "simd-u16x8-splat" => (8, 16),
                "simd-u32x4-splat" => (4, 32),
                _ => (2, 64),
            };
            let (raw_lane, _) = vals[0].as_scalar()?;
            let lane = if g.bv_width(raw_lane) == ew {
                raw_lane
            } else if g.bv_width(raw_lane) > ew {
                g.bv_trunc(raw_lane, ew)
            } else {
                g.bv_zext(raw_lane, ew)
            };
            let mut acc = lane;
            for _ in 1..lanes {
                acc = g.bv_concat(acc, lane);
            }
            return Ok(SpecVal::scalar(acc, false));
        }
    }

    // 2-arg ops
    if vals.len() == 2 {
        match op {
            "&&" | "both" | "na-and" => {
                let (na, _) = vals[0].as_scalar()?;
                let (nb, _) = vals[1].as_scalar()?;
                return Ok(SpecVal::scalar(g.and(na, nb), false));
            }
            "||" | "na-or" => {
                let (na, _) = vals[0].as_scalar()?;
                let (nb, _) = vals[1].as_scalar()?;
                return Ok(SpecVal::scalar(g.or(na, nb), false));
            }
            "clmul-u64" => {
                let (na, _) = vals[0].as_scalar()?;
                let (nb, _) = vals[1].as_scalar()?;
                return Ok(SpecVal::scalar(g.bv_clmul(na, nb), false));
            }
            "simd-u64x2-pack" => {
                let (nlo, _) = vals[0].as_scalar()?;
                let (nhi, _) = vals[1].as_scalar()?;
                return Ok(SpecVal::scalar(g.bv_concat(nhi, nlo), false));
            }
            _ => {}
        }
        let coerce_w = |g: &mut SemGraph, n: NodeId, w: u16| {
            let aw = g.bv_width(n);
            if aw == w { n } else if aw > w { g.bv_trunc(n, w) } else { g.bv_zext(n, w) }
        };
        if let Some((w, false)) = suffix_width(op, "saturating-sub-", word_bits) {
            let na = coerce_w(g, vals[0].as_scalar()?.0, w);
            let nb = coerce_w(g, vals[1].as_scalar()?.0, w);
            let under = g.bv_ult(na, nb);
            let zero = g.bv_const(w, 0);
            let diff = g.bv_sub(na, nb);
            return Ok(SpecVal::scalar(g.ite(under, zero, diff), false));
        }
        for (prefix, kind) in [
            ("wrapping-add-", "add"),
            ("wrapping-sub-", "sub"),
            ("wrapping-mul-", "mul"),
            ("bit-and-", "and"),
            ("bit-or-", "or"),
            ("bit-xor-", "xor"),
            ("eq-", "eq"),
            ("ne-", "ne"),
            ("lt-", "lt"),
            ("le-", "le"),
            ("gt-", "gt"),
            ("ge-", "ge"),
        ] {
            if let Some((w, signed)) = suffix_width(op, prefix, word_bits) {
                let na = coerce_w(g, vals[0].as_scalar()?.0, w);
                let nb = coerce_w(g, vals[1].as_scalar()?.0, w);
                let (node, out_signed) = match kind {
                    "add" => (g.bv_add(na, nb), signed),
                    "sub" => (g.bv_sub(na, nb), signed),
                    "mul" => (g.bv_mul(na, nb), signed),
                    "and" => (g.bv_and(na, nb), signed),
                    "or" => (g.bv_or(na, nb), signed),
                    "xor" => (g.bv_xor(na, nb), signed),
                    "eq" => (g.bv_eq(na, nb), false),
                    "ne" => {
                        let e = g.bv_eq(na, nb);
                        (g.not(e), false)
                    }
                    "lt" => (if signed { g.bv_slt(na, nb) } else { g.bv_ult(na, nb) }, false),
                    "le" => (if signed { g.bv_sle(na, nb) } else { g.bv_ule(na, nb) }, false),
                    "gt" => (if signed { g.bv_slt(nb, na) } else { g.bv_ult(nb, na) }, false),
                    "ge" => (if signed { g.bv_sle(nb, na) } else { g.bv_ule(nb, na) }, false),
                    _ => unreachable!(),
                };
                return Ok(SpecVal::scalar(node, out_signed));
            }
        }
        for (prefix, kind) in [
            ("wrapping-shl-", "shl"),
            ("wrapping-shr-", "shr"),
            ("rotate-left-", "rotl"),
            ("rotate-right-", "rotr"),
        ] {
            if let Some((w, signed)) = suffix_width(op, prefix, word_bits) {
                let na = coerce_w(g, vals[0].as_scalar()?.0, w);
                let nb = vals[1].as_scalar()?.0;
                let bw = g.bv_width(nb);
                let mask = g.bv_const(bw, (w - 1) as u128);
                let masked = g.bv_and(nb, mask);
                let sh = if bw > w {
                    g.bv_trunc(masked, w)
                } else if bw < w {
                    g.bv_zext(masked, w)
                } else {
                    masked
                };
                let node = match kind {
                    "shl" => g.bv_shl(na, sh),
                    "shr" => if signed { g.bv_ashr(na, sh) } else { g.bv_lshr(na, sh) },
                    "rotl" => g.bv_fshl(na, na, sh),
                    "rotr" => g.bv_fshr(na, na, sh),
                    _ => unreachable!(),
                };
                return Ok(SpecVal::scalar(node, signed));
            }
        }
    }

    // Unfold module/imported function definition directly over evaluated SpecVal args.
    if fuel > 0 {
        if let Some(def) = ctx.lookup_fn(raw_op) {
            if def.params.len() == vals.len() {
                let mut callee_env = HashMap::with_capacity(vals.len());
                for (i, (pname, val)) in def.params.iter().zip(vals.iter()).enumerate() {
                    let coerced = match (def.param_hints.get(i).and_then(|o| o.as_ref()), val) {
                        (Some(SpecTypeShape::Scalar(SemTy::Bv(w), sgn)), SpecVal::Scalar { node, .. })
                            if g.ty(*node) != SemTy::Bv(*w) =>
                        {
                            let aw = g.bv_width(*node);
                            let n2 = if aw > *w { g.bv_trunc(*node, *w) } else { g.bv_zext(*node, *w) };
                            SpecVal::scalar(n2, *sgn)
                        }
                        _ => val.clone(),
                    };
                    if pname != "_" {
                        callee_env.insert(pname.clone(), coerced);
                    }
                }
                return lower_spec_term_ctx(
                    g,
                    def.body,
                    &callee_env,
                    def.ret_hint.as_ref().or(hint),
                    ctx,
                    fuel - 1,
                );
            }
        }
    }

    Err(format!(
        "unsupported operation `{raw_op}` ({} arg(s)) in `bv_decide`",
        vals.len()
    ))
}

fn suffix_width(name: &str, prefix: &str, word_bits: u16) -> Option<(u16, bool)> {
    let rest = name.strip_prefix(prefix)?;
    parse_width_tag(rest, word_bits)
}

fn parse_width_tag(tag: &str, word_bits: u16) -> Option<(u16, bool)> {
    match tag {
        "i8" => Some((8, true)),
        "i16" => Some((16, true)),
        "i32" => Some((32, true)),
        "i64" => Some((64, true)),
        "i128" => Some((128, true)),
        "u8" => Some((8, false)),
        "u16" => Some((16, false)),
        "u32" => Some((32, false)),
        "u64" => Some((64, false)),
        "u128" => Some((128, false)),
        "usize" => Some((word_bits, false)),
        "isize" => Some((word_bits, true)),
        _ => None,
    }
}

fn parse_conv_name(name: &str, word_bits: u16) -> Option<(u16, bool, u16, bool)> {
    let trimmed = name.strip_prefix("wrapping-").unwrap_or(name);
    let (lhs, rhs) = trimmed.split_once("-to-")?;
    let (fw, fs) = parse_width_tag(lhs, word_bits)?;
    let (tw, ts) = parse_width_tag(rhs, word_bits)?;
    Some((fw, fs, tw, ts))
}

/// Curated mathematical `spec` equivalence obligations for representative prelude prims,
/// demonstrating end-to-end functional correctness proofs (`llvm body == mathematical spec`).
fn build_builtin_spec_obligation(
    full_name: &str,
    prim_name: &str,
    lowered: &SemProgram,
    params: &[SemParam],
    _word_bits: u16,
    is_big_endian: bool,
) -> Option<Obligation> {
    let (res_node, res_poison) = lowered.result.as_scalar()?;
    let mut g = lowered.graph.clone();

    let (spec_name, eq_node) = match prim_name {
        "saturating-mul-i8" => {
            let a = lowered.params[0].1;
            let b = lowered.params[1].1;
            let a16 = g.bv_sext(a, 16);
            let b16 = g.bv_sext(b, 16);
            let prod = g.bv_mul(a16, b16);
            let max16 = g.bv_const(16, 127);
            let min16 = g.bv_const(16, (-128i128) as u128);
            let too_hi = g.bv_slt(max16, prod);
            let too_lo = g.bv_slt(prod, min16);
            let trunc = g.bv_trunc(prod, 8);
            let max8 = g.bv_const(8, 127);
            let min8 = g.bv_const(8, (-128i128) as u128);
            let c1 = g.ite(too_hi, max8, trunc);
            let expected = g.ite(too_lo, min8, c1);
            ("clamp_i8(sext16(a) * sext16(b))", g.bv_eq(res_node, expected))
        }
        "wrapping-shl-i8" => {
            let a = lowered.params[0].1;
            let s = lowered.params[1].1;
            let mask = g.bv_const(32, 7);
            let smod = g.bv_and(s, mask);
            let smod8 = g.bv_trunc(smod, 8);
            let expected = g.bv_shl(a, smod8);
            ("shl_i8(a, s mod 8)", g.bv_eq(res_node, expected))
        }
        "simd-bitselect" => {
            let m = lowered.params[0].1;
            let a = lowered.params[1].1;
            let b = lowered.params[2].1;
            let x = g.bv_xor(a, b);
            let y = g.bv_and(x, m);
            let expected = g.bv_xor(y, b);
            ("mux128(m, a, b) == ((a ^ b) & m) ^ b", g.bv_eq(res_node, expected))
        }
        "simd-u8x16-splat" => {
            let byte = lowered.params[0].1;
            let mut acc = byte;
            for _ in 1..16 {
                acc = g.bv_concat(acc, byte);
            }
            ("repeat_u8_x16(b)", g.bv_eq(res_node, acc))
        }
        "simd-u16x8-splat" => {
            let lane = lowered.params[0].1;
            let mut acc = lane;
            for _ in 1..8 {
                acc = g.bv_concat(acc, lane);
            }
            ("repeat_u16_x8(v)", g.bv_eq(res_node, acc))
        }
        "simd-u32x4-splat" => {
            let lane = lowered.params[0].1;
            let mut acc = lane;
            for _ in 1..4 {
                acc = g.bv_concat(acc, lane);
            }
            ("repeat_u32_x4(v)", g.bv_eq(res_node, acc))
        }
        "simd-u64x2-splat" => {
            let lane = lowered.params[0].1;
            let acc = g.bv_concat(lane, lane);
            ("repeat_u64_x2(v)", g.bv_eq(res_node, acc))
        }
        "simd-u8x16-add" | "simd-u8x16-sub" | "simd-u8x16-cmpeq" | "simd-u8x16-cmplt"
        | "simd-u8x16-cmpgt" | "simd-u16x8-add" | "simd-u16x8-sub" | "simd-u16x8-cmpeq"
        | "simd-u16x8-cmplt" | "simd-i16x8-cmplt" | "simd-i16x8-smin" | "simd-i16x8-smax"
        | "simd-u32x4-add" | "simd-u32x4-sub" | "simd-u32x4-cmpeq" | "simd-u32x4-cmplt"
        | "simd-i32x4-smin" | "simd-i32x4-smax" | "simd-u64x2-add" | "simd-u64x2-sub" => {
            let (lanes, ew): (u16, u16) = if prim_name.contains("x16-") {
                (16, 8)
            } else if prim_name.contains("x8-") {
                (8, 16)
            } else if prim_name.contains("x4-") {
                (4, 32)
            } else {
                (2, 64)
            };
            let va = lowered.params[0].1;
            let vb = lowered.params[1].1;
            let all_ones = g.bv_const(ew, SemGraph::mask(ew));
            let zeros = g.bv_const(ew, 0);
            let mut lane_vals = Vec::with_capacity(lanes as usize);
            for lane in 0..lanes {
                let lo = lane * ew;
                let hi = lo + ew - 1;
                let la = g.bv_extract(va, hi, lo);
                let lb = g.bv_extract(vb, hi, lo);
                let out = if prim_name.ends_with("-add") {
                    g.bv_add(la, lb)
                } else if prim_name.ends_with("-sub") {
                    g.bv_sub(la, lb)
                } else if prim_name.ends_with("-cmpeq") {
                    let c = g.bv_eq(la, lb);
                    g.ite(c, all_ones, zeros)
                } else if prim_name.ends_with("-cmplt") {
                    let c = if prim_name.contains("-i") {
                        g.bv_slt(la, lb)
                    } else {
                        g.bv_ult(la, lb)
                    };
                    g.ite(c, all_ones, zeros)
                } else if prim_name.ends_with("-cmpgt") {
                    let c = g.bv_ult(lb, la);
                    g.ite(c, all_ones, zeros)
                } else if prim_name.ends_with("-smin") {
                    let c = g.bv_slt(la, lb);
                    g.ite(c, la, lb)
                } else {
                    let c = g.bv_slt(lb, la);
                    g.ite(c, la, lb)
                };
                lane_vals.push(out);
            }
            let mut acc = *lane_vals.last().unwrap();
            for &lv in lane_vals.iter().rev().skip(1) {
                acc = g.bv_concat(acc, lv);
            }
            (prim_name, g.bv_eq(res_node, acc))
        }
        "simd-u8x16-movemask" => {
            let v = lowered.params[0].1;
            let mut acc = g.bv_extract(v, 7, 7);
            for lane in 1..16u16 {
                let sign_bit = g.bv_extract(v, lane * 8 + 7, lane * 8 + 7);
                acc = g.bv_concat(sign_bit, acc);
            }
            let expected = g.bv_zext(acc, 32);
            ("pack_sign_bits_16x8(v)", g.bv_eq(res_node, expected))
        }
        "u128-lo-u64" => {
            let x = lowered.params[0].1;
            let expected = g.bv_extract(x, 63, 0);
            ("extract[63:0](x)", g.bv_eq(res_node, expected))
        }
        "u128-hi-u64" => {
            let x = lowered.params[0].1;
            let expected = g.bv_extract(x, 127, 64);
            ("extract[127:64](x)", g.bv_eq(res_node, expected))
        }
        "simd-u32x4-pack" => {
            let a = lowered.params[0].1;
            let b = lowered.params[1].1;
            let c = lowered.params[2].1;
            let d = lowered.params[3].1;
            let expected = if is_big_endian {
                let hi = g.bv_concat(a, b);
                let lo = g.bv_concat(c, d);
                g.bv_concat(hi, lo)
            } else {
                let hi = g.bv_concat(d, c);
                let lo = g.bv_concat(b, a);
                g.bv_concat(hi, lo)
            };
            ("pack_u32x4(a, b, c, d)", g.bv_eq(res_node, expected))
        }
        "simd-u64x2-pack" => {
            let lo = lowered.params[0].1;
            let hi = lowered.params[1].1;
            let expected = if is_big_endian {
                g.bv_concat(lo, hi)
            } else {
                g.bv_concat(hi, lo)
            };
            ("pack_u64x2(lo, hi)", g.bv_eq(res_node, expected))
        }
        "simd-u16x8-shl" | "simd-u16x8-shr" | "simd-i16x8-ashr"
        | "simd-u32x4-shl" | "simd-u32x4-shr" | "simd-i32x4-ashr"
        | "simd-u32x4-rotl" | "simd-u32x4-rotr"
        | "simd-u64x2-shl" | "simd-u64x2-shr"
        | "simd-u64x2-rotl" | "simd-u64x2-rotr" => {
            let (lanes, ew): (u16, u16) = if prim_name.contains("x8-") {
                (8, 16)
            } else if prim_name.contains("x4-") {
                (4, 32)
            } else {
                (2, 64)
            };
            let va = lowered.params[0].1;
            let s32 = lowered.params[1].1;
            let mask = g.bv_const(32, (ew - 1) as u128);
            let sm = g.bv_and(s32, mask);
            let sh = if ew < 32 {
                g.bv_trunc(sm, ew)
            } else if ew > 32 {
                g.bv_zext(sm, ew)
            } else {
                sm
            };
            let mut lane_vals = Vec::with_capacity(lanes as usize);
            for lane in 0..lanes {
                let lo = lane * ew;
                let hi = lo + ew - 1;
                let la = g.bv_extract(va, hi, lo);
                let out = if prim_name.ends_with("-shl") {
                    g.bv_shl(la, sh)
                } else if prim_name.ends_with("-ashr") {
                    g.bv_ashr(la, sh)
                } else if prim_name.ends_with("-shr") {
                    g.bv_lshr(la, sh)
                } else if prim_name.ends_with("-rotl") {
                    g.bv_fshl(la, la, sh)
                } else {
                    g.bv_fshr(la, la, sh)
                };
                lane_vals.push(out);
            }
            let mut acc = *lane_vals.last().unwrap();
            for &lv in lane_vals.iter().rev().skip(1) {
                acc = g.bv_concat(acc, lv);
            }
            (prim_name, g.bv_eq(res_node, acc))
        }
        "ov-add-i8" => {
            let a = lowered.params[0].1;
            let b = lowered.params[1].1;
            let a16 = g.bv_sext(a, 16);
            let b16 = g.bv_sext(b, 16);
            let sum16 = g.bv_add(a16, b16);
            let min16 = g.bv_const(16, (-128i128) as u128);
            let max16 = g.bv_const(16, 127);
            let lo = g.bv_slt(sum16, min16);
            let hi = g.bv_slt(max16, sum16);
            let ov = g.or(lo, hi);
            let one = g.bv_const(8, 1);
            let zero = g.bv_const(8, 0);
            let expected = g.ite(ov, one, zero);
            ("overflow_i8(sext16(a) + sext16(b))", g.bv_eq(res_node, expected))
        }
        _ => return None,
    };

    let not_ub = g.not(lowered.ub_cond);
    let not_p = g.not(res_poison);
    let wd = g.and(not_ub, not_p);
    let goal = g.and(wd, eq_node);

    Some(Obligation::new(
        format!("{full_name}::equiv"),
        lowered.semantics_id.clone(),
        ObligationKind::FunctionalEquiv { spec_name: spec_name.to_string() },
        params.to_vec(),
        g,
        goal,
    ))
}
