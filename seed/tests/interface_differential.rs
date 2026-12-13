//! The differential runner for checking against compiled interfaces
//! (design/interface-checking.md section 5). Every build output a program
//! produces (exit status, stdout, stderr, the `.ll`, the checked Core dump,
//! the published interface package and the build manifest) must be
//! byte-identical between source and interface checking at local and
//! module scope. Cold source-only runs check determinism separately.
//!
//! The remaining tests pin the two properties interface checking relies on:
//! a program's generated names do not depend on its dependencies' bodies,
//! and a diagnostic inside a dependency names the file the same way
//! wherever the package is installed.

mod common;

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

/// Each comparison arm owns a fresh cache. Never reuse a consumer build.
fn isolated_command(dir: &Path, caches: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cinch"));
    cmd.current_dir(dir)
        .env_remove("CINCH_BASE")
        .env_remove("CINCH_STDLIB")
        .env_remove("CINCH_BASE_CACHE")
        .env("CINCH_NO_QUERY_CACHE", "1")
        .env("CINCH_SHARED_CACHE", caches.join("shared"))
        .env("CINCH_STORE", caches.join("store"));
    cmd
}

/// Cold runs also check the base from source on every invocation.
fn cinch(dir: &Path, caches: &Path, args: &[&str]) -> Output {
    isolated_command(dir, caches).env("CINCH_BASE_CACHE", "0").args(args).output().expect("run cinch")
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

/// `check`, `emit-ir` and `build` of `main.cinch` linking `object` at the
/// given lowering scope, with its dependencies checked the given way, and
/// what they leave behind.
///
/// At `module` scope the package's exports are opaque in both ways of
/// checking, so everything is compared: the emitted IR, the published
/// interfaces, the whole build manifest and behaviour. At `whole` scope a
/// dependency checked from source has its bodies simplified, inlined and
/// specialised into the program, while checked from its interface the
/// program holds only the package's templates: there the IR and the
/// manifest's optimiser reports differ until slice 6 carries every body
/// as a template, and only what the program checks, publishes and does
/// is compared.
fn linked_outputs(dir: &Path, object: &Path, checking: &str, scope: &str) -> Vec<(String, Vec<u8>)> {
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
    let whole = scope == "whole";
    let flags = ["--package-object", object, "--dependency-checking", checking, "--lowering-scope", scope];
    for (label, args) in [
        ("check", vec!["check", "main.cinch"]),
        ("emit-ir", vec!["emit-ir", "main.cinch", "-o", "out.ll"]),
        ("build", vec!["build", "main.cinch", "-o", "bin"]),
    ] {
        // Reuse check's base for emit-ir and build, never across arms.
        let result = isolated_command(dir, caches.path()).args(args).args(flags).output().expect("run cinch");
        out.push((format!("{label} status"), format!("{:?}", result.status.code()).into_bytes()));
        out.push((format!("{label} stdout"), result.stdout));
        out.push((format!("{label} stderr"), result.stderr));
    }
    let files: &[&str] = if whole { &["build/main.cpk"] } else { &["out.ll", "build/main.cpk"] };
    for file in files {
        out.push((file.to_string(), std::fs::read(dir.join(file)).unwrap_or_default()));
    }
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("build/main.manifest.json")).unwrap_or_default()).unwrap_or_default();
    if let Some(fields) = manifest.as_object_mut().filter(|_| whole) {
        for report in ["simplifier", "specialization", "stack", "trust", "inlining"] {
            fields.remove(report);
        }
    }
    out.push(("build/main.manifest.json".to_string(), serde_json::to_vec(&manifest).unwrap()));
    let run = Command::new(dir.join("bin")).output();
    out.push(("run status".to_string(), format!("{:?}", run.ok().and_then(|r| r.status.code())).into_bytes()));
    out
}

/// The program at `module` scope checks, lowers and runs identically with
/// its dependency checked from source and from its interface.
fn assert_same_at_module_scope(dir: &Path, object: &Path) {
    assert_same(&linked_outputs(dir, object, "source", "module"), &linked_outputs(dir, object, "interface", "module"));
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
    // A command that succeeds one way and fails the other is reported
    // with what each run said.
    assert_eq!(source.len(), interface.len(), "different sets of outputs");
    for ((label, a), (other, b)) in source.iter().zip(interface) {
        assert_eq!(label, other, "different outputs compared");
        if let Some(command) = label.strip_suffix(" status").filter(|_| a != b) {
            let stderr = |side: &[(String, Vec<u8>)]| side.iter().find(|(l, _)| *l == format!("{command} stderr")).map(|(_, s)| String::from_utf8_lossy(s).into_owned()).unwrap_or_default();
            panic!("{command} exits {} from source and {} from the interface\n--- source stderr\n{}\n--- interface stderr\n{}",
                String::from_utf8_lossy(a), String::from_utf8_lossy(b), stderr(source), stderr(interface));
        }
    }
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
            if let Some(keep) = std::env::var_os("CINCH_DIFFERENTIAL_KEEP") {
                let keep = std::path::PathBuf::from(keep);
                std::fs::write(keep.join("source.cpk"), a).unwrap();
                std::fs::write(keep.join("interface.cpk"), b).unwrap();
            }
            for ((module, x), (other, y)) in left.iter().zip(&right) {
                assert_eq!(module, other, "{label}: different module order");
                if x != y {
                    let mut differences = Vec::new();
                    json_differences(&serde_json::from_str(x).unwrap(), &serde_json::from_str(y).unwrap(), "", &mut differences);
                    panic!("{label}: {module} differs (source | interface):\n{}", differences.join("\n"));
                }
            }
            panic!("{label}: packed bytes differ but module documents match");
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
    let source = linked_outputs(dir.path(), &object, "source", "whole");
    let status = &source.iter().find(|(label, _)| label == "build status").unwrap().1;
    assert_eq!(status, b"Some(0)", "the program builds against the package: {source:?}");
    assert_same(&source, &linked_outputs(dir.path(), &object, "interface", "whole"));
    assert_same_at_module_scope(dir.path(), &object);
}

#[test]
fn a_program_error_against_a_vendored_interface_reports_identically() {
    let (dir, object) = linked("module main\n\nimport text/util\n\nmain: Int\nmain = area (Circle True)\n");
    let source = linked_outputs(dir.path(), &object, "source", "whole");
    let status = &source.iter().find(|(label, _)| label == "check status").unwrap().1;
    assert_ne!(status, b"Some(0)", "the program is refused: {source:?}");
    assert_same(&source, &linked_outputs(dir.path(), &object, "interface", "whole"));
    assert_same_at_module_scope(dir.path(), &object);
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
fn verified_primitive_checks_and_links_from_the_package() {
    let (dir, object) = linked_with("\
module main
import text/util
main: Int
main = if mask 42 == 42 then 42 else 1
", "\
export mask
prim mask: U64 -> U64
  llvm {
    %r = and i64 %0, 255
    ret i64 %r
  } justify verify
");
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    let stderr = &actual.iter().find(|(k, _)| k == "build stderr").unwrap().1;
    assert_eq!(actual.iter().find(|(k, _)| k == "run status").unwrap().1, b"Some(42)", "{}", String::from_utf8_lossy(stderr));
}

#[test]
fn an_assumed_proof_does_not_supply_a_seal() {
    let (dir, object) = linked_with("module main\nimport text/util\nmain: Int\nmain = bump 1\n",
        &format!("{UTIL}\naxiom not-a-lemma: (x: Nat) -> x == 0\n"));
    let cache = tempfile::tempdir().unwrap();
    let refused = cinch(dir.path(), cache.path(), &["check", "main.cinch", "--package-object",
        object.to_str().unwrap(), "--dependency-checking", "interface"]);
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success());
    assert!(stderr.contains("not-a-lemma") && stderr.contains("not sealed"), "{stderr}");
}

#[test]
fn a_sealed_lemma_checks_without_the_defining_source() {
    let (dir, object) = linked_with("\
module main
import text/util

proof use-same: (n: Nat) -> n == n
use-same n = same n
main: Int
main = 42
", "\
export same
proof same: (n: Nat) -> n == n
same n = by simp
");
    let package = object.parent().unwrap().join("build/package.cpk");
    let iface = cinch::interface::read_package(&package).unwrap().into_iter()
        .find(|(i, _)| i.module == "text/util").unwrap().0;
    let proof = iface.sealed.iter().find(|f| f.name == "text/util.same").unwrap();
    assert!(proof.sealed);
    let mut stale = iface.clone();
    stale.sealed.iter_mut().find(|f| f.name == proof.name).unwrap().receipt.tier = "assumed".into();
    assert!(cinch::interface::Iface::from_json(&stale.to_json()).unwrap_err().to_string().contains("receipt hash"));
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let checked = cinch(dir.path(), cache.path(), &["check", "main.cinch", "--package-object",
        object.to_str().unwrap(), "--dependency-checking", "interface"]);
    assert!(checked.status.success(), "{}", String::from_utf8_lossy(&checked.stderr));
}

#[test]
fn transparent_equations_keep_clause_order_and_definition_site() {
    let util = "\
export choose

spec local-flag: Bool
local-flag = True

spec choose: Bool -> Bool
choose True = local-flag
choose _ = False
";
    let main = "\
module main
import text/util (choose)

local-flag: Bool
local-flag = False

proof chosen: choose True == True
chosen = by simp

main: Int
main = 42
";
    let (dir, object) = linked_with(main, util);
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    let stderr = &actual.iter().find(|(k, _)| k == "build stderr").unwrap().1;
    assert_eq!(actual.iter().find(|(k, _)| k == "run status").unwrap().1, b"Some(42)", "{}", String::from_utf8_lossy(stderr));

    std::fs::write(dir.path().join("main.cinch"), main.replace("choose True == True", "choose True == False")).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let refused = cinch(dir.path(), cache.path(), &["check", "main.cinch", "--package-object",
        object.to_str().unwrap(), "--dependency-checking", "interface"]);
    assert!(!refused.status.success(), "changing the claim must fail");
}

const OPEN_EVENTS: &str = "\
open data Event (scope = world) | Click Int
extend Event | Close
open data Status (scope = package) | Ready
extend Status | Done

export Event, Click, Close, Status, Ready, Done, observe
observe: Event -> Int
observe e = case e of
  Click n -> n
  Close -> 3
  _ -> 7
";

#[test]
fn imported_open_variants_are_sealed_with_the_consumers_extensions() {
    let (dir, object) = linked_with("\
module main
import text/util
extend Event | Another Int

main: Int
main = observe (Click 32) + observe Close + observe (Another 0)
", OPEN_EVENTS);
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    let stderr = &actual.iter().find(|(k, _)| k == "build stderr").unwrap().1;
    assert_eq!(actual.iter().find(|(k, _)| k == "run status").unwrap().1, b"Some(42)", "{}", String::from_utf8_lossy(stderr));

    std::fs::write(dir.path().join("main.cinch"),
        "module main\nimport text/util\nextend Status | Invalid\nmain: Int\nmain = 0\n").unwrap();
    let cache = tempfile::tempdir().unwrap();
    let refused = cinch(dir.path(), cache.path(), &["check", "main.cinch", "--package-object",
        object.to_str().unwrap(), "--dependency-checking", "interface"]);
    assert!(!refused.status.success());
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(stderr.contains("E-OPEN-SEALED-PACKAGE") && stderr.contains("Status"), "{stderr}");
}

const FAMILIES: &str = "\
export Pick, Storage, bump

type family Pick (a: Type): Type {
  Pick Int = Int;
  Pick a = Bool
}

type family Storage a: Type
type instance Storage Bool = Int

bump: Int -> Int
bump x = x + 1
";

#[test]
fn family_equations_reduce_in_order_without_dependency_source() {
    let (dir, object) = linked_with("\
module main
import text/util

type instance Storage Int = Bool

flag: Storage Int
flag = True

value: Storage Bool
value = 41

choose: Pick Bool -> Pick Int
choose b = if b then bump value else 0

main: Int
main = choose flag
", FAMILIES);
    let scopes = ["local", "module", "whole"];
    let source = scopes.map(|scope| linked_outputs(dir.path(), &object, "source", scope));
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    for (scope, expected) in scopes.into_iter().zip(source) {
        let output = |label| &expected.iter().find(|(name, _)| name == label).unwrap().1;
        assert_eq!(output("run status"), b"Some(42)", "{scope}: {}", String::from_utf8_lossy(output("build stderr")));
        if scope != "whole" { assert!(!output("out.ll").is_empty()); }
        assert_same(&expected, &linked_outputs(dir.path(), &object, "interface", scope));
    }
}

#[test]
fn family_equations_but_not_their_positions_change_the_contract() {
    let contract = |source: &str| {
        // No object or linker needed to inspect the contract.
        let source = format!("module helper\n{source}");
        let ifaces = common::source_frontend::check_source_interfaces(&source, "helper.cinch").unwrap();
        ifaces.iter().find(|iface| iface.module == "helper").unwrap().iface_hash()
    };
    let original = contract(FAMILIES);
    assert_eq!(original, contract(&format!("\n\n{FAMILIES}")));
    assert_ne!(original, contract(&FAMILIES.replace("Pick a = Bool", "Pick a = Int")));
    assert_ne!(original, contract(&FAMILIES.replace("Storage Bool = Int", "Storage Bool = Bool")));
}

#[test]
fn family_overlap_with_an_imported_equation_is_refused() {
    let (dir, object) = linked_with("\
module main
import text/util

type instance Storage Bool = Bool

main: Int
main = 0
", FAMILIES);
    let caches = tempfile::tempdir().unwrap();
    let check = |mode| cinch(dir.path(), caches.path(), &[
        "check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", mode,
    ]);
    let source = check("source");
    assert!(!source.status.success());
    let message = String::from_utf8_lossy(&source.stderr);
    assert!(message.contains("overlap") && message.contains("Storage"), "{message}");
    let interface = check("interface");
    assert_eq!(interface.status, source.status);
    assert_eq!(String::from_utf8_lossy(&interface.stderr), message);
}

#[test]
fn family_layout_projection_specializes_without_source() {
    let (dir, object) = linked_with("\
module main
import text/util

row: Row Int
row = Row 42

main: Int
main = project row
", "\
export Row, Field, project

type family Field a: Type {
  Field Int = Int;
  Field a = Bool
}

data Row a = { cell: Field a }

project: forall a. Row a -> Field a
project row = row.cell
");
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    assert_eq!(actual.iter().find(|(key, _)| key == "run status").unwrap().1, b"Some(42)");
}

#[test]
fn a_contract_the_importer_cannot_validate_is_refused_naming_the_value() {
    // A proposition-typed value: its contract has no resolved scheme yet
    // (slice 4).
    let util = format!("{UTIL}\nflip-flip: (b: Bool) -> (not (not b)) == b\nflip-flip b = not-not b\n").replace("export bump,", "export flip-flip, bump,");
    let (dir, object) = linked_with("module main\n\nimport text/util\n\nmain: Int\nmain = bump 1\n", &util);
    let caches = tempfile::tempdir().expect("cache dir");
    let result = cinch(dir.path(), caches.path(), &["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"]);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_ne!(result.status.code(), Some(0));
    assert!(stderr.contains("text/util.flip-flip") && stderr.contains("no resolved scheme"), "{stderr}");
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
    let note = String::from_utf8_lossy(&again.stderr);
    assert!(again.status.success() && note.contains("query-cache hit") && !note.contains("ir-only"),
        "the first unchanged rebuild should not relink: {note}");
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

/// A dependency with a class (a method with a default), an anonymous and a
/// named instance, a derived instance and a value taking named evidence.
const UTIL_CLASSES: &str = "\
export Pretty, pretty, pretty-twice, Shape, Circle, Square, Colour, Red, Blue, area, Loud, total, loudest, pick, pick3

data Shape
  | Circle Int
  | Square Int

data Colour
  | Red
  | Blue
  deriving (Eq)

signature Pretty a
  pretty: a -> Int
  pretty-twice: a -> Int
  pretty-twice x = case pretty x of
    0 -> 0
    n -> n + pretty x

instance Pretty Shape
  pretty s = area s

instance Loud: Pretty Int
  pretty n = n * 10

area: Shape -> Int
area s = case s of
  Circle r -> r * r * 3
  Square w -> w * w

total: forall a. (p: Pretty a) => a -> Int
total x = pretty-twice x + 1

loudest: Int -> Int
loudest n = total n

pick: forall b. (ne: Nonempty b) => b -> b
pick x = x

pick3: forall a b c. a -> b -> c -> a
pick3 x y z = x
";

/// A program that uses the dependency's class through its own instance
/// (taking the imported default), the imported instances and the derived
/// equality.
const MAIN_CLASSES: &str = "\
module main

import text/util

data Point
  | Point Int Int

instance Pretty Point
  pretty p = case p of
    Point x y -> x + y

main: Int
main = if Red == Blue then 0 else pretty (Square 2) + pretty-twice (Point 1 2) + loudest 1
";

#[test]
fn classes_and_instances_check_identically_from_their_interface() {
    let (dir, object) = linked_with(MAIN_CLASSES, UTIL_CLASSES);
    let source = linked_outputs(dir.path(), &object, "source", "whole");
    let status = &source.iter().find(|(label, _)| label == "build status").unwrap().1;
    assert_eq!(status, b"Some(0)", "the program builds against the package: {source:?}");
    assert_same(&source, &linked_outputs(dir.path(), &object, "interface", "whole"));
    assert_same_at_module_scope(dir.path(), &object);
}

#[test]
fn a_missing_method_against_an_imported_class_reports_identically() {
    let main = MAIN_CLASSES.replace("instance Pretty Point\n  pretty p = case p of\n    Point x y -> x + y\n", "instance Pretty Point\n");
    let (dir, object) = linked_with(&main, UTIL_CLASSES);
    let source = linked_outputs(dir.path(), &object, "source", "whole");
    let status = &source.iter().find(|(label, _)| label == "check status").unwrap().1;
    assert_ne!(status, b"Some(0)", "the instance is refused: {source:?}");
    assert_same(&source, &linked_outputs(dir.path(), &object, "interface", "whole"));
    assert_same_at_module_scope(dir.path(), &object);
}

#[test]
fn an_instance_overlapping_an_imported_one_reports_identically() {
    let main = MAIN_CLASSES.replace("instance Pretty Point", "instance Pretty Shape\n  pretty s = 0\n\ninstance Pretty Point");
    let (dir, object) = linked_with(&main, UTIL_CLASSES);
    let source = linked_outputs(dir.path(), &object, "source", "whole");
    let status = &source.iter().find(|(label, _)| label == "check status").unwrap().1;
    assert_ne!(status, b"Some(0)", "the overlap is refused: {source:?}");
    assert_same(&source, &linked_outputs(dir.path(), &object, "interface", "whole"));
    assert_same_at_module_scope(dir.path(), &object);
}

/// A program calling the dependency's polymorphic functions through the
/// templates the package carries (`pick3`, `pick` with its named
/// `Nonempty` evidence), and `loudest`, which calls the class-polymorphic
/// `total` inside the package.
const MAIN_POLYMORPHIC: &str = "\
module main

import text/util

data Point
  | Point Int Int

instance Pretty Point
  pretty p = case p of
    Point x y -> x + y

main: Int
main = pick (pick3 7 (Square 1) Red + loudest 1)
";

#[test]
fn a_class_polymorphic_dependency_function_runs_identically_from_its_interface() {
    let (dir, object) = linked_with(MAIN_POLYMORPHIC, UTIL_CLASSES);
    let source = linked_outputs(dir.path(), &object, "source", "whole");
    let interface = linked_outputs(dir.path(), &object, "interface", "whole");
    // Checked from source the program copies `pick` and `pick3` itself
    // and may inline them; checked from the interface it copies them from
    // their templates. What the program checks and does is the same.
    let behaviour = |outputs: &[(String, Vec<u8>)]| -> Vec<(String, Vec<u8>)> {
        outputs.iter()
            .filter(|(label, _)| matches!(label.as_str(), "check status" | "check stdout" | "check stderr" | "build status" | "run status"))
            .cloned()
            .collect()
    };
    let source = behaviour(&source);
    assert!(source.iter().any(|(label, value)| label == "run status" && value == b"Some(28)"), "the program runs from source: {source:?}");
    assert_same(&source, &behaviour(&interface));
    // At `module` scope no template is instantiated, from either side.
    assert_same_at_module_scope(dir.path(), &object);
}

/// Two records of the dependency sharing a field name, built and read by
/// the program at concrete types: field resolution needs every imported
/// record's field names, types and order.
const UTIL_RECORDS: &str = "\
export Box, Crate

data Box = {
  size: Int,
  label: Int,
}

data Crate = {
  count: Int,
  size: Int,
}
";

#[test]
fn records_sharing_a_field_name_check_identically_from_their_interface() {
    let main = "module main\n\nimport text/util\n\nmain: Int\nmain = let b = Box { size = 2, label = 5 } in let c = Crate { count = 7, size = 3 } in b.size * 10 + c.size + b.label * 100 + c.count * 1000\n";
    let (dir, object) = linked_with(main, UTIL_RECORDS);
    let source = linked_outputs(dir.path(), &object, "source", "whole");
    let status = &source.iter().find(|(label, _)| label == "build status").unwrap().1;
    assert_eq!(status, b"Some(0)", "the program builds against the package: {source:?}");
    assert_same(&source, &linked_outputs(dir.path(), &object, "interface", "whole"));
    assert_same_at_module_scope(dir.path(), &object);
}

#[test]
fn a_program_s_own_specialisations_of_linked_code_are_its_own_units() {
    // Checked from source, the program value-specialises the package's
    // derived equality and the package's copies (`Eq_Colour.==.sp…`).
    // Those copies are the program's: emitted privately
    // with every entry point their callers use, never left for the
    // package object to define.
    let main = MAIN_POLYMORPHIC.replace(
        "main = pick (pick3 7 (Square 1) Red + loudest 1)",
        "main = if Red == Blue then 0 else pick (pick3 7 (Square 1) Red + loudest 1) + pretty-twice (Point 1 2) + loudest 1",
    );
    let (dir, object) = linked_with(&main, UTIL_CLASSES);
    let run = |checking: &str| -> Vec<(String, Vec<u8>)> {
        linked_outputs(dir.path(), &object, checking, "whole").into_iter()
            .filter(|(label, _)| matches!(label.as_str(), "build status" | "build stderr" | "run status"))
            .collect()
    };
    let source = run("source");
    assert!(source.iter().any(|(label, value)| label == "run status" && value == b"Some(55)"), "the program links and runs from source: {source:?}");
    assert_same(&source, &run("interface"));
    assert_same_at_module_scope(dir.path(), &object);
}

#[test]
fn a_three_parameter_function_runs_at_wide_and_word_classes_from_its_interface() {
    // `pick3` at (Wide, Raw, Obj) and (TObj, Obj, TObj), copied from the
    // template the package carries.
    let main = "module main\n\nimport text/util\nimport data/wide\n\nmain: Int\nmain = let w = (170141183460469231731687303715884105000: I128) in if pick3 w True (Square 1) == w then pick3 7 Red 3 else 0\n";
    let (dir, object) = linked_with(main, UTIL_CLASSES);
    let run = |checking: &str| -> Vec<(String, Vec<u8>)> {
        linked_outputs(dir.path(), &object, checking, "whole").into_iter()
            .filter(|(label, _)| matches!(label.as_str(), "check status" | "check stderr" | "build status" | "run status"))
            .collect()
    };
    let source = run("source");
    assert!(source.iter().any(|(label, value)| label == "run status" && value == b"Some(7)"), "the program runs from source: {source:?}");
    assert_same(&source, &run("interface"));
    assert_same_at_module_scope(dir.path(), &object);
}

#[test]
fn a_class_vector_no_object_defines_is_instantiated_by_emit_ir_and_build_alike() {
    // `total` at `Obj`: the package's object defines no copy of it (its
    // own use in `loudest` is specialised away), so checked from the
    // interface the program only references the copy, which an
    // instantiation object defines. Checked from source at `whole` scope
    // the program holds `total`'s body and copies or inlines it itself.
    let main = "module main\n\nimport text/util\n\nmain: Int\nmain = total (Square 2)\n";
    let (dir, object) = linked_with(main, UTIL_CLASSES);
    let caches = tempfile::tempdir().expect("cache dir");
    // With the query cache on: a source-checked result stored under the
    // same output must not answer an interface-checked compile.
    let run = |args: &[&str], checking: &str| -> Output {
        Command::new(env!("CARGO_BIN_EXE_cinch"))
            .current_dir(dir.path())
            .args(args)
            .args(["--package-object", object.to_str().unwrap(), "--dependency-checking", checking])
            .env_remove("CINCH_BASE")
            .env_remove("CINCH_STDLIB")
            .env_remove("CINCH_NO_QUERY_CACHE")
            .env("CINCH_BASE_CACHE", "0")
            .env("CINCH_SHARED_CACHE", caches.path().join("shared"))
            .env("CINCH_STORE", caches.path().join("store"))
            .output()
            .expect("run cinch")
    };
    let copy = "@\"text/util.total@O\"(";
    let defines_copy = |ir: &str| ir.lines().any(|line| line.starts_with("define") && line.contains(copy));
    let built = |result: Output, what: &str| {
        assert_eq!(result.status.code(), Some(0), "{what}: {}", String::from_utf8_lossy(&result.stderr));
    };
    let emit = ["emit-ir", "main.cinch", "-o", "out.ll"];
    let build = ["build", "main.cinch", "-o", "bin"];
    let interface = |what: &str| {
        built(run(&emit, "interface"), what);
        let ir = std::fs::read_to_string(dir.path().join("out.ll")).unwrap();
        assert!(ir.contains(copy) && !defines_copy(&ir), "{what}: the program references the copy and defines none");
        built(run(&build, "interface"), what);
        assert!(!defines_copy(&std::fs::read_to_string(dir.path().join("bin.ll")).unwrap()), "{what}: the build defines no copy");
        let ran = Command::new(dir.path().join("bin")).output().expect("run");
        assert_eq!(ran.status.code(), Some(9), "{what}: 4 + 4 + 1");
    };
    interface("cold");
    built(run(&emit, "source"), "source emit-ir");
    built(run(&build, "source"), "source build");
    interface("warm");
}

/// A dependency whose constrained helper dispatches a method through its
/// dictionary parameter, so a program instance that hands itself to it can be
/// called back. This is the shape a source-removed import must still check.
const DISPATCH_UTIL: &str = "\
export Run, run, call-through

signature Run a
  run: a -> Nat -> Int

call-through: Run a => a -> Nat -> Int
call-through x n = run x n
";

/// The dependency that dispatches back into the program is linked as a
/// package object with its source removed; the program's instance hands
/// itself to `call-through`, which dispatches `run` on it.
#[test]
fn a_source_removed_dependency_dispatching_through_a_dictionary_is_a_cycle() {
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        (
            "main.cinch",
            "\
import text/util (Run, run, call-through)
data T | T0: T
instance Run_T: Run T
  run t n = call-through t n
main: Int
main = 0
",
        ),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", DISPATCH_UTIL),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    // The source is gone: only the package object and its interfaces remain,
    // so the program is checked against the compiled dependency.
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove the dependency source");
    let caches = tempfile::tempdir().expect("cache dir");
    let result = isolated_command(dir.path(), caches.path())
        .args(["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
        .output()
        .expect("run cinch");
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_ne!(
        result.status.code(),
        Some(0),
        "the program hands its instance to a source-removed dependency that dispatches back through the dictionary, so it must be refused; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("not proved terminating"),
        "the refusal must name the termination failure, got:\n{stderr}"
    );
}

/// The same dependency with a structurally total instance: the recursion
/// descends over the instance's own argument, so it is admitted. This is the
/// positive half, and it must not be refused by the fail-closed rule.
#[test]
fn a_source_removed_dependency_dispatching_through_a_descending_dictionary_is_admitted() {
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        (
            "main.cinch",
            "\
import text/util (Run, run, call-through)
data Peano | Pz | Ps Peano
instance Run_Peano: Run Peano
  run p n = case p of Pz -> 0; Ps q -> call-through q n
main: Int
main = 0
",
        ),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", DISPATCH_UTIL),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove the dependency source");
    let caches = tempfile::tempdir().expect("cache dir");
    let result = isolated_command(dir.path(), caches.path())
        .args(["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
        .output()
        .expect("run cinch");
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_eq!(
        result.status.code(),
        Some(0),
        "a descending instance reached through a source-removed dependency's dictionary must be admitted; stderr:\n{stderr}"
    );
}

/// A source-removed dependency whose constrained helper *grows* its argument
/// before dispatching (`run x (Ps p)`). The imported summary must record the
/// proven origin of that argument, so the caller reads the growth as no
/// descent, not as an identity. Diverges, so it is refused.
#[test]
fn a_source_removed_dependency_that_grows_the_dispatch_argument_is_a_cycle() {
    let util = "\
export Run, run, grow-through

signature Run a
  run: a -> Peano -> Int

grow-through: Run a => a -> Peano -> Int
grow-through x p = run x (Ps p)

data Peano
  | Pz
  | Ps Peano
";
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        (
            "main.cinch",
            "\
import text/util (Run, run, grow-through, Peano, Pz, Ps)
data T | T0: T
instance Run_T: Run T
  run t p = case p of Pz -> 0; Ps q -> grow-through t q
main: Int
main = run T0 (Ps Pz)
",
        ),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", util),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove the dependency source");
    let caches = tempfile::tempdir().expect("cache dir");
    let result = isolated_command(dir.path(), caches.path())
        .args(["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
        .output()
        .expect("run cinch");
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_ne!(
        result.status.code(),
        Some(0),
        "the dependency grows the argument before dispatching, so the cycle has no descent and must be refused; stderr:\n{stderr}"
    );
}

#[test]
fn a_source_removed_dependency_forwarded_chain_preserves_descent() {
    let util = "\
export Run, run, forward-through

signature Run a
  run: a -> Nat -> Int

leaf: Run a => a -> Nat -> Int
leaf x n = run x n

forward-through: Run a => a -> Nat -> Int
forward-through x n = leaf x n
";
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        (
            "main.cinch",
            "\
import text/util (Run, run, forward-through)
data Peano | Pz | Ps Peano
instance Run_Peano: Run Peano
  run p n = case p of Pz -> 0; Ps q -> forward-through q n
main: Int
main = 0
",
        ),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", util),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove the dependency source");
    let caches = tempfile::tempdir().expect("cache dir");
    let result = isolated_command(dir.path(), caches.path())
        .args(["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
        .output()
        .expect("run cinch");
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_eq!(
        result.status.code(),
        Some(0),
        "forwarded dispatch chain preserving descent across interface must be admitted; stderr:\n{stderr}"
    );
}

#[test]
fn a_source_removed_dependency_forwarded_wrapper_growing_arg_is_a_cycle() {
    let util = "\
export Run, run, forward-grow

signature Run a
  run: a -> Peano -> Int

leaf: Run a => a -> Peano -> Int
leaf x p = run x p

forward-grow: Run a => a -> Peano -> Int
forward-grow x p = leaf x (Ps p)

data Peano
  | Pz
  | Ps Peano
";
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        (
            "main.cinch",
            "\
import text/util (Run, run, forward-grow, Peano, Pz, Ps)
data T | T0: T
instance Run_T: Run T
  run t p = case p of Pz -> 0; Ps q -> forward-grow t q
main: Int
main = run T0 (Ps Pz)
",
        ),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", util),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove the dependency source");
    let caches = tempfile::tempdir().expect("cache dir");
    let result = isolated_command(dir.path(), caches.path())
        .args(["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
        .output()
        .expect("run cinch");
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_ne!(
        result.status.code(),
        Some(0),
        "forwarded wrapper growing argument across interface must be refused; stderr:\n{stderr}"
    );
}

#[test]
fn a_source_removed_dependency_with_parameterized_instance_checks_descent_and_cycles() {
    let util = "\
export Peano, Pz, Ps, List, Nil, Cons, Run, run, poly

data Peano | Pz | Ps Peano

data List a
  | Nil
  | Cons a (List a)

signature Run a
  run: a -> Peano -> Int

poly: Run a => a -> Peano -> Int
poly x n = run (Cons x Nil) n

instance Run_List: Run a => Run (List a)
  run xs n = case xs of
    Nil -> 0
    Cons y rest -> run y n + run rest n
";
    let build_and_check = |tag: &str, main_src: &str, expect_ok: bool| {
        let dir = project(&[
            ("package.toml", APP_MANIFEST),
            ("main.cinch", main_src),
            ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
            ("vendor/acme/util/0.1.0/text/util.cinch", util),
        ]);
        let package = dir.path().join("vendor/acme/util/0.1.0");
        let object = build_util(&package, &cinch::core::TargetProfile::native());
        std::fs::remove_file(package.join("text/util.cinch")).expect("remove dependency source");
        let caches = tempfile::tempdir().expect("cache dir");
        let result = isolated_command(dir.path(), caches.path())
            .args(["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
            .output()
            .expect("run cinch");
        let stderr = String::from_utf8_lossy(&result.stderr);
        if expect_ok {
            assert_eq!(result.status.code(), Some(0), "{tag}: descending parameterized instance across interface must be admitted; stderr:\n{stderr}");
        } else {
            assert_ne!(result.status.code(), Some(0), "{tag}: non-descending parameterized instance cycle across interface must be refused; stderr:\n{stderr}");
        }
    };

    build_and_check(
        "param-inst-iface-descending",
        "\
import text/util (Peano, Pz, Ps, Run, run, poly)
data T | T0: T
instance Run_T: Run T
  run t p = case p of Pz -> 0; Ps q -> poly t q
main: Int
main = run T0 (Ps Pz)
",
        true,
    );

    build_and_check(
        "param-inst-iface-diverging",
        "\
import text/util (Peano, Pz, Ps, Run, run, poly)
data T | T0: T
instance Run_T: Run T
  run t p = poly t p
main: Int
main = run T0 Pz
",
        false,
    );
}

#[test]
fn a_source_removed_dependency_opaque_with_dispatch_fails_closed() {
    let util = "\
export Step, step, T, T0, call-opaque

signature Step a
  step: a -> Nat -> Int

data T | T0: T

named instance Step_Ok: Step T
  step _ _ = 0

call-opaque: Bool -> Step T -> T -> Nat -> Int
call-opaque flag d t n =
  let chosen = if flag then d else Step_Ok
  in with (dict = chosen) in step t n
";
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        (
            "main.cinch",
            "\
import text/util (Step, step, T, T0, call-opaque)
named instance Step_Loop: Step T
  step t n = call-opaque True Step_Loop t n
main: Int
main = with (dict = Step_Loop) in step T0 0
",
        ),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", util),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove dependency source");
    let caches = tempfile::tempdir().expect("cache dir");
    let result = isolated_command(dir.path(), caches.path())
        .args(["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
        .output()
        .expect("run cinch");
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_ne!(
        result.status.code(),
        Some(0),
        "cross-module opaque with-dispatch must fail closed and refuse cycle; stderr:\n{stderr}"
    );
}

#[test]
fn a_source_removed_dependency_indirect_opaque_with_dispatch_fails_closed() {
    let util = "\
export Step, step, T, T0, call-middle

signature Step a
  step: a -> Nat -> Int

data T | T0: T

named instance Step_Ok: Step T
  step _ _ = 0

call-outer: Bool -> T -> Nat -> Int
call-outer flag t n =
  let chosen = if flag then Step_Ok else Step_Ok
  in with (dict = chosen) in step t n

call-middle: T -> Nat -> Int
call-middle t n = call-outer True t n
";
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        (
            "main.cinch",
            "\
import text/util (Step, step, T, T0, call-middle)
named instance Step_Loop: Step T
  step t n = call-middle t n
main: Int
main = with (dict = Step_Loop) in step T0 0
",
        ),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", util),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove dependency source");
    let caches = tempfile::tempdir().expect("cache dir");
    let result = isolated_command(dir.path(), caches.path())
        .args(["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
        .output()
        .expect("run cinch");
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_ne!(
        result.status.code(),
        Some(0),
        "cross-module indirect opaque with-dispatch must fail closed and refuse cycle; stderr:\n{stderr}"
    );
}

#[test]
fn a_source_removed_dependency_instance_method_and_renamed_reexport_propagate_diverges() {
    let util_manifest = "\
schema = 2
name = \"acme/util\"
version = \"0.1.0\"

modules = [
  { path = \"text/inner.cinch\" },
  { path = \"text/util.cinch\" },
]
";
    let inner = "\
export spin

#[diverges]
spin: Nat -> Nat
spin n = spin (n + 1)
";
    let util = "\
import text/inner (spin)
export Div, div-m, T, T0, Div_T, spin

signature Div a
  div-m: a -> Nat

data T | T0: T

#[diverges]
spin-impl: Nat -> Nat
spin-impl n = spin-impl (n + 1)

instance Div_T: Div T
  div-m _ = spin-impl 0
";
    for (tag, main_src) in [
        (
            "instance-method-uncancellable-diverges-from-spec",
            "\
import text/util (Div, div-m, T0)
spec bad: Nat -> Nat
bad _ = div-m T0
main: Int
main = 0
",
        ),
        (
            "reexport-uncancellable-diverges-from-jpl",
            "\
#![profile \"jpl\"]
import text/util (spin)
export main

bad: Nat -> Nat
bad n = spin n

main: Int
main =
  let x = 42
  in let _ = decide (x > 0)
  in let _ = decide (x < 100)
  in x
",
        ),
    ] {
        let dir = project(&[
            ("package.toml", APP_MANIFEST),
            ("main.cinch", main_src),
            ("vendor/acme/util/0.1.0/package.toml", util_manifest),
            ("vendor/acme/util/0.1.0/text/inner.cinch", inner),
            ("vendor/acme/util/0.1.0/text/util.cinch", util),
        ]);
        let package = dir.path().join("vendor/acme/util/0.1.0");
        let object = package.join("util.o");
        let mut options = cinch::driver::DriverOptions::default();
        options.emit_modules = vec!["text/inner".to_string(), "text/util".to_string()];
        let code = cinch::driver::driver_with_profile_opts(
            cinch::driver::Mode::EmitObject,
            cinch::driver::StageMode::Refresh,
            &package.join("text/util.cinch"),
            Some(&object),
            &cinch::core::TargetProfile::native(),
            &options,
        )
        .expect("build dependency package object");
        assert_eq!(code, 0);
        std::fs::remove_file(package.join("text/inner.cinch")).expect("remove inner source");
        std::fs::remove_file(package.join("text/util.cinch")).expect("remove dependency source");
        let caches = tempfile::tempdir().expect("cache dir");
        let result = isolated_command(dir.path(), caches.path())
            .args(["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
            .output()
            .expect("run cinch");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_ne!(
            result.status.code(),
            Some(0),
            "{tag}: uncancellable diverges across interface must be refused; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("diverges"),
            "{tag}: expected diverges diagnostic; stderr:\n{stderr}"
        );
    }
}

#[test]
fn a_source_removed_dependency_propagates_cancellable_scope_param_and_opaque_class() {
    let util = "\
export Div, div-m, wrap-bg, wrap-opaque, run-bg, Runner, run-m, Runner_R

signature Div a
  div-m: a -> Unit

data OkT | Ok0: OkT
data OkT2 | Ok2: OkT2

instance Div_Ok: Div OkT
  div-m _ = ()

instance Div_Ok2: Div OkT2
  div-m _ = ()

data BoxT | Box0: BoxT

named instance Div_BoxA: Div BoxT
  div-m _ = ()

named instance Div_BoxB: Div BoxT
  div-m _ = ()

wrap-bg: (Div a, Runtime r) => a -> [Async r, Cancel r] Int
wrap-bg x = with-background (let _ = div-m x in ()) 0

wrap-opaque: Runtime r => Bool -> [Async r, Cancel r] Int
wrap-opaque b =
  let d = if b then Div_BoxA else Div_BoxB
  in with-background (with (dict = d) in let _ = div-m Box0 in ()) 0

run-bg: Runtime r => (Unit -> Unit) -> [Async r, Cancel r] Int
run-bg g = with-background (g ()) 0

signature Runner (r: Region)
  run-m: (Unit -> Unit) -> [Async r, Cancel r] Int

instance Runner_R: Runtime r => Runner r
  run-m g = with-background (g ()) 0
";
    for (tag, main_src) in [
        (
            "iface-cancellable-param-dispatch",
            "\
import text/util (Div, div-m, wrap-bg)

data Bad | Bad0: Bad

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Div_Bad: Div Bad
  div-m _ = spin ()

main: [IO r] Int
main = wrap-bg Bad0
",
        ),
        (
            "iface-cancellable-opaque-class",
            "\
import text/util (Div, div-m, wrap-opaque)

data Bad | Bad0: Bad

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Div_Bad: Div Bad
  div-m _ = spin ()

main: [IO r] Int
main = wrap-opaque True
",
        ),
        (
            "iface-cancellable-hof-arg",
            "\
import text/util (run-bg)

#[diverges]
spin: Unit -> Unit
spin u = spin u

main: [IO r] Int
main = run-bg (\\() -> spin ())
",
        ),
        (
            "iface-cancellable-method-hof",
            "\
import text/util (Runner, run-m)

#[diverges]
spin: Unit -> Unit
spin u = spin u

main: [IO r] Int
main = run-m (\\() -> spin ())
",
        ),
    ] {
        let dir = project(&[
            ("package.toml", APP_MANIFEST),
            ("main.cinch", main_src),
            ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
            ("vendor/acme/util/0.1.0/text/util.cinch", util),
        ]);
        let package = dir.path().join("vendor/acme/util/0.1.0");
        let object = build_util(&package, &cinch::core::TargetProfile::native());
        std::fs::remove_file(package.join("text/util.cinch")).expect("remove dependency source");
        let caches = tempfile::tempdir().expect("cache dir");
        let result = isolated_command(dir.path(), caches.path())
            .args(["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
            .output()
            .expect("run cinch");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_ne!(
            result.status.code(),
            Some(0),
            "{tag}: cancellable-scope dispatch across interface must refuse uncancellable diverges; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("diverges"),
            "{tag}: expected diverges diagnostic; stderr:\n{stderr}"
        );
    }
}

#[test]
fn a_source_removed_dependency_generic_class_method_hof_wrapper_refuses_diverges() {
    let util = "\
export Runner, run-item, apply-hof, generic-wrapper

signature Runner a
  run-item: forall (r: Region). Runtime r => a -> (Unit -> Unit) -> [Async r, Cancel r] Int

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

generic-wrapper: forall a (r: Region). (Runner a, Runtime r) => a -> (Unit -> Unit) -> [Async r, Cancel r] Int
generic-wrapper c f = apply-hof (run-item c) f
";
    let main_src = "\
import text/util (Runner, run-item, generic-wrapper)

data Bad | Bad0: Bad

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Runner_Bad: Runner Bad
  run-item _ g = with-background (g ()) 0

main: [IO r] Int
main = generic-wrapper Bad0 (\\() -> spin ())
";
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        ("main.cinch", main_src),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", util),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove dependency source");
    let caches = tempfile::tempdir().expect("cache dir");
    let result = isolated_command(dir.path(), caches.path())
        .args(["check", "main.cinch", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
        .output()
        .expect("run cinch");
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_ne!(
        result.status.code(),
        Some(0),
        "generic class-method HOF wrapper across interface must refuse uncancellable diverges; stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("diverges"),
        "expected diverges diagnostic; stderr:\n{stderr}"
    );
}

#[test]
fn a_source_removed_dependency_eta_class_method_and_hof_wrappers_refuse_diverges() {
    let util = "\
export Runner, run-item, apply-hof, ignore-first, generic-wrapper-eta, eta-wrapper

signature Runner a
  run-item: forall (r: Region). Runtime r => a -> (Unit -> Unit) -> [Async r, Cancel r] Int

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

ignore-first: forall a b. a -> b -> b
ignore-first _ b = b

generic-wrapper-eta: forall a (r: Region). (Runner a, Runtime r) => a -> (Unit -> Unit) -> [Async r, Cancel r] Int
generic-wrapper-eta c = \\g -> run-item c g

eta-wrapper: forall a (r: Region). (Runner a, Runtime r) => a -> (Unit -> Unit) -> [Async r, Cancel r] Int
eta-wrapper c = run-item c
";
    let header = "\
import text/util (Runner, run-item, apply-hof, ignore-first, generic-wrapper-eta, eta-wrapper)

data Bad | Bad0: Bad

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Runner_Bad: Runner Bad
  run-item _ g = with-background (g ()) 0

run-bg: Runtime r => (Unit -> Unit) -> [Async r, Cancel r] Int
run-bg g = with-background (g ()) 0

noop: Runtime r => (Unit -> Unit) -> [Async r, Cancel r] Int
noop _ = 0
";
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        ("main.cinch", "main: Int\nmain = 0\n"),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", util),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove dependency source");

    for (tag, body) in [
        ("generic-wrapper-eta", "main: [IO r] Int\nmain = generic-wrapper-eta Bad0 (\\() -> spin ())\n"),
        ("eta-wrapper", "main: [IO r] Int\nmain = eta-wrapper Bad0 (\\() -> spin ())\n"),
        ("apply-hof-eta-wrapper", "main: [IO r] Int\nmain = apply-hof (eta-wrapper Bad0) (\\() -> spin ())\n"),
        ("apply-hof-ignore-first-bad", "main: [IO r] Int\nmain = apply-hof (ignore-first noop run-bg) (\\() -> spin ())\n"),
    ] {
        std::fs::write(dir.path().join("main.cinch"), format!("{header}\n{body}"))
            .expect("write negative main");
        let caches = tempfile::tempdir().expect("cache dir");
        let result = isolated_command(dir.path(), caches.path())
            .args([
                "check",
                "main.cinch",
                "--package-object",
                object.to_str().unwrap(),
                "--dependency-checking",
                "interface",
            ])
            .output()
            .expect("run cinch");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_ne!(
            result.status.code(),
            Some(0),
            "{tag}: source-removed wrapper must refuse uncancellable diverges; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("diverges"),
            "{tag}: expected diverges diagnostic; stderr:\n{stderr}"
        );
    }

    std::fs::write(
        dir.path().join("main.cinch"),
        format!("{header}\nmain: [IO r] Int\nmain = apply-hof (ignore-first run-bg noop) (\\() -> spin ())\n"),
    )
    .expect("write positive main");
    let caches = tempfile::tempdir().expect("cache dir");
    let ok = isolated_command(dir.path(), caches.path())
        .args([
            "check",
            "main.cinch",
            "--package-object",
            object.to_str().unwrap(),
            "--dependency-checking",
            "interface",
        ])
        .output()
        .expect("run cinch");
    assert_eq!(
        ok.status.code(),
        Some(0),
        "source-removed safe-main control must pass; stderr:\n{}",
        String::from_utf8_lossy(&ok.stderr)
    );
}

#[test]
fn a_source_removed_dependency_hof_arg_offsets_lam_runners_and_class_args_refuse_diverges() {
    let util = "\
export Runner, run-item, wrap-hof-partial, call-with-bg-hof, call-with-run-item

signature Runner a
  run-item: forall (r: Region). Runtime r => a -> (Unit -> Unit) -> [Async r, Cancel r] Int

wrap-hof-partial: forall a b c (e: Row). ((a -> [..e] b) -> [..e] c) -> (Int -> a -> [..e] b) -> [..e] c
wrap-hof-partial f h = f (h 0)

call-with-bg-hof: forall a (r: Region) (e: Row). Runtime r => (((Unit -> Unit) -> [Async r, Cancel r] Int) -> [..e] a) -> [..e] a
call-with-bg-hof k = k (\\g -> with-background (g ()) 0)

call-with-run-item: forall a b (r: Region) (e: Row). (Runner a, Runtime r) => a -> (((Unit -> Unit) -> [Async r, Cancel r] Int) -> [..e] b) -> [..e] b
call-with-run-item x k = k (run-item x)
";
    let header = "\
import text/util (Runner, run-item, wrap-hof-partial, call-with-bg-hof, call-with-run-item)

data Bad | Bad0: Bad

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Runner_Bad: Runner Bad
  run-item _ g = with-background (g ()) 0
";
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        ("main.cinch", "main: Int\nmain = 0\n"),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", util),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove dependency source");

    for (tag, body) in [
        (
            "wrap-hof-partial",
            "main: [IO r] Int\nmain = wrap-hof-partial (\\k -> k (\\() -> spin ())) (\\_ g -> with-background (g ()) 0)\n",
        ),
        (
            "call-with-bg-hof",
            "main: [IO r] Int\nmain = call-with-bg-hof (\\f -> f (\\() -> spin ()))\n",
        ),
        (
            "call-with-run-item",
            "main: [IO r] Int\nmain = call-with-run-item Bad0 (\\f -> f (\\() -> spin ()))\n",
        ),
    ] {
        std::fs::write(dir.path().join("main.cinch"), format!("{header}\n{body}"))
            .expect("write negative main");
        let caches = tempfile::tempdir().expect("cache dir");
        let result = isolated_command(dir.path(), caches.path())
            .args([
                "check",
                "main.cinch",
                "--package-object",
                object.to_str().unwrap(),
                "--dependency-checking",
                "interface",
            ])
            .output()
            .expect("run cinch");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_ne!(
            result.status.code(),
            Some(0),
            "{tag}: source-removed wrapper must refuse uncancellable diverges; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("diverges"),
            "{tag}: expected diverges diagnostic; stderr:\n{stderr}"
        );
    }

    std::fs::write(
        dir.path().join("main.cinch"),
        format!("{header}\nmain: [IO r] Int\nmain = call-with-bg-hof (\\f -> f (\\() -> ()))\n"),
    )
    .expect("write positive main");
    let caches = tempfile::tempdir().expect("cache dir");
    let ok = isolated_command(dir.path(), caches.path())
        .args([
            "check",
            "main.cinch",
            "--package-object",
            object.to_str().unwrap(),
            "--dependency-checking",
            "interface",
        ])
        .output()
        .expect("run cinch");
    assert_eq!(
        ok.status.code(),
        Some(0),
        "source-removed safe call-with-bg-hof control must pass; stderr:\n{}",
        String::from_utf8_lossy(&ok.stderr)
    );
}

#[test]
fn a_source_removed_dependency_round11_hof_ret_private_and_lam_flows_refuse_diverges() {
    let util = "\
module text/util

export Selector, select-fn, OpCls, my-op, id-fn, apply-hof, noop, run-bg, ret-picker, ret-sel, wrap-cap, call-with-spin-hof, call-with-opaque-cb, use-priv-wrap, wrap-m

signature Selector a
  select-fn: forall x. a -> x -> x -> x

signature OpCls a
  my-op: a -> Unit

#[diverges]
spin-util: Unit -> Unit
spin-util u = spin-util u

id-fn: forall a. a -> a
id-fn x = x

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

noop: forall (r: Region). Runtime r => (Unit -> Unit) -> [Async r, Cancel r] Int
noop _ = 0

run-bg: forall (r: Region). Runtime r => (Unit -> Unit) -> [Async r, Cancel r] Int
run-bg g = with-background (g ()) 0

ret-picker: forall (r: Region). Runtime r => (((Unit -> Unit) -> [Async r, Cancel r] Int) -> ((Unit -> Unit) -> [Async r, Cancel r] Int) -> ((Unit -> Unit) -> [Async r, Cancel r] Int)) -> ((Unit -> Unit) -> [Async r, Cancel r] Int)
ret-picker p = p noop run-bg

ret-sel: forall a (r: Region). (Selector a, Runtime r) => a -> ((Unit -> Unit) -> [Async r, Cancel r] Int) -> ((Unit -> Unit) -> [Async r, Cancel r] Int) -> ((Unit -> Unit) -> [Async r, Cancel r] Int)
ret-sel s f1 f2 = select-fn s f1 f2

wrap-cap: forall a b c (e1: Row) (e2: Row). ((a -> [..e1] b) -> [..e2] c) -> (a -> [..e1] b) -> [..e2] c
wrap-cap f h = f (\\x -> h x)

call-with-spin-hof: forall a (r: Region) (e: Row). Runtime r => ((((Unit -> Unit) -> [Async r, Cancel r] Int) -> [Async r, Cancel r] Int) -> [..e] a) -> [..e] a
call-with-spin-hof k = k (\\g -> apply-hof g (\\() -> spin-util ()))

call-with-opaque-cb: forall a (r: Region). (OpCls a, Runtime r) => ((Unit -> Unit) -> [Async r, Cancel r] Int) -> a -> [Async r, Cancel r] Int
call-with-opaque-cb k x = k (\\() -> my-op x)

priv-runner: forall (r: Region). Runtime r => (((Unit -> Unit) -> [Async r, Cancel r] Int) -> [Async r, Cancel r] Int) -> ((Unit -> Unit) -> [Async r, Cancel r] Int) -> [Async r, Cancel r] Int
priv-runner k h = k (\\g -> h g)

use-priv-wrap: forall (r: Region). Runtime r => (((Unit -> Unit) -> [Async r, Cancel r] Int) -> [Async r, Cancel r] Int) -> [Async r, Cancel r] Int
use-priv-wrap k = priv-runner k run-bg

wrap-m: forall a b (e: Row) s. Selector s => s -> a -> a -> (a -> [..e] b) -> [..e] b
wrap-m u h1 h2 k = k (select-fn u h1 h2)
";
    let header = "\
import text/util (Selector, select-fn, OpCls, my-op, id-fn, apply-hof, noop, run-bg, ret-picker, ret-sel, wrap-cap, call-with-spin-hof, call-with-opaque-cb, use-priv-wrap, wrap-m)

data SelFirst | SelFirst0: SelFirst
data SelSecond | SelSecond0: SelSecond
data BadOp | BadOp0: BadOp

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Selector_First: Selector SelFirst
  select-fn _ x _ = x

instance Selector_Second: Selector SelSecond
  select-fn _ _ y = y

instance OpCls_Bad: OpCls BadOp
  my-op _ = spin ()
";
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        ("main.cinch", "main: Int\nmain = 0\n"),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", util),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove dependency source");

    for (tag, body) in [
        (
            "ret-picker",
            "main: [IO r] Int\nmain = apply-hof (ret-picker (\\_ b -> b)) (\\() -> spin ())\n",
        ),
        (
            "ret-sel-main-instance",
            "main: [IO r] Int\nmain = apply-hof (ret-sel SelSecond0 noop run-bg) (\\() -> spin ())\n",
        ),
        (
            "wrap-cap",
            "main: [IO r] Int\nmain = wrap-cap id-fn run-bg (\\() -> spin ())\n",
        ),
        (
            "call-with-spin-hof",
            "main: [IO r] Int\nmain = call-with-spin-hof (\\f -> f (\\g -> with-background (g ()) 0))\n",
        ),
        (
            "call-with-opaque-cb",
            "main: [IO r] Int\nmain = call-with-opaque-cb (\\cb -> with-background (cb ()) 0) BadOp0\n",
        ),
        (
            "use-priv-wrap",
            "main: [IO r] Int\nmain = use-priv-wrap (\\f -> f (\\() -> spin ()))\n",
        ),
    ] {
        std::fs::write(dir.path().join("main.cinch"), format!("{header}\n{body}"))
            .expect("write negative main");
        let caches = tempfile::tempdir().expect("cache dir");
        let result = isolated_command(dir.path(), caches.path())
            .args([
                "check",
                "main.cinch",
                "--package-object",
                object.to_str().unwrap(),
                "--dependency-checking",
                "interface",
            ])
            .output()
            .expect("run cinch");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_ne!(
            result.status.code(),
            Some(0),
            "{tag}: source-removed wrapper must refuse uncancellable diverges; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("cannot run") || stderr.contains("diverge"),
            "{tag}: expected cancellable-diverges diagnostic; stderr:\n{stderr}"
        );
    }

    std::fs::write(
        dir.path().join("main.cinch"),
        format!(
            "{header}\nmain: [IO r] Int\nmain =\n  let _ = wrap-m SelFirst0 run-bg noop (\\f -> f (\\() -> ())) in\n  wrap-m SelSecond0 run-bg noop (\\f -> f (\\() -> spin ()))\n"
        ),
    )
    .expect("write positive main");
    let caches = tempfile::tempdir().expect("cache dir");
    let ok = isolated_command(dir.path(), caches.path())
        .args([
            "check",
            "main.cinch",
            "--package-object",
            object.to_str().unwrap(),
            "--dependency-checking",
            "interface",
        ])
        .output()
        .expect("run cinch");
    assert_eq!(
        ok.status.code(),
        Some(0),
        "source-removed safe wrap-m multi-site control must pass; stderr:\n{}",
        String::from_utf8_lossy(&ok.stderr)
    );
}

#[test]
fn a_source_removed_dependency_round12_poly_niche_effects_and_param_flows_refuse_diverges() {
    let util = "\
module text/util

export FnBox, FnBoxOf, Wrap, WrapOf, OptFn, YesFn, NoFn, unwrap-fn, pick-opt, call-poly-clos, run-eff-spin, Inner, inner-run, Outer, outer-run, BoxTy, BoxOf, invoke-outer, ok-cb

#[diverges]
spin-util: Unit -> Unit
spin-util u = spin-util u

ok-cb: Unit -> Unit
ok-cb _ = ()

data FnBox
  | FnBoxOf: (Unit -> Unit) -> FnBox

#[repr(niche)]
data OptFn
  | YesFn: FnBox -> OptFn
  | NoFn: OptFn

#[repr(unboxed)]
data Wrap
  | WrapOf: OptFn -> Wrap

unwrap-fn: Wrap -> (Unit -> Unit)
unwrap-fn (WrapOf o) = case o of
  NoFn -> ok-cb
  YesFn (FnBoxOf f) -> f

pick-opt: Bool -> (Unit -> Unit) -> OptFn
pick-opt b f = if b then YesFn (FnBoxOf f) else NoFn

call-poly-clos: forall a (r: Region). Runtime r => a -> ((Unit -> Unit) -> [Async r, Cancel r] Int) -> [Async r, Cancel r] Int
call-poly-clos _ k =
  let h = \\x -> k x in
  h (\\() -> spin-util ())

effect GetFn
  get-fn: Unit -> [GetFn] (Unit -> Unit)

run-eff-spin: forall (r: Region). Runtime r => (((Unit -> Unit) -> [Async r, Cancel r] Int) -> [Async r, Cancel r] Int) -> [Async r, Cancel r] Int
run-eff-spin use-k = handle (let f = get-fn () in use-k (\\g -> with-background (g (f ())) 0)) with (handler GetFn
  return x -> x
  get-fn _ resume k -> k (\\() -> spin-util ()))

data BoxTy a
  | BoxOf: a -> BoxTy a

signature Inner a
  inner-run: a -> Unit

signature Outer a
  outer-run: a -> Unit

instance Outer_Box: Inner a => Outer (BoxTy a)
  outer-run (BoxOf x) = inner-run x

invoke-outer: forall a (r: Region). (Outer a, Runtime r) => a -> [Async r, Cancel r] Int
invoke-outer x = with-background (outer-run x) 0
";
    let header = "\
import text/util (FnBox, FnBoxOf, Wrap, WrapOf, OptFn, YesFn, NoFn, unwrap-fn, pick-opt, call-poly-clos, run-eff-spin, Inner, inner-run, Outer, outer-run, BoxTy, BoxOf, invoke-outer, ok-cb)

#[diverges]
spin: Unit -> Unit
spin u = spin u

data BadTok
  | BadTok0: BadTok

data OkTok
  | OkTok0: OkTok

instance Inner_BadTok: Inner BadTok
  inner-run _ = spin ()

instance Inner_OkTok: Inner OkTok
  inner-run _ = ()

run-bg: forall (r: Region). Runtime r => (Unit -> Unit) -> [Async r, Cancel r] Int
run-bg g = with-background (g ()) 0
";
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        ("main.cinch", "main: Int\nmain = 0\n"),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", util),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove util source");

    for (tag, body) in [
        (
            "repr-unboxed",
            "main: [IO r] Int\nmain =\n  let f = unwrap-fn (WrapOf (YesFn (FnBoxOf (\\() -> spin ())))) in\n  with-background (f ()) 0\n",
        ),
        (
            "repr-niche",
            "main: [IO r] Int\nmain = case pick-opt True (\\() -> spin ()) of\n  NoFn -> 0\n  YesFn (FnBoxOf f) -> with-background (f ()) 0\n",
        ),
        (
            "poly-clos",
            "main: [IO r] Int\nmain = call-poly-clos 42 run-bg\n",
        ),
        (
            "eff-handler",
            "main: [IO r] Int\nmain = run-eff-spin (\\apply -> apply (\\x -> x))\n",
        ),
        (
            "superclass-opaque-iface",
            "main: [IO r] Int\nmain = invoke-outer (BoxOf BadTok0)\n",
        ),
    ] {
        std::fs::write(dir.path().join("main.cinch"), format!("{header}\n{body}"))
            .expect("write negative main");
        let caches = tempfile::tempdir().expect("cache dir");
        let result = isolated_command(dir.path(), caches.path())
            .args([
                "check",
                "main.cinch",
                "--package-object",
                object.to_str().unwrap(),
                "--dependency-checking",
                "interface",
            ])
            .output()
            .expect("run cinch");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_ne!(
            result.status.code(),
            Some(0),
            "{tag}: source-removed round12 flow must refuse uncancellable diverges; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("cannot run") || stderr.contains("diverge"),
            "{tag}: expected cancellable-diverges diagnostic; stderr:\n{stderr}"
        );
    }

    std::fs::write(
        dir.path().join("main.cinch"),
        format!(
            "{header}\nmain: [IO r] Int\nmain =\n  let _ = invoke-outer (BoxOf OkTok0) in\n  case pick-opt True ok-cb of\n    NoFn -> 0\n    YesFn (FnBoxOf f) -> with-background (f ()) 0\n"
        ),
    )
    .expect("write positive main");
    let caches = tempfile::tempdir().expect("cache dir");
    let ok = isolated_command(dir.path(), caches.path())
        .args([
            "check",
            "main.cinch",
            "--package-object",
            object.to_str().unwrap(),
            "--dependency-checking",
            "interface",
        ])
        .output()
        .expect("run cinch");
    assert_eq!(
        ok.status.code(),
        Some(0),
        "source-removed round12 safe control must pass; stderr:\n{}",
        String::from_utf8_lossy(&ok.stderr)
    );
}

#[test]
fn a_source_removed_dependency_round13_ev_poly_run_mut_and_cell_flows_refuse_diverges() {
    let util = r#"
import data/mutable (run-mut)
import data/result (Result, Ok, Err)
import effect/concurrent

export ok-cb, run-eff-ty-arg, run-eff-ty-arg-ok, run-mut-cb, run-mut-cb-ok, join-cb, join-cb-ok, make-cell-pair, make-cell-pair-ok, blocking-helper-util, CellBox, CellBoxOf

#[diverges]
spin-util: Unit -> Unit
spin-util u = spin-util u

ok-cb: Unit -> Unit
ok-cb _ = ()

unused-spin: Unit -> Unit
unused-spin _ = spin-util ()

effect Ask a
  ask: Unit -> [Ask a] a

ask-int-util: Unit -> [Ask Int] Int
ask-int-util _ = ask ()

ask-fn-util: Unit -> [Ask (Unit -> Unit)] (Unit -> Unit)
ask-fn-util _ = ask ()

run-eff-ty-arg: Unit -> (Unit -> Unit)
run-eff-ty-arg _ = handle (handle (let _ = ask-int-util () in ask-fn-util ()) with (handler Ask Int
  return x -> x
  ask _ resume k -> k 42)) with (handler Ask (Unit -> Unit)
  return x -> x
  ask _ resume k -> k (\() -> spin-util ()))

run-eff-ty-arg-ok: Unit -> (Unit -> Unit)
run-eff-ty-arg-ok _ = handle (handle (let _ = ask-int-util () in ask-fn-util ()) with (handler Ask Int
  return x -> x
  ask _ resume k -> k 42)) with (handler Ask (Unit -> Unit)
  return x -> x
  ask _ resume k -> k ok-cb)

mut-ret-spin: forall (r: Region). [Mut r] (Unit -> Unit)
mut-ret-spin = \() -> spin-util ()

mut-ret-ok: forall (r: Region). [Mut r] (Unit -> Unit)
mut-ret-ok = ok-cb

run-mut-cb: Unit -> (Unit -> Unit)
run-mut-cb _ = run-mut mut-ret-spin

run-mut-cb-ok: Unit -> (Unit -> Unit)
run-mut-cb-ok _ = run-mut mut-ret-ok

join-cb: forall (r: Region). Runtime r => Unit -> [IO r, Async r, Cancel r] (Unit -> Unit)
join-cb _ = withScope (\s ->
  let h = spawn s (\() -> Ok 1) in
  case joinAllOrCancel s h of
    Ok _ -> (\() -> spin-util ())
    Err _ -> ok-cb)

join-cb-ok: forall (r: Region). Runtime r => Unit -> [IO r, Async r, Cancel r] (Unit -> Unit)
join-cb-ok _ = withScope (\s ->
  let h = spawn s (\() -> Ok 1) in
  case joinAllOrCancel s h of
    Ok _ -> ok-cb
    Err _ -> ok-cb)

data CellBox
  | CellBoxOf: (Unit -> Unit) -> CellBox

private-lazy: Unit -> (Unit -> Unit)
private-lazy _ =
  letrec th = delay (\() -> (\() -> spin-util ()))
  in force th

private-lazy-ok: Unit -> (Unit -> Unit)
private-lazy-ok _ =
  letrec th = delay (\() -> ok-cb)
  in force th

make-cell-pair: Unit -> CellBox
make-cell-pair _ = CellBoxOf (private-lazy ())

make-cell-pair-ok: Unit -> CellBox
make-cell-pair-ok _ = CellBoxOf (private-lazy-ok ())

raw-block-util: Int -> [Blocking] Int
raw-block-util x = x

blocking-helper-util: forall (r: Region). Runtime r => Int -> [Async r] Int
blocking-helper-util x = run-blocking (raw-block-util x)
"#;
    let header = r#"
import text/util (ok-cb, run-eff-ty-arg, run-eff-ty-arg-ok, run-mut-cb, run-mut-cb-ok, join-cb, join-cb-ok, make-cell-pair, make-cell-pair-ok, blocking-helper-util, CellBox, CellBoxOf)

#[diverges]
spin: Unit -> Unit
spin u = spin u
"#;
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        ("main.cinch", "main: Int\nmain = 0\n"),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/util.cinch", util),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    std::fs::remove_file(package.join("text/util.cinch")).expect("remove util source");

    for (tag, body) in [
        (
            "eff-ty-arg",
            "main: [IO r] Int\nmain = let f = run-eff-ty-arg () in with-background (f ()) 0\n",
        ),
        (
            "run-mut",
            "main: [IO r] Int\nmain = let f = run-mut-cb () in with-background (f ()) 0\n",
        ),
        (
            "join-all",
            "main: [IO r] Int\nmain = let f = join-cb () in with-background (f ()) 0\n",
        ),
        (
            "cell-helper",
            "main: [IO r] Int\nmain = case make-cell-pair () of\n  CellBoxOf f -> with-background (f ()) 0\n",
        ),
        (
            "indirect-run-blocking",
            "main: [IO r] Int\nmain = case timeout 50 (blocking-helper-util 1) of\n  None -> 0\n  Some x -> x\n",
        ),
    ] {
        std::fs::write(dir.path().join("main.cinch"), format!("{header}\n{body}"))
            .expect("write negative main");
        let caches = tempfile::tempdir().expect("cache dir");
        let result = isolated_command(dir.path(), caches.path())
            .args([
                "check",
                "main.cinch",
                "--package-object",
                object.to_str().unwrap(),
                "--dependency-checking",
                "interface",
            ])
            .output()
            .expect("run cinch");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_ne!(
            result.status.code(),
            Some(0),
            "{tag}: source-removed round13 flow must refuse uncancellable diverges; stderr:\n{stderr}"
        );
        assert!(
            stderr.contains("cannot run") || stderr.contains("diverge") || stderr.contains("run-blocking"),
            "{tag}: expected cancellable-diverges diagnostic; stderr:\n{stderr}"
        );
    }

    std::fs::write(
        dir.path().join("main.cinch"),
        format!(
            "{header}\nmain: [IO r] Int\nmain =\n  let f_eff = run-eff-ty-arg-ok () in\n  let f1 = run-mut-cb-ok () in\n  let f3 = join-cb-ok () in\n  case make-cell-pair-ok () of\n    CellBoxOf f4 -> let _ = with-background (f_eff ()) 0 in let _ = with-background (f1 ()) 0 in let _ = with-background (f3 ()) 0 in with-background (f4 ()) 0\n"
        ),
    )
    .expect("write positive main");
    let caches = tempfile::tempdir().expect("cache dir");
    let ok = isolated_command(dir.path(), caches.path())
        .args([
            "check",
            "main.cinch",
            "--package-object",
            object.to_str().unwrap(),
            "--dependency-checking",
            "interface",
        ])
        .output()
        .expect("run cinch");
    assert_eq!(
        ok.status.code(),
        Some(0),
        "source-removed round13 safe control must pass; stderr:\n{}",
        String::from_utf8_lossy(&ok.stderr)
    );
}
