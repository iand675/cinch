//! Compile-time safety assertion tests for `#[alloc("bounded(n)")]` and
//! `#[alloc("in-place")]` (functional in-place): positive execution/check cases,
//! negative compile-fail diagnostics, `.cinchif` interface contract facts, and
//! `build/<Entry>.manifest.json` safety summaries.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use common::source_frontend::{check_source_interfaces, check_sources, run_source};
use std::path::PathBuf;

fn expect_ok(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation/run failed: {e}"),
    }
}

fn expect_checks(name: &str, src: &str) {
    if let Err(e) = check_sources(src, "Main.cinch") {
        panic!("{name}: expected program to check, got error: {e}");
    }
}

fn expect_err(name: &str, src: &str, needles: &[&str]) {
    match check_sources(src, "Main.cinch") {
        Ok(_) => panic!("{name}: expected error containing {needles:?}, but program checked"),
        Err(e) => {
            for n in needles {
                assert!(e.contains(n), "{name}: error {e:?} does not contain {n:?}");
            }
        }
    }
}

fn write_project(files: &[(&str, &str)]) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cinch_alloc_fip_{}_{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (name, src) in files {
        std::fs::write(dir.join(name), src).expect("write module");
    }
    dir
}

// =========================================================================
// `#[alloc("bounded(n)")]`
// =========================================================================

#[test]
fn alloc_bounded_accepts_zero_sequential_branch_max_and_callee_composition() {
    let src = common::cinch_corpus::source("alloc_fip_bounded", "alloc_bounded_accepts_zero_sequential_branch_max_and_callee_composition");
    expect_ok("alloc-bounded-ok", src, 0);
}

#[test]
fn alloc_bounded_rejects_exceeding_bound_sequential_and_branch() {
    expect_err(
        "alloc-bounded-seq-exceed",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_bounded_rejects_exceeding_bound_sequential_and_branch"),
        &["bounded(2)", "3", "above the bound of 2"],
    );

    expect_err(
        "alloc-bounded-branch-exceed",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_bounded_rejects_exceeding_bound_sequential_and_branch_2"),
        &["bounded(1)", "2", "above the bound of 1"],
    );

    expect_err(
        "alloc-bounded-callee-sum-exceed",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_bounded_rejects_exceeding_bound_sequential_and_branch_3"),
        &["bounded(2)", "3", "above the bound of 2"],
    );
}

#[test]
fn alloc_bounded_forbids_unbounded_recursion_allocating_closures_and_unannotated_callees() {
    expect_err(
        "alloc-bounded-unbounded-recursion",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_bounded_forbids_unbounded_recursion_allocating_closures_and_unannotated_callees"),
        &["bounded(4)", "unbounded recursion"],
    );

    expect_err(
        "alloc-bounded-allocating-closure",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_bounded_forbids_unbounded_recursion_allocating_closures_and_unannotated_callees_2"),
        &["bounded(4)", "allocating closure"],
    );

    expect_err(
        "alloc-bounded-unannotated-callee",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_bounded_forbids_unbounded_recursion_allocating_closures_and_unannotated_callees_3"),
        &["bounded(2)", "helper"],
    );

    expect_err(
        "alloc-bounded-bad-arg",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_bounded_forbids_unbounded_recursion_allocating_closures_and_unannotated_callees_4"),
        &["not an allocation bound"],
    );
}

// =========================================================================
// `#[alloc("in-place")]`
// =========================================================================

#[test]
fn alloc_in_place_accepts_list_tree_pair_value_niche_and_in_place_no_alloc_callees() {
    let src = common::cinch_corpus::source("alloc_fip_bounded", "alloc_in_place_accepts_list_tree_pair_value_niche_and_in_place_no_alloc_callees");
    expect_ok("in-place-valid-suite", src, 0);
}

#[test]
fn alloc_in_place_rejects_fresh_alloc_excess_alloc_arity_mismatch_aliasing_closures_and_allocating_callees() {
    // 1. Fresh constructor allocation without any destructured input.
    expect_err(
        "in-place-fresh-alloc",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_in_place_rejects_fresh_alloc_excess_alloc_arity_mismatch_aliasing_closures_and_allocating_callees"),
        &["in-place", "Cons"],
    );

    // 2. Net positive allocation: 2 `Cons` allocations vs 1 reuse credit.
    expect_err(
        "in-place-net-positive",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_in_place_rejects_fresh_alloc_excess_alloc_arity_mismatch_aliasing_closures_and_allocating_callees_2"),
        &["in-place", "Cons"],
    );

    // 3. Arity mismatch: 1-field credit cannot satisfy 2-field constructor.
    expect_err(
        "in-place-arity-mismatch",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_in_place_rejects_fresh_alloc_excess_alloc_arity_mismatch_aliasing_closures_and_allocating_callees_3"),
        &["in-place", "B2"],
    );

    // 4. Aliased/still-live scrutinee cannot grant a unique reuse credit.
    expect_err(
        "in-place-aliased-scrutinee",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_in_place_rejects_fresh_alloc_excess_alloc_arity_mismatch_aliasing_closures_and_allocating_callees_4"),
        &["in-place", "Cons"],
    );

    // 5. Closure allocation is forbidden inside `#[alloc("in-place")]`.
    expect_err(
        "in-place-closure",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_in_place_rejects_fresh_alloc_excess_alloc_arity_mismatch_aliasing_closures_and_allocating_callees_5"),
        &["in-place"],
    );

    // 6. Calling an allocating callee (`#[alloc("once")]`) is forbidden inside `#[alloc("in-place")]`.
    expect_err(
        "in-place-allocating-callee",
        common::cinch_corpus::source("alloc_fip_bounded", "alloc_in_place_rejects_fresh_alloc_excess_alloc_arity_mismatch_aliasing_closures_and_allocating_callees_6"),
        &["in-place", "wrap"],
    );
}

// =========================================================================
// `.cinchif` interface contract facts & `build/<Entry>.manifest.json`
// =========================================================================

#[test]
fn alloc_bounded_and_in_place_record_interface_and_manifest_facts() {
    let src = common::cinch_corpus::source("alloc_fip_bounded", "alloc_bounded_and_in_place_record_interface_and_manifest_facts");
    expect_checks("iface-checks", src);
    let ifaces = check_source_interfaces(src, "Main.cinch").expect("interfaces");
    let main_iface = ifaces
        .iter()
        .find(|i| i.module == "Main")
        .expect("Main interface");

    let bounded_fact = main_iface
        .assertions
        .iter()
        .find(|a| a.name == "makeTwo")
        .expect("makeTwo assertion in .cinchif");
    assert!(
        bounded_fact.facts.iter().any(|f| f == "alloc=bounded(2)"),
        "expected alloc=bounded(2) in .cinchif assertions, got {:?}",
        bounded_fact.facts
    );

    let in_place_fact = main_iface
        .assertions
        .iter()
        .find(|a| a.name == "incList")
        .expect("incList assertion in .cinchif");
    assert!(
        in_place_fact.facts.iter().any(|f| f == "alloc=in-place"),
        "expected alloc=in-place in .cinchif assertions, got {:?}",
        in_place_fact.facts
    );

    // Check manifest emission via `drive_with_profile`.
    let dir = write_project(&[("Main.cinch", src)]);
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("drive check");
    let manifest =
        std::fs::read_to_string(dir.join("build/Main.manifest.json")).expect("manifest");
    assert!(
        manifest.contains("\"attribute\":\"alloc=bounded(2)\""),
        "manifest missing alloc=bounded(2): {manifest}"
    );
    assert!(
        manifest.contains("\"attribute\":\"alloc=in-place\""),
        "manifest missing alloc=in-place: {manifest}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn no_alloc_accepts_checked_static_constructors_and_rejects_heap_construction() {
    expect_ok("static-nullary-constructors", common::cinch_corpus::source("alloc_fip_bounded", "no_alloc_accepts_checked_static_constructors_and_rejects_heap_construction"), 0);
    expect_err("heap-constructor-still-allocates", common::cinch_corpus::source("alloc_fip_bounded", "no_alloc_accepts_checked_static_constructors_and_rejects_heap_construction_2"), &["no-allocation", "Payload"]);
}
