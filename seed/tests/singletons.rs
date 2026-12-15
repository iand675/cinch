//! Integration tests for first-class promoted functions (native compile-time
//! evaluator) and zero-cost runtime singletons (`Sing`, `Same`/`Refl`, `sing`,
//! `from-sing`, `with-sing`, `sing-eq`, direct pattern matching, and direct
//! singleton-lifted calls).

mod common;

use std::process::Command;

const SOURCES: &[(&str, &str)] = &[
    ("data/array.cinch", include_str!("../prelude/data/array.cinch")),
    ("data/array/packed.cinch", include_str!("../prelude/data/array/packed.cinch")),
    ("data/tensor.cinch", include_str!("../prelude/data/tensor.cinch")),
    ("data/columnar.cinch", include_str!("../prelude/data/columnar.cinch")),
    ("data/array/compute.cinch", include_str!("../prelude/data/array/compute.cinch")),
    ("data/array/nd.cinch", include_str!("../prelude/data/array/nd.cinch")),
    ("data/sing.cinch", include_str!("../prelude/data/sing.cinch")),
];

fn run_cinch(tag: &str, extra_modules: &[(&str, &str)], main_src: &str) {
    let mut sources = SOURCES.to_vec();
    sources.extend_from_slice(extra_modules);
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

fn expect_build_error(
    tag: &str,
    extra_modules: &[(&str, &str)],
    main_src: &str,
    expected_substrings: &[&str],
) {
    let mut sources = SOURCES.to_vec();
    sources.extend_from_slice(extra_modules);
    sources.push(("Main.cinch", main_src));
    let dir = common::project(tag, &sources);
    let res = common::build(&dir, "Main.cinch", "program");
    common::cleanup(&dir);
    let err = match res {
        Ok(exe) => panic!(
            "tag={tag}: expected compile error, but succeeded producing {}",
            exe.display()
        ),
        Err(e) => e,
    };
    for sub in expected_substrings {
        assert!(
            err.to_lowercase().contains(&sub.to_lowercase()),
            "tag={tag}: expected error containing `{sub}`, got:\n{err}"
        );
    }
}

#[test]
fn promoted_first_order_and_recursive_functions() {
    run_cinch(
        "sing_promoted_first_order",
        &[],
        common::cinch_corpus::source("singletons", "promoted_first_order_and_recursive_functions"),
    );
}

#[test]
fn promoted_higher_order_and_polymorphic_functions() {
    run_cinch(
        "sing_promoted_higher_order",
        &[],
        common::cinch_corpus::source("singletons", "promoted_higher_order_and_polymorphic_functions"),
    );
}

#[test]
fn zero_cost_sing_reflection_and_pattern_matching() {
    run_cinch(
        "sing_zero_cost_match",
        &[],
        common::cinch_corpus::source("singletons", "zero_cost_sing_reflection_and_pattern_matching"),
    );
}

#[test]
fn zero_cost_sing_lifted_calls_with_sing_and_nd_view_eq() {
    run_cinch(
        "sing_lifted_calls_and_eq",
        &[],
        common::cinch_corpus::source("singletons", "zero_cost_sing_lifted_calls_with_sing_and_nd_view_eq"),
    );
}

#[test]
fn promoted_compile_time_sorting_and_arithmetic_performance() {
    let start = std::time::Instant::now();
    run_cinch(
        "sing_perf_sort",
        &[],
        common::cinch_corpus::source("singletons", "promoted_compile_time_sorting_and_arithmetic_performance"),
    );
    let elapsed = start.elapsed();
    // Entire compile + link + run should stay snappy (no exponential type-family blowup).
    assert!(
        elapsed.as_secs() < 60,
        "promoted sort + fib(30) took unexpectedly long: {:?}",
        elapsed
    );
}

#[test]
fn singletons_and_promotion_compile_time_rejections() {
    // 1. Impure IO function cannot be promoted to the type level.
    expect_build_error(
        "sing_err_impure_io",
        &[],
        common::cinch_corpus::source("singletons", "singletons_and_promotion_compile_time_rejections"),
        &["cannot promote", "IO"],
    );

    // 2. Foreign function cannot be promoted to the type level.
    expect_build_error(
        "sing_err_foreign",
        &[],
        common::cinch_corpus::source("singletons", "singletons_and_promotion_compile_time_rejections_2"),
        &["cannot promote", "foreign"],
    );

    // 3. Existential singleton variable cannot escape `with-sing`!
    expect_build_error(
        "sing_err_skolem_escape",
        &[],
        common::cinch_corpus::source("singletons", "singletons_and_promotion_compile_time_rejections_3"),
        &["escapes"],
    );

    // 4. Cannot form runtime `Sing` over `Type` or `List (Nat, Type)` (erased universe).
    expect_build_error(
        "sing_err_erased_type_kind",
        &[],
        common::cinch_corpus::source("singletons", "singletons_and_promotion_compile_time_rejections_4"),
        &["erased"],
    );

    // 5. Impossible constructor arm on concrete `Sing [10, 20]` is rejected at compile time!
    expect_build_error(
        "sing_err_impossible_arm",
        &[],
        common::cinch_corpus::source("singletons", "singletons_and_promotion_compile_time_rejections_5"),
        &["impossible arm"],
    );

    // 6. Calling `sing` for an unconstrained rigid variable with no `Sing` witness in scope is rejected.
    expect_build_error(
        "sing_err_no_witness",
        &[],
        common::cinch_corpus::source("singletons", "singletons_and_promotion_compile_time_rejections_6"),
        &["witness"],
    );

    // 7. Mismatched promoted function result is caught at compile time!
    expect_build_error(
        "sing_err_shape_mismatch",
        &[],
        common::cinch_corpus::source("singletons", "singletons_and_promotion_compile_time_rejections_7"),
        &["mismatch"],
    );

    // 8. Non-terminating promoted function terminates cleanly via fuel bound (does not hang!).
    expect_build_error(
        "sing_err_nonterm_fuel",
        &[],
        common::cinch_corpus::source("singletons", "singletons_and_promotion_compile_time_rejections_8"),
        &["mismatch"],
    );
}
