//! Instance methods that read a sibling method computed once by the
//! dictionary (a nullary method such as `mempty`) take that value as a
//! hidden leading parameter (`crate::dictionary_values`). A call through a
//! known dictionary must keep the dictionary's saved value; it must not be
//! devirtualised to the bare method unit, which is missing that parameter
//! (the lambda-set pass did, and the program then cased on a partial
//! application: "compiler bug: null or wrong-kind word"). Defaults are
//! where this shows up first, since a default is generic code over the
//! class's own methods.

mod common;
use std::path::Path;
use std::process::Command;

fn run(source: &str, artifact: bool) -> (Option<i32>, String) {
    let dir = tempfile::tempdir().expect("project dir");
    std::fs::write(dir.path().join("Main.cinch"), source).unwrap();
    let mut cmd = Command::new(common::compiler_executable());
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude");
    cmd.current_dir(dir.path())
        .args(["run", "Main.cinch"])
        .env("CINCH_BASE", &base)
        .env("CINCH_STDLIB", &base)
        .env("CINCH_NO_QUERY_CACHE", "1");
    if artifact {
        cmd.env_remove("CINCH_BASE_ARTIFACT");
    } else {
        cmd.env("CINCH_BASE_ARTIFACT", "0");
    }
    let out = cmd.output().expect("run cinch");
    (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn exits(source: &str, code: i32) {
    if common::external_frontend::configured().expect("valid compiler selector").is_some() {
        let dir = tempfile::tempdir().expect("project dir");
        std::fs::write(dir.path().join("Main.cinch"), source).unwrap();
        let actual = common::run_executable(dir.path(), "Main.cinch").expect("run Main.cinch");
        assert_eq!(actual, code);
        return;
    }
    for artifact in [true, false] {
        let (status, stderr) = run(source, artifact);
        assert_eq!(status, Some(code), "artifact={artifact}: {stderr}");
    }
}

/// The base `Monoid` default `mconcat` (a balanced fold through the
/// instance's `<>`, falling back to its `mempty`) over a user instance.
#[test]
fn the_default_mconcat_folds_a_user_monoid() {
    exits(
        common::cinch_corpus::source("default_methods", "the_default_mconcat_folds_a_user_monoid"),
        42,
    );
}

/// A default that calls other methods the instance overrides: one a
/// function, one a value the dictionary computes once.
#[test]
fn a_default_calls_the_instance_s_overridden_methods() {
    exits(
        common::cinch_corpus::source("default_methods", "a_default_calls_the_instance_s_overridden_methods"),
        42,
    );
}

/// An explicit method reading a nullary sibling, the shape a default takes
/// once it is checked at the instance's types.
#[test]
fn an_instance_method_reads_a_nullary_sibling() {
    exits(
        common::cinch_corpus::source("default_methods", "an_instance_method_reads_a_nullary_sibling"),
        42,
    );
}

/// A default whose method is constrained by another class (the language's
/// form of a superclass: `Monoid.mconcat` takes `Semigroup a`), combining
/// that class's method with the instance's own nullary method.
#[test]
fn a_default_constrained_by_another_class() {
    exits(
        common::cinch_corpus::source("default_methods", "a_default_constrained_by_another_class"),
        42,
    );
}
