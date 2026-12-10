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

const LIB_MANIFEST: &str = r#"{
  "schema": 2,
  "name": "acme/lib",
  "version": "0.1.0",
  "modules": [
    { "name": "Api", "path": "Api.cinch" },
    { "name": "Internal", "path": "Internal.cinch", "exposed": false }
  ],
  "order": ["Api", "Internal"]
}"#;

fn library(dir: &Path) {
    write(dir, &[
        (
            "vendor/acme/lib/0.1.0/.cinchpkg",
            LIB_MANIFEST,
        ),
        (
            "vendor/acme/lib/0.1.0/Api.cinch",
            "export greeting\n\ngreeting: Int\ngreeting = 7\n",
        ),
        (
            "vendor/acme/lib/0.1.0/Internal.cinch",
            "secret: Int\nsecret = 8\n",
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
            "import Api\n\nmain: Int\nmain = greeting - 7\n",
        )],
    );
    check(&dir, "Main.cinch").expect("an exposed module imports");

    write(
        &dir,
        &[(
            "Main2.cinch",
            "import Internal\n\nmain: Int\nmain = secret - 8\n",
        )],
    );
    let err = check(&dir, "Main2.cinch").expect_err("an internal module is refused");
    assert!(
        err.contains("is not exposed"),
        "the refusal names the exposure rule: {err}"
    );
    assert!(err.contains("acme/lib"), "and the package: {err}");
}

const PRELUDE_MANIFEST: &str = r#"{
  "schema": 2,
  "name": "acme/app",
  "version": "0.1.0",
  "prelude": "Acme.Prelude",
  "modules": [
    { "name": "Acme.Prelude", "path": "Acme.Prelude.cinch" },
    { "name": "Main", "path": "Main.cinch" }
  ],
  "order": ["Acme.Prelude", "Main"]
}"#;

#[test]
fn a_packages_prelude_is_an_implicit_import() {
    let dir = scratch("pkg-prelude");
    write(
        &dir,
        &[
            (".cinchpkg", PRELUDE_MANIFEST),
            (
                "Acme.Prelude.cinch",
                "import prelude\nexport module prelude\n\nexport helper\n\nhelper: Int -> Int\nhelper n = n + 1\n",
            ),
            (
                "Main.cinch",
                "\nmain: Int\nmain = helper 41 - 42\n",
            ),
        ],
    );
    check(&dir, "Main.cinch").expect("the injected prelude supplies helper and the operators");
}

#[test]
fn an_undeclared_prelude_is_refused_at_load() {
    let dir = scratch("pkg-bad-prelude");
    let manifest = PRELUDE_MANIFEST.replace(
        "\"prelude\": \"Acme.Prelude\"",
        "\"prelude\": \"Nope.Missing\"",
    );
    write(
        &dir,
        &[
            (".cinchpkg", manifest.as_str()),
            (
                "Acme.Prelude.cinch",
                "import prelude\nexport module prelude\n",
            ),
            (
                "Main.cinch",
                "\nmain: Int\nmain = 0\n",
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
            ("A.cinch", "x: Int\nx = 5\n"),
            (
                "B.cinch",
                "import A\nexport module a\n",
            ),
            (
                "Main.cinch",
                "import A\nimport B\n\nmain: Int\nmain = x - 5\n",
            ),
        ],
    );
    check(&dir, "Main.cinch").expect("re-export plus direct import is one name");

    write(
        &dir,
        &[("C.cinch", "x: Int\nx = 9\n")],
    );
    write(
        &dir,
        &[(
            "Main2.cinch",
            "import A\nimport C\n\nmain: Int\nmain = x\n",
        )],
    );
    let err = check(&dir, "Main2.cinch").expect_err("two declarations under one name collide");
    assert!(
        err.contains("is imported from both A and C"),
        "the plain two-module message keeps its shape: {err}"
    );
}

fn none_manifest(module: &str, path: &str) -> String {
    format!(
        r#"{{
  "schema": 2,
  "name": "acme/bare",
  "version": "0.1.0",
  "prelude": "none",
  "modules": [ {{ "name": "{module}", "path": "{path}" }} ],
  "order": ["{module}"]
}}"#
    )
}

#[test]
fn prelude_none_leaves_the_preregistered_types_and_nothing_else() {
    let dir = scratch("pkg-no-prelude-bare");
    write(
        &dir,
        &[
            (".cinchpkg", none_manifest("Bare", "Bare.cinch").as_str()),
            (
                "Bare.cinch",
                "\nanswer: Int\nanswer = 42\n",
            ),
        ],
    );
    check(&dir, "Bare.cinch").expect("a signature and a literal need nothing injected");

    let math = scratch("pkg-no-prelude-math");
    write(
        &math,
        &[
            (".cinchpkg", none_manifest("Math", "Math.cinch").as_str()),
            (
                "Math.cinch",
                "\ntotal: Int\ntotal = 1 + 2\n",
            ),
        ],
    );
    let err = check(&math, "Math.cinch").expect_err("no prelude means no operators");
    assert!(err.contains('+'), "the refusal names the operator: {err}");
}
