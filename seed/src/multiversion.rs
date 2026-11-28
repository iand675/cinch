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

/// Summary of multi-version transformations applied to one `Program`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MultiversionReport {
    pub specialized_prims: usize,
    pub cloned_functions: usize,
    pub explicit_roots: usize,
    pub auto_hoisted: usize,
}

/// Apply Core-level Clone-Then-Inline multi-versioning to `program` when
/// `profile.runtime_dispatch` is active on a native target.
pub fn apply(program: &mut Program, profile: &TargetProfile) -> MultiversionReport {
    let mut report = MultiversionReport::default();
    if !profile.runtime_dispatch || profile.artifact != ArtifactProfile::Native {
        return report;
    }

    // 1. Collect all `prim` units with at least one runtime-detectable variant.
    //    Map: prim unit name -> (top_variant_mask, top_variant_body_idx, llvm_features)
    let mut prim_masks: BTreeMap<String, (u64, usize, String)> = BTreeMap::new();
    for p in &program.prims {
        if let Some(top) = p.runtime_variants.first() {
            prim_masks.insert(
                p.unit.clone(),
                (top.required_isa, top.body_index, top.llvm_features.clone()),
            );
        }
    }
    if prim_masks.is_empty() {
        return report;
    }

    // 2. Build direct call graph and bottom-up `isa_deps(fn) -> u64`.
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
            self_recursive.insert(f.id.0.clone());
        }
        fn_nodes.insert(f.id.0.clone(), count_nodes(&f.body));
        direct_calls.insert(f.id.0.clone(), refs);
    }

    let mut isa_deps: HashMap<String, u64> = HashMap::new();
    for (unit, (mask, _, _)) in &prim_masks {
        isa_deps.insert(unit.clone(), *mask);
    }
    // Fixed-point propagation up the call graph.
    loop {
        let mut changed = false;
        for (caller, callees) in &direct_calls {
            let mut m = isa_deps.get(caller).copied().unwrap_or(0);
            for callee in callees {
                if let Some(&cm) = isa_deps.get(callee) {
                    m |= cm;
                }
            }
            if m != 0 && isa_deps.get(caller).copied().unwrap_or(0) != m {
                isa_deps.insert(caller.clone(), m);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // 3. Determine which regular functions to multi-version:
    //    - Explicit `#[multiversion]` roots with `isa_deps != 0` and `arity >= 1`.
    //    - Auto-hoisted callers: any function with `isa_deps != 0`, `arity >= 1`,
    //      not `main`, that directly calls an ISA prim or ISA-dependent callee and
    //      is either loop-bearing (`self_recursive` or `#tail`) or within
    //      `AUTO_MV_NODE_BUDGET`.
    //    - Closure closure: for every selected function, also clone its transitive
    //      non-prim callees that have `isa_deps != 0` so inner calls bypass dispatchers!
    let mut to_clone: BTreeMap<String, u64> = BTreeMap::new();
    let fn_index: HashMap<String, usize> = program
        .fns
        .iter()
        .enumerate()
        .map(|(i, f)| (f.id.0.clone(), i))
        .collect();

    // First pass: explicit `#[multiversion]` roots.
    for f in &program.fns {
        if !is_cloneable_fn(f) {
            continue;
        }
        let mask = isa_deps.get(&f.id.0).copied().unwrap_or(0);
        if mask != 0 && f.hints.multiversion {
            to_clone.insert(f.id.0.clone(), mask);
            report.explicit_roots += 1;
        }
    }

    // Second pass: automatic hoisting of hot/loop callers up to budget.
    let mut auto_candidates: Vec<(String, u64)> = Vec::new();
    for f in &program.fns {
        if !is_cloneable_fn(f) || to_clone.contains_key(&f.id.0) {
            continue;
        }
        if is_entry_or_test_driver(&f.id.0) {
            continue;
        }
        let mask = isa_deps.get(&f.id.0).copied().unwrap_or(0);
        if mask == 0 {
            continue;
        }
        let is_loop = self_recursive.contains(&f.id.0) || f.id.0.contains("#tail");
        let size = fn_nodes.get(&f.id.0).copied().unwrap_or(usize::MAX);
        // Directly uses a runtime-dispatched prim, OR is a loop/small helper wrapping one.
        let calls_prim_or_loop = direct_calls
            .get(&f.id.0)
            .map(|cs| cs.iter().any(|c| prim_masks.contains_key(c)))
            .unwrap_or(false)
            || is_loop
            || size <= AUTO_MV_NODE_BUDGET;
        if calls_prim_or_loop && (is_loop || size <= AUTO_MV_NODE_BUDGET) {
            auto_candidates.push((f.id.0.clone(), mask));
        }
    }
    // Deterministic ordering by name so Stage 2/3 output is stable.
    auto_candidates.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, mask) in auto_candidates.into_iter().take(AUTO_MV_MAX_UNITS) {
        if to_clone.insert(name, mask).is_none() {
            report.auto_hoisted += 1;
        }
    }

    // Third pass: transitive closure downward into any ISA-dependent callee so
    // cloned `$mv_hw` bodies NEVER hit an inner runtime dispatcher.
    let mut worklist: Vec<String> = to_clone.keys().cloned().collect();
    while let Some(name) = worklist.pop() {
        if let Some(callees) = direct_calls.get(&name) {
            for callee in callees {
                if to_clone.contains_key(callee) || prim_masks.contains_key(callee) {
                    continue;
                }
                if let Some(&idx) = fn_index.get(callee) {
                    let cf = &program.fns[idx];
                    if is_cloneable_fn(cf) {
                        let cmask = isa_deps.get(callee).copied().unwrap_or(0);
                        if cmask != 0 {
                            to_clone.insert(callee.clone(), cmask);
                            worklist.push(callee.clone());
                        }
                    }
                }
            }
        }
    }

    // 4. Synthesize specialized leaf prim pairs (`<prim>$isa_<hex>` and `<prim>$base`)
    //    for every runtime-dispatched `prim` referenced by a cloned function (or at all).
    let mut hw_prim_name: HashMap<String, (String, u64)> = HashMap::new();
    let mut base_prim_name: HashMap<String, String> = HashMap::new();
    let mut new_prims: Vec<PrimPlan> = Vec::new();
    let mut new_fns: Vec<FnDef> = Vec::new();

    for p in &program.prims {
        let Some((mask, hw_idx, _feats)) = prim_masks.get(&p.unit) else {
            continue;
        };
        let suffix = crate::isa::mask_suffix(*mask);
        let hw_unit = format!("{}${suffix}", p.unit);
        let base_unit = format!("{}$base", p.unit);

        let mut hw_plan = p.clone();
        hw_plan.unit = hw_unit.clone();
        hw_plan.name = format!("{}${suffix}", p.name);
        hw_plan.selected = *hw_idx;
        hw_plan.selected_why = format!("runtime-specialized ISA variant (mask 0x{mask:x})");
        hw_plan.family_units = vec![(p.bodies[*hw_idx].family.clone(), *hw_idx)];
        hw_plan.runtime_variants.clear();
        hw_plan.required_isa = *mask;

        let mut base_plan = p.clone();
        base_plan.unit = base_unit.clone();
        base_plan.name = format!("{}$base", p.name);
        base_plan.family_units = vec![(p.bodies[p.selected].family.clone(), p.selected)];
        base_plan.runtime_variants.clear();
        base_plan.required_isa = 0;

        new_prims.push(hw_plan);
        new_prims.push(base_plan);

        // Clone the corresponding leaf `FnDef`s for both specialized prims.
        if let Some(&orig_idx) = fn_index.get(&p.unit) {
            let orig_fn = &program.fns[orig_idx];

            let mut hw_fn = orig_fn.clone();
            hw_fn.id = GlobalId(hw_unit.clone());
            // Use `InlineHint::Inline` (NOT `Always`) so LLVM inlines freely into
            // matching `target-features` callers (`$mv_hw`) while never forcing
            // cross-feature inlining into baseline dispatchers.
            hw_fn.hints.inline = Some(InlineHint::Inline);
            hw_fn.hints.required_isa = *mask;

            let mut base_fn = orig_fn.clone();
            base_fn.id = GlobalId(base_unit.clone());
            base_fn.hints.inline = Some(InlineHint::Inline);
            base_fn.hints.required_isa = 0;

            new_fns.push(hw_fn);
            new_fns.push(base_fn);
        }

        hw_prim_name.insert(p.unit.clone(), (hw_unit, *mask));
        base_prim_name.insert(p.unit.clone(), base_unit);
        report.specialized_prims += 1;
    }

    // 5. Synthesize one pure `PrimPlan` feature-check helper per distinct ISA mask
    //    needed by cloned dispatchers (`__cinch.cpu_has_isa_<hex>`).
    let needed_masks: BTreeSet<u64> = to_clone.values().copied().collect();
    let mut check_unit_for_mask: HashMap<u64, String> = HashMap::new();
    for mask in needed_masks {
        let check_unit = format!("__cinch.cpu_has_isa_{mask:x}");
        if !program.prims.iter().any(|p| p.unit == check_unit) {
            let (check_plan, check_fn) = build_cpu_check_prim(&check_unit, mask);
            new_prims.push(check_plan);
            new_fns.push(check_fn);
        }
        check_unit_for_mask.insert(mask, check_unit);
    }

    // 6. Clone every selected function into `<fn>$mv_hw_<hex>` and `<fn>$mv_base`,
    //    rewrite calls inside both clones, and replace `<fn>` with a single tail dispatcher.
    let mut hw_fn_names: HashMap<String, (String, u64)> = HashMap::new();
    let mut base_fn_names: HashMap<String, String> = HashMap::new();
    for (orig, &mask) in &to_clone {
        hw_fn_names.insert(orig.clone(), (format!("{orig}$mv_hw_{mask:x}"), mask));
        base_fn_names.insert(orig.clone(), format!("{orig}$mv_base"));
    }

    for (orig, &mask) in &to_clone {
        let Some(&idx) = fn_index.get(orig) else {
            continue;
        };
        let orig_fn = program.fns[idx].clone();
        let (hw_name, _) = &hw_fn_names[orig];
        let base_name = &base_fn_names[orig];

        // Build HW clone: rewrite calls to HW prims and HW callees (where mask covers callee mask).
        let mut hw_fn = orig_fn.clone();
        hw_fn.id = GlobalId(hw_name.clone());
        hw_fn.hints.multiversion = false;
        hw_fn.hints.required_isa |= mask;
        rewrite_globals(&mut hw_fn.body, &|g| {
            if let Some((target, pmask)) = hw_prim_name.get(g) {
                if (mask & *pmask) == *pmask {
                    return Some(target.clone());
                }
            }
            if let Some((target, cmask)) = hw_fn_names.get(g) {
                if (mask & *cmask) == *cmask {
                    return Some(target.clone());
                }
            }
            None
        });

        // Build baseline clone: rewrite calls to baseline prims and baseline callees.
        let mut base_fn = orig_fn.clone();
        base_fn.id = GlobalId(base_name.clone());
        base_fn.hints.multiversion = false;
        base_fn.hints.required_isa = 0;
        rewrite_globals(&mut base_fn.body, &|g| {
            if let Some(target) = base_prim_name.get(g) {
                return Some(target.clone());
            }
            if let Some(target) = base_fn_names.get(g) {
                return Some(target.clone());
            }
            None
        });

        // Replace original function body with single runtime check + tail dispatch.
        let check_unit = check_unit_for_mask[&mask].clone();
        let param_vars: Vec<Core> = (0..orig_fn.params.len())
            .map(|i| Core::Var(LocalId(i)))
            .collect();
        let dispatch_body = Core::If(
            Box::new(Core::App(
                Box::new(Core::Global(GlobalId(check_unit), Vec::new())),
                vec![Core::Unit],
            )),
            CBranch::new(Core::App(
                Box::new(Core::Global(GlobalId(hw_name.clone()), Vec::new())),
                param_vars.clone(),
            )),
            CBranch::new(Core::App(
                Box::new(Core::Global(GlobalId(base_name.clone()), Vec::new())),
                param_vars,
            )),
        );

        let orig_mut = &mut program.fns[idx];
        orig_mut.body = dispatch_body;
        // Keep the entry dispatcher out of line if un-versioned callers invoke it
        // (multi-versioned callers already bypass it directly to `$mv_hw`/`$mv_base`).
        orig_mut.hints.multiversion = false;
        orig_mut.hints.required_isa = 0;

        new_fns.push(hw_fn);
        new_fns.push(base_fn);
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
        id: GlobalId(unit.to_string()),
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

fn collect_global_refs(e: &Core, out: &mut Vec<String>) {
    match e {
        Core::Global(g, _) => out.push(g.0.clone()),
        Core::App(f, args) => {
            collect_global_refs(f, out);
            for a in args {
                collect_global_refs(a, out);
            }
        }
        Core::Lam { fn_id, env, .. } => {
            out.push(fn_id.0.clone());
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
        | Core::Demand(x, _)
        | Core::BoxInit(_, x, _)
        | Core::BoxGet(x, _)
        | Core::BoxClear(x, _)
        | Core::RefSet(_, x, _)
        | Core::LazyInit(_, x)
        | Core::Dup(_, _, x)
        | Core::Drop(_, _, x)
        | Core::Release { body: x, .. } => collect_global_refs(x, out),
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
        Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
            for h in holes {
                collect_global_refs(h, out);
            }
        }
        _ => {}
    }
}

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
        | Core::Demand(x, _)
        | Core::BoxInit(_, x, _)
        | Core::BoxGet(x, _)
        | Core::BoxClear(x, _)
        | Core::RefSet(_, x, _)
        | Core::LazyInit(_, x)
        | Core::Dup(_, _, x)
        | Core::Drop(_, _, x)
        | Core::Release { body: x, .. } => count_nodes(x),
        Core::Reuse { args, .. } => args.iter().map(count_nodes).sum(),
        Core::InstDict(_, args, _) => args.iter().map(count_nodes).sum(),
        Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
            holes.iter().map(count_nodes).sum()
        }
        _ => 0,
    }
}

fn rewrite_globals<F: Fn(&str) -> Option<String>>(e: &mut Core, f: &F) {
    match e {
        Core::Global(g, _) => {
            if let Some(next) = f(&g.0) {
                g.0 = next;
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
                fn_id.0 = next;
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
        | Core::Demand(x, _)
        | Core::BoxInit(_, x, _)
        | Core::BoxGet(x, _)
        | Core::BoxClear(x, _)
        | Core::RefSet(_, x, _)
        | Core::LazyInit(_, x)
        | Core::Dup(_, _, x)
        | Core::Drop(_, _, x)
        | Core::Release { body: x, .. } => rewrite_globals(x, f),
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
        Core::Quote { holes, .. } | Core::DeclsQuote { holes, .. } => {
            for h in holes {
                rewrite_globals(h, f);
            }
        }
        _ => {}
    }
}
