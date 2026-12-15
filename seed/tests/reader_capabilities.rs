//! Generalized lexical capabilities (`#[capability]`), higher-rank `using`
//! constraints, and `Effect.Reader` (N readers, `local`, `with-reader`,
//! `TaggedRead`, explicit `@{...}` supply, borrowed `Ref r`, and purity).
//!
//! Routed through `common::build_executable` / `common::check` so the same
//! suite runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;
use std::process::Command;

fn run_leak_checked(tag: &str, source: &str) {
    let dir = common::project(tag, &[("Main.cinch", source)]);
    let exe = common::build_executable(&dir, "Main.cinch", "reader-cap")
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
        "{tag}: every block must be released exactly once; stderr:\n{stderr}"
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
fn multi_reader_local_and_with_reader() {
    run_leak_checked(
        "reader-multi",
        common::cinch_corpus::source("reader_capabilities", "multi_reader_local_and_with_reader"),
    );
}

#[test]
fn explicit_capability_supply_and_transparent_capability() {
    run_leak_checked(
        "reader-explicit",
        common::cinch_corpus::source("reader_capabilities", "explicit_capability_supply_and_transparent_capability"),
    );
}

#[test]
fn reader_with_counted_strings_and_purity() {
    run_leak_checked(
        "reader-strings",
        common::cinch_corpus::source("reader_capabilities", "reader_with_counted_strings_and_purity"),
    );
}

#[test]
fn reader_with_borrowed_ref_and_region_escape_refused() {
    run_leak_checked(
        "reader-ref-ok",
        common::cinch_corpus::source("reader_capabilities", "reader_with_borrowed_ref_and_region_escape_refused"),
    );
    refused_any(
        "reader-ref-escape",
        common::cinch_corpus::source("reader_capabilities", "reader_with_borrowed_ref_and_region_escape_refused_2"),
        &["escape", "region", "borrow", "signature"],
    );
}

#[test]
fn missing_capability_is_refused() {
    refused_any(
        "reader-missing",
        common::cinch_corpus::source("reader_capabilities", "missing_capability_is_refused"),
        &["capability in scope", "no Read"],
    );
}

#[test]
fn ordinary_data_is_refused_in_with() {
    refused_any(
        "reader-ordinary-refused",
        common::cinch_corpus::source("reader_capabilities", "ordinary_data_is_refused_in_with"),
        &["checked signature", "cannot supply"],
    );
}
