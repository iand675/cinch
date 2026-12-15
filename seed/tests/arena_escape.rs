//! Arena-delimited O(1) fast escape and typed heap budget boundary (`Effect.Arena`).
//!
//! Routed through `common::build_executable` / `common::check` so the same
//! suite runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;
use std::process::Command;

fn run_leak_checked(tag: &str, source: &str) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = common::build_executable(&dir, "Main.cinch", "arena-escape")
        .unwrap_or_else(|e| panic!("{tag}: {e}"));
    let out = Command::new(&exe)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run the built program");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(42), "{tag}: exit status; stderr:\n{stderr}");
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: every block must be released cleanly on O(1) escape; stderr:\n{stderr}"
    );
    common::cleanup(&dir);
}

fn refused_any(tag: &str, source: &str, needles: &[&str]) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let error = common::check(&dir, "Main.cinch").expect_err(tag);
    assert!(
        needles.iter().any(|needle| error.contains(needle)),
        "{tag}: expected one of {needles:?} in:\n{error}"
    );
    common::cleanup(&dir);
}

#[test]
fn arena_normal_and_deep_recursive_abort_are_leak_free() {
    run_leak_checked(
        "arena-deep-abort",
        common::cinch_corpus::source("arena_escape", "arena_normal_and_deep_recursive_abort_are_leak_free"),
    );
}

#[test]
fn arena_budget_catches_heap_exhaustion_with_zero_leaks() {
    run_leak_checked(
        "arena-budget-exhausted",
        common::cinch_corpus::source("arena_escape", "arena_budget_catches_heap_exhaustion_with_zero_leaks"),
    );
}

#[test]
fn arena_refuses_unsafe_escapes_linear_captures_and_effects() {
    // 1. Non-scalar/Copy return type (List / heap ADT) cannot escape arena.
    refused_any(
        "arena-refuse-list-escape",
        common::cinch_corpus::source("arena_escape", "arena_refuses_unsafe_escapes_linear_captures_and_effects"),
        &["scalar/Copy", "cannot escape"],
    );

    // 2. String return type (heap constructor wrapper) cannot escape arena.
    refused_any(
        "arena-refuse-string-escape",
        common::cinch_corpus::source("arena_escape", "arena_refuses_unsafe_escapes_linear_captures_and_effects_2"),
        &["scalar/Copy", "cannot escape"],
    );

    // 3. ArenaToken r e cannot escape region r.
    refused_any(
        "arena-refuse-token-escape",
        common::cinch_corpus::source("arena_escape", "arena_refuses_unsafe_escapes_linear_captures_and_effects_3"),
        &["region", "escape", "scalar/Copy", "cannot"],
    );

    // 4. Linear (%1) binder cannot be captured across an O(1) arena escape jump.
    refused_any(
        "arena-refuse-linear-capture",
        common::cinch_corpus::source("arena_escape", "arena_refuses_unsafe_escapes_linear_captures_and_effects_4"),
        &["%1", "linear", "capture", "multiplicity", "once"],
    );

    // 5. Effectful / Async / IO operations are forbidden inside the pure arena jump extent.
    refused_any(
        "arena-refuse-effect-in-arena",
        common::cinch_corpus::source("arena_escape", "arena_refuses_unsafe_escapes_linear_captures_and_effects_5"),
        &["effect", "Ping", "pure", "row"],
    );
}
