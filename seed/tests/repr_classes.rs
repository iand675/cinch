//! Representation classes and the option C collector
//! (`design/layouts-and-specialization.md` section 2): real programs are
//! checked, optimized and collected the way the driver does it, then run,
//! and the collector's version set is read from its report.

use cinch::core::TargetProfile;
use cinch::driver::check_sources;
mod common;
use common::source_frontend::run_source;

/// The representation copies the collector emitted for `src`.
fn versions(name: &str, src: &str) -> Vec<String> {
    let src = src.to_string();
    let name = name.to_string();
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            let program =
                check_sources(&src, "<test>").unwrap_or_else(|e| panic!("{name}: check failed: {e}"));
            let (_, report) = cinch::specialize::optimize(&program, &TargetProfile::native())
                .unwrap_or_else(|e| panic!("{name}: optimize failed: {e}"));
            report.versions
        })
        .expect("spawn")
        .join()
        .expect("collector thread")
}

fn run(name: &str, src: &str) -> i32 {
    let src = src.to_string();
    let name = name.to_string();
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || run_source(&src).unwrap_or_else(|e| panic!("{name}: compile failed: {e}")))
        .expect("spawn")
        .join()
        .expect("run thread")
}

/// The versions of one unit (its `unit@letters` names).
fn of(all: &[String], unit: &str) -> Vec<String> {
    let prefix = format!("{unit}@");
    all.iter().filter(|v| v.starts_with(&prefix)).cloned().collect()
}

/// `pick` recurses on its counter, so driving leaves real calls to it
/// (a fully unfolded call would reach no copy at all).
fn pick_src() -> &'static str {
    common::cinch_corpus::source("repr_classes", "pick")
}

#[test]
fn one_function_at_three_representations() {
    assert_eq!(run("pick", pick_src()), 0);
    let all = versions("pick", pick_src());
    // `I64` is a raw scalar, `String` a counted block, `Nat` the tagged
    // immediate-or-block class: exactly these three vectors are reached.
    assert_eq!(
        of(&all, "Main.pick"),
        vec!["Main.pick@O".to_string(), "Main.pick@R".to_string(), "Main.pick@T".to_string()],
        "{all:?}"
    );
}

#[test]
fn an_unused_polymorphic_function_has_no_copy() {
    let all = versions("pick", pick_src());
    assert!(of(&all, "Main.unused").is_empty(), "{all:?}");
}

/// A nested datatype: `Deep` holds a `Nest` of pairs, so `depth` and
/// `build` recurse at `Pair a` (polymorphic recursion). `Pair a` is a
/// constructor application, so its class is `Obj` whatever `a` is, and
/// the recursion reaches `[Obj]` and stops there.
fn nest_src() -> &'static str {
    common::cinch_corpus::source("repr_classes", "nest")
}

#[test]
fn polymorphic_recursion_reaches_a_finite_version_set() {
    let start = std::time::Instant::now();
    let all = versions("nest", nest_src());
    assert!(start.elapsed().as_secs() < 120, "the collector took {:?}", start.elapsed());
    // Called at `I64` from `main` (driving may unfold that outer call),
    // then at `Pair a`, always `Obj`, from itself: at most `[Raw]` and
    // `[Obj]`, however deep the recursion runs, and `[Obj]` is reached.
    for unit in ["Main.build", "Main.depth"] {
        let got = of(&all, unit);
        assert!(got.contains(&format!("{unit}@O")), "{all:?}");
        assert!(
            got.iter().all(|v| *v == format!("{unit}@O") || *v == format!("{unit}@R")),
            "{all:?}"
        );
    }
    assert_eq!(run("nest", nest_src()), 0);
}

/// `case_of_case` moves the outer decision into the branches of the inner one.
/// A branch that computes an enum's tag must not have it read as a heap object.
#[test]
fn an_enum_chosen_by_a_nested_case_stays_a_tag() {
    let source = common::cinch_corpus::source("repr_classes", "an_enum_chosen_by_a_nested_case_stays_a_tag");
    assert_eq!(run("enum-tag", source), 0);
}
