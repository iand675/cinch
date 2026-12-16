//! Integration tests for ADT representational instances (`Represent t c`),
//! routed through `common::drive_with_profile` / `common::source_frontend` so
//! the exact same suite runs against both the Rust seed and the Stage 3
//! self-hosted compiler (`tooling/run_stage_targets.py --stage 3 represent`).

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use common::source_frontend::check_sources;
use std::path::PathBuf;
use std::process::Command;

/// Shared packed `BitList` (64 booleans per `U64` word = 8 booleans per byte)
/// with O(1) `empty`/`cons`/`uncons`/`length` and O(n/64) `index`, plus a
/// law signature supplying verified axioms for `justify`.
fn bitlist_defs_src() -> &'static str {
    common::cinch_corpus::source("represent", "bitlist_defs")
}

fn make_project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cinch-repr-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp project dir");
    for (fname, content) in files {
        std::fs::write(dir.join(fname), content).expect("write source file");
    }
    dir
}

fn build_and_run(name: &str, files: &[(&str, &str)], leak_check: bool) -> i32 {
    let dir = make_project(name, files);
    let exe = common::build_executable(&dir, "Main.cinch", "app")
        .unwrap_or_else(|e| panic!("{name}: build failed:\n{e}"));
    let mut cmd = Command::new(&exe);
    if leak_check {
        cmd.env("CINCH_RC_DEBUG", "1").env("CINCH_LEAK_CHECK", "1");
    }
    let out = cmd.output().unwrap_or_else(|e| panic!("{name}: run failed: {e}"));
    if leak_check {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("leaked=0") && !stderr.contains("ERROR"),
            "{name}: leak check reported issues:\n{stderr}"
        );
    }
    out.status.code().unwrap_or(-1)
}

fn expect_err(name: &str, src: &str, needle: &str) {
    match check_sources(src, name) {
        Ok(_) => panic!("{name}: expected error containing {needle:?}, but program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

#[test]
fn implicit_bitlist_tier1_tier2_and_specialize() {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("represent", "implicit_bitlist_tier1_tier2_and_specialize"), &[("BITLIST_DEFS", &(bitlist_defs_src()).to_string())]);

    let code = build_and_run("bitlist_tier1_tier2", &[("Main.cinch", &src)], true);
    assert_eq!(code, 205);
}

#[test]
fn manifest_records_declared_assumptions_and_specialize_sites() {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("represent", "manifest_records_declared_assumptions_and_specialize_sites"), &[("BITLIST_DEFS", &(bitlist_defs_src()).to_string())]);

    let dir = make_project("bitlist_manifest", &[("Main.cinch", &src)]);
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("check succeeded");
    let manifest = std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .expect("manifest exists");
    assert!(
        manifest.contains("Main.empty-uncons")
            && manifest.contains("Main.cons-uncons")
            && manifest.contains("Main.uncons-reconstruct")
            && manifest.contains("Main.length-hom"),
        "manifest must record cited Represent laws in assumptions.declared:\n{manifest}"
    );
    assert!(
        manifest.contains(common::cinch_corpus::source("represent", "manifest_records_declared_assumptions_and_specialize_sites_2")),
        "manifest must record fired Represent specialize sites:\n{manifest}"
    );
}

#[test]
fn tier3_opaque_rank2_lazy_one_step_view_proxy_and_unwrap() {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("represent", "tier3_opaque_rank2_lazy_one_step_view_proxy_and_unwrap"), &[("BITLIST_DEFS", &(bitlist_defs_src()).to_string())]);

    let code = build_and_run("tier3_lazy_proxy", &[("Main.cinch", &src)], true);
    assert_eq!(code, 233);
}

#[test]
fn named_via_and_with_repr_scoping() {
    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("represent", "named_via_and_with_repr_scoping"), &[("BITLIST_DEFS", &(bitlist_defs_src()).to_string())]);

    let code = build_and_run("named_via_with", &[("Main.cinch", &src)], true);
    assert_eq!(code, 3);
}

#[test]
fn non_recursive_raw_carrier_with_justify_refl() {
    let src = common::cinch_corpus::source("represent", "non_recursive_raw_carrier_with_justify_refl");

    let code = build_and_run("raw_carrier_boolpair", &[("Main.cinch", src)], true);
    // 13 + 10 + 3 = 26
    assert_eq!(code, 26);
}

#[test]
fn mandatory_justify_and_coherence_rejections() {
    // 1. Missing justify on constructor
    let missing_ctor_justify = common::cinch_corpus::fill(&common::cinch_corpus::source("represent", "mandatory_justify_and_coherence_rejections"), &[("BITLIST_DEFS", &(bitlist_defs_src()).to_string())]);
    expect_err("missing_ctor_justify.cinch", &missing_ctor_justify, "missing mandatory `justify Nil`");

    // 2. Missing justify on view
    let missing_view_justify = common::cinch_corpus::fill(&common::cinch_corpus::source("represent", "mandatory_justify_and_coherence_rejections_2"), &[("BITLIST_DEFS", &(bitlist_defs_src()).to_string())]);
    expect_err("missing_view_justify.cinch", &missing_view_justify, "missing mandatory `justify view`");

    // 3. Missing justify on specialize
    let missing_spec_justify = common::cinch_corpus::fill(&common::cinch_corpus::source("represent", "mandatory_justify_and_coherence_rejections_3"), &[("BITLIST_DEFS", &(bitlist_defs_src()).to_string())]);
    expect_err("missing_spec_justify.cinch", &missing_spec_justify, "requires a `justify` clause");

    // 4. Overlapping implicit Represent instances
    let overlapping = common::cinch_corpus::fill(&common::cinch_corpus::source("represent", "mandatory_justify_and_coherence_rejections_4"), &[("BITLIST_DEFS", &(bitlist_defs_src()).to_string())]);
    expect_err("overlapping_implicit.cinch", &overlapping, "overlapping implicit `Represent`");

    // 5. Representation mismatch between distinct named instances
    let mismatch = common::cinch_corpus::fill(&common::cinch_corpus::source("represent", "mandatory_justify_and_coherence_rejections_5"), &[("BITLIST_DEFS", &(bitlist_defs_src()).to_string())]);
    expect_err("repr_mismatch.cinch", &mismatch, "representation mismatch");
}

#[test]
fn cross_module_represent_implicit_and_named() {
    let bits_mod = common::cinch_corpus::fill(&common::cinch_corpus::source("represent", "cross_module_represent_implicit_and_named"), &[("BITLIST_DEFS", &(bitlist_defs_src()).to_string())]);
    let main_mod = common::cinch_corpus::source("represent", "cross_module_represent_implicit_and_named_2");
    let code = build_and_run(
        "cross_module_repr",
        &[("Bits.cinch", &bits_mod), ("Main.cinch", main_mod)],
        true,
    );
    assert_eq!(code, 117);
}

#[test]
fn ir_verifies_packed_lowering_and_lazy_proxy_gating() {
    let tier12_src = common::cinch_corpus::fill(&common::cinch_corpus::source("represent", "ir_verifies_packed_lowering_and_lazy_proxy_gating"), &[("BITLIST_DEFS", &(bitlist_defs_src()).to_string())]);
    let plain_ir = common::source_frontend::emit_ir(
        common::cinch_corpus::source("represent", "ir_verifies_packed_lowering_and_lazy_proxy_gating_3"),
    )
    .expect("emit_ir plain");
    assert!(
        !plain_ir.contains("cinch.view.force"),
        "programs without Represent must not emit @cinch.view.force"
    );

    let ir12 = common::source_frontend::emit_ir(&tier12_src).expect("emit_ir tier12");
    assert!(
        ir12.contains("bit-list-length")
            || ir12.contains("bit$2dlist$2dlength")
            || ir12.contains("Bits$ctor_Cons")
            || ir12.contains("Bits_repr_ctor_Cons"),
        "Tier-1/2 IR should lower List Bool through BitList builders/fast-paths"
    );
    let main_header = ir12
        .find("define i64 @\"Main.main\"")
        .or_else(|| ir12.find("define i64 @\"cinch.typed.m.Main.main\""))
        .or_else(|| ir12.find("define i64 @\"m.Main.main\""));
    if let Some(main_start) = main_header {
        let main_end = ir12[main_start..].find("\n}\n").map(|n| main_start + n).unwrap_or(ir12.len());
        let main_ir = &ir12[main_start..main_end];
        assert!(
            !main_ir.contains("Data.Core.Cons")
                && !main_ir.contains("Data$2eCore$2eCons")
                && !main_ir.contains("cinch.view.force"),
            "Tier-1/2 Main.main should allocate zero List.Cons nodes and never force a proxy:\n{main_ir}"
        );
    }

    let tier3_src = common::cinch_corpus::fill(&common::cinch_corpus::source("represent", "ir_verifies_packed_lowering_and_lazy_proxy_gating_2"), &[("BITLIST_DEFS", &(bitlist_defs_src()).to_string())]);
    let ir3 = common::source_frontend::emit_ir(&tier3_src).expect("emit_ir tier3");
    assert!(
        ir3.contains("cinch.view.force"),
        "Tier-3 Rank-2 boundary must emit @cinch.view.force for O(1) lazy 1-step view proxies"
    );
}

