//! Regression tests for multi-check niche `case` lowering combined with
//! `simplify::specialise_arguments` (unique-binder invariant).
//!
//! Routes through `common::build` / `common::source_frontend` so the exact same
//! tests verify both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use std::process::Command;

fn run_leak_free(tag: &str, source: &str, expected_exit: i32) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = common::build(&dir, "Main.cinch", "prog")
        .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));
    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .output()
        .expect("run built binary");
    let stderr = String::from_utf8_lossy(&out.stderr);
    common::cleanup(&dir);
    assert_eq!(
        out.status.code(),
        Some(expected_exit),
        "{tag}: unexpected exit status; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("leaked=0"),
        "{tag}: memory leak detected; stderr:\n{stderr}"
    );
}

#[test]
fn niche_multi_check_ptr_specialize_no_dup_binders() {
    // Regression test for multi-check niche `case` lowering (`NicheCtorPlan::Ptr`
    // with `check_nonnull = true`, as in `Text.Http.MuxSegment` / `compare-paths-acc`).
    // Previously folding multiple checks with `mk_if(cond, then_e, acc.clone())`
    // duplicated every `let` and pattern binder inside the fallback arm `acc`,
    // violating Core's unique-binder invariant and panicking in `simplify::fresh_binder`
    // when `specialise_arguments` cloned the recursive function on a static `Rel` argument.
    let source = common::cinch_corpus::source("niche_multi_check_specialize", "niche_multi_check_ptr_specialize_no_dup_binders");
    run_leak_free("niche_multi_check_ptr_spec", source, 42);
}

#[test]
fn poly_niche_multi_check_ptr_specialize_no_dup_binders() {
    // Polymorphic pointer-tagged niche sum (`PolyNicheCtor::Ptr` with `check_nonnull = true`)
    // exercising `specialize::rewrite_poly_niche` + `simplify::specialise_arguments`.
    let source = common::cinch_corpus::source("niche_multi_check_specialize", "poly_niche_multi_check_ptr_specialize_no_dup_binders");
    run_leak_free("poly_niche_multi_check_ptr_spec", source, 42);
}
