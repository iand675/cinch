//! End-to-end integration & Stage 3 LLVM IR verification for:
//! - #368: Specializing constrained functions carrying erased `KRegion` type arguments
//! - #384: Inline `data/mutable.run-mut` lowering & local `Var r a` stack scalarization
//! - #385: Unboxing single-constructor single-field ADTs wrapping Rank-N (`UForall`) fields
//! - #386: Folding/specializing `CPolyElim` projections through known `CPolyIntro` bundles
//!
//! All Cinch programs live in `seed/tests/cinch/region_rank2_spec/*.cinch` and execute
//! through `common::source_frontend` on both the Rust seed and Stage 3 compiler.

mod common;

use common::external_frontend;
use common::source_frontend;

fn collect_ir_fns(ir: &str, needle: &str) -> String {
    let matched: Vec<&str> = ir
        .split("\ndefine ")
        .filter(|d| {
            d.lines()
                .next()
                .is_some_and(|hdr| hdr.contains(needle) && hdr.contains('{'))
        })
        .collect();
    assert!(
        !matched.is_empty(),
        "expected IR function matching {needle:?} in:\n{}",
        ir.lines()
            .filter(|l| l.starts_with("define "))
            .collect::<Vec<_>>()
            .join("\n")
    );
    matched.join("\ndefine ")
}

#[test]
fn issue_368_kregion_constrained_functions_specialize_without_indirect_apply() {
    let src = common::cinch_corpus::source("region_rank2_spec", "kregion_constrained_specialize");
    let (code, _, ir) =
        source_frontend::run_project_with_ir(src).expect("build and run kregion_constrained_specialize");
    assert_eq!(code, 42);

    if external_frontend::configured().expect("frontend").is_some() {
        let run_fn = collect_ir_fns(&ir, "run$2dkregion$2dspec");
        assert!(
            !run_fn.contains("@__apply"),
            "#368: expected zero indirect @__apply dictionary calls in run-kregion-spec:\n{run_fn}"
        );
        assert!(
            !run_fn.contains("@cinch_run_mut"),
            "#384: expected zero @cinch_run_mut calls in run-kregion-spec:\n{run_fn}"
        );
        if ir.contains("accum$2dsteps$dict") {
            let worker_fn = collect_ir_fns(&ir, "accum$2dsteps$dict");
            assert!(
                !worker_fn.contains("@__apply"),
                "#368: expected zero indirect @__apply dictionary calls in specialized accum-steps$dict worker:\n{worker_fn}"
            );
        }
    }
}

#[test]
fn issue_384_run_mut_lowers_inline_and_scalarizes_nonescaping_var_cells() {
    let src = common::cinch_corpus::source("region_rank2_spec", "run_mut_inline_and_var_scalarize");
    let (code, _, ir) =
        source_frontend::run_project_with_ir(src).expect("build and run run_mut_inline_and_var_scalarize");
    assert_eq!(code, 42);

    if external_frontend::configured().expect("frontend").is_some() {
        assert!(
            !ir.contains("@cinch_run_mut"),
            "#384: expected zero @cinch_run_mut declarations or calls anywhere in Stage 3 IR"
        );
        let scalar_fn = collect_ir_fns(&ir, "scalar$2dvar$2dbranch");
        assert!(
            !scalar_fn.contains("slots")
                && !scalar_fn.contains("data$2fmutable$2fvar")
                && !scalar_fn.contains("6D\\75\\74\\61\\62\\6C\\65")
                && !scalar_fn.contains("@cinch.typed.alloc"),
            "#384: expected local non-escaping Var cells in scalar-var-branch to scalarize with zero heap/slots calls:\n{scalar_fn}"
        );
        let list_fn = collect_ir_fns(&ir, "counted$2dlist$2dvar");
        assert!(
            !list_fn.contains("data$2fmutable$2fvar$2enew")
                && !list_fn.contains("76\\61\\72\\2E\\6E\\65\\77")
                && !list_fn.contains("@cinch_slots_new"),
            "#384: expected counted Var r (List Int) cell itself to stack-allocate without @cinch_slots_new:\n{list_fn}"
        );
    }
}

#[test]
fn issues_385_and_386_rank2_single_field_unbox_and_poly_projection_specialization() {
    let src = common::cinch_corpus::source("region_rank2_spec", "rank2_bulk_unbox_and_proj");
    let (code, _, ir) =
        source_frontend::run_project_with_ir(src).expect("build and run rank2_bulk_unbox_and_proj");
    assert_eq!(code, 42);

    if external_frontend::configured().expect("frontend").is_some() {
        // #385: `passthrough-bulk (MkBulk run) = MkBulk run` must be an unboxed identity with zero allocations.
        let pass_fn = collect_ir_fns(&ir, "passthrough$2dbulk");
        assert!(
            !pass_fn.contains("@cinch.typed.alloc"),
            "#385: expected zero outer wrapper heap allocation in passthrough-bulk:\n{pass_fn}"
        );

        // #386: Composed `PullStream` and `Bulk` pipelines eliminate the 3-slot {O, R, T} poly-bundle
        // and indirect @__apply calls when CPolyIntro meets CPolyElim through unboxed single-field wrappers.
        let pull_fn = collect_ir_fns(&ir, "composed$2dpull$2dpipeline");
        assert!(
            !pull_fn.contains("@cinch.typed.alloc") && !pull_fn.contains("@__apply"),
            "#385+#386: expected zero poly-bundle/closure allocations and zero @__apply in composed-pull-pipeline:\n{pull_fn}"
        );

        let bulk_fn = collect_ir_fns(&ir, "composed$2dbulk$2dpipeline");
        assert!(
            !bulk_fn.contains("alloc.ctor(i64 32") && !bulk_fn.contains("@__apply"),
            "#385+#386: expected zero 3-slot poly-bundle allocation and zero @__apply in composed-bulk-pipeline:\n{bulk_fn}"
        );
    }
}

#[test]
fn cross_module_cpk_rank2_bulk_and_kregion_specialization_parity() {
    let lib = common::cinch_corpus::source("region_rank2_spec", "bulk_lib");
    let main = common::cinch_corpus::source("region_rank2_spec", "cross_module_bulk_main");
    let files = [("bulk_lib.cinch", lib), ("Main.cinch", main)];

    // Modular scope (.cpk interface ABI check + run)
    let (mod_code, _, _) =
        source_frontend::run_project_ir_at_scope(&files, false).expect("modular build & run");
    assert_eq!(mod_code, 42);

    // Whole-program scope (cross-module specialization + run)
    let (whole_code, _, whole_ir) =
        source_frontend::run_project_ir_at_scope(&files, true).expect("whole-program build & run");
    assert_eq!(whole_code, 42);

    if external_frontend::configured().expect("frontend").is_some() {
        assert!(
            !whole_ir.contains("@cinch_run_mut"),
            "#384: expected zero @cinch_run_mut in cross-module Main IR"
        );
    }
}

#[test]
fn combined_region_rank2_pipeline_benchmark_executes_without_indirect_calls() {
    let src = common::cinch_corpus::source("region_rank2_spec", "combined_region_rank2_bench");
    let (code, _, ir) =
        source_frontend::run_project_with_ir(src).expect("build and run combined_region_rank2_bench");
    assert_eq!(code, 42);

    if external_frontend::configured().expect("frontend").is_some() {
        let iter_fn = collect_ir_fns(&ir, "iter$2dstep");
        assert!(
            !iter_fn.contains("@__apply")
                && !iter_fn.contains("@cinch_run_mut")
                && !iter_fn.contains("@cinch.typed.alloc")
                && !iter_fn.contains("@cinch_slots_new"),
            "#368+#384+#385+#386: expected iter-step to lower to pure register arithmetic with zero heap allocs, zero @__apply, zero @cinch_run_mut, and zero @cinch_slots_new:\n{iter_fn}"
        );
    }
}
