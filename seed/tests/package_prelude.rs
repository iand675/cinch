//! Package-level behaviour the compiler now enforces: a module another
//! package owns is importable only when that package exposed it, a
//! package's own `prelude` is injected as a real dependency, and a named
//! prelude that nothing declares is refused at load time
//! (design/base-as-a-package.md sections 3 and 4.2).

mod common;

use std::path::{Path, PathBuf};

fn scratch(tag: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!("cinch-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("scratch dir");
    path
}

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("parent dir");
        }
        std::fs::write(&path, text).expect("write fixture");
    }
}

fn check(dir: &Path, entry: &str) -> Result<(), String> {
    common::check(dir, entry)
}

fn lib_manifest_src() -> &'static str {
    common::cinch_corpus::source("package_prelude", "lib_manifest")
}

fn library(dir: &Path) {
    write(dir, &[
        (
            "vendor/acme/lib/0.1.0/package.toml",
            lib_manifest_src(),
        ),
        (
            "vendor/acme/lib/0.1.0/Api.cinch",
            common::cinch_corpus::source("package_prelude", "library"),
        ),
        (
            "vendor/acme/lib/0.1.0/Internal.cinch",
            common::cinch_corpus::source("package_prelude", "library_2"),
        ),
    ]);
}

#[test]
fn an_exposed_module_is_importable_and_an_internal_one_is_not() {
    let dir = scratch("pkg-exposed");
    library(&dir);
    write(
        &dir,
        &[(
            "Main.cinch",
            common::cinch_corpus::source("package_prelude", "an_exposed_module_is_importable_and_an_internal_one_is_not"),
        )],
    );
    check(&dir, "Main.cinch").expect("an exposed module imports");

    write(
        &dir,
        &[(
            "Main2.cinch",
            common::cinch_corpus::source("package_prelude", "an_exposed_module_is_importable_and_an_internal_one_is_not_2"),
        )],
    );
    let err = check(&dir, "Main2.cinch").expect_err("an internal module is refused");
    assert!(
        err.contains("is not exposed"),
        "the refusal names the exposure rule: {err}"
    );
    assert!(err.contains("acme/lib"), "and the package: {err}");
}

fn prelude_manifest_src() -> &'static str {
    common::cinch_corpus::source("package_prelude", "prelude_manifest")
}

#[test]
fn a_packages_prelude_is_an_implicit_import() {
    let dir = scratch("pkg-prelude");
    write(
        &dir,
        &[
            ("package.toml", prelude_manifest_src()),
            (
                "Acme.Prelude.cinch",
                common::cinch_corpus::source("package_prelude", "a_packages_prelude_is_an_implicit_import"),
            ),
            (
                "Main.cinch",
                common::cinch_corpus::source("package_prelude", "a_packages_prelude_is_an_implicit_import_2"),
            ),
        ],
    );
    check(&dir, "Main.cinch").expect("the injected prelude supplies helper and the operators");
}

#[test]
fn an_undeclared_prelude_is_refused_at_load() {
    let dir = scratch("pkg-bad-prelude");
    let manifest = prelude_manifest_src().replace(
        "prelude = \"Acme.Prelude\"",
        "prelude = \"Nope.Missing\"",
    );
    write(
        &dir,
        &[
            ("package.toml", manifest.as_str()),
            (
                "Acme.Prelude.cinch",
                common::cinch_corpus::source("package_prelude", "an_undeclared_prelude_is_refused_at_load"),
            ),
            (
                "Main.cinch",
                common::cinch_corpus::source("package_prelude", "an_undeclared_prelude_is_refused_at_load_2"),
            ),
        ],
    );
    let err = check(&dir, "Main.cinch").expect_err("a prelude nobody declares is refused");
    assert!(err.contains("prelude `Nope.Missing`"), "{err}");
}

#[test]
fn two_paths_to_one_declaration_are_one_name() {
    let dir = scratch("pkg-diamond");
    write(
        &dir,
        &[
            ("A.cinch", common::cinch_corpus::source("package_prelude", "two_paths_to_one_declaration_are_one_name_3")),
            (
                "B.cinch",
                common::cinch_corpus::source("package_prelude", "two_paths_to_one_declaration_are_one_name_4"),
            ),
            (
                "Main.cinch",
                common::cinch_corpus::source("package_prelude", "two_paths_to_one_declaration_are_one_name"),
            ),
        ],
    );
    check(&dir, "Main.cinch").expect("re-export plus direct import is one name");

    write(
        &dir,
        &[("C.cinch", common::cinch_corpus::source("package_prelude", "two_paths_to_one_declaration_are_one_name_5"))],
    );
    write(
        &dir,
        &[(
            "Main2.cinch",
            common::cinch_corpus::source("package_prelude", "two_paths_to_one_declaration_are_one_name_2"),
        )],
    );
    let err = check(&dir, "Main2.cinch").expect_err("two declarations under one name collide");
    assert!(
        err.contains("is imported from both A and C"),
        "the plain two-module message keeps its shape: {err}"
    );
}

fn none_manifest(module: &str, path: &str) -> String {
    common::cinch_corpus::fill(&common::cinch_corpus::source("package_prelude", "none_manifest"), &[("module", &(module).to_string()), ("path", &(path).to_string())])
}

#[test]
fn prelude_none_leaves_the_preregistered_types_and_nothing_else() {
    let dir = scratch("pkg-no-prelude-bare");
    write(
        &dir,
        &[
            ("package.toml", none_manifest("Bare", "Bare.cinch").as_str()),
            (
                "Bare.cinch",
                common::cinch_corpus::source("package_prelude", "prelude_none_leaves_the_preregistered_types_and_nothing_else"),
            ),
        ],
    );
    check(&dir, "Bare.cinch").expect("a signature and a literal need nothing injected");

    let math = scratch("pkg-no-prelude-math");
    write(
        &math,
        &[
            ("package.toml", none_manifest("Math", "Math.cinch").as_str()),
            (
                "Math.cinch",
                common::cinch_corpus::source("package_prelude", "prelude_none_leaves_the_preregistered_types_and_nothing_else_2"),
            ),
        ],
    );
    let err = check(&math, "Math.cinch").expect_err("no prelude means no operators");
    assert!(err.contains('+'), "the refusal names the operator: {err}");
}
