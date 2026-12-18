//! The `jpl` profile's rules as both compilers report them: a module
//! under `#![profile "jpl"]` gets one manifest row per rule and per
//! definition, with the measurement that discharged it, and a
//! definition's own `#[max-complexity]`, `#[max-lines]` and
//! `#[assert-min]` bounds get rows of their own. The refusals (one per
//! rule) carry `-- expect: refuse` lines and run through
//! `cargo test --test cinch_corpus`; this file reads the manifest.
//!
//! Everything goes through `common::drive_with_profile`, so the same
//! assertions hold for the seed and for the Stage 3 compiler.

use cinch::core::TargetProfile;
use cinch::driver::{Mode, StageMode};
mod common;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cinch-jpl-profile-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// The `safety` section of the manifest a check of `case` writes.
fn safety_section(case: &str) -> String {
    let dir = fresh_dir(case);
    std::fs::write(dir.join("Main.cinch"), common::cinch_corpus::source("jpl_profile", case))
        .expect("write Main.cinch");
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .unwrap_or_else(|e| panic!("{case}: check failed: {e}"));
    let manifest =
        std::fs::read_to_string(dir.join("build/Main.manifest.json")).expect("manifest");
    let start = manifest.find("\"safety\":{").expect("safety section");
    let section = balanced_object(&manifest[start + "\"safety\":".len()..]).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    section
}

/// The JSON object `text` starts with, through its closing brace.
fn balanced_object(text: &str) -> &str {
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    for (index, byte) in text.bytes().enumerate() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if in_string => escaped = true,
            b'"' => in_string = !in_string,
            b'{' if !in_string => depth += 1,
            b'}' if !in_string => {
                depth -= 1;
                if depth == 0 {
                    return &text[..=index];
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced safety section: {text}");
}

fn row(attribute: &str, definition: &str, result: &str) -> String {
    let result = result.replace('\\', "\\\\").replace('"', "\\\"");
    format!("{{\"attribute\":\"{attribute}\",\"definition\":\"{definition}\",\"result\":\"{result}\"}}")
}

#[track_caller]
fn assert_row(section: &str, attribute: &str, definition: &str, result: &str) {
    let wanted = row(attribute, definition, result);
    assert!(section.contains(&wanted), "missing {wanted} in {section}");
}

#[test]
fn passing_module_reports_every_rule() {
    let section = safety_section("passing_module_reports_every_rule");

    // The profile's rules, each with the measurement that discharged it.
    assert_row(&section, "jpl complexity<=10", "Main.classify", "verified (cyclomatic complexity 3)");
    assert_row(&section, "jpl lines<=60", "Main.classify", "verified (5 source lines)");
    assert_row(&section, "jpl assert-min=2", "Main.classify", "verified (2 runtime `decide` checks)");
    assert_row(&section, "jpl alloc=none", "Main.classify", "verified (0 allocation site(s))");
    assert_row(
        &section,
        "jpl no-macros",
        "Main.classify",
        "verified (no macro expansion inside the definition)",
    );
    assert_row(
        &section,
        "jpl no-raw-ptr",
        "Main.classify",
        "verified (no raw pointer or opaque type in the signature, no foreign pointer operation in the body)",
    );
    assert_row(
        &section,
        "jpl deny-warnings",
        "Main.classify",
        "verified (warnings in scope are compile errors)",
    );

    // The assertion floor binds exported functions only: `helper` is
    // not exported and has no runtime check, yet the module checks.
    assert_row(&section, "jpl complexity<=10", "Main.helper", "verified (cyclomatic complexity 2)");
    assert!(
        !section.contains("{\"attribute\":\"jpl assert-min=2\",\"definition\":\"Main.helper\""),
        "{section}"
    );

    // A definition's own, tighter bounds are rows of their own.
    assert_row(&section, "complexity<=4", "Main.bounded", "verified (cyclomatic complexity 3 <= 4)");
    assert_row(&section, "lines<=8", "Main.bounded", "verified (5 source line(s) <= 8)");
    assert_row(&section, "assert-min=2", "Main.bounded", "verified (2 runtime `decide` check(s) >= 2)");

    // The summary names the module under the profile, never its file.
    assert!(section.contains("\"jpl\":{\"assertions\":"), "{section}");
    assert!(section.contains("\"modules\":[\"Main\"]"), "{section}");
    assert!(!section.contains("Main.cinch"), "no paths in the safety summary: {section}");
}

#[test]
fn module_outside_the_profile_reports_no_jpl_rows() {
    let section = safety_section("own_bounds_pass_without_the_profile");
    assert_row(&section, "complexity<=3", "Main.two", "verified (cyclomatic complexity 3 <= 3)");
    assert!(!section.contains("\"attribute\":\"jpl "), "{section}");
    assert!(section.contains("\"jpl\":null"), "{section}");
}

/// Rule 8: a definition a `meta rule` inserted into a profiled module is
/// an expansion, and the profile refuses it.
///
/// Only the seed is held to this for now. The self-hosted compiler's
/// check pipeline does not run `meta rule` insertions for a source
/// project, so the inserted definition never exists there and the
/// module checks; its JPL kernel marks and refuses inserted definitions
/// (`cinch/resolve` `mark-generated`), which this case will exercise
/// once insertion runs.
#[test]
fn macro_expansion_is_refused() {
    let source = common::cinch_corpus::source("jpl_profile", "macro_expansion_is_refused");
    if common::external_frontend::configured().expect("frontend selection").is_some() {
        return;
    }
    let refusal = common::source_frontend::check_sources(source, "Main.cinch")
        .expect_err("a definition inserted by a `meta rule` must not check under the `jpl` profile");
    assert!(
        refusal.contains("the `jpl` profile forbids macro expansion inside a definition"),
        "{refusal}"
    );
}
