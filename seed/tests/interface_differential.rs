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

/// A dependency that uses only what slice 1 imports: signatures, data
/// types and exports.
const UTIL: &str = "\
export bump, Shape, Circle, Square, area

data Shape
  | Circle Int
  | Square Int

bump: Int -> Int
bump x = x + 1

area: Shape -> Int
area s = case s of
  Circle r -> r * r * 3
  Square w -> w * w
";

const UTIL_MANIFEST: &str =
    "schema = 2\nname = \"acme/util\"\nversion = \"0.1.0\"\n\nmodules = [\n  { path = \"text/util.cinch\" },\n]\n";

const APP_MANIFEST: &str =
    "schema = 2\nname = \"demo/app\"\nversion = \"0.1.0\"\n\nmodules = [\n  { path = \"main.cinch\" },\n]\n";

/// A project whose vendored `acme/util` is built once as a package object
/// (`util.o` beside `build/package.cpk` in the package directory).
fn linked(main: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    linked_with(main, UTIL)
}

/// [`linked`] with the dependency's source given.
fn linked_with(main: &str, util: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        ("main.cinch", main),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", util),
    ]);
    let object = build_util(&dir.path().join("vendor/acme/util/0.1.0"), &cinch::core::TargetProfile::native());
    (dir, object)
}

/// Build `acme/util`'s package object (`util.o` and `build/package.cpk`)
/// from its current source, for `profile`.
fn build_util(package: &Path, profile: &cinch::core::TargetProfile) -> std::path::PathBuf {
    let object = package.join("util.o");
    let mut options = cinch::driver::DriverOptions::default();
    options.emit_modules = vec!["text/util".to_string()];
    let code = cinch::driver::driver_with_profile_opts(
        cinch::driver::Mode::EmitObject,
        cinch::driver::StageMode::Refresh,
        &package.join("text/util.cinch"),
        Some(&object),
        profile,
        &options,
    )
    .expect("build the dependency's package object");
    assert_eq!(code, 0);
    object
}

/// `check`, `emit-ir` and `build` of `main.cinch` linking `object`, with
/// its dependencies checked the given way, and what they leave behind.
fn linked_outputs(dir: &Path, object: &Path, checking: &str) -> Vec<(String, Vec<u8>)> {
    let object = object.to_str().unwrap();
    let caches = tempfile::tempdir().expect("cache dir");
    let mut out = Vec::new();
    for leftover in ["build", "out.ll", "bin"] {
        let path = dir.join(leftover);
        if path.is_dir() {
            std::fs::remove_dir_all(&path).unwrap();
        } else if path.exists() {
            std::fs::remove_file(&path).unwrap();
        }
    }
    let flags = ["--package-object", object, "--dependency-checking", checking];
    for (label, args) in [
        ("check", vec!["check", "main.cinch"]),
        ("emit-ir", vec!["emit-ir", "main.cinch", "-o", "out.ll"]),
        ("build", vec!["build", "main.cinch", "-o", "bin"]),
    ] {
        let args: Vec<&str> = args.into_iter().chain(flags).collect();
        let result = cinch(dir, caches.path(), &args);
        out.push((format!("{label} status"), format!("{:?}", result.status.code()).into_bytes()));
        out.push((format!("{label} stdout"), result.stdout));
        out.push((format!("{label} stderr"), result.stderr));
    }
    for file in ["out.ll", "build/main.cpk"] {
        out.push((file.to_string(), std::fs::read(dir.join(file)).unwrap_or_default()));
    }
    // The build manifest, without its optimiser reports. Checked from
    // source, the dependency's checked bodies stay in the program and the
    // simplifier, specializer, stack analysis and trust recheck visit them
    // before the package boundary prunes them; checked from its interface
    // the program holds only the package's templates. The emitted IR and
    // every published interface are identical; the reports converge when
    // the dependency's bodies come from its artifact (slices 3 and 6).
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("build/main.manifest.json")).unwrap_or_default()).unwrap_or_default();
    if let Some(fields) = manifest.as_object_mut() {
        for report in ["simplifier", "specialization", "stack", "trust"] {
            fields.remove(report);
        }
    }
    out.push(("build/main.manifest.json".to_string(), serde_json::to_vec(&manifest).unwrap()));
    let run = Command::new(dir.join("bin")).output();
    out.push(("run status".to_string(), format!("{:?}", run.ok().and_then(|r| r.status.code())).into_bytes()));
    out
}

/// Every path at which two JSON documents differ, with both values.
fn json_differences(a: &serde_json::Value, b: &serde_json::Value, path: &str, out: &mut Vec<String>) {
    use serde_json::Value;
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for key in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                match (x.get(key), y.get(key)) {
                    (Some(u), Some(v)) => json_differences(u, v, &format!("{path}/{key}"), out),
                    (u, v) => out.push(format!("{path}/{key}: {u:?} | {v:?}")),
                }
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (u, v)) in x.iter().zip(y).enumerate() {
                json_differences(u, v, &format!("{path}[{i}]"), out);
            }
        }
        _ if a != b => out.push(format!("{path}: {} | {}", a, b)),
        _ => {}
    }
}

fn assert_same(source: &[(String, Vec<u8>)], interface: &[(String, Vec<u8>)]) {
    for ((label, a), (_, b)) in source.iter().zip(interface) {
        if a != b && label.ends_with(".json") {
            if let (Ok(x), Ok(y)) = (serde_json::from_slice(a), serde_json::from_slice(b)) {
                let mut differences = Vec::new();
                json_differences(&x, &y, "", &mut differences);
                panic!("{label} differs (source | interface):\n{}", differences.join("\n"));
            }
        }
        if a != b && label.ends_with(".cpk") {
            // Name the module whose document differs, not the packed bytes.
            let documents = |bytes: &[u8]| {
                let file = tempfile::NamedTempFile::new().unwrap();
                std::fs::write(file.path(), bytes).unwrap();
                cinch::interface::read_package(file.path()).expect("read package").into_iter().map(|(iface, _)| (iface.module.clone(), iface.to_json())).collect::<Vec<_>>()
            };
            let (left, right) = (documents(a), documents(b));
            let names = |side: &[(String, String)]| side.iter().map(|(m, _)| m.clone()).collect::<std::collections::BTreeSet<_>>();
            assert_eq!(names(&left), names(&right), "{label}: the packages publish different modules");
            let (left, right): (Vec<String>, Vec<String>) = (left.into_iter().map(|d| d.1).collect(), right.into_iter().map(|d| d.1).collect());
            for (a, b) in left.iter().zip(&right) {
                assert!(a == b, "{label}: a module's interface differs:\n--- source\n{a}\n--- interface\n{b}");
            }
            if let Some(keep) = std::env::var_os("CINCH_DIFFERENTIAL_KEEP") {
                let keep = std::path::PathBuf::from(keep);
                std::fs::write(keep.join("source.cpk"), a).unwrap();
                std::fs::write(keep.join("interface.cpk"), b).unwrap();
            }
        }
        assert!(
            a == b,
            "{label} differs between checking the dependency from source and from its interface:\n--- source\n{}\n--- interface\n{}",
            String::from_utf8_lossy(a),
            String::from_utf8_lossy(b)
        );
    }
}

#[test]
fn a_vendored_dependency_checks_identically_from_its_interface() {
    let (dir, object) = linked("module main\n\nimport text/util\n\nmain: Int\nmain = bump (area (Square 2))\n");
    let source = linked_outputs(dir.path(), &object, "source");
    let status = &source.iter().find(|(label, _)| label == "build status").unwrap().1;
    assert_eq!(status, b"Some(0)", "the program builds against the package: {source:?}");
    assert_same(&source, &linked_outputs(dir.path(), &object, "interface"));
}

#[test]
fn a_program_error_against_a_vendored_interface_reports_identically() {
    let (dir, object) = linked("module main\n\nimport text/util\n\nmain: Int\nmain = area (Circle True)\n");
    let source = linked_outputs(dir.path(), &object, "source");
    let status = &source.iter().find(|(label, _)| label == "check status").unwrap().1;
    assert_ne!(status, b"Some(0)", "the program is refused: {source:?}");
    assert_same(&source, &linked_outputs(dir.path(), &object, "interface"));
}

#[test]
fn interface_checking_never_reads_the_dependency_s_source() {
    let (dir, object) = linked("module main\n\nimport text/util\n\nmain: Int\nmain = bump (area (Square 2))\n");
    // The package's source is gone once its artifact is built: the source
    // path cannot load it, the interface path never opens it.
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let caches = tempfile::tempdir().expect("cache dir");
    let run = |command: &str, checking: &str| {
        let mut args = vec![command, "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", checking];
        if command == "build" {
            args.extend(["-o", "bin"]);
        }
        cinch(dir.path(), caches.path(), &args)
    };
    assert_ne!(run("check", "source").status.code(), Some(0));
    for command in ["check", "build"] {
        let interface = run(command, "interface");
        assert_eq!(interface.status.code(), Some(0), "{command}: {}", String::from_utf8_lossy(&interface.stderr));
    }
    let program = Command::new(dir.path().join("bin")).output().expect("run the program");
    assert_eq!(program.status.code(), Some(5), "main is bump (area (Square 2))");
}

#[test]
fn a_contract_the_importer_cannot_validate_is_refused_naming_the_value() {
    // A named evidence context: its contract has no resolved scheme yet.
    let util = format!("{UTIL}\npick: forall b. (ne: Nonempty b) => b -> b\npick x = x\n").replace("export bump,", "export pick, bump,");
    let (dir, object) = linked_with("module main\n\nimport text/util\n\nmain: Int\nmain = bump 1\n", &util);
    let caches = tempfile::tempdir().expect("cache dir");
    let result = cinch(dir.path(), caches.path(), &["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"]);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_ne!(result.status.code(), Some(0));
    assert!(stderr.contains("text/util.pick") && stderr.contains("no resolved scheme"), "{stderr}");
}

/// What the build of `Main` in `scope` records that it depends on in
/// `helper` (its build manifest's row), with the given helper source.
fn helper_edge(scope: &str, helper: &str) -> String {
    let dir = project(&[("Main.cinch", "import helper\n\nmain: Int\nmain = twice (\\x -> x + 1) 0\n"), ("helper.cinch", helper)]);
    let caches = tempfile::tempdir().expect("cache dir");
    let result = cinch(dir.path(), caches.path(), &["build", "Main.cinch", "-o", "bin", "--lowering-scope", scope]);
    assert_eq!(result.status.code(), Some(0), "{}", String::from_utf8_lossy(&result.stderr));
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("build/Main.manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["lowering_scope"], scope);
    let row = manifest["lowered_against"].as_array().unwrap().iter().find(|row| row["module"] == "helper").expect("a row for helper");
    format!("{}+{}", row["iface_hash"], row.get("body_hash").map_or(String::new(), ToString::to_string))
}

/// The same contract as [`HELPER`] with a different body.
const HELPER_REWRITTEN: &str = "\
module helper

export twice

twice: (Int -> Int) -> Int -> Int
twice f x = let y = f x in f y
";

/// Whether a body-only edit to `helper` changes what the build records.
fn body_edit_moves_the_edge(scope: &str) -> bool {
    helper_edge(scope, HELPER) != helper_edge(scope, HELPER_REWRITTEN)
}

#[test]
fn a_local_scope_build_cuts_off_at_a_dependency_s_contract() {
    assert!(!body_edit_moves_the_edge("local"));
}

#[test]
fn a_module_scope_build_cuts_off_at_a_dependency_s_contract() {
    assert!(!body_edit_moves_the_edge("module"));
    let extended = format!("{}\nthrice: Int\nthrice = 3\n", HELPER.replace("export twice", "export twice, thrice"));
    assert_ne!(helper_edge("module", HELPER), helper_edge("module", &extended), "a contract edit still moves the edge");
}

#[test]
fn a_whole_program_build_records_a_dependency_s_bodies() {
    assert!(body_edit_moves_the_edge("whole"));
}

/// `cinch` in `dir` checking its dependencies from their interfaces, with
/// the query cache on and reporting, and the given extra environment.
fn interface_build(dir: &Path, caches: &Path, object: &Path, env: &[(&str, &Path)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cinch"));
    command
        .current_dir(dir)
        .args(["build", "main.cinch", "-o", "bin", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
        .env_remove("CINCH_BASE")
        .env_remove("CINCH_STDLIB")
        .env_remove("CINCH_NO_QUERY_CACHE")
        .env("CINCH_BASE_CACHE", "0")
        .env("CINCH_DEBUG_QUERY_CACHE", "1")
        .env("CINCH_SHARED_CACHE", caches.join("shared"))
        .env("CINCH_STORE", caches.join("store"));
    for (name, value) in env {
        command.env(name, value);
    }
    command.output().expect("run cinch")
}

#[test]
fn a_body_only_dependency_edit_invalidates_a_cached_whole_program_build() {
    let (dir, object) = linked("module main\n\nimport text/util\n\nmain: Int\nmain = bump (area (Square 2))\n");
    let caches = tempfile::tempdir().expect("cache dir");
    let first = interface_build(dir.path(), caches.path(), &object, &[]);
    assert_eq!(first.status.code(), Some(0), "{}", String::from_utf8_lossy(&first.stderr));
    let again = interface_build(dir.path(), caches.path(), &object, &[]);
    assert!(String::from_utf8_lossy(&again.stderr).contains("query-cache hit"), "an unchanged build is cached: {}", String::from_utf8_lossy(&again.stderr));
    // Same contract, different body: `bump` adds two.
    let package = dir.path().join("vendor/acme/util/0.1.0");
    std::fs::write(package.join("text/util.cinch"), UTIL.replace("bump x = x + 1", "bump x = x + 2")).unwrap();
    build_util(&package, &cinch::core::TargetProfile::native());
    let after = interface_build(dir.path(), caches.path(), &object, &[]);
    let stderr = String::from_utf8_lossy(&after.stderr);
    assert_eq!(after.status.code(), Some(0), "{stderr}");
    assert!(!stderr.contains("query-cache hit"), "a body-only edit to a linked package invalidates the cached build: {stderr}");
    let program = Command::new(dir.path().join("bin")).output().expect("run the program");
    assert_eq!(program.status.code(), Some(6), "the rebuilt program runs the new body");
}

#[test]
fn a_package_built_for_another_profile_is_refused() {
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        ("main.cinch", "module main\n\nimport text/util\n\nmain: Int\nmain = bump 1\n"),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", UTIL),
    ]);
    let mut other = cinch::core::TargetProfile::native();
    other.name = format!("{}-other", other.name);
    let object = build_util(&dir.path().join("vendor/acme/util/0.1.0"), &other);
    let caches = tempfile::tempdir().expect("cache dir");
    let result = interface_build(dir.path(), caches.path(), &object, &[]);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_ne!(result.status.code(), Some(0));
    assert!(stderr.contains("cannot check against this package") && stderr.contains("another target profile"), "{stderr}");
}

#[test]
fn a_package_checked_against_another_base_contract_is_refused() {
    let (dir, object) = linked("module main\n\nimport text/util\n\nmain: Int\nmain = bump 1\n");
    // This build's base differs from the one the package was checked
    // against: `data/int` exports one more value.
    let base = tempfile::tempdir().expect("base copy");
    let prelude = Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude");
    let copied = Command::new("cp").arg("-R").arg(format!("{}/.", prelude.display())).arg(base.path()).status().expect("copy the base");
    assert!(copied.success());
    let int = base.path().join("data/int.cinch");
    let source = std::fs::read_to_string(&int).unwrap();
    std::fs::write(&int, format!("{source}\nexport probe-extra\n\nprobe-extra: Int\nprobe-extra = 0\n")).unwrap();
    let caches = tempfile::tempdir().expect("cache dir");
    let result = interface_build(dir.path(), caches.path(), &object, &[("CINCH_BASE", base.path()), ("CINCH_STDLIB", base.path())]);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_ne!(result.status.code(), Some(0));
    assert!(stderr.contains("its package was checked against") && stderr.contains("rebuild the package"), "{stderr}");
}
