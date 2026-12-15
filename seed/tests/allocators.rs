//! End-to-end tests for:
//! 1. Replaceable `#[global-allocator]` hooks (`"system"`, `"pool(N)"`, custom Cinch hooks)
//! 2. Proven-bound startup pools (`#[global-allocator("pool")]` + `#[alloc("bounded(n)")]`)
//! 3. Zig-style explicit allocator capabilities (`Effect.Allocator`, `Allocator r`)
//! 4. `#[alloc("in-place")]` legacy `#[fip]` rejection
//!
//! Routed through `common::build_executable` / `common::check` so the exact
//! same suite runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;
use std::process::Command;

fn run_expect(
    tag: &str,
    source: &str,
    expected_code: i32,
    extra_env: &[(&str, &str)],
    check_leak: bool,
) -> String {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = common::build_executable(&dir, "Main.cinch", "alloc-test")
        .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));
    let mut cmd = Command::new(&exe);
    cmd.env("CINCH_HEAP_LIMIT", "256M");
    if check_leak {
        cmd.env("CINCH_LEAK_CHECK", "1");
        cmd.env("CINCH_RC_DEBUG", "1");
    }
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("run built executable");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(
        out.status.code(),
        Some(expected_code),
        "{tag}: expected exit {expected_code}, got {:?}; stderr:\n{stderr}",
        out.status.code()
    );
    if check_leak {
        assert!(
            stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
            "{tag}: expected zero leaks; stderr:\n{stderr}"
        );
    }
    common::cleanup(&dir);
    stderr
}

fn expect_check_err(tag: &str, source: &str, needles: &[&str]) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let err = common::check(&dir, "Main.cinch")
        .expect_err(&format!("{tag}: expected compile error containing {needles:?}"));
    assert!(
        needles.iter().any(|n| err.contains(n)),
        "{tag}: expected one of {needles:?} in:\n{err}"
    );
    common::cleanup(&dir);
}

fn parse_stat(stderr: &str, key: &str) -> Option<u64> {
    let needle = format!("{key}=");
    let pos = stderr.find(&needle)?;
    let rest = &stderr[pos + needle.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

// =========================================================================
// 1. Replaceable `#[global-allocator]` policies & hooks
// =========================================================================

#[test]
fn global_allocator_system_policy_runs_leak_free() {
    run_expect(
        "global-alloc-system",
        common::cinch_corpus::source("allocators", "global_allocator_system_policy_runs_leak_free"),
        42,
        &[],
        true,
    );
}

#[test]
fn global_allocator_explicit_pool_runs_and_overflows_deterministically() {
    let stderr = run_expect(
        "global-alloc-pool-ok",
        common::cinch_corpus::source("allocators", "global_allocator_explicit_pool_runs_and_overflows_deterministically"),
        42,
        &[("CINCH_ALLOC_STATS", "1")],
        true,
    );
    let cap = parse_stat(&stderr, "pool-cap").unwrap_or(0);
    assert!(
        cap >= 131072,
        "expected startup pool capacity >= 131072 in stats; stderr:\n{stderr}"
    );

    // Exhausting a tiny 4K startup pool must exit 73 (`EXIT_EXHAUSTED`) with zero OS fallback.
    let overflow_stderr = run_expect(
        "global-alloc-pool-oom",
        common::cinch_corpus::source("allocators", "global_allocator_explicit_pool_runs_and_overflows_deterministically_2"),
        73,
        &[],
        false,
    );
    assert!(
        overflow_stderr.contains("exhausted") || overflow_stderr.contains("pool"),
        "expected pool exhaustion diagnostic; stderr:\n{overflow_stderr}"
    );
}

#[test]
fn global_allocator_proven_bound_auto_pool_sizes_from_main() {
    let stderr = run_expect(
        "global-alloc-pool-auto",
        common::cinch_corpus::source("allocators", "global_allocator_proven_bound_auto_pool_sizes_from_main"),
        42,
        &[("CINCH_ALLOC_STATS", "1")],
        true,
    );
    let cap = parse_stat(&stderr, "pool-cap").unwrap_or(0);
    assert!(
        cap >= 65536,
        "expected auto-sized startup pool >= 65536 in stats; stderr:\n{stderr}"
    );
}

#[test]
fn global_allocator_custom_cinch_hooks_run_leak_free() {
    run_expect(
        "global-alloc-custom",
        common::cinch_corpus::source("allocators", "global_allocator_custom_cinch_hooks_run_leak_free"),
        42,
        &[],
        true,
    );
}

#[test]
fn global_allocator_and_legacy_fip_compile_fail_diagnostics() {
    // Missing `#[no-alloc]` on Cinch hook
    expect_check_err(
        "global-alloc-missing-no-alloc",
        common::cinch_corpus::source("allocators", "global_allocator_and_legacy_fip_compile_fail_diagnostics"),
        &["no-alloc"],
    );

    // Missing `free` hook
    expect_check_err(
        "global-alloc-missing-free",
        common::cinch_corpus::source("allocators", "global_allocator_and_legacy_fip_compile_fail_diagnostics_2"),
        &["free"],
    );

    // Conflict between preset and custom hooks
    expect_check_err(
        "global-alloc-conflict",
        common::cinch_corpus::source("allocators", "global_allocator_and_legacy_fip_compile_fail_diagnostics_3"),
        &["conflict"],
    );

    // `#[global-allocator("pool")]` requires bounded `main`
    expect_check_err(
        "global-alloc-pool-unbounded",
        common::cinch_corpus::source("allocators", "global_allocator_and_legacy_fip_compile_fail_diagnostics_4"),
        &["bounded", "no-alloc"],
    );

    // Legacy `#[fip]` is rejected in favor of `#[alloc("in-place")]`
    expect_check_err(
        "legacy-fip-rejected",
        common::cinch_corpus::source("allocators", "global_allocator_and_legacy_fip_compile_fail_diagnostics_5"),
        &["unknown attribute", "fip"],
    );
}

// =========================================================================
// 2. Zig-style explicit allocator capabilities (`Effect.Allocator`)
// =========================================================================

#[test]
fn allocator_bump_and_evacuation_are_leak_free() {
    run_expect(
        "allocator-bump-evacuate",
        common::cinch_corpus::source("allocators", "allocator_bump_and_evacuation_are_leak_free"),
        42,
        &[],
        true,
    );
}

#[test]
fn allocator_fixed_buffer_reset_and_exhaustion_are_leak_free() {
    run_expect(
        "allocator-fixed-buffer",
        common::cinch_corpus::source("allocators", "allocator_fixed_buffer_reset_and_exhaustion_are_leak_free"),
        42,
        &[],
        true,
    );
}

#[test]
fn allocator_pool_recycles_on_rc_drop_and_catches_exhaustion() {
    // High-churn recycling test: runs with CINCH_LEAK_CHECK=1 (and without
    // CINCH_RC_DEBUG=1, which intentionally quarantines freed blocks forever
    // and disables recycling). 100 * 15 Cons cells (~48 KB cumulative) must
    // recycle cleanly inside an 8 KiB FixedPool with zero leaks.
    let churn_src = common::cinch_corpus::source("allocators", "allocator_pool_recycles_on_rc_drop_and_catches_exhaustion");
    let stderr = run_expect(
        "allocator-pool-recycle",
        churn_src,
        42,
        &[("CINCH_LEAK_CHECK", "1")],
        false,
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "allocator-pool-recycle: expected zero leaks; stderr:\n{stderr}"
    );

    // Also verify RC-debug header validation & OOM cleanup on FixedPool.
    run_expect(
        "allocator-pool-rc-debug",
        common::cinch_corpus::source("allocators", "allocator_pool_recycles_on_rc_drop_and_catches_exhaustion_2"),
        42,
        &[],
        true,
    );
}

#[test]
fn allocator_budget_global_raw_in_allocator_and_custom_are_leak_free() {
    run_expect(
        "allocator-budget-custom-dual",
        common::cinch_corpus::source("allocators", "allocator_budget_global_raw_in_allocator_and_custom_are_leak_free"),
        42,
        &[],
        true,
    );
}

#[test]
fn allocator_capability_cannot_escape_its_rank2_region() {
    expect_check_err(
        "allocator-region-escape",
        common::cinch_corpus::source("allocators", "allocator_capability_cannot_escape_its_rank2_region"),
        &["escape", "region", "skolem", "cannot unify", "rigid"],
    );
}
