//! End-to-end tests for boxing/RC/allocation elision optimizations and
//! user-defined refinement-driven niche fusion (`#[repr(niche)]`).
//!
//! Every test routes through `common::source_frontend` / `common::build` so the
//! exact same suite verifies both the Rust seed and the Stage 3 self-hosted
//! compiler.

mod common;

use common::source_frontend;
use std::process::Command;

fn run_checked_with_stats(tag: &str, source: &str, expected_exit: i32) -> (u64, u64) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = common::build(&dir, "Main.cinch", "prog")
        .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));
    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_ALLOC_STATS", "1")
        .output()
        .expect("run built binary");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(expected_exit),
        "{tag}: unexpected exit status; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("leaked=0"),
        "{tag}: memory leak detected; stderr:\n{stderr}"
    );
    let blocks = stderr
        .lines()
        .find(|l| l.starts_with("cinch-alloc:"))
        .and_then(|l| {
            l.split_whitespace()
                .find_map(|w| w.strip_prefix("header-blocks="))
                .and_then(|v| v.parse::<u64>().ok())
        })
        .unwrap_or_else(|| panic!("{tag}: missing header-blocks count in {stderr}"));
    let freed = stderr
        .lines()
        .find(|l| l.starts_with("cinch-alloc:"))
        .and_then(|l| {
            l.split_whitespace()
                .find_map(|w| w.strip_prefix("freed="))
                .and_then(|v| v.parse::<u64>().ok())
        })
        .unwrap_or_else(|| panic!("{tag}: missing freed count in {stderr}"));
    common::cleanup(&dir);
    (blocks, freed)
}

#[test]
fn niche_refinement_i64_with_multiple_nullaries() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "niche_refinement_i64_with_multiple_nullaries");
    let (blocks, _) = run_checked_with_stats("niche_i64_nullaries", source, 42);
    assert!(blocks < 64, "niche-fused Lookup loop should allocate zero cells, got {blocks}");
    let ir = source_frontend::emit_project_source_ir_profile(source, &cinch::core::TargetProfile::native())
        .expect("emit Main.cinch IR");
    let score_fn = ir
        .split("\ndefine ")
        .find(|d| {
            d.lines()
                .next()
                .is_some_and(|hdr| hdr.contains("Main.score") && hdr.contains('{'))
        })
        .expect("Main.score in IR");
    assert!(
        !score_fn.contains("cinch_alloc") && !score_fn.contains("cinch.typed.alloc."),
        "niche-fused score must not allocate:\n{score_fn}"
    );
}

#[test]
fn niche_nonzero_i64_uses_zero_sentinel() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "niche_nonzero_i64_uses_zero_sentinel");
    let (blocks, _) = run_checked_with_stats("niche_nonzero", source, 42);
    assert!(blocks < 64, "NonZero niche should allocate nothing, got {blocks}");
}

#[test]
fn niche_obj_single_and_multi_nullary_leak_free() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "niche_obj_single_and_multi_nullary_leak_free");
    run_checked_with_stats("niche_obj_multi", source, 42);
}

#[test]
fn niche_nested_obj_avoids_sentinel_collision() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "niche_nested_obj_avoids_sentinel_collision");
    run_checked_with_stats("niche_nested_obj", source, 42);
}

#[test]
fn niche_disjoint_multi_payload_and_gap_nullary() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "niche_disjoint_multi_payload_and_gap_nullary");
    let (blocks, _) = run_checked_with_stats("niche_multi_payload", source, 42);
    assert!(blocks < 64, "multi-payload niche should allocate nothing, got {blocks}");
}

#[test]
fn niche_pure_nullary_enum_and_nested_wrapper() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "niche_pure_nullary_enum_and_nested_wrapper");
    let (blocks, _) = run_checked_with_stats("niche_pure_enum", source, 42);
    assert!(blocks < 64, "pure enum niche should allocate nothing, got {blocks}");
}

#[test]
fn niche_refined_immediate_nat_uses_even_sentinels() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "niche_refined_immediate_nat_uses_even_sentinels");
    let (blocks, _) = run_checked_with_stats("niche_imm_nat", source, 42);
    assert!(blocks < 64, "immediate Nat niche should allocate nothing, got {blocks}");
}

#[test]
fn niche_rejects_invalid_definitions() {
    let overlapping = common::cinch_corpus::source("opt_elision_and_niche", "niche_rejects_invalid_definitions");
    let err = source_frontend::check_sources(overlapping, "bad_overlap.cinch")
        .expect_err("overlapping refined payload domains must be rejected");
    assert!(
        err.contains("disjoint"),
        "expected disjoint domain diagnostic, got: {err}"
    );

    let unconstrained = common::cinch_corpus::source("opt_elision_and_niche", "niche_rejects_invalid_definitions_2");
    let err = source_frontend::check_sources(unconstrained, "bad_full.cinch")
        .expect_err("unconstrained I64 + nullary must be rejected");
    assert!(
        err.contains("niche"),
        "expected niche diagnostic, got: {err}"
    );

    let on_record = common::cinch_corpus::source("opt_elision_and_niche", "niche_rejects_invalid_definitions_3");
    assert!(
        source_frontend::check_sources(on_record, "bad_rec.cinch").is_err(),
        "repr(niche) on record must be rejected"
    );

    let two_fields = common::cinch_corpus::source("opt_elision_and_niche", "niche_rejects_invalid_definitions_4");
    assert!(
        source_frontend::check_sources(two_fields, "bad_two.cinch").is_err(),
        "repr(niche) constructor with two fields must be rejected"
    );

    let combined = common::cinch_corpus::source("opt_elision_and_niche", "niche_rejects_invalid_definitions_5");
    assert!(
        source_frontend::check_sources(combined, "bad_combo.cinch").is_err(),
        "repr(niche, C) must be rejected"
    );
}

#[test]
fn refinement_proved_tobj_to_raw_elides_rc() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "refinement_proved_tobj_to_raw_elides_rc");
    run_checked_with_stats("refinement_tobj_raw", source, 42);
    let ir = source_frontend::emit_project_source_ir_profile(source, &cinch::core::TargetProfile::native())
        .expect("emit Main.cinch IR");
    let fn_ir = ir
        .split("\ndefine ")
        .find(|d| {
            d.lines().next().is_some_and(|hdr| {
                (hdr.contains("Main.pick-first") || hdr.contains("Main.pick$2dfirst"))
                    && hdr.contains('{')
            })
        })
        .expect("Main.pick-first in IR");
    assert!(
        !fn_ir.contains("cinch.rc.dup.tobj")
            && !fn_ir.contains("cinch.rc.drop.tobj")
            && !fn_ir.contains("cinch.typed.rc.dup")
            && !fn_ir.contains("cinch.typed.rc.drop"),
        "bounded refined Nat parameters must be Raw with zero TObj RC ops:\n{fn_ir}"
    );
}

#[test]
fn static_uniqueness_reuse_and_shared_safety() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "static_uniqueness_reuse_and_shared_safety");
    run_checked_with_stats("static_uniqueness_reuse", source, 42);
}

#[test]
fn small_sum_csr_and_partial_escape_split() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "small_sum_csr_and_partial_escape_split");
    let (blocks, _) = run_checked_with_stats("small_sum_csr", source, 42);
    assert!(
        blocks < 100,
        "2000-iteration Option loop with CSR should allocate zero Option blocks, got {blocks}"
    );
}

#[test]
fn product_accumulator_loop_unboxing() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "product_accumulator_loop_unboxing");
    let (blocks, _) = run_checked_with_stats("product_acc_unbox", source, 42);
    assert!(
        blocks < 100,
        "2000-iteration product accumulator loop should unbox Acc, got {blocks} blocks"
    );
}

#[test]
fn auto_niche_default_without_attribute() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "auto_niche_default_without_attribute");
    let (blocks, _) = run_checked_with_stats("auto_niche_default", source, 42);
    assert!(
        blocks < 100,
        "2000-iteration loop over unannotated auto-niched sums should not allocate per iteration, got {blocks} blocks"
    );
}

#[test]
fn tier1_pointer_tagged_multi_ptr_and_mixed_json_sums() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "tier1_pointer_tagged_multi_ptr_and_mixed_json_sums");
    let (blocks, _) = run_checked_with_stats("tier1_pointer_tagged_json", source, 42);
    assert!(
        blocks < 100,
        "2000-iteration loop over 1-word pointer-tagged StrResult/MiniJson/SmallEither must not allocate wrappers, got {blocks} blocks"
    );

    // Regression test: freshly allocated mortal `rc == 1` payloads transferred through
    // tag-2 and tag-4 pointer-tagged arms into consuming functions must neither UAF nor leak.
    let mortal_source = common::cinch_corpus::source("opt_elision_and_niche", "tier1_pointer_tagged_multi_ptr_and_mixed_json_sums_2");
    let (_, _) = run_checked_with_stats("tier1_pointer_tagged_mortal_transfer", mortal_source, 42);
}

#[test]
fn tier3_nan_sentinel_f64_and_f32_sums() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "tier3_nan_sentinel_f64_and_f32_sums");
    let (blocks, _) = run_checked_with_stats("tier3_nan_f64", source, 42);
    assert!(
        blocks < 100,
        "2000-iteration loop over NaN-boxed F64/F32 sums must not allocate, got {blocks} blocks"
    );
}

#[test]
fn tier1_polymorphic_outcome_and_maybe_sums() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "tier1_polymorphic_outcome_and_maybe_sums");
    let (blocks, _) = run_checked_with_stats("tier1_poly_sums", source, 42);
    assert!(
        blocks < 100,
        "2000-iteration loop over polymorphic Outcome/Maybe/Lookup @Obj must not allocate wrappers, got {blocks} blocks"
    );
}

#[test]
fn tier2_bit_packed_products_and_multi_field_sums() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "tier2_bit_packed_products_and_multi_field_sums");
    let (blocks, _) = run_checked_with_stats("tier2_bit_packed", source, 42);
    assert!(
        blocks < 100,
        "2000-iteration loop over bit-packed products, sums, and nested niche wrappers must not allocate, got {blocks} blocks"
    );
}

#[test]
fn packed_record_update_preserves_the_other_field() {
    for case in ["packed_record_update", "packed_field_optic"] {
        let source = common::cinch_corpus::source("opt_elision_and_niche", case);
        let (blocks, _) = run_checked_with_stats(case, source, 42);
        assert_eq!(blocks, 0, "{case} should stay in one word");
    }
}

#[test]
fn tier4_polymorphic_csr_unboxed_products_and_auto_unpack() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "tier4_polymorphic_csr_unboxed_products_and_auto_unpack");
    let (blocks, _) = run_checked_with_stats("tier4_csr_vec3", source, 42);
    assert!(
        blocks < 100,
        "2000-iteration loop over chained Result/Option CSR and unboxed Vec3 calls must not allocate, got {blocks} blocks"
    );

    let unpack_source = common::cinch_corpus::source("opt_elision_and_niche", "tier4_polymorphic_csr_unboxed_products_and_auto_unpack_2");
    // Without auto-unpacking, 1000 Rays allocate >= 3000 blocks (1 Ray + 2 Vec3 per iter).
    // With auto-unpacking, Ray flattens origin and dir inline -> ~1000 blocks (1 per iter).
    let (ray_blocks, _) = run_checked_with_stats("tier4_auto_unpack_ray", unpack_source, 42);
    assert!(
        ray_blocks < 1500,
        "1000 Rays with auto-unpacked Vec3 fields should allocate ~1000 blocks (not 3000+), got {ray_blocks} blocks"
    );
}

#[test]
fn recursive_reuse_preserves_immortal_tuples_and_constructors() {
    let source = common::cinch_corpus::source("opt_elision_and_niche", "immortal_reuse");
    let dir = common::project("immortal_reuse", &[("Main.cinch", source)]);
    let exe = dir.join("prog");
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    let code = common::drive_with_profile_opts(
        cinch::driver::Mode::Build, cinch::check::StageMode::Refresh, &dir,
        "Main.cinch", Some(exe.clone()), &profile,
        &cinch::driver::DriverOptions { opt_level: Some(2), ..Default::default() },
    ).unwrap();
    assert_eq!(code, 0);
    let out = Command::new(exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(42), "{stderr}");
    assert!(stderr.contains("leaked=0"), "{stderr}");
    common::cleanup(&dir);
}
