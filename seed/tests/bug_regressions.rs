//! Regression tests for forward-referenced dependent calls (Bug 2) and
//! U128-returning direct/partial-application intrinsics (Bug 3).
mod common;

use cinch::driver::Mode;

#[test]
fn bug2_forward_ref_and_prior_dependent_nonzero_nat() {
    let dir = common::project(
        "bug2_fwd_dep",
        &[(
            "Main.cinch",
            common::cinch_corpus::source("bug_regressions", "bug2_forward_ref_and_prior_dependent_nonzero_nat"),
        )],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 42);
    common::cleanup(&dir);
}

#[test]
fn bug3_bytes_load_u128_direct_and_partial_application() {
    let main_src = common::cinch_corpus::source("bug_regressions", "bug3_bytes_load_u128_direct_and_partial_application");
    let direct_src = common::cinch_corpus::source("bug_regressions", "bug3_bytes_load_u128_direct_and_partial_application_2");
    let dir = common::project(
        "bug3_u128_app",
        &[("Main.cinch", main_src), ("MainDirect.cinch", direct_src)],
    );
    let ir_path = dir.join("main_direct.ll");
    common::drive(Mode::EmitIr, &dir, "MainDirect.cinch", Some(ir_path.clone()))
        .expect("emit IR for MainDirect.cinch");
    let ir = std::fs::read_to_string(&ir_path).expect("read emitted IR");
    assert!(
        !ir.contains("bytesLoadU128.app"),
        "direct bytes-load-u128 call must not emit bytesLoadU128.app closure"
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 42);
    common::cleanup(&dir);
}
