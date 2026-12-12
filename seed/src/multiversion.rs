//! Core-level Clone-Then-Inline ISA Multi-Versioning pass.
//!
//! Runs after monomorphization (`crate::specialize`) and before `crate::simplify`
//! so that:
//! 1. Every `prim` with `runtime_variants` gets direct specialized leaf units
//!    `<prim>$isa_<hex>` (fixed to the HW body, `required_isa = mask`) and
//!    `<prim>$base` (fixed to the baseline body, `required_isa = 0`), while the
//!    canonical `<prim>` retains its runtime dispatcher for un-versioned callers.
//! 2. Functions marked `#[multiversion]` AND automatically hoisted hot/loop
//!    callers (calling runtime-detectable ISA prims or helpers) are cloned into:
//!    - `<fn>$mv_hw_<hex>` (`required_isa = mask`), with all internal calls to
//!      runtime-dispatched prims and cloned callees rewritten directly to their
//!      HW variants so the Core simplifier and LLVM `-O3` inline hardware
//!      instructions straight into caller loops with zero branches or indirect calls!
//!    - `<fn>$mv_base` (`required_isa = 0`), with internal calls rewritten to
//!      baseline variants (100% SIGILL-safe on baseline CPUs).
//!    - Original `<fn>` replaced by a single outer runtime check
//!      (`__cinch.cpu_has_isa_<hex>`) tail-calling `<fn>$mv_hw_<hex>` vs `<fn>$mv_base`.
//!
//! Two-layer SIGILL Soundness:
//! - `crate::simplify` refuses to inline any callee unless
//!   `(caller.required_isa & callee.required_isa) == callee.required_isa`.
//! - `crate::codegen` emits LLVM `"target-features"="..."` on every unit with
//!   `required_isa != 0`, preventing LLVM from hoisting ISA instructions across
//!   the runtime guard while enabling full `-O3` inlining inside `$mv_hw` clones.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::core::{
    ArtifactProfile, CBranch, Class, Core, FnDef, FnHints, FnMeta, GlobalId, InlineHint, LocalId,
    PrimAbiTy, PrimBodyPlan, PrimPlan, PrimTier, PrimUseContract, Program, TargetProfile, UnitRepr,
};

/// Maximum Core AST node count for automatic (unannotated) multi-version hoisting.
/// Explicit `#[multiversion]` overrides this budget.
const AUTO_MV_NODE_BUDGET: usize = 900;

/// Maximum number of automatically hoisted (non-`#[multiversion]`) units per
/// program to keep binary size tightly bounded.
const AUTO_MV_MAX_UNITS: usize = 64;

/// Maximum number of distinct hardware ISA tier clones emitted per
/// multi-versioned function (ordered most-specific first, before `$mv_base`).
const MAX_MV_TIERS: usize = 4;

/// Summary of multi-version transformations applied to one `Program`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MultiversionReport {
    pub specialized_prims: usize,
    pub cloned_functions: usize,
    pub explicit_roots: usize,
    pub auto_hoisted: usize,
}

/// Returns true when every mask in `masks` is guaranteed false given that every
/// mask in `failed_tiers` has already tested false at runtime.
/// (If `failed` is a bit-subset of `m`, then `has(m) => has(failed)`, so
/// `!has(failed) => !has(m)`.)
fn all_masks_refuted<'a>(mut masks: impl Iterator<Item = u64>, failed_tiers: &[u64]) -> bool {
    masks.all(|m| failed_tiers.iter().any(|&f| f != 0 && (m & f) == f))
}

/// Apply Core-level Clone-Then-Inline multi-versioning to `program` when
/// `profile.runtime_dispatch` is active on a native target.
pub fn apply(program: &mut Program, profile: &TargetProfile) -> MultiversionReport {
    apply_with_projection(program, profile, None)
}

pub(crate) fn apply_with_projection(program: &mut Program, profile: &TargetProfile, mut projection: Option<&mut crate::production_provenance::ProductionSourceProjection>) -> MultiversionReport {
    let mut report = MultiversionReport::default();
    if !profile.runtime_dispatch || profile.artifact != ArtifactProfile::Native {
        return report;
    }

    // 1. Collect all `prim` units with at least one runtime-detectable variant.
    //    Preserve ALL variants in descending specificity order so multi-tier
    //    prims (e.g. SME2 -> SME -> SVE -> baseline, or AVX-512 -> AVX2 -> baseline)
    //    get specialized leaf units for every tier.
    //    Map: prim unit name -> Vec<(required_isa, body_index, llvm_features)>
    let mut prim_variants: BTreeMap<String, Vec<(u64, usize, String)>> = BTreeMap::new();
    for p in &program.prims {
        if !p.runtime_variants.is_empty() {
            let mut vs: Vec<(u64, usize, String)> = p
                .runtime_variants
                .iter()
                .map(|v| (v.required_isa, v.body_index, v.llvm_features.clone()))
                .collect();
            vs.sort_by(|a, b| {
                b.0.count_ones()
                    .cmp(&a.0.count_ones())
                    .then_with(|| b.0.cmp(&a.0))
            });
            prim_variants.insert(p.unit.clone(), vs);
        }
    }
    if prim_variants.is_empty() {
        return report;
    }

    // 2. Build direct call graph and bottom-up `isa_top(fn) -> u64` +
    //    `isa_variant_sets(fn) -> BTreeSet<u64>`.
    let mut direct_calls: HashMap<String, Vec<String>> = HashMap::new();
    let mut self_recursive: HashSet<String> = HashSet::new();
    let mut fn_nodes: HashMap<String, usize> = HashMap::new();

    for f in &program.fns {
        if f.prim.is_some() || f.meta.prim_body || f.ctor.is_some() {
            continue;
        }
        let mut refs = Vec::new();
        collect_global_refs(&f.body, &mut refs);
        if refs.iter().any(|r| r == &f.id.0) {
            self_recursive.insert(f.id.0.to_string());
        }
        fn_nodes.insert(f.id.0.to_string(), count_nodes(&f.body));
        direct_calls.insert(f.id.0.to_string(), refs);
    }

    let mut isa_deps: HashMap<String, u64> = HashMap::new();
    let mut isa_variant_sets: HashMap<String, BTreeSet<u64>> = HashMap::new();
    for (unit, vs) in &prim_variants {
        if let Some(&(top_mask, _, _)) = vs.first() {
            isa_deps.insert(unit.clone(), top_mask);
        }
        let set: BTreeSet<u64> = vs.iter().map(|(m, _, _)| *m).filter(|&m| m != 0).collect();
        isa_variant_sets.insert(unit.clone(), set);
    }
    // Fixed-point propagation up the call graph.
    loop {
        let mut changed = false;
        for (caller, callees) in &direct_calls {
            let mut m = isa_deps.get(caller).copied().unwrap_or(0);
            let mut vset = isa_variant_sets.get(caller).cloned().unwrap_or_default();
            let old_len = vset.len();
            for callee in callees {
                if let Some(&cm) = isa_deps.get(callee) {
                    m |= cm;
                }
                if let Some(cset) = isa_variant_sets.get(callee) {
                    vset.extend(cset.iter().copied());
                }
            }
            if m != 0 && isa_deps.get(caller).copied().unwrap_or(0) != m {
                isa_deps.insert(caller.clone(), m);
                changed = true;
            }
            if vset.len() != old_len {
                isa_variant_sets.insert(caller.clone(), vset);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // Helper: compute ordered multi-tier ISA mask list for a function.
    let compute_tiers = |name: &str| -> Vec<u64> {
        let mut cands: BTreeSet<u64> = isa_variant_sets.get(name).cloned().unwrap_or_default();
        if let Some(&top) = isa_deps.get(name) {
            if top != 0 {
                cands.insert(top);
            }
        }
        let mut tiers: Vec<u64> = cands.into_iter().filter(|&m| m != 0).collect();
        tiers.sort_by(|a, b| b.count_ones().cmp(&a.count_ones()).then_with(|| b.cmp(a)));
        tiers.truncate(MAX_MV_TIERS);
        tiers
    };

    // 3. Determine which regular functions to multi-version:
    //    - Explicit `#[multiversion]` roots with `isa_deps != 0` and `arity >= 1`.
    //    - Auto-hoisted callers: any function with `isa_deps != 0`, `arity >= 1`,
    //      not `main`, that directly calls an ISA prim or ISA-dependent callee and
    //      is either loop-bearing (`self_recursive` or `#tail`) or within
    //      `AUTO_MV_NODE_BUDGET`.
    //    - Transitive closure: for every selected function, also clone its transitive
    //      non-prim callees that have `isa_deps != 0` so inner calls bypass dispatchers!
    let mut to_clone: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    let fn_index: HashMap<String, usize> = program
        .fns
        .iter()
        .enumerate()
        .map(|(i, f)| (f.id.0.to_string(), i))
        .collect();

    // First pass: explicit `#[multiversion]` roots.
    for f in &program.fns {
        if !is_cloneable_fn(f) {
            continue;
        }
        let tiers = compute_tiers(&f.id.0);
        if !tiers.is_empty() && f.hints.multiversion {
            to_clone.insert(f.id.0.to_string(), tiers);
            report.explicit_roots += 1;
        }
    }

    // Second pass: automatic hoisting of hot/loop callers up to budget.
    let mut auto_candidates: Vec<(String, Vec<u64>)> = Vec::new();
    for f in &program.fns {
        if !is_cloneable_fn(f) || to_clone.contains_key(f.id.0.as_str()) {
            continue;
        }
        if is_entry_or_test_driver(&f.id.0) {
            continue;
        }
        let tiers = compute_tiers(&f.id.0);
        if tiers.is_empty() {
            continue;
        }
        let is_loop = self_recursive.contains(f.id.0.as_str()) || f.id.0.contains("#tail");
        let size = fn_nodes.get(f.id.0.as_str()).copied().unwrap_or(usize::MAX);
        // Directly uses a runtime-dispatched prim, OR is a loop/small helper wrapping one.
        let calls_prim_or_loop = direct_calls
            .get(f.id.0.as_str())
            .map(|cs| cs.iter().any(|c| prim_variants.contains_key(c)))
            .unwrap_or(false)
            || is_loop
            || size <= AUTO_MV_NODE_BUDGET;
        if calls_prim_or_loop && (is_loop || size <= AUTO_MV_NODE_BUDGET) {
            auto_candidates.push((f.id.0.to_string(), tiers));
        }
    }
    // Deterministic ordering by name so Stage 2/3 output is stable.
    auto_candidates.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, tiers) in auto_candidates.into_iter().take(AUTO_MV_MAX_UNITS) {
        if to_clone.insert(name, tiers).is_none() {
            report.auto_hoisted += 1;
        }
    }

    // Third pass: transitive closure downward into any ISA-dependent callee so
    // cloned `$mv_hw` bodies NEVER hit an inner runtime dispatcher.
    let mut worklist: Vec<String> = to_clone.keys().cloned().collect();
    while let Some(name) = worklist.pop() {
        if let Some(callees) = direct_calls.get(&name) {
            for callee in callees {
                if to_clone.contains_key(callee) || prim_variants.contains_key(callee) {
                    continue;
                }
                if let Some(&idx) = fn_index.get(callee) {
                    let cf = &program.fns[idx];
                    if is_cloneable_fn(cf) {
                        let ctiers = compute_tiers(callee);
                        if !ctiers.is_empty() {
                            to_clone.insert(callee.clone(), ctiers);
                            worklist.push(callee.clone());
                        }
                    }
                }
            }
        }
    }

    // 4. Synthesize specialized leaf prims (`<prim>$isa_<hex>` for EVERY
    //    runtime variant, plus `<prim>$base`) for every runtime-dispatched `prim`.
    let mut hw_prim_variants: HashMap<String, Vec<(u64, String)>> = HashMap::new();
    let mut base_prim_name: HashMap<String, String> = HashMap::new();
    let mut new_prims: Vec<PrimPlan> = Vec::new();
    let mut new_fns: Vec<FnDef> = Vec::new();

    for p in &program.prims {
        let Some(variants) = prim_variants.get(&p.unit) else {
            continue;
        };
        let mut specialized_list: Vec<(u64, String)> = Vec::with_capacity(variants.len());
        let orig_fn = fn_index.get(&p.unit).map(|&idx| &program.fns[idx]);

        for &(mask, hw_idx, _) in variants {
            let suffix = crate::isa::mask_suffix(mask);
            let hw_unit = format!("{}${suffix}", p.unit);

            let mut hw_plan = p.clone();
            hw_plan.unit = hw_unit.clone();
            hw_plan.name = format!("{}${suffix}", p.name);
            hw_plan.selected = hw_idx;
            hw_plan.selected_why = format!("runtime-specialized ISA variant (mask 0x{mask:x})");
            hw_plan.family_units = vec![(p.bodies[hw_idx].family.clone(), hw_idx)];
            hw_plan.runtime_variants.clear();
            hw_plan.required_isa = mask;
            new_prims.push(hw_plan);

            if let Some(orig) = orig_fn {
                let mut hw_fn = orig.clone();
                hw_fn.id = GlobalId(hw_unit.clone().into());
                // Use `InlineHint::Inline` (NOT `Always`) so LLVM inlines freely into
                // matching `target-features` callers (`$mv_hw`) while never forcing
                // cross-feature inlining into baseline dispatchers.
                hw_fn.hints.inline = Some(InlineHint::Inline);
                hw_fn.hints.required_isa = mask;
                if let Some(p) = projection.as_deref_mut() { p.copy_unit(&orig.id, &hw_fn); }
                new_fns.push(hw_fn);
            }
            specialized_list.push((mask, hw_unit));
        }

        let base_unit = format!("{}$base", p.unit);
        let mut base_plan = p.clone();
        base_plan.unit = base_unit.clone();
        base_plan.name = format!("{}$base", p.name);
        base_plan.family_units = vec![(p.bodies[p.selected].family.clone(), p.selected)];
        base_plan.runtime_variants.clear();
        base_plan.required_isa = 0;
        new_prims.push(base_plan);

        if let Some(orig) = orig_fn {
            let mut base_fn = orig.clone();
            base_fn.id = GlobalId(base_unit.clone().into());
            base_fn.hints.inline = Some(InlineHint::Inline);
            base_fn.hints.required_isa = 0;
            if let Some(p) = projection.as_deref_mut() { p.copy_unit(&orig.id, &base_fn); }
            new_fns.push(base_fn);
        }

        hw_prim_variants.insert(p.unit.clone(), specialized_list);
        base_prim_name.insert(p.unit.clone(), base_unit);
        report.specialized_prims += 1;
    }

    // 5. Synthesize one pure `PrimPlan` feature-check helper per distinct ISA mask
    //    needed by cloned dispatchers (`__cinch.cpu_has_isa_<hex>`).
    let needed_masks: BTreeSet<u64> = to_clone.values().flat_map(|ts| ts.iter().copied()).collect();
    let mut check_unit_for_mask: HashMap<u64, String> = HashMap::new();
    for mask in needed_masks {
        let check_unit = format!("__cinch.cpu_has_isa_{mask:x}");
        if !program.prims.iter().any(|p| p.unit == check_unit) {
            let (check_plan, check_fn) = build_cpu_check_prim(&check_unit, mask);
            new_prims.push(check_plan);
            if let Some(p) = projection.as_deref_mut() { p.unavailable(&check_fn); }
            new_fns.push(check_fn);
        }
        check_unit_for_mask.insert(mask, check_unit);
    }

    // 6. Clone every selected function into `<fn>$mv_hw_<hex>` (one per tier)
    //    and `<fn>$mv_base`, rewrite calls inside every clone, and replace `<fn>`
    //    with a descending-specificity runtime tier dispatch chain.
    let mut hw_fn_tiers: HashMap<String, Vec<(u64, String)>> = HashMap::new();
    let mut base_fn_names: HashMap<String, String> = HashMap::new();
    for (orig, tiers) in &to_clone {
        let tier_names: Vec<(u64, String)> = tiers
            .iter()
            .map(|&m| (m, format!("{orig}$mv_hw_{m:x}")))
            .collect();
        hw_fn_tiers.insert(orig.clone(), tier_names);
        base_fn_names.insert(orig.clone(), format!("{orig}$mv_base"));
    }

    for (orig, tiers) in &to_clone {
        let Some(&idx) = fn_index.get(orig) else {
            continue;
        };
        let orig_fn = program.fns[idx].clone();
        let tier_clones = &hw_fn_tiers[orig];
        let base_name = &base_fn_names[orig];

        // Build one HW clone per tier mask in descending specificity order.
        for (tier_idx, &(mask, ref hw_name)) in tier_clones.iter().enumerate() {
            let prior_tiers = &tiers[..tier_idx];
            let mut hw_fn = orig_fn.clone();
            hw_fn.id = GlobalId(hw_name.clone().into());
            hw_fn.hints.multiversion = false;
            hw_fn.hints.required_isa |= mask;
            rewrite_globals(&mut hw_fn.body, &|g| {
                if let Some(pvs) = hw_prim_variants.get(g) {
                    if let Some((_, target)) = pvs.iter().find(|(pm, _)| (mask & *pm) == *pm) {
                        return Some(target.clone());
                    }
                    if all_masks_refuted(pvs.iter().map(|(pm, _)| *pm), prior_tiers) {
                        return base_prim_name.get(g).cloned();
                    }
                    return None;
                }
                if let Some(fvs) = hw_fn_tiers.get(g) {
                    if let Some((_, target)) = fvs.iter().find(|(cm, _)| (mask & *cm) == *cm) {
                        return Some(target.clone());
                    }
                    if all_masks_refuted(fvs.iter().map(|(cm, _)| *cm), prior_tiers) {
                        return base_fn_names.get(g).cloned();
                    }
                    return None;
                }
                None
            });
            if let Some(p) = projection.as_deref_mut() { p.copy_unit(&orig_fn.id, &hw_fn); }
            new_fns.push(hw_fn);
        }

        // Build baseline clone: rewrite calls to baseline prims/callees when all
        // their HW variants have already been refuted by this dispatcher's tiers.
        let mut base_fn = orig_fn.clone();
        base_fn.id = GlobalId(base_name.clone().into());
        base_fn.hints.multiversion = false;
        base_fn.hints.required_isa = 0;
        rewrite_globals(&mut base_fn.body, &|g| {
            if let Some(pvs) = hw_prim_variants.get(g) {
                if all_masks_refuted(pvs.iter().map(|(pm, _)| *pm), tiers) {
                    return base_prim_name.get(g).cloned();
                }
                return None;
            }
            if let Some(fvs) = hw_fn_tiers.get(g) {
                if all_masks_refuted(fvs.iter().map(|(cm, _)| *cm), tiers) {
                    return base_fn_names.get(g).cloned();
                }
                return None;
            }
            None
        });
        if let Some(p) = projection.as_deref_mut() { p.copy_unit(&orig_fn.id, &base_fn); }
        new_fns.push(base_fn);

        // Replace original function body with multi-tier runtime check chain
        // (highest specificity first, falling back through intermediate tiers to `$mv_base`).
        let param_vars: Vec<Core> = (0..orig_fn.params.len())
            .map(|i| Core::Var(LocalId(i)))
            .collect();
        let mut dispatch_body = Core::App(
            Box::new(Core::Global(GlobalId(base_name.clone().into()), Vec::new())),
            param_vars.clone(),
        );
        for &(tier_mask, ref hw_name) in tier_clones.iter().rev() {
            let check_unit = check_unit_for_mask[&tier_mask].clone();
            dispatch_body = Core::If(
                Box::new(Core::App(
                    Box::new(Core::Global(GlobalId(check_unit.into()), Vec::new())),
                    vec![Core::Unit],
                )),
                CBranch::new(Core::App(
                    Box::new(Core::Global(GlobalId(hw_name.clone().into()), Vec::new())),
                    param_vars.clone(),
                )),
                CBranch::new(dispatch_body),
            );
        }

        let orig_mut = &mut program.fns[idx];
        orig_mut.body = dispatch_body;
        if let Some(p) = projection.as_deref_mut() { p.retain(orig_mut); }
        // Keep the entry dispatcher out of line if un-versioned callers invoke it
        // (multi-versioned callers already bypass it directly to `$mv_hw`/`$mv_base`).
        orig_mut.hints.multiversion = false;
        orig_mut.hints.required_isa = 0;

        report.cloned_functions += 1;
    }

    program.prims.extend(new_prims);
    program.fns.extend(new_fns);
    report
}

fn is_cloneable_fn(f: &FnDef) -> bool {
    f.prim.is_none()
        && !f.meta.prim_body
        && f.ctor.is_none()
        && f.hints.required_isa == 0
        && !f.params.is_empty()
        && !f.id.0.contains("$mv_")
        && !f.id.0.starts_with("__cinch.")
}

fn is_entry_or_test_driver(name: &str) -> bool {
    name == "main" || name.ends_with(".main") || name.contains(".test-")
}

/// Synthesize a pure 1-arg (`Unit -> Bool`) runtime ISA check primitive backed
/// by `cinch_cpu_features() -> i64`.
fn build_cpu_check_prim(unit: &str, mask: u64) -> (PrimPlan, FnDef) {
    let fragment = format!(
        "  %f = call i64 @cinch_cpu_features()\n  %m = and i64 %f, {mask}\n  %ok = icmp eq i64 %m, {mask}\n  %r = zext i1 %ok to i8\n  ret i8 %r"
    );
    let body = PrimBodyPlan {
        family: "llvm".to_string(),
        fragment,
        when: None,
        immarg: Vec::new(),
        uses: vec![PrimUseContract {
            symbol: "cinch_cpu_features".to_string(),
            ty: "U64".to_string(),
            args: Vec::new(),
            result: Some(PrimAbiTy::Int { bits: 64, signed: false }),
        }],
        assumptions: Vec::new(),
        trusted: true,
        trust_id: String::new(),
        validation: "runtime-isa-check".to_string(),
        guard_memory_free: false,
        receipts: Vec::new(),
    };
    let plan = PrimPlan {
        unit: unit.to_string(),
        module: "__cinch".to_string(),
        name: unit.to_string(),
        ty: "Unit -> Bool".to_string(),
        arity: 1,
        args: vec![PrimAbiTy::Int { bits: 64, signed: false }],
        res: PrimAbiTy::Int { bits: 8, signed: false },
        res_bool: true,
        pure: true,
        tier: PrimTier::Verified,
        laws: Vec::new(),
        proofs: Vec::new(),
        spec: None,
        selected: 0,
        selected_why: "synthesized runtime CPU ISA bitmask probe".to_string(),
        family_units: vec![("llvm".to_string(), 0)],
        bodies: vec![body],
        identity: format!("prim:{unit}"),
        runtime_variants: Vec::new(),
        required_isa: 0,
    };
    let mut meta = FnMeta::default();
    meta.prim_body = true;
    meta.pure = true;
    let mut hints = FnHints::default();
    hints.inline = Some(InlineHint::Always);
    let mut repr = UnitRepr::default();
    repr.params = vec![Class::Raw];
    repr.result = Some(Class::Raw);
    let fndef = FnDef {
        id: GlobalId(unit.to_string().into()),
        params: vec!["p0".to_string()],
        body: Core::Unit,
        prim: None,
        ctor: None,
        hints,
        meta,
        repr,
    };
    (plan, fndef)
}

#[crate::grows_stack]
fn collect_global_refs(e: &Core, out: &mut Vec<String>) {
    match e {
        Core::Global(g, _) => out.push(g.0.to_string()),
        Core::App(f, args) => {
            collect_global_refs(f, out);
            for a in args {
                collect_global_refs(a, out);
            }
        }
        Core::Lam { fn_id, env, .. } => {
            out.push(fn_id.0.to_string());
            for a in env {
                collect_global_refs(a, out);
            }
        }
        Core::Let(_, _, v, b) => {
            collect_global_refs(v, out);
            collect_global_refs(b, out);
        }
        Core::Join { body, rest, .. } => {
            collect_global_refs(body, out);
            collect_global_refs(rest, out);
        }
        Core::Jump { args, .. } => {
            for a in args {
                collect_global_refs(a, out);
            }
        }
        Core::If(c, t, f) => {
            collect_global_refs(c, out);
            collect_global_refs(&t.body, out);
            collect_global_refs(&f.body, out);
        }
        Core::Case { scrut, alts } => {
            collect_global_refs(scrut, out);
            for a in alts {
                collect_global_refs(&a.body, out);
            }
        }
        Core::DictProj(x, _, _, _)
        | Core::Proj(x, _)
        | Core::ClosureEnv { closure: x, .. }
        | Core::Demand(x, _)
        | Core::BoxInit(_, x, _)
        | Core::BoxGet(x, _)
        | Core::BoxClear(x, _)
        | Core::RefSet(_, x, _)
        | Core::LazyInit(_, x)
        | Core::Dup(_, _, x)
        | Core::Drop(_, _, x) => collect_global_refs(x, out),
        Core::Release(rel) => { let x = &rel.body; collect_global_refs(x, out) },
        Core::ClosureIs { closure, fn_id, .. } => {
            out.push(fn_id.0.to_string());
            collect_global_refs(closure, out);
        }
        Core::Reuse { args, .. } => {
            for a in args {
                collect_global_refs(a, out);
            }
        }
        Core::InstDict(_, args, _) => {
            for a in args {
                collect_global_refs(a, out);
            }
        }
        Core::Quote { holes, .. } => {
            for h in holes {
                collect_global_refs(h, out);
            }
        }
        Core::DeclsQuote { holes, .. } => {
            for h in holes {
                collect_global_refs(h, out);
            }
        }
        _ => {}
    }
}

#[crate::grows_stack]
fn count_nodes(e: &Core) -> usize {
    1 + match e {
        Core::App(f, args) => count_nodes(f) + args.iter().map(count_nodes).sum::<usize>(),
        Core::Lam { env, .. } => env.iter().map(count_nodes).sum(),
        Core::Let(_, _, v, b) => count_nodes(v) + count_nodes(b),
        Core::Join { body, rest, .. } => count_nodes(body) + count_nodes(rest),
        Core::Jump { args, .. } => args.iter().map(count_nodes).sum(),
        Core::If(c, t, f) => count_nodes(c) + count_nodes(&t.body) + count_nodes(&f.body),
        Core::Case { scrut, alts } => {
            count_nodes(scrut) + alts.iter().map(|a| count_nodes(&a.body)).sum::<usize>()
        }
        Core::DictProj(x, _, _, _)
        | Core::Proj(x, _)
        | Core::ClosureIs { closure: x, .. }
        | Core::ClosureEnv { closure: x, .. }
        | Core::Demand(x, _)
        | Core::BoxInit(_, x, _)
        | Core::BoxGet(x, _)
        | Core::BoxClear(x, _)
        | Core::RefSet(_, x, _)
        | Core::LazyInit(_, x)
        | Core::Dup(_, _, x)
        | Core::Drop(_, _, x) => count_nodes(x),
        Core::Release(rel) => { let x = &rel.body; count_nodes(x) },
        Core::Reuse { args, .. } => args.iter().map(count_nodes).sum(),
        Core::InstDict(_, args, _) => args.iter().map(count_nodes).sum(),
        Core::Quote { holes, .. } => holes.iter().map(count_nodes).sum(),
        Core::DeclsQuote { holes, .. } => holes.iter().map(count_nodes).sum(),
        _ => 0,
    }
}

fn rewrite_globals<F: Fn(&str) -> Option<String>>(e: &mut Core, f: &F) {
    match e {
        Core::Global(g, _) => {
            if let Some(next) = f(&g.0) {
                g.0 = next.into();
            }
        }
        Core::App(head, args) => {
            rewrite_globals(head, f);
            for a in args {
                rewrite_globals(a, f);
            }
        }
        Core::Lam { fn_id, env, .. } => {
            if let Some(next) = f(&fn_id.0) {
                fn_id.0 = next.into();
            }
            for a in env {
                rewrite_globals(a, f);
            }
        }
        Core::Let(_, _, v, b) => {
            rewrite_globals(v, f);
            rewrite_globals(b, f);
        }
        Core::Join { body, rest, .. } => {
            rewrite_globals(body, f);
            rewrite_globals(rest, f);
        }
        Core::Jump { args, .. } => {
            for a in args {
                rewrite_globals(a, f);
            }
        }
        Core::If(c, t, el) => {
            rewrite_globals(c, f);
            rewrite_globals(&mut t.body, f);
            rewrite_globals(&mut el.body, f);
        }
        Core::Case { scrut, alts } => {
            rewrite_globals(scrut, f);
            for a in alts {
                rewrite_globals(&mut a.body, f);
            }
        }
        Core::DictProj(x, _, _, _)
        | Core::Proj(x, _)
        | Core::ClosureEnv { closure: x, .. }
        | Core::Demand(x, _)
        | Core::BoxInit(_, x, _)
        | Core::BoxGet(x, _)
        | Core::BoxClear(x, _)
        | Core::RefSet(_, x, _)
        | Core::LazyInit(_, x)
        | Core::Dup(_, _, x)
        | Core::Drop(_, _, x) => rewrite_globals(x, f),
        Core::Release(rel) => { let x = &mut rel.body; rewrite_globals(x, f) },
        Core::ClosureIs { closure, fn_id, .. } => {
            if let Some(next) = f(&fn_id.0) {
                fn_id.0 = next.into();
            }
            rewrite_globals(closure, f);
        }
        Core::Reuse { args, .. } => {
            for a in args {
                rewrite_globals(a, f);
            }
        }
        Core::InstDict(_, args, _) => {
            for a in args {
                rewrite_globals(a, f);
            }
        }
        Core::Quote { holes, .. } => {
            for h in holes {
                rewrite_globals(h, f);
            }
        }
        Core::DeclsQuote { holes, .. } => {
            for h in holes {
                rewrite_globals(h, f);
            }
        }
        _ => {}
    }
}


#[cfg(test)]
mod production_source_projection_tests {
    use super::*;

    #[test]
    fn actual_multiversion_copies_keep_formals_locals_and_unavailable_isa_helpers() {
        let (mut plan, primitive) = build_cpu_check_prim("Input.primitive", 1);
        plan.runtime_variants.push(crate::core::RuntimePrimVariant {
            body_index: 0, required_isa: 1, llvm_features: String::new(),
        });
        let id = GlobalId("Input.versioned".into());
        let caller = FnDef {
            id: id.clone(), params: vec!["value".into()],
            body: Core::Let(LocalId(40), Class::Raw, Box::new(Core::Var(LocalId(0))),
                Box::new(Core::App(Box::new(Core::Global(primitive.id.clone(), Vec::new())), vec![Core::Var(LocalId(40))]))),
            prim: None, ctor: None, hints: FnHints { multiversion: true, ..Default::default() },
            meta: FnMeta::default(), repr: UnitRepr { params: vec![Class::Raw], ..Default::default() },
        };
        let mut program = Program::from_functions(vec![primitive, caller]);
        program.prims.push(plan);
        let mut projection = crate::production_provenance::ProductionSourceProjection::from_input(&program);
        let mut profile = TargetProfile::native();
        profile.runtime_dispatch = true;
        let report = apply_with_projection(&mut program, &profile, Some(&mut projection));
        assert_eq!(report.cloned_functions, 1);
        let copies: Vec<_> = program.fns.iter().filter(|f| f.id != id && projection.original_unit(&f.id) == Some(&id)).collect();
        assert_eq!(copies.len(), 2);
        for copy in copies {
            assert_eq!(projection.source_parameter(&copy.id, 0).unwrap(), (&id, LocalId(0)));
            assert_eq!(projection.source_local(&copy.id, LocalId(40)).unwrap(), (&id, LocalId(40)));
            assert!(projection.source_parameter(&copy.id, 1).is_err());
        }
        assert_eq!(projection.source_parameter(&id, 0).unwrap(), (&id, LocalId(0)));
        assert!(projection.source_local(&id, LocalId(40)).is_err(), "dispatcher did not keep the old body");
        let check = GlobalId("__cinch.cpu_has_isa_1".into());
        assert!(program.fns.iter().any(|f| f.id == check));
        assert!(projection.original_unit(&check).is_none());
        assert!(projection.source_parameter(&check, 0).is_err());
    }
}
