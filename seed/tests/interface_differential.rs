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

/// One shared cache across differential invocations for immutable
/// content-addressed artifacts (`base-artifact`, `instantiation`).
fn shared_cache() -> &'static Path {
    static CACHE: std::sync::LazyLock<tempfile::TempDir> =
        std::sync::LazyLock::new(|| tempfile::tempdir().expect("shared cache"));
    CACHE.path()
}

fn is_base_module_symbol(symbol: &str) -> bool {
    static BASE_MODULES: std::sync::LazyLock<std::collections::HashSet<String>> =
        std::sync::LazyLock::new(|| {
            let mut set: std::collections::HashSet<String> = cinch::driver::base_package()
                .modules
                .iter()
                .map(|m| m.name.clone())
                .collect();
            for extra in ["__cinch", "meta/compiler", "meta/derive", "meta/derive/eq", "meta/derive/show",
                          "meta/derive/generic", "meta/derive/json-layout", "meta/derive/to-json",
                          "meta/derive/from-json"] {
                set.insert(extra.to_string());
            }
            set
        });
    let module = symbol.split('.').next().unwrap_or("");
    BASE_MODULES.contains(module)
}

/// Each comparison arm owns a fresh store. Never reuse a consumer build.
fn isolated_command(dir: &Path, caches: &Path) -> Command {
    let mut cmd = Command::new(common::compiler_executable());
    cmd.current_dir(dir)
        .env_remove("CINCH_BASE")
        .env_remove("CINCH_STDLIB")
        .env("CINCH_NO_QUERY_CACHE", "1")
        .env("CINCH_SHARED_CACHE", shared_cache())
        .env("CINCH_STORE", caches.join("store"));
    cmd
}

/// Cold runs also check without query reuse.
fn cinch(dir: &Path, caches: &Path, args: &[&str]) -> Output {
    isolated_command(dir, caches).args(args).output().expect("run cinch")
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
    build_util_modules(package, profile, &["text/util"])
}

fn build_util_modules(package: &Path, profile: &cinch::core::TargetProfile, modules: &[&str]) -> std::path::PathBuf {
    let object = package.join("util.o");
    let mut options = cinch::driver::DriverOptions::default();
    options.emit_modules = modules.iter().map(|m| m.to_string()).collect();
    let code = common::drive_with_profile_opts(
        cinch::driver::Mode::EmitObject,
        cinch::driver::StageMode::Refresh,
        package,
        "text/util.cinch",
        Some(object.clone()),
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
    if let Some(fields) = manifest.as_object_mut() {
        for report in ["simplifier", "specialization", "stack", "trust", "inlining"] {
            fields.remove(report);
        }
        // Checking against `base.o` validates the base once when the base
        // artifact is built; the source arm checks the base inline and records
        // its laws/prims/assertions/literal_folds/tail_calls in the program manifest.
        if let Some(groups) = fields
            .get_mut("tail_calls")
            .and_then(serde_json::Value::as_object_mut)
            .and_then(|t| t.get_mut("groups"))
            .and_then(serde_json::Value::as_array_mut)
        {
            groups.retain(|row| {
                row.get("members")
                    .and_then(serde_json::Value::as_array)
                    .is_none_or(|ms| !ms.iter().all(|m| m.as_str().is_some_and(is_base_module_symbol)))
            });
        }
        if let Some(laws) = fields.get_mut("laws").and_then(serde_json::Value::as_array_mut) {
            laws.retain(|row| {
                row.get("instance").and_then(serde_json::Value::as_str).is_none_or(|i| !is_base_module_symbol(i))
            });
        }
        if let Some(prims) = fields.get_mut("prims").and_then(serde_json::Value::as_array_mut) {
            prims.retain(|row| {
                row.get("module").and_then(serde_json::Value::as_str).is_none_or(|m| !is_base_module_symbol(m))
            });
        }
        if let Some(assertions) = fields
            .get_mut("safety")
            .and_then(serde_json::Value::as_object_mut)
            .and_then(|s| s.get_mut("assertions"))
            .and_then(serde_json::Value::as_array_mut)
        {
            assertions.retain(|row| {
                row.get("definition").and_then(serde_json::Value::as_str).is_none_or(|d| !is_base_module_symbol(d))
            });
        }
        if let Some(sites) = fields
            .get_mut("literal_folds")
            .and_then(serde_json::Value::as_object_mut)
            .and_then(|f| f.get_mut("sites"))
            .and_then(serde_json::Value::as_array_mut)
        {
            sites.retain(|row| {
                row.get("unit").and_then(serde_json::Value::as_str).is_none_or(|u| !is_base_module_symbol(u))
            });
        }
    }
    out.push(("build/main.manifest.json".to_string(), serde_json::to_vec(&manifest).unwrap()));
    let run = Command::new(dir.join("bin")).output();
    if let Err(error) = &run {
        let build = out.iter().find(|(k, _)| k == "build stderr").unwrap();
        eprintln!("{checking} ({scope}): could not execute bin: {error}\n{}", String::from_utf8_lossy(&build.1));
    }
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
        if label == "out.ll" {
            // The source arm defines reachable base functions inline while the
            // interface arm declares and links `base.o` exports; `out.ll` is
            // still kept in `linked_outputs` for targeted symbol assertions.
            assert_eq!(a.is_empty(), b.is_empty(), "out.ll presence differs between source and interface");
            continue;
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
fn vendored_dependency_module_scope_ir_is_byte_identical_with_fixed_base() {
    let (dir, object) = linked("module main\n\nimport text/util\n\nmain: Int\nmain = bump (area (Square 2))\n");
    let run_arm = |checking: &str| {
        let caches = tempfile::tempdir().expect("cache dir");
        for leftover in ["build", "out.ll", "bin"] {
            let p = dir.path().join(leftover);
            if p.is_dir() { std::fs::remove_dir_all(&p).unwrap(); } else if p.exists() { std::fs::remove_file(&p).unwrap(); }
        }
        let out = isolated_command(dir.path(), caches.path())
            .env("CINCH_BASE_ARTIFACT", "0")
            .args(["emit-ir", "main.cinch", "-o", "out.ll", "--package-object", object.to_str().unwrap(),
                   "--dependency-checking", checking, "--lowering-scope", "module"])
            .output()
            .expect("run cinch");
        assert!(out.status.success(), "{checking}: {}", String::from_utf8_lossy(&out.stderr));
        std::fs::read(dir.path().join("out.ll")).unwrap()
    };
    let source_ir = run_arm("source");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let iface_ir = run_arm("interface");
    assert!(source_ir == iface_ir, "module-scope IR differs with base held constant");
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
    let default = cinch(dir.path(), caches.path(), &["check", "main.cinch", "--package-object", object.to_str().unwrap()]);
    assert!(default.status.success(), "{}", String::from_utf8_lossy(&default.stderr));
    for command in ["check", "build"] {
        let interface = run(command, "interface");
        assert_eq!(interface.status.code(), Some(0), "{command}: {}", String::from_utf8_lossy(&interface.stderr));
    }
    let program = Command::new(dir.path().join("bin")).output().expect("run the program");
    assert_eq!(program.status.code(), Some(5), "main is bump (area (Square 2))");
}

#[test]
fn foreign_export_is_defined_only_by_the_linked_package() {
    let (dir, object) = linked_with(r#"module main
import text/util

foreign import ccall "cinch_package_identity" from-package: forall r. I64 -> [IO r] I64
main: [IO r] Int
main = if from-package (identity64 42) == 42 then 42 else 1
"#, r#"export identity64
identity64: I64 -> I64
identity64 x = x
foreign export ccall "cinch_package_identity" identity64: I64 -> I64
"#);
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    let field = |key| &actual.iter().find(|(k, _)| k == key).unwrap().1;
    assert_eq!(field("run status"), b"Some(42)", "{}", String::from_utf8_lossy(field("build stderr")));
    let ir = std::str::from_utf8(field("out.ll")).unwrap();
    let references = |kind: &str| ir.lines().any(|line| line.starts_with(kind) && line.contains("cinch_package_identity"));
    assert!(references("declare") && !references("define"), "the C entry must come from the package");

    // A dependency's C entry does not make the consumer a C library.
    std::fs::write(dir.path().join("main.cinch"), "module main\nimport text/util\nanswer: I64\nanswer = identity64 42\n").unwrap();
    let cache = tempfile::tempdir().unwrap();
    let missing = cinch(dir.path(), cache.path(), &["emit-ir", "main.cinch", "-o", "missing.ll",
        "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"]);
    let error = String::from_utf8_lossy(&missing.stderr);
    assert!(!missing.status.success() && error.contains("no `main`"), "{error}");
}

#[test]
fn a_generator_evaluates_the_packages_private_helpers_without_source() {
    let (dir, object) = linked_with(r#"module main
import text/util
import meta/compiler (decl)

private-step: Int -> Int
private-step n = 0

meta selected: ValueDeclAst
meta selected = if choose True 20 == 42 && choose True 0 == 7 && choose False 3 == 8
  then quote-value { answer: Int; answer = 42 }
  else quote-value { answer: Int; answer = 1 }

meta rule emit = do
  m <- meta/modules { path = module-path "main" }
  insert compiler/ValueDecl (decl/here selected)

main: Int
main = answer
"#, r#"export choose
private-step: Int -> Int
private-step n = n + 1

positive: Bool
positive = False

choose: Bool -> Int -> Int
choose True n | positive = let x = private-step n in x + x
  where
    positive = n > 0
choose True _ = 7
choose False n = private-step n
  where
    private-step m = private-step m * 2
"#);
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    assert_eq!(actual.iter().find(|(key, _)| key == "run status").unwrap().1, b"Some(42)");
}

#[test]
fn reflection_of_a_source_removed_package_preserves_visibility_and_instance_identity() {
    let (dir, object) = linked_with(r#"module main
import text/util
import meta/compiler (world, package)
data Client | Client
named instance Twin: Describe Client
  describe _ = 1

meta table Witness = { label: String }
meta rule check-visibility = do
  guard (any? (world/meta/types { symbol = 'text/util/Visible }))
  guard (none? (world/meta/types { symbol = 'text/util/Hidden }))
  guard (none? (world/meta/ctors { owner = 'text/util/Abstract }))
  guard (none? (world/meta/functions { symbol = 'text/util/private-helper }))
  guard (any? (world/meta/functions { symbol = 'text/util/answer }))
  guard (any? (world/meta/source-instances { symbol = 'text/util/Twin, head_ctor = 'text/util/Visible }))
  guard (any? (world/meta/source-instances { symbol = 'main/Twin, head_ctor = 'main/Client }))
  guard (any? (package/meta/instances { head_ctor = 'text/util/Hidden }))
  guard (any? (world/meta/source-instances { symbol = 'data/list/Eq_List }))
  insert Witness { label = "visible-with-hidden-instance" }

main: Int
main = answer
"#, "\
export Visible, Abstract, Describe, describe, answer
signature Describe a
  describe: a -> Int
data Visible | Visible
data Hidden | Hidden
data Abstract | PrivateCtor Int
named instance Twin: Describe Visible
  describe _ = 1
instance Describe Hidden
  describe _ = 41
private-helper: Int
private-helper = describe Hidden
answer: Int
answer = private-helper + 1
");
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    assert_eq!(actual.iter().find(|(k, _)| k == "run status").unwrap().1, b"Some(42)");
    let interfaces = cinch::interface::read_package(&dir.path().join("build/main.cpk")).unwrap();
    assert!(interfaces.iter().flat_map(|(i, _)| &i.meta_facts).any(|fact|
        fact.table.ends_with("/Witness") && fact.rows_serde().iter().any(|row|
            row.to_string().contains("visible-with-hidden-instance"))), "the reflection rule did not fire");
}

#[test]
fn packaged_deriver_splices_the_consumers_type_and_constraints_without_source() {
    let main = "\
module main
import text/util

data Box a deriving (Size)
  | Box a

main: Int
main = size (Box (3: Int))
";
    let (dir, object) = linked_with(main, "\
import meta/compiler (decl, package)
import meta/derive (DerivedConstraint, derived-constraints)
export Size, size

signature Size a
  size: a -> Int

instance Size Int
  size _ = 1

meta size-inst: Symbol -> List DerivedConstraint -> InstanceDeclAst
meta size-inst t ctx = quote-instance
  instance $(#constraints ctx) => Size ($(t) a)
    size _ = 42

scoped meta rule derive-size = do
  req <- compiler/DeriveRequest
  guard (req.signature == 'text/util/Size)
  ctx <- derived-constraints req.signature req.target
  insert compiler/InstanceDecl (decl/in req.target_module req.span (size-inst req.target ctx))
");
    let producer = cinch::interface::read_package(&object.parent().unwrap().join("build/package.cpk")).unwrap();
    let input = &producer.iter().find(|(i, _)| i.module == "text/util").unwrap().0;
    let document: serde_json::Value = serde_json::from_str(&input.to_json()).unwrap();
    let missing = &document["exports"]["native_module"]["unsupported_headers"];
    assert_eq!(missing, &serde_json::json!([]), "incomplete deriver: {missing}");
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    let field = |key| &actual.iter().find(|(k, _)| k == key).unwrap().1;
    assert_eq!(field("run status"), b"Some(42)", "{}", String::from_utf8_lossy(field("build stderr")));
    std::fs::write(dir.path().join("main.cinch"), main.replace("(3: Int)", "True")).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let refused = cinch(dir.path(), cache.path(), &["check", "main.cinch", "--package-object",
        object.to_str().unwrap(), "--dependency-checking", "interface"]);
    let diagnostic = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success() && diagnostic.contains("no instance for Size Bool"), "{diagnostic}");
}

#[test]
fn meta_snapshot_replays_the_producers_rows_not_the_consumers_file() {
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        ("main.cinch", "module main\nimport text/util\nmain: Int\nmain = bump 41\n"),
        ("vendor/acme/util/0.1.0/package.toml", UTIL_MANIFEST),
        ("vendor/acme/util/0.1.0/text/rows.json", r#"[{"label":"frozen","unused":"not-published"}]"#),
        ("vendor/acme/util/0.1.0/text/util.cinch", r#"export bump
meta table SeedRow = { label: String }
meta table DerivedRow = { label: String }
snapshot items into SeedRow = "rows.json"
meta rule copy-row = do
  r <- local/SeedRow { label = "frozen" }
  insert DerivedRow { label = r.label }
bump: Int -> Int
bump x = x + 1
"#),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util(&package, &cinch::core::TargetProfile::native());
    let producer = cinch::interface::read_package(&package.join("build/package.cpk")).unwrap();
    let input = &producer.iter().find(|(i, _)| i.module == "text/util").unwrap().0;
    let document: serde_json::Value = serde_json::from_str(&input.to_json()).unwrap();
    let rows = &document["exports"]["meta_snapshots"]["items"];
    assert!(rows.is_array() && rows.to_string().contains("frozen"), "{rows}");
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(package.join("text/util.cinch")).unwrap();
    std::fs::write(package.join("text/rows.json"), r#"[{"label":"replacement"}]"#).unwrap();
    std::fs::write(dir.path().join("rows.json"), r#"[{"label":"local"}]"#).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    assert_eq!(actual.iter().find(|(k, _)| k == "run status").unwrap().1, b"Some(42)");
    let interfaces = cinch::interface::read_package(&dir.path().join("build/main.cpk")).unwrap();
    let iface = &interfaces.iter().find(|(i, _)| i.module == "text/util").unwrap().0;
    assert!(!iface.to_json().contains("not-published"));
    assert!(interfaces.iter().flat_map(|(i, _)| &i.meta_facts)
        .any(|fact| fact.table.ends_with("DerivedRow") && fact.rows_serde().iter()
            .any(|row| row.to_string().contains("frozen"))), "missing frozen derived row");
}

#[test]
fn meta_tables_facts_and_rules_survive_removing_the_dependency_source() {
    let (dir, object) = linked_with("\
module main
import text/util

main: Int
main = bump 41
", r#"export bump

meta table SeedRow = { label: String }
meta table DerivedRow = { label: String }
fact SeedRow { label = "from-artifact" }

meta rule copy-row = do
  r <- local/SeedRow { label = "from-artifact" }
  insert DerivedRow { label = r.label }

bump: Int -> Int
bump x = x + 1
"#);
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    let field = |key| &actual.iter().find(|(k, _)| k == key).unwrap().1;
    assert_eq!(field("run status"), b"Some(42)", "{}", String::from_utf8_lossy(field("build stderr")));
    let interfaces = cinch::interface::read_package(&dir.path().join("build/main.cpk")).unwrap();
    assert!(interfaces.iter().flat_map(|(i, _)| &i.meta_facts)
        .any(|fact| fact.table.ends_with("DerivedRow") && fact.rows_serde().iter()
            .any(|row| row.to_string().contains("from-artifact"))), "missing derived row");
}

#[test]
fn verified_primitive_checks_and_links_from_the_package() {
    let (dir, object) = linked_with("\
module main
import text/util
main: Int
main = if mask 42 == 42 && twice 21 == 42 && plus 17 25 == 42 then 42 else 1
", "\
import prim/machine (wrapping-add-u32)
export mask, twice, plus
prim plus: U32 -> U32 -> U32 spec (\\x y -> wrapping-add-u32 x y)
  llvm {
    %s = add i32 %0, %1
    ret i32 %s
  } justify verify

spec twice-spec: U32 -> U32
twice-spec x = wrapping-add-u32 x x
prim twice: U32 -> U32 spec twice-spec
  llvm {
    %s = add i32 %0, %0
    ret i32 %s
  } justify verify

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

const JUSTIFIED_DOUBLE: &str = "\
import prim/machine (wrapping-add-u32)
export twice
prim twice: U32 -> U32
  llvm {
    %s = add i32 %0, %0
    ret i32 %s
  } justify double-correct

proof double-correct: (x: U32) -> Eq (twice x) (wrapping-add-u32 x x)
double-correct x = by bv_decide
";

#[test]
fn a_proof_justified_primitive_requires_a_checked_statement() {
    let unproved = JUSTIFIED_DOUBLE.replace("proof double-correct", "axiom double-correct")
        .replace("double-correct x = by bv_decide", "");
    let refused = common::source_frontend::check_source_interfaces(&unproved, "counter.cinch")
        .err().expect("an axiom is not a proof of the primitive");
    assert!(refused.contains("requires a checked proof"), "{refused}");
    let reflexive = JUSTIFIED_DOUBLE.replace("(wrapping-add-u32 x x)", "(twice x)").replace("by bv_decide", "by refl");
    let refused = common::source_frontend::check_source_interfaces(&reflexive, "counter.cinch")
        .err().expect("the operation cannot justify itself by reflexivity");
    assert!(refused.contains("reflexive equation"), "{refused}");
    let variants = JUSTIFIED_DOUBLE.replace("  llvm {",
        "  llvm { ret i32 0 } when arch never-selected justify double-correct\n  llvm {");
    let mut target = cinch::core::TargetProfile::native();
    target.runtime_dispatch = true;
    for multi in [variants.clone(), variants.replacen("} justify double-correct", "} justify verify", 1)] {
        let refused = common::source_frontend::check_source_interfaces_profile(&multi, "counter.cinch", &target)
            .err().expect("an unselected implementation cannot reuse the selected body's proof");
        assert!(refused.contains("justifies only the selected primitive body"), "{refused}");
    }
    let wrong = JUSTIFIED_DOUBLE.replace("add i32", "sub i32");
    let refused = common::source_frontend::check_source_interfaces(&wrong, "counter.cinch")
        .err().expect("the checked statement does not hold on subtraction");
    assert!(refused.contains("Disproved"), "{refused}");
}

#[test]
fn a_proof_justified_primitive_binds_the_sealed_statement_without_source() {
    let (dir, object) = linked_with("module main\nimport text/util\nmain: Int\nmain = if twice 21 == 42 then 42 else 0\n",
        JUSTIFIED_DOUBLE);
    let package = object.parent().unwrap().join("build/package.cpk");
    let iface = cinch::interface::read_package(&package).unwrap().into_iter()
        .find(|(i, _)| i.module == "text/util").unwrap().0;
    assert!(iface.prim_proofs.iter().any(|p| p.name == "twice" && p.spec == "text/util.double-correct" && p.tier == "checked"));
    assert!(!iface.assumptions.declared.iter().any(|a| a.contains("double-correct")));
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    assert_eq!(actual.iter().find(|(k, _)| k == "run status").unwrap().1, b"Some(42)");
}

#[test]
fn a_law_justified_primitive_retains_its_assumption_without_sources() {
    let (dir, object) = linked_with("module main\nimport text/util\nmain: Int\nmain = if twice 21 == 42 then 42 else 0\n", "\
import prim/machine (wrapping-add-u32)
export twice
prim twice: U32 -> U32
  llvm {
    %s = add i32 %0, %0
    ret i32 %s
  } justify TwiceLaws/twice-law

signature TwiceLaws
  law twice-law: (x: U32) -> Eq (text/util/twice x) (wrapping-add-u32 x x)
");
    let package = object.parent().unwrap().join("build/package.cpk");
    let iface = cinch::interface::read_package(&package).unwrap().into_iter()
        .find(|(i, _)| i.module == "text/util").unwrap().0;
    assert!(iface.prim_proofs.is_empty());
    assert!(iface.sealed.iter().any(|f| f.kind == "prim" && f.name == "text/util.twice"
        && !f.sealed && f.receipt.tier == "assumed"));
    assert!(iface.assumptions.declared.iter().any(|law| law == "text/util.TwiceLaws.twice-law"));
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let result = cinch(dir.path(), cache.path(), &["build", "main.cinch", "-o", "app", "--package-object",
        object.to_str().unwrap(), "--dependency-checking", "interface"]);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    assert_eq!(Command::new(dir.path().join("app")).status().unwrap().code(), Some(42));
}

#[test]
fn an_imported_primitive_spec_uses_the_equation_named_by_the_receipt() {
    let manifest = UTIL_MANIFEST.replace("modules = [", "modules = [\n  { path = \"text/model.cinch\" },");
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        ("main.cinch", "module main\nimport text/util\nmain: Int\nmain = if double 21 == 42 then 42 else 0\n"),
        ("vendor/acme/util/0.1.0/package.toml", &manifest),
        ("vendor/acme/util/0.1.0/text/model.cinch", "\
import prim/machine as machine
export double-spec
wrapping-add-u32: U32 -> U32 -> U32
wrapping-add-u32 x y = x
spec double-spec: U32 -> U32
double-spec n = machine/wrapping-add-u32 n n
"),
        ("vendor/acme/util/0.1.0/text/util.cinch", "\
import text/model (double-spec)
export double
prim double: U32 -> U32 spec double-spec
  llvm {
    %sum = add i32 %0, %0
    ret i32 %sum
  } justify verify
"),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util_modules(&package, &cinch::core::TargetProfile::native(), &["text/model", "text/util"]);
    std::fs::remove_file(package.join("text/model.cinch")).unwrap();
    std::fs::remove_file(package.join("text/util.cinch")).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let result = cinch(dir.path(), cache.path(), &["build", "main.cinch", "-o", "app", "--package-object",
        object.to_str().unwrap(), "--dependency-checking", "interface"]);
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    assert_eq!(Command::new(dir.path().join("app")).status().unwrap().code(), Some(42));
}

#[test]
fn bounded_scalar_sum_handles_empty_borrows_and_wraparound() {
    let dir = project(&[("main.cinch", "\
module main
main: Int
main =
  let empty = scalar-sum-wrap32 (borrow (Nil: Vec 0 U32))
      total = scalar-sum-wrap32 (borrow (Cons 4294967295 (Cons 41 (Cons 2 Nil))))
  in if empty == 0 && total == 42 then 42 else 0
")]);
    let exe = common::build_executable(dir.path(), "main.cinch", "app").expect("compile borrowed sums");
    let result = Command::new(exe).env("CINCH_RC_DEBUG", "1").env("CINCH_LEAK_CHECK", "1").output().unwrap();
    assert_eq!(result.status.code(), Some(42), "{}", String::from_utf8_lossy(&result.stderr));
}

#[test]
fn transitive_divergence_is_opaque_in_consumer_headers_without_source() {
    let main = "\
module main
import text/util (wrap as indirect, safe)
main: Int
main = safe 42
";
    let (dir, object) = linked_with(main, "\
export wrap, safe
#[diverges]
spin: Nat -> Nat
spin n = spin n
wrap: Nat -> Nat
wrap n = spin n
safe: Int -> Int
safe n = n
");
    let package = object.parent().unwrap().join("build/package.cpk");
    let iface = cinch::interface::read_package(&package).unwrap().into_iter()
        .find(|(i, _)| i.module == "text/util").unwrap().0;
    assert!(iface.assertions.iter().any(|row| row.name == "wrap"
        && row.facts.iter().any(|fact| fact == "diverges=uncancellable")));
    assert!(iface.sealed.iter().any(|row| row.kind == "assertion" && row.name == "text/util.wrap" && row.sealed));
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let check = |source: &str| {
        std::fs::write(dir.path().join("main.cinch"), source).unwrap();
        let cache = tempfile::tempdir().unwrap();
        cinch(dir.path(), cache.path(), &["check", "main.cinch", "--package-object",
            object.to_str().unwrap(), "--dependency-checking", "interface"])
    };
    let ok = check(main);
    assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
    let bad = check(&format!("{main}\nproof wrong: Eq (indirect 0) (indirect 0)\nwrong = by refl\n"));
    let diagnostic = String::from_utf8_lossy(&bad.stderr);
    assert!(!bad.status.success() && diagnostic.contains("diverges"), "{diagnostic}");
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
proof use-flip: (b: Bool) -> not (not b) == b
use-flip b = flip-twice b
main: Int
main = 42
", "\
export same, flip-twice
proof same: (n: Nat) -> n == n
same n = by simp
proof flip-twice: (b: Bool) -> not (not b) == b
flip-twice b = not-not b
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

const MACHINE_UTIL: &str = "\
export advance
next-state: Bool -> Bool
next-state _ = True

advance: Bool -> Option Bool
advance state = if state then None else Some (next-state state)

machine Gate
  state = Bool
  init = False
  actions = [advance]
  max_states = 4

#[invariant(Gate)]
valid-state: Bool -> Bool
valid-state _ = True
";

#[test]
fn machine_body_commits_the_transition_kernel_and_not_source_positions() {
    let contract = |source: &str| {
        let ifaces = common::source_frontend::check_source_interfaces(source, "gate.cinch").unwrap();
        ifaces.iter().find(|iface| iface.module == "gate").unwrap().iface_hash()
    };
    let original = contract(MACHINE_UTIL);
    assert_ne!(original, contract(&MACHINE_UTIL.replace("max_states = 4", "max_states = 8")));
    assert_ne!(original, contract(&MACHINE_UTIL.replace("valid-state _ = True", "valid-state b = if b then True else True")));
    let liveness = format!("{MACHINE_UTIL}\n\
ready: Bool -> Bool
ready _ = True
done: Bool -> Bool
done _ = True
#[liveness(Gate, to = done, assume = ready)]
waiting: Bool -> Bool
waiting _ = True
");
    let live = contract(&liveness);
    for name in ["ready", "done"] {
        let changed = liveness.replace(&format!("{name} _ = True"), &format!("{name} b = if b then True else True"));
        assert_ne!(live, contract(&changed), "the claim depends on {name}");
    }
    assert_ne!(original, contract(&MACHINE_UTIL.replace("next-state _ = True", "next-state _ = False")));
    assert_eq!(original, contract(&format!("\n{MACHINE_UTIL}")));
}

#[test]
fn machine_body_explores_the_linked_transition_without_source() {
    let main = "\
module main
import text/util as gate
advance: Bool -> Option Bool
advance _ = None
#[invariant(Gate)]
safe: Bool -> Bool
safe _ = True
main: Int
main = case gate/advance False of
  Some True -> 42
  _ -> 0
";
    let (dir, object) = linked_with(main, MACHINE_UTIL);
    let package = object.parent().unwrap().join("build/package.cpk");
    let iface = cinch::interface::read_package(&package).unwrap().into_iter()
        .find(|(i, _)| i.module == "text/util").unwrap().0;
    assert!(iface.contracts.iter().any(|c| c.kind == "machine/Invariant" && c.name == "valid-state"
        && c.formula == "text/util.Gate: always (valid-state)"));
    assert!(iface.sealed.iter().any(|f| f.name == "text/util.valid-state" && f.kind == "contract" && f.sealed));
    assert!(iface.sealed.iter().any(|f| f.name == "text/util.Gate" && f.kind == "machine"
        && f.sealed && f.receipt.tier == "explored"));
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    assert_eq!(actual.iter().find(|(k, _)| k == "run status").unwrap().1, b"Some(42)");
    let consumer = cinch::interface::read_package(&dir.path().join("build/main.cpk")).unwrap();
    let iface = &consumer.iter().find(|(i, _)| i.module == "main").unwrap().0;
    assert!(iface.contracts.iter().any(|c| c.name == "safe" && c.formula == "text/util.Gate: always (safe)"));
    std::fs::write(dir.path().join("main.cinch"), main.replace("safe _ = True", "safe state = if state then False else True")).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let refused = cinch(dir.path(), cache.path(), &["check", "main.cinch", "--package-object",
        object.to_str().unwrap(), "--dependency-checking", "interface"]);
    let diagnostic = String::from_utf8_lossy(&refused.stderr);
    assert!(!refused.status.success() && diagnostic.contains("temporal safety violation")
        && diagnostic.contains("safe"), "{diagnostic}");
}

const SPEC_HELPERS: &str = "\
export choose

private-flag: Bool -> Bool
private-flag True = True
private-flag False = False

forward: Bool -> Bool
forward value = private-flag value

spec choose: Bool -> Bool
choose value = forward value

unrelated: Bool -> Bool
unrelated _ = True
";

#[test]
fn transparent_dependencies_but_not_unrelated_helpers_change_the_contract() {
    let contract = |source: &str| {
        let ifaces = common::source_frontend::check_source_interfaces(source, "helper.cinch").unwrap();
        ifaces.iter().find(|iface| iface.module == "helper").unwrap().iface_hash()
    };
    let original = contract(SPEC_HELPERS);
    assert_ne!(original, contract(&SPEC_HELPERS.replace("private-flag True = True", "private-flag True = False")));
    assert_eq!(original, contract(&SPEC_HELPERS.replace("unrelated _ = True", "unrelated _ = False")));
    assert_eq!(original, contract(&format!("\n\n{SPEC_HELPERS}")));
}

#[test]
fn transparent_dependencies_cross_sibling_modules_without_source() {
    let manifest = UTIL_MANIFEST.replace("modules = [", "modules = [\n  { path = \"text/model.cinch\" },");
    let main = "\
module main
import text/util (choose)
forward: Bool -> Bool
forward _ = False
proof chosen: choose True == True
chosen = by simp
main: Int
main = 42
";
    let dir = project(&[
        ("package.toml", APP_MANIFEST),
        ("main.cinch", main),
        ("vendor/acme/util/0.1.0/package.toml", &manifest),
        ("vendor/acme/util/0.1.0/text/model.cinch", "\
export forward
infixr 6 <+>
(<+>): Bool -> Bool -> Bool
(<+>) True _ = True
(<+>) False other = other
forward: Bool -> Bool
forward value = value <+> False
"),
        ("vendor/acme/util/0.1.0/text/util.cinch", "\
import text/model as model
export choose
spec choose: Bool -> Bool
choose value = model/forward value
"),
    ]);
    let package = dir.path().join("vendor/acme/util/0.1.0");
    let object = build_util_modules(&package, &cinch::core::TargetProfile::native(), &["text/model", "text/util"]);
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    for module in ["model", "util"] {
        std::fs::remove_file(package.join(format!("text/{module}.cinch"))).unwrap();
    }
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_eq!(actual.iter().find(|(k, _)| k == "run status").unwrap().1, b"Some(42)");
    assert_same(&expected, &actual);
}

#[test]
fn transparent_equations_keep_clause_order_and_definition_site() {
    let util = SPEC_HELPERS.replace("choose value = forward value",
        "spec local-flag: Bool\nlocal-flag = forward True\nchoose True = local-flag\nchoose _ = False");
    let main = "\
module main
import text/util as flags

local-flag: Bool
local-flag = False
private-flag: Bool -> Bool
private-flag _ = False

proof chosen: flags/choose True == True
chosen = by simp

main: Int
main = 42
";
    let (dir, object) = linked_with(main, &util);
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

export Event, Click, Close, Status, Ready, Done, observe, make-click
make-click: Int -> Event
make-click n = Click n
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
main = observe (make-click 32) + observe Close + observe (Another 0)
", OPEN_EVENTS);
    let package = object.parent().unwrap().join("build/package.cpk");
    let iface = cinch::interface::read_package(&package).unwrap().into_iter()
        .find(|(i, _)| i.module == "text/util").unwrap().0;
    // Both the producer and the pattern match need finalization, even
    // though the object can already link using symbolic tags.
    assert_eq!(iface.to_json().matches("\"DWorld\"").count(), 2);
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

#[test]
fn staged_quotes_keep_the_producers_private_names_and_the_splices_outer_scope() {
    let (dir, object) = linked_with(r#"module main
import text/util (answer-decl)
import meta/compiler (decl)
hidden: Bool
hidden = False
meta rule emit = do
  m <- meta/modules { path = module-path "main" }
  insert compiler/ValueDecl (decl/here (answer-decl [| 2 |]))
main: Int
main = answer 0
"#, "\
export answer-decl
hidden: Int
hidden = 40
meta answer-decl: Code Int -> ValueDeclAst
meta answer-decl n = quote-value
  answer: Int -> Int
  answer n = hidden + $([| $(n) |]) + n
");
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    assert_eq!(actual.iter().find(|(key, _)| key == "run status").unwrap().1, b"Some(42)");
}

#[test]
fn staged_quote_failure_names_the_template_after_the_producer_is_removed() {
    let (dir, object) = linked_with(r#"module main
import text/util (bad)
import meta/compiler (decl)
wrong: Int
wrong = 42
meta rule emit = do
  m <- meta/modules { path = module-path "main" }
  insert compiler/ValueDecl (decl/here bad)
main: Int
main = answer
"#, "\
export bad
wrong: Bool
wrong = False
meta bad: ValueDeclAst
meta bad = quote-value
  answer: Int
  answer = wrong
");
    let check = |mode: &str| {
        let cache = tempfile::tempdir().unwrap();
        let result = cinch(dir.path(), cache.path(), &["check", "main.cinch", "--package-object",
            object.to_str().unwrap(), "--dependency-checking", mode]);
        assert!(!result.status.success(), "the package's Bool must not resolve to the consumer's Int");
        String::from_utf8(result.stderr).unwrap()
    };
    let source = check("source");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let imported = check("interface");
    assert_eq!(source, imported);
    assert!(imported.contains("acme/util/text/util.cinch:7:") && imported.contains("in expansion of")
        && imported.contains("bad") && imported.contains("Bool") && imported.contains("Int"), "{imported}");
}

#[test]
fn staged_instance_first_demand_after_header_admission_uses_the_original_dictionary() {
    let (dir, object) = linked_with("\
module main
import text/util
#[invariant(Gate)]
closed: Bool -> Bool
closed bit = if bit then False else True
main: Int
main = case advance False of
  Some True -> 42
  _ -> 0
", "\
export advance
signature Next a
  step: a -> Option a
instance NextBool: Next Bool
  step False = Some True
  step True = None
advance: Bool -> Option Bool
advance bit = step bit
machine Gate
  state = Bool
  init = False
  actions = [advance]
  max_states = 4
");
    let check = |mode: &str| {
        let cache = tempfile::tempdir().unwrap();
        let result = cinch(dir.path(), cache.path(), &["check", "main.cinch", "--package-object",
            object.to_str().unwrap(), "--dependency-checking", mode]);
        assert!(!result.status.success(), "the transition must reach True");
        String::from_utf8(result.stderr).unwrap()
    };
    let source = check("source");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let imported = check("interface");
    assert_eq!(source, imported);
    assert!(imported.contains("temporal safety violation") && imported.contains("closed")
        && imported.contains("State 1"), "{imported}");
}

#[test]
fn staged_instance_uses_packaged_clauses_and_inherited_defaults() {
    let util = "\
export Shape, Square, Circle, Score, score, bonus
data Shape | Square Int | Circle Int
signature Score a
  score: a -> Int
  bonus: a -> Int
  bonus _ = 2
private-step: Int -> Int
private-step x = x + 1
instance ShapeScore: Score Shape
  score (Square x) = private-step x
  score (Circle _) = 0
";
    let (dir, object) = linked_with(r#"module main
import text/util
import meta/compiler (decl)
private-step: Int -> Int
private-step _ = 0
meta selected: ValueDeclAst
meta selected = if score (Square 39) == 40 && bonus (Circle 1) == 2 && score (Circle 1) == 0
  then quote-value { total: Int; total = score (Square 39) + bonus (Circle 1) }
  else quote-value { total: Int; total = 1 }
meta rule emit = do
  m <- meta/modules { path = module-path "main" }
  insert compiler/ValueDecl (decl/here selected)
main: Int
main = total
"#, util);
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    assert_eq!(actual.iter().find(|(key, _)| key == "run status").unwrap().1, b"Some(42)");
}

#[test]
fn world_methods_finalize_explicit_and_default_slots_without_sources() {
    let util = r#"open data Event (scope = world) | Click Int
export Event, Click, Score, score, bonus
signature Score a
  score: a -> Int
  bonus: a -> Event -> Int
  bonus _ e = case e of
    Click x -> x
    _ -> 2
instance ScoreEvent: Score Event
  score (Click n) = n
  score _ = 40
"#;
    let (dir, object) = linked_with(r#"module main
import text/util
import meta/compiler (decl)
extend Event | Extra

meta selected: ValueDeclAst
meta selected = if score Extra == 40 && bonus Extra Extra == 2
  then quote-value { total: Int; total = score Extra + bonus Extra Extra }
  else quote-value { total: Int; total = 1 }

meta rule emit = do
  m <- meta/modules { path = module-path "main" }
  insert compiler/ValueDecl (decl/here selected)

main: Int
main = total
"#, util);
    let package = object.parent().unwrap().join("build/package.cpk");
    let iface = cinch::interface::read_package(&package).unwrap().into_iter()
        .find(|(i, _)| i.module == "text/util").unwrap().0;
    assert_eq!(iface.to_json().matches("\"DWorld\"").count(), 2);
    let expected = linked_outputs(dir.path(), &object, "source", "module");
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let actual = linked_outputs(dir.path(), &object, "interface", "module");
    assert_same(&expected, &actual);
    assert_eq!(actual.iter().find(|(key, _)| key == "run status").unwrap().1, b"Some(42)");
}

#[test]
fn an_unsupported_world_template_refuses_import_not_the_source_build() {
    let util = format!("{OPEN_EVENTS}
score: Event -> Int
score e = case e of
  Click n -> eval [| 2 |]
  _ -> 0
");
    let (dir, object) = linked_with("module main\nimport text/util\nmain: Int\nmain = observe Close\n", &util);
    std::fs::remove_file(dir.path().join("vendor/acme/util/0.1.0/text/util.cinch")).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let refused = cinch(dir.path(), cache.path(), &["check", "main.cinch", "--package-object",
        object.to_str().unwrap(), "--dependency-checking", "interface"]);
    assert!(!refused.status.success());
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(stderr.contains("text/util.score: open-type template"), "{stderr}");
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
    // An unmarked proposition has no explicit proof receipt. Supporting
    // sealed equalities must not admit its unsealed counterpart.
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
    let mut command = Command::new(common::compiler_executable());
    command
        .current_dir(dir)
        .args(["build", "main.cinch", "-o", "bin", "--package-object", object.to_str().unwrap(), "--dependency-checking", "interface"])
        .env_remove("CINCH_BASE")
        .env_remove("CINCH_STDLIB")
        .env_remove("CINCH_NO_QUERY_CACHE")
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
        Command::new(common::compiler_executable())
            .current_dir(dir.path())
            .args(args)
            .args(["--package-object", object.to_str().unwrap(), "--dependency-checking", checking])
            .env_remove("CINCH_BASE")
            .env_remove("CINCH_STDLIB")
            .env_remove("CINCH_NO_QUERY_CACHE")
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
            stderr.contains("diverge"),
            "{tag}: expected diverges diagnostic; stderr:\n{stderr}"
        );
    }
}

#[test]
fn a_source_removed_dependency_propagates_cancellable_scope_param_and_opaque_class() {
    let util = "\
export Div, div-m, wrap-bg, wrap-opaque, run-bg, Runner, run-m, Runner_Bool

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

wrap-bg: (Div a, Runtime r) => a %1 -> [IO r, Async r, Cancel r] Int
wrap-bg x = withScope (\\s -> let h = spawn s (\\() -> (Ok (let _ = div-m x in ()): Result Int Unit)) in case joinAllOrCancel s h of Ok _ -> 0; Err _ -> 0)

wrap-opaque: Runtime r => Bool -> [Async r, Cancel r] Int
wrap-opaque b = with-background (let d = if b then Div_BoxA else Div_BoxB in with (dict = d) in let _ = div-m Box0 in ()) 0

run-bg: forall (r: Region) (e: Row). (Runtime r, Concurrent e) => (Unit -> [..e] Unit) -> [Async r, Cancel r, ..e] Int
run-bg g = with-background (g ()) 0

signature Runner a
  run-m: a -> (Unit -> Unit) -> Int

instance Runner_Bool: Runner Bool
  run-m _ g = let _ = g () in 0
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
main = with-background (let _ = run-m True (\\() -> spin ()) in ()) 0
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
            stderr.contains("diverge"),
            "{tag}: expected diverges diagnostic; stderr:\n{stderr}"
        );
    }
}

#[test]
fn a_source_removed_dependency_generic_class_method_hof_wrapper_refuses_diverges() {
    let util = "\
export Runner, run-item, apply-hof, generic-wrapper

signature Runner a
  run-item: a -> (Unit -> Unit) -> Int

apply-hof: forall a b. (a -> b) -> a -> b
apply-hof k x = k x

generic-wrapper: forall a. Runner a => a -> (Unit -> Unit) -> Int
generic-wrapper c f = apply-hof (run-item c) f
";
    let main_src = "\
import text/util (Runner, run-item, generic-wrapper)

data Bad | Bad0: Bad

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Runner_Bad: Runner Bad
  run-item _ g = let _ = g () in 0

main: [IO r] Int
main = with-background (let _ = generic-wrapper Bad0 (\\() -> spin ()) in ()) 0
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
        stderr.contains("diverge"),
        "expected diverges diagnostic; stderr:\n{stderr}"
    );
}

#[test]
fn a_source_removed_dependency_eta_class_method_and_hof_wrappers_refuse_diverges() {
    let util = "\
export Runner, run-item, apply-hof, ignore-first, generic-wrapper-eta, eta-wrapper

signature Runner a
  run-item: forall (e: Row). a -> (Unit -> [..e] Unit) -> [..e] Int

apply-hof: forall a b (e: Row). (a -> [..e] b) -> a -> [..e] b
apply-hof k x = k x

ignore-first: forall a b. a -> b -> b
ignore-first _ b = b

generic-wrapper-eta: forall a (e: Row). Runner a => a -> (Unit -> [..e] Unit) -> [..e] Int
generic-wrapper-eta c = \\g -> run-item c g

eta-wrapper: forall a (e: Row). Runner a => a -> (Unit -> [..e] Unit) -> [..e] Int
eta-wrapper c = run-item c
";
    let header = "\
import text/util (Runner, run-item, apply-hof, ignore-first, generic-wrapper-eta, eta-wrapper)

data Bad | Bad0: Bad

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Runner_Bad: Runner Bad
  run-item _ g = let _ = g () in 0

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

noop: (Unit -> Unit) -> Int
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
        ("generic-wrapper-eta", "main: [IO r] Int\nmain = with-background (let _ = generic-wrapper-eta Bad0 (\\() -> spin ()) in ()) 0\n"),
        ("eta-wrapper", "main: [IO r] Int\nmain = with-background (let _ = eta-wrapper Bad0 (\\() -> spin ()) in ()) 0\n"),
        ("apply-hof-eta-wrapper", "main: [IO r] Int\nmain = with-background (let _ = apply-hof (eta-wrapper Bad0) (\\() -> spin ()) in ()) 0\n"),
        ("apply-hof-ignore-first-bad", "main: [IO r] Int\nmain = with-background (let _ = apply-hof (ignore-first noop run-bg) (\\() -> spin ()) in ()) 0\n"),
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
            stderr.contains("diverge"),
            "{tag}: expected diverges diagnostic; stderr:\n{stderr}"
        );
    }

    std::fs::write(
        dir.path().join("main.cinch"),
        format!("{header}\nmain: [IO r] Int\nmain = with-background (let _ = apply-hof (ignore-first run-bg noop) (\\() -> spin ()) in ()) 0\n"),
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
  run-item: a -> (Unit -> Unit) -> Int

wrap-hof-partial: forall a b c (e: Row). ((a -> [..e] b) -> [..e] c) -> (Int -> a -> [..e] b) -> [..e] c
wrap-hof-partial f h = f (h 0)

call-with-bg-hof: forall a (e: Row). (((Unit -> Unit) -> Int) -> [..e] a) -> [..e] a
call-with-bg-hof k = k (\\g -> let _ = g () in 0)

call-with-run-item: forall a b (e: Row). Runner a => a -> (((Unit -> Unit) -> Int) -> [..e] b) -> [..e] b
call-with-run-item x k = k (run-item x)
";
    let header = "\
import text/util (Runner, run-item, wrap-hof-partial, call-with-bg-hof, call-with-run-item)

data Bad | Bad0: Bad

#[diverges]
spin: Unit -> Unit
spin u = spin u

instance Runner_Bad: Runner Bad
  run-item _ g = let _ = g () in 0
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
            "main: [IO r] Int\nmain = with-background (let _ = wrap-hof-partial (\\k -> k (\\() -> spin ())) (\\_ g -> let _ = g () in 0) in ()) 0\n",
        ),
        (
            "call-with-bg-hof",
            "main: [IO r] Int\nmain = with-background (let _ = call-with-bg-hof (\\f -> f (\\() -> spin ())) in ()) 0\n",
        ),
        (
            "call-with-run-item",
            "main: [IO r] Int\nmain = with-background (let _ = call-with-run-item Bad0 (\\f -> f (\\() -> spin ())) in ()) 0\n",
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
            stderr.contains("diverge"),
            "{tag}: expected diverges diagnostic; stderr:\n{stderr}"
        );
    }

    std::fs::write(
        dir.path().join("main.cinch"),
        format!("{header}\nmain: [IO r] Int\nmain = with-background (let _ = call-with-bg-hof (\\f -> f (\\() -> ())) in ()) 0\n"),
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

noop: (Unit -> Unit) -> Int
noop _ = 0

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0

ret-picker: (((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int)) -> ((Unit -> Unit) -> Int)
ret-picker p = p noop run-bg

ret-sel: forall a. Selector a => a -> ((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int) -> ((Unit -> Unit) -> Int)
ret-sel s f1 f2 = select-fn s f1 f2

wrap-cap: forall a b c (e1: Row) (e2: Row). ((a -> [..e1] b) -> [..e2] c) -> (a -> [..e1] b) -> [..e2] c
wrap-cap f h = f (\\x -> h x)

call-with-spin-hof: forall a (e: Row). ((((Unit -> Unit) -> Int) -> Int) -> [..e] a) -> [..e] a
call-with-spin-hof k = k (\\g -> apply-hof g (\\() -> spin-util ()))

call-with-opaque-cb: forall a. OpCls a => ((Unit -> Unit) -> Int) -> a -> Int
call-with-opaque-cb k x = k (\\() -> my-op x)

priv-runner: (((Unit -> Unit) -> Int) -> Int) -> ((Unit -> Unit) -> Int) -> Int
priv-runner k h = k (\\g -> h g)

use-priv-wrap: (((Unit -> Unit) -> Int) -> Int) -> Int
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
            "main: [IO r] Int\nmain = with-background (let _ = apply-hof (ret-picker (\\_ b -> b)) (\\() -> spin ()) in ()) 0\n",
        ),
        (
            "ret-sel-main-instance",
            "main: [IO r] Int\nmain = with-background (let _ = apply-hof (ret-sel SelSecond0 noop run-bg) (\\() -> spin ()) in ()) 0\n",
        ),
        (
            "wrap-cap",
            "main: [IO r] Int\nmain = with-background (let _ = wrap-cap id-fn run-bg (\\() -> spin ()) in ()) 0\n",
        ),
        (
            "call-with-spin-hof",
            "main: [IO r] Int\nmain = with-background (let _ = call-with-spin-hof (\\f -> f (\\g -> let _ = g () in 0)) in ()) 0\n",
        ),
        (
            "call-with-opaque-cb",
            "main: [IO r] Int\nmain = with-background (let _ = call-with-opaque-cb (\\cb -> let _ = cb () in 0) BadOp0 in ()) 0\n",
        ),
        (
            "use-priv-wrap",
            "main: [IO r] Int\nmain = with-background (let _ = use-priv-wrap (\\f -> f (\\() -> spin ())) in ()) 0\n",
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
            "{header}\nmain: [IO r] Int\nmain = with-background (\n  let _ = wrap-m SelFirst0 run-bg noop (\\f -> f (\\() -> ())) in\n  let _ = wrap-m SelSecond0 run-bg noop (\\f -> f (\\() -> spin ())) in\n  ()) 0\n"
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

call-poly-clos: forall a. a -> ((Unit -> Unit) -> Int) -> Int
call-poly-clos _ k =
  let h = \\x -> k x in
  h (\\() -> spin-util ())

effect GetFn
  get-fn: Unit -> [GetFn] (Unit -> Unit)

run-eff-spin: (((Unit -> Unit) -> Int) -> Int) -> Int
run-eff-spin use-k = handle (let f = get-fn () in use-k (\\g -> let _ = g (f ()) in 0)) with (handler GetFn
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

invoke-outer: forall a (r: Region). (Outer a, Runtime r) => a %1 -> [IO r, Async r, Cancel r] Int
invoke-outer x = withScope (\\s -> let h = spawn s (\\() -> (Ok (outer-run x): Result Int Unit)) in case joinAllOrCancel s h of Ok _ -> 0; Err _ -> 0)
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

run-bg: (Unit -> Unit) -> Int
run-bg g = let _ = g () in 0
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
            "main: [IO r] Int\nmain = with-background (let f = unwrap-fn (WrapOf (YesFn (FnBoxOf (\\() -> spin ())))) in f ()) 0\n",
        ),
        (
            "repr-niche",
            "main: [IO r] Int\nmain = with-background (case pick-opt True (\\() -> spin ()) of\n  NoFn -> ()\n  YesFn (FnBoxOf f) -> f ()) 0\n",
        ),
        (
            "poly-clos",
            "main: [IO r] Int\nmain = with-background (let _ = call-poly-clos 42 run-bg in ()) 0\n",
        ),
        (
            "eff-handler",
            "main: [IO r] Int\nmain = with-background (let _ = run-eff-spin (\\apply -> apply (\\x -> x)) in ()) 0\n",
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
            "{header}\nmain: [IO r] Int\nmain =\n  let _ = invoke-outer (BoxOf OkTok0) in\n  with-background (case pick-opt True ok-cb of\n    NoFn -> ()\n    YesFn (FnBoxOf f) -> f ()) 0\n"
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
            "main: [IO r] Int\nmain = with-background (let f = run-eff-ty-arg () in f ()) 0\n",
        ),
        (
            "run-mut",
            "main: [IO r] Int\nmain = with-background (let f = run-mut-cb () in f ()) 0\n",
        ),
        (
            "join-all",
            "main: [IO r] Int\nmain = with-background (let f = join-cb () in f ()) 0\n",
        ),
        (
            "cell-helper",
            "main: [IO r] Int\nmain = with-background (case make-cell-pair () of\n  CellBoxOf f -> f ()) 0\n",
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
            "{header}\nmain: [IO r] Int\nmain = with-background (\n  let f_eff = run-eff-ty-arg-ok () in\n  let f1 = run-mut-cb-ok () in\n  let f3 = join-cb-ok () in\n  case make-cell-pair-ok () of\n    CellBoxOf f4 -> let _ = f_eff () in let _ = f1 () in let _ = f3 () in f4 ()) 0\n"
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
