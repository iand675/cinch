//! A constructor of an `open data` type may quantify type variables of its
//! own (`rest` in `WDim: (d: Nat) -> W rest -> W (Dim d rest)`). Matching
//! it binds them as existentials: fresh branch-local rigid types, refined
//! where the scrutinee's index fixes them. A recursive call at such a type
//! (`rank rest`) must lower with a representation class for it; the
//! constructor's source name for the variable has none.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn run(source: &str) -> (Option<i32>, String) {
    let dir = tempfile::tempdir().expect("project dir");
    std::fs::write(dir.path().join("Main.cinch"), source).unwrap();
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude");
    let out = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_cinch")))
        .current_dir(dir.path())
        .args(["run", "Main.cinch"])
        .env("CINCH_BASE", &base)
        .env("CINCH_STDLIB", &base)
        .env("CINCH_NO_QUERY_CACHE", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .output()
        .expect("run cinch");
    (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// The program exits with `code`, and every block it allocated was freed
/// exactly once.
fn exits(source: &str, code: i32) {
    let (status, stderr) = run(source);
    assert_eq!(status, Some(code), "{stderr}");
    assert!(stderr.contains("leaked=0"), "{stderr}");
}

fn shapes_src() -> &'static str {
    common::cinch_corpus::source("open_data_existentials", "shapes")
}

/// The shape of `nd.cinch`'s `shape-rank` and `shape-size`: each recursive
/// call runs at the existential index of the matched constructor.
#[test]
fn a_recursive_call_at_an_open_constructor_s_existential_runs() {
    exits(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("open_data_existentials", "a_recursive_call_at_an_open_constructor_s_existential_runs"), &[("SHAPES", &(shapes_src()).to_string())]),
        42,
    );
}

/// A nested match refines one existential by another, and a dependent
/// field (`d`) appears inside a promoted list in the constructor's result
/// (`W (Cons d rest)`): the refined index carries the pattern's own field.
#[test]
fn nested_matches_refine_existentials_through_a_type_family() {
    exits(
        &common::cinch_corpus::fill(&common::cinch_corpus::source("open_data_existentials", "nested_matches_refine_existentials_through_a_type_family"), &[("SHAPES", &(shapes_src()).to_string())]),
        42,
    );
}

/// An existential that only a field carries, opened by the function the
/// constructor packed with it: counted payloads and raw ones.
#[test]
fn an_existential_field_is_used_by_its_packed_function() {
    exits(
        common::cinch_corpus::source("open_data_existentials", "an_existential_field_is_used_by_its_packed_function"),
        42,
    );
}

/// Control: closed `data` takes no constructor-local type parameters, so
/// its counterpart of `WDim` indexes by a dependent field (`k`), and the
/// recursive call runs at the index the match binds.
#[test]
fn a_closed_indexed_type_recurses_at_its_matched_index() {
    exits(
        common::cinch_corpus::source("open_data_existentials", "a_closed_indexed_type_recurses_at_its_matched_index"),
        42,
    );
}
