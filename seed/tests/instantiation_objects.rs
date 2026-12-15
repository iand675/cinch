//! Instantiation objects (design/interface-checking.md section 4.9): a
//! package's polymorphic unit called at a class vector no package object
//! defines is instantiated from the package's template into an object of
//! its own, cached by content, linked once however many objects demand it.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const UTIL_MANIFEST: &str =
    "schema = 2\nname = \"acme/util\"\nversion = \"0.1.0\"\n\nmodules = [\n  { path = \"text/util.cinch\" },\n]\n";

/// A package whose dictionary-taking `total` its object defines at no
/// class vector at all: nothing in it calls `total`.
fn util_src() -> &'static str {
    common::cinch_corpus::source("instantiation_objects", "util")
}

/// The program's manifest: `main`, a path dependency on `acme/util` at
/// `lib/util`, and one on each package `dependencies` names (package name,
/// directory relative to the project).
fn app_manifest(dependencies: &[(String, String)]) -> String {
    let mut text = String::from(
        "schema = 2\nname = \"demo/app\"\nversion = \"0.1.0\"\n\nmodules = [\n  { path = \"main.cinch\" },\n]\n\n[dependencies]\n\"acme/util\" = { path = \"lib/util\" }\n",
    );
    for (name, dir) in dependencies {
        text.push_str(&format!("\"acme/{name}\" = {{ path = \"{dir}\" }}\n"));
    }
    text
}

fn a_src() -> &'static str {
    common::cinch_corpus::source("instantiation_objects", "a")
}

fn b_src() -> &'static str {
    common::cinch_corpus::source("instantiation_objects", "b")
}

/// A package's manifest: one module, and a path dependency on each of
/// `dependencies` (package name, directory relative to this one).
fn manifest(name: &str, module: &str, dependencies: &[(&str, &str)]) -> String {
    let mut text = format!(
        "schema = 2\nname = \"acme/{name}\"\nversion = \"0.1.0\"\n\nmodules = [\n  {{ path = \"{module}.cinch\" }},\n]\n"
    );
    for (dep, dir) in dependencies {
        text.push_str(&format!(
            "\n[dependencies]\n\"{dep}\" = {{ path = \"{dir}\" }}\n"
        ));
    }
    text
}

fn write_files(root: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

/// `cinch` in `dir` with the caches under `caches`.
fn cinch(dir: &Path, caches: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(dir)
        .args(args)
        .env_remove("CINCH_BASE")
        .env_remove("CINCH_STDLIB")
        .env("CINCH_NO_QUERY_CACHE", "1")
        .env("CINCH_DEBUG_INSTANTIATION", "1")
        .env("CINCH_SHARED_CACHE", caches.join("shared"))
        .env("CINCH_STORE", caches.join("store"))
        .output()
        .expect("run cinch")
}

fn ok(result: Output, what: &str) -> String {
    let stderr = String::from_utf8_lossy(&result.stderr).into_owned();
    assert_eq!(result.status.code(), Some(0), "{what}: {stderr}");
    stderr
}

/// A project of `main` whose `package.toml` depends on `acme/util` by path
/// (`lib/util`), plus the packages `extra` names in `packages/`, each
/// depending on `acme/util` by path too. Nothing is vendored: an
/// interface-checked build follows the declared path dependencies
/// (design/package-management.md, "Sources"). `acme/util`'s package object
/// is built from its source: the project and the object.
fn project(main: &str, util: &str, extra: &[(&str, &str, &str)], caches: &Path) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("project dir");
    let declared: Vec<(String, String)> = extra
        .iter()
        .map(|(name, _, _)| ((*name).to_string(), format!("packages/{name}")))
        .collect();
    let manifest_text = app_manifest(&declared);
    write_files(dir.path(), &[
        ("package.toml", &manifest_text),
        ("main.cinch", main),
        ("lib/util/package.toml", UTIL_MANIFEST),
        ("lib/util/text/util.cinch", util),
    ]);
    for (name, module, source) in extra {
        write_files(&dir.path().join(format!("packages/{name}")), &[
            ("package.toml", &manifest(name, module, &[("acme/util", "../../lib/util")])),
            (&format!("{module}.cinch"), source),
        ]);
    }
    let util = build_util(dir.path(), caches);
    (dir, util)
}

/// Build `acme/util`'s package object from its current source.
fn build_util(project: &Path, caches: &Path) -> PathBuf {
    let package = project.join("lib/util");
    let object = package.join("util.o");
    ok(
        cinch(&package, caches, &["emit-object", "text/util.cinch", "-o", object.to_str().unwrap(), "--package-module", "text/util"]),
        "build util",
    );
    object
}

/// Build the package object of `module` (package `name`, from `source`)
/// in its own directory under `project`, linking `util` and checked from
/// its interface: `<name>.o` beside `build/package.cpk`. The package
/// declares its `acme/util` dependency by path, and an interface-checked
/// build follows it to `lib/util` for the manifest alone.
fn build_package(project: &Path, caches: &Path, name: &str, module: &str, source: &str, util: &Path, scope: &str) -> PathBuf {
    let package = project.join("packages").join(name);
    write_files(&package, &[
        ("package.toml", &manifest(name, module, &[("acme/util", "../../lib/util")])),
        (&format!("{module}.cinch"), source),
    ]);
    let object = package.join(format!("{name}.o"));
    let source = format!("{module}.cinch");
    let args = [
        "emit-object", source.as_str(), "-o", object.to_str().unwrap(), "--package-module", module,
        "--package-object", util.to_str().unwrap(), "--dependency-checking", "interface", "--lowering-scope", scope,
    ];
    ok(cinch(&package, caches, &args), &format!("build {module}"));
    object
}

/// Build and run `main.cinch` in `dir` linking `objects`, checked from
/// their interfaces: the run's exit code and the build's stderr.
fn build_and_run(dir: &Path, caches: &Path, objects: &[&Path], scope: &str) -> (Option<i32>, String) {
    let stderr = build(dir, caches, objects, scope);
    let run = Command::new(dir.join("bin")).output().expect("run the program");
    (run.status.code(), stderr)
}

/// Build `main.cinch` in `dir` linking `objects` and return the build's
/// stderr, with the query cache switched off: every build checks and
/// instantiates afresh.
fn build(dir: &Path, caches: &Path, objects: &[&Path], scope: &str) -> String {
    build_with_cache(dir, caches, objects, scope, false)
}

/// The same build, reusing and storing the query cache when `cache` holds:
/// a second identical build then reuses its IR and the objects it linked.
fn build_with_cache(dir: &Path, caches: &Path, objects: &[&Path], scope: &str, cache: bool) -> String {
    let mut args = vec!["build", "main.cinch", "-o", "bin"];
    for o in objects {
        args.extend(["--package-object", o.to_str().unwrap()]);
    }
    args.extend(["--dependency-checking", "interface", "--lowering-scope", scope]);
    let mut command = Command::new(env!("CARGO_BIN_EXE_cinch"));
    command.current_dir(dir).args(&args);
    if !cache {
        // The variable's presence alone switches the cache off.
        command.env("CINCH_NO_QUERY_CACHE", "1");
    }
    let result = command
        .env_remove("CINCH_BASE")
        .env_remove("CINCH_STDLIB")
        .env_remove("CINCH_BASE_ARTIFACT")
        .env("CINCH_DEBUG_BASE_ARTIFACT", "1")
        .env("CINCH_DEBUG_INSTANTIATION", "1")
        .env("CINCH_SHARED_CACHE", caches.join("shared"))
        .env("CINCH_STORE", caches.join("store"))
        .output()
        .expect("run cinch");
    ok(result, "build the program")
}

/// The instantiation objects' directories in the cache, by key.
fn instantiations(caches: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(caches.join("shared").join("instantiation"))
        .map(|dir| dir.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default();
    out.sort();
    out
}

/// Count linked copies, not entry points. With dead stripping, two
/// callers of the closure accessor can keep the worker but not the
/// direct entry. A second definition of any entry is still a duplicate.
fn symbol_rows(object: &Path, symbol: &str) -> (usize, bool) {
    let listing = Command::new("nm").arg(object).output().expect("nm");
    assert!(listing.status.success(), "nm: {}", String::from_utf8_lossy(&listing.stderr));
    let text = String::from_utf8_lossy(&listing.stdout);
    let mut definitions = std::collections::BTreeMap::<&str, usize>::new();
    let mut undefined = false;
    for line in text.lines() {
        let mut parts = line.split_whitespace().rev();
        let (Some(name), Some(kind)) = (parts.next(), parts.next()) else { continue };
        let name = name.trim_start_matches('_');
        let Some(entry) = name.strip_prefix(symbol) else { continue };
        if !entry.is_empty() && !entry.starts_with(['.', '#']) { continue; }
        assert!(matches!(entry, "" | "#tail" | "#cc" | ".app" | ".tapp" | ".object-closure" | ".clo" | ".clo#h"),
            "unrecognized entry {name} in {}", object.display());
        if kind == "U" {
            undefined = true;
        } else if !matches!(entry, ".clo" | ".clo#h") {
            *definitions.entry(entry).or_default() += 1;
        }
    }
    (definitions.values().copied().max().unwrap_or(0), undefined)
}

#[test]
fn a_dictionary_taking_function_runs_at_several_class_vectors_from_its_interface() {
    let caches = tempfile::tempdir().unwrap();
    let main = common::cinch_corpus::source("instantiation_objects", "a_dictionary_taking_function_runs_at_several_class_vectors_from_its_interface");
    let (dir, util) = project(main, util_src(), &[], caches.path());
    // `total (Square 2)` is 4 + 4 + 1 and `total 3` is 30 + 30 + 1: `total`
    // at `O` and at `T`, neither of which the package's object defines.
    let (code, stderr) = build_and_run(dir.path(), caches.path(), &[&util], "whole");
    assert_eq!(code, Some(70), "{stderr}");
    assert!(stderr.contains("stored text/util.total@O") && stderr.contains("stored text/util.total@T"), "{stderr}");
    // The program only references the copies.
    let ir = std::fs::read_to_string(dir.path().join("bin.ll")).unwrap();
    for copy in ["text/util.total@O", "text/util.total@T"] {
        assert!(ir.contains(&format!("@\"{copy}")), "the program references {copy}");
        assert!(!ir.lines().any(|l| l.starts_with("define") && l.contains(&format!("@\"{copy}"))), "the program defines no part of {copy}");
    }
}

#[test]
fn two_packages_demanding_one_copy_link_exactly_one() {
    let caches = tempfile::tempdir().unwrap();
    let main = common::cinch_corpus::source("instantiation_objects", "two_packages_demanding_one_copy_link_exactly_one");
    let (dir, util) = project(main, util_src(), &[("a", "text/a", a_src()), ("b", "text/b", b_src())], caches.path());
    let a = build_package(dir.path(), caches.path(), "a", "text/a", a_src(), &util, "whole");
    let b = build_package(dir.path(), caches.path(), "b", "text/b", b_src(), &util, "whole");
    // Each package calls `total` at `O` and embeds no copy: it records the
    // demand and references the name.
    for (object, name) in [(&a, "a"), (&b, "b")] {
        assert_eq!(symbol_rows(object, "text/util.total@O"), (0, true), "{name}.o references the copy and defines none");
    }
    // 9 + 8 + 61.
    let (code, stderr) = build_and_run(dir.path(), caches.path(), &[&util, &a, &b], "whole");
    assert_eq!(code, Some(78), "{stderr}");
    for copy in ["text/util.total@O", "text/util.total@T"] {
        let providers: usize = instantiations(caches.path()).iter()
            .map(|dir| symbol_rows(&dir.join("instantiation.o"), copy).0).sum();
        assert_eq!(providers, 1, "one instantiation object supplies {copy}");
    }
    assert_eq!(symbol_rows(&dir.path().join("bin"), "text/util.total@O").0, 1, "the program links one copy of the packages' demand");
    assert_eq!(symbol_rows(&dir.path().join("bin"), "text/util.total@T").0, 1, "and one of its own");
}

#[test]
fn a_second_build_reuses_the_instantiation_object() {
    let caches = tempfile::tempdir().unwrap();
    let main = common::cinch_corpus::source("instantiation_objects", "a_second_build_reuses_the_instantiation_object_2");
    let (dir, util) = project(main, util_src(), &[], caches.path());
    let (code, first) = build_and_run(dir.path(), caches.path(), &[&util], "whole");
    assert_eq!(code, Some(9), "{first}");
    assert!(first.contains("stored text/util.total@O"), "{first}");
    assert!(first.contains("cinch: base artifact: miss "), "{first}");
    let objects = instantiations(caches.path());
    let bytes = |dir: &PathBuf| std::fs::read(dir.join("instantiation.o")).unwrap();
    let before: Vec<_> = objects.iter().map(bytes).collect();
    let (code, second) = build_and_run(dir.path(), caches.path(), &[&util], "whole");
    assert_eq!(code, Some(9), "{second}");
    assert!(second.contains("hit text/util.total@O") && !second.contains("miss"), "{second}");
    assert!(second.contains("cinch: base artifact: hit "), "{second}");
    assert_eq!(instantiations(caches.path()), objects, "the same object, not a new one");
    assert_eq!(objects.iter().map(bytes).collect::<Vec<_>>(), before, "the object is not rebuilt");
}

#[test]
fn two_demanders_instantiate_byte_identical_objects() {
    let one = common::cinch_corpus::source("instantiation_objects", "two_demanders_instantiate_byte_identical_objects");
    let two = common::cinch_corpus::source("instantiation_objects", "two_demanders_instantiate_byte_identical_objects_2");
    let mut found = Vec::new();
    for main in [one, two] {
        let caches = tempfile::tempdir().unwrap();
        let (dir, util) = project(main, util_src(), &[], caches.path());
        build_and_run(dir.path(), caches.path(), &[&util], "whole");
        let objects = instantiations(caches.path());
        assert_eq!(objects.len(), 1, "one instantiation: {objects:?}");
        let key = objects[0].file_name().unwrap().to_string_lossy().into_owned();
        found.push((key, std::fs::read(objects[0].join("instantiation.o")).unwrap()));
    }
    assert_eq!(found[0].0, found[1].0, "the two demands have one key");
    assert!(found[0].1 == found[1].1, "and instantiate the same bytes");
}

#[test]
fn a_package_body_edit_replaces_the_instantiation_but_not_a_module_scope_consumer() {
    let caches = tempfile::tempdir().unwrap();
    let main = common::cinch_corpus::source("instantiation_objects", "a_package_body_edit_replaces_the_instantiation_but_not_a_module_scope_consumer");
    let (dir, util) = project(main, util_src(), &[("a", "text/a", a_src())], caches.path());
    let a = build_package(dir.path(), caches.path(), "a", "text/a", a_src(), &util, "module");
    let a_before = std::fs::read(&a).unwrap();
    let (code, stderr) = build_and_run(dir.path(), caches.path(), &[&util, &a], "module");
    assert_eq!(code, Some(9), "{stderr}");
    let before = instantiations(caches.path());
    // The same contract, another body for `total`.
    let edited = util_src().replace("total x = pretty-twice x + 1", "total x = pretty-twice x + 2");
    std::fs::write(dir.path().join("lib/util/text/util.cinch"), edited).unwrap();
    let util = build_util(dir.path(), caches.path());
    let a = build_package(dir.path(), caches.path(), "a", "text/a", a_src(), &util, "module");
    assert!(std::fs::read(&a).unwrap() == a_before, "the consumer's object does not change");
    let (code, stderr) = build_and_run(dir.path(), caches.path(), &[&util, &a], "module");
    assert_eq!(code, Some(10), "the edited body runs: {stderr}");
    let after = instantiations(caches.path());
    assert!(after.iter().any(|object| !before.contains(object)), "a new instantiation object: {before:?} {after:?}");
}

/// A build that reuses its cached IR links the instantiation objects it
/// recorded again, and that reuse is a use: their times are refreshed, so
/// `cache gc` does not age out an object a consumer keeps asking for.
#[test]
fn a_consumer_cache_hit_refreshes_the_instantiation_object_time() {
    let caches = tempfile::tempdir().unwrap();
    let main = common::cinch_corpus::source("instantiation_objects", "a_consumer_cache_hit_refreshes_the_instantiation_object_time");
    let (dir, util) = project(main, util_src(), &[], caches.path());
    let (code, first) = build_and_run(dir.path(), caches.path(), &[&util], "whole");
    assert_eq!(code, Some(9), "{first}");
    assert!(first.contains("stored text/util.total@O"), "{first}");
    let objects = instantiations(caches.path());
    assert_eq!(objects.len(), 1, "one instantiation: {objects:?}");
    let object = objects[0].join("instantiation.o");
    // An object used a fortnight ago is old enough for the default
    // `cache gc` age limit.
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(14 * 24 * 60 * 60);
    let file = std::fs::OpenOptions::new().write(true).open(&object).unwrap();
    file.set_modified(old).unwrap();
    drop(file);
    // The second build reuses the cached IR and its recorded objects.
    let second = build_with_cache(dir.path(), caches.path(), &[&util], "whole", true);
    assert!(!second.contains("miss"), "the build reused its IR, so it instantiated nothing: {second}");
    let code = Command::new(dir.path().join("bin")).output().expect("run the program").status.code();
    assert_eq!(code, Some(9), "{second}");
    assert_eq!(instantiations(caches.path()), objects, "no object is rebuilt");
    let refreshed = std::fs::metadata(&object).unwrap().modified().unwrap();
    assert!(refreshed > old, "the consumer's reuse refreshed the object's time");
}

/// An instantiation lookup that hits refreshes the object's time, the way
/// the base artifact's `published` record does, so `cache gc` evicts an
/// object nobody asks for rather than the oldest one still in use.
#[test]
fn an_instantiation_cache_hit_refreshes_the_object_time() {
    let caches = tempfile::tempdir().unwrap();
    let main = common::cinch_corpus::source("instantiation_objects", "an_instantiation_cache_hit_refreshes_the_object_time");
    let (dir, util) = project(main, util_src(), &[], caches.path());
    let (code, first) = build_and_run(dir.path(), caches.path(), &[&util], "whole");
    assert_eq!(code, Some(9), "{first}");
    let objects = instantiations(caches.path());
    assert_eq!(objects.len(), 1, "one instantiation: {objects:?}");
    let object = objects[0].join("instantiation.o");
    // An object used a fortnight ago is old enough for the default
    // `cache gc` age limit.
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(14 * 24 * 60 * 60);
    let file = std::fs::OpenOptions::new().write(true).open(&object).unwrap();
    file.set_modified(old).unwrap();
    drop(file);
    let (code, second) = build_and_run(dir.path(), caches.path(), &[&util], "whole");
    assert_eq!(code, Some(9), "{second}");
    assert!(second.contains("hit text/util.total@O") && !second.contains("miss"), "{second}");
    assert_eq!(instantiations(caches.path()), objects, "no object is rebuilt");
    let refreshed = std::fs::metadata(&object).unwrap().modified().unwrap();
    assert!(refreshed > old, "the hit refreshed the object's time");
}

/// An interface-checked build resolves its path dependencies from their
/// manifests and never needs their sources: with `acme/util`'s `.cinch`
/// files gone, the dependent package and the program still build and run
/// against its interface.
#[test]
fn an_interface_build_follows_a_path_dependency_without_its_source() {
    let caches = tempfile::tempdir().unwrap();
    let main = common::cinch_corpus::source("instantiation_objects", "an_interface_build_follows_a_path_dependency_without_its_source");
    let (dir, util) = project(main, util_src(), &[("a", "text/a", a_src())], caches.path());
    // Only `acme/util`'s manifest stays. The dependent package builds from
    // its interface, and the program from the dependent's: the path
    // dependency is resolved from the manifest, and no source is read.
    std::fs::remove_dir_all(dir.path().join("lib/util/text")).unwrap();
    let a = build_package(dir.path(), caches.path(), "a", "text/a", a_src(), &util, "module");
    let (code, stderr) = build_and_run(dir.path(), caches.path(), &[&util, &a], "module");
    assert_eq!(code, Some(9), "{stderr}");
}

/// A path dependency whose directory has no manifest is refused by name
/// instead of silently vanishing from the build.
#[test]
fn a_path_dependency_without_a_manifest_is_refused() {
    let caches = tempfile::tempdir().unwrap();
    let main = common::cinch_corpus::source("instantiation_objects", "a_path_dependency_without_a_manifest_is_refused");
    let (dir, util) = project(main, util_src(), &[], caches.path());
    std::fs::remove_file(dir.path().join("lib/util/package.toml")).unwrap();
    let mut args = vec!["build", "main.cinch", "-o", "bin", "--package-object", util.to_str().unwrap()];
    args.extend(["--dependency-checking", "interface", "--lowering-scope", "whole"]);
    let result = cinch(dir.path(), caches.path(), &args);
    let stderr = String::from_utf8_lossy(&result.stderr).into_owned();
    assert_ne!(result.status.code(), Some(0), "a missing dependency manifest is refused: {stderr}");
    assert!(stderr.contains("lib/util") && stderr.contains("package.toml"), "{stderr}");
}
