//! End-to-end integration tests for Cinch forward-mode (JVP) and reverse-mode
//! (VJP) automatic differentiation (`Data.AD`), covering scalars, transcendentals,
//! multi-variable tuples & records, control flow & loops, higher-order AD
//! (second derivatives and forward-over-reverse Hessian-vector products),
//! parallel array AD (including gather/scatter-add and 2D stencil adjoints),
//! and rank-polymorphic N-dimensional array AD (`Data.Array.ND`).

mod common;

use std::process::Command;

const SOURCES: &[(&str, &str)] = &[
    ("data/array.cinch", include_str!("../prelude/data/array.cinch")),
    ("data/array/packed.cinch", include_str!("../prelude/data/array/packed.cinch")),
    ("data/tensor.cinch", include_str!("../prelude/data/tensor.cinch")),
    ("data/columnar.cinch", include_str!("../prelude/data/columnar.cinch")),
    ("data/array/compute.cinch", include_str!("../prelude/data/array/compute.cinch")),
    ("data/array/nd.cinch", include_str!("../prelude/data/array/nd.cinch")),
    ("data/ad.cinch", include_str!("../prelude/data/ad.cinch")),
];

fn run_cinch(tag: &str, main_src: &str) {
    let mut sources = SOURCES.to_vec();
    sources.push(("Main.cinch", main_src));
    let dir = common::project(tag, &sources);
    let exe = common::build(&dir, "Main.cinch", "program").expect("build program");
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "tag={tag}\nstdout:\n{stdout}\nstderr:\n{stderr}\ndir: {}",
        dir.display()
    );
    common::cleanup(&dir);
}

#[test]
fn scalar_jvp_and_vjp_arithmetic_and_transcendentals() {
    run_cinch(
        "ad_scalar_transcendentals",
        common::cinch_corpus::source("auto_diff", "scalar_jvp_and_vjp_arithmetic_and_transcendentals"),
    );
}

#[test]
fn multivar_tuples_rosenbrock_records_and_adjoint_identity() {
    run_cinch(
        "ad_multivar_rosenbrock",
        common::cinch_corpus::source("auto_diff", "multivar_tuples_rosenbrock_records_and_adjoint_identity"),
    );
}

#[test]
fn control_flow_and_recursive_loops() {
    run_cinch(
        "ad_control_flow_and_loops",
        common::cinch_corpus::source("auto_diff", "control_flow_and_recursive_loops"),
    );
}

#[test]
fn higher_order_second_derivative_and_forward_over_reverse_hvp() {
    run_cinch(
        "ad_higher_order_hvp",
        common::cinch_corpus::source("auto_diff", "higher_order_second_derivative_and_forward_over_reverse_hvp"),
    );
}

#[test]
fn parallel_array_jvp_and_vjp() {
    run_cinch(
        "ad_parallel_arrays",
        common::cinch_corpus::source("auto_diff", "parallel_array_jvp_and_vjp"),
    );
}

#[test]
fn parallel_array_row_reduce_gather_and_stencil2d_adjoint() {
    run_cinch(
        "ad_row_gather_stencil",
        common::cinch_corpus::source("auto_diff", "parallel_array_row_reduce_gather_and_stencil2d_adjoint"),
    );
}

#[test]
fn rank_polymorphic_nd_array_ad() {
    run_cinch(
        "ad_nd_arrays",
        common::cinch_corpus::source("auto_diff", "rank_polymorphic_nd_array_ad"),
    );
}
