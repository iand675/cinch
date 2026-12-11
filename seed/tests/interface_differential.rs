//! The differential runner for checking against compiled interfaces
//! (design/interface-checking.md section 5). Every build output a program
//! produces (exit status, stdout, stderr, the `.ll`, the checked Core dump,
//! the published interface package and the build manifest) must be
//! byte-identical between two ways of checking its dependencies. Until the
//! importer exists the two ways are both the source path, run cold twice, so
//! any nondeterminism in what the runner compares surfaces before the
//! interface path is measured against it.
//!
//! The remaining tests pin the two properties interface checking relies on:
//! a program's generated names do not depend on its dependencies' bodies,
//! and a diagnostic inside a dependency names the file the same way
//! wherever the package is installed.

use std::path::Path;
use std::process::{Command, Output};

/// A program with lambdas, a local recursive function, a helper module,
/// an instance, deriving and a meta rule.
const PROGRAM: &str = "\
import helper
import text/show

meta rule inject-twice = do
  m <- meta/modules
  insert (compiler/ValueDecl {
    module = module-path \"Main\",
    decl = quote-decls { twice-of: Int -> Int; twice-of n = n + n },
    origin = m.span
  })

data Color
  | Red
  | Green

instance Show_Color: Show Color
  show c = case c of
    Red -> \"red\"
    Green -> \"green\"

add-all: Int -> List Int -> List Int
add-all n xs = map (\\x -> x + n) xs

count-down: Nat -> Nat
count-down n =
  letrec go: Nat -> Nat -> Nat; go = \\k acc -> if k == 0 then acc else go (k - 1) (acc + k)
  in go n 0

main: Int
main = if show Green == \"green\" && count-down 3 == 6
  then twice (\\x -> x + 1) (length (add-all 2 [1, 2, 3]) + twice-of 0)
  else 9
";

const HELPER: &str = "\
module helper

export twice

twice: (Int -> Int) -> Int -> Int
twice f x = f (f x)
";

/// The same helper with lambdas of its own, hoisted before the program's.
const HELPER_WITH_LAMBDAS: &str = "\
module helper

export twice

twice: (Int -> Int) -> Int -> Int
twice f x = (\\y -> f y) ((\\z -> f z) x)
";

/// A program the checker refuses, for comparing diagnostics.
const BROKEN: &str = "\
main: Int
main = if True then \"text\" else 0
";

/// One `cinch` invocation in `dir`, isolated from every cache and from the
/// caller's base override, so each run checks the base from source.
fn cinch(dir: &Path, caches: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(dir)
        .args(args)
        .env_remove("CINCH_BASE")
        .env_remove("CINCH_STDLIB")
        .env("CINCH_BASE_CACHE", "0")
        .env("CINCH_NO_QUERY_CACHE", "1")
        .env("CINCH_SHARED_CACHE", caches.join("shared"))
        .env("CINCH_STORE", caches.join("store"))
        .output()
        .expect("run cinch")
}

/// Everything one cold pass over `entry` produces, labelled for the diff.
fn outputs(dir: &Path, entry: &str) -> Vec<(String, Vec<u8>)> {
    let stem = entry.trim_end_matches(".cinch");
    let mut out = Vec::new();
    let caches = tempfile::tempdir().expect("cache dir");
    let mut record = |label: &str, result: Output| {
        out.push((format!("{label} status"), format!("{:?}", result.status.code()).into_bytes()));
        out.push((format!("{label} stdout"), result.stdout));
        out.push((format!("{label} stderr"), result.stderr));
    };
    for leftover in ["build", "out.ll", "out.core", "bin"] {
        let path = dir.join(leftover);
        if path.is_dir() {
            std::fs::remove_dir_all(&path).unwrap();
        } else if path.exists() {
            std::fs::remove_file(&path).unwrap();
        }
    }
    record("check", cinch(dir, caches.path(), &["check", entry]));
    record("emit-ir", cinch(dir, caches.path(), &["emit-ir", entry, "-o", "out.ll"]));
    record("core emit", cinch(dir, caches.path(), &["core", "emit", entry, "--stage=checked", "-o", "out.core"]));
    record("build", cinch(dir, caches.path(), &["build", entry, "-o", "bin"]));
    for file in [
        "out.ll".to_string(),
        "out.core".to_string(),
        format!("build/{stem}.cpk"),
        format!("build/{stem}.manifest.json"),
    ] {
        out.push((file.clone(), std::fs::read(dir.join(&file)).unwrap_or_default()));
    }
    out
}

/// Two cold passes over `entry` agree byte for byte on every output.
fn assert_reproducible(dir: &Path, entry: &str) {
    let first = outputs(dir, entry);
    let second = outputs(dir, entry);
    for ((label, a), (_, b)) in first.iter().zip(&second) {
        assert!(
            a == b,
            "{label} differs between two cold runs:\n--- first\n{}\n--- second\n{}",
            String::from_utf8_lossy(a),
            String::from_utf8_lossy(b)
        );
    }
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("project dir");
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

#[test]
fn a_program_with_lambdas_instances_and_meta_rules_rebuilds_identically() {
    let dir = project(&[("Main.cinch", PROGRAM), ("helper.cinch", HELPER)]);
    let first = outputs(dir.path(), "Main.cinch");
    let status = &first.iter().find(|(label, _)| label == "build status").unwrap().1;
    assert_eq!(status, b"Some(0)", "the corpus program builds: {first:?}");
    assert_reproducible(dir.path(), "Main.cinch");
}

#[test]
fn a_refused_program_reports_identically() {
    let dir = project(&[("Main.cinch", BROKEN)]);
    assert_reproducible(dir.path(), "Main.cinch");
}

/// Every generated unit name the checked Core dump gives the program's own
/// module, sorted.
fn program_units(dir: &Path) -> Vec<String> {
    let caches = tempfile::tempdir().expect("cache dir");
    let result = cinch(dir, caches.path(), &["core", "emit", "Main.cinch", "--stage=checked", "-o", "out.core"]);
    assert_eq!(result.status.code(), Some(0), "{}", String::from_utf8_lossy(&result.stderr));
    let core = std::fs::read_to_string(dir.join("out.core")).unwrap();
    let mut units: Vec<String> = core
        .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ',' | '[' | ']' | '{' | '}'))
        .filter(|word| word.starts_with("Main."))
        .map(str::to_string)
        .collect();
    units.sort();
    units.dedup();
    units
}

#[test]
fn generated_names_do_not_depend_on_a_dependency_s_body() {
    let plain = project(&[("Main.cinch", PROGRAM), ("helper.cinch", HELPER)]);
    let busy = project(&[("Main.cinch", PROGRAM), ("helper.cinch", HELPER_WITH_LAMBDAS)]);
    let units = program_units(plain.path());
    assert!(
        units.iter().any(|unit| unit.contains(".lam")),
        "the program hoists lambdas of its own: {units:?}"
    );
    assert_eq!(units, program_units(busy.path()));
}

/// A project whose vendored dependency `acme/util` is installed at
/// `install` and fails to check.
fn vendored(install: &str) -> tempfile::TempDir {
    let manifest = format!("{install}/package.toml");
    let module = format!("{install}/text/util.cinch");
    project(&[
        (
            "package.toml",
            "schema = 2\nname = \"demo/app\"\nversion = \"0.1.0\"\n\nmodules = [\n  { path = \"main.cinch\" },\n]\n",
        ),
        ("main.cinch", "module main\n\nimport text/util\n\nmain: Int\nmain = bump 1\n"),
        (
            &manifest,
            "schema = 2\nname = \"acme/util\"\nversion = \"0.1.0\"\n\nmodules = [\n  { path = \"text/util.cinch\" },\n]\n",
        ),
        (&module, "module text/util\n\nexport bump\n\nbump: Int -> Int\nbump x = x + True\n"),
    ])
}

#[test]
fn a_dependency_diagnostic_names_its_package_not_its_install_directory() {
    let report = |install: &str| -> String {
        let dir = vendored(install);
        let caches = tempfile::tempdir().expect("cache dir");
        let result = cinch(dir.path(), caches.path(), &["check", "main.cinch"]);
        assert_ne!(result.status.code(), Some(0));
        String::from_utf8(result.stderr).unwrap()
    };
    let here = report("vendor/acme/util/0.1.0");
    assert!(here.contains("(in acme/util/text/util.cinch)"), "{here}");
    assert_eq!(here, report("vendor/elsewhere"));
}
